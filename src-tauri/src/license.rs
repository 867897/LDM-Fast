use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, sync::{atomic::{AtomicBool, Ordering}, OnceLock}, time::Duration};

const API: &str = "https://ldmfast.com/api/license/activate";
static MACHINE_HASH: OnceLock<Result<String, String>> = OnceLock::new();
static ACTIVATED: AtomicBool = AtomicBool::new(false);

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct LocalActivation {
    machine_hash: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LicenseStatus {
    pub machine_hash: String,
    pub activated: bool,
}

fn activation_path() -> Result<PathBuf, String> {
    Ok(super::data_path().parent().ok_or("数据目录无效")?.join("activation.json"))
}

fn machine_hash() -> Result<String, String> {
    #[cfg(windows)]
    let id = {
        use winreg::{enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY}, RegKey};
        let key = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags("SOFTWARE\\Microsoft\\Cryptography", KEY_READ | KEY_WOW64_64KEY)
            .map_err(|e| format!("读取机器码失败：{e}"))?;
        let id: String = key.get_value("MachineGuid")
            .map_err(|e| format!("读取机器码失败：{e}"))?;
        if id.is_empty() { return Err("Windows 机器码为空".into()); }
        id
    };
    #[cfg(target_os = "macos")]
    let id = {
        let output = std::process::Command::new("/usr/sbin/ioreg")
            .args(["-rd1", "-c", "IOPlatformExpertDevice"])
            .output().map_err(|e| format!("读取 Mac 机器码失败：{e}"))?;
        if !output.status.success() { return Err("无法读取 Mac 机器码".into()); }
        String::from_utf8_lossy(&output.stdout).lines()
            .find(|line| line.contains("\"IOPlatformUUID\""))
            .and_then(|line| line.split('=').nth(1))
            .map(|value| value.trim().trim_matches('"').to_owned())
            .filter(|value| !value.is_empty())
            .ok_or("Mac 机器码为空")?
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let id = std::env::var("LDM_TEST_MACHINE_ID").map_err(|_| "仅支持 Windows 机器码".to_string())?;
    Ok(Sha256::digest(format!("LDM-Fast-machine-v1:{id}").as_bytes())
        .iter().map(|byte| format!("{byte:02x}")).collect())
}

fn current_machine_hash() -> Result<String, String> {
    MACHINE_HASH.get_or_init(machine_hash).clone()
}

pub(crate) fn initialize() {
    let active = current_machine_hash().is_ok_and(|hash| activated_for_hash(&hash));
    ACTIVATED.store(active, Ordering::SeqCst);
}

pub(crate) fn activated() -> bool {
    ACTIVATED.load(Ordering::SeqCst)
}

fn activated_for_hash(hash: &str) -> bool {
    let Ok(path) = activation_path() else { return false; };
    fs::read(path).ok().and_then(|data| serde_json::from_slice::<LocalActivation>(&data).ok())
        .is_some_and(|saved| saved.machine_hash == hash)
}

#[tauri::command]
pub(crate) fn license_status() -> Result<LicenseStatus, String> {
    Ok(LicenseStatus { machine_hash: current_machine_hash()?, activated: activated() })
}

#[tauri::command]
pub(crate) async fn activate_license(code: String, state: tauri::State<'_, crate::AppState>) -> Result<LicenseStatus, String> {
    let code = code.trim().to_ascii_uppercase();
    if code.len() != 27 || !code.starts_with("LDM-") { return Err("激活码格式无效".into()); }
    let hash = current_machine_hash()?;
    let previous_hash = activation_path().ok().and_then(|path| fs::read(path).ok())
        .and_then(|data| serde_json::from_slice::<LocalActivation>(&data).ok())
        .map(|saved| saved.machine_hash);
    let client = super::proxy::client_builder().connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let endpoint = std::env::var("LDM_LICENSE_API_URL").unwrap_or_else(|_| API.into());
    super::update::validate_feed_url(&endpoint)?;
    let response = client.post(endpoint).json(&serde_json::json!({"code":code,"machineHash":hash,"previousHash":previous_hash}))
        .send().await.map_err(|e| format!("无法连接激活服务器：{e}"))?;
    let status = response.status();
    let data: serde_json::Value = response.json().await.map_err(|_| "激活服务器响应无效".to_string())?;
    if !status.is_success() || data["ok"] != true {
        return Err(data["error"].as_str().unwrap_or("激活失败").to_owned());
    }
    let path = activation_path()?;
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, serde_json::to_vec(&LocalActivation { machine_hash: hash.clone() }).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if path.exists() { fs::remove_file(&path).map_err(|e| e.to_string())?; }
    fs::rename(&temporary, &path).map_err(|e| e.to_string())?;
    ACTIVATED.store(true, Ordering::SeqCst);
    super::schedule_queued(&state);
    Ok(LicenseStatus { activated: true, machine_hash: hash })
}
