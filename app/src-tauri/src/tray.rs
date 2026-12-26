use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub fn show_or_recreate_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        return;
    }

    let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("WTFVault")
        .inner_size(1180.0, 760.0)
        .min_inner_size(960.0, 640.0)
        .decorations(false)
        .center()
        .build();
}

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let open_item = MenuItem::with_id(app, "open", "Open WTFVault", true, None::<&str>)?;
    let sync_item = MenuItem::with_id(app, "sync_now", "Compare selected account", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit WTFVault", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open_item, &sync_item, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("wtfvault-tray")
        .menu(&menu)
        .tooltip("WTFVault - WoW Cloud Sync Daemon")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_or_recreate_main_window(app),
            "sync_now" => {
                show_or_recreate_main_window(app);
                let _ = app.emit("tray-sync-requested", ());
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_or_recreate_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}
