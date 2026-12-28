use reqwest::header::{ACCEPT_ENCODING, CONTENT_RANGE, ETAG, IF_RANGE, LAST_MODIFIED, RANGE};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::State;
use tokio::io::AsyncWriteExt;

mod bridge;
#[cfg(not(target_os = "macos"))]
mod engine_install;
#[cfg(target_os = "macos")]
#[path = "engine_install_macos.rs"]
mod engine_install;
mod external;
mod license;
mod probe;
mod proxy;
mod segments;
pub mod single_instance;
mod speed;
mod throttle;
pub mod update;
mod video;

const MAX_CONNECTIONS: u8 = 64;

fn valid_connection_setting(connections: u8) -> bool {
    (1..=MAX_CONNECTIONS).contains(&connections)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Job {
    id: String,
    url: String,
    filename: String,
    directory: String,
    status: String,
    downloaded: u64,
    total: Option<u64>,
    speed: u64,
    error: Option<String>,
    etag: Option<String>,
    last_modified: Option<String>,
    #[serde(default = "default_connections")]
    connections: u8,
    #[serde(default)]
    segments: Vec<Segment>,
    #[serde(default)]
    active_connections: u32,
    #[serde(default = "default_kind")]
    kind: String,
    #[serde(default)]
    speed_limit_kib: u32,
    #[serde(default)]
    selected_files: Option<Vec<String>>,
    #[serde(default)]
    torrent_root_folder: Option<String>,
    #[serde(default)]
    video_quality: Option<u32>,
    #[serde(default)]
    created_at: Option<u64>,
    #[serde(default)]
    completed_at: Option<u64>,
    #[serde(default)]
    phase: String,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Clone, Serialize, Deserialize)]
struct Segment {
    start: u64,
    end: u64,
    downloaded: u64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppSettings {
    #[serde(default = "default_connections")]
    connections: u8,
    #[serde(default)]
    auto_connections: bool,
    #[serde(default = "default_max_active_jobs")]
    max_active_jobs: u8,
    #[serde(default)]
    speed_limit_kib: u32,
    #[serde(default)]
    default_directory: String,
    #[serde(default = "default_clipboard_monitoring")]
    clipboard_monitoring: bool,
    #[serde(default)]
    proxy: proxy::ProxySettings,
}

fn default_connections() -> u8 {
    8
}
fn migrate_connection_setting(connections: u8) -> u8 {
    if connections == 0 {
        default_connections()
    } else {
        connections
    }
}
fn default_kind() -> String {
    "http".into()
}
fn default_max_active_jobs() -> u8 {
    3
}
fn default_clipboard_monitoring() -> bool {
    true
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            connections: default_connections(),
            auto_connections: false,
            max_active_jobs: default_max_active_jobs(),
            speed_limit_kib: 0,
            default_directory: String::new(),
            clipboard_monitoring: default_clipboard_monitoring(),
            proxy: proxy::ProxySettings::default(),
        }
    }
}

impl Job {
    fn destination(&self) -> PathBuf {
        Path::new(&self.directory).join(&self.filename)
    }
    fn part_path(&self) -> PathBuf {
        Path::new(&self.directory).join(format!(".{}.{}.part", self.filename, self.id))
    }
}

struct Inner {
    jobs: Vec<Job>,
    workers: HashMap<String, Arc<AtomicBool>>,
    store_path: PathBuf,
    settings_path: PathBuf,
    settings: AppSettings,
}

#[derive(Clone)]
struct AppState(Arc<Mutex<Inner>>);

fn data_path() -> PathBuf {
    #[cfg(target_os = "macos")]
    let base = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir);
    #[cfg(not(target_os = "macos"))]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir());
    base.join("LSRDownload").join("jobs.json")
}

fn migrate_legacy_data(path: &Path) -> std::io::Result<()> {
    let Some(base) = path.parent().and_then(Path::parent) else {
        return Ok(());
    };
    let Some(new_dir) = path.parent() else {
        return Ok(());
    };
    for name in ["jobs.json", "settings.json", "bridge-token.txt"] {
        let destination = new_dir.join(name);
        if destination.exists() {
            continue;
        }
        for old_dir in ["LSR", "XiaziManager"] {
            let source = base.join(old_dir).join(name);
            if source.is_file() {
                fs::create_dir_all(new_dir)?;
                fs::copy(source, &destination)?;
                break;
            }
        }
    }
    Ok(())
}

fn downloads_dir() -> String {
    dirs::download_dir()
        .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Downloads")))
        .unwrap_or_else(std::env::temp_dir)
        .to_string_lossy()
        .to_string()
}

fn load_state() -> AppState {
    let path = data_path();
    if let Err(error) = migrate_legacy_data(&path) {
        eprintln!("LDM Fast data migration failed: {error}");
    }
    let settings_path = path.with_file_name("settings.json");
    let settings = fs::read(&settings_path)
        .ok()
        .and_then(|raw| serde_json::from_slice::<AppSettings>(&raw).ok())
        .filter(|s| {
            (s.connections == 0 || valid_connection_setting(s.connections))
                && (1..=8).contains(&s.max_active_jobs)
                && s.speed_limit_kib <= 1_048_576
        })
        .map(|mut s| {
            s.connections = migrate_connection_setting(s.connections);
            if s.proxy.url().is_err() { s.proxy = proxy::ProxySettings::default(); }
            s
        })
        .unwrap_or_default();
    proxy::set_current(settings.proxy.clone());
    let mut jobs: Vec<Job> = fs::read(&path)
        .ok()
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or_default();
    for job in &mut jobs {
        if job.status == "downloading" || job.status == "pausing" {
            job.status = "paused".into();
        }
        job.speed = 0;
        job.active_connections = 0;
    }
    AppState(Arc::new(Mutex::new(Inner {
        jobs,
        workers: HashMap::new(),
        store_path: path,
        settings_path,
        settings,
    })))
}

fn persist(inner: &Inner) -> Result<(), String> {
    if let Some(parent) = inner.store_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = inner.store_path.with_extension("json.tmp");
    let data = serde_json::to_vec_pretty(&inner.jobs).map_err(|e| e.to_string())?;
    fs::write(&tmp, data).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &inner.store_path).map_err(|e| e.to_string())
}

fn persist_settings(inner: &Inner) -> Result<(), String> {
    if let Some(parent) = inner.settings_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = inner.settings_path.with_extension("json.tmp");
    fs::write(
        &tmp,
        serde_json::to_vec_pretty(&inner.settings).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    fs::rename(tmp, &inner.settings_path).map_err(|e| e.to_string())
}

fn mutate_job(state: &AppState, id: &str, f: impl FnOnce(&mut Job)) {
    let mut inner = state.0.lock().unwrap();
    if let Some(job) = inner.jobs.iter_mut().find(|j| j.id == id) {
        f(job);
        let _ = persist(&inner);
    }
}

fn sanitize_filename(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches(['.', ' ']);
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "download.bin".into()
    } else {
        cleaned.chars().take(180).collect()
    }
}

fn unique_filename(directory: &Path, name: &str, jobs: &[Job]) -> String {
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("download");
    let ext = Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| format!(".{s}"))
        .unwrap_or_default();
    for i in 0..10_000 {
        let candidate = if i == 0 {
            name.to_string()
        } else {
            format!("{stem} ({i}){ext}")
        };
        let occupied = directory.join(&candidate).exists()
            || jobs.iter().any(|j| {
                j.directory == directory.to_string_lossy()
                    && j.filename.eq_ignore_ascii_case(&candidate)
            });
        if !occupied {
            return candidate;
        }
    }
    format!("{}-{name}", uuid::Uuid::new_v4())
}

#[tauri::command]
fn default_directory(state: State<'_, AppState>) -> String {
    effective_directory(&state.0.lock().unwrap().settings)
}

