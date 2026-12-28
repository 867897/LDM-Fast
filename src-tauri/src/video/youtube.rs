use tokio::process::Command;
use reqwest::Url;

pub(super) fn share_url(input: &str) -> Result<String, String> {
    if input.len() > 8192 { return Err("分享内容过长，请只粘贴一条作品".into()); }
    for (start, _) in input.char_indices() {
        let tail = &input[start..];
        if !tail.starts_with("https://") && !tail.starts_with("http://") { continue; }
        let end = tail.find(|ch: char| ch.is_whitespace() || !ch.is_ascii()
            || matches!(ch, '<' | '>' | '"' | '\'' | ')' | ']' | '}'))
            .unwrap_or(tail.len());
        let candidate = tail[..end].trim_end_matches(['.', ',', ';', '!', '?']);
        let Ok(parsed) = Url::parse(candidate) else { continue };
        let Some(host) = parsed.host_str() else { continue };
        let host = host.to_ascii_lowercase();
        if host == "youtube.com" || host.ends_with(".youtube.com") || host == "youtu.be" {
            return Ok(candidate.to_owned());
        }
    }
    Err("请粘贴包含 YouTube 链接的分享文案或视频链接".into())
}

pub(super) fn configure_anonymous_inspect(command: &mut Command) {
    command.args(["--extractor-args", "youtube:player_client=tv,web_embedded"]);
}

pub(super) fn configure_download(command: &mut Command, quality: Option<u32>) {
    let selection = quality.map(|height| format!(
        "bv*[height={height}][vcodec^=avc1]+ba[acodec^=mp4a]/b[height={height}][ext=mp4]/bv*[height={height}]+ba/b[height={height}]"
    )).unwrap_or_else(|| "bv*[vcodec^=avc1]+ba[acodec^=mp4a]/b[ext=mp4]/bv*[ext=mp4]+ba[ext=m4a]/bv*+ba/b".into());
    command
        .arg("-f")
        .arg(selection)
        .args(["--merge-output-format", "mp4", "--recode-video", "mp4"]);
}
