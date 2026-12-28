use super::{data_path, engine_install::tool, now_ms, sanitize_filename};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::PathBuf, sync::{atomic::AtomicBool, Mutex}, time::Duration};
use tokio::{process::Command, time::timeout};

mod bilibili;
mod compatible;
mod douyin;
mod tiktok;
mod x;
mod youtube;

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BrowserCookie {
    domain: String,
    path: String,
    name: String,
    value: String,
    secure: bool,
    host_only: bool,
    http_only: bool,
    expiration_date: Option<f64>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct VideoPreview {
    pub title: String,
    pub uploader: Option<String>,
    pub duration: Option<u64>,
    pub site: String,
    pub qualities: Vec<u32>,
    pub resolutions: Vec<VideoResolution>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct VideoResolution {
    pub width: Option<u32>,
    pub height: u32,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ToolHistoryEntry {
    pub id: String,
    pub url: String,
    pub video: VideoPreview,
    pub preview_id: String,
    pub saved_at: u64,
}

static HISTORY_LOCK: Mutex<()> = Mutex::new(());

fn site_root(url: &str) -> Option<&'static str> {
    let parsed = Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    let matches = |root: &str| host == root || host.ends_with(&format!(".{root}"));
    if matches("youtube.com") || matches("youtu.be") {
        Some("youtube.com")
    } else if matches("bilibili.com") || matches("b23.tv") {
        Some("bilibili.com")
    } else if matches("douyin.com") {
        Some("douyin.com")
    } else if matches("tiktok.com") {
        Some("tiktok.com")
    } else if x::is_host(&host) {
        Some("x.com")
    } else {
        None
    }
}

pub(super) fn canonical_url(url: &str) -> String {
    douyin::canonical_url(url)
        .or_else(|| x::canonical_url(url))
        .unwrap_or_else(|| url.to_owned())
}

pub(super) fn douyin_share_url(input: &str) -> Result<String, String> {
    douyin::share_url(input)
}

pub(super) fn tiktok_share_url(input: &str) -> Result<String, String> {
    tiktok::share_url(input)
}

pub(super) fn youtube_share_url(input: &str) -> Result<String, String> {
    youtube::share_url(input)
}

pub(super) fn x_share_url(input: &str) -> Result<String, String> {
    x::share_url(input)
}

pub(super) fn prefer_source_size(url: &str) -> bool {
    matches!(site_root(url), Some("douyin.com" | "tiktok.com"))
}

pub(super) fn explain_error(url: &str, message: &str) -> Option<&'static str> {
    match site_root(url) {
        Some("douyin.com") => douyin::explain_error(message),
        Some("youtube.com") if message.contains("Sign in to confirm") =>
            Some("YouTube 要求验证当前请求，匿名解析暂时不可用。可在浏览器打开视频后，使用浏览器扩展识别并发送到程序。"),
        Some("tiktok.com") if message.contains("status code 10231") =>
            Some("TikTok 返回 10231：你所在国家或地区无法观看此视频。可能原因：作品设置了地区限制，或解析请求与浏览器使用了不同地区的网络出口。"),
        Some("tiktok.com") if message.contains("Video not available") =>
            Some("TikTok 返回：视频不可用。可能原因：作品已删除、设为私密、需要登录或限制了观看地区。"),
        Some("tiktok.com") if message.contains("HTTP Error 403") =>
            Some("TikTok 返回 HTTP 403：拒绝访问。可能原因：需要登录，或当前网络请求受到限制。"),
        _ => None,
    }
}

pub(super) fn configure_download(command: &mut Command, url: &str, quality: Option<u32>, anonymous: bool) -> Result<(), String> {
    match site_root(url) {
        Some("youtube.com") => {
            if anonymous { youtube::configure_anonymous_inspect(command); }
            youtube::configure_download(command, quality)
        },
        Some("bilibili.com") => bilibili::configure_download(command),
        Some("x.com") => x::configure_download(command, quality),
        Some("tiktok.com") => {
            tiktok::configure_request(command);
            let selection = quality.map(|height| format!("best[height={height}]")).unwrap_or_else(|| "best".into());
            command.arg("-f").arg(selection);
        }
        Some("douyin.com") => return douyin::configure(command, true, quality),
        _ => {}
    }
    Ok(())
}

pub(super) fn configure_inspect(command: &mut Command, url: &str) -> Result<(), String> {
    match site_root(url) {
        Some("tiktok.com") => tiktok::configure_request(command),
        Some("douyin.com") => return douyin::configure(command, false, None),
        _ => {}
    }
    Ok(())
}

pub(super) async fn finish_download(url: &str, source: PathBuf) -> Result<PathBuf, String> {
    match site_root(url) {
        Some("bilibili.com" | "douyin.com") => compatible::make_compatible(source).await,
        _ => Ok(source),
    }
}

fn netscape_cookies(url: &str, cookies: &[BrowserCookie]) -> Result<String, String> {
    let root = site_root(url).ok_or("此站点暂不支持扩展 Cookie")?;
    if cookies.len() > 256 {
        return Err("当前站点 Cookie 数量过多".into());
    }
    let mut output = String::from("# Netscape HTTP Cookie File\r\n");
    for cookie in cookies {
        let domain = cookie.domain.trim_start_matches('.').to_ascii_lowercase();
        if domain != root
            && !domain.ends_with(&format!(".{root}"))
            && !(root == "x.com" && x::cookie_domain_allowed(&domain))
        {
            return Err("Cookie 域名与视频站点不符".into());
        }
        if !domain
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
            || !cookie.path.starts_with('/')
            || cookie.name.is_empty()
            || [&cookie.path, &cookie.name, &cookie.value]
                .iter()
                .any(|value| value.contains(['\r', '\n', '\t', '\0']))
        {
            return Err("Cookie 内容无效".into());
        }
        let expires = cookie
            .expiration_date
            .filter(|value| value.is_finite() && *value > 0.0)
            .map(|value| value as u64)
            .unwrap_or(0);
        let host = if cookie.host_only {
            domain
        } else {
            format!(".{domain}")
        };
        if cookie.http_only {
            output.push_str("#HttpOnly_");
        }
        output.push_str(&format!(
            "{host}\t{}\t{}\t{}\t{expires}\t{}\t{}\r\n",
            if cookie.host_only { "FALSE" } else { "TRUE" },
            cookie.path,
            if cookie.secure { "TRUE" } else { "FALSE" },
            cookie.name,
            cookie.value
        ));
        if output.len() > 128 * 1024 {
            return Err("当前站点 Cookie 数据过大".into());
        }
    }
    Ok(output)
}

pub(super) fn cookie_path(id: &str) -> PathBuf {
    data_path()
        .with_file_name("video-cookies")
        .join(format!("{id}.txt"))
}

pub(super) fn save_cookies(id: &str, url: &str, cookies: &[BrowserCookie]) -> Result<(), String> {
    if cookies.is_empty() {
        return Ok(());
    }
    let content = netscape_cookies(url, cookies)?;
    let path = cookie_path(id);
    fs::create_dir_all(path.parent().ok_or("Cookie 保存路径无效")?)
        .map_err(|e| format!("无法创建 Cookie 目录：{e}"))?;
    fs::write(&path, content).map_err(|e| format!("无法保存浏览器 Cookie：{e}"))
}

pub(super) fn remove_cookies(id: &str) {
    let _ = fs::remove_file(cookie_path(id));
}

fn summarize(data: &Value) -> Result<VideoPreview, String> {
    let item = data
        .get("entries")
        .and_then(Value::as_array)
        .and_then(|entries| entries.first())
        .unwrap_or(data);
    let title = item["title"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("视频没有标题")?;
    let mut dimensions = BTreeMap::<u32, Option<u32>>::new();
    if let Some(formats) = item["formats"].as_array() {
        for format in formats {
            if format["vcodec"].as_str() == Some("none") {
                continue;
            }
            if let Some(height) = format["height"].as_u64() {
                if (144..=4320).contains(&height) {
                    let width = format["width"].as_u64().and_then(|value| u32::try_from(value).ok());
                    dimensions.entry(height as u32).and_modify(|previous| {
                        if width > *previous { *previous = width; }
                    }).or_insert(width);
                }
            }
        }
    }
    let resolutions: Vec<_> = dimensions.into_iter().rev().take(16)
        .map(|(height, width)| VideoResolution { width, height }).collect();
    let qualities = resolutions.iter().map(|resolution| resolution.height).collect();
    Ok(VideoPreview {
        title: title.to_owned(),
        uploader: item["uploader"].as_str().map(str::to_owned),
        duration: item["duration"].as_u64(),
        site: item["extractor_key"]
            .as_str()
            .or_else(|| item["extractor"].as_str())
            .unwrap_or("视频")
            .to_owned(),
        qualities,
        resolutions,
    })
}

fn info_base() -> PathBuf {
    #[cfg(test)]
    { std::env::temp_dir().join("lsr-video-test") }
    #[cfg(not(test))]
    { data_path().parent().unwrap().to_owned() }
}

fn info_dir() -> PathBuf {
    info_base().join("video-info")
}

fn preview_info_path(id: &str) -> PathBuf {
    info_base().join("video-previews").join(format!("{id}.json"))
}

fn history_path(site: &str) -> PathBuf {
    info_base().join(format!("{site}-history.json"))
}

fn read_history(site: &str) -> Result<Vec<ToolHistoryEntry>, String> {
    let bytes = match fs::read(history_path(site)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("读取解析历史失败：{error}")),
    };
    serde_json::from_slice(&bytes).map_err(|error| format!("解析历史数据损坏：{error}"))
}

fn write_history(site: &str, entries: &[ToolHistoryEntry]) -> Result<(), String> {
    fs::create_dir_all(info_base()).map_err(|error| format!("保存解析历史失败：{error}"))?;
    let bytes = serde_json::to_vec(entries).map_err(|error| format!("保存解析历史失败：{error}"))?;
    fs::write(history_path(site), bytes).map_err(|error| format!("保存解析历史失败：{error}"))
}

pub(super) fn list_tool_history(site: &str) -> Result<Vec<ToolHistoryEntry>, String> {
    let _guard = HISTORY_LOCK.lock().unwrap();
    read_history(site)
}

pub(super) fn get_tool_history(site: &str, id: &str) -> Result<ToolHistoryEntry, String> {
    uuid::Uuid::parse_str(id).map_err(|_| "解析历史标识无效")?;
    list_tool_history(site)?.into_iter().find(|entry| entry.id == id)
        .ok_or_else(|| "解析历史不存在或已清理".into())
}

pub(super) fn remove_preview_info(id: &str) {
    if uuid::Uuid::parse_str(id).is_ok() {
        let _ = fs::remove_file(preview_info_path(id));
    }
}

pub(super) fn fresh_preview_info(id: &str) -> bool {
    if uuid::Uuid::parse_str(id).is_err() { return false; }
    fs::metadata(preview_info_path(id)).ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.elapsed().ok())
        .is_some_and(|age| age < Duration::from_secs(10 * 60))
}

