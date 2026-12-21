//! The apps on this Mac, for the profiles (`profiles.rs`): which one is in
//! front, which are open, what they are called — and an icon to show for one.
//! An app is known by its bundle identifier, the way macOS tells them apart,
//! whatever it is called or where it lives.
//!
//! In front is the app the keys go to. That is the app macOS calls active, as
//! a rule; but a floating panel takes the keyboard without its app becoming
//! the active one (ChatGPT's Dot works so, to stay over the app being worked
//! in), and then it is the panel's app.
//!
//! The window in front is found too, for a scroll meant for "the window"
//! (`executor.rs`): by its bounds on the whole desktop, and with the process
//! it belongs to — that is who is asked where in it to scroll (`anchor.rs`).

use std::time::{Duration, Instant};

use objc2_core_foundation::CGRect;
use serde::Serialize;

/// How high a layer a window of the app in front may be at and still be gone
/// by, with room in it: up to the status layer (`kCGStatusWindowLevel`), where
/// a floating panel is kept. Menus, tool tips and the cursor are higher.
const PANEL_LAYERS_TO: i64 = 25;
/// The layer of the Dock (`kCGDockWindowLevel`): it keeps a window over the
/// whole screen there, which is no panel to read.
const DOCK_LAYER: i64 = 20;
/// How much of a window at one of those layers it takes to be something to
/// read, rather than an icon in the menu bar or a notice.
const ROOM_TO_READ: f64 = 60.0;

/// Whether the window is a floating panel with room in it to be read: at a
/// panel's layer — floating, modal, status — but not the Dock's own layer,
/// and not so small as an icon in the menu bar or a notice.
fn is_a_panel(layer: Option<i64>, bounds: CGRect) -> bool {
    matches!(layer, Some(level) if (1..=PANEL_LAYERS_TO).contains(&level) && level != DOCK_LAYER)
        && bounds.size.height >= ROOM_TO_READ
        && bounds.size.width >= ROOM_TO_READ
}

/// Whether a window of the app in front is the one to go by: an ordinary one,
/// whatever its size; or a floating panel — [`is_a_panel`]. An app that lives
/// in the menu bar keeps its panel at the status layer (ChatGPT's floating
/// companion does), and the icon it keeps in the menu bar is there too: that
/// is not what is read.
fn is_one_to_go_by(layer: Option<i64>, bounds: CGRect) -> bool {
    layer == Some(0) || is_a_panel(layer, bounds)
}

/// What the window server says of one window: whose it is, at what layer, and where.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Told {
    pid: i32,
    layer: Option<i64>,
    bounds: CGRect,
}

impl Told {
    /// Whether this window is one to go by ([`is_one_to_go_by`]).
    fn to_go_by(&self) -> bool {
        is_one_to_go_by(self.layer, self.bounds)
    }
}

/// What an app said the last time it was asked whether it has the keyboard.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Asked {
    /// Whether it has, as it said last that it does or does not.
    has: bool,
    /// Whether it said in time when it was asked last.
    answered: bool,
    /// When it was asked last.
    when: Instant,
}

/// How long an app that did not say in time whether it has the keyboard is
/// not asked again. The question is on the way to every key: an app that
/// cannot answer must not hold every one of them up.
const LEFT_ALONE: Duration = Duration::from_secs(1);
/// How long what an app said of the keyboard is remembered after it was asked last.
const REMEMBERED_FOR: Duration = Duration::from_secs(10);

/// What to go by without asking: an app asked lately that did not say in time
/// is left alone, and goes by as it said before that — a panel slow to answer
/// while it scrolls is still the one with the keyboard, and a scroll is not
/// sent elsewhere because of it. `None` when the app is to be asked.
fn left_alone(asked: Option<&Asked>) -> Option<bool> {
    asked.filter(|asked| !asked.answered && asked.when.elapsed() < LEFT_ALONE).map(|asked| asked.has)
}

