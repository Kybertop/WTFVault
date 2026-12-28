//! Desktop placement only. Never forwards controls or changes game settings.
use std::collections::BTreeMap;
use std::sync::Mutex;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    UI::WindowsAndMessaging::*,
};

type Key = (u32, usize);
static ORIGINAL: Mutex<BTreeMap<Key,WINDOWPLACEMENT>> = Mutex::new(BTreeMap::new());

unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> i32 {
    if IsWindowVisible(hwnd) != 0 && GetWindow(hwnd,GW_OWNER).is_null()
        && GetWindowLongW(hwnd,GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION
        && GetWindowLongW(hwnd,GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0
        && crate::media::is_game(hwnd) {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd,&mut pid);
        let mut placement = WINDOWPLACEMENT::default();
        placement.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
        if GetWindowPlacement(hwnd,&mut placement) != 0 {
            let rect = placement.rcNormalPosition;
            if rect.right-rect.left >= 320 && rect.bottom-rect.top >= 240 {
                (*(data as *mut BTreeMap<Key,WINDOWPLACEMENT>)).insert((pid,hwnd as usize),placement);
            }
        }
    }
    1
}

fn grid(w:i32,h:i32,n:i32,columns:i32) -> Result<Vec<[i32;4]>,String> {
    if n < 1 { return Err("Open WoW in windowed mode first.".into()); }
    let cols = if columns==0 {
        ((n as f64).sqrt().ceil() as i32).min(n)
    } else { columns.clamp(1,n) };
    let rows = (n+cols-1)/cols;
    if w/cols < 480 || h/rows < 320 {
        return Err("Not enough space. Try fewer columns or a larger monitor.".into());
    }
    Ok((0..n).map(|i| {
        let r = i/cols;
        let c = i%cols;
        let count = (n-r*cols).min(cols);
        let x = w*c/count;
        let y = h*r/rows;
        [x,y,w*(c+1)/count-x,h*(r+1)/rows-y]
    }).collect())
}

#[tauri::command]
pub fn window_layout(window: tauri::WebviewWindow, action:String, columns:i32) -> Result<usize,String> {
    if window.label()!="main" { return Err("Open the launcher first.".into()); }
    let mut saved = ORIGINAL.lock().map_err(|_| "Window manager unavailable.")?;
    let mut clients: BTreeMap<Key,WINDOWPLACEMENT> = BTreeMap::new();
    unsafe {
        if EnumWindows(Some(collect), &mut clients as *mut _ as LPARAM)==0 {
            return Err("Could not list windows.".into());
        }
        saved.retain(|key,_| clients.contains_key(key));
        if action=="count" { return Ok(clients.len()); }
        let mut changed=0;
        if action=="restore" {
            saved.retain(|&(_,handle),p| {
                let hwnd = handle as HWND;
                if !crate::media::is_game(hwnd) || SetWindowPlacement(hwnd,p)==0 { return true; }
                changed+=1;
                false
            });
            return if changed==0 {Err("No previous layout in this session.".into())} else {Ok(changed)};
        }
        if action!="tile" { return Err("Unknown layout.".into()); }
        let monitor = MonitorFromWindow(window.hwnd().map_err(|e|e.to_string())?.0,MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO::default();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor,&mut info)==0 { return Err("Monitor unavailable.".into()); }
        let RECT {left,top,right,bottom}=info.rcWork;
        let cells = grid(right-left,bottom-top,clients.len() as i32,columns)?;
        for ((key,placement),[x,y,w,h]) in clients.into_iter().zip(cells) {
            let hwnd = key.1 as HWND;
            if !crate::media::is_game(hwnd) { continue; }
            saved.entry(key).or_insert(placement);
            if IsZoomed(hwnd)!=0 || IsIconic(hwnd)!=0 { ShowWindow(hwnd,SW_RESTORE); }
            if SetWindowPos(hwnd,std::ptr::null_mut(),left+x,top+y,w,h,SWP_NOACTIVATE|SWP_NOZORDER)!=0 {
                changed+=1;
            }
        }
        if changed==0 {return Err("No windows could be moved.".into());}
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tile_full_work_area() {
        for n in 1..=8 {
            let cells = grid(2561,1381,n,0).unwrap();
            assert_eq!(cells.len(),n as usize);
            assert_eq!(cells.iter().map(|[_,_,w,h]| w*h).sum::<i32>(),2561*1381);
            for (i,[x,y,w,h]) in cells.iter().enumerate() {
                assert!(x+w<=2561 && y+h<=1381);
                for [a,b,c,d] in &cells[..i] {
                    assert!(a+c<=*x || b+d<=*y || x+w<=*a || y+h<=*b);
                }
            }
        }
        assert!(grid(900,600,4,0).is_err());
    }
}
