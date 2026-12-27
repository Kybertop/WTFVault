#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Wait before taking the single-instance lock, without running a shell.
    #[cfg(windows)]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--after-update")) {
        use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
        use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
        if let Some(pid) = std::env::args_os().nth(2).and_then(|s| s.to_str()?.parse().ok()) {
            // SAFETY: this handle is only used for waiting and closed exactly once.
            unsafe {
                let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
                if !handle.is_null() {
                    let result = WaitForSingleObject(handle, 30000);
                    CloseHandle(handle);
                    if result != WAIT_OBJECT_0 { return; }
                }
            }
        }
    }
    wtfvault_app_lib::run();
}
