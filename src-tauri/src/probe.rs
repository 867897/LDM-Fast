use super::{classify_download, engine_install::{self, tool}, sanitize_filename, video};
use percent_encoding::percent_decode_str;
use reqwest::{
    header::{CONTENT_DISPOSITION, CONTENT_TYPE, RANGE},
    Url,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    net::{SocketAddr, TcpListener},
    path::Path,
    process::Stdio,
    sync::atomic::AtomicBool,
    time::Duration,
};
use tokio::{
    process::Command,
    time::{sleep, timeout},
};

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TorrentFile {
    pub index: usize,
    pub name: String,
    pub size: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DownloadPreview {
    pub kind: String,
    pub filename: Option<String>,
    pub files: Vec<TorrentFile>,
    pub video: Option<video::VideoPreview>,
}

#[derive(Deserialize, Serialize)]
struct CachedTorrent {
    filename: Option<String>,
    files: Vec<TorrentFile>,
}

fn metadata_cache_path(source: &str) -> Option<std::path::PathBuf> {
    let url = Url::parse(source).ok()?;
    let hash = url.query_pairs()
        .find(|(key, value)| key == "xt" && value.starts_with("urn:btih:"))?.1;
    let hash = hash.strip_prefix("urn:btih:")?;
    if hash.len() != 40 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) { return None; }
    Some(super::data_path().parent()?.join("torrent-metadata")
        .join(format!("{}.json", hash.to_ascii_lowercase())))
}

fn cached_torrent(source: &str) -> Option<DownloadPreview> {
    let path = metadata_cache_path(source)?;
    if fs::metadata(&path).ok()?.len() > 4 * 1024 * 1024 { return None; }
    let cached: CachedTorrent = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    if cached.files.is_empty() { return None; }
    Some(DownloadPreview { kind: "torrent".into(), filename: cached.filename,
        files: cached.files, video: None })
}

fn remember_torrent(source: &str, preview: &DownloadPreview) {
    let Some(path) = metadata_cache_path(source) else { return; };
    let Ok(data) = serde_json::to_vec(&CachedTorrent { filename: preview.filename.clone(),
        files: preview.files.iter().map(|file| TorrentFile { index: file.index,
            name: file.name.clone(), size: file.size }).collect() }) else { return; };
    if data.len() > 4 * 1024 * 1024 { return; }
    let Some(parent) = path.parent() else { return; };
    if fs::create_dir_all(parent).is_err() { return; }
    let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    if fs::write(&temporary, data).is_ok() {
        if path.exists() { let _ = fs::remove_file(&path); }
        let _ = fs::rename(&temporary, &path);
    }
    let _ = fs::remove_file(temporary);
}

fn header_filename(raw: &str) -> Option<String> {
    let mut ordinary = None;
    for part in raw.split(';').skip(1) {
        let Some((key, value)) = part.trim().split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        if key.trim().eq_ignore_ascii_case("filename*") {
            if let Some((charset, encoded)) = value.split_once("''") {
                if charset.eq_ignore_ascii_case("utf-8") {
                    if let Ok(decoded) = percent_decode_str(encoded).decode_utf8() {
                        if !decoded.is_empty() {
                            return Some(decoded.into_owned());
                        }
                    }
                }
            }
        } else if key.trim().eq_ignore_ascii_case("filename") && !value.is_empty() {
            ordinary = Some(value.to_owned());
        }
    }
    ordinary
}

fn url_filename(url: &Url) -> Option<String> {
    url.path_segments()
        .and_then(|mut parts| parts.next_back())
        .filter(|part| !part.is_empty())
        .map(|part| percent_decode_str(part).decode_utf8_lossy().into_owned())
}