fn effective_directory(settings: &AppSettings) -> String {
    if settings.default_directory.trim().is_empty() {
        downloads_dir()
    } else {
        settings.default_directory.clone()
    }
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.0.lock().unwrap().settings.clone()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ComponentStatus {
    name: &'static str,
    installed: bool,
    outdated: bool,
}

#[tauri::command]
async fn component_status() -> Vec<ComponentStatus> {
    tauri::async_runtime::spawn_blocking(|| {
        ["rqbit.exe", "yt-dlp.exe", "ffmpeg.exe"]
            .into_iter()
            .map(|name| {
                let installed = engine_install::installed(name).unwrap_or(false);
                ComponentStatus { name, installed, outdated: !installed && engine_install::outdated(name) }
            })
            .collect()
    }).await.unwrap_or_default()
}

#[tauri::command]
async fn install_component(name: String) -> Result<(), String> {
    if !matches!(name.as_str(), "rqbit.exe" | "yt-dlp.exe" | "ffmpeg.exe") {
        return Err("下载引擎名称无效".into());
    }
    engine_install::tool(&name, &AtomicBool::new(false)).await?;
    Ok(())
}

#[tauri::command]
fn save_settings(
    state: State<'_, AppState>,
    connections: u8,
    auto_connections: bool,
    max_active_jobs: u8,
    speed_limit_kib: u32,
    default_directory: String,
    clipboard_monitoring: bool,
    proxy: proxy::ProxySettings,
) -> Result<AppSettings, String> {
    if !valid_connection_setting(connections) {
        return Err("下载连接数必须在 1 到 64 之间".into());
    }
    if !(1..=8).contains(&max_active_jobs) {
        return Err("同时运行任务数必须在 1 到 8 之间".into());
    }
    if speed_limit_kib > 1_048_576 {
        return Err("限速值过大".into());
    }
    proxy.url()?;
    let default_directory = default_directory.trim();
    if !default_directory.is_empty() {
        let path = Path::new(default_directory);
        if !path.is_absolute() {
            return Err("全局下载目录必须是绝对路径".into());
        }
        fs::create_dir_all(path).map_err(|e| format!("无法创建全局下载目录：{e}"))?;
    }
    let mut inner = state.0.lock().unwrap();
    inner.settings.connections = connections;
    inner.settings.auto_connections = auto_connections;
    inner.settings.max_active_jobs = max_active_jobs;
    inner.settings.speed_limit_kib = speed_limit_kib;
    inner.settings.default_directory = default_directory.to_owned();
    inner.settings.clipboard_monitoring = clipboard_monitoring;
    inner.settings.proxy = proxy.clone();
    persist_settings(&inner)?;
    proxy::set_current(proxy);
    let settings = inner.settings.clone();
    drop(inner);
    schedule_queued(&state);
    Ok(settings)
}

#[tauri::command]
fn bridge_info(bridge: State<'_, bridge::BridgeState>) -> bridge::BridgeInfo {
    bridge::BridgeInfo {
        port: bridge::PORT,
        token: bridge.token.clone(),
        online: bridge.online.load(Ordering::SeqCst),
    }
}

#[tauri::command]
fn list_downloads(state: State<'_, AppState>) -> Vec<Job> {
    state.0.lock().unwrap().jobs.clone()
}

#[tauri::command]
async fn inspect_download(
    url: String,
    kind: Option<String>,
) -> Result<probe::DownloadPreview, String> {
    probe::inspect(&url, kind.as_deref()).await
}

#[tauri::command]
async fn inspect_clipboard(url: String) -> Option<probe::DownloadPreview> {
    probe::inspect_clipboard(&url).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DouyinToolPreview {
    url: String,
    video: video::VideoPreview,
    preview_id: String,
    history_id: String,
}

#[tauri::command]
async fn inspect_douyin(input: String) -> Result<DouyinToolPreview, String> {
    let url = video::douyin_share_url(&input)?;
    let (video, preview_id, url) = video::inspect_douyin(&url).await?;
    let entry = video::record_tool_history("douyin", url.clone(), video.clone(), preview_id.clone())?;
    Ok(DouyinToolPreview { url, video, preview_id, history_id: entry.id })
}

#[tauri::command]
async fn inspect_tiktok(input: String) -> Result<DouyinToolPreview, String> {
    let url = video::tiktok_share_url(&input)?;
    let (video, preview_id, url) = video::inspect_tiktok(&url).await?;
    let entry = video::record_tool_history("tiktok", url.clone(), video.clone(), preview_id.clone())?;
    Ok(DouyinToolPreview { url, video, preview_id, history_id: entry.id })
}

#[tauri::command]
async fn inspect_youtube(input: String) -> Result<DouyinToolPreview, String> {
    let url = video::youtube_share_url(&input)?;
    let (video, preview_id, url) = video::inspect_youtube(&url).await?;
    let entry = video::record_tool_history("youtube", url.clone(), video.clone(), preview_id.clone())?;
    Ok(DouyinToolPreview { url, video, preview_id, history_id: entry.id })
}

#[tauri::command]
async fn inspect_x(input: String) -> Result<DouyinToolPreview, String> {
    let url = video::x_share_url(&input)?;
    let (video, preview_id, url) = video::inspect_x(&url).await?;
    let entry = video::record_tool_history("x", url.clone(), video.clone(), preview_id.clone())?;
    Ok(DouyinToolPreview { url, video, preview_id, history_id: entry.id })
}

#[tauri::command]
fn list_douyin_history() -> Result<Vec<video::ToolHistoryEntry>, String> {
    video::list_tool_history("douyin")
}

#[tauri::command]
fn list_tiktok_history() -> Result<Vec<video::ToolHistoryEntry>, String> {
    video::list_tool_history("tiktok")
}

#[tauri::command]
fn list_youtube_history() -> Result<Vec<video::ToolHistoryEntry>, String> {
    video::list_tool_history("youtube")
}

#[tauri::command]
fn list_x_history() -> Result<Vec<video::ToolHistoryEntry>, String> {
    video::list_tool_history("x")
}

#[tauri::command]
fn remove_douyin_history(id: Option<String>) -> Result<(), String> {
    video::remove_tool_history("douyin", id.as_deref())
}

#[tauri::command]
fn remove_tiktok_history(id: Option<String>) -> Result<(), String> {
    video::remove_tool_history("tiktok", id.as_deref())
}

#[tauri::command]
fn remove_youtube_history(id: Option<String>) -> Result<(), String> {
    video::remove_tool_history("youtube", id.as_deref())
}

#[tauri::command]
fn remove_x_history(id: Option<String>) -> Result<(), String> {
    video::remove_tool_history("x", id.as_deref())
}

#[tauri::command]
async fn add_douyin_history_download(
    state: State<'_, AppState>, history_id: String, filename: Option<String>, directory: Option<String>, video_quality: Option<u32>,
) -> Result<Job, String> {
    add_tool_history_download(state, "douyin", history_id, filename, directory, video_quality).await
}

#[tauri::command]
async fn add_tiktok_history_download(
    state: State<'_, AppState>, history_id: String, filename: Option<String>, directory: Option<String>, video_quality: Option<u32>,
) -> Result<Job, String> {
    add_tool_history_download(state, "tiktok", history_id, filename, directory, video_quality).await
}

#[tauri::command]
async fn add_youtube_history_download(
    state: State<'_, AppState>, history_id: String, filename: Option<String>, directory: Option<String>, video_quality: Option<u32>,
) -> Result<Job, String> {
    add_tool_history_download(state, "youtube", history_id, filename, directory, video_quality).await
}

#[tauri::command]
async fn add_x_history_download(
    state: State<'_, AppState>, history_id: String, filename: Option<String>, directory: Option<String>, video_quality: Option<u32>,
) -> Result<Job, String> {
    add_tool_history_download(state, "x", history_id, filename, directory, video_quality).await
}

async fn add_tool_history_download(
    state: State<'_, AppState>,
    site: &str,
    history_id: String,
    filename: Option<String>,
    directory: Option<String>,
    video_quality: Option<u32>,
) -> Result<Job, String> {
    if !license::activated() { return Err("请先激活 LDM Fast".into()); }
    let mut entry = video::get_tool_history(site, &history_id)?;
    if !video::fresh_preview_info(&entry.preview_id) {
        let (video, preview_id, url) = match site {
            "douyin" => video::inspect_douyin(&entry.url).await?,
            "tiktok" => video::inspect_tiktok(&entry.url).await?,
            "youtube" => video::inspect_youtube(&entry.url).await?,
            "x" => video::inspect_x(&entry.url).await?,
            _ => return Err("视频工具无效".into()),
        };
        entry = video::record_tool_history(site, url, video, preview_id)?;
    }
    if video_quality.is_some_and(|quality| !entry.video.qualities.contains(&quality)) {
        return Err("该清晰度已不可用，请在解析历史中重新选择".into());
    }
    create_download(
        &state,
        entry.url,
        filename.or_else(|| Some(entry.video.title)),
        directory,
        None,
        Some("video".into()),
        None,
        None,
        video_quality,
        Some(entry.preview_id),
        Vec::new(),
    )
}

#[tauri::command]
fn add_download(
    state: State<'_, AppState>,
    url: String,
    filename: Option<String>,
    directory: Option<String>,
    connections: Option<u8>,
    kind: Option<String>,
    selected_files: Option<Vec<String>>,
    torrent_root_folder: Option<String>,
    video_quality: Option<u32>,
    preview_id: Option<String>,
) -> Result<Job, String> {
    if !license::activated() { return Err("请先激活 LDM Fast".into()); }
    create_download(
        &state,
        url,
        filename,
        directory,
        connections,
        kind,
        selected_files,
        torrent_root_folder,
        video_quality,
        preview_id,
        Vec::new(),
    )
}

fn create_download(
    state: &AppState,
    url: String,
    filename: Option<String>,
    directory: Option<String>,
    _connections: Option<u8>,
    kind: Option<String>,
    selected_files: Option<Vec<String>>,
    torrent_root_folder: Option<String>,
    video_quality: Option<u32>,
    preview_id: Option<String>,
    cookies: Vec<video::BrowserCookie>,
) -> Result<Job, String> {
    #[cfg(not(test))]
    if !license::activated() { return Err("请先激活 LDM Fast".into()); }
    let normalized = video::canonical_url(url.trim());
    let source = normalized.as_str();
    let kind = classify_download(source, kind.as_deref())?;
    if video_quality.is_some_and(|quality| kind != "video" || !(144..=4320).contains(&quality)) {
        return Err("视频画质设置无效".into());
    }
    if let Some(files) = &selected_files {
        if kind != "torrent"
            || files.is_empty()
            || files.len() > 10_000
            || files
                .iter()
                .any(|name| name.is_empty() || name.len() > 4096)
            || files
                .iter()
                .map(|name| name.len().saturating_mul(2).saturating_add(1))
                .sum::<usize>()
                > 16_000
        {
            return Err("BT 文件选择无效".into());
        }
    }
    if let Some(root) = &torrent_root_folder {
        if kind != "torrent" || root.is_empty() || root == "." || root == ".."
            || root.contains('/') || root.contains('\\') || root.len() > 255 {
            return Err("BT 根目录无效".into());
        }
    }
    let parsed = if kind == "torrent" && Path::new(source).is_absolute() {
        if !Path::new(source).is_file() || !source.to_ascii_lowercase().ends_with(".torrent") {
            return Err("请选择存在的 .torrent 文件".into());
        }
        None
    } else {
        let parsed = reqwest::Url::parse(source).map_err(|e| format!("链接无效：{e}"))?;
        if kind == "torrent" {
            if !matches!(parsed.scheme(), "magnet" | "http" | "https") {
                return Err("BT 任务需要磁力链或 .torrent 链接".into());
            }
        } else if !matches!(parsed.scheme(), "http" | "https") {
            return Err("目前只支持 HTTP/HTTPS 链接".into());
        }
        Some(parsed)
    };
    let configured_dir = effective_directory(&state.0.lock().unwrap().settings);
    let dir = directory
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(configured_dir);
    let dir = PathBuf::from(dir.trim());
    if !dir.is_absolute() {
        return Err("保存目录必须是绝对路径".into());
    }
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建保存目录：{e}"))?;
    let from_url = if kind == "torrent" {
        parsed
            .as_ref()
            .and_then(|p| {
                p.query_pairs()
                    .find(|(k, _)| k == "dn")
                    .map(|(_, v)| v.into_owned())
            })
            .or_else(|| {
                parsed
                    .as_ref()
                    .filter(|p| p.scheme() == "magnet")
                    .and_then(|p| {
                        p.query_pairs().find(|(k, _)| k == "xt").map(|(_, v)| {
                            format!(
                                "BT-{}",
                                v.trim_start_matches("urn:btih:")
                                    .chars()
                                    .take(12)
                                    .collect::<String>()
                            )
                        })
                    })
            })
            .or_else(|| {
                parsed.as_ref().and_then(|p| {
                    p.path_segments()
                        .and_then(|mut s| s.next_back())
                        .map(str::to_owned)
                })
            })
            .or_else(|| {
                Path::new(source)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(str::to_owned)
            })
            .map(|s| s.strip_suffix(".torrent").unwrap_or(&s).to_owned())
            .unwrap_or_else(|| "BT 任务".into())
    } else if kind == "video" {
        "视频下载".into()
    } else {
        parsed
            .as_ref()
            .and_then(|p| {
                p.path_segments()
                    .and_then(|mut s| s.next_back())
                    .map(str::to_owned)
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "download.bin".into())
    };
    let name = sanitize_filename(
        filename
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&from_url),
    );
    let mut inner = state.0.lock().unwrap();
    let name = unique_filename(&dir, &name, &inner.jobs);
    let job = Job {
        id: uuid::Uuid::new_v4().to_string(),
        url: parsed
            .map(|p| p.to_string())
            .unwrap_or_else(|| source.to_owned()),
        filename: name,
        directory: dir.to_string_lossy().to_string(),
        status: "queued".into(),
        downloaded: 0,
        total: None,
        speed: 0,
        error: None,
        etag: None,
        last_modified: None,
        connections: if inner.settings.auto_connections {
            0
        } else {
            inner.settings.connections
        },
        segments: Vec::new(),
        active_connections: 0,
        kind,
        speed_limit_kib: inner.settings.speed_limit_kib,
        selected_files,
        torrent_root_folder,
        video_quality,
        created_at: Some(now_ms()),
        completed_at: None,
        phase: String::new(),
    };
    if let Some(preview_id) = preview_id {
        if job.kind != "video" {
            return Err("仅视频任务可以使用解析结果".into());
        }
        video::copy_preview_info(&preview_id, &job.id, &job.url)?;
    }
    if !cookies.is_empty() {
        if job.kind != "video" {
            video::remove_job_info(&job.id);
            return Err("仅视频任务可以使用浏览器 Cookie".into());
        }
        if let Err(error) = video::save_cookies(&job.id, &job.url, &cookies) {
            video::remove_job_info(&job.id);
            return Err(error);
        }
    }
    inner.jobs.insert(0, job.clone());
    if let Err(error) = persist(&inner) {
        video::remove_cookies(&job.id);
        video::remove_job_info(&job.id);
        return Err(error);
    }
    drop(inner);
    schedule_queued(state);
    Ok(job)
}

fn classify_download(source: &str, chosen: Option<&str>) -> Result<String, String> {
    let automatic = chosen.unwrap_or("auto") == "auto";
    let kind = if automatic {
        let lower = source.to_ascii_lowercase();
        if lower.starts_with("magnet:")
            || lower.split('?').next().unwrap_or("").ends_with(".torrent")
        {
            "torrent"
        } else if lower.split('?').next().unwrap_or("").ends_with(".m3u8")
            || lower.split('?').next().unwrap_or("").ends_with(".mpd")
        {
            "video"
        } else if reqwest::Url::parse(source)
            .ok()
            .and_then(|u| u.host_str().map(str::to_owned))
            .map(|host| {
                [
                    "youtube.com",
                    "youtu.be",
                    "bilibili.com",
                    "b23.tv",
                    "vimeo.com",
                    "douyin.com",
                    "tiktok.com",
                    "x.com",
                    "twitter.com",
                ]
                .iter()
                .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
            })
            .unwrap_or(false)
        {
            "video"
        } else {
            "http"
        }
    } else {
        chosen.unwrap_or("http")
    };
    if !matches!(kind, "http" | "torrent" | "video") {
        return Err("下载模式无效".into());
    }
    if source.is_empty() {
        return Err("请输入下载链接".into());
    }
    Ok(kind.into())
}

fn start_worker(state: &AppState, id: &str) -> Result<(), String> {
    let mut inner = state.0.lock().unwrap();
    if inner.workers.contains_key(id) {
        return Err("任务仍在运行".into());
    }
    let job = inner
        .jobs
        .iter_mut()
        .find(|j| j.id == id)
        .ok_or("任务不存在")?;
    if job.status != "queued" {
        return Err("任务未在队列中".into());
    }
    job.status = "downloading".into();
    job.error = None;
    job.phase = if job.kind == "video" && video::fresh_job_info(&job.id).is_some() {
        "下载中"
    } else if job.kind == "video" {
        "解析中"
    } else {
        "连接中"
    }
    .into();
    job.active_connections = u32::from(job.kind == "http");
    let job = job.clone();
    let stop = Arc::new(AtomicBool::new(false));
    inner.workers.insert(id.to_string(), stop.clone());
    persist(&inner)?;
    drop(inner);
    let state = state.clone();
    tauri::async_runtime::spawn(async move {
        let result = download(&state, &job, &stop).await;
        let mut inner = state.0.lock().unwrap();
        inner.workers.remove(&job.id);
        if let Some(current) = inner.jobs.iter_mut().find(|j| j.id == job.id) {
            current.speed = 0;
            current.active_connections = 0;
            match result {
                Ok(DownloadResult::Completed) => {
                    current.status = "completed".into();
                    current.error = None;
                    current.phase.clear();
                    current.completed_at = Some(now_ms());
                }
                Ok(DownloadResult::Paused) => {
                    current.status = "paused".into();
                    current.phase.clear();
                }
                Err(e) => {
                    current.status = "error".into();
                    current.error = Some(e);
                    current.phase.clear();
                }
            }
        }
        let _ = persist(&inner);
        drop(inner);
        schedule_queued(&state);
    });
    Ok(())
}

#[tauri::command]
fn resume_download(state: State<'_, AppState>, id: String) -> Result<(), String> {
    #[cfg(not(test))]
    if !license::activated() { return Err("请先激活 LDM Fast".into()); }
    let mut inner = state.0.lock().unwrap();
    let job = inner
        .jobs
        .iter_mut()
        .find(|j| j.id == id)
        .ok_or("任务不存在")?;
    if !matches!(job.status.as_str(), "paused" | "error") {
        return Err("任务不能继续".into());
    }
    job.status = "queued".into();
    job.error = None;
    job.phase.clear();
    persist(&inner)?;
    drop(inner);
    schedule_queued(&state);
    Ok(())
}

#[tauri::command]
async fn replace_download_url(state: State<'_, AppState>, id: String, url: String) -> Result<(), String> {
    #[cfg(not(test))]
    if !license::activated() { return Err("请先激活 LDM Fast".into()); }
    let url = url.trim();
    let parsed = reqwest::Url::parse(url).map_err(|e| format!("链接无效：{e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("请输入 HTTP 或 HTTPS 下载链接".into());
    }
    let job = {
        let inner = state.0.lock().unwrap();
        let job = inner.jobs.iter().find(|j| j.id == id).ok_or("任务不存在")?;
        if job.kind != "http" || !matches!(job.status.as_str(), "paused" | "error") {
            return Err("只有暂停或失败的普通文件任务可以更换链接".into());
        }
        job.clone()
    };
    let part_size = tokio::fs::metadata(job.part_path()).await.ok().map(|m| m.len());
    if !job.segments.is_empty() && part_size != job.total {
        return Err("分段临时文件缺失或长度不符，无法安全续传".into());
    }
    if job.segments.is_empty() && job.downloaded > 0 && part_size.unwrap_or(0) < job.downloaded {
        return Err("临时文件缺失或长度不足，无法安全续传".into());
    }
    let client = proxy::client_builder()
        .connect_timeout(Duration::from_secs(30))
        .build().map_err(|e| e.to_string())?;
    let response = client.get(url).header(ACCEPT_ENCODING, "identity")
        .header(RANGE, "bytes=0-0").send().await
        .map_err(|e| format!("验证新链接失败：{e}"))?;
    if response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        return Err(format!("新链接无法分段续传（HTTP {}），请获取同一文件的新下载链接", response.status()));
    }
    let range = response.headers().get(CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(segments::content_range);
    let Some((0, 0, total)) = range else {
        return Err("新链接没有返回有效的文件大小和分段范围".into());
    };
    if job.total.is_some_and(|old| old != total) {
        return Err("新链接的文件大小与原任务不同，已保留原有数据".into());
    }
    let header = response.headers();
    let new_etag = header.get(ETAG).and_then(|v| v.to_str().ok());
    let new_modified = header.get(LAST_MODIFIED).and_then(|v| v.to_str().ok());
    if job.downloaded > 0 {
        let same_version = if let Some(old) = job.etag.as_deref().filter(|tag| !tag.starts_with("W/")) {
            new_etag == Some(old)
        } else if let Some(old) = job.last_modified.as_deref() {
            new_modified == Some(old)
        } else {
            false
        };
        if !same_version {
            return Err("新链接的文件版本标识与原任务不同，已保留原有数据".into());
        }
    }
    let mut inner = state.0.lock().unwrap();
    let current = inner.jobs.iter_mut().find(|j| j.id == id).ok_or("任务不存在")?;
    if current.url != job.url || !matches!(current.status.as_str(), "paused" | "error") {
        return Err("任务状态已变化，请重新操作".into());
    }
    current.url = url.to_owned();
    current.status = "queued".into();
    current.error = None;
    current.phase.clear();
    persist(&inner)?;
    drop(inner);
    schedule_queued(&state);
    Ok(())
}

fn schedule_queued(state: &AppState) {
    #[cfg(not(test))]
    if !license::activated() { return; }
    loop {
        let next = {
            let inner = state.0.lock().unwrap();
            if inner.workers.len() >= inner.settings.max_active_jobs as usize {
                return;
            }
            inner
                .jobs
                .iter()
                .rev()
                .find(|j| j.status == "queued")
                .map(|j| j.id.clone())
        };
        let Some(id) = next else {
            return;
        };
        if start_worker(state, &id).is_err() {
            return;
        }
    }
}

#[tauri::command]
fn pause_download(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let mut inner = state.0.lock().unwrap();
    if let Some(job) = inner
        .jobs
        .iter_mut()
        .find(|j| j.id == id && j.status == "queued")
    {
        job.status = "paused".into();
        return persist(&inner);
    }
    let stop = inner.workers.get(&id).ok_or("任务未在运行")?.clone();
    stop.store(true, Ordering::SeqCst);
    if let Some(job) = inner.jobs.iter_mut().find(|j| j.id == id) {
        job.status = "pausing".into();
    }
    persist(&inner)
}

#[tauri::command]
fn pause_all_downloads(state: State<'_, AppState>) -> Result<usize, String> {
    pause_all_jobs(&state)
}

fn pause_all_jobs(state: &AppState) -> Result<usize, String> {
    let mut inner = state.0.lock().unwrap();
    let stops = inner.workers.clone();
    let mut count = 0;
    for job in &mut inner.jobs {
        if job.status == "queued" {
            job.status = "paused".into();
            count += 1;
        } else if job.status == "downloading" {
            if let Some(stop) = stops.get(&job.id) {
                stop.store(true, Ordering::SeqCst);
                job.status = "pausing".into();
                count += 1;
            }
        }
    }
    if count > 0 {
        persist(&inner)?;
    }
    Ok(count)
}

#[cfg(windows)]
fn shell_open(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;

    let verb: Vec<u16> = "open\0".encode_utf16().collect();
    let target: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    } as isize;
    if result <= 32 {
        return Err(format!("打开失败：Windows 错误 {result}"));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn shell_open(path: &Path) -> Result<(), String> {
    std::process::Command::new("open")
        .arg(path)
        .spawn()
        .map_err(|e| format!("打开失败：{e}"))?;
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn shell_open(path: &Path) -> Result<(), String> {
    std::process::Command::new("xdg-open")
        .arg(path)
        .spawn()
        .map_err(|e| format!("打开失败：{e}"))?;
    Ok(())
}

#[tauri::command]
fn open_download(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let path = {
        let inner = state.0.lock().unwrap();
        let job = inner
            .jobs
            .iter()
            .find(|job| job.id == id)
            .ok_or("任务不存在")?;
        if job.status != "completed" {
            return Err("文件尚未下载完成".into());
        }
        job.destination()
    };
    if !path.exists() {
        return Err("下载文件不存在".into());
    }
    shell_open(&path)
}

#[tauri::command]
fn open_download_folder(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let path = {
        let inner = state.0.lock().unwrap();
        let job = inner
            .jobs
            .iter()
            .find(|job| job.id == id)
            .ok_or("任务不存在")?;
        let destination = job.destination();
        if destination.is_dir() {
            destination
        } else {
            PathBuf::from(&job.directory)
        }
    };
    if !path.is_dir() {
        return Err("保存文件夹不存在".into());
    }
    shell_open(&path)
}

#[tauri::command]
fn remove_download(
    state: State<'_, AppState>,
    id: String,
    delete_files: bool,
) -> Result<(), String> {
    remove_job(&state, id, delete_files)
}

fn remove_job(state: &AppState, id: String, delete_files: bool) -> Result<(), String> {
    let mut inner = state.0.lock().unwrap();
    if inner.workers.contains_key(&id) {
        return Err("请先暂停任务".into());
    }
    let pos = inner
        .jobs
        .iter()
        .position(|j| j.id == id)
        .ok_or("任务不存在")?;
    if delete_files {
        let job = &inner.jobs[pos];
        if job.status == "completed" {
            let filename = Path::new(&job.filename);
            if filename.components().count() != 1 || filename.file_name().is_none() {
                return Err("保存文件名无效，无法安全删除本地文件".into());
            }
            let destination = job.destination();
            if inner
                .jobs
                .iter()
                .any(|other| other.id != id && other.destination() == destination)
            {
                return Err("其他任务也使用此保存路径，无法删除本地文件".into());
            }
            if job.kind == "torrent" {
                match fs::remove_dir_all(destination) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(format!("无法删除本地文件夹：{e}")),
                }
            } else {
                match fs::remove_file(destination) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(format!("无法删除本地文件：{e}")),
                }
            }
        } else if job.kind == "http" {
            match fs::remove_file(job.part_path()) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("无法删除临时文件：{e}")),
            }
        } else {
            external::remove_staging(job)?;
        }
    }
    video::remove_cookies(&id);
    video::remove_job_info(&id);
    inner.jobs.remove(pos);
    persist(&inner)
}

#[derive(Debug)]
enum DownloadResult {
    Completed,
    Paused,
}

async fn download(
    state: &AppState,
    job: &Job,
    stop: &Arc<AtomicBool>,
) -> Result<DownloadResult, String> {
    if job.kind != "http" {
        return external::download_external(state, job, stop).await;
    }
    if !job.segments.is_empty() {
        return segments::download_segments(state, job, stop).await;
    }
    if job.connections != 1 && !job.part_path().exists() {
        if let Some(prepared) = segments::prepare_segments(state, job).await? {
            return segments::download_segments(state, &prepared, stop).await;
        }
    }
    download_single(state, job, stop).await
}

async fn download_single(
    state: &AppState,
    job: &Job,
    stop: &AtomicBool,
) -> Result<DownloadResult, String> {
    let limiter = throttle::RateLimiter::new(job.speed_limit_kib);
    let client = proxy::client_builder()
        .connect_timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let part = job.part_path();
    let mut offset = tokio::fs::metadata(&part)
        .await
        .map(|m| m.len())
        .unwrap_or(0);
    let validator = job
        .etag
        .as_deref()
        .filter(|tag| !tag.starts_with("W/"))
        .or(job.last_modified.as_deref());
    // A server may replace the file between requests. Without a validator,
    // starting over is safer than appending bytes from a different version.
    if validator.is_none() {
        offset = 0;
    }
    let mut request = client.get(&job.url).header(ACCEPT_ENCODING, "identity");
    if offset > 0 {
        request = request.header(RANGE, format!("bytes={offset}-"));
        if let Some(tag) = validator {
            request = request.header(IF_RANGE, tag);
        }
    }
    let mut response = request.send().await.map_err(|e| format!("连接失败：{e}"))?;
    if response.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE && offset > 0 {
        offset = 0;
        response = client
            .get(&job.url)
            .header(ACCEPT_ENCODING, "identity")
            .send()
            .await
            .map_err(|e| format!("重新连接失败：{e}"))?;
    }
    if !response.status().is_success() {
        return Err(format!("服务器返回 HTTP {}", response.status()));
    }
    mutate_job(state, &job.id, |current| current.phase = "下载中".into());
    if response.status() == reqwest::StatusCode::PARTIAL_CONTENT {
        let start = response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.strip_prefix("bytes "))
            .and_then(|s| s.split('-').next())
            .and_then(|s| s.parse::<u64>().ok());
        if start != Some(offset) {
            return Err("服务器返回了错误的续传位置".into());
        }
    } else if offset > 0 {
        offset = 0;
    }
    let total = if response.status() == reqwest::StatusCode::PARTIAL_CONTENT {
        response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.rsplit('/').next())
            .and_then(|s| s.parse::<u64>().ok())
    } else {
        response.content_length()
    };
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
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .open(&part)
        .await
        .map_err(|e| e.to_string())?;
    if offset == 0 {
        file.set_len(0).await.map_err(|e| e.to_string())?;
    }
    file.seek(std::io::SeekFrom::Start(offset))
        .await
        .map_err(|e| e.to_string())?;
    mutate_job(state, &job.id, |j| {
        j.downloaded = offset;
        j.total = total;
        j.etag = etag;
        j.last_modified = last_modified;
    });
    let mut downloaded = offset;
    let mut sample_bytes = 0u64;
    let mut sample_time = Instant::now();
    let mut speed_meter = speed::SpeedMeter::default();
    loop {
        if stop.load(Ordering::SeqCst) {
            file.flush().await.map_err(|e| e.to_string())?;
            mutate_job(state, &job.id, |j| {
                j.downloaded = downloaded;
                j.speed = 0;
            });
            return Ok(DownloadResult::Paused);
        }
        let chunk = response
            .chunk()
            .await
            .map_err(|e| format!("下载中断：{e}"))?;
        let Some(chunk) = chunk else {
            break;
        };
        if limiter.wait(chunk.len(), stop).await {
            file.flush().await.map_err(|e| e.to_string())?;
            mutate_job(state, &job.id, |j| {
                j.downloaded = downloaded;
                j.speed = 0;
            });
            return Ok(DownloadResult::Paused);
        }
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("写入失败：{e}"))?;
        downloaded += chunk.len() as u64;
        sample_bytes += chunk.len() as u64;
        if sample_time.elapsed() >= Duration::from_millis(500) {
            let speed = speed_meter.sample(sample_bytes, sample_time.elapsed());
            mutate_job(state, &job.id, |j| {
                j.downloaded = downloaded;
                j.speed = speed;
            });
            sample_bytes = 0;
            sample_time = Instant::now();
        }
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);
    mutate_job(state, &job.id, |j| {
        j.downloaded = downloaded;
        j.speed = 0;
    });
    if let Some(total) = total {
        if downloaded != total {
            return Err(format!("文件不完整：已下载 {downloaded} / {total} 字节"));
        }
    }
    if job.destination().exists() {
        return Err("目标文件已存在，请更换名称后重试".into());
    }
    tokio::fs::rename(&part, job.destination())
        .await
        .map_err(|e| format!("保存文件失败：{e}"))?;
    Ok(DownloadResult::Completed)
}

