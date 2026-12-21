//! Tauri shell: wires the window to [`board::BoardService`], keeps a single
//! instance, and lets the app live in the menu bar after the window closes.

mod anchor;
mod apps;
mod audio;
mod ble_target;
mod board;
mod dial;
mod engine;
mod editor;
mod events;
mod executor;
mod holders;
mod profiles;
mod rules;
mod runner;
mod token;
mod tray;

use apps::{AppInfo, AppList};
use rules::Action;

use std::sync::{Arc, Mutex};

use board::BoardService;
use events::KeyBindingPayload;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};

pub(crate) const MAIN_WINDOW: &str = "main";

pub struct AppState {
    runtime: tokio::runtime::Runtime,
    service: Mutex<Option<Arc<BoardService>>>,
}

impl AppState {
    fn service(&self) -> Result<Arc<BoardService>, String> {
        self.service
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| "键盘服务尚未就绪".to_string())
    }
}

// ----- commands from the window -------------------------------------------

#[tauri::command]
async fn board_start(state: State<'_, AppState>) -> Result<(), String> {
    state.service()?.start();
    Ok(())
}

#[tauri::command]
async fn board_stop(state: State<'_, AppState>) -> Result<(), String> {
    let service = state.service()?;
    state
        .runtime
        .spawn(async move { service.shutdown().await })
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn read_key_config(state: State<'_, AppState>) -> Result<Vec<KeyBindingPayload>, String> {
    let service = state.service()?;
    state
        .runtime
        .spawn(async move { service.read_key_config().await })
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn write_key_binding(
    state: State<'_, AppState>,
    index: usize,
    binding: KeyBindingPayload,
) -> Result<Vec<KeyBindingPayload>, String> {
    let service = state.service()?;
    state
        .runtime
        .spawn(async move { service.write_key_binding(index, binding).await })
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn reset_key_config(state: State<'_, AppState>) -> Result<Vec<KeyBindingPayload>, String> {
    let service = state.service()?;
    state
        .runtime
        .spawn(async move { service.reset_key_config().await })
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn install_mic(state: State<'_, AppState>) -> Result<(), String> {
    let service = state.service()?;
    state
        .runtime
        .spawn(async move { service.set_mic_installed(true).await })
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn uninstall_mic(state: State<'_, AppState>) -> Result<(), String> {
    let service = state.service()?;
    state
        .runtime
        .spawn(async move { service.set_mic_installed(false).await })
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn retry_after_conflict(state: State<'_, AppState>) -> Result<(), String> {
    state.service()?.retry_now();
    Ok(())
}

/// Where the chord rules are kept: `chords.json` in the app's config folder.
fn chords_path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|error| error.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    Ok(dir.join("chords.json"))
}

/// The chord rules as the window last saved them; empty when there are none yet.
#[tauri::command]
async fn load_chords(app: AppHandle) -> Result<String, String> {
    read_chords_file(&chords_path(&app)?).map(|contents| contents.unwrap_or_default())
}

/// Writes the chord rules for the window — and puts them to work at once.
#[tauri::command]
async fn save_chords(app: AppHandle, state: State<'_, AppState>, contents: String) -> Result<(), String> {
    write_chords_file(&chords_path(&app)?, &contents)?;
    state.service()?.runner().set_rules_text(&contents);
    Ok(())
}

// ----- pressing keys on this Mac --------------------------------------------

/// Whether macOS lets Alan press keys (Privacy & Security → Accessibility).
#[tauri::command]
fn access_status() -> bool {
    executor::trusted()
}

/// Shows macOS's Accessibility prompt, with Alan put on its list.
#[tauri::command]
fn access_request() {
    executor::request_access();
}

/// Opens System Settings on the Accessibility list.
#[tauri::command]
fn access_open_settings() {
    executor::open_settings(executor::ACCESSIBILITY_PANE);
}

/// Opens System Settings on the Input Monitoring list: without that the
/// keyboard's USB interface cannot be opened at all.
#[tauri::command]
fn input_monitoring_open_settings() {
    executor::open_settings(executor::INPUT_MONITORING_PANE);
}

/// Where this app is on disk. A development build does not turn up in the
/// Accessibility list by itself; it has to be added there by this path.
#[tauri::command]
fn access_app_path() -> String {
    std::env::current_exe().map(|path| path.display().to_string()).unwrap_or_default()
}

/// Presses one action right now: the window's "试一下".
#[tauri::command]
async fn press_action(state: State<'_, AppState>, action: Action) -> Result<(), String> {
    state.service()?.runner().press_now(action).await
}

/// Plays a chord on the rules of the profile being edited — not necessarily
/// the one in charge — as if the keyboard had sent it, so a chord can be
/// tried with no keyboard at hand.
#[tauri::command]
async fn simulate_chord(
    state: State<'_, AppState>,
    held: Vec<u8>,
    trigger: u8,
    profile: Option<String>,
) -> Result<(), String> {
    let runner = Arc::clone(state.service()?.runner());
    state
        .runtime
        .spawn(async move { runner.simulate(held, trigger, profile).await })
        .await
        .map_err(|error| error.to_string())
}

// ----- the apps a profile can be for ----------------------------------------

/// The apps open now, and which one the person was in before Alan.
#[tauri::command]
fn list_apps(state: State<'_, AppState>) -> AppList {
    let mut list = apps::running_list();
    let recent = state.service().ok().and_then(|service| service.runner().before_alan());
    list.recent = recent.and_then(|bundle_id| list.running.iter().find(|app| app.bundle_id == bundle_id).cloned());
    list
}

/// Asks for an app that is not open, in an open panel; `None` when nothing was chosen.
#[tauri::command]
async fn pick_app(app: AppHandle) -> Result<Option<AppInfo>, String> {
    // The panel is a window: the main thread has to show it, and it waits there until it is closed.
    let (result, done) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = result.send(apps::pick());
    })
    .map_err(|error| error.to_string())?;
    done.await.map_err(|error| error.to_string())?
}

/// An app by its bundle identifier, whether it is open or not: for the name and
/// the icon of one a profile lists that is not running.
#[tauri::command]
fn app_named(bundle_id: String) -> Option<AppInfo> {
    apps::named(&bundle_id)
}

/// An app's icon, as a data URL for the window to show.
#[tauri::command]
async fn app_icon(app: AppHandle, path: String) -> Result<Option<String>, String> {
    // Drawing is done on the main thread, where AppKit does it.
    let (result, done) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = result.send(apps::icon(&path));
    })
    .map_err(|error| error.to_string())?;
    Ok(done.await.unwrap_or(None))
}

/// For `tests/main_thread.rs`, which asks for the switch the way the
/// keyboard's `fn` key does — from a worker, the main thread on its run loop.
#[doc(hidden)]
pub fn next_input_source() -> Result<(), String> {
    executor::next_input_source()
}

/// `None` when nothing was saved yet.
fn read_chords_file(path: &std::path::Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(contents) => Ok(Some(contents)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// Writes beside the real file and then moves it into place, so a crash midway
/// cannot leave a half file behind.
fn write_chords_file(path: &std::path::Path, contents: &str) -> Result<(), String> {
    let staging = path.with_extension("json.tmp");
    std::fs::write(&staging, contents).map_err(|error| error.to_string())?;
    std::fs::rename(&staging, path).map_err(|error| error.to_string())
}

#[cfg(test)]
mod chords_file_tests {
    use super::*;

    /// A fresh folder for each test, so tests never touch the real chord file.
    fn scratch(test: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("reai-board-alan-test-{}-{}", std::process::id(), test));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("chords.json")
    }

    #[test]
    fn nothing_saved_yet_reads_as_empty() {
        let path = scratch("empty");
        assert_eq!(read_chords_file(&path).unwrap(), None);
    }

    #[test]
    fn what_was_written_is_what_is_read() {
        let path = scratch("roundtrip");
        let first = "{\n  \"version\": 1,\n  \"chords\": []\n}";
        write_chords_file(&path, first).unwrap();
        assert_eq!(read_chords_file(&path).unwrap().as_deref(), Some(first));

        // Saving again replaces the rules and leaves nothing else behind.
        write_chords_file(&path, "[]").unwrap();
        assert_eq!(read_chords_file(&path).unwrap().as_deref(), Some("[]"));
        let leftovers: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(leftovers, vec![std::ffi::OsString::from("chords.json")]);
    }
}

/// The conflict dialog's "退出". Closing the window only hides it.
#[tauri::command]
fn quit_app(app: AppHandle) {
    quit(&app)
}

/// Quits for real: the tray menu's "退出" and the conflict dialog's button.
pub(crate) fn quit(app: &AppHandle) {
    app.exit(0);
}

/// The SDK installs the microphone driver from the folder it was built in,
/// a path that only exists on the machine that compiled the app. The app
/// bundle carries its own copy (Contents/Resources), so point the SDK there.
/// Must run before any other thread starts: it changes the environment.
#[cfg(target_os = "macos")]
fn use_bundled_mic_driver() {
    const DRIVER: &str = "ReAIVibeBoard.driver";
    const OVERRIDE: &str = "REAI_VIRTUAL_MIC_DRIVER_OVERRIDE";
    if std::env::var_os(OVERRIDE).is_some() {
        return;
    }
    let resources = std::env::current_exe().ok().and_then(|exe| {
        // <App>.app/Contents/MacOS/<exe> → <App>.app/Contents/Resources
        Some(exe.parent()?.parent()?.join("Resources"))
    });
    if let Some(driver) = resources.map(|dir| dir.join(DRIVER)) {
        if driver.is_dir() {
            std::env::set_var(OVERRIDE, driver);
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn use_bundled_mic_driver() {}

/// Sits the traffic lights on the title's line: macOS centers them in its own
/// thin titlebar, a few pixels above the middle of our header. The buttons
/// live in the titlebar view, whose top edge is the window's top. Place them
/// on the same centerline as the title using Cocoa's bottom-up coordinates.
/// macOS lays the buttons out again whenever the window moves, resizes, or
/// changes screen, so the offset is reapplied on those events.
#[cfg(target_os = "macos")]
fn center_traffic_lights(ns_window: *mut std::ffi::c_void) {
    use objc2_app_kit::{NSWindow, NSWindowButton};

    /// Matches TitleBar.vue: half the 36-point header plus a 3-point offset.
    const HEADER_CONTROLS_CENTER: f64 = 21.0;

    if ns_window.is_null() {
        return;
    }
    let ns_window = ns_window as *const NSWindow;
    // SAFETY: the pointer is the NSWindow Tauri made, and every AppKit call
    // below runs on the main thread — Tauri sends window events there.
    let window_ref = unsafe { &*ns_window };
    for kind in [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ] {
        let Some(button) = window_ref.standardWindowButton(kind) else { continue };
        let Some(container) = (unsafe { button.superview() }) else { continue };
        let container_height = container.bounds().size.height;
        let frame = button.frame();
        let mut origin = frame.origin;
        origin.y = container_height - HEADER_CONTROLS_CENTER - frame.size.height / 2.0;
        button.setFrameOrigin(origin);
    }
}

/// Where "安装" would copy the microphone driver from — worth knowing when it
/// is not the machine the app was built on.
#[cfg(target_os = "macos")]
fn log_mic_driver_source() {
    match std::env::var_os("REAI_VIRTUAL_MIC_DRIVER_OVERRIDE") {
        Some(path) => log::info!(
            "microphone driver ships inside the app: {}",
            std::path::Path::new(&path).display()
        ),
        None => log::info!("microphone driver is taken from the SDK's build folder"),
    }
}

#[cfg(not(target_os = "macos"))]
fn log_mic_driver_source() {}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    use_bundled_mic_driver();

    // The board SDK needs a multi-thread tokio runtime of its own.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to build the tokio runtime");

    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .timezone_strategy(TimezoneStrategy::UseLocal)
                // The app lives in the menu bar for days; keep the log bounded.
                .max_file_size(1_000_000)
                .rotation_strategy(RotationStrategy::KeepSome(3))
                .targets([
                    Target::new(TargetKind::Stdout),
                    Target::new(TargetKind::LogDir {
                        file_name: Some("board-alan".into()),
                    }),
                ])
                .build(),
        )
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main_window(app);
        }))
        // From anywhere, the keys in tray.rs bring the window back — and put
        // it away again: there is no Dock icon to click.
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        // After the key event has been dealt with, not from inside it.
                        let handle = app.clone();
                        let _ = app.run_on_main_thread(move || tray::toggle_main_window(&handle));
                    }
                })
                .build(),
        )
        // The menu bar is the app's, not the page's: the page may reload.
        // Closing the window only hides it, the tray menu's "退出" quits for
        // real, and moving or resizing the window makes macOS lay the traffic
        // lights out again — back up in its thin titlebar. Every one of those
        // events puts the lights back on the title's line.
        .on_window_event(|window, event| {
            editor::on_window_event(window, event);
            if window.label() != MAIN_WINDOW {
                return;
            }
            tray::hide_instead_of_closing(window, event);
            #[cfg(target_os = "macos")]
            if matches!(
                event,
                tauri::WindowEvent::Moved(_)
                    | tauri::WindowEvent::Resized(_)
                    | tauri::WindowEvent::Focused(true)
            ) {
                if let Ok(ns_window) = window.ns_window() {
                    center_traffic_lights(ns_window);
                }
            }
        })
        .manage(AppState {
            runtime,
            service: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            board_start,
            board_stop,
            read_key_config,
            write_key_binding,
            reset_key_config,
            install_mic,
            uninstall_mic,
            retry_after_conflict,
            load_chords,
            save_chords,
            access_status,
            access_request,
            access_open_settings,
            input_monitoring_open_settings,
            access_app_path,
            press_action,
            simulate_chord,
            list_apps,
            pick_app,
            app_named,
            app_icon,
            quit_app,
            editor::open_configuration,
            editor::close_configuration,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let runtime = app.state::<AppState>().runtime.handle().clone();
            let service = BoardService::new(handle, runtime);
            *app.state::<AppState>().service.lock().unwrap() = Some(service);
            // Menu bar only, like the official ReAI Board Light: no icon in the
            // Dock, no place in ⌘Tab. Tauri's default is a regular app and would
            // undo the `LSUIElement` in Info.plist, so it is said here too.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            tray::create(app.handle())?;
            // The traffic lights are macOS's own: without this they ride a few
            // pixels above the header's middle, off the title's line.
            #[cfg(target_os = "macos")]
            if let Some(window) = app.get_webview_window(crate::MAIN_WINDOW) {
                if let Ok(ns_window) = window.ns_window() {
                    center_traffic_lights(ns_window);
                }
            }
            // Another program may own the keys already. Then the app runs all
            // the same, and the window says how to open it instead.
            match app.global_shortcut().register(tray::OPEN_SHORTCUT) {
                Ok(()) => log::info!("shortcut {} opens the window from anywhere, and closes it", tray::OPEN_SHORTCUT_TEXT),
                Err(error) => {
                    log::warn!("cannot register the shortcut {}: {error}", tray::OPEN_SHORTCUT_TEXT);
                    let _ = app.emit(
                        "board-event",
                        events::BridgeEvent::Notice {
                            message: format!(
                                "快捷键 {} 被别的程序占用了；打开窗口请点菜单栏图标。",
                                tray::OPEN_SHORTCUT_TEXT
                            ),
                        },
                    );
                }
            }
            // A menu bar app is not brought forward by the system when it
            // launches: open the window by hand, as the menu bar icon does.
            tray::show_main_window(app.handle());
            // A run that was killed with a key held could not let it up.
            executor::unstick_modifiers();
            log_mic_driver_source();
            log::info!(
                "pressing keys for the keyboard (Accessibility): {}",
                if executor::trusted() { "allowed" } else { "not allowed yet" }
            );
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building the tauri application")
        // Nothing here blocks a quit. Closing the window is already turned into
        // a hide at the window level (`tray::hide_instead_of_closing`), so every
        // exit request that gets this far is a real one — the tray menu, a
        // `quit` sent to the app, or the system shutting down — and must go
        // through.
        .run(|app, event| match event {
            // Opening the app again while it runs (Finder, `open`) brings the
            // hidden window back. There is no Dock icon to click.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => tray::show_main_window(app),
            RunEvent::Exit => {
                // A key the board still holds would stay down on the Mac for good.
                executor::release_all();
                let state = app.state::<AppState>();
                if let Ok(service) = state.service() {
                    state.runtime.block_on(service.shutdown());
                }
            }
            _ => {}
        });
}
