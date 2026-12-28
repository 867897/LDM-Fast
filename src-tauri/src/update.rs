//! Single-executable updater. A configured HTTPS feed supplies the manifest and EXE.
//! Temporary update files live in the user's app-data directory, never beside the portable EXE.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

static INSTALLING: AtomicBool = AtomicBool::new(false);
const MAX_MANIFEST_BYTES: usize = 64 * 1024;
const MAX_UPDATE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const PRIMARY_FEED: &str = "https://ldmfast.com/api/update/windows";
const VERSION_FEED: &str = "https://ldmfast.com/api/version/windows";

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    version: String,
    url: String,
    #[serde(default, rename = "foreignUrl")]
    foreign_url: Option<String>,
    sha256: String,
    size: u64,
    #[serde(default)]
    notes: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    version: String,
    size: u64,
    notes: String,
    installable: bool,
    download_url: Option<String>,
    foreign_download_url: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateProgress<'a> {
    percent: u8,
    message: &'a str,
    error: bool,
}

fn version_numbers(value: &str) -> Option<Vec<u32>> {
    let parts: Vec<_> = value.split('.').map(str::parse::<u32>).collect();
    if parts.len() != 3 || parts.iter().any(Result::is_err) {
        return None;
    }
    Some(parts.into_iter().map(Result::unwrap).collect())
}

pub fn validate_feed_url(value: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Ok(());
    }
    validate_download_url(value).map(|_| ())
}

fn validate_download_url(value: &str) -> Result<reqwest::Url, String> {
    let url = reqwest::Url::parse(value.trim()).map_err(|_| "更新地址不是有效 URL")?;
    let local_http = url.scheme() == "http"
        && matches!(
            url.host_str(),
            Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
        );
    if url.scheme() != "https" && !local_http {
        return Err("更新地址必须使用 HTTPS（本机测试可用 HTTP）".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("更新地址不能包含用户名或密码".into());
    }
    Ok(url)
}

fn client() -> Result<reqwest::Client, String> {
    super::proxy::client_builder()
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())
}

async fn fetch_manifest(feed: &str) -> Result<Option<Manifest>, String> {
    if feed.trim().is_empty() {
        return Ok(None);
    }
    validate_feed_url(feed)?;
    let response = client()?
        .get(feed)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("检查更新失败：{e}"))?
        .error_for_status()
        .map_err(|e| format!("检查更新失败：{e}"))?;
    validate_download_url(response.url().as_str())?;
    if response
        .content_length()
        .is_some_and(|n| n as usize > MAX_MANIFEST_BYTES)
    {
        return Err("更新清单过大".into());
    }
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err("更新清单过大".into());
    }
    let manifest: Manifest =
        serde_json::from_slice(&bytes).map_err(|e| format!("更新清单无效：{e}"))?;
    let current = version_numbers(env!("CARGO_PKG_VERSION")).ok_or("当前版本无效")?;
    let next = version_numbers(&manifest.version).ok_or("更新版本无效")?;
    if next <= current {
        return Ok(None);
    }
    validate_download_url(&manifest.url)?;
    if let Some(url) = &manifest.foreign_url { validate_download_url(url)?; }
    if manifest.size == 0 || manifest.size > MAX_UPDATE_BYTES {
        return Err("更新文件大小无效".into());
    }
    if manifest.sha256.len() != 64 || !manifest.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("更新文件校验值无效".into());
    }
    Ok(Some(manifest))
}

async fn published_version() -> Result<Option<UpdateInfo>, String> {
    #[cfg(target_os = "macos")]
    let default_feed = "https://ldmfast.com/api/version/macos";
    #[cfg(not(target_os = "macos"))]
    let default_feed = VERSION_FEED;
    let endpoint = std::env::var("LDM_VERSION_FEED_URL").unwrap_or_else(|_| default_feed.into());
    validate_feed_url(&endpoint)?;
    let response = client()?.get(endpoint).timeout(Duration::from_secs(12)).send().await
        .map_err(|e| e.to_string())?;
    if response.status() == reqwest::StatusCode::NOT_FOUND { return Ok(None); }
    let response = response.error_for_status().map_err(|e| e.to_string())?;
    validate_download_url(response.url().as_str())?;
    let value: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
    let Some(version) = value["version"].as_str() else { return Err("版本接口无效".into()); };
    let current = version_numbers(env!("CARGO_PKG_VERSION")).ok_or("当前版本无效")?;
    let next = version_numbers(version).ok_or("更新版本无效")?;
    if next <= current { return Ok(None); }
    let download_url = value["downloadUrl"].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    let foreign_download_url = value["foreignDownloadUrl"].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    for url in [&download_url, &foreign_download_url].into_iter().flatten() { validate_download_url(url)?; }
    #[cfg(target_os = "macos")]
    let installable = download_url.is_some() || foreign_download_url.is_some();
    #[cfg(not(target_os = "macos"))]
    let installable = false;
    Ok(Some(UpdateInfo { version: version.into(), size: 0,
        notes: value["notes"].as_str().unwrap_or("").into(), installable,
        download_url, foreign_download_url }))
}

