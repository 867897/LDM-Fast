use reqwest::Url;
use tokio::process::Command;

pub(super) fn share_url(input: &str) -> Result<String, String> {
    if input.len() > 8192 { return Err("分享内容过长，请只粘贴一条帖子".into()); }
    for (start, _) in input.char_indices() {
        let tail = &input[start..];
        if !tail.starts_with("https://") && !tail.starts_with("http://") { continue; }
        let end = tail.find(|ch: char| ch.is_whitespace() || !ch.is_ascii()
            || matches!(ch, '<' | '>' | '"' | '\'' | ')' | ']' | '}'))
            .unwrap_or(tail.len());
        let candidate = tail[..end].trim_end_matches(['.', ',', ';', '!', '?']);
        if let Some(url) = canonical_url(candidate) { return Ok(url); }
    }
    Err("请粘贴包含 X 帖子链接的分享文案或链接".into())
}

pub(super) fn configure_download(command: &mut Command, quality: Option<u32>) {
    if let Some(height) = quality {
        command.arg("-f").arg(format!("b[height={height}]/bv[height={height}]+ba"));
        command.args(["--merge-output-format", "mp4"]);
    }
}

pub(super) fn is_host(host: &str) -> bool {
    ["x.com", "twitter.com"]
        .iter()
        .any(|root| host == *root || host.ends_with(&format!(".{root}")))
}

pub(super) fn canonical_url(source: &str) -> Option<String> {
    let parsed = Url::parse(source).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") || !is_host(parsed.host_str()?) {
        return None;
    }
    let parts: Vec<_> = parsed
        .path_segments()?
        .filter(|part| !part.is_empty())
        .collect();
    let (handle, id) = match parts.as_slice() {
        [handle, "status", id] => (*handle, *id),
        ["i", "web", "status", id] => ("i", *id),
        _ => return None,
    };
    if !handle
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || !(10..=25).contains(&id.len())
        || !id.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some(format!("https://x.com/{handle}/status/{id}"))
}

pub(super) fn cookie_domain_allowed(domain: &str) -> bool {
    is_host(domain)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn x_post_urls_are_normalized_without_tracking_query() {
        assert_eq!(
            canonical_url("https://twitter.com/elonmusk/status/2135458009702666748?s=20"),
            Some("https://x.com/elonmusk/status/2135458009702666748".into())
        );
        assert_eq!(canonical_url("https://x.com/home"), None);
        assert_eq!(
            canonical_url("https://notx.com/elonmusk/status/2135458009702666748"),
            None
        );
    }

    #[test]
    fn x_share_text_extracts_post_without_tracking() {
        assert_eq!(share_url("看看 https://x.com/halfxai/status/2136105369546207293?s=20 这个视频").unwrap(),
            "https://x.com/halfxai/status/2136105369546207293");
        assert!(share_url("https://notx.com/halfxai/status/2136105369546207293").is_err());
        assert!(share_url("https://x.com/halfxai").is_err());
    }
}
