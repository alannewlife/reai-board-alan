use serde::Deserialize;
use tauri::{
    Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent,
};

use crate::MAIN_WINDOW;

pub const WINDOW: &str = "configuration";

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Configuration {
    Binding,
    Chords,
    Profiles,
}

#[tauri::command]
pub async fn open_configuration(window: WebviewWindow, kind: Configuration) -> Result<(), String> {
    if window.label() != MAIN_WINDOW {
        return Err("请从主窗口打开设置".into());
    }
    let app = window.app_handle().clone();
    let (result, done) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = result.send(open(&window, kind));
    })
    .map_err(|error| error.to_string())?;
    done.await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

fn open(parent: &WebviewWindow, kind: Configuration) -> tauri::Result<()> {
    let app = parent.app_handle();
    let (title, width, height, min_width): (&str, f64, f64, f64) = match kind {
        Configuration::Binding => ("按键设置", 720.0, 740.0, 560.0),
        Configuration::Chords => ("组合键", 840.0, 780.0, 690.0),
        // The list on the left, the apps and their icons on the right.
        Configuration::Profiles => ("应用方案", 800.0, 560.0, 640.0),
    };
    let monitor = parent.current_monitor()?.or(parent.primary_monitor()?);
    let (width, height, min_width, min_height) = monitor.as_ref().map_or(
        (width, height, min_width, 420.0),
        |screen| {
            let work = screen
                .work_area()
                .size
                .to_logical::<f64>(screen.scale_factor());
            let width = width.min(work.width);
            // Leave room for the native title bar and a little clearance at both edges.
            let height = height.min((work.height - 48.0).max(1.0));
            (width, height, min_width.min(width), height.min(420.0))
        },
    );

    // Keep one webview between edits. Rapid teardown and recreation while
    // WebKit has pending scroll updates can crash the app on macOS.
    let child = if let Some(child) = app.get_webview_window(WINDOW) {
        if child.is_visible()? {
            return child.set_focus();
        }
        child.set_title(title)?;
        child.set_min_size(Some(LogicalSize::new(min_width, min_height)))?;
        child
    } else {
        WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("index.html".into()))
            .title(title)
            .inner_size(width, height)
            .min_inner_size(min_width, min_height)
            .visible(false)
            .maximizable(false)
            .minimizable(false)
            .parent(parent)?
            .build()?
    };

    let show = || -> tauri::Result<()> {
        if let Some(screen) = monitor {
            let work = screen.work_area();
            let position = parent.outer_position()?;
            let size = parent.outer_size()?;
            // Position on the target display before using its scale for the child's size.
            child.set_position(work.position)?;
            let scale = screen.scale_factor();
            child.set_size(PhysicalSize::new(width * scale, height * scale).cast::<u32>())?;
            let outer = child.outer_size()?;
            child.set_position(PhysicalPosition::new(
                centered(
                    position.x,
                    size.width,
                    outer.width,
                    work.position.x,
                    work.size.width,
                ),
                centered(
                    position.y,
                    size.height,
                    outer.height,
                    work.position.y,
                    work.size.height,
                ),
            ))?;
        } else {
            child.set_size(LogicalSize::new(width, height))?;
            child.center()?;
        }
        child.show()?;
        child.set_focus()
    };

    if let Err(error) = show() {
        let _ = child.hide();
        return Err(error);
    }
    Ok(())
}

fn centered(parent: i32, parent_size: u32, child_size: u32, start: i32, span: u32) -> i32 {
    let middle = parent + (parent_size as i32 - child_size as i32) / 2;
    middle.clamp(start, start + span.saturating_sub(child_size) as i32)
}

#[tauri::command]
pub async fn close_configuration(window: WebviewWindow) -> Result<(), String> {
    if window.label() != WINDOW {
        return Err("设置窗口未打开".into());
    }
    // The close event uses the same path as the native close button.
    window.close().map_err(|error| error.to_string())
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let app = window.app_handle();
    if window.label() == WINDOW {
        match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                if let Err(error) = window.hide() {
                    log::error!("could not hide configuration window: {error}");
                } else {
                    restore_main_focus(app);
                }
            }
            WindowEvent::Destroyed => restore_main_focus(app),
            _ => {}
        }
        return;
    }
    if window.label() == MAIN_WINDOW && matches!(event, WindowEvent::Focused(true)) {
        if let Some(child) = app.get_webview_window(WINDOW) {
            if child.is_visible().unwrap_or(false) {
                let _ = child.set_focus();
            }
        }
    }
}

/// Puts the editor away without a close event, for the shortcut that puts the
/// main window away too: hidden, as closing it leaves it, and the page told.
pub fn put_away(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window(WINDOW) else { return };
    if !window.is_visible().unwrap_or(false) {
        return;
    }
    if let Err(error) = window.hide() {
        log::error!("could not hide configuration window: {error}");
        return;
    }
    tell_the_main_window(app);
}

/// The main window is told the editor is gone, so it lets go of the edit.
fn tell_the_main_window(app: &tauri::AppHandle) {
    let _ = app.emit_to(MAIN_WINDOW, "configuration-closed", ());
}

fn restore_main_focus(app: &tauri::AppHandle) {
    tell_the_main_window(app);
    if let Some(main) = app.get_webview_window(MAIN_WINDOW) {
        let _ = main.set_focus();
    }
}
