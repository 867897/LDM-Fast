use super::{create_download, data_path, probe, video, AppState};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

pub(super) const PORT: u16 = 17865;

#[derive(Clone)]
pub(super) struct BridgeState {
    pub token: String,
    pub online: Arc<AtomicBool>,
}

impl BridgeState {
    pub fn load() -> Self {
        let path = data_path().with_file_name("bridge-token.txt");
        let token = fs::read_to_string(&path)
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| s.len() == 36 && uuid::Uuid::parse_str(s).is_ok())
            .unwrap_or_else(|| {
                let value = uuid::Uuid::new_v4().to_string();
                if let Some(parent) = path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(&path, &value);
                value
            });
        Self {
            token,
            online: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BridgeInfo {
    pub port: u16,
    pub token: String,
    pub online: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AddRequest {
    url: String,
    filename: Option<String>,
    directory: Option<String>,
    connections: Option<u8>,
    kind: Option<String>,
    video_quality: Option<u32>,
    #[serde(default)]
    cookies: Vec<video::BrowserCookie>,
}

pub(super) async fn serve(state: AppState, bridge: BridgeState) {
    let Ok(listener) = TcpListener::bind(("127.0.0.1", PORT)).await else {
        return;
    };
    bridge.online.store(true, Ordering::SeqCst);
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            continue;
        };
        let state = state.clone();
        let bridge = bridge.clone();
        tokio::spawn(async move {
            let _ = handle(stream, state, bridge).await;
        });
    }
}

fn header<'a>(headers: &'a str, name: &str) -> Option<&'a str> {
    headers
        .lines()
        .skip(1)
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim())
}

async fn send(
    stream: &mut TcpStream,
    status: &str,
    origin: Option<&str>,
    body: &str,
) -> std::io::Result<()> {
    let allow_origin =
        origin.filter(|s| s.starts_with("chrome-extension://") || s.starts_with("extension://"));
    let cors = allow_origin.map(|s| format!("Access-Control-Allow-Origin: {s}\r\nVary: Origin\r\nAccess-Control-Allow-Methods: POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type, X-LSR-Token, X-Xiazi-Token\r\nAccess-Control-Allow-Private-Network: true\r\n"))
        .unwrap_or_default();
    let response = format!("HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n{cors}\r\n{body}", body.len());
    stream.write_all(response.as_bytes()).await
}

async fn handle(
    mut stream: TcpStream,
    state: AppState,
    bridge: BridgeState,
) -> std::io::Result<()> {
    let mut buffer = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let header_end;
    loop {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Ok(());
        }
        buffer.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buffer.windows(4).position(|v| v == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buffer.len() > 16_384 {
            return send(
                &mut stream,
                "431 Request Header Fields Too Large",
                None,
                "{}",
            )
            .await;
        }
    }
    let Ok(headers) = std::str::from_utf8(&buffer[..header_end]) else {
        return send(&mut stream, "400 Bad Request", None, "{}").await;
    };
    let method = headers.split_whitespace().next().unwrap_or("");
    let path = headers.split_whitespace().nth(1).unwrap_or("").to_owned();
    let origin = header(headers, "Origin").map(str::to_owned);
    let origin = origin.as_deref();
    if path != "/add" && path != "/preview" {
        return send(&mut stream, "404 Not Found", origin, "{}").await;
    }
    if method == "OPTIONS" {
        return send(&mut stream, "204 No Content", origin, "").await;
    }
    if method != "POST" {
        return send(&mut stream, "405 Method Not Allowed", origin, "{}").await;
    }
    if header(headers, "X-LSR-Token") != Some(bridge.token.as_str())
        && header(headers, "X-Xiazi-Token") != Some(bridge.token.as_str())
    {
        return send(
            &mut stream,
            "401 Unauthorized",
            origin,
            "{\"error\":\"配对码不正确\"}",
        )
        .await;
    }
    let Some(length) = header(headers, "Content-Length").and_then(|s| s.parse::<usize>().ok())
    else {
        return send(&mut stream, "411 Length Required", origin, "{}").await;
    };
    if length > 256 * 1024 {
        return send(&mut stream, "413 Content Too Large", origin, "{}").await;
    }
    while buffer.len() - header_end < length {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Ok(());
        }
        buffer.extend_from_slice(&chunk[..n]);
    }
    let Ok(request) =
        serde_json::from_slice::<AddRequest>(&buffer[header_end..header_end + length])
    else {
        return send(
            &mut stream,
            "400 Bad Request",
            origin,
            "{\"error\":\"请求格式错误\"}",
        )
        .await;
    };
    if path == "/preview" {
        return match probe::inspect_with_cookies(&request.url, Some("video"), &request.cookies)
            .await
        {
            Ok(preview) => {
                let body = serde_json::to_string(&preview).unwrap_or_else(|_| "{}".into());
                send(&mut stream, "200 OK", origin, &body).await
            }
            Err(error) => {
                let body = serde_json::json!({"error": error}).to_string();
                send(&mut stream, "400 Bad Request", origin, &body).await
            }
        };
    }
    match create_download(
        &state,
        request.url,
        request.filename,
        request.directory,
        request.connections,
        request.kind,
        None,
        None,
        request.video_quality,
        None,
        request.cookies,
    ) {
        Ok(job) => {
            let body = serde_json::json!({"id": job.id, "filename": job.filename}).to_string();
            send(&mut stream, "200 OK", origin, &body).await
        }
        Err(error) => {
            let body = serde_json::json!({"error": error}).to_string();
            send(&mut stream, "400 Bad Request", origin, &body).await
        }
    }
}