pub(super) fn record_tool_history(site: &str, url: String, video: VideoPreview, preview_id: String) -> Result<ToolHistoryEntry, String> {
    let _guard = HISTORY_LOCK.lock().unwrap();
    let mut entries = read_history(site)?;
    let existing = entries.iter().position(|entry| entry.url == url)
        .map(|index| entries.remove(index));
    let entry = ToolHistoryEntry {
        id: existing.as_ref().map(|entry| entry.id.clone())
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
        url,
        video,
        preview_id,
        saved_at: now_ms(),
    };
    entries.insert(0, entry.clone());
    let old = if entries.len() > 100 { entries.split_off(100) } else { Vec::new() };
    write_history(site, &entries)?;
    if let Some(existing) = existing { remove_preview_info(&existing.preview_id); }
    for removed in old { remove_preview_info(&removed.preview_id); }
    Ok(entry)
}

pub(super) fn remove_tool_history(site: &str, id: Option<&str>) -> Result<(), String> {
    if let Some(id) = id { uuid::Uuid::parse_str(id).map_err(|_| "解析历史标识无效")?; }
    let _guard = HISTORY_LOCK.lock().unwrap();
    let mut entries = read_history(site)?;
    let mut removed = Vec::new();
    entries.retain(|entry| {
        if id.is_none_or(|id| id == entry.id) {
            removed.push(entry.preview_id.clone());
            false
        } else { true }
    });
    write_history(site, &entries)?;
    for preview_id in removed { remove_preview_info(&preview_id); }
    Ok(())
}

