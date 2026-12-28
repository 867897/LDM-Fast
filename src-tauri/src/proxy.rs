use reqwest::{ClientBuilder, Proxy, Url};
use serde::{Deserialize, Serialize};
use std::sync::{OnceLock, RwLock};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ProxySettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
}

fn default_kind() -> String { "http".into() }

impl Default for ProxySettings {
    fn default() -> Self {
        Self { enabled: false, kind: default_kind(), host: String::new(), port: 0,
            username: String::new(), password: String::new() }
    }
}

static CURRENT: OnceLock<RwLock<ProxySettings>> = OnceLock::new();

fn storage() -> &'static RwLock<ProxySettings> {
    CURRENT.get_or_init(|| RwLock::new(ProxySettings::default()))
}

pub(super) fn set_current(settings: ProxySettings) {
    *storage().write().unwrap() = settings;
}

pub(super) fn current() -> ProxySettings {
    storage().read().unwrap().clone()
}

impl ProxySettings {
    pub fn url(&self) -> Result<Option<Url>, String> {
        if !self.enabled { return Ok(None); }
        if !matches!(self.kind.as_str(), "http" | "https" | "socks5") {
            return Err("代理类型无效".into());
        }
        if self.host.trim().is_empty() || self.host != self.host.trim() || self.port == 0 {
            return Err("请填写代理地址和端口".into());
        }
        if self.password.len() > 1024 || self.username.len() > 256 {
            return Err("代理账号或密码过长".into());
        }
        if self.username.is_empty() && !self.password.is_empty() {
            return Err("请填写代理用户名".into());
        }
        let mut url = Url::parse(&format!("{}://{}:{}", self.kind, self.host, self.port))
            .map_err(|_| "代理地址无效，请只填写主机名或 IP".to_string())?;
        if url.host_str().is_none() || !matches!(url.path(), "" | "/") || url.query().is_some()
            || url.fragment().is_some() || !url.username().is_empty() || url.password().is_some() {
            return Err("代理地址无效，请只填写主机名或 IP".into());
        }
        if !self.username.is_empty() {
            url.set_username(&self.username).map_err(|_| "代理用户名无效".to_string())?;
            url.set_password(Some(&self.password)).map_err(|_| "代理密码无效".to_string())?;
        }
        Proxy::all(url.as_str()).map_err(|e| format!("代理配置无效：{e}"))?;
        Ok(Some(url))
    }
}

pub(super) fn client_builder() -> ClientBuilder {
    client_builder_for(&current())
}

fn client_builder_for(settings: &ProxySettings) -> ClientBuilder {
    let builder = reqwest::Client::builder();
    match settings.url().expect("saved proxy settings must be valid") {
        Some(url) => builder.no_proxy().proxy(Proxy::all(url.as_str()).expect("validated proxy URL")),
        None => builder,
    }
}

pub(super) fn configure_ytdlp(command: &mut tokio::process::Command) {
    if let Some(url) = current().url().expect("saved proxy settings must be valid") {
        command.arg("--proxy").arg(url.as_str());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn validates_supported_proxy_addresses() {
        let mut settings = ProxySettings { enabled: true, kind: "socks5".into(),
            host: "127.0.0.1".into(), port: 1080, ..Default::default() };
        assert!(settings.url().unwrap().unwrap().as_str().starts_with("socks5://127.0.0.1:1080"));
        settings.kind = "http".into();
        settings.host = "127.0.0.1:7890".into();
        assert!(settings.url().is_err());
        settings.host = "127.0.0.1".into();
        settings.kind = "socks5h".into();
        assert!(settings.url().is_err());
    }

    #[tokio::test]
    async fn http_client_sends_requests_through_configured_proxy() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buffer = [0u8; 2048];
            let count = stream.read(&mut buffer).await.unwrap();
            let request = String::from_utf8_lossy(&buffer[..count]);
            assert!(request.starts_with("GET http://example.invalid/proxy-smoke HTTP/1.1"));
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok").await.unwrap();
        });
        let settings = ProxySettings { enabled: true, kind: "http".into(),
            host: "127.0.0.1".into(), port: address.port(), ..Default::default() };
        let client = client_builder_for(&settings).build().unwrap();
        let response = client.get("http://example.invalid/proxy-smoke").send().await.unwrap();
        assert_eq!(response.text().await.unwrap(), "ok");
        server.await.unwrap();
    }
}