fn downloadable_response(response: &reqwest::Response) -> bool {
    if !response.status().is_success() { return false; }
    let disposition = response.headers().get(CONTENT_DISPOSITION)
        .and_then(|value| value.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    if disposition.contains("attachment") || header_filename(&disposition).is_some() { return true; }
    let content_type = response.headers().get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    if content_type.starts_with("image/") || content_type.starts_with("audio/")
        || content_type.starts_with("video/") { return true; }
    if content_type.starts_with("application/")
        && !["json", "xml", "javascript", "xhtml", "problem+"].iter()
            .any(|item| content_type.contains(item)) { return true; }
    let path = response.url().path().to_ascii_lowercase();
    let extension = path.rsplit('.').next().unwrap_or("");
    let known_file = ["zip", "7z", "rar", "tar", "gz", "exe", "msi", "dmg", "pkg",
        "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "csv", "txt", "epub",
        "mp3", "flac", "wav", "mp4", "mkv", "mov", "iso", "apk", "deb", "rpm"]
        .contains(&extension);
    known_file && !content_type.starts_with("text/html")
}

async fn probe_clipboard_http(source: &str) -> Option<DownloadPreview> {
    let url = Url::parse(source).ok()?;
    let client = super::proxy::client_builder()
        .connect_timeout(Duration::from_secs(4)).timeout(Duration::from_secs(10)).build().ok()?;
    let response = match client.head(url.clone()).send().await {
        Ok(response) if response.status().is_success() => response,
        _ => client.get(url).header(RANGE, "bytes=0-0").send().await.ok()?,
    };
    if !downloadable_response(&response) { return None; }
    let filename = response.headers().get(CONTENT_DISPOSITION)
        .and_then(|value| value.to_str().ok()).and_then(header_filename)
        .or_else(|| url_filename(response.url()))
        .map(|value| sanitize_filename(&value));
    Some(DownloadPreview { kind: "http".into(), filename, files: Vec::new(), video: None })
}

pub(super) async fn inspect_clipboard(source: &str) -> Option<DownloadPreview> {
    let kind = classify_download(source, None).ok()?;
    match kind.as_str() {
        "http" => probe_clipboard_http(source).await,
        "torrent" => probe_torrent(source).await.ok(),
        "video" => {
            // Clipboard polling must not download a large video engine in the background.
            let ready = tokio::task::spawn_blocking(|| engine_install::installed("yt-dlp.exe"))
                .await.ok()?.ok()?;
            if !ready { return None; }
            let video = video::inspect(source, &[]).await.ok()?;
            Some(DownloadPreview {
                kind: "video".into(), filename: Some(video::preview_filename(&video)),
                files: Vec::new(), video: Some(video),
            })
        }
        _ => None,
    }
}

pub(crate) fn magnet_with_trackers(source: &str) -> String {
    let Ok(mut url) = Url::parse(source) else { return source.to_owned(); };
    if url.scheme() != "magnet" || url.query_pairs().any(|(key, _)| key == "tr") {
        return source.to_owned();
    }
    for tracker in [
        "udp://tracker.opentrackr.org:1337/announce",
        "udp://open.stealth.si:80/announce",
        "udp://tracker.torrent.eu.org:451/announce",
        "udp://open.demonii.com:1337/announce",
    ] {
        url.query_pairs_mut().append_pair("tr", tracker);
    }
    url.into()
}

async fn probe_http(source: &str) -> Result<DownloadPreview, String> {
    let url = Url::parse(source).map_err(|e| format!("链接无效：{e}"))?;
    let client = super::proxy::client_builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;
    let mut final_url = url.clone();
    let mut name = None;
    if let Ok(response) = client.head(url.clone()).send().await {
        final_url = response.url().clone();
        name = response
            .headers()
            .get(CONTENT_DISPOSITION)
            .and_then(|h| h.to_str().ok())
            .and_then(header_filename);
    }
    if name.is_none() {
        if let Ok(response) = client.get(url).header(RANGE, "bytes=0-0").send().await {
            final_url = response.url().clone();
            name = response
                .headers()
                .get(CONTENT_DISPOSITION)
                .and_then(|h| h.to_str().ok())
                .and_then(header_filename);
        }
    }
    let filename = name
        .or_else(|| url_filename(&final_url))
        .map(|value| sanitize_filename(&value));
    Ok(DownloadPreview {
        kind: "http".into(),
        filename,
        files: Vec::new(),
        video: None,
    })
}

fn free_port() -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    Ok(listener.local_addr().map_err(|e| e.to_string())?.port())
}

