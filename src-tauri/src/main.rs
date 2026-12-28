#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--apply-update") {
        lsr_download_lib::update::run_helper(std::env::args().skip(2).collect());
        return;
    }
    #[cfg(windows)]
    if !lsr_download_lib::single_instance::claim_or_signal() {
        return;
    }
    lsr_download_lib::run()
}