use tokio::io::AsyncSeekExt;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    use tauri::{
        menu::{Menu, MenuItem},
        tray::{TrayIconBuilder, TrayIconEvent},
        Manager,
    };
    license::initialize();
    let state = load_state();
    let bridge = bridge::BridgeState::load();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(state.clone())
        .manage(bridge.clone())
        .setup(move |app| {
            single_instance::listen(app.handle().clone());
            if let Ok(exe) = std::env::current_exe() {
                std::thread::spawn(move || update::cleanup_stale(&exe));
            }
            let restore = MenuItem::with_id(app, "restore", "显示主窗口", true, None::<&str>)?;
            let exit = MenuItem::with_id(app, "exit", "退出", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&restore, &exit])?;
            let mut tray = TrayIconBuilder::new()
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "restore" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                    "exit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: tauri::tray::MouseButton::Left,
                        ..
                    } = event
                    {
                        if let Some(window) = tray.app_handle().get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            tauri::async_runtime::spawn(bridge::serve(state.clone(), bridge.clone()));
            schedule_queued(&state);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            license::license_status,
            license::activate_license,
            update::check_update,
            update::install_update,
            update::open_extension_download,
            default_directory,
            get_settings,
            save_settings,
            component_status,
            install_component,
            bridge_info,
            list_downloads,
            inspect_download,
            inspect_clipboard,
            inspect_douyin,
            inspect_tiktok,
            inspect_youtube,
            inspect_x,
            list_douyin_history,
            list_tiktok_history,
            list_youtube_history,
            list_x_history,
            remove_douyin_history,
            remove_tiktok_history,
            remove_youtube_history,
            remove_x_history,
            add_douyin_history_download,
            add_tiktok_history_download,
            add_youtube_history_download,
            add_x_history_download,
            add_download,
            pause_download,
            pause_all_downloads,
            resume_download,
            replace_download_url,
            remove_download,
            open_download,
            open_download_folder
        ])
        .run(tauri::generate_context!())
        .expect("failed to start LDM Fast");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn test_state(jobs: Vec<Job>, dir: &Path) -> AppState {
        AppState(Arc::new(Mutex::new(Inner {
            jobs,
            workers: HashMap::new(),
            store_path: dir.join("jobs.json"),
            settings_path: dir.join("settings.json"),
            settings: AppSettings::default(),
        })))
    }

    #[test]
    fn filename_cannot_escape_directory() {
        assert_eq!(sanitize_filename("../bad\\name?.zip"), ".._bad_name_.zip");
        assert_eq!(sanitize_filename("  "), "download.bin");
    }

    #[test]
    fn automatic_mode_distinguishes_file_bt_and_video_sources() {
        assert_eq!(
            classify_download("https://example.com/file.iso", None).unwrap(),
            "http"
        );
        assert_eq!(
            classify_download("magnet:?xt=urn:btih:abc", None).unwrap(),
            "torrent"
        );
        assert_eq!(
            classify_download("https://example.com/file.torrent?key=1", None).unwrap(),
            "torrent"
        );
        assert_eq!(
            classify_download("https://example.com/live.m3u8", None).unwrap(),
            "video"
        );
        assert_eq!(
            classify_download("https://www.bilibili.com/video/BV123", None).unwrap(),
            "video"
        );
        assert_eq!(
            classify_download("https://x.com/elonmusk/status/2135458009702666748", None).unwrap(),
            "video"
        );
        assert_eq!(
            classify_download("https://notbilibili.com/file.zip", None).unwrap(),
            "http"
        );
    }

    #[test]
    fn legacy_data_is_copied_without_overwriting_lsr_download_data() {
        let base =
            std::env::temp_dir().join(format!("lsr-migration-test-{}", uuid::Uuid::new_v4()));
        let first = base.join("LSR");
        let old = base.join("XiaziManager");
        let new = base.join("LSRDownload");
        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(&old).unwrap();
        fs::create_dir_all(&new).unwrap();
        fs::write(first.join("jobs.json"), b"lsr jobs").unwrap();
        fs::write(first.join("settings.json"), b"lsr settings").unwrap();
        fs::write(old.join("jobs.json"), b"old jobs").unwrap();
        fs::write(old.join("settings.json"), b"old settings").unwrap();
        fs::write(old.join("bridge-token.txt"), b"old token").unwrap();
        fs::write(new.join("bridge-token.txt"), b"new token").unwrap();
        migrate_legacy_data(&new.join("jobs.json")).unwrap();
        assert_eq!(fs::read(new.join("jobs.json")).unwrap(), b"lsr jobs");
        assert_eq!(
            fs::read(new.join("settings.json")).unwrap(),
            b"lsr settings"
        );
        assert_eq!(
            fs::read(new.join("bridge-token.txt")).unwrap(),
            b"new token"
        );
        assert_eq!(fs::read(old.join("jobs.json")).unwrap(), b"old jobs");
        fs::remove_dir_all(base).unwrap();
    }

    #[tokio::test]
    async fn local_hls_video_is_merged_and_saved() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = server.local_addr().unwrap();
        let serving = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = server.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut request = [0u8; 4096];
                    let Ok(n) = stream.read(&mut request).await else {
                        return;
                    };
                    let line = String::from_utf8_lossy(&request[..n]);
                    let body: &[u8] = if line.starts_with("GET /index.m3u8")
                        || line.starts_with("HEAD /index.m3u8")
                    {
                        include_bytes!("../../test-fixtures/hls/index.m3u8")
                    } else if line.starts_with("GET /seg0.ts") || line.starts_with("HEAD /seg0.ts")
                    {
                        include_bytes!("../../test-fixtures/hls/seg0.ts")
                    } else {
                        b"missing"
                    };
                    let status = if body == b"missing" {
                        "404 Not Found"
                    } else {
                        "200 OK"
                    };
                    let headers = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(headers.as_bytes()).await;
                    if !line.starts_with("HEAD") {
                        let _ = stream.write_all(body).await;
                    }
                });
            }
        });
        let dir = std::env::temp_dir().join(format!("lsr-hls-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let job = Job {
            id: uuid::Uuid::new_v4().to_string(),
            url: format!("http://{address}/index.m3u8"),
            filename: "视频下载".into(),
            directory: dir.to_string_lossy().to_string(),
            status: "downloading".into(),
            downloaded: 0,
            total: None,
            speed: 0,
            error: None,
            etag: None,
            last_modified: None,
            connections: 0,
            segments: Vec::new(),
            active_connections: 0,
            kind: "video".into(),
            speed_limit_kib: 0,
            selected_files: None,
            torrent_root_folder: None,
            video_quality: None,
            created_at: None,
            completed_at: None,
            phase: String::new(),
        };
        let state = test_state(vec![job.clone()], &dir);
        let stop = Arc::new(AtomicBool::new(false));
        let result = tokio::time::timeout(
            Duration::from_secs(20),
            external::download_external(&state, &job, &stop),
        )
        .await
        .unwrap();
        assert!(
            matches!(result, Ok(DownloadResult::Completed)),
            "{result:?}"
        );
        let finished = state.0.lock().unwrap().jobs[0].clone();
        let saved = finished.destination();
        assert_eq!(saved.extension().and_then(|s| s.to_str()), Some("mp4"));
        let size = fs::metadata(saved).unwrap().len();
        assert!(size > 10_000);
        assert_eq!(finished.downloaded, size);
        assert_eq!(finished.total, Some(size));
        serving.abort();
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn local_magnet_torrent_downloads_into_its_own_folder() {
        let dir = std::env::temp_dir().join(format!("lsr-bt-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let port = external::test_free_port().unwrap();
        let binary = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("tools")
            .join("rqbit.exe");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("test-fixtures")
            .join("tiny.bin");
        let mut seeder = tokio::process::Command::new(binary)
            .arg("--listen-port")
            .arg(port.to_string())
            .arg("share")
            .arg(fixture)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        tokio::time::sleep(Duration::from_millis(800)).await;
        let job = Job {
            id: uuid::Uuid::new_v4().to_string(),
            url: format!("magnet:?xt=urn:btih:37287144ec1c5a18f75e4e7093aea54dc258b3a5&x.pe=127.0.0.1:{port}"),
            filename: "BT 测试".into(), directory: dir.to_string_lossy().to_string(),
            status: "downloading".into(), downloaded: 0, total: None, speed: 0, error: None,
            etag: None, last_modified: None, connections: 0, segments: Vec::new(), active_connections: 0,
            kind: "torrent".into(), speed_limit_kib: 0, selected_files: None, torrent_root_folder: None, video_quality: None, created_at: None, completed_at: None, phase: String::new(),
        };
        let state = test_state(vec![job.clone()], &dir);
        let stop = Arc::new(AtomicBool::new(false));
        let result = tokio::time::timeout(
            Duration::from_secs(20),
            external::download_external(&state, &job, &stop),
        )
        .await
        .unwrap();
        let _ = seeder.kill().await;
        assert!(
            matches!(result, Ok(DownloadResult::Completed)),
            "{result:?}"
        );
        let bytes = fs::read(job.destination().join("tiny.bin")).unwrap();
        assert_eq!(bytes, include_bytes!("../../test-fixtures/tiny.bin"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn selected_torrent_file_downloads_without_unselected_file() {
        use tokio::io::{AsyncBufReadExt, BufReader};
        let root =
            std::env::temp_dir().join(format!("lsr-bt-selection-test-{}", uuid::Uuid::new_v4()));
        let source = root.join("source");
        let output = root.join("output");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(&output).unwrap();
        let selected_data = vec![b'A'; 16 * 1024 * 1024];
        let unselected_data = vec![b'B'; 16 * 1024 * 1024];
        fs::write(source.join("a.bin"), &selected_data).unwrap();
        fs::write(source.join("b.bin"), &unselected_data).unwrap();
        let port = external::test_free_port().unwrap();
        let binary = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("tools")
            .join("rqbit.exe");
        let mut seeder = tokio::process::Command::new(binary)
            .arg("--listen-port")
            .arg(port.to_string())
            .arg("share")
            .arg(&source)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(seeder.stdout.take().unwrap()).lines();
        let magnet = tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                let line = lines.next_line().await.unwrap().unwrap();
                if let Some(magnet) = line.strip_prefix("share this magnet link: ") {
                    break magnet.to_owned();
                }
            }
        })
        .await
        .unwrap();
        let magnet = format!("{magnet}&x.pe=127.0.0.1:{port}");
        let preview = probe::inspect(&magnet, None).await.unwrap();
        assert_eq!(preview.files.len(), 2);
        let repeated = tokio::time::timeout(Duration::from_secs(2), probe::inspect(&magnet, None))
            .await.unwrap().unwrap();
        assert_eq!(repeated.files.len(), preview.files.len());
        let selected = preview
            .files
            .iter()
            .find(|file| file.name == "a.bin")
            .unwrap();
        let job = Job {
            id: uuid::Uuid::new_v4().to_string(),
            url: magnet,
            filename: "chosen".into(),
            directory: output.to_string_lossy().to_string(),
            status: "downloading".into(),
            downloaded: 0,
            total: None,
            speed: 0,
            error: None,
            etag: None,
            last_modified: None,
            connections: 0,
            segments: Vec::new(),
            active_connections: 0,
            kind: "torrent".into(),
            speed_limit_kib: 2048,
            selected_files: Some(vec![selected.name.clone()]),
            torrent_root_folder: None,
            video_quality: None,
            created_at: None,
            completed_at: None,
            phase: String::new(),
        };
        let state = test_state(vec![job.clone()], &output);
        let stop = Arc::new(AtomicBool::new(false));
        let result = tokio::time::timeout(
            Duration::from_secs(60),
            external::download_external(&state, &job, &stop),
        )
        .await
        .unwrap();
        let _ = seeder.kill().await;
        assert!(
            matches!(result, Ok(DownloadResult::Completed)),
            "{result:?}"
        );
        assert_eq!(
            fs::read(job.destination().join("source").join("a.bin")).unwrap(),
            selected_data
        );
        let unselected_path = job.destination().join("source").join("b.bin");
        assert!(!unselected_path.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn paused_torrent_staging_is_removed_with_task() {
        let dir = std::env::temp_dir().join(format!("lsr-bt-pause-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let port = external::test_free_port().unwrap();
        let binary = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("tools")
            .join("rqbit.exe");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("test-fixtures")
            .join("large.bin");
        let mut seeder = tokio::process::Command::new(binary)
            .arg("--listen-port")
            .arg(port.to_string())
            .arg("share")
            .arg(fixture)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        tokio::time::sleep(Duration::from_millis(800)).await;
        let job = Job {
            id: uuid::Uuid::new_v4().to_string(),
            url: format!("magnet:?xt=urn:btih:6811845270aad83aaf4c52445bc26dd588b17c02&x.pe=127.0.0.1:{port}"),
            filename: "BT 暂停测试".into(), directory: dir.to_string_lossy().to_string(),
            status: "downloading".into(), downloaded: 0, total: None, speed: 0, error: None,
            etag: None, last_modified: None, connections: 0, segments: Vec::new(), active_connections: 0,
            kind: "torrent".into(), speed_limit_kib: 64, selected_files: None, torrent_root_folder: None, video_quality: None, created_at: None, completed_at: None, phase: String::new(),
        };
        let state = test_state(vec![job.clone()], &dir);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_later = stop.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(2)).await;
            stop_later.store(true, Ordering::SeqCst);
        });
        let result = tokio::time::timeout(
            Duration::from_secs(20),
            external::download_external(&state, &job, &stop),
        )
        .await
        .unwrap();
        let _ = seeder.kill().await;
        assert!(matches!(result, Ok(DownloadResult::Paused)), "{result:?}");
        assert!(
            state.0.lock().unwrap().jobs[0].active_connections >= 1,
            "本地 BT 任务应显示已连接的 Peer"
        );
        let stage = dir.join(format!(".lsr-torrent-{}", job.id));
        assert!(stage.exists());
        remove_job(&state, job.id.clone(), true).unwrap();
        assert!(!stage.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn queue_starts_next_task_after_first_finishes() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let serving = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0u8; 1024];
                let _ = stream.read(&mut request).unwrap();
                std::thread::sleep(Duration::from_millis(500));
                stream
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\ntest",
                    )
                    .unwrap();
            }
        });
        let dir = std::env::temp_dir().join(format!("lsr-queue-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let older = Job {
            id: uuid::Uuid::new_v4().to_string(),
            url: format!("http://{address}/old"),
            filename: "old.bin".into(),
            directory: dir.to_string_lossy().to_string(),
            status: "queued".into(),
            downloaded: 0,
            total: None,
            speed: 0,
            error: None,
            etag: None,
            last_modified: None,
            connections: 1,
            segments: Vec::new(),
            active_connections: 0,
            kind: default_kind(),
            speed_limit_kib: 0,
            selected_files: None,
            torrent_root_folder: None,
            video_quality: None,
            created_at: None,
            completed_at: None,
            phase: String::new(),
        };
        let newer = Job {
            id: uuid::Uuid::new_v4().to_string(),
            url: format!("http://{address}/new"),
            filename: "new.bin".into(),
            ..older.clone()
        };
        let state = test_state(vec![newer, older], &dir);
        state.0.lock().unwrap().settings.max_active_jobs = 1;
        schedule_queued(&state);
        {
            let inner = state.0.lock().unwrap();
            assert_eq!(inner.workers.len(), 1);
            assert_eq!(
                inner.jobs.iter().filter(|j| j.status == "queued").count(),
                1
            );
        }
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                if state
                    .0
                    .lock()
                    .unwrap()
                    .jobs
                    .iter()
                    .all(|j| j.status == "completed")
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .unwrap();
        serving.join().unwrap();
        assert_eq!(fs::read(dir.join("old.bin")).unwrap(), b"test");
        assert_eq!(fs::read(dir.join("new.bin")).unwrap(), b"test");
        assert!(state
            .0
            .lock()
            .unwrap()
            .jobs
            .iter()
            .all(|job| job.completed_at.is_some()));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn new_job_records_creation_time_and_old_jobs_still_load() {
        let dir = std::env::temp_dir().join(format!("lsr-time-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let state = test_state(Vec::new(), &dir);
        state.0.lock().unwrap().settings.max_active_jobs = 0;
        let before = now_ms();
        let job = create_download(
            &state,
            "https://example.com/file.bin".into(),
            None,
            Some(dir.to_string_lossy().to_string()),
            None,
            None,
            None,
            None,
            None,
            None,
            Vec::new(),
        )
        .unwrap();
        assert!(job
            .created_at
            .is_some_and(|time| time >= before && time <= now_ms()));
        assert_eq!(job.completed_at, None);
        let mut old = serde_json::to_value(job).unwrap();
        for key in ["createdAt", "completedAt", "phase"] {
            old.as_object_mut().unwrap().remove(key);
        }
        let old: Job = serde_json::from_value(old).unwrap();
        assert_eq!(old.created_at, None);
        assert_eq!(old.completed_at, None);
        assert!(old.phase.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn removing_task_respects_delete_files_choice() {
        let dir = std::env::temp_dir().join(format!("lsr-remove-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let paused = Job {
            id: uuid::Uuid::new_v4().to_string(),
            url: "https://example.com/a.bin".into(),
            filename: "a.bin".into(),
            directory: dir.to_string_lossy().to_string(),
            status: "paused".into(),
            downloaded: 5,
            total: Some(10),
            speed: 0,
            error: None,
            etag: None,
            last_modified: None,
            connections: 0,
            segments: Vec::new(),
            active_connections: 0,
            kind: default_kind(),
            speed_limit_kib: 0,
            selected_files: None,
            torrent_root_folder: None,
            video_quality: None,
            created_at: None,
            completed_at: None,
            phase: String::new(),
        };
        let completed = Job {
            id: uuid::Uuid::new_v4().to_string(),
            filename: "b.bin".into(),
            status: "completed".into(),
            ..paused.clone()
        };
        fs::write(paused.part_path(), b"hello").unwrap();
        fs::write(completed.destination(), b"finished").unwrap();
        let state = test_state(vec![paused.clone(), completed.clone()], &dir);
        remove_job(&state, paused.id.clone(), false).unwrap();
        assert_eq!(fs::read(paused.part_path()).unwrap(), b"hello");
        remove_job(&state, completed.id.clone(), false).unwrap();
        assert_eq!(fs::read(completed.destination()).unwrap(), b"finished");
        let state = test_state(vec![paused.clone(), completed.clone()], &dir);
        remove_job(&state, paused.id.clone(), true).unwrap();
        assert!(!paused.part_path().exists());
        remove_job(&state, completed.id.clone(), true).unwrap();
        assert!(!completed.destination().exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn removing_completed_torrent_deletes_only_its_directory_when_selected() {
        let dir = std::env::temp_dir().join(format!("lsr-bt-remove-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let job = Job {
            id: uuid::Uuid::new_v4().to_string(),
            url: "magnet:?xt=urn:btih:example".into(),
            filename: "torrent files".into(),
            directory: dir.to_string_lossy().to_string(),
            status: "completed".into(),
            downloaded: 4,
            total: Some(4),
            speed: 0,
            error: None,
            etag: None,
            last_modified: None,
            connections: 0,
            segments: Vec::new(),
            active_connections: 0,
            kind: "torrent".into(),
            speed_limit_kib: 0,
            selected_files: None,
            torrent_root_folder: None,
            video_quality: None,
            created_at: None,
            completed_at: None,
            phase: String::new(),
        };
        fs::create_dir_all(job.destination()).unwrap();
        fs::write(job.destination().join("file.bin"), b"data").unwrap();
        fs::write(dir.join("unrelated.bin"), b"keep").unwrap();
        let state = test_state(vec![job.clone()], &dir);
        remove_job(&state, job.id.clone(), true).unwrap();
        assert!(!job.destination().exists());
        assert_eq!(fs::read(dir.join("unrelated.bin")).unwrap(), b"keep");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn advanced_settings_can_be_saved_again() {
        let dir = std::env::temp_dir().join(format!("lsr-settings-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let state = test_state(Vec::new(), &dir);
        {
            let mut inner = state.0.lock().unwrap();
            inner.settings.connections = 2;
            persist_settings(&inner).unwrap();
            inner.settings.connections = 4;
            inner.settings.auto_connections = true;
            inner.settings.default_directory = dir.join("downloads").to_string_lossy().into_owned();
            inner.settings.clipboard_monitoring = false;
            persist_settings(&inner).unwrap();
        }
        let saved: AppSettings =
            serde_json::from_slice(&fs::read(dir.join("settings.json")).unwrap()).unwrap();
        assert_eq!(saved.connections, 4);
        assert!(saved.auto_connections);
        assert!(!saved.clipboard_monitoring);
        assert_eq!(
            effective_directory(&saved),
            dir.join("downloads").to_string_lossy()
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn old_settings_keep_clipboard_monitoring_on() {
        let settings: AppSettings =
            serde_json::from_str(r#"{"connections":0,"maxActiveJobs":3,"speedLimitKib":0}"#)
                .unwrap();
        assert!(settings.clipboard_monitoring);
        assert!(!settings.auto_connections);
        assert_eq!(migrate_connection_setting(settings.connections), 8);
        assert_eq!(AppSettings::default().connections, 8);
        assert!(!valid_connection_setting(0));
        assert!(valid_connection_setting(1));
        assert!(valid_connection_setting(64));
        assert!(!valid_connection_setting(65));
    }

    #[test]
    fn pause_all_stops_queued_and_running_tasks() {
        let dir = std::env::temp_dir().join(format!("lsr-pause-all-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let queued = Job {
            id: uuid::Uuid::new_v4().to_string(),
            url: "https://example.com/a.bin".into(),
            filename: "a.bin".into(),
            directory: dir.to_string_lossy().to_string(),
            status: "queued".into(),
            downloaded: 0,
            total: Some(10),
            speed: 0,
            error: None,
            etag: None,
            last_modified: None,
            connections: 0,
            segments: Vec::new(),
            active_connections: 0,
            kind: default_kind(),
            speed_limit_kib: 0,
            selected_files: None,
            torrent_root_folder: None,
            video_quality: None,
            created_at: None,
            completed_at: None,
            phase: String::new(),
        };
        let running = Job {
            id: uuid::Uuid::new_v4().to_string(),
            filename: "b.bin".into(),
            status: "downloading".into(),
            ..queued.clone()
        };
        let completed = Job {
            id: uuid::Uuid::new_v4().to_string(),
            filename: "c.bin".into(),
            status: "completed".into(),
            ..queued.clone()
        };
        let state = test_state(
            vec![queued.clone(), running.clone(), completed.clone()],
            &dir,
        );
        let stop = Arc::new(AtomicBool::new(false));
        state
            .0
            .lock()
            .unwrap()
            .workers
            .insert(running.id.clone(), stop.clone());
        assert_eq!(pause_all_jobs(&state).unwrap(), 2);
        assert!(stop.load(Ordering::SeqCst));
        let inner = state.0.lock().unwrap();
        assert_eq!(inner.jobs[0].status, "paused");
        assert_eq!(inner.jobs[1].status, "pausing");
        assert_eq!(inner.jobs[2].status, "completed");
        drop(inner);
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn resumes_only_matching_range_and_preserves_content() {
        let bytes: Vec<u8> = (0..100_000).map(|n| (n % 251) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server_bytes = bytes.clone();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buf = [0u8; 2048];
            while !request.ends_with(b"\r\n\r\n") {
                let n = stream.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buf[..n]);
            }
            let request = String::from_utf8(request).unwrap();
            assert!(request.contains("range: bytes=8192-"));
            assert!(request.contains("if-range: \"same-file\""));
            let body = &server_bytes[8192..];
            let headers = format!("HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes 8192-99999/100000\r\nETag: \"same-file\"\r\nConnection: close\r\n\r\n", body.len());
            stream.write_all(headers.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
        });
        let dir = std::env::temp_dir().join(format!("lsr-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let job = Job {
            id: uuid::Uuid::new_v4().to_string(),
            url: format!("http://{addr}/file.bin"),
            filename: "file.bin".into(),
            directory: dir.to_string_lossy().to_string(),
            status: "downloading".into(),
            downloaded: 8192,
            total: Some(100_000),
            speed: 0,
            error: None,
            etag: Some("\"same-file\"".into()),
            last_modified: None,
            connections: 1,
            segments: Vec::new(),
            active_connections: 0,
            kind: default_kind(),
            speed_limit_kib: 0,
            selected_files: None,
            torrent_root_folder: None,
            video_quality: None,
            created_at: None,
            completed_at: None,
            phase: String::new(),
        };
        fs::write(job.part_path(), &bytes[..8192]).unwrap();
        let state = test_state(vec![job.clone()], &dir);
        assert!(matches!(
            download(&state, &job, &Arc::new(AtomicBool::new(false)))
                .await
                .unwrap(),
            DownloadResult::Completed
        ));
        server.join().unwrap();
        assert_eq!(fs::read(job.destination()).unwrap(), bytes);
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn manual_single_connection_skips_range_probe() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buf = [0u8; 2048];
            while !request.ends_with(b"\r\n\r\n") {
                let n = stream.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buf[..n]);
            }
            let request = String::from_utf8(request).unwrap().to_ascii_lowercase();
            assert!(!request.contains("range:"));
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
                )
                .unwrap();
        });
        let dir = std::env::temp_dir().join(format!("lsr-manual-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let job = Job {
            id: uuid::Uuid::new_v4().to_string(),
            url: format!("http://{addr}/file.bin"),
            filename: "file.bin".into(),
            directory: dir.to_string_lossy().to_string(),
            status: "downloading".into(),
            downloaded: 0,
            total: None,
            speed: 0,
            error: None,
            etag: None,
            last_modified: None,
            connections: 1,
            segments: Vec::new(),
            active_connections: 0,
            kind: default_kind(),
            speed_limit_kib: 0,
            selected_files: None,
            torrent_root_folder: None,
            video_quality: None,
            created_at: None,
            completed_at: None,
            phase: String::new(),
        };
        let state = test_state(vec![job.clone()], &dir);
        assert!(matches!(
            download(&state, &job, &Arc::new(AtomicBool::new(false)))
                .await
                .unwrap(),
            DownloadResult::Completed
        ));
        server.join().unwrap();
        assert_eq!(fs::read(job.destination()).unwrap(), b"hello");
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn four_ranges_reassemble_to_the_original_file() {
        let bytes: Vec<u8> = (0..2_097_152).map(|n| (n % 239) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let server_bytes = bytes.clone();
        let server = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut ranges = Vec::new();
            while ranges.len() < 5 && Instant::now() < deadline {
                let Ok((mut stream, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                };
                stream.set_nonblocking(false).unwrap();
                let mut request = Vec::new();
                let mut buf = [0u8; 2048];
                while !request.ends_with(b"\r\n\r\n") {
                    let n = stream.read(&mut buf).unwrap();
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&buf[..n]);
                }
                let request = String::from_utf8(request).unwrap().to_ascii_lowercase();
                let range = request
                    .lines()
                    .find_map(|line| line.strip_prefix("range: bytes="))
                    .unwrap();
                let (start, end) = range.split_once('-').unwrap();
                let start: usize = start.parse().unwrap();
                let end: usize = if end.is_empty() {
                    server_bytes.len() - 1
                } else {
                    end.parse().unwrap()
                };
                ranges.push((start, end));
                let body = &server_bytes[start..=end];
                let headers = format!("HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n", body.len(), server_bytes.len());
                stream.write_all(headers.as_bytes()).unwrap();
                stream.write_all(body).unwrap();
            }
            ranges
        });
        let dir = std::env::temp_dir().join(format!("lsr-segments-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let job = Job {
            id: uuid::Uuid::new_v4().to_string(),
            url: format!("http://{addr}/large.bin"),
            filename: "large.bin".into(),
            directory: dir.to_string_lossy().to_string(),
            status: "downloading".into(),
            downloaded: 0,
            total: None,
            speed: 0,
            error: None,
            etag: None,
            last_modified: None,
            connections: 4,
            segments: Vec::new(),
            active_connections: 0,
            kind: default_kind(),
            speed_limit_kib: 0,
            selected_files: None,
            torrent_root_folder: None,
            video_quality: None,
            created_at: None,
            completed_at: None,
            phase: String::new(),
        };
        let state = test_state(vec![job.clone()], &dir);
        assert!(matches!(
            download(&state, &job, &Arc::new(AtomicBool::new(false)))
                .await
                .unwrap(),
            DownloadResult::Completed
        ));
        let ranges = server.join().unwrap();
        assert_eq!(ranges.len(), 5);
        assert!(ranges.contains(&(0, 0)));
        assert_eq!(state.0.lock().unwrap().jobs[0].segments.len(), 4);
        assert_eq!(fs::read(job.destination()).unwrap(), bytes);
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn segmented_job_resumes_only_missing_bytes() {
        use std::io::{Seek, SeekFrom};
        let bytes: Vec<u8> = (0..2_097_152).map(|n| (n % 229) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server_bytes = bytes.clone();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buf = [0u8; 2048];
            while !request.ends_with(b"\r\n\r\n") {
                let n = stream.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buf[..n]);
            }
            let request = String::from_utf8(request).unwrap().to_ascii_lowercase();
            assert!(request.contains("range: bytes=100000-1048575"));
            assert!(request.contains("if-range: \"v1\""));
            let body = &server_bytes[100_000..1_048_576];
            let headers = format!("HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes 100000-1048575/2097152\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n", body.len());
            stream.write_all(headers.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
        });
        let dir =
            std::env::temp_dir().join(format!("lsr-segments-resume-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let job = Job {
            id: uuid::Uuid::new_v4().to_string(),
            url: format!("http://{addr}/large.bin"),
            filename: "large.bin".into(),
            directory: dir.to_string_lossy().to_string(),
            status: "paused".into(),
            downloaded: 100_000 + 1_048_576,
            total: Some(2_097_152),
            speed: 0,
            error: None,
            etag: Some("\"v1\"".into()),
            last_modified: None,
            connections: 2,
            segments: vec![
                Segment {
                    start: 0,
                    end: 1_048_575,
                    downloaded: 100_000,
                },
                Segment {
                    start: 1_048_576,
                    end: 2_097_151,
                    downloaded: 1_048_576,
                },
            ],
            active_connections: 0,
            kind: default_kind(),
            speed_limit_kib: 0,
            selected_files: None,
            torrent_root_folder: None,
            video_quality: None,
            created_at: None,
            completed_at: None,
            phase: String::new(),
        };
        fs::write(job.part_path(), vec![0u8; bytes.len()]).unwrap();
        let mut file = fs::OpenOptions::new()
            .write(true)
            .open(job.part_path())
            .unwrap();
        file.write_all(&bytes[..100_000]).unwrap();
        file.seek(SeekFrom::Start(1_048_576)).unwrap();
        file.write_all(&bytes[1_048_576..]).unwrap();
        drop(file);
        let state = test_state(vec![job.clone()], &dir);
        assert!(matches!(
            download(&state, &job, &Arc::new(AtomicBool::new(false)))
                .await
                .unwrap(),
            DownloadResult::Completed
        ));
        server.join().unwrap();
        assert_eq!(fs::read(job.destination()).unwrap(), bytes);
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn fixed_eight_connections_download_large_file() {
        use std::sync::atomic::AtomicUsize;
        let bytes: Arc<Vec<u8>> = Arc::new((0..8_388_608).map(|n| (n % 241) as u8).collect());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let server_bytes = bytes.clone();
        let server_active = active.clone();
        let server_peak = peak.clone();
        let server = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(20);
            let mut accepted = 0;
            let mut handlers = Vec::new();
            while accepted < 17 && Instant::now() < deadline {
                let Ok((mut stream, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                };
                stream.set_nonblocking(false).unwrap();
                accepted += 1;
                let bytes = server_bytes.clone();
                let active = server_active.clone();
                let peak = server_peak.clone();
                handlers.push(std::thread::spawn(move || {
                    let mut request = Vec::new();
                    let mut buf = [0u8; 2048];
                    while !request.ends_with(b"\r\n\r\n") {
                        let n = stream.read(&mut buf).unwrap();
                        if n == 0 { break; }
                        request.extend_from_slice(&buf[..n]);
                    }
                    let request = String::from_utf8(request).unwrap().to_ascii_lowercase();
                    let range = request.lines().find_map(|s| s.strip_prefix("range: bytes=")).unwrap_or_else(|| panic!("unexpected request: {request}"));
                    let (start, end) = range.split_once('-').unwrap();
                    let start: usize = start.parse().unwrap();
                    let end: usize = end.parse().unwrap();
                    let n = active.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(n, Ordering::SeqCst);
                    let headers = format!("HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n", end - start + 1, bytes.len());
                    stream.write_all(headers.as_bytes()).unwrap();
                    for block in bytes[start..=end].chunks(65_536) {
                        stream.write_all(block).unwrap();
                        if start != 0 || end != 0 { std::thread::sleep(Duration::from_millis(25)); }
                    }
                    active.fetch_sub(1, Ordering::SeqCst);
                }));
            }
            for handler in handlers {
                handler.join().unwrap();
            }
            accepted
        });
        let dir = std::env::temp_dir().join(format!("lsr-auto-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let job = Job {
            id: uuid::Uuid::new_v4().to_string(),
            url: format!("http://{addr}/big.bin"),
            filename: "big.bin".into(),
            directory: dir.to_string_lossy().to_string(),
            status: "downloading".into(),
            downloaded: 0,
            total: None,
            speed: 0,
            error: None,
            etag: None,
            last_modified: None,
            connections: 8,
            segments: Vec::new(),
            active_connections: 0,
            kind: default_kind(),
            speed_limit_kib: 0,
            selected_files: None,
            torrent_root_folder: None,
            video_quality: None,
            created_at: None,
            completed_at: None,
            phase: String::new(),
        };
        let state = test_state(vec![job.clone()], &dir);
        let worker = {
            let state = state.clone();
            let job = job.clone();
            tokio::spawn(
                async move { download(&state, &job, &Arc::new(AtomicBool::new(false))).await },
            )
        };
        let mut max_active_connections = 0;
        while !worker.is_finished() {
            tokio::time::sleep(Duration::from_millis(25)).await;
            let inner = state.0.lock().unwrap();
            let current = &inner.jobs[0];
            max_active_connections = max_active_connections.max(current.active_connections);
        }
        assert!(matches!(
            worker.await.unwrap().unwrap(),
            DownloadResult::Completed
        ));
        assert_eq!(server.join().unwrap(), 17);
        assert!(
            peak.load(Ordering::SeqCst) >= 2,
            "eight connection setting did not use parallel ranges"
        );
        assert!(max_active_connections <= 8);
        assert_eq!(fs::read(job.destination()).unwrap(), *bytes);
        fs::remove_dir_all(dir).unwrap();
    }
}
