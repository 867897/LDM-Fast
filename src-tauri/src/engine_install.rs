use sha2::{Digest, Sha256};
#[cfg(not(test))]
use std::sync::OnceLock;
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio::io::AsyncWriteExt;
#[cfg(not(test))]
use tokio::sync::Mutex;

#[cfg(not(test))]
const RQBIT_URL: &str = "https://github.com/ikatson/rqbit/releases/download/v9.1.0/rqbit.exe";
const RQBIT_SHA256: &str = "9fb0c0dbe63ea7ca04611039e0244e570d115e79d3a0d4ac2bba22b9d80f3cbc";
#[cfg(not(test))]
const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp.exe";
const YTDLP_SHA256: &str = "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6";
const QUICKJS_SHA256: &str = "ff03398d74ea6e6bd3a8e58058f7003225abcac229d7d57775b7aaae812a49c7";
#[cfg(not(test))]
const QUICKJS_BINARY: &[u8] = include_bytes!("../../tools/qjs.exe");
#[cfg(not(test))]
const FFMPEG_URL: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/autobuild-2026-12-21-22-18/ffmpeg-N-130525-gb9328a5bc5-win64-gpl-shared.zip";
const FFMPEG_SHA256: &str = "38e9766c5accc8d9d2fa3467971f0c222cba862ec236f1c101098a84e58e61aa";
const FFMPEG_PREFIX: &str = "ffmpeg-N-130525-gb9328a5bc5-win64-gpl-shared/";
const FFMPEG_FILES: &[(&str, u64)] = &[
    ("avcodec-63.dll", 123_984_384),
    ("avdevice-63.dll", 4_950_528),
    ("avfilter-12.dll", 38_237_696),
    ("avformat-63.dll", 23_597_568),
    ("avutil-61.dll", 3_064_832),
    ("ffmpeg.exe", 578_560),
    ("ffprobe.exe", 278_528),
    ("LICENSE.txt", 35_147),
    ("swresample-7.dll", 754_688),
    ("swscale-10.dll", 2_592_768),
];

fn hash_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(hash_hex(&hasher.finalize()))
}

fn verified(path: &Path, hash: &str) -> bool {
    path.is_file()
        && sha256_file(path)
            .map(|actual| actual.eq_ignore_ascii_case(hash))
            .unwrap_or(false)
}