pub(super) fn job_info_path(id: &str) -> PathBuf {
    info_dir().join(format!("{id}.json"))
}

pub(super) fn fresh_job_info(id: &str) -> Option<PathBuf> {
    uuid::Uuid::parse_str(id).ok()?;
    let path = job_info_path(id);
    let age = fs::metadata(&path).ok()?.modified().ok()?.elapsed().ok()?;
    (age < Duration::from_secs(10 * 60)).then_some(path)
}

pub(super) fn remove_job_info(id: &str) {
    if uuid::Uuid::parse_str(id).is_ok() {
        let _ = fs::remove_file(job_info_path(id));
    }
}

pub(super) fn copy_preview_info(preview_id: &str, job_id: &str, url: &str) -> Result<(), String> {
    uuid::Uuid::parse_str(preview_id).map_err(|_| "解析结果标识无效")?;
    uuid::Uuid::parse_str(job_id).map_err(|_| "任务 ID 无效")?;
    let preview_path = preview_info_path(preview_id);
    let metadata = fs::metadata(&preview_path).map_err(|_| "解析结果已失效，请重新解析")?;
    let age = metadata.modified().ok().and_then(|time| time.elapsed().ok());
    if metadata.len() > 4 * 1024 * 1024 || age.is_none_or(|age| age >= Duration::from_secs(10 * 60)) {
        return Err("解析结果已过期，请重新解析".into());
    }
    let bytes = fs::read(&preview_path).map_err(|_| "无法读取解析结果")?;
    let info: Value = serde_json::from_slice(&bytes).map_err(|_| "解析结果格式无效")?;
    let matched = ["original_url", "webpage_url"].iter().any(|key| {
        info[*key].as_str().is_some_and(|source| source == url || source == canonical_url(url))
    });
    if !matched || !matches!(site_root(url), Some("douyin.com" | "tiktok.com" | "youtube.com" | "x.com")) {
        return Err("解析结果与视频链接不匹配，请重新解析".into());
    }
    fs::copy(preview_path, job_info_path(job_id)).map_err(|error| format!("无法保存解析结果：{error}"))?;
    Ok(())
}