async fn current_manifest() -> Result<Option<Manifest>, String> {
    let primary = std::env::var("LDM_UPDATE_FEED_URL").unwrap_or_else(|_| PRIMARY_FEED.into());
    fetch_manifest(&primary).await
}

#[tauri::command]
pub(crate) async fn check_update(
    _state: tauri::State<'_, crate::AppState>,
) -> Result<Option<UpdateInfo>, String> {
    #[cfg(target_os = "macos")]
    return published_version().await;
    match current_manifest().await {
        Ok(Some(manifest)) => Ok(Some(UpdateInfo { version: manifest.version,
            size: manifest.size, notes: manifest.notes, installable: true,
            download_url: Some(manifest.url), foreign_download_url: manifest.foreign_url })),
        Ok(None) => Ok(None),
        Err(feed_error) => published_version().await.map_err(|version_error|
            format!("{feed_error}；版本接口：{version_error}")),
    }
}

#[tauri::command]
pub(crate) fn open_extension_download(english: bool) -> Result<(), String> {
    let url = if english {
        "https://ldmfast.com/en/#download"
    } else {
        "https://ldmfast.com/#download"
    };
    #[cfg(windows)]
    let browser = "explorer.exe";
    #[cfg(target_os = "macos")]
    let browser = "/usr/bin/open";
    #[cfg(not(any(windows, target_os = "macos")))]
    let browser = "xdg-open";
    Command::new(browser).arg(url).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

fn emit(app: &AppHandle, percent: u8, message: &str, error: bool) {
    let _ = app.emit(
        "update-progress",
        UpdateProgress {
            percent,
            message,
            error,
        },
    );
}

fn staging_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("LSRDownload")
        .join("update-staging")
}

async fn download_once(app: &AppHandle, manifest: &Manifest, staged: &Path, url: &str) -> Result<(), String> {
    let response = client()?
        .get(url)
        .timeout(Duration::from_secs(1800))
        .send()
        .await
        .map_err(|e| format!("下载更新失败：{e}"))?
        .error_for_status()
        .map_err(|e| format!("下载更新失败：{e}"))?;
    validate_download_url(response.url().as_str())?;
    if response
        .content_length()
        .is_some_and(|n| n != manifest.size)
    {
        return Err("更新文件大小与清单不符".into());
    }
    let mut response = response;
    let mut output = tokio::fs::File::create(staged)
        .await
        .map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut copied = 0u64;
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        copied = copied
            .checked_add(chunk.len() as u64)
            .ok_or("更新文件过大")?;
        if copied > manifest.size || copied > MAX_UPDATE_BYTES {
            return Err("更新文件大小与清单不符".into());
        }
        output.write_all(&chunk).await.map_err(|e| e.to_string())?;
        hash.update(&chunk);
        emit(
            app,
            (copied.saturating_mul(90) / manifest.size) as u8,
            "正在下载更新…",
            false,
        );
    }
    output.sync_all().await.map_err(|e| e.to_string())?;
    if copied != manifest.size {
        return Err("更新文件下载不完整".into());
    }
    let actual = hash
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    if !actual.eq_ignore_ascii_case(&manifest.sha256) {
        return Err("更新文件 SHA-256 校验失败".into());
    }
    emit(app, 95, "校验完成，准备重启…", false);
    Ok(())
}

async fn download(app: &AppHandle, manifest: &Manifest, staged: &Path) -> Result<(), String> {
    match download_once(app, manifest, staged, &manifest.url).await {
        Ok(()) => Ok(()),
        Err(first) => {
            let Some(fallback) = manifest.foreign_url.as_deref()
                .filter(|url| *url != manifest.url) else {
                return Err(first);
            };
            download_once(app, manifest, staged, fallback).await
                .map_err(|second| format!("主下载地址：{first}；备用下载地址：{second}"))
        }
    }
}