/// The apps that may have the keyboard rather than the active one, from the
/// front back: those with a floating panel — a window to go by at a panel's
/// layer — ahead of every window of the active app. A floating panel takes
/// the keyboard without its app becoming the active one, so that macOS still
/// names the app behind it (ChatGPT's Dot works so, to stay over the app being
/// worked in). The window server lists windows from the front back: what comes
/// before the active app's first window to go by is ahead of it. The active
/// app's own panels are not another app's, nor are Alan's; each app is named
/// once, by its panel nearest the front.
fn panels_ahead(active: i32, own: i32, told: &[Told]) -> Vec<i32> {
    let mut apps = Vec::new();
    for told in told.iter().take_while(|told| !(told.pid == active && told.to_go_by())) {
        if told.pid != own && is_a_panel(told.layer, told.bounds) && !apps.contains(&told.pid) {
            apps.push(told.pid);
        }
    }
    apps
}

/// An app, as a profile names it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub bundle_id: String,
    /// The name a person recognizes.
    pub name: String,
    /// Where the app is on disk.
    pub path: String,
}

/// The app in front and the window it has nearest on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Front {
    /// Of the app's process.
    pub pid: i32,
    /// The window's bounds on the whole desktop.
    pub bounds: CGRect,
}

/// What there is to choose from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppList {
    /// The app the person was in before Alan, if it is open now and one is known.
    pub recent: Option<AppInfo>,
    /// The apps open now, by name; Alan itself is not among them.
    pub running: Vec<AppInfo>,
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::{AppInfo, AppList, Front};

    pub fn frontmost() -> Option<String> {
        None
    }

    pub fn list() -> AppList {
        AppList::default()
    }

    pub fn pick() -> Result<Option<AppInfo>, String> {
        Err("选择应用仅支持 macOS".to_string())
    }

    pub fn icon(_: &str) -> Option<String> {
        None
    }

    pub fn named(_: &str) -> Option<AppInfo> {
        None
    }

    pub fn front() -> Option<Front> {
        None
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::sync::Mutex;
    use std::time::Instant;

    use objc2::rc::autoreleasepool;
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{
        NSApplicationActivationPolicy, NSBitmapImageRep, NSBitmapImageFileType, NSDeviceRGBColorSpace, NSGraphicsContext, NSModalResponseOK,
        NSOpenPanel, NSRunningApplication, NSWorkspace,
    };
    use objc2_core_foundation::{CFArray, CGPoint, CGRect, CFDictionary, CFNumber, CFString, CFType, CGSize};
    use objc2_core_graphics::{
        CGWindowListCopyWindowInfo, CGWindowListOption, CGRectMakeWithDictionaryRepresentation, kCGNullWindowID, kCGWindowBounds, kCGWindowLayer,
        kCGWindowOwnerPID,
    };
    use objc2_foundation::{NSDictionary, NSString};

    use super::{AppInfo, AppList, Asked, Front, Told, base64, left_alone, panels_ahead, REMEMBERED_FOR};
    use crate::{anchor, holders};

    /// How large an icon is drawn, in pixels: twice the size it is shown at, so
    /// it is as sharp as the screen.
    pub(super) const ICON: f64 = 64.0;

    /// The apps asked whether they have the keyboard, and what each said.
    static ASKED: Mutex<Vec<(i32, Asked)>> = Mutex::new(Vec::new());

    /// The bundle identifier of the app the keys go to: the app macOS calls
    /// the one in front, or the one whose floating panel has the keyboard
    /// while another app stays the active one ([`keys_go_to`]).
    pub fn frontmost() -> Option<String> {
        autoreleasepool(|_| {
            let active = NSWorkspace::sharedWorkspace().frontmostApplication()?;
            let pid = keys_go_to(active.processIdentifier(), &on_screen().unwrap_or_default());
            Some(if pid == active.processIdentifier() { active.bundleIdentifier()?.to_string() } else { bundle_id(pid)? })
        })
    }

    /// The app the keys go to: the active one, unless the keyboard is in a
    /// floating panel of another app ahead of its windows ([`panels_ahead`]).
    fn keys_go_to(active: i32, told: &[Told]) -> i32 {
        let mine = std::process::id() as i32;
        panels_ahead(active, mine, told).into_iter().find(|pid| has_the_keyboard(*pid)).unwrap_or(active)
    }

    /// Whether the app `pid` has the keyboard, asked of the app itself
    /// (`anchor::has_the_keyboard`); an app that did not say in time is left
    /// alone for a while ([`left_alone`]).
    fn has_the_keyboard(pid: i32) -> bool {
        let mut asked = ASKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        asked.retain(|(_, asked)| asked.when.elapsed() < REMEMBERED_FOR);
        let at = asked.iter().position(|(of, _)| *of == pid);
        if let Some(has) = left_alone(at.map(|at| &asked[at].1)) {
            return has;
        }
        let said = anchor::has_the_keyboard(pid);
        let last = Asked { has: said.or_else(|| at.map(|at| asked[at].1.has)).unwrap_or(false), answered: said.is_some(), when: Instant::now() };
        match at {
            Some(at) => asked[at].1 = last,
            None => asked.push((pid, last)),
        }
        last.has
    }

    /// The bundle identifier of the app `pid`; `None` when it has none, or is gone.
    fn bundle_id(pid: i32) -> Option<String> {
        Some(NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?.bundleIdentifier()?.to_string())
    }

    /// For a look by hand at one app: the window of the app `pid` nearest the
    /// front, as [`front`] goes by it were the app the one in front.
    #[cfg(test)]
    pub fn front_of(pid: i32) -> Option<Front> {
        autoreleasepool(|_| on_screen()?.into_iter().find(|told| told.pid == pid && told.to_go_by()).map(|told| Front { pid, bounds: told.bounds }))
    }

    /// For a look by hand: the apps with a floating panel ahead of the active
    /// app's windows, and what each says of the keyboard.
    #[cfg(test)]
    pub fn panels_to_ask() -> Vec<(i32, Option<bool>)> {
        autoreleasepool(|_| {
            let active = NSWorkspace::sharedWorkspace().frontmostApplication().map(|active| active.processIdentifier()).unwrap_or(0);
            panels_ahead(active, std::process::id() as i32, &on_screen().unwrap_or_default())
                .into_iter()
                .map(|pid| (pid, anchor::has_the_keyboard(pid)))
                .collect()
        })
    }

    /// The app the keys go to and the window of it that is nearest on screen,
    /// by its bounds on the whole desktop. The window server lists windows
    /// from the front back, so the first that is the app's own and is one to
    /// go by ([`is_one_to_go_by`]) is the one in front. Asked of the window
    /// server rather than of the app, so an app that is busy — one writing a
    /// long answer — is still found at once. `None` when the app has no
    /// window on screen to go by: it lives in the menu bar with nothing
    /// open, or all is hidden.
    pub fn front() -> Option<Front> {
        autoreleasepool(|_| {
            let active = NSWorkspace::sharedWorkspace().frontmostApplication()?.processIdentifier();
            let told = on_screen()?;
            let pid = keys_go_to(active, &told);
            told.iter().find(|told| told.pid == pid && told.to_go_by()).map(|told| Front { pid, bounds: told.bounds })
        })
    }

    /// The windows on screen, from the front back.
    fn on_screen() -> Option<Vec<Told>> {
        autoreleasepool(|_| {
            // SAFETY: constants the framework keeps for good.
            let (owner, layer, bounds_key) = unsafe { (kCGWindowOwnerPID, kCGWindowLayer, kCGWindowBounds) };
            let windows = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly, kCGNullWindowID)?;
            // SAFETY: the window server's list is a list of dictionaries — string keys, values of any kind — one for each window, as CoreGraphics documents it.
            let windows: &CFArray<CFDictionary<CFString, CFType>> = unsafe { windows.cast_unchecked() };
            Some(
                (0..windows.len())
                    .filter_map(|at| {
                        let window = windows.get(at)?;
                        told(&window, owner, layer, bounds_key)
                    })
                    .collect::<Vec<_>>(),
            )
        })
    }

    fn told(window: &CFDictionary<CFString, CFType>, owner: &CFString, layer: &CFString, bounds_key: &CFString) -> Option<Told> {
        let number = |key: &CFString| window.get(key)?.downcast::<CFNumber>().ok()?.as_i64();
        let bounds = window.get(bounds_key)?.downcast::<CFDictionary>().ok()?;
        let mut rect = CGRect::ZERO;
        // SAFETY: the dictionary is the window server's own, holding a window's bounds, and `rect` is a place to put them.
        if !unsafe { CGRectMakeWithDictionaryRepresentation(Some(&bounds), &mut rect) } {
            return None;
        }
        Some(Told { pid: number(owner)? as i32, layer: number(layer), bounds: rect })
    }

    /// The apps that have a window on screen to go by.
    fn showing_a_window() -> Vec<i32> {
        on_screen().unwrap_or_default().into_iter().filter(Told::to_go_by).map(|told| told.pid).collect()
    }

    /// The apps open now: the ones with a place in the Dock and in ⌘Tab, and —
    /// for as long as they have a window on screen — the ones that live in the
    /// menu bar, as a panel of theirs makes them the app in front as much as a
    /// window does.
    pub fn list() -> AppList {
        autoreleasepool(|_| {
            let mine = std::process::id() as i32;
            let open = NSWorkspace::sharedWorkspace().runningApplications();
            let showing = showing_a_window();
            let mut running: Vec<AppInfo> = (0..open.count())
                .map(|at| open.objectAtIndex(at))
                .filter(|app| app.processIdentifier() != mine)
                .filter(|app| match app.activationPolicy() {
                    NSApplicationActivationPolicy::Regular => true,
                    NSApplicationActivationPolicy::Accessory => showing.contains(&app.processIdentifier()),
                    _ => false,
                })
                .filter_map(|app| {
                    let path = app.bundleURL()?.path()?.to_string();
                    Some(AppInfo {
                        bundle_id: app.bundleIdentifier()?.to_string(),
                        name: app.localizedName().map(|name| name.to_string()).unwrap_or_else(|| file_name(&path)),
                        path,
                    })
                })
                .collect();
            running.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            running.dedup_by(|a, b| a.bundle_id == b.bundle_id);
            AppList { recent: None, running }
        })
    }

    /// Asks for one app in an open panel; `None` when nothing was chosen.
    /// Has to run on the main thread: the panel is a window.
    pub fn pick() -> Result<Option<AppInfo>, String> {
        autoreleasepool(|_| {
            let main = MainThreadMarker::new().ok_or_else(|| "选择应用的面板要在主线程上打开".to_string())?;
            let panel = NSOpenPanel::openPanel(main);
            panel.setCanChooseFiles(true);
            // To the system an app is a folder, shown as one file: it is chosen like one.
            panel.setCanChooseDirectories(true);
            panel.setAllowsMultipleSelection(false);
            panel.setPrompt(Some(&NSString::from_str("选择")));
            if panel.runModal() != NSModalResponseOK {
                return Ok(None);
            }
            let Some(url) = panel.URLs().firstObject() else { return Ok(None) };
            let Some(path) = url.path() else { return Ok(None) };
            from_path(&path.to_string()).map(Some)
        })
    }

    /// The app macOS would open for `bundle_id`, running or not.
    pub fn named(bundle_id: &str) -> Option<AppInfo> {
        autoreleasepool(|_| {
            let url = NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle_id))?;
            let path = url.path()?.to_string();
            from_path(&path).ok()
        })
    }

    /// The app at `path`. What was chosen need not be an app at all: the panel
    /// cannot be told to offer nothing else.
    pub fn from_path(path: &str) -> Result<AppInfo, String> {
        let (bundle_id, name) = holders::bundle(path).ok_or_else(|| "这不是应用，请选择一个 .app".to_string())?;
        let bundle_id = bundle_id.ok_or_else(|| "这个应用没有标识，没法关联".to_string())?;
        Ok(AppInfo { bundle_id, name, path: path.to_string() })
    }

    /// The icon of whatever is at `path`, as a PNG in a data URL; `None` when
    /// it cannot be drawn. For the main thread, where things are drawn.
    pub fn icon(path: &str) -> Option<String> {
        autoreleasepool(|_| {
            let image = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path));
            // A blank canvas the icon is drawn on, so it comes out at one known size.
            let pixels = ICON as isize;
            // SAFETY: no planes are handed in — the bitmap keeps its own — and the rest is as NSBitmapImageRep asks.
            let bitmap = unsafe {
                NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                    NSBitmapImageRep::alloc(),
                    std::ptr::null_mut(),
                    pixels,
                    pixels,
                    8,
                    4,
                    true,
                    false,
                    NSDeviceRGBColorSpace,
                    0,
                    0,
                )
            }?;
            let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
            NSGraphicsContext::saveGraphicsState_class();
            NSGraphicsContext::setCurrentContext(Some(&context));
            image.drawInRect(CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(ICON, ICON)));
            NSGraphicsContext::restoreGraphicsState_class();
            let properties = NSDictionary::new();
            // SAFETY: the properties are a dictionary, empty, as far as PNG is concerned.
            let png = unsafe { bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &properties) }?;
            Some(format!("data:image/png;base64,{}", base64(&png.to_vec())))
        })
    }

    /// `…/Some App.app` → `Some App`.
    pub fn file_name(path: &str) -> String {
        let name = path.rsplit('/').next().unwrap_or(path);
        name.strip_suffix(".app").unwrap_or(name).to_string()
    }
}

