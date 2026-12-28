//! Verified macOS engines. The universal rqbit and yt-dlp binaries serve both Mac architectures.
use sha2::{Digest, Sha256};
use std::{fs, io::{Read, Write}, os::unix::fs::PermissionsExt, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering}, OnceLock}, time::Duration};
use tokio::{io::AsyncWriteExt, sync::Mutex};

const RQBIT_URL: &str = "https://github.com/ikatson/rqbit/releases/download/v9.1.0/rqbit-osx-universal";
const RQBIT_HASH: &str = "de978a3ddd9732181745a76d054faccd4df3e3caaae98e487292fea6637f1f73";
const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp_macos";
const YTDLP_HASH: &str = "1f5896e8d8f6a29c97ce1b9831923284cbe852d086a52b9d7286065e5bbed619";

fn arch() -> Result<&'static str, String> {
    if cfg!(target_arch = "aarch64") { Ok("arm64") }
    else if cfg!(target_arch = "x86_64") { Ok("amd64") }
    else { Err("当前 Mac 架构暂不支持".into()) }
}

fn qjs_spec() -> Result<(&'static str, &'static str), String> {
    match arch()? {
        "arm64" => Ok(("https://github.com/quickjs-ng/quickjs/releases/download/v0.18.0/qjs-darwin-arm64",
            "91fe89916d3b0a6c01c4dc8382a99c3c1fd91ecfc214aa81ca051902bcce590d")),
        _ => Ok(("https://github.com/quickjs-ng/quickjs/releases/download/v0.18.0/qjs-darwin-x86_64",
            "fa2c5dc78095daff566b32fab995ced12927875253b84216b91b834af2ef2b74")),
    }
}

fn ffmpeg_spec() -> Result<(&'static str, &'static str), String> {
    match arch()? {
        "arm64" => Ok(("https://github.com/binmgr/ffmpeg/releases/download/v9.1/ffmpeg-darwin-arm64.tar.gz",
            "998769eea460fd501057f0fd6f70121b0e8b3a8af81645d5cc0d44b30af2d9a1")),
        _ => Ok(("https://github.com/binmgr/ffmpeg/releases/download/v9.1/ffmpeg-darwin-amd64.tar.gz",
            "4f5fadb134e379cd86a0b914f1101385454a6d715fe1fecc48b99bf28c3038b1")),
    }
}

fn base() -> Result<PathBuf, String> {
    Ok(super::data_path().parent().ok_or("数据目录无效")?.join("engines"))
}

