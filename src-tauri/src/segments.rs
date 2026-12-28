use super::{
    mutate_job, speed::SpeedMeter, throttle::RateLimiter, AppState, DownloadResult, Job, Segment,
    MAX_CONNECTIONS,
};
use reqwest::header::{ACCEPT_ENCODING, CONTENT_RANGE, ETAG, IF_RANGE, LAST_MODIFIED, RANGE};
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

pub(super) fn content_range(value: &str) -> Option<(u64, u64, u64)> {
    let value = value.strip_prefix("bytes ")?;
    let (range, total) = value.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    Some((start.parse().ok()?, end.parse().ok()?, total.parse().ok()?))
}

fn validator(job: &Job) -> Option<&str> {
    job.etag
        .as_deref()
        .filter(|s| !s.starts_with("W/"))
        .or(job.last_modified.as_deref())
}

fn starting_connections(configured: u8, available: usize) -> usize {
    usize::from(if configured == 0 { 8 } else { configured }).min(available)
}

// A GitHub/Azure artifact link is signed for only a few minutes. Start the
// configured number of long range requests while the signature is valid.
fn short_lived_link(url: &str) -> bool {
    reqwest::Url::parse(url)
        .ok()
        .is_some_and(|url| {
            let mut signature = false;
            let mut expires = false;
            for (key, _) in url.query_pairs() {
                signature |= key == "sig";
                expires |= key == "se";
            }
            signature && expires
        })
}

// Older tasks contain hundreds of small ranges. Combine adjacent completed
// prefixes and missing tails without discarding any already downloaded bytes.
fn coalesce_segments(segments: &[Segment]) -> Vec<Segment> {
    let mut result: Vec<Segment> = Vec::with_capacity(segments.len());
    for segment in segments {
        if let Some(previous) = result.last_mut() {
            if previous.end.checked_add(1) == Some(segment.start)
                && (previous.downloaded == previous.end - previous.start + 1
                    || segment.downloaded == 0)
            {
                previous.downloaded += segment.downloaded;
                previous.end = segment.end;
                continue;
            }
        }
        result.push(segment.clone());
    }
    result
}

fn spread_incomplete_ranges(mut segments: Vec<Segment>, target: usize) -> Vec<Segment> {
    while segments.iter().filter(|s| s.downloaded < s.end - s.start + 1).count() < target {
        let Some((index, largest)) = segments.iter().enumerate()
            .map(|(index, s)| (index, s.end - s.start + 1 - s.downloaded))
            .filter(|(_, remaining)| *remaining > 1)
            .max_by_key(|(_, remaining)| *remaining)
        else { break; };
        let old_end = segments[index].end;
        let split = segments[index].start + segments[index].downloaded + largest / 2 - 1;
        segments[index].end = split;
        segments.insert(index + 1, Segment { start: split + 1, end: old_end, downloaded: 0 });
    }
    segments
}

pub(super) async fn prepare_segments(state: &AppState, job: &Job) -> Result<Option<Job>, String> {
    let client = super::proxy::client_builder()
        .connect_timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .get(&job.url)
        .header(ACCEPT_ENCODING, "identity")
        .header(RANGE, "bytes=0-0")
        .send()
        .await
        .map_err(|e| format!("连接失败：{e}"))?;
    if response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        return Ok(None);
    }
    let Some((0, 0, total)) = response
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(content_range)
    else {
        return Ok(None);
    };
    if total < 1_048_576 {
        return Ok(None);
    }
    let etag = response
        .headers()
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let last_modified = response
        .headers()
        .get(LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let mut prepared = job.clone();
    prepared.etag = etag;
    prepared.last_modified = last_modified;
    if validator(&prepared).is_none() {
        return Ok(None);
    }
    // Keep the task record bounded while leaving enough independent ranges
    // for the connection scheduler to grow or shrink during a large download.
    let chunk_size = (total / 512).max(524_288);
    let count = if short_lived_link(&job.url) {
        starting_connections(job.connections, usize::from(MAX_CONNECTIONS)) as u64
    } else {
        total.div_ceil(chunk_size).min(512)
    };
    if count < 2 {
        return Ok(None);
    }
    prepared.total = Some(total);
    prepared.segments = (0..count)
        .map(|i| Segment {
            start: (total as u128 * i as u128 / count as u128) as u64,
            end: (total as u128 * (i + 1) as u128 / count as u128) as u64 - 1,
            downloaded: 0,
        })
        .collect();
    let file = tokio::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .open(job.part_path())
        .await
        .map_err(|e| format!("无法创建临时文件：{e}"))?;
    file.set_len(total)
        .await
        .map_err(|e| format!("无法预留文件空间：{e}"))?;
    drop(file);
    mutate_job(state, &job.id, |j| {
        j.total = Some(total);
        j.etag = prepared.etag.clone();
        j.last_modified = prepared.last_modified.clone();
        j.segments = prepared.segments.clone();
    });
    Ok(Some(prepared))
}

