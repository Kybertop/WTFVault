use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, POINT, RECT},
    Graphics::Gdi::*,
    System::Threading::*,
    UI::WindowsAndMessaging::*,
};

#[derive(Serialize)]
pub struct Track {
    app: String,
    title: String,
    artist: String,
    playing: bool,
    previous: bool,
    next: bool,
    toggle: bool,
    cover: Option<String>,
}

fn cover(props: &Properties) -> Option<String> {
    let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()?;
    if !(12..=1_048_576).contains(&size) { return None; }
    let buf = Buffer::Create(size as u32).ok()?;
    let data = stream.ReadAsync(&buf, size as u32, InputStreamOptions::None).ok()?.get().ok()?;
    if data.Length().ok()? != size as u32 { return None; }
    let reader = DataReader::FromBuffer(&data).ok()?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let mime = if bytes.starts_with(&[255,216,255]) { "jpeg" }
        else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") { "png" }
        else if bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" { "webp" }
        else { return None; };
    Some(format!("data:image/{mime};base64,{}", STANDARD.encode(bytes)))
}

fn current() -> Option<windows::Media::Control::GlobalSystemMediaTransportControlsSession> {
    Manager::RequestAsync().ok()?.get().ok()?.GetCurrentSession().ok()
}

fn read_track(previous: Option<[String;3]>) -> Option<Track> {
    let session = current()?;
    let info = session.GetPlaybackInfo().ok()?;
    let controls = info.Controls().ok()?;
    let playing = info.PlaybackStatus().ok()? == Status::Playing;
    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let app = session.SourceAppUserModelId().ok()?.to_string();
    let title = props.Title().unwrap_or_default().to_string();
    let artist = props.Artist().unwrap_or_default().to_string();
    let cached = previous.is_some_and(|[a,t,b]| a == app && t == title && b == artist);
    Some(Track {
        app, title, artist, playing,
        previous: controls.IsPreviousEnabled().unwrap_or(false),
        next: controls.IsNextEnabled().unwrap_or(false),
        toggle: controls.IsPlayPauseToggleEnabled().unwrap_or(false)
            || (if playing { controls.IsPauseEnabled() } else { controls.IsPlayEnabled() }).unwrap_or(false),
        cover: if cached { None } else { cover(&props) },
    })
}

#[tauri::command]
pub async fn media_track(previous: Option<[String;3]>) -> Option<Track> {
    tauri::async_runtime::spawn_blocking(move || read_track(previous)).await.ok().flatten()
}

#[tauri::command]
pub async fn media_control(app_id: String, action: String) -> bool {
    tauri::async_runtime::spawn_blocking(move || playback(Some(&app_id), &action))
        .await.ok().flatten().unwrap_or(false)
}

fn playback(app_id: Option<&str>, action: &str) -> Option<bool> {
        let session = current()?;
        if let Some(id) = app_id {
            if session.SourceAppUserModelId().ok()?.to_string() != id { return None; }
        }
        let info = session.GetPlaybackInfo().ok()?;
        let command = match action {
            "previous" => session.TrySkipPreviousAsync(),
            "next" => session.TrySkipNextAsync(),
            "toggle" if info.Controls().ok()?.IsPlayPauseToggleEnabled().unwrap_or(false) =>
                session.TryTogglePlayPauseAsync(),
            "toggle" if info.PlaybackStatus().ok()? == Status::Playing => session.TryPauseAsync(),
            "toggle" => session.TryPlayAsync(),
            _ => return None,
        };
        command.ok()?.get().ok()
}

pub(crate) fn is_game(hwnd: HWND) -> bool {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 { return false; }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() { return false; }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        ok != 0 && String::from_utf16_lossy(&buf[..len as usize]).rsplit('\\')
            .next().is_some_and(|exe| wtfvault_core::safety::guards::WOW_PROCESS_NAMES
                .iter().any(|name| exe.eq_ignore_ascii_case(name)))
    }
}

#[derive(Deserialize)]
pub struct Layout {
    enabled: bool,
    x: f64,
    y: f64,
    hover: bool,
    available: bool,
    locked: bool,
}

#[derive(Serialize, Default)]
pub struct View {
    active: bool,
    editing: bool,
    width: i32,
    height: i32,
}

// The native bar draws a 240ms highlight on release. No screen polling at rest.
// Restrict sampling to five points next to an actual click in foreground WoW.
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
static NATIVE: AtomicBool = AtomicBool::new(false);
static START: std::sync::Once = std::sync::Once::new();

#[tauri::command]
pub fn native_media(window: tauri::WebviewWindow, enabled: bool) {
    if window.label() != "media" { return; }
    NATIVE.store(enabled, Ordering::Release);
    if enabled { START.call_once(|| { std::thread::spawn(native_loop); }); }
}