fn hash_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if read == 0 { break; }
        hash.update(&buffer[..read]);
    }
    Ok(hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

fn verified(path: &Path, expected: &str) -> bool {
    hash_file(path).is_ok_and(|actual| actual.eq_ignore_ascii_case(expected))
}

fn executable(path: &Path) -> Result<(), String> {
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
}

async fn download_verified(url: &str, expected: &str, destination: &Path, stop: &AtomicBool) -> Result<(), String> {
    if verified(destination, expected) { return Ok(()); }
    let parent = destination.parent().ok_or("引擎缓存路径无效")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temporary = parent.join(format!(".download-{}", uuid::Uuid::new_v4()));
    let result = async {
        let client = super::proxy::client_builder().connect_timeout(Duration::from_secs(15))
            .build().map_err(|e| e.to_string())?;
        let mut response = client.get(url).send().await.map_err(|e| format!("获取 Mac 引擎失败：{e}"))?
            .error_for_status().map_err(|e| format!("获取 Mac 引擎失败：{e}"))?;
        super::update::validate_feed_url(response.url().as_str())?;
        let mut file = tokio::fs::File::create(&temporary).await.map_err(|e| e.to_string())?;
        let mut hash = Sha256::new();
        while let Some(chunk) = tokio::time::timeout(Duration::from_secs(60), response.chunk())
            .await.map_err(|_| "Mac 引擎下载超时".to_string())?.map_err(|e| e.to_string())? {
            if stop.load(Ordering::SeqCst) { return Err("准备下载引擎已暂停".into()); }
            hash.update(&chunk);
            file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        }
        file.flush().await.map_err(|e| e.to_string())?;
        drop(file);
        let actual: String = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        if !actual.eq_ignore_ascii_case(expected) { return Err("Mac 引擎 SHA-256 校验失败".into()); }
        if destination.exists() { fs::remove_file(destination).map_err(|e| e.to_string())?; }
        fs::rename(&temporary, destination).map_err(|e| e.to_string())?;
        Ok(())
    }.await;
    if result.is_err() { let _ = fs::remove_file(&temporary); }
    result
}

fn ffmpeg_dir(base: &Path) -> Result<PathBuf, String> {
    Ok(base.join(format!("ffmpeg-9.1-{}", arch()?)))
}

fn ffmpeg_valid(directory: &Path, expected: &str) -> bool {
    fs::read_to_string(directory.join("archive-sha256.txt")).ok().as_deref() == Some(expected)
        && ["ffmpeg", "ffprobe"].iter().all(|name| directory.join(name).is_file())
}

fn unpack_ffmpeg(archive_path: &Path, destination: &Path, expected: &str) -> Result<(), String> {
    let temporary = destination.with_extension(format!("tmp-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temporary).map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        let file = fs::File::open(archive_path).map_err(|e| e.to_string())?;
        let decoder = flate2::read::GzDecoder::new(file);
        let mut archive = tar::Archive::new(decoder);
        let mut found = 0;
        for entry in archive.entries().map_err(|e| e.to_string())? {
            let mut entry = entry.map_err(|e| e.to_string())?;
            if !entry.header().entry_type().is_file() { continue; }
            let path = entry.path().map_err(|e| e.to_string())?;
            let name = path.to_str().unwrap_or("");
            if !matches!(name, "ffmpeg" | "ffprobe") || entry.size() > 64 * 1024 * 1024 { continue; }
            let path = temporary.join(name);
            let mut output = fs::File::create(&path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut output).map_err(|e| e.to_string())?;
            output.flush().map_err(|e| e.to_string())?;
            executable(&path)?;
            found += 1;
        }
        if found != 2 { return Err("Mac FFmpeg 压缩包缺少 ffmpeg 或 ffprobe".into()); }
        fs::write(temporary.join("archive-sha256.txt"), expected).map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Err(error) = result { let _ = fs::remove_dir_all(&temporary); return Err(error); }
    if destination.exists() { fs::remove_dir_all(destination).map_err(|e| e.to_string())?; }
    fs::rename(&temporary, destination).map_err(|e| e.to_string())
}

pub(super) fn installed(name: &str) -> Result<bool, String> {
    let base = base()?;
    match name {
        "rqbit.exe" => Ok(verified(&base.join("rqbit-9.1.0"), RQBIT_HASH)),
        "yt-dlp.exe" => Ok(verified(&base.join("yt-dlp-2026.12.12"), YTDLP_HASH)),
        "ffmpeg.exe" => {
            let (_, hash) = ffmpeg_spec()?;
            Ok(ffmpeg_valid(&ffmpeg_dir(&base)?, hash))
        }
        _ => Err("下载引擎名称无效".into()),
    }
}

pub(super) fn outdated(name: &str) -> bool {
    let Ok(base) = base() else { return false; };
    let prefix = match name { "rqbit.exe" => "rqbit-", "yt-dlp.exe" => "yt-dlp-",
        "ffmpeg.exe" => "ffmpeg-", _ => return false };
    fs::read_dir(base).ok().is_some_and(|entries| entries.flatten().any(|entry|
        entry.file_name().to_string_lossy().starts_with(prefix)))
}

pub(super) async fn tool(name: &str, stop: &AtomicBool) -> Result<PathBuf, String> {
    static INSTALL_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    let _guard = INSTALL_LOCK.get_or_init(|| Mutex::new(())).lock().await;
    let base = base()?;
    match name {
        "rqbit.exe" | "yt-dlp.exe" | "qjs.exe" => {
            let (url, hash, path) = match name {
                "rqbit.exe" => (RQBIT_URL, RQBIT_HASH, base.join("rqbit-9.1.0")),
                "yt-dlp.exe" => (YTDLP_URL, YTDLP_HASH, base.join("yt-dlp-2026.12.12")),
                _ => { let (url, hash) = qjs_spec()?;
                    (url, hash, base.join(format!("qjs-0.18.0-{}", arch()?))) }
            };
            download_verified(url, hash, &path, stop).await?;
            executable(&path)?;
            Ok(path)
        }
        "ffmpeg.exe" => {
            let (url, hash) = ffmpeg_spec()?;
            let directory = ffmpeg_dir(&base)?;
            if ffmpeg_valid(&directory, hash) { return Ok(directory.join("ffmpeg")); }
            let archive = base.join(format!("ffmpeg-9.1-{}.tar.gz", arch()?));
            download_verified(url, hash, &archive, stop).await?;
            let target = directory.clone();
            let input = archive.clone();
            tokio::task::spawn_blocking(move || unpack_ffmpeg(&input, &target, hash))
                .await.map_err(|e| e.to_string())??;
            let _ = fs::remove_file(archive);
            Ok(directory.join("ffmpeg"))
        }
        _ => Err("下载引擎名称无效".into()),
    }
}
