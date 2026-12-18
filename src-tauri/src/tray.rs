//! The menu bar icon, made once by the app itself — never by the page, which
//! can reload (development, a webview crash) and must not leave a second icon
//! behind or change what closing the window does.

use tauri::{
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Runtime, Window,
};

const STATUS: &str = "status";
const OPEN: &str = "open";
const QUIT: &str = "quit";

/// The keys that bring the window back from anywhere, the way Tauri writes
/// them: shown in the menu here, registered with the system in lib.rs.
pub const OPEN_SHORTCUT: &str = "Ctrl+Alt+Cmd+A";
/// The same keys as a person reads them.
pub const OPEN_SHORTCUT_TEXT: &str = "⌃⌥⌘A";

pub const STATUS_DISCONNECTED: &str = "键盘：未连接";
pub const STATUS_USB: &str = "键盘：USB 已连接";
pub const STATUS_BLE: &str = "键盘：蓝牙已连接";
pub const STATUS_OTHER_APP: &str = "键盘：其他键盘应用在运行";

/// The status line for a connection ("usb"/"ble"/none).
pub fn connection_status(connection: Option<&'static str>) -> &'static str {
    match connection {
        Some("usb") => STATUS_USB,
        Some("ble") => STATUS_BLE,
        _ => STATUS_DISCONNECTED,
    }
}

/// Keeps the status line reachable so it can be updated as the board comes and goes.
struct StatusItem<R: Runtime>(MenuItem<R>);

/// What the app calls itself in the menu bar.
fn label() -> String {
    // An installed ReAI Board Light may be in the menu bar at the same time;
    // mark this build so the two are told apart while it is under development.
    if cfg!(debug_assertions) {
        "ReAI Board Alan Edition（开发版）".to_string()
    } else {
        "ReAI Board Alan Edition".to_string()
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let status = MenuItem::with_id(app, STATUS, STATUS_DISCONNECTED, false, None::<&str>)?;
    let open = MenuItem::with_id(
        app,
        OPEN,
        format!("打开 {}", label()),
        true,
        Some(OPEN_SHORTCUT),
    )?;
    let quit = MenuItem::with_id(app, QUIT, format!("退出 {}", label()), true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[&status, &PredefinedMenuItem::separator(app)?, &open, &quit],
    )?;
    app.manage(StatusItem(status));

    let rgba = knob_icon(44);
    TrayIconBuilder::with_id("main")
        // Under this name macOS remembers where the icon was dragged to, and
        // the user can set it to "always show" in Control Center settings.
        .autosave_name(format!("{}.menubar", app.config().identifier))
        .tooltip(format!("{}（{} 打开窗口）", label(), OPEN_SHORTCUT_TEXT))
        .icon_templated(Image::new(&rgba, 44, 44))
        .menu(&menu)
        // Left click opens the window; status, open and quit are on right click.
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            OPEN => show_main_window(app),
            QUIT => crate::quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

pub fn set_status(app: &AppHandle, text: &str) {
    if let Some(item) = app.try_state::<StatusItem<tauri::Wry>>() {
        let _ = item.0.set_text(text);
    }
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(crate::editor::WINDOW) {
        if window.is_visible().unwrap_or(false) {
            let _ = window.set_focus();
            return;
        }
    }
    if let Some(window) = app.get_webview_window(crate::MAIN_WINDOW) {
        // Before it is ordered front: that is the moment it changes desktop.
        #[cfg(target_os = "macos")]
        moves_to_the_active_desktop(&window);
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// The window comes back on the desktop the person is on right now, and over
/// a full-screen app. With several desktops in use, a window that stays on the
/// desktop it was first opened on is as good as lost when it is called from
/// somewhere else.
#[cfg(target_os = "macos")]
fn moves_to_the_active_desktop(window: &tauri::WebviewWindow) {
    use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior};

    let Ok(raw) = window.ns_window() else {
        return;
    };
    // SAFETY: the handle is this window's own `NSWindow`, alive as long as the window is.
    let ns_window = unsafe { &*raw.cast::<NSWindow>() };
    let behavior = ns_window.collectionBehavior();
    ns_window.setCollectionBehavior(
        behavior
            | NSWindowCollectionBehavior::MoveToActiveSpace
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
}

/// Closing the window only hides it; the app keeps living in the menu bar.
pub fn hide_instead_of_closing(window: &Window, event: &tauri::WindowEvent) {
    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        if let Some(editor) = window.app_handle().get_webview_window(crate::editor::WINDOW) {
            if editor.is_visible().unwrap_or(false) {
                let _ = editor.set_focus();
                return;
            }
        }
        let _ = window.hide();
    }
}

/// A knob seen from above: a ring with a pointer mark at 12 o'clock. Alpha
/// only, so the system recolors it for light and dark menu bars.
fn knob_icon(size: usize) -> Vec<u8> {
    let center = size as f32 / 2.0;
    let outer = size as f32 * 0.42;
    let inner = size as f32 * 0.26;
    let half_stroke = size as f32 * 0.07;
    // One nominal point is 2 px at this icon size; use it as the anti-alias feather.
    let feather = size as f32 / 22.0;
    let clamp01 = |value: f32| value.clamp(0.0, 1.0);

    let mut rgba = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            let distance = dx.hypot(dy);
            let ring = clamp01((distance - inner) / feather + 0.5)
                * clamp01((outer - distance) / feather + 0.5);
            // Distance to the vertical segment running through the ring's top.
            let segment_y = dy.clamp(-outer, -inner);
            let mark = clamp01((half_stroke - dx.hypot(dy - segment_y)) / feather + 0.5);
            let alpha = (255.0 * ring.max(mark)) as u8;
            rgba.extend_from_slice(&[0, 0, 0, alpha]);
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::{connection_status, knob_icon, STATUS_BLE, STATUS_DISCONNECTED, STATUS_USB};

    #[test]
    fn names_the_connection() {
        assert_eq!(connection_status(Some("usb")), STATUS_USB);
        assert_eq!(connection_status(Some("ble")), STATUS_BLE);
        assert_eq!(connection_status(None), STATUS_DISCONNECTED);
    }

    #[test]
    fn draws_a_ring_with_a_transparent_center() {
        let size = 44;
        let rgba = knob_icon(size);
        let alpha = |x: usize, y: usize| rgba[(y * size + x) * 4 + 3];
        assert_eq!(rgba.len(), size * size * 4);
        assert_eq!(alpha(22, 22), 0, "the middle of the knob is empty");
        assert_eq!(alpha(2, 22), 0, "outside the ring is empty");
        assert!(alpha(22, 7) > 200, "the ring's top is drawn");
        assert!(alpha(22, 37) > 200, "the ring's bottom is drawn");
    }
}
