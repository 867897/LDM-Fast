use super::{
    engine_install::tool, mutate_job, sanitize_filename, unique_filename, AppState, DownloadResult,
    Job,
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, BufReader},
    process::Command,
};

fn staging(job: &Job) -> Result<PathBuf, String> {
    uuid::Uuid::parse_str(&job.id).map_err(|_| "任务 ID 无效".to_string())?;
    if !matches!(job.kind.as_str(), "torrent" | "video") {
        return Err("任务类型无效".into());
    }
    Ok(Path::new(&job.directory).join(format!(".lsr-{}-{}", job.kind, job.id)))
}

pub(super) fn remove_staging(job: &Job) -> Result<(), String> {
    let path = staging(job)?;
    if path.exists() {
        fs::remove_dir_all(path).map_err(|e| format!("无法删除任务临时目录：{e}"))?;
    }
    Ok(())
}

fn free_port() -> Result<u16, String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    Ok(listener.local_addr().map_err(|e| e.to_string())?.port())
}

fn selection_regex(files: &[String]) -> String {
    let mut pattern = String::from("^(?:");
    for (index, name) in files.iter().enumerate() {
        if index > 0 {
            pattern.push('|');
        }
        for ch in name.chars() {
            if "\\.^$|?*+()[]{}".contains(ch) {
                pattern.push('\\');
            }
            pattern.push(ch);
        }
    }
    pattern.push_str(")$");
    pattern
}