fn decode(colors: [u32;5]) -> Option<&'static str> {
    let matches = |pixel:u32, rgb:[u32;3]| pixel != u32::MAX && rgb.iter().enumerate()
        .all(|(i,c)| ((pixel >> (i*8)) & 255).abs_diff(*c) <= 48);
    if ![0,4].iter().all(|i| matches(colors[*i],[32,112,240])) ||
        ![1,3].iter().all(|i| matches(colors[*i],[158,226,255])) { return None; }
    [([168,92,245],"previous"),([32,227,169],"toggle"),([255,156,56],"next")]
        .into_iter().find(|(rgb,_)| matches(colors[2],*rgb)).map(|(_,action)| action)
}

fn native_loop() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState,VK_LBUTTON};
    let mut pressed = std::ptr::null_mut();
    loop {
        if !NATIVE.load(Ordering::Acquire) {
            pressed = std::ptr::null_mut();
            std::thread::sleep(Duration::from_millis(400));
            continue;
        }
        std::thread::sleep(Duration::from_millis(12));
        unsafe {
            let fg = GetForegroundWindow();
            if GetAsyncKeyState(VK_LBUTTON as i32) < 0 {
                pressed = fg;
                continue;
            }
            if std::mem::replace(&mut pressed,std::ptr::null_mut()) != fg || fg.is_null() || !is_game(fg) {
                continue;
            }
            let mut cursor = POINT::default();
            let mut origin = POINT::default();
            let mut rect = RECT::default();
            if GetCursorPos(&mut cursor)==0 || GetClientRect(fg,&mut rect)==0 ||
                ClientToScreen(fg,&mut origin)==0 || cursor.x-origin.x < 15 ||
                cursor.x-origin.x >= rect.right-15 || cursor.y < origin.y ||
                cursor.y >= origin.y+rect.bottom { continue; }
            std::thread::sleep(Duration::from_millis(72));
            if !NATIVE.load(Ordering::Acquire) || fg != GetForegroundWindow() { continue; }
            let dc = GetDC(std::ptr::null_mut());
            if dc.is_null() { continue; }
            let colors = [-12,-6,0,6,12].map(|x| GetPixel(dc,cursor.x+x,cursor.y));
            ReleaseDC(std::ptr::null_mut(),dc);
            if let Some(action) = decode(colors) {
                if NATIVE.load(Ordering::Acquire) && fg == GetForegroundWindow() {
                    let _ = playback(None,action);
                    // Do not decode a second click on the same fading highlight.
                    std::thread::sleep(Duration::from_millis(175));
                }
            }
        }
    }
}

#[tauri::command]
pub fn media_layout(window: tauri::WebviewWindow, layout: Layout) -> View {
    if window.label() != "media" { return View::default(); }
    let Ok(handle) = window.hwnd() else { return View::default() };
    unsafe {
        let widget = handle.0 as HWND;
        let fg = GetForegroundWindow();
        let mut rect = RECT::default();
        let mut frame = RECT::default();
        let mut origin = POINT::default();
        let hide = || { if IsWindowVisible(widget) != 0 { ShowWindow(widget,SW_HIDE); } };
        if !layout.enabled || !is_game(fg) || GetClientRect(fg,&mut rect) == 0
            || ClientToScreen(fg,&mut origin) == 0 || GetWindowRect(widget,&mut frame) == 0 {
            hide();
            return View::default();
        }
        let w = frame.right-frame.left;
        let h = frame.bottom-frame.top;
        let width = rect.right-w-16;
        let height = rect.bottom-h-16;
        if width < 0 || height < 0 { hide(); return View::default(); }
        let view = View {active:true,editing:false,width,height};
        let x = origin.x + 8 + (layout.x.clamp(0.,1.) * width as f64).round() as i32;
        let y = origin.y + 8 + (layout.y.clamp(0.,1.) * height as f64).round() as i32;
        let mut cursor = POINT::default();
        let hovered = GetCursorPos(&mut cursor) != 0 && (x..x+w).contains(&cursor.x)
            && (y..y+h).contains(&cursor.y);
        if !layout.available || (layout.hover && !hovered && layout.locked) {
            hide();
        } else if frame.left != x || frame.top != y || IsWindowVisible(widget) == 0 {
            SetWindowPos(widget,HWND_TOPMOST,x,y,0,0,SWP_NOSIZE|SWP_NOACTIVATE|SWP_SHOWWINDOW);
        }
        view
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires an interactive Windows desktop"]
    fn windows_session_manager() {
        let manager = Manager::RequestAsync().unwrap().get().unwrap();
        if manager.GetCurrentSession().is_ok() {
            assert!(read_track(None).is_some());
            println!("Read current playback metadata.");
        }
    }

    #[test]
    fn native_highlight_is_action_specific() {
        let code = |center| decode([0xf07020,0xffe29e,center,0xffe29e,0xf07020]);
        assert_eq!(code(0xf55ca8),Some("previous"));
        assert_eq!(code(0xa9e320),Some("toggle"));
        assert_eq!(code(0x389cff),Some("next"));
        assert_eq!(code(0xffffff),None);
        assert_eq!(decode([0xa9e320;5]),None);
    }
}
