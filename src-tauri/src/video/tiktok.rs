use tokio::process::Command;
use reqwest::Url;
use serde_json::Value;

// TikTok currently rejects yt-dlp's default browser-like User-Agent on some
// video pages with HTTP 403, even when valid browser cookies are supplied.
pub(super) fn configure_request(command: &mut Command) {
    command.args(["--user-agent", "LDM-Fast/0.4.22"]);
}

pub(super) fn share_url(input: &str) -> Result<String, String> {
    if input.len() > 8192 {
        return Err("分享内容过长，请只粘贴一条作品".into());
    }
    for (start, _) in input.char_indices() {
        let tail = &input[start..];
        if !tail.starts_with("https://") && !tail.starts_with("http://") { continue; }
        let end = tail.find(|ch: char| ch.is_whitespace() || !ch.is_ascii()
            || matches!(ch, '<' | '>' | '"' | '\'' | ')' | ']' | '}'))
            .unwrap_or(tail.len());
        let candidate = tail[..end].trim_end_matches(['.', ',', ';', '!', '?']);
        let Ok(parsed) = Url::parse(candidate) else { continue };
        let Some(host) = parsed.host_str() else { continue };
        if host.eq_ignore_ascii_case("tiktok.com") || host.to_ascii_lowercase().ends_with(".tiktok.com") {
            return Ok(candidate.to_owned());
        }
    }
    Err("请粘贴包含 TikTok 链接的分享文案或视频链接".into())
}

pub(super) fn retain_clean_formats(info: &mut Value) -> Result<(), String> {
    let formats = info["formats"].as_array_mut().ok_or("TikTok 未提供可用的视频播放源")?;
    formats.retain(|format| {
        let id = format["format_id"].as_str().unwrap_or_default().to_ascii_lowercase();
        let note = format["format_note"].as_str().unwrap_or_default().to_ascii_lowercase();
        format["vcodec"].as_str() != Some("none")
            && !id.starts_with("download")
            && !note.contains("watermark") && !note.contains("unplayable")
    });
    if formats.is_empty() { return Err("这条 TikTok 视频目前只提供带水印或不可播放的视频源".into()); }
    Ok(())
}