async fn inspect_inner(url: &str, cookies: &[BrowserCookie], keep_info: bool) -> Result<(VideoPreview, Option<String>), String> {
    let url = canonical_url(url);
    let binary = tool("yt-dlp.exe", &AtomicBool::new(false)).await?;
    let javascript = tool("qjs.exe", &AtomicBool::new(false)).await?;
    let preview_id = uuid::Uuid::new_v4().to_string();
    save_cookies(&preview_id, &url, cookies)?;
    let cookie_file = cookie_path(&preview_id);
    let mut command = Command::new(binary);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    command.kill_on_drop(true).args([
        "--ignore-config",
        "--no-playlist",
        "--playlist-items",
        "1",
        "--skip-download",
        "--dump-single-json",
        "--no-warnings",
        "--socket-timeout",
        "10",
    ]);
    command
        .arg("--no-js-runtimes")
        .arg("--js-runtimes")
        .arg(format!("quickjs:{}", javascript.display()));
    if !cookies.is_empty() {
        command.arg("--cookies").arg(&cookie_file);
    }
    if let Err(error) = configure_inspect(&mut command, &url) {
        remove_cookies(&preview_id);
        return Err(error);
    }
    super::proxy::configure_ytdlp(&mut command);
    if keep_info && site_root(&url) == Some("youtube.com") {
        youtube::configure_anonymous_inspect(&mut command);
    }
    command.arg(&url);
    let result = match timeout(Duration::from_secs(45), command.output()).await {
        Ok(Ok(output)) if output.status.success() => {
            if output.stdout.len() > 4 * 1024 * 1024 {
                Err("视频信息过大，请使用单个视频链接".into())
            } else {
                serde_json::from_slice::<Value>(&output.stdout)
                    .map_err(|_| "视频信息格式错误".to_string())
                    .and_then(|mut data| {
                        if keep_info && site_root(&url) == Some("tiktok.com") {
                            tiktok::retain_clean_formats(&mut data)?;
                        }
                        let preview = summarize(&data)?;
                        if keep_info {
                            let parent = preview_info_path(&preview_id).parent().unwrap().to_owned();
                            fs::create_dir_all(&parent).map_err(|error| format!("无法保存解析结果：{error}"))?;
                            fs::create_dir_all(info_dir()).map_err(|error| format!("无法保存解析结果：{error}"))?;
                            if let Ok(entries) = fs::read_dir(&parent) {
                                for entry in entries.flatten() {
                                    let path = entry.path();
                                    let old = entry.metadata().ok().and_then(|meta| meta.modified().ok())
                                        .and_then(|time| time.elapsed().ok())
                                        .is_some_and(|age| age > Duration::from_secs(60 * 60));
                                    if old && path.file_stem().and_then(|name| name.to_str())
                                        .is_some_and(|name| uuid::Uuid::parse_str(name).is_ok()) {
                                        let _ = fs::remove_file(path);
                                    }
                                }
                            }
                            let cache = serde_json::to_vec(&data).map_err(|error| format!("无法保存解析结果：{error}"))?;
                            fs::write(preview_info_path(&preview_id), cache)
                                .map_err(|error| format!("无法保存解析结果：{error}"))?;
                        }
                        Ok((preview, keep_info.then(|| preview_id.clone())))
                    })
            }
        }
        Ok(Ok(output)) => {
            let error = String::from_utf8_lossy(&output.stderr);
            let message = error
                .lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("解析失败");
            Err(explain_error(&url, message)
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    if matches!(site_root(&url), Some("douyin.com" | "tiktok.com")) {
                        let label = if site_root(&url) == Some("douyin.com") { "抖音" } else { "TikTok" };
                        return format!("{label} 解析失败：{}。可能原因：链接失效、作品不公开、需要登录，或站点暂时限制访问。",
                            message.trim_start_matches("ERROR: ").chars().take(140).collect::<String>());
                    }
                    format!(
                        "视频解析失败：{}",
                        message.chars().take(300).collect::<String>()
                    )
                }))
        }
        Ok(Err(error)) => Err(format!("无法启动视频解析：{error}")),
        Err(_) => Err("视频解析超时，请检查网络或稍后重试".into()),
    };
    remove_cookies(&preview_id);
    result
}