fn initial_peers(source: &str) -> String {
    Url::parse(source)
        .ok()
        .into_iter()
        .flat_map(|url| {
            url.query_pairs()
                .filter(|(key, value)| key == "x.pe" && value.parse::<SocketAddr>().is_ok())
                .map(|(_, value)| value.into_owned())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>()
        .join(",")
}

async fn probe_torrent(source: &str) -> Result<DownloadPreview, String> {
    if let Some(cached) = cached_torrent(source) { return Ok(cached); }
    let binary = tool("rqbit.exe", &AtomicBool::new(false)).await?;
    let api_port = free_port()?;
    let listen_port = free_port()?;
    let mut command = Command::new(binary);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    command
        .kill_on_drop(true)
        .args([
            "--disable-dht-persistence",
            "--disable-upnp-port-forward",
            "--listen-port",
        ])
        .arg(listen_port.to_string())
        .arg("--http-api-listen-addr")
        .arg(format!("127.0.0.1:{api_port}"))
        .args(["server", "start"])
        .arg(std::env::temp_dir())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = command
        .spawn()
        .map_err(|e| format!("无法启动 BT 引擎：{e}"))?;
    let result = timeout(Duration::from_secs(70), async {
        let client = reqwest::Client::builder().no_proxy()
            .connect_timeout(Duration::from_secs(4))
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| e.to_string())?;
        let base = format!("http://127.0.0.1:{api_port}");
        let mut ready = false;
        for _ in 0..40 {
            if child.try_wait().map_err(|e| e.to_string())?.is_some() {
                return Err("BT 引擎启动失败".into());
            }
            if client.get(&base).send().await.is_ok() {
                ready = true;
                break;
            }
            sleep(Duration::from_millis(100)).await;
        }
        if !ready {
            return Err("BT 引擎未能启动本机解析服务".into());
        }
        let body = if Path::new(source).is_absolute() {
            let path = Path::new(source);
            if !source.to_ascii_lowercase().ends_with(".torrent") || !path.is_file() {
                return Err("请选择存在的 .torrent 文件".into());
            }
            if fs::metadata(path).map_err(|e| e.to_string())?.len() > 10 * 1024 * 1024 {
                return Err("种子文件超过 10 MB".into());
            }
            fs::read(path).map_err(|e| format!("读取种子失败：{e}"))?
        } else {
            magnet_with_trackers(source).into_bytes()
        };
        let mut url = Url::parse(&format!("{base}/torrents")).map_err(|e| e.to_string())?;
        url.query_pairs_mut().append_pair("list_only", "true");
        let peers = initial_peers(source);
        if !peers.is_empty() {
            url.query_pairs_mut().append_pair("initial_peers", &peers);
        }
        let response = client
            .post(url)
            .body(body)
            .send()
            .await
            .map_err(|e| if e.is_timeout() {
                "等待磁链元数据超时：暂未从 Peer 获取文件列表，可稍后重试或使用 .torrent 文件".to_string()
            } else {
                "本机 BT 引擎连接中断，请重试；若反复出现，请检查安全软件是否阻止本地连接".to_string()
            })?;
        let status = response.status();
        let bytes = response
            .bytes()
            .await
            .map_err(|e| format!("BT 文件列表格式错误：{e}"))?;
        let data: Value =
            serde_json::from_slice(&bytes).map_err(|e| format!("BT 文件列表格式错误：{e}"))?;
        if !status.is_success() {
            let message = data["human_readable"]
                .as_str()
                .unwrap_or("无法读取种子元数据");
            return Err(format!("读取 BT 文件列表失败：{message}"));
        }
        let detail = &data["details"];
        let filename = detail["name"]
            .as_str()
            .filter(|name| !name.is_empty())
            .map(sanitize_filename);
        let files = detail["files"]
            .as_array()
            .ok_or("种子没有文件列表")?
            .iter()
            .enumerate()
            .filter(|(_, item)| !item["attributes"]["padding"].as_bool().unwrap_or(false))
            .filter_map(|(index, item)| {
                Some(TorrentFile {
                    index,
                    name: item["name"].as_str()?.to_owned(),
                    size: item["length"].as_u64()?,
                })
            })
            .collect::<Vec<_>>();
        if files.is_empty() {
            return Err("种子没有可下载的文件".into());
        }
        Ok(DownloadPreview {
            kind: "torrent".into(),
            filename,
            files,
            video: None,
        })
    })
    .await
    .unwrap_or_else(|_| Err("读取 BT 文件列表超时，请检查资源是否有可连接的 Peer".to_string()));
    let _ = child.kill().await;
    let _ = child.wait().await;
    if let Ok(preview) = &result { remember_torrent(source, preview); }
    result
}

pub(super) async fn inspect(source: &str, kind: Option<&str>) -> Result<DownloadPreview, String> {
    let source = source.trim();
    let kind = classify_download(source, kind)?;
    match kind.as_str() {
        "http" => probe_http(source).await,
        "torrent" => probe_torrent(source).await,
        _ => Ok(DownloadPreview {
            kind,
            filename: None,
            files: Vec::new(),
            video: None,
        }),
    }
}

pub(super) async fn inspect_with_cookies(
    source: &str,
    kind: Option<&str>,
    cookies: &[video::BrowserCookie],
) -> Result<DownloadPreview, String> {
    let source = source.trim();
    let kind = classify_download(source, kind)?;
    match kind.as_str() {
        "http" => probe_http(source).await,
        "torrent" => probe_torrent(source).await,
        _ => {
            let video = video::inspect(source, cookies).await?;
            Ok(DownloadPreview {
                kind,
                filename: Some(video::preview_filename(&video)),
                files: Vec::new(),
                video: Some(video),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_and_url_names_decode() {
        assert_eq!(
            header_filename(
                "attachment; filename=old.zip; filename*=UTF-8''%E6%B5%8B%E8%AF%95.zip"
            )
            .as_deref(),
            Some("测试.zip")
        );
        assert_eq!(
            url_filename(&Url::parse("https://example.com/%E6%B5%8B%E8%AF%95.zip").unwrap())
                .as_deref(),
            Some("测试.zip")
        );
    }

    #[test]
    fn tracker_fallback_only_for_magnets_without_trackers() {
        let magnet = "magnet:?xt=urn:btih:84314f065449eea1544337efbb26ff95934733fe";
        let augmented = magnet_with_trackers(magnet);
        assert!(augmented.contains("tracker.opentrackr.org"));
        assert!(augmented.contains("open.demonii.com"));
        assert!(metadata_cache_path(magnet).unwrap().ends_with("84314f065449eea1544337efbb26ff95934733fe.json"));
        assert!(metadata_cache_path("magnet:?xt=urn:btih:../invalid").is_none());
        let already_tracked = format!("{magnet}&tr=udp%3A%2F%2Fexample.com%3A80");
        assert_eq!(magnet_with_trackers(&already_tracked), already_tracked);
    }

    #[tokio::test]
    async fn clipboard_ignores_web_pages_and_accepts_files() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let serving = tokio::spawn(async move {
            for content_type in ["text/html", "application/octet-stream"] {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = [0; 512];
                let _ = stream.read(&mut request).await.unwrap();
                stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: 0\r\n\r\n").as_bytes()).await.unwrap();
            }
        });
        let url = format!("http://{address}/page");
        assert!(probe_clipboard_http(&url).await.is_none());
        assert!(probe_clipboard_http(&url).await.is_some());
        serving.await.unwrap();
    }

    #[tokio::test]
    async fn direct_link_uses_server_filename() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let serving = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = [0; 512];
            let _ = stream.read(&mut request).await.unwrap();
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Disposition: attachment; filename*=UTF-8''%E6%B5%8B%E8%AF%95.zip\r\nContent-Length: 0\r\n\r\n").await.unwrap();
        });
        let preview = probe_http(&format!("http://{address}/download?id=42"))
            .await
            .unwrap();
        assert_eq!(preview.filename.as_deref(), Some("测试.zip"));
        serving.await.unwrap();
    }

    #[tokio::test]
    async fn torrent_preview_lists_files_without_downloading() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("test-fixtures")
            .join("selection-test.torrent");
        let preview = probe_torrent(path.to_str().unwrap()).await.unwrap();
        assert_eq!(preview.filename.as_deref(), Some("Select Test"));
        assert_eq!(preview.files.len(), 2);
        assert_eq!(preview.files[1].name, "folder\\second.bin");
        assert_eq!(preview.files[1].size, 456);
    }
}