#[tauri::command]
pub(crate) async fn install_update(
    app: AppHandle,
    state: tauri::State<'_, crate::AppState>,
    expected_version: String,
    source: Option<String>,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let Some(latest) = published_version().await? else { return Err("没有可用更新".into()); };
        if latest.version != expected_version { return Err("更新版本已变化，请重新检查".into()); }
        let url = match source.as_deref().unwrap_or("domestic") {
            "domestic" => latest.download_url,
            "foreign" => latest.foreign_download_url,
            _ => return Err("下载来源无效".into()),
        }.ok_or("该下载地址尚未设置")?;
        Command::new("/usr/bin/open").arg(url).spawn().map_err(|e| format!("无法打开下载地址：{e}"))?;
        return Ok(());
    }
    #[cfg(not(target_os = "macos"))]
    let _ = source;
    let active = {
        let inner = state.0.lock().map_err(|e| e.to_string())?;
            inner
                .jobs
                .iter()
                .any(|j| matches!(j.status.as_str(), "downloading" | "queued" | "pausing"))
    };
    if active {
        return Err("请先暂停正在运行和排队的任务".into());
    }
    let Some(manifest) = current_manifest().await? else {
        return Err("没有可用更新".into());
    };
    if manifest.version != expected_version {
        return Err("更新版本已变化，请重新检查".into());
    }
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return Err("更新已在进行中".into());
    }
    tauri::async_runtime::spawn(async move {
        let result = async {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let dir = staging_dir();
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let pid = std::process::id();
            let staged = dir.join(format!(".ldm-stage-{pid}.exe"));
            let helper = dir.join(format!(".ldm-helper-{pid}.exe"));
            let result = async {
                download(&app, &manifest, &staged).await?;
                fs::copy(&exe, &helper).map_err(|e| format!("无法准备更新程序：{e}"))?;
                Command::new(&helper)
                    .arg("--apply-update")
                    .arg(&exe)
                    .arg(&staged)
                    .arg(pid.to_string())
                    .spawn()
                    .map_err(|e| format!("无法启动更新程序：{e}"))?;
                emit(&app, 100, "正在重新启动…", false);
                tokio::time::sleep(Duration::from_millis(350)).await;
                app.exit(0);
                Ok::<(), String>(())
            }
            .await;
            if result.is_err() {
                let _ = fs::remove_file(&staged);
                let _ = fs::remove_file(&helper);
            }
            result
        }
        .await;
        if let Err(error) = result {
            emit(&app, 0, &error, true);
            INSTALLING.store(false, Ordering::SeqCst);
        }
    });
    Ok(())
}

pub fn run_helper(args: Vec<String>) {
    if args.len() != 3 {
        return;
    }
    let target = PathBuf::from(&args[0]);
    let staged = PathBuf::from(&args[1]);
    let Ok(parent_pid) = args[2].parse::<u32>() else {
        return;
    };
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, WAIT_OBJECT_0},
            System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
        };
        let parent = OpenProcess(PROCESS_SYNCHRONIZE, 0, parent_pid);
        if !parent.is_null() {
            let status = WaitForSingleObject(parent, 30_000);
            CloseHandle(parent);
            if status != WAIT_OBJECT_0 {
                return;
            }
        }
    }
    #[cfg(not(windows))]
    let _ = parent_pid;
    let backup = target.with_extension(format!("ldm-backup-{}", std::process::id()));
    for _ in 0..120 {
        if target.exists() && fs::rename(&target, &backup).is_ok() {
            if fs::rename(&staged, &target).is_ok() {
                if Command::new(&target).spawn().is_ok() {
                    for _ in 0..30 {
                        if fs::remove_file(&backup).is_ok() {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(200));
                    }
                } else {
                    let _ = fs::remove_file(&target);
                    let _ = fs::rename(&backup, &target);
                }
            } else {
                let _ = fs::rename(&backup, &target);
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn cleanup_stale(exe: &Path) {
    let Some(parent) = exe.parent() else {
        return;
    };
    let Some(stem) = exe.file_stem().and_then(|s| s.to_str()) else {
        return;
    };
    let backup_prefix = format!("{stem}.ldm-backup-");
    let staging = staging_dir();
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(500));
        if let Ok(entries) = fs::read_dir(parent) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with(&backup_prefix)
                    && !name[backup_prefix.len()..].is_empty()
                    && name[backup_prefix.len()..]
                        .bytes()
                        .all(|b| b.is_ascii_digit())
                {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        if let Ok(entries) = fs::read_dir(&staging) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                let helper = name.starts_with(".ldm-helper-")
                    && name.ends_with(".exe")
                    && name.len() > 16
                    && name[12..name.len() - 4].bytes().all(|b| b.is_ascii_digit());
                if helper {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_and_feed_validation() {
        assert!(version_numbers("0.4.35") > version_numbers("0.4.34"));
        assert!(version_numbers("0.4").is_none());
        assert!(validate_feed_url("").is_ok());
        assert!(validate_feed_url("https://example.com/latest.json").is_ok());
        assert!(validate_feed_url("http://127.0.0.1:9000/latest.json").is_ok());
        assert!(validate_feed_url("http://example.com/latest.json").is_err());
        assert!(validate_feed_url("file:///C:/update.json").is_err());
    }
}