pub(super) async fn inspect(url: &str, cookies: &[BrowserCookie]) -> Result<VideoPreview, String> {
    inspect_inner(url, cookies, false).await.map(|result| result.0)
}

pub(super) async fn inspect_douyin(url: &str) -> Result<(VideoPreview, String, String), String> {
    inspect_tool(url, "douyin.com").await
}

pub(super) async fn inspect_tiktok(url: &str) -> Result<(VideoPreview, String, String), String> {
    inspect_tool(url, "tiktok.com").await
}

pub(super) async fn inspect_youtube(url: &str) -> Result<(VideoPreview, String, String), String> {
    inspect_tool(url, "youtube.com").await
}

pub(super) async fn inspect_x(url: &str) -> Result<(VideoPreview, String, String), String> {
    inspect_tool(url, "x.com").await
}

async fn inspect_tool(url: &str, site: &str) -> Result<(VideoPreview, String, String), String> {
    let (preview, id) = inspect_inner(url, &[], true).await?;
    let id = id.expect("tool preview must have cached info");
    let resolved = fs::read(preview_info_path(&id)).ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|info| info["webpage_url"].as_str().map(str::to_owned))
        .filter(|source| site_root(source) == Some(site))
        .unwrap_or_else(|| url.to_owned());
    Ok((preview, id, resolved))
}

