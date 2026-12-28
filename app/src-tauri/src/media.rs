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
    tauri::async_runtime::spawn_blocking(move || -> Option<bool> {
        let session = current()?;
        if session.SourceAppUserModelId().ok()?.to_string() != app_id { return None; }
        let info = session.GetPlaybackInfo().ok()?;
        let command = match action.as_str() {
            "previous" => session.TrySkipPreviousAsync(),
            "next" => session.TrySkipNextAsync(),
            "toggle" if info.Controls().ok()?.IsPlayPauseToggleEnabled().unwrap_or(false) =>
                session.TryTogglePlayPauseAsync(),
            "toggle" if info.PlaybackStatus().ok()? == Status::Playing => session.TryPauseAsync(),
            "toggle" => session.TryPlayAsync(),
            _ => return None,
        };
        command.ok()?.get().ok()
    }).await.ok().flatten().unwrap_or(false)
}

fn is_game(hwnd: HWND) -> bool {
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
    companion: bool,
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

// Three 6px squares drawn by Companion at the top left of the WoW client.
// Only sample their centers, only for the foreground game and with explicit opt-in.
fn marker(origin: POINT) -> (bool, bool) {
    unsafe {
        let dc = GetDC(std::ptr::null_mut());
        if dc.is_null() { return (false,false); }
        let colors = [3,9,15].map(|x| GetPixel(dc, origin.x+x, origin.y+3));
        ReleaseDC(std::ptr::null_mut(),dc);
        decode(colors)
    }
}

fn decode([a,b,c]: [u32;3]) -> (bool,bool) {
    let matches = |pixel:u32, color:u32| (0..3).all(|i|
        ((pixel >> (i*8)) & 255).abs_diff((color >> (i*8)) & 255) < 70);
    if !matches(a,0xff00ff) || !matches(b,0xffff00) { return (false,false); }
    (matches(c,0x0000ff), matches(c,0x00ff00))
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
        let (combat,editing) = if layout.companion { marker(origin) } else { (false,false) };
        let view = View {active: !combat,editing,width,height};
        let x = origin.x + 8 + (layout.x.clamp(0.,1.) * width as f64).round() as i32;
        let y = origin.y + 8 + (layout.y.clamp(0.,1.) * height as f64).round() as i32;
        let mut cursor = POINT::default();
        let hovered = GetCursorPos(&mut cursor) != 0 && (x..x+w).contains(&cursor.x)
            && (y..y+h).contains(&cursor.y);
        if combat || (!editing && (!layout.available || (layout.hover && !hovered && layout.locked))) {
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
    fn marker_requires_both_signature_colors() {
        assert_eq!(decode([0xff00ff,0xffff00,0xff]), (true,false));
        assert_eq!(decode([0xff00ff,0xffff00,0xff00]), (false,true));
        assert_eq!(decode([0xff00ff,0xffff00,0xff0000]), (false,false));
        assert_eq!(decode([0xffffff,0xffff00,0xff]), (false,false));
        assert_eq!(decode([0xff00ff,0xffffffff,0xff00]), (false,false));
    }
}
