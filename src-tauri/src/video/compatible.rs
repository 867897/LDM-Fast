use crate::engine_install::tool;
use std::{fs, path::PathBuf, sync::atomic::AtomicBool};
use tokio::process::Command;

pub(super) async fn make_compatible(source: PathBuf) -> Result<PathBuf, String> {
    let ffmpeg = tool("ffmpeg.exe", &AtomicBool::new(false)).await?;
    let probe = ffmpeg.with_file_name("ffprobe.exe");
    let mut command = Command::new(probe);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let output = command.args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(&source)
        .output()
        .await
        .map_err(|error| format!("检查视频编码失败：{error}"))?;
    if !output.status.success() {
        return Err("下载的视频无法读取，不能保存为 MP4".into());
    }
    if String::from_utf8_lossy(&output.stdout).trim() == "h264"
        && source.extension().and_then(|ext| ext.to_str()) == Some("mp4")
    {
        return Ok(source);
    }

    let converted = source.with_extension("compatible.mp4");
    let _ = fs::remove_file(&converted);
    let mut command = Command::new(ffmpeg);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let output = command.kill_on_drop(true)
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
        .arg(&source)
        .args([
            "-map",
            "0:v:0",
            "-map",
            "0:a:0?",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "21",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "160k",
            "-movflags",
            "+faststart",
            "-y",
        ])
        .arg(&converted)
        .output()
        .await
        .map_err(|error| format!("转换兼容 MP4 失败：{error}"))?;
    if !output.status.success() {
        let _ = fs::remove_file(&converted);
        return Err(format!(
            "转换兼容 MP4 失败：{}",
            String::from_utf8_lossy(&output.stderr)
                .chars()
                .take(300)
                .collect::<String>()
        ));
    }
    fs::remove_file(&source).map_err(|error| format!("清理原始视频失败：{error}"))?;
    Ok(converted)
}