/// The bundle identifier of the app the keys go to (`imp::frontmost`); `None` when macOS names none.
pub fn frontmost() -> Option<String> {
    imp::frontmost()
}

/// The app the keys go to and its window nearest on screen (`imp::front`); `None` when it has no window on screen.
pub fn front() -> Option<Front> {
    imp::front()
}

/// For a look by hand at one app: the window of the app `pid` nearest the
/// front, the one [`front`] would go by were the app the one in front.
#[cfg(test)]
pub fn front_of(pid: i32) -> Option<Front> {
    imp::front_of(pid)
}

/// The apps open now, and room for the one that was in front before Alan.
pub fn running_list() -> AppList {
    imp::list()
}

/// Asks for one app in an open panel; `None` when nothing was chosen. For the
/// main thread, where the panel is shown.
pub fn pick() -> Result<Option<AppInfo>, String> {
    imp::pick()
}

/// The icon of whatever is at `path`, as a data URL. For the main thread, where things are drawn.
pub fn icon(path: &str) -> Option<String> {
    imp::icon(path)
}

/// The app macOS knows as `bundle_id`, running or not.
pub fn named(bundle_id: &str) -> Option<AppInfo> {
    imp::named(bundle_id)
}

/// `bytes` in base64, the way a data URL carries them.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let third = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let packed = (u32::from(third[0]) << 16) | (u32::from(third[1]) << 8) | u32::from(third[2]);
        let letter = |shift| ALPHABET[(packed >> shift) as usize & 63] as char;
        text.push(letter(18));
        text.push(letter(12));
        text.push(if chunk.len() > 1 { letter(6) } else { '=' });
        text.push(if chunk.len() > 2 { letter(0) } else { '=' });
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_as_everyone_else_writes_it() {
        // RFC 4648's own examples.
        for (bytes, text) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(bytes.as_bytes()), text);
        }
        assert_eq!(base64(&[0xff, 0xff, 0xff]), "////");
        assert_eq!(base64(&[0xfb, 0xff]), "+/8=");
    }

    /// What is open differs from one moment to the next; only check what holds either way.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_apps_open_now_are_named_sorted_and_once_each() {
        let running = running_list().running;
        assert!(running.windows(2).all(|pair| pair[0].name.to_lowercase() <= pair[1].name.to_lowercase()), "{running:?}");
        for pair in running.windows(2) {
            assert_ne!(pair[0].bundle_id, pair[1].bundle_id, "{running:?}");
        }
        assert!(running.iter().all(|app| !app.bundle_id.is_empty() && !app.name.is_empty() && app.path.ends_with(".app")));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn an_app_is_what_was_asked_for() {
        // A folder is not an app, and neither is the Finder's own executable.
        assert!(imp::from_path("/Applications").is_err());
        assert!(imp::from_path("/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder").is_err());
        assert_eq!(imp::file_name("/System/Applications/Notes.app"), "Notes");
        assert_eq!(imp::file_name("/Applications/Google Chrome.app"), "Google Chrome");
        // An app is found by its identifier whether it is open or not — and a made-up one is not found.
        assert!(super::named("com.apple.finder").is_some_and(|app| app.path.ends_with(".app")));
        assert!(super::named("com.example.nobody-made-this").is_none());
    }

    /// What is in front differs from one moment to the next, so only this
    /// holds either way: the app in front has a window on screen — as it has
    /// while the tests are run from a terminal — and the window is a place,
    /// one that is somebody's.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_window_in_front_is_a_place_on_the_desktop() {
        let Some(front) = super::front() else { return };
        assert!(front.bounds.size.width >= 1.0 && front.bounds.size.height >= 1.0, "{front:?}");
        assert!(front.pid > 0, "{front:?}");
    }

    /// An ordinary window is gone by as it is; a panel only with room in it
    /// to read — not the icon an app keeps in the menu bar, nor a menu.
    #[test]
    fn a_panel_of_the_app_in_front_is_gone_by_where_it_has_room_to_read() {
        use objc2_core_foundation::{CGPoint, CGSize};
        let place = |width: f64, height: f64| CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(width, height));
        assert!(is_one_to_go_by(Some(0), place(1021.0, 1389.0)));
        assert!(is_one_to_go_by(Some(0), place(64.0, 1.0)));
        // ChatGPT's floating companion, as the window server tells of it: at the status layer.
        assert!(is_one_to_go_by(Some(25), place(476.0, 229.0)));
        assert!(is_one_to_go_by(Some(3), place(300.0, 400.0)));
        // What the same app keeps in the menu bar, and menus and the like.
        assert!(!is_one_to_go_by(Some(25), place(30.0, 30.0)));
        assert!(!is_one_to_go_by(Some(101), place(200.0, 300.0)));
        assert!(!is_one_to_go_by(Some(520), place(100.0, 100.0)));
        assert!(!is_one_to_go_by(None, place(800.0, 600.0)));
    }

    /// Only an app with a floating panel ahead of the active app's windows can
    /// have the keyboard rather than the active one — and each such app is
    /// named once, the one nearest the front first.
    #[test]
    fn only_an_app_with_a_floating_panel_ahead_may_have_the_keyboard() {
        use objc2_core_foundation::{CGPoint, CGSize};
        let at = |pid: i32, layer: i64, x: f64, width: f64, height: f64| Told { pid, layer: Some(layer), bounds: CGRect::new(CGPoint::new(x, 100.0), CGSize::new(width, height)) };
        let (dot, wechat, chatgpt, alan, dock) = (30349, 3604, 27095, 9, 679);
        // ChatGPT's Dot over WeChat, with the Dock's window over the whole screen and the menu bar's icons in front of everything.
        let desktop = [at(dock, 20, 0.0, 1512.0, 982.0), at(dot, 25, 1200.0, 30.0, 30.0), at(dot, 25, 627.0, 476.0, 746.0), at(wechat, 0, 52.0, 1459.0, 832.0), at(chatgpt, 3, 100.0, 300.0, 200.0)];
        assert_eq!(panels_ahead(wechat, alan, &desktop), vec![dot]);
        // The active app's own panels are not another app's, nor are Alan's own.
        let own = [at(wechat, 3, 100.0, 300.0, 200.0), at(alan, 25, 300.0, 400.0, 300.0), at(wechat, 0, 52.0, 1459.0, 832.0)];
        assert!(panels_ahead(wechat, alan, &own).is_empty());
        // A panel behind the active app's windows is not ahead, and an ordinary window of another app that is ahead is no panel.
        let behind = [at(wechat, 0, 52.0, 1459.0, 832.0), at(dot, 25, 627.0, 476.0, 746.0)];
        assert!(panels_ahead(wechat, alan, &behind).is_empty());
        let ordinary = [at(wechat, 0, 52.0, 1459.0, 832.0), at(chatgpt, 0, -2444.0, 1320.0, 1389.0)];
        assert!(panels_ahead(chatgpt, alan, &ordinary).is_empty());
        // Of several panels of one app, the app once; of several apps, the nearest the front first.
        let many = [at(chatgpt, 3, 100.0, 300.0, 200.0), at(dot, 25, 627.0, 476.0, 229.0), at(dot, 8, 700.0, 476.0, 746.0), at(wechat, 0, 52.0, 1459.0, 832.0)];
        assert_eq!(panels_ahead(wechat, alan, &many), vec![chatgpt, dot]);
    }

    /// An app that did not say in time is left alone for a second, and gone by
    /// as it said before that; one that answered is asked again next time, and
    /// one left alone for long enough is asked again.
    #[test]
    fn an_app_that_did_not_say_in_time_is_left_alone() {
        let said = |has: bool| Asked { has, answered: true, when: Instant::now() };
        let silent = |has: bool, ago| Asked { has, answered: false, when: Instant::now() - ago };
        assert_eq!(left_alone(None), None);
        assert_eq!(left_alone(Some(&said(true))), None);
        assert_eq!(left_alone(Some(&silent(true, Duration::from_millis(300)))), Some(true));
        assert_eq!(left_alone(Some(&silent(false, Duration::from_millis(999)))), Some(false));
        assert_eq!(left_alone(Some(&silent(true, LEFT_ALONE))), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn an_icon_is_a_png_the_size_it_is_drawn_at() {
        // The Finder is on every Mac, and it has an icon.
        let url = super::icon("/System/Library/CoreServices/Finder.app").expect("the Finder has an icon");
        let data = url.strip_prefix("data:image/png;base64,").expect("a PNG in a data URL");
        // The file's first 24 bytes: its signature, then the IHDR chunk's name, width and height.
        let mut header = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R'];
        let side = (imp::ICON as u32).to_be_bytes();
        header.extend_from_slice(&side);
        header.extend_from_slice(&side);
        assert_eq!(&data[..32], base64(&header));
        // A blank picture this size is a few hundred letters; one with an icon in it is far more.
        assert!(data.len() > 2000, "{} letters", data.len());
    }

    /// For a look by hand, while the app to look at has the keyboard: what the
    /// system says of the app the keys go to, and of its window. With
    /// `REAI_SCROLL` set, a scroll meant for the window is sent too — to be
    /// seen where it lands.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn a_look_by_hand_at_the_app_the_keys_go_to() {
        use crate::rules::{Action, ScrollDirection, ScrollSpeed, ScrollTarget};
        println!("panels ahead, and whether each has the keyboard: {:?}", imp::panels_to_ask());
        println!("keys go to: {:?}", super::frontmost());
        println!("window in front: {:?}", super::front());
        if std::env::var_os("REAI_SCROLL").is_some() {
            let scroll = Action::Scroll { direction: ScrollDirection::Down, target: ScrollTarget::Window, speed: ScrollSpeed::Normal };
            println!("scrolled: {:?}", crate::executor::perform(scroll));
        }
    }
}