fn prune_unselected(stage: &Path, selected: &[String]) -> Result<(), String> {
    fn visit(
        directory: &Path,
        files: &mut Vec<PathBuf>,
        directories: &mut Vec<PathBuf>,
    ) -> Result<(), String> {
        for entry in fs::read_dir(directory).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_dir() {
                visit(&path, files, directories)?;
                directories.push(path);
            } else {
                files.push(path);
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    let mut directories = Vec::new();
    visit(stage, &mut files, &mut directories)?;
    let names = files
        .iter()
        .map(|path| {
            path.strip_prefix(stage)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect::<Vec<_>>();
    let keep = names
        .iter()
        .map(|relative| {
            selected.iter().any(|selected_name| {
                let selected_name = selected_name.replace('\\', "/");
                relative.eq_ignore_ascii_case(&selected_name)
                    || relative
                        .to_ascii_lowercase()
                        .ends_with(&format!("/{}", selected_name.to_ascii_lowercase()))
            })
        })
        .collect::<Vec<_>>();
    if selected.iter().any(|selected_name| {
        !names.iter().any(|relative| {
            let selected_name = selected_name.replace('\\', "/");
            relative.eq_ignore_ascii_case(&selected_name)
                || relative
                    .to_ascii_lowercase()
                    .ends_with(&format!("/{}", selected_name.to_ascii_lowercase()))
        })
    }) {
        return Err("BT 引擎没有生成所选文件".into());
    }
    for (path, keep) in files.iter().zip(keep) {
        if !keep {
            fs::remove_file(path).map_err(|e| format!("清理未选择的 BT 文件失败：{e}"))?;
        }
    }
    for directory in directories {
        let _ = fs::remove_dir(directory);
    }
    Ok(())
}

fn flatten_torrent_root(stage: &Path, root_name: &str) -> Result<(), String> {
    let entries = fs::read_dir(stage)
        .map_err(|e| format!("读取 BT 临时目录失败：{e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("读取 BT 临时目录失败：{e}"))?;
    if entries.len() != 1 || entries[0].file_name() != root_name || !entries[0].path().is_dir() {
        return Ok(());
    }
    let root = entries[0].path();
    for entry in fs::read_dir(&root).map_err(|e| format!("读取 BT 根目录失败：{e}"))? {
        let entry = entry.map_err(|e| format!("读取 BT 根目录失败：{e}"))?;
        fs::rename(entry.path(), stage.join(entry.file_name()))
            .map_err(|e| format!("整理 BT 目录失败：{e}"))?;
    }
    fs::remove_dir(&root).map_err(|e| format!("整理 BT 目录失败：{e}"))?;
    Ok(())
}

#[cfg(test)]
pub(super) fn test_free_port() -> Result<u16, String> {
    free_port()
}

#[derive(Default)]
struct VideoProgress {
    estimated_total: Option<u64>,
    parts: HashMap<String, u64>,
    part_totals: HashMap<String, u64>,
    prefer_part_total: bool,
}

impl VideoProgress {
    fn read(&mut self, line: &str) -> Option<(u64, Option<u64>, u64)> {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("LSR_META:") {
            self.estimated_total = value.parse::<u64>().ok().filter(|value| *value > 0);
            return None;
        }
        let data = line.strip_prefix("LSR_PROGRESS:")?;
        let mut values = data.split(':');
        let format_id = values.next()?.to_owned();
        let downloaded = values.next()?.parse::<u64>().ok()?;
        let total = values.next().and_then(|value| value.parse::<u64>().ok());
        let speed = values
            .next()
            .and_then(|value| value.parse::<f64>().ok())
            .map(|value| value as u64)
            .unwrap_or(0);
        let part = self.parts.entry(format_id.clone()).or_default();
        *part = (*part).max(downloaded);
        if let Some(total) = total {
            self.part_totals.insert(format_id, total);
        }
        let downloaded = self.parts.values().sum::<u64>();
        let known_total = self.part_totals.values().sum::<u64>();
        let total = (self.prefer_part_total && known_total > 0).then_some(known_total)
            .or(self.estimated_total)
            .or((known_total > 0).then_some(known_total))
            .map(|total| total.max(known_total).max(downloaded));
        Some((downloaded, total, speed))
    }
}

fn video_progress(line: &str, state: &AppState, id: &str, progress: &Mutex<VideoProgress>) {
    let snapshot = progress.lock().unwrap().read(line);
    if let Some((downloaded, total, speed)) = snapshot {
        mutate_job(state, id, |job| {
            job.downloaded = downloaded;
            job.total = total;
            job.speed = speed;
            job.phase = "下载中".into();
        });
    }
}

async fn collect_lines<R: AsyncRead + Unpin>(
    reader: R,
    state: AppState,
    id: String,
    path: Arc<Mutex<Option<PathBuf>>>,
    errors: Arc<Mutex<Vec<String>>>,
    progress: Arc<Mutex<VideoProgress>>,
) {
    let mut lines = BufReader::new(reader).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if let Some(value) = line.strip_prefix("LSR_FILE:") {
            *path.lock().unwrap() = Some(PathBuf::from(value.trim()));
        }
        video_progress(&line, &state, &id, &progress);
        if line.contains("[Merger]")
            || line.contains("[VideoConvertor]")
            || line.contains("Merging formats")
        {
            mutate_job(&state, &id, |job| job.phase = "合并中".into());
        }
        if line.to_ascii_lowercase().contains("error") {
            let mut list = errors.lock().unwrap();
            list.push(line.chars().take(300).collect());
            if list.len() > 5 {
                list.remove(0);
            }
        }
    }
}

async fn poll_torrent(state: &AppState, id: &str, port: u16, client: &reqwest::Client) {
    let url = format!("http://127.0.0.1:{port}/torrents/0/stats/v1");
    let Ok(response) = client.get(url).send().await else {
        return;
    };
    let Ok(body) = response.bytes().await else {
        return;
    };
    let Ok(stats) = serde_json::from_slice::<serde_json::Value>(&body) else {
        return;
    };
    let (total, verified) = torrent_progress(&stats);
    let speed = stats["live"]["download_speed"]["mbps"]
        .as_f64()
        .map(|s| (s * 1_048_576.0) as u64)
        .unwrap_or(0);
    let peers = stats["live"]["snapshot"]["peer_stats"]["live"]
        .as_u64()
        .unwrap_or(0)
        .min(u32::MAX as u64) as u32;
    mutate_job(state, id, |job| {
        job.total = total;
        if let Some(verified) = verified {
            job.downloaded = verified;
        }
        job.speed = speed;
        job.active_connections = peers;
        job.phase = if stats["state"].as_str() == Some("initializing") {
            "校验中"
        } else if peers == 0 {
            "连接中"
        } else {
            "下载中"
        }
        .into();
    });
}

fn torrent_progress(stats: &serde_json::Value) -> (Option<u64>, Option<u64>) {
    let total = stats["total_bytes"].as_u64();
    if stats["state"].as_str() == Some("initializing") {
        return (total, None);
    }
    let verified = stats["progress_bytes"].as_u64().unwrap_or(0);
    (total, Some(verified.min(total.unwrap_or(u64::MAX))))
}

#[cfg(test)]
mod progress_tests {
    use super::{flatten_torrent_root, torrent_progress, VideoProgress};
    use std::fs;

    #[test]
    fn unverified_peer_bytes_do_not_advance_progress() {
        let stats = serde_json::json!({
            "total_bytes": 16_777_216,
            "progress_bytes": 2_097_152,
            "live": {"snapshot": {"fetched_bytes": 16_777_216}}
        });
        assert_eq!(
            torrent_progress(&stats),
            (Some(16_777_216), Some(2_097_152))
        );
    }

    #[test]
    fn torrent_initialization_does_not_count_as_download() {
        let stats =
            serde_json::json!({"state":"initializing","total_bytes":1000,"progress_bytes":1000});
        assert_eq!(torrent_progress(&stats), (Some(1000), None));
    }

    #[test]
    fn flatten_only_the_original_single_torrent_root() {
        let stage = std::env::temp_dir().join(format!("lsr-tree-test-{}", uuid::Uuid::new_v4()));
        let root = stage.join("source");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("sub").join("a.bin"), b"data").unwrap();
        flatten_torrent_root(&stage, "source").unwrap();
        assert_eq!(fs::read(stage.join("sub").join("a.bin")).unwrap(), b"data");
        assert!(!stage.join("source").exists());
        fs::create_dir(stage.join("other")).unwrap();
        flatten_torrent_root(&stage, "sub").unwrap();
        assert!(stage.join("sub").exists());
        fs::remove_dir_all(stage).unwrap();
    }

    #[test]
    fn video_and_audio_progress_are_added_instead_of_resetting() {
        let mut progress = VideoProgress::default();
        assert_eq!(progress.read("LSR_META:1000"), None);
        assert_eq!(
            progress.read("LSR_PROGRESS:137:800:800:200"),
            Some((800, Some(1000), 200))
        );
        assert_eq!(
            progress.read("LSR_PROGRESS:140:20:200:50"),
            Some((820, Some(1000), 50))
        );
        assert_eq!(
            progress.read("LSR_PROGRESS:140:200:200:NA"),
            Some((1000, Some(1000), 0))
        );
    }

    #[test]
    fn douyin_progress_uses_selected_source_size() {
        let mut progress = VideoProgress { prefer_part_total: true, ..Default::default() };
        assert_eq!(progress.read("LSR_META:2000000"), None);
        assert_eq!(progress.read("LSR_PROGRESS:720p:1024:5000000:100"),
            Some((1024, Some(5000000), 100)));
    }
}

fn final_video_path(stage: &Path, captured: Option<PathBuf>) -> Result<PathBuf, String> {
    if let Some(path) = captured {
        if path.is_file() && path.parent() == Some(stage) {
            return Ok(path);
        }
    }
    let mut candidates = fs::read_dir(stage)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|p| {
            p.is_file()
                && !matches!(
                    p.extension().and_then(|s| s.to_str()),
                    Some("part" | "ytdl" | "json")
                )
        })
        .collect::<Vec<_>>();
    if candidates.len() != 1 {
        return Err("视频下载结束，但无法确定最终文件".into());
    }
    Ok(candidates.remove(0))
}

async fn finish_video(
    state: &AppState,
    job: &Job,
    stage: &Path,
    captured: Option<PathBuf>,
) -> Result<(), String> {
    let source =
        super::video::finish_download(&job.url, final_video_path(stage, captured)?).await?;
    let raw = source
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("视频文件名无效")?;
    let directory = Path::new(&job.directory);
    let requested = if job.filename == "视频下载" {
        raw.to_owned()
    } else {
        let name_path = Path::new(&job.filename);
        let stem = if matches!(
            name_path
                .extension()
                .and_then(|s| s.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("mp4" | "mkv" | "webm" | "mov" | "flv" | "ts")
        ) {
            name_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("视频下载")
        } else {
            &job.filename
        };
        let ext = source.extension().and_then(|s| s.to_str()).unwrap_or("mp4");
        format!("{stem}.{ext}")
    };
    let name = {
        let inner = state.0.lock().unwrap();
        let others = inner
            .jobs
            .iter()
            .filter(|j| j.id != job.id)
            .cloned()
            .collect::<Vec<_>>();
        unique_filename(directory, &sanitize_filename(&requested), &others)
    };
    fs::rename(&source, directory.join(&name)).map_err(|e| format!("保存视频失败：{e}"))?;
    let saved = directory.join(&name);
    let size = fs::metadata(&saved)
        .map_err(|e| format!("读取完成视频大小失败：{e}"))?
        .len();
    let _ = fs::remove_dir(stage);
    mutate_job(state, &job.id, |current| {
        current.filename = name;
        current.downloaded = size;
        current.total = Some(size);
        current.speed = 0;
    });
    Ok(())
}

pub(super) async fn download_external(
    state: &AppState,
    job: &Job,
    stop: &Arc<AtomicBool>,
) -> Result<DownloadResult, String> {
    let download_url = super::video::canonical_url(&job.url);
    let cached_info = if job.kind == "video" {
        super::video::fresh_job_info(&job.id)
    } else {
        None
    };
    if cached_info.is_none() {
        super::video::remove_job_info(&job.id);
    }
    let stage = staging(job)?;
    fs::create_dir_all(&stage).map_err(|e| format!("无法创建任务目录：{e}"))?;
    let is_torrent = job.kind == "torrent";
    mutate_job(state, &job.id, |current| {
        current.phase = "准备引擎".into();
        current.error = Some(
            if is_torrent {
                "正在准备 BT 引擎…"
            } else {
                "正在准备视频引擎…"
            }
            .into(),
        )
    });
    let binary = match tool(
        if is_torrent {
            "rqbit.exe"
        } else {
            "yt-dlp.exe"
        },
        stop,
    )
    .await
    {
        Ok(path) => path,
        Err(_) if stop.load(Ordering::SeqCst) => return Ok(DownloadResult::Paused),
        Err(error) => return Err(error),
    };
    let mut command = Command::new(binary);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    command
        .kill_on_drop(true)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let port = if is_torrent {
        let port = free_port()?;
        command
            .args(["--disable-dht-persistence", "--http-api-listen-addr"])
            .arg(format!("127.0.0.1:{port}"));
        if job.speed_limit_kib > 0 {
            command
                .arg("--ratelimit-download")
                .arg(job.speed_limit_kib.saturating_mul(1024).to_string());
        }
        command
            .args(["download", "--overwrite", "--exit-on-finish", "-o"])
            .arg(&stage);
        if let Some(files) = &job.selected_files {
            command.arg("--filename-re").arg(selection_regex(files));
        }
        command.arg(super::probe::magnet_with_trackers(&job.url));
        Some(port)
    } else {
        let javascript = match tool("qjs.exe", stop).await {
            Ok(path) => path,
            Err(_) if stop.load(Ordering::SeqCst) => return Ok(DownloadResult::Paused),
            Err(error) => return Err(error),
        };
        let ffmpeg = match tool("ffmpeg.exe", stop).await {
            Ok(path) => path,
            Err(_) if stop.load(Ordering::SeqCst) => return Ok(DownloadResult::Paused),
            Err(error) => return Err(error),
        };
        command.args(["--ignore-config", "--no-playlist", "--no-simulate", "--continue", "--newline", "--progress",
            "--windows-filenames", "--progress-template",
            "download:LSR_PROGRESS:%(info.format_id)s:%(progress.downloaded_bytes)s:%(progress.total_bytes,progress.total_bytes_estimate)s:%(progress.speed)s",
            "--print", "before_dl:LSR_META:%(filesize,filesize_approx)s",
            "--print", "after_move:LSR_FILE:%(filepath)s", "--ffmpeg-location"])
            .arg(ffmpeg.parent().unwrap()).arg("-P").arg(&stage)
            .arg("-o").arg("%(title).180B [%(id)s].%(ext)s");
        command
            .arg("--no-js-runtimes")
            .arg("--js-runtimes")
            .arg(format!("quickjs:{}", javascript.display()));
        let cookie_file = super::video::cookie_path(&job.id);
        super::video::configure_download(&mut command, &download_url, job.video_quality, !cookie_file.is_file())?;
        super::proxy::configure_ytdlp(&mut command);
        let fragments = if job.connections == 0 {
            8
        } else {
            job.connections
        };
        command.arg("-N").arg(fragments.to_string());
        if let Some(quality) = job.video_quality {
            command.arg("-S").arg(format!("res:{quality}"));
        }
        if cookie_file.is_file() {
            command.arg("--cookies").arg(cookie_file);
        }
        if job.speed_limit_kib > 0 {
            command
                .arg("--limit-rate")
                .arg(format!("{}K", job.speed_limit_kib));
        }
        if let Some(info) = &cached_info {
            command.arg("--load-info-json").arg(info);
        } else {
            command.arg(&download_url);
        }
        None
    };
    let mut child = command
        .spawn()
        .map_err(|e| format!("无法启动下载引擎：{e}"))?;
    mutate_job(state, &job.id, |current| {
        current.error = None;
        current.phase = if is_torrent { "连接中" } else if cached_info.is_some() { "下载中" } else { "解析中" }.into();
    });
    let captured = Arc::new(Mutex::new(None));
    let errors = Arc::new(Mutex::new(Vec::new()));
    let progress = Arc::new(Mutex::new(VideoProgress {
        prefer_part_total: super::video::prefer_source_size(&download_url),
        ..Default::default()
    }));
    let output = child.stdout.take().unwrap();
    let error_output = child.stderr.take().unwrap();
    let stdout_task = tokio::spawn(collect_lines(
        output,
        state.clone(),
        job.id.clone(),
        captured.clone(),
        errors.clone(),
        progress.clone(),
    ));
    let stderr_task = tokio::spawn(collect_lines(
        error_output,
        state.clone(),
        job.id.clone(),
        captured.clone(),
        errors.clone(),
        progress,
    ));
    let client = reqwest::Client::builder().no_proxy()
        .timeout(Duration::from_secs(2))
        .build()
        .map_err(|e| e.to_string())?;
    let mut tick = tokio::time::interval(Duration::from_millis(750));
    let status = loop {
        if stop.load(Ordering::SeqCst) {
            #[cfg(windows)]
            if let Some(pid) = child.id() {
                let mut killer = Command::new("taskkill.exe");
                killer
                    .creation_flags(0x08000000)
                    .args(["/T", "/F", "/PID"])
                    .arg(pid.to_string());
                let _ = tokio::time::timeout(Duration::from_secs(5), killer.output()).await;
            }
            let _ = child.kill().await;
            let _ = child.wait().await;
            stdout_task.abort();
            stderr_task.abort();
            return Ok(DownloadResult::Paused);
        }
        tokio::select! {
            result = child.wait() => break result.map_err(|e| e.to_string())?,
            _ = tick.tick() => {
                if let Some(port) = port { poll_torrent(state, &job.id, port, &client).await; }
            }
        }
    };
    let _ = stdout_task.await;
    let _ = stderr_task.await;
    if !status.success() {
        if cached_info.is_some() {
            super::video::remove_job_info(&job.id);
        }
        let message = errors
            .lock()
            .unwrap()
            .last()
            .cloned()
            .unwrap_or_else(|| format!("下载引擎退出：{status}"));
        return Err(super::video::explain_error(&download_url, &message)
            .map(str::to_owned)
            .unwrap_or(message));
    }
    if is_torrent {
        if let Some(files) = &job.selected_files {
            prune_unselected(&stage, files)?;
        }
        if let Some(root) = &job.torrent_root_folder {
            flatten_torrent_root(&stage, root)?;
        }
        if job.destination().exists() {
            return Err("目标文件夹已存在，请更换名称后重试".into());
        }
        fs::rename(&stage, job.destination()).map_err(|e| format!("保存 BT 文件失败：{e}"))?;
        mutate_job(state, &job.id, |current| {
            current.downloaded = current.total.unwrap_or(current.downloaded);
            current.speed = 0;
        });
    } else {
        mutate_job(state, &job.id, |current| current.phase = "保存中".into());
        let path = captured.lock().unwrap().clone();
        finish_video(state, job, &stage, path).await?;
        super::video::remove_cookies(&job.id);
        super::video::remove_job_info(&job.id);
    }
    Ok(DownloadResult::Completed)
}