fn update_segment(state: &AppState, job_id: &str, index: usize, downloaded: u64) {
    mutate_job(state, job_id, |j| {
        j.segments[index].downloaded = downloaded;
        j.downloaded = j.segments.iter().map(|s| s.downloaded).sum();
    });
}

async fn segment_worker(
    client: reqwest::Client,
    state: AppState,
    job: Arc<Job>,
    index: usize,
    stop: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    received: Arc<AtomicU64>,
    limiter: Arc<RateLimiter>,
) -> Result<bool, String> {
    let segment = &job.segments[index];
    let length = segment.end - segment.start + 1;
    if segment.downloaded >= length {
        return Ok(false);
    }
    let start = segment.start + segment.downloaded;
    let mut request = client
        .get(&job.url)
        .header(ACCEPT_ENCODING, "identity")
        .header(RANGE, format!("bytes={start}-{}", segment.end));
    if let Some(value) = validator(&job) {
        request = request.header(IF_RANGE, value);
    }
    let mut response = request
        .send()
        .await
        .map_err(|e| format!("分段连接失败：{e}"))?;
    if response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        if response.status() == reqwest::StatusCode::FORBIDDEN {
            return Err("服务器拒绝访问（HTTP 403）。下载链接可能已过期，请在任务详情中更换同一文件的新链接".into());
        }
        return Err(format!(
            "服务器未返回分段数据（HTTP {}），文件可能已变化",
            response.status()
        ));
    }
    let range = response
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(content_range);
    if range != Some((start, segment.end, job.total.unwrap_or(0))) {
        return Err("服务器返回了错误的分段范围".into());
    }
    if let (Some(expected), Some(actual)) = (
        job.etag.as_deref(),
        response.headers().get(ETAG).and_then(|v| v.to_str().ok()),
    ) {
        if expected != actual {
            return Err("文件版本已变化".into());
        }
    }
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .open(job.part_path())
        .await
        .map_err(|e| format!("无法打开临时文件：{e}"))?;
    file.seek(std::io::SeekFrom::Start(start))
        .await
        .map_err(|e| e.to_string())?;
    let mut downloaded = segment.downloaded;
    let mut last_update = Instant::now();
    loop {
        if stop.load(Ordering::SeqCst) || cancel.load(Ordering::SeqCst) {
            file.flush().await.map_err(|e| e.to_string())?;
            update_segment(&state, &job.id, index, downloaded);
            return Ok(true);
        }
        let chunk = response
            .chunk()
            .await
            .map_err(|e| format!("分段下载中断：{e}"))?;
        let Some(chunk) = chunk else {
            break;
        };
        if downloaded + chunk.len() as u64 > length {
            return Err("服务器返回的分段数据过长".into());
        }
        if limiter.wait(chunk.len(), &stop).await {
            file.flush().await.map_err(|e| e.to_string())?;
            update_segment(&state, &job.id, index, downloaded);
            return Ok(true);
        }
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("分段写入失败：{e}"))?;
        downloaded += chunk.len() as u64;
        received.fetch_add(chunk.len() as u64, Ordering::Relaxed);
        if last_update.elapsed() >= Duration::from_millis(500) {
            file.flush().await.map_err(|e| e.to_string())?;
            update_segment(&state, &job.id, index, downloaded);
            last_update = Instant::now();
        }
    }
    file.flush().await.map_err(|e| e.to_string())?;
    update_segment(&state, &job.id, index, downloaded);
    if downloaded != length {
        return Err(format!("分段 {index} 数据不完整"));
    }
    Ok(false)
}

fn spawn_worker(
    workers: &mut tokio::task::JoinSet<Result<bool, String>>,
    worker_id: usize,
    client: reqwest::Client,
    state: AppState,
    job: Arc<Job>,
    stop: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    received: Arc<AtomicU64>,
    limiter: Arc<RateLimiter>,
    queue: Arc<Mutex<VecDeque<usize>>>,
    desired: Arc<AtomicUsize>,
    active: Arc<AtomicUsize>,
) {
    workers.spawn(async move {
        loop {
            if stop.load(Ordering::SeqCst) || cancel.load(Ordering::SeqCst) {
                return Ok(true);
            }
            if worker_id >= desired.load(Ordering::SeqCst) {
                return Ok(false);
            }
            let index = queue.lock().unwrap().pop_front();
            let Some(index) = index else {
                return Ok(false);
            };
            let count = active.fetch_add(1, Ordering::SeqCst) + 1;
            mutate_job(&state, &job.id, |j| j.active_connections = count as u32);
            let result = segment_worker(
                client.clone(),
                state.clone(),
                job.clone(),
                index,
                stop.clone(),
                cancel.clone(),
                received.clone(),
                limiter.clone(),
            )
            .await;
            let count = active.fetch_sub(1, Ordering::SeqCst) - 1;
            mutate_job(&state, &job.id, |j| j.active_connections = count as u32);
            match result {
                Ok(true) => return Ok(true),
                Err(e) => return Err(e),
                Ok(false) => {}
            }
        }
    });
}

