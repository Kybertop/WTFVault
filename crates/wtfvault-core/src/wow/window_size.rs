use std::process::Child;
use std::ptr::null_mut;
use std::time::Duration;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    UI::WindowsAndMessaging::*,
};

pub fn validate(windowed: bool, size: Option<[i32; 2]>) -> Result<(), String> {
    match size {
        None => Ok(()),
        Some([640..=7680, 480..=4320]) if windowed => Ok(()),
        _ => Err("Choose a window size between 640 × 480 and 7680 × 4320.".into()),
    }
}

struct Search {
    pid: u32,
    window: HWND,
    area: i64,
}

unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> i32 {
    // EnumWindows calls synchronously, with the pointer supplied by find_window.
    let search = &mut *(data as *mut Search);
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid != search.pid || IsWindowVisible(hwnd) == 0 || !GetWindow(hwnd, GW_OWNER).is_null()
        || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0 {
        return 1;
    }
    let mut rect = RECT::default();
    if GetClientRect(hwnd, &mut rect) != 0 && rect.right >= 320 && rect.bottom >= 240 {
        let area = i64::from(rect.right) * i64::from(rect.bottom);
        if area > search.area {
            search.area = area;
            search.window = hwnd;
        }
    }
    1
}

fn find_window(pid: u32) -> HWND {
    let mut search = Search {pid, window: null_mut(), area: 0};
    unsafe { EnumWindows(Some(visit), &mut search as *mut Search as LPARAM); }
    search.window
}

// Use the measured non-client area, including the actual border at the monitor's DPI.
fn resize(hwnd: HWND, pid: u32, [w, h]: [i32; 2]) -> bool {
    unsafe {
        let mut owner = 0;
        GetWindowThreadProcessId(hwnd, &mut owner);
        if owner != pid || IsIconic(hwnd) != 0 { return false; }
        if IsZoomed(hwnd) != 0 {
            ShowWindowAsync(hwnd, SW_RESTORE);
            return false;
        }
        let mut client = RECT::default();
        let mut outer = RECT::default();
        if GetClientRect(hwnd, &mut client) == 0 || GetWindowRect(hwnd, &mut outer) == 0 {
            return false;
        }
        if client.right == w && client.bottom == h { return true; }
        let width = w + outer.right - outer.left - client.right;
        let height = h + outer.bottom - outer.top - client.bottom;
        let (mut x, mut y) = (outer.left, outer.top);
        let mut monitor = MONITORINFO::default();
        monitor.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut monitor) != 0 {
            let r = monitor.rcWork;
            x = x.min(r.right - width).max(r.left);
            y = y.min(r.bottom - height).max(r.top);
        }
        SetWindowPos(hwnd, null_mut(), x, y, width, height,
            SWP_NOACTIVATE | SWP_NOZORDER | SWP_ASYNCWINDOWPOS);
        false // Verify the actual client area on the next poll.
    }
}

/// Keep the child handle open. Never enumerate by title or resize older game sessions.
pub fn fit_new_client(mut child: Child, size: [i32; 2]) -> Result<(), String> {
    let mut last = null_mut();
    let mut stable = 0;
    let mut attempts = 0;
    for _ in 0..120 {
        std::thread::sleep(Duration::from_millis(250));
        if child.try_wait().map_err(|e| e.to_string())?.is_some() { return Ok(()); }
        let hwnd = find_window(child.id());
        if hwnd != last {
            last = hwnd;
            stable = 0;
            attempts = 0;
            continue;
        }
        if hwnd.is_null() || unsafe { IsIconic(hwnd) } != 0 { continue; }
        if resize(hwnd, child.id(), size) {
            stable += 1;
            if stable >= 5 { return Ok(()); }
        } else {
            stable = 0;
            attempts += 1;
            if attempts >= 10 { break; }
        }
    }
    Err(format!("WoW started, but its window could not be set to {} × {}. Check the in-game display settings.", size[0], size[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_and_nonwindowed_overrides() {
        assert!(validate(false, None).is_ok());
        assert!(validate(false, Some([1280,720])).is_err());
        assert!(validate(true, Some([1366,768])).is_ok());
        assert!(validate(true, Some([-1,720])).is_err());
        assert!(validate(true, Some([1920,9999])).is_err());
    }

    #[test]
    fn sizes_client_area_and_rejects_unrelated_pid() {
        unsafe {
            let class: Vec<_> = "STATIC".encode_utf16().chain([0]).collect();
            let hwnd = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), WS_OVERLAPPEDWINDOW,
                0, 0, 400, 300, null_mut(), null_mut(), null_mut(), std::ptr::null());
            assert!(!hwnd.is_null());
            let mut before = RECT::default();
            GetClientRect(hwnd, &mut before);
            resize(hwnd, u32::MAX, [960,540]);
            let mut check = RECT::default();
            GetClientRect(hwnd, &mut check);
            assert_eq!((check.right,check.bottom), (before.right,before.bottom));
            resize(hwnd, std::process::id(), [960,540]);
            GetClientRect(hwnd, &mut check);
            DestroyWindow(hwnd);
            assert_eq!((check.right,check.bottom), (960,540));
        }
    }
}