async fn download_verified(
    url: &str,
    hash: &str,
    destination: &Path,
    stop: &AtomicBool,
) -> Result<(), String> {
    if verified(destination, hash) {
        return Ok(());
    }
    let parent = destination.parent().ok_or("引擎缓存路径无效")?;
    fs::create_dir_all(parent).map_err(|e| format!("无法创建引擎缓存：{e}"))?;
    let temporary = parent.join(format!(".download-{}", uuid::Uuid::new_v4()));
    let result = async {
        let client = super::proxy::client_builder()
            .connect_timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;
        let mut response = client
            .get(url)
            .send()
            .await
            .map_err(|e| format!("获取下载引擎失败：{e}"))?;
        super::update::validate_feed_url(response.url().as_str())?;
        if !response.status().is_success() {
            return Err(format!("获取下载引擎失败：HTTP {}", response.status()));
        }
        let mut file = tokio::fs::File::create(&temporary)
            .await
            .map_err(|e| e.to_string())?;
        let mut hasher = Sha256::new();
        loop {
            if stop.load(Ordering::SeqCst) {
                return Err("准备下载引擎已暂停".into());
            }
            let chunk = tokio::time::timeout(Duration::from_secs(60), response.chunk())
                .await
                .map_err(|_| "下载引擎连接超时".to_string())?
                .map_err(|e| format!("下载引擎中断：{e}"))?;
            let Some(chunk) = chunk else {
                break;
            };
            hasher.update(&chunk);
            file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        }
        file.flush().await.map_err(|e| e.to_string())?;
        drop(file);
        let actual = hash_hex(&hasher.finalize());
        if !actual.eq_ignore_ascii_case(hash) {
            return Err("下载引擎校验失败，请稍后重试".into());
        }
        if destination.exists() {
            fs::remove_file(destination).map_err(|e| e.to_string())?;
        }
        fs::rename(&temporary, destination).map_err(|e| e.to_string())?;
        Ok(())
    }
    .await;
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn valid_ffmpeg(directory: &Path) -> bool {
    fs::read_to_string(directory.join("archive-sha256.txt"))
        .ok()
        .as_deref()
        == Some(FFMPEG_SHA256)
        && FFMPEG_FILES.iter().all(|(name, size)| {
            fs::metadata(directory.join(name))
                .map(|metadata| metadata.len() == *size)
                .unwrap_or(false)
        })
}

pub(super) fn installed(name: &str) -> Result<bool, String> {
    let base = super::data_path()
        .parent()
        .ok_or("数据目录无效")?
        .join("engines");
    match name {
        "rqbit.exe" => Ok(verified(&base.join("rqbit-9.1.0.exe"), RQBIT_SHA256)),
        "yt-dlp.exe" => Ok(verified(&base.join("yt-dlp-2026.12.12.exe"), YTDLP_SHA256)),
        "ffmpeg.exe" => Ok(valid_ffmpeg(&base.join("ffmpeg-b9328a5bc5"))),
        _ => Err("下载引擎名称无效".into()),
    }
}

pub(super) fn outdated(name: &str) -> bool {
    let Some(base) = super::data_path().parent().map(|p| p.join("engines")) else { return false; };
    let prefix = match name {
        "rqbit.exe" => "rqbit-",
        "yt-dlp.exe" => "yt-dlp-",
        "ffmpeg.exe" => "ffmpeg-",
        _ => return false,
    };
    fs::read_dir(base).ok().is_some_and(|entries| entries.flatten().any(|entry|
        entry.file_name().to_string_lossy().starts_with(prefix)))
}

fn unpack_ffmpeg(archive_path: &Path, parent: &Path) -> Result<PathBuf, String> {
    let target = parent.join("ffmpeg-b9328a5bc5");
    if valid_ffmpeg(&target) {
        return Ok(target);
    }
    let temporary = parent.join(format!(".ffmpeg-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temporary).map_err(|e| format!("无法准备 FFmpeg：{e}"))?;
    let result = (|| -> Result<(), String> {
        let file = fs::File::open(archive_path).map_err(|e| e.to_string())?;
        let mut archive =
            zip::ZipArchive::new(file).map_err(|e| format!("FFmpeg 压缩包损坏：{e}"))?;
        for &(name, size) in FFMPEG_FILES {
            let entry_name = if name == "LICENSE.txt" {
                format!("{FFMPEG_PREFIX}{name}")
            } else {
                format!("{FFMPEG_PREFIX}bin/{name}")
            };
            let mut entry = archive
                .by_name(&entry_name)
                .map_err(|e| format!("FFmpeg 缺少 {name}：{e}"))?;
            if entry.size() != size {
                return Err(format!("FFmpeg 文件大小不符：{name}"));
            }
            let mut output = fs::File::create(temporary.join(name)).map_err(|e| e.to_string())?;
            let count = std::io::copy(&mut entry, &mut output).map_err(|e| e.to_string())?;
            if count != size {
                return Err(format!("FFmpeg 解压不完整：{name}"));
            }
            output.flush().map_err(|e| e.to_string())?;
        }
        fs::write(temporary.join("archive-sha256.txt"), FFMPEG_SHA256)
            .map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_dir_all(&temporary);
        return Err(error);
    }
    if valid_ffmpeg(&target) {
        let _ = fs::remove_dir_all(&temporary);
        return Ok(target);
    }
    if target.exists() {
        fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
    }
    fs::rename(&temporary, &target).map_err(|e| format!("无法安装 FFmpeg：{e}"))?;
    Ok(target)
}

#[cfg(not(test))]
pub(super) async fn tool(name: &str, stop: &AtomicBool) -> Result<PathBuf, String> {
    static RQBIT_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    static YTDLP_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    static FFMPEG_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    static QUICKJS_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    let lock = match name {
        "rqbit.exe" => &RQBIT_LOCK,
        "yt-dlp.exe" => &YTDLP_LOCK,
        "ffmpeg.exe" => &FFMPEG_LOCK,
        "qjs.exe" => &QUICKJS_LOCK,
        _ => return Err("下载引擎名称无效".into()),
    };
    let _guard = lock.get_or_init(|| Mutex::new(())).lock().await;
    let base = super::data_path()
        .parent()
        .ok_or("数据目录无效")?
        .join("engines");
    match name {
        "qjs.exe" => {
            let path = base.join("qjs-0.18.0.exe");
            if !verified(&path, QUICKJS_SHA256) {
                if hash_hex(&Sha256::digest(QUICKJS_BINARY)) != QUICKJS_SHA256 {
                    return Err("内置 QuickJS 校验失败".into());
                }
                fs::create_dir_all(&base).map_err(|e| e.to_string())?;
                let temporary = base.join(format!(".qjs-{}", uuid::Uuid::new_v4()));
                let result = (|| {
                    fs::write(&temporary, QUICKJS_BINARY).map_err(|e| e.to_string())?;
                    if path.exists() {
                        fs::remove_file(&path).map_err(|e| e.to_string())?;
                    }
                    fs::rename(&temporary, &path).map_err(|e| e.to_string())
                })();
                if result.is_err() {
                    let _ = fs::remove_file(&temporary);
                }
                result?;
            }
            Ok(path)
        }
        "rqbit.exe" => {
            let path = base.join("rqbit-9.1.0.exe");
            download_verified(RQBIT_URL, RQBIT_SHA256, &path, stop).await?;
            Ok(path)
        }
        "yt-dlp.exe" => {
            let path = base.join("yt-dlp-2026.12.12.exe");
            download_verified(YTDLP_URL, YTDLP_SHA256, &path, stop).await?;
            Ok(path)
        }
        "ffmpeg.exe" => {
            let directory = base.join("ffmpeg-b9328a5bc5");
            if valid_ffmpeg(&directory) {
                return Ok(directory.join("ffmpeg.exe"));
            }
            let archive = base.join("ffmpeg-b9328a5bc5.zip");
            download_verified(FFMPEG_URL, FFMPEG_SHA256, &archive, stop).await?;
            if stop.load(Ordering::SeqCst) {
                return Err("准备下载引擎已暂停".into());
            }
            let parent = base.clone();
            let result = tokio::task::spawn_blocking(move || unpack_ffmpeg(&archive, &parent))
                .await
                .map_err(|e| e.to_string())??;
            let _ = fs::remove_file(base.join("ffmpeg-b9328a5bc5.zip"));
            Ok(result.join("ffmpeg.exe"))
        }
        _ => Err("下载引擎名称无效".into()),
    }
}

#[cfg(test)]
pub(super) async fn tool(name: &str, _stop: &AtomicBool) -> Result<PathBuf, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tools")
        .join(name);
    path.is_file()
        .then_some(path)
        .ok_or_else(|| format!("测试引擎缺失：{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_quickjs_matches_pinned_release() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("tools")
            .join("qjs.exe");
        assert!(verified(&path, QUICKJS_SHA256));
        let output = std::process::Command::new(path)
            .arg("--version")
            .output()
            .unwrap();
        assert!(output.status.success());
    }

    #[test]
    fn pinned_ffmpeg_archive_extracts_and_runs() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("tools")
            .join("ffmpeg-pinned.zip");
        assert!(verified(&source, FFMPEG_SHA256));
        let root =
            std::env::temp_dir().join(format!("lsr-ffmpeg-install-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let directory = unpack_ffmpeg(&source, &root).unwrap();
        assert!(valid_ffmpeg(&directory));
        assert!(std::process::Command::new(directory.join("ffmpeg.exe"))
            .arg("-version")
            .output()
            .unwrap()
            .status
            .success());
        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn downloaded_engine_requires_matching_sha256() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let serving = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = [0u8; 2048];
                let _ = stream.read(&mut request).await;
                let _ = stream
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
                    )
                    .await;
            }
        });
        let root =
            std::env::temp_dir().join(format!("lsr-engine-download-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let dest = root.join("tool.exe");
        let stop = AtomicBool::new(false);
        let url = format!("http://{address}/tool.exe");
        assert!(download_verified(&url, "bad", &dest, &stop).await.is_err());
        assert!(!dest.exists());
        let hash = hash_hex(&Sha256::digest(b"hello"));
        download_verified(&url, &hash, &dest, &stop).await.unwrap();
        assert_eq!(fs::read(dest).unwrap(), b"hello");
        serving.await.unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}