pub(super) async fn download_segments(
    state: &AppState,
    job: &Job,
    stop: &Arc<AtomicBool>,
) -> Result<DownloadResult, String> {
    mutate_job(state, &job.id, |current| current.phase = "下载中".into());
    let total = job.total.ok_or("分段任务没有文件大小")?;
    let size = tokio::fs::metadata(job.part_path())
        .await
        .map_err(|e| format!("临时文件丢失：{e}"))?
        .len();
    if size != total {
        return Err("临时文件长度不匹配，请重新添加下载任务".into());
    }
    let mut prepared = job.clone();
    if short_lived_link(&job.url) {
        prepared.segments = spread_incomplete_ranges(
            coalesce_segments(&job.segments),
            starting_connections(job.connections, usize::from(MAX_CONNECTIONS)),
        );
        mutate_job(state, &job.id, |current| {
            current.segments = prepared.segments.clone();
            current.downloaded = current.segments.iter().map(|s| s.downloaded).sum();
        });
    }
    let job = &prepared;
    let received = Arc::new(AtomicU64::new(0));
    let client = super::proxy::client_builder()
        .connect_timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let limiter = Arc::new(RateLimiter::new(job.speed_limit_kib));
    let cancel = Arc::new(AtomicBool::new(false));
    let queue = Arc::new(Mutex::new(
        job.segments
            .iter()
            .enumerate()
            .filter(|(_, s)| s.downloaded < s.end - s.start + 1)
            .map(|(i, _)| i)
            .collect::<VecDeque<_>>(),
    ));
    let max_connections = queue
        .lock()
        .unwrap()
        .len()
        .min(usize::from(MAX_CONNECTIONS));
    let automatic = job.connections == 0;
    let initial = starting_connections(job.connections, max_connections);
    let desired = Arc::new(AtomicUsize::new(initial));
    let active = Arc::new(AtomicUsize::new(0));
    let job = Arc::new(job.clone());
    let mut workers = tokio::task::JoinSet::new();
    let mut launched = 0;
    for worker_id in 0..initial {
        spawn_worker(
            &mut workers,
            worker_id,
            client.clone(),
            state.clone(),
            job.clone(),
            stop.clone(),
            cancel.clone(),
            received.clone(),
            limiter.clone(),
            queue.clone(),
            desired.clone(),
            active.clone(),
        );
        launched += 1;
    }
    let mut ceiling = if automatic { max_connections } else { initial };
    let mut trial_baseline: Option<u64> = None;
    let mut previous_bytes = 0;
    let mut previous_speed_bytes = 0;
    let mut previous_tick = Instant::now();
    let mut ticker = tokio::time::interval(Duration::from_millis(1500));
    let mut speed_meter = SpeedMeter::default();
    let mut speed_tick = tokio::time::interval(Duration::from_millis(500));
    let mut previous_speed_tick = Instant::now();
    let mut first_error = None;
    let mut paused = false;
    while !workers.is_empty() {
        tokio::select! {
            result = workers.join_next() => {
                match result {
                    Some(Ok(Ok(was_paused))) => paused |= was_paused,
                    Some(Ok(Err(e))) => { if first_error.is_none() { first_error = Some(e); } cancel.store(true, Ordering::SeqCst); },
                    Some(Err(e)) => { if first_error.is_none() { first_error = Some(e.to_string()); } cancel.store(true, Ordering::SeqCst); },
                    None => break,
                }
            }
            _ = speed_tick.tick() => {
                let elapsed = previous_speed_tick.elapsed();
                if elapsed < Duration::from_millis(250) { continue; }
                previous_speed_tick = Instant::now();
                let current_bytes = received.load(Ordering::Relaxed);
                let bytes = current_bytes.saturating_sub(previous_speed_bytes);
                previous_speed_bytes = current_bytes;
                let speed = speed_meter.sample(bytes, elapsed);
                let mut inner = state.0.lock().unwrap();
                if let Some(current) = inner.jobs.iter_mut().find(|j| j.id == job.id) {
                    current.speed = speed;
                }
            }
            _ = ticker.tick() => {
                let elapsed = previous_tick.elapsed();
                if elapsed < Duration::from_secs(1) { continue; }
                let current_bytes = received.load(Ordering::Relaxed);
                let speed = (current_bytes.saturating_sub(previous_bytes) as f64 / elapsed.as_secs_f64()) as u64;
                previous_bytes = current_bytes;
                previous_tick = Instant::now();
                if !automatic || cancel.load(Ordering::SeqCst) || stop.load(Ordering::SeqCst) { continue; }
                let current = desired.load(Ordering::SeqCst);
                if let Some(baseline) = trial_baseline.take() {
                    if speed > 0 && speed < baseline.saturating_mul(11) / 10 {
                        let reduced = current.saturating_sub(1).max(1);
                        desired.store(reduced, Ordering::SeqCst);
                        ceiling = reduced;
                        continue;
                    }
                }
                let queued = queue.lock().unwrap().len();
                if speed > 0 && current < ceiling && queued > current * 2 {
                    trial_baseline = Some(speed);
                    desired.store(current + 1, Ordering::SeqCst);
                    spawn_worker(&mut workers, launched, client.clone(), state.clone(), job.clone(), stop.clone(), cancel.clone(), received.clone(), limiter.clone(), queue.clone(), desired.clone(), active.clone());
                    launched += 1;
                }
            }
        }
    }
    if let Some(error) = first_error {
        return Err(error);
    }
    if paused || stop.load(Ordering::SeqCst) {
        return Ok(DownloadResult::Paused);
    }
    let complete = state
        .0
        .lock()
        .unwrap()
        .jobs
        .iter()
        .find(|j| j.id == job.id)
        .map(|j| {
            j.segments
                .iter()
                .all(|s| s.downloaded == s.end - s.start + 1)
        })
        .unwrap_or(false);
    if !complete {
        return Err("分段数据尚未全部完成".into());
    }
    if job.destination().exists() {
        return Err("目标文件已存在，请更换名称后重试".into());
    }
    tokio::fs::rename(job.part_path(), job.destination())
        .await
        .map_err(|e| format!("保存文件失败：{e}"))?;
    Ok(DownloadResult::Completed)
}

