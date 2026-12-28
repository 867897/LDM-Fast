use reqwest::Url;
use std::{fs, path::PathBuf};
use tokio::process::Command;

const PLUGIN_SOURCE: &str = include_str!("douyin_plugin.py");

fn plugin_root() -> PathBuf {
    crate::data_path().with_file_name("yt-dlp-plugins")
}

pub(super) fn configure(command: &mut Command, downloading: bool, quality: Option<u32>) -> Result<(), String> {
    let root = plugin_root();
    let file = root
        .join("ldm-douyin")
        .join("yt_dlp_plugins")
        .join("extractor")
        .join("ldm_douyin.py");
    fs::create_dir_all(file.parent().ok_or("抖音解析模块路径无效")?)
        .map_err(|error| format!("无法准备抖音解析模块：{error}"))?;
    if fs::read(&file).ok().as_deref() != Some(PLUGIN_SOURCE.as_bytes()) {
        fs::write(&file, PLUGIN_SOURCE)
            .map_err(|error| format!("无法更新抖音解析模块：{error}"))?;
    }
    command.arg("--plugin-dirs").arg(root);
    if downloading {
        let selection = if let Some(height) = quality {
            format!("best[height={height}][vcodec=h264]/best[height={height}]")
        } else {
            "best[vcodec=h264]/best".into()
        };
        command.arg("-f").arg(selection);
    }
    Ok(())
}

pub(super) fn canonical_url(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    if host != "douyin.com" && !host.ends_with(".douyin.com") {
        return None;
    }
    let id = parsed
        .query_pairs()
        .find(|(key, _)| key == "modal_id")?
        .1
        .into_owned();
    if !(15..=20).contains(&id.len()) || !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(format!("https://www.douyin.com/video/{id}"))
}

pub(super) fn share_url(input: &str) -> Result<String, String> {
    if input.len() > 8192 {
        return Err("分享内容过长，请只粘贴一条作品".into());
    }
    let input = input.trim();
    if (15..=20).contains(&input.len()) && input.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(format!("https://www.douyin.com/video/{input}"));
    }
    for (start, _) in input.char_indices() {
        let tail = &input[start..];
        if !tail.starts_with("https://") && !tail.starts_with("http://") {
            continue;
        }
        let end = tail.find(|ch: char| ch.is_whitespace() || !ch.is_ascii()
            || matches!(ch, '<' | '>' | '"' | '\'' | ')' | ']' | '}'))
            .unwrap_or(tail.len());
        let candidate = tail[..end].trim_end_matches(['.', ',', ';', '!', '?']);
        let Ok(parsed) = Url::parse(candidate) else { continue };
        let Some(host) = parsed.host_str() else { continue };
        if host.eq_ignore_ascii_case("douyin.com")
            || host.to_ascii_lowercase().ends_with(".douyin.com")
        {
            return Ok(canonical_url(candidate).unwrap_or_else(|| candidate.to_owned()));
        }
    }
    Err("请粘贴包含抖音链接的完整分享文案、抖音链接或作品数字 ID；仅有文字口令无法定位作品".into())
}

pub(super) fn explain_error(message: &str) -> Option<&'static str> {
    if message.contains("only provided watermarked download formats") {
        Some("抖音返回：只有带水印视频源。可能原因：作品未提供无水印播放源，或接口暂时受限。")
    } else if message.contains("returned no video detail") {
        Some("抖音返回：未找到作品信息。可能原因：视频不公开、已删除、需要登录，或链接已经失效。")
    } else if message.contains("did not provide a session cookie") || message.contains("did not provide a session identifier") {
        Some("抖音返回：未获取到访问会话。可能原因：当前请求被站点拦截，或解析接口暂时变化。")
    } else if message.contains("Fresh cookies") {
        Some("抖音返回：需要新的登录状态。可能原因：登录信息已过期，或作品限制了未登录访问。")
    } else if message.contains("HTTP Error 403") {
        Some("抖音返回 HTTP 403：拒绝访问。可能原因：需要登录、作品权限限制，或当前网络请求被站点拦截。")
    } else {
        None
    }
}
