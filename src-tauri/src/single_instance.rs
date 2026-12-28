//! Windows single-instance handoff: a second launch raises the already running window.

#[cfg(windows)]
const MUTEX_NAME: &str = "Local\\LDMFast-SingleInstance";
#[cfg(windows)]
const RESTORE_EVENT: &str = "Local\\LDMFast-RestoreWindow";

#[cfg(windows)]
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn restore_legacy_window() -> bool {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
        },
        UI::WindowsAndMessaging::{
            FindWindowW, GetWindowThreadProcessId, SetForegroundWindow, ShowWindow, SW_RESTORE,
            SW_SHOW,
        },
    };
    unsafe {
        let title = wide("LDM Fast");
        let window = FindWindowW(std::ptr::null(), title.as_ptr());
        if window.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, &mut pid);
        if pid == 0 || pid == std::process::id() {
            return false;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let mut buffer = [0u16; 32768];
        let mut size = buffer.len() as u32;
        let found = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size) != 0;
        CloseHandle(process);
        if !found {
            return false;
        }
        let path = String::from_utf16_lossy(&buffer[..size as usize]);
        let name = std::path::Path::new(&path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !name.starts_with("ldm fast") && name != "lsr-download.exe" {
            return false;
        }
        ShowWindow(window, SW_SHOW);
        ShowWindow(window, SW_RESTORE);
        SetForegroundWindow(window);
        true
    }
}

#[cfg(windows)]
pub fn claim_or_signal() -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS},
        System::Threading::{CreateMutexW, OpenEventW, SetEvent, EVENT_MODIFY_STATE},
    };
    let name = wide(MUTEX_NAME);
    unsafe {
        let mutex = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if mutex.is_null() {
            return false;
        }
        if GetLastError() != ERROR_ALREADY_EXISTS {
            if restore_legacy_window() {
                CloseHandle(mutex);
                return false;
            }
            return true;
        }
        CloseHandle(mutex);
        let event_name = wide(RESTORE_EVENT);
        for _ in 0..40 {
            let event = OpenEventW(EVENT_MODIFY_STATE, 0, event_name.as_ptr());
            if !event.is_null() {
                SetEvent(event);
                CloseHandle(event);
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    let _ = restore_legacy_window();
    false
}

#[cfg(windows)]
pub fn listen(app: tauri::AppHandle) {
    use tauri::Manager;
    use windows_sys::Win32::{
        Foundation::{CloseHandle, WAIT_OBJECT_0},
        System::Threading::{CreateEventW, WaitForSingleObject, INFINITE},
    };
    std::thread::spawn(move || unsafe {
        let name = wide(RESTORE_EVENT);
        let event = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
        if event.is_null() {
            return;
        }
        loop {
            if WaitForSingleObject(event, INFINITE) != WAIT_OBJECT_0 {
                break;
            }
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }
        CloseHandle(event);
    });
}

#[cfg(not(windows))]
pub fn claim_or_signal() -> bool {
    true
}
#[cfg(not(windows))]
pub fn listen(_app: tauri::AppHandle) {}