#[cfg(test)]
mod connection_tests {
    use super::*;

    #[test]
    fn automatic_starts_at_eight_and_manual_uses_the_chosen_value() {
        assert_eq!(starting_connections(0, 64), 8);
        assert_eq!(starting_connections(0, 4), 4);
        assert_eq!(starting_connections(1, 64), 1);
        assert_eq!(starting_connections(64, 64), 64);
    }

    #[test]
    fn signed_link_uses_long_ranges_and_coalesces_without_losing_progress() {
        assert!(short_lived_link("https://blob.example/file?se=2026-12-24T09%3A39%3A32Z&sig=abc"));
        assert!(!short_lived_link("https://example.com/file"));
        let old = vec![
            Segment { start: 0, end: 9, downloaded: 10 },
            Segment { start: 10, end: 19, downloaded: 4 },
            Segment { start: 20, end: 29, downloaded: 0 },
            Segment { start: 30, end: 39, downloaded: 10 },
            Segment { start: 40, end: 49, downloaded: 2 },
        ];
        let combined = coalesce_segments(&old);
        assert_eq!(combined.len(), 2);
        assert_eq!((combined[0].start, combined[0].end, combined[0].downloaded), (0, 29, 14));
        assert_eq!((combined[1].start, combined[1].end, combined[1].downloaded), (30, 49, 12));
        assert_eq!(combined.iter().map(|s| s.downloaded).sum::<u64>(), 26);
        let spread = spread_incomplete_ranges(combined, 8);
        assert_eq!(spread.iter().filter(|s| s.downloaded < s.end - s.start + 1).count(), 8);
        assert_eq!(spread.iter().map(|s| s.downloaded).sum::<u64>(), 26);
        for pair in spread.windows(2) { assert_eq!(pair[0].end + 1, pair[1].start); }
        assert_eq!(spread.first().unwrap().start, 0);
        assert_eq!(spread.last().unwrap().end, 49);
    }

    #[test]
    fn one_large_remaining_range_is_split_across_eight_connections() {
        let planned = spread_incomplete_ranges(vec![
            Segment { start: 0, end: 99, downloaded: 20 },
        ], 8);
        assert_eq!(planned.len(), 8);
        assert_eq!(planned[0].downloaded, 20);
        assert_eq!(planned.iter().map(|s| s.downloaded).sum::<u64>(), 20);
        for segment in &planned { assert_eq!(segment.end - segment.start + 1 - segment.downloaded, 10); }
    }
}