pub(super) fn preview_filename(video: &VideoPreview) -> String {
    sanitize_filename(&video.title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn douyin_share_text_extracts_link_without_trailing_words() {
        let text = "3.35 复制打开抖音，看看【云南蒋同学的作品】道路结冰请注意安全 https://v.douyin.com/YYNqXyY0RwU/ z@G.Vl EuS:/ :9pm 08/17";
        assert_eq!(douyin_share_url(text).unwrap(), "https://v.douyin.com/YYNqXyY0RwU/");
        assert_eq!(douyin_share_url("7711978010534538427").unwrap(), "https://www.douyin.com/video/7711978010534538427");
        assert!(douyin_share_url("只有文字的口令").is_err());
        assert!(douyin_share_url("https://example.com/video/123").is_err());
    }

    #[test]
    fn tiktok_share_text_and_clean_qualities() {
        assert_eq!(tiktok_share_url("分享作品 https://vt.tiktok.com/ZSGog8Bgk/ 复制打开 TikTok").unwrap(),
            "https://vt.tiktok.com/ZSGog8Bgk/");
        assert!(tiktok_share_url("https://example.com/tiktok.com/video").is_err());
        let mut info = serde_json::json!({"title":"Clip","formats":[
            {"format_id":"download_addr","format_note":"Download video, watermarked","vcodec":"h264","height":1920},
            {"format_id":"play_addr_h264","format_note":"Direct video","vcodec":"h264","height":1280},
            {"format_id":"audio","vcodec":"none"}]});
        tiktok::retain_clean_formats(&mut info).unwrap();
        assert_eq!(info["formats"].as_array().unwrap().len(), 1);
        assert_eq!(summarize(&info).unwrap().qualities, vec![1280]);
    }

    #[test]
    fn youtube_share_text_extracts_only_youtube_links() {
        assert_eq!(youtube_share_url("看看这个 https://www.youtube.com/watch?v=WqsgEsKzm00 分享给你").unwrap(),
            "https://www.youtube.com/watch?v=WqsgEsKzm00");
        assert_eq!(youtube_share_url("https://youtu.be/WqsgEsKzm00").unwrap(),
            "https://youtu.be/WqsgEsKzm00");
        assert!(youtube_share_url("https://youtube.com.example.com/watch?v=x").is_err());
        assert!(youtube_share_url("只有视频 ID").is_err());
    }

    #[test]
    fn tiktok_error_explains_region_and_access_limit() {
        let url = "https://vt.tiktok.com/ZSGog8Bgk/";
        let region = explain_error(url, "Video not available, status code 10231").unwrap();
        assert!(region.contains("10231") && region.contains("国家或地区"));
        let forbidden = explain_error(url, "HTTP Error 403: Forbidden").unwrap();
        assert!(forbidden.contains("403") && forbidden.contains("需要登录"));
    }

    #[test]
    fn douyin_error_explains_missing_or_restricted_work() {
        let url = "https://v.douyin.com/YYNqXyY0RwU/";
        let missing = explain_error(url, "Douyin returned no video detail").unwrap();
        assert!(missing.contains("视频不公开") && missing.contains("可能原因"));
        let blocked = explain_error(url, "HTTP Error 403: Forbidden").unwrap();
        assert!(blocked.contains("403") && blocked.contains("可能原因"));
        let cookies = explain_error(url, "Fresh cookies are needed").unwrap();
        assert!(cookies.contains("登录信息") && !cookies.contains("403"));
    }

    #[test]
    fn cookie_file_is_scoped_to_the_video_site() {
        let cookie = BrowserCookie {
            domain: ".youtube.com".into(),
            path: "/".into(),
            name: "SID".into(),
            value: "example".into(),
            secure: true,
            host_only: false,
            http_only: true,
            expiration_date: Some(2_000_000_000.0),
        };
        let text = netscape_cookies("https://youtu.be/abc", &[cookie.clone()]).unwrap();
        assert!(text.contains("#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t2000000000\tSID\texample"));
        assert!(netscape_cookies("https://example.com/a", &[cookie.clone()]).is_err());
        let mut wrong = cookie.clone();
        wrong.domain = ".tiktok.com".into();
        assert!(netscape_cookies("https://youtube.com/watch?v=x", &[wrong]).is_err());
        let x_cookie = BrowserCookie {
            domain: ".x.com".into(),
            ..cookie.clone()
        };
        let twitter_cookie = BrowserCookie {
            domain: ".twitter.com".into(),
            ..cookie.clone()
        };
        assert!(netscape_cookies(
            "https://x.com/user/status/2135458009702666748",
            &[x_cookie, twitter_cookie]
        )
        .is_ok());
    }

    #[test]
    fn preview_collects_real_video_resolutions() {
        let data = serde_json::json!({"title":"Clip","extractor_key":"YouTube","formats":[
            {"height":720,"vcodec":"avc1"},{"height":1080,"vcodec":"av01"},
            {"height":720,"vcodec":"av01"},{"height":0,"vcodec":"none"}]});
        assert_eq!(summarize(&data).unwrap().qualities, vec![1080, 720]);
    }

    #[test]
    fn x_preview_can_be_reused_by_download_task() {
        let preview_id = uuid::Uuid::new_v4().to_string();
        let job_id = uuid::Uuid::new_v4().to_string();
        let url = "https://x.com/halfxai/status/2136105369546207293";
        let path = preview_info_path(&preview_id);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, serde_json::to_vec(&serde_json::json!({"webpage_url":url})).unwrap()).unwrap();
        assert!(copy_preview_info(&preview_id, &job_id, url).is_ok());
        assert!(job_info_path(&job_id).exists());
        remove_preview_info(&preview_id);
        remove_job_info(&job_id);
    }

    #[test]
    fn douyin_history_can_be_reused_and_cleared() {
        let preview_id = uuid::Uuid::new_v4().to_string();
        let path = preview_info_path(&preview_id);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"cached result").unwrap();
        let url = format!("https://www.douyin.com/video/{}", now_ms());
        let video = VideoPreview {
            title: "测试作品".into(), uploader: None, duration: Some(10),
            site: "Douyin".into(), qualities: vec![1280],
            resolutions: vec![VideoResolution { width: Some(720), height: 1280 }],
        };
        let entry = record_tool_history("douyin", url.clone(), video, preview_id.clone()).unwrap();
        assert_eq!(get_tool_history("douyin", &entry.id).unwrap().url, url);
        assert!(fresh_preview_info(&preview_id));
        remove_tool_history("douyin", Some(&entry.id)).unwrap();
        assert!(get_tool_history("douyin", &entry.id).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn douyin_jingxuan_modal_becomes_video_url() {
        assert_eq!(
            canonical_url("https://www.douyin.com/jingxuan?modal_id=7711978010534538427"),
            "https://www.douyin.com/video/7711978010534538427"
        );
        assert_eq!(
            canonical_url("https://www.douyin.com/jingxuan?modal_id=invalid"),
            "https://www.douyin.com/jingxuan?modal_id=invalid"
        );
        assert_eq!(
            canonical_url("https://www.douyin.com/user/self?from_tab_name=main&modal_id=7720200935498603706&showSubTab=video&showTab=record"),
            "https://www.douyin.com/video/7720200935498603706"
        );
    }

    #[tokio::test]
    #[ignore = "requires access to a public Douyin video"]
    async fn public_douyin_preview_through_embedded_plugin() {
        let (preview, preview_id, resolved) = inspect_douyin(
            "https://v.douyin.com/YYNqXyY0RwU/",
        )
        .await
        .unwrap();
        assert!(!preview.title.is_empty());
        assert!(preview.qualities.contains(&1280));
        assert!(preview.resolutions.iter().any(|item| item.width == Some(720) && item.height == 1280));
        let job_id = uuid::Uuid::new_v4().to_string();
        copy_preview_info(&preview_id, &job_id, &resolved).unwrap();
        let binary = tool("yt-dlp.exe", &AtomicBool::new(false)).await.unwrap();
        let output = Command::new(binary).args([
            "--ignore-config", "--simulate", "--verbose", "-f",
            "best[height=1280][vcodec=h264]/best[height=1280]", "--print",
            "%(width)sx%(height)s", "--load-info-json",
        ]).arg(job_info_path(&job_id)).output().await.unwrap();
        remove_job_info(&job_id);
        let _ = fs::remove_file(preview_info_path(&preview_id));
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "720x1280");
        assert!(!String::from_utf8_lossy(&output.stderr).contains("Extracting URL"));
    }

    #[tokio::test]
    #[ignore = "requires a public video site"]
    async fn public_youtube_preview_through_yt_dlp() {
        let cookie = BrowserCookie {
            domain: ".youtube.com".into(),
            path: "/".into(),
            name: "LDM_TEST".into(),
            value: "synthetic".into(),
            secure: true,
            host_only: false,
            http_only: false,
            expiration_date: None,
        };
        let preview = inspect("https://www.youtube.com/watch?v=4QO1Io4IrOE", &[cookie])
            .await
            .unwrap();
        assert!(!preview.title.is_empty());
        assert!(!preview.qualities.is_empty());
    }
}
