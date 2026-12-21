//! Presses keys on this Mac for the keyboard. The board sends a plain key by
//! itself; what it cannot send — chords, `fn`, and the scrolling a knob is
//! turned for — Alan presses here. macOS lets only an app the user trusted do
//! that (System Settings → Privacy & Security → Accessibility).

/// What is missing when Alan is not (yet) trusted to press keys.
pub const NO_ACCESS: &str = "需要「辅助功能」权限：在 系统设置 → 隐私与安全性 → 辅助功能 里允许本应用";

/// The System Settings panes, by what the Privacy list is called there.
pub const ACCESSIBILITY_PANE: &str = "Privacy_Accessibility";
pub const INPUT_MONITORING_PANE: &str = "Privacy_ListenEvent";

#[cfg(target_os = "macos")]
mod platform {
    use std::collections::BTreeMap;
    use std::ffi::{c_int, c_void};
    use std::sync::Mutex;
    use std::sync::mpsc;
    use std::thread::sleep;
    use std::time::Duration;

    use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
    use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained, CGPoint, CGRect, CFString};
    use objc2_core_graphics::{
        CGError, CGEvent, CGEventField, CGEventFlags, CGScrollEventUnit, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGKeyCode, CGWarpMouseCursorPosition,
    };
    use objc2_foundation::NSPoint;

    use crate::{anchor, apps};
    use crate::rules::{Action, FN, ScrollDirection, ScrollSpeed, ScrollTarget};

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
        /// (A `CFDictionaryRef`; foreign items cannot be generic.)
        fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
    }

    // The input sources of this Mac (Carbon, TextInputSources.h).
    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        fn TISCopyCurrentKeyboardInputSource() -> *mut c_void;
        /// (`properties`: a `CFDictionaryRef`; null asks for every enabled one.)
        fn TISCreateInputSourceList(properties: *const c_void, include_all_installed: bool) -> *mut c_void;
        fn TISGetInputSourceProperty(source: *mut c_void, property: *const c_void) -> *mut c_void;
        fn TISSelectInputSource(source: *mut c_void) -> i32;
        /// (`CFStringRef`s, which foreign items cannot be: their pointers, as integers.)
        static kTISPropertyInputSourceCategory: usize;
        static kTISPropertyInputSourceIsSelectCapable: usize;
        static kTISCategoryKeyboardInputSource: usize;
        fn CFArrayGetCount(array: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(array: *const c_void, index: isize) -> *const c_void;
        fn CFEqual(a: *const c_void, b: *const c_void) -> bool;
        fn CFBooleanGetValue(value: *const c_void) -> bool;
        fn CFRelease(cf: *const c_void);
    }

    // What System Settings keeps, to read how this Mac repeats a held key.
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        /// (`key`, `application_id`: `CFStringRef`s; the answer a `CFNumberRef`.)
        fn CFPreferencesCopyAppValue(key: *const c_void, application_id: *const c_void) -> *mut c_void;
        /// (`kCFNumberFloat64Type`.)
        fn CFNumberGetValue(number: *const c_void, the_type: isize, value: *mut c_void) -> bool;
        /// (`CFStringRef`, which a foreign item cannot be: its pointer, as an integer.)
        static kCFPreferencesAnyApplication: usize;
    }

    // Grand Central Dispatch, to hand work to the main thread. It is in libSystem.
    extern "C" {
        /// The main queue itself: an opaque global, not a function.
        static _dispatch_main_q: c_void;
        fn dispatch_async_f(queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
    }

    /// A Core Foundation object Alan holds, let go when dropped.
    struct Owned(*mut c_void);

    impl Drop for Owned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) }
            }
        }
    }

    // Whether this is the main thread (a thread local in libpthread).
    extern "C" {
        #[link_name = "pthread_main_np"]
        fn on_main_thread() -> c_int;
    }

    /// How long [`on_main`] waits for the main thread to take the work and
    /// finish it. The wait has an end for one case. When the app quits, the
    /// main thread leaves its loop for good and takes no work after that —
    /// while the tokio runtime, dropped on that same thread, waits for the
    /// blocking thread that is asking. With no limit the two would wait for
    /// each other for ever, and the app would never exit.
    const MAIN_WAIT: Duration = Duration::from_secs(5);

    /// Runs `work` on the main thread and hands back what it returns, waiting
    /// for it here. The input-source functions insist on that thread: called
    /// from anywhere else, macOS stops the app.
    fn on_main<T: Send>(work: impl FnOnce() -> Result<T, String> + Send) -> Result<T, String> {
        if unsafe { on_main_thread() } != 0 {
            return work();
        }
        // SAFETY: the queue is the main one.
        unsafe { hand_to(&_dispatch_main_q, MAIN_WAIT, work) }
            .unwrap_or_else(|| Err("来不及切换输入法（应用可能正在退出）".to_string()))
    }

    /// Hands `work` to the thread that runs `queue` and waits for what it
    /// returns, but no longer than `wait`: `None` when nothing came back by
    /// then. The work still runs when the queue gets to it; only its answer
    /// is lost.
    ///
    /// # Safety
    /// `queue` has to be a live dispatch queue.
    unsafe fn hand_to<T: Send>(queue: *const c_void, wait: Duration, work: impl FnOnce() -> Result<T, String> + Send) -> Option<Result<T, String>> {
        // A closure has no single address to hand over, so it travels in a box that is boxed in turn.
        extern "C" fn run(context: *mut c_void) {
            // SAFETY: the outer box is Alan's, made just below, opened once here.
            unsafe { Box::from_raw(context as *mut Box<dyn FnOnce() + Send>)() };
        }
        let (give, take) = mpsc::channel();
        let work: Box<dyn FnOnce() + Send> = Box::new(move || {
            let _ = give.send(work());
        });
        let work = Box::new(work);
        // SAFETY: the box is Alan's; the queue's thread opens it once.
        dispatch_async_f(queue, Box::into_raw(work) as *mut c_void, run);
        take.recv_timeout(wait).ok()
    }

    /// The Mac's `fn` key.
    const FN_KEY_CODE: CGKeyCode = 0x3F;
    /// How long a tap of it lasts, as `perform` makes one: about a finger's tap.
    const FN_HOLD: Duration = Duration::from_millis(60);
    /// Alan's presses that are down on the Mac right now, under one lock so
    /// that they go out in order.
    #[derive(Default)]
    struct Presses {
        /// What is down, oldest first: what a held board key keeps down, and
        /// a press on its way out. A held one is known to its repeat by `id`.
        down: Vec<Press>,
        /// Mac key → how many of those presses need it down. A key comes up
        /// only when none does, so letting one press up never lets go of a
        /// modifier another still holds.
        keys: BTreeMap<CGKeyCode, usize>,
        next_id: u64,
    }

    struct Press {
        id: Option<u64>,
        action: Action,
    }

    static PRESSED: Mutex<Presses> = Mutex::new(Presses { down: Vec::new(), keys: BTreeMap::new(), next_id: 0 });

    /// One key event to send, with the modifier flags it carries: going down,
    /// those of everything down after it; coming up, those still down after it.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Sent {
        key: CGKeyCode,
        down: bool,
        flags: CGEventFlags,
        /// The key a press is about, not a modifier held with it.
        main: bool,
        /// The key is down already: this is the Mac's own repeat of it.
        again: bool,
    }

    /// HID modifier bit → the key that presses it and the flag it raises.
    /// In the order a hand would put them down; `fn` comes last. `keys_of`
    /// then moves Option after everything else.
    const MODIFIERS: [(u16, CGKeyCode, CGEventFlags); 9] = [
        (0x01, 0x3B, CGEventFlags::MaskControl),
        (0x02, 0x38, CGEventFlags::MaskShift),
        (0x04, 0x3A, CGEventFlags::MaskAlternate),
        (0x08, 0x37, CGEventFlags::MaskCommand),
        (0x10, 0x3E, CGEventFlags::MaskControl),
        (0x20, 0x3C, CGEventFlags::MaskShift),
        (0x40, 0x3D, CGEventFlags::MaskAlternate),
        (0x80, 0x36, CGEventFlags::MaskCommand),
        (FN, 0x3F, CGEventFlags::MaskSecondaryFn),
    ];

    /// HID keyboard usages A–Z in order, as the keys of a US Mac keyboard.
    const LETTERS: [CGKeyCode; 26] = [
        0x00, 0x0B, 0x08, 0x02, 0x0E, 0x03, 0x05, 0x04, 0x22, 0x26, 0x28, 0x25, 0x2E, 0x2D, 0x1F, 0x23, 0x0C, 0x0F,
        0x01, 0x11, 0x20, 0x09, 0x0D, 0x07, 0x10, 0x06,
    ];
    /// HID usages 1–9 and 0.
    const DIGITS: [CGKeyCode; 10] = [0x12, 0x13, 0x14, 0x15, 0x17, 0x16, 0x1A, 0x1C, 0x19, 0x1D];
    /// F1–F12, scattered on the Mac.
    const F_KEYS: [CGKeyCode; 12] = [0x7A, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6D, 0x67, 0x6F];
    /// F13–F20.
    const F_HIGH: [CGKeyCode; 8] = [0x69, 0x6B, 0x71, 0x6A, 0x40, 0x4F, 0x50, 0x5A];

    pub fn trusted() -> bool {
        unsafe { AXIsProcessTrusted() }
    }

    /// Asks macOS for its Accessibility prompt, with Alan put on the list.
    pub fn request_access() {
        let prompt = CFString::from_str("AXTrustedCheckOptionPrompt");
        let options = CFDictionary::from_slices(&[&*prompt], &[CFBoolean::new(true)]);
        unsafe { AXIsProcessTrustedWithOptions(CFRetained::as_ptr(&options).cast().as_ptr()) };
    }

    /// The Mac key that types a HID keyboard-page usage, if it has one.
    pub fn key_code(usage: u16) -> Option<CGKeyCode> {
        Some(match usage {
            0x04..=0x1D => LETTERS[(usage - 0x04) as usize],
            0x1E..=0x27 => DIGITS[(usage - 0x1E) as usize],
            0x3A..=0x45 => F_KEYS[(usage - 0x3A) as usize],
            0x68..=0x6F => F_HIGH[(usage - 0x68) as usize],
            0x28 => 0x24, // Enter
            0x29 => 0x35, // Esc
            0x2A => 0x33, // ⌫
            0x2B => 0x30, // Tab
            0x2C => 0x31, // Space
            0x2D => 0x1B, // -
            0x2E => 0x18, // =
            0x2F => 0x21, // [
            0x30 => 0x1E, // ]
            0x31 => 0x2A, // \
            0x33 => 0x29, // ;
            0x34 => 0x27, // '
            0x35 => 0x32, // `
            0x36 => 0x2B, // ,
            0x37 => 0x2F, // .
            0x38 => 0x2C, // /
            0x39 => 0x39, // Caps Lock
            0x4A => 0x73, // Home
            0x4B => 0x74, // Page Up
            0x4C => 0x75, // ⌦
            0x4D => 0x77, // End
            0x4E => 0x79, // Page Down
            0x4F => 0x7C, // →
            0x50 => 0x7B, // ←
            0x51 => 0x7D, // ↓
            0x52 => 0x7E, // ↑
            _ => return None,
        })
    }

    /// The system key behind a consumer usage — the number a Mac media key
    /// carries — if it is one macOS knows.
    pub fn system_key(usage: u16) -> Option<i64> {
        Some(match usage {
            0xE9 => 0, // volume up
            0xEA => 1, // volume down
            0x6F => 2, // brightness up
            0x70 => 3, // brightness down
            0xE2 => 7, // mute
            0xCD => 16, // play / pause
            0xB7 => 17, // stop
            0xB6 => 18, // previous
            0xB5 => 19, // next
            _ => return None,
        })
    }

    /// Presses an action now: its keys go down, a moment, and up.
    pub fn perform(action: Action) -> Result<(), String> {
        // Nothing to press, so nothing is needed for it.
        if matches!(action, Action::Nothing) {
            return Ok(());
        }
        if !trusted() {
            return Err(super::NO_ACCESS.to_string());
        }
        if action.is_fn_alone() {
            return fn_tap();
        }
        // One turn, over at once: nothing goes down, so there is nothing to let up.
        if let Action::Scroll { direction, target, speed } = action {
            return scroll(direction, target, speed);
        }
        // Down and up through the same bookkeeping as a held key, so that a
        // modifier another press still holds is not let up here.
        press(&action, None)?;
        pause();
        release(&action)
    }

    /// Puts an action's keys down and leaves them down until [`press_up`]:
    /// for a board key that is held, which holds its keys as long as it is.
    pub fn press_down(action: &Action) -> Result<(), String> {
        if matches!(action, Action::Nothing) {
            return Ok(());
        }
        if !trusted() {
            return Err(super::NO_ACCESS.to_string());
        }
        if action.is_fn_alone() {
            return fn_key(true);
        }
        let id = {
            let mut presses = PRESSED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            presses.next_id += 1;
            presses.next_id
        };
        press(action, Some(id))?;
        // It repeats the way a key of the Mac's own does, until it is let up.
        let repeated = action.clone();
        std::thread::spawn(move || repeating(id, repeated));
        Ok(())
    }

    /// Lets an action's keys up again: the board key that held them was let go.
    pub fn press_up(action: &Action) -> Result<(), String> {
        if matches!(action, Action::Nothing) {
            return Ok(());
        }
        if !trusted() {
            return Err(super::NO_ACCESS.to_string());
        }
        if action.is_fn_alone() {
            return fn_key(false);
        }
        release(action)
    }

    /// Lets up everything Alan has down. For when Alan goes away: a key left
    /// down would stay down until that key is pressed on a real keyboard.
    pub fn release_all() {
        let mut sent = Vec::new();
        {
            let mut presses = PRESSED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            while let Some(press) = presses.down.pop() {
                match press.action {
                    Action::Media { usage } => {
                        let _ = media_key(usage, false);
                    }
                    action => sent.extend(presses.let_up(&action).unwrap_or_default()),
                }
            }
        }
        let _ = send(&sent);
        let _ = fn_key(false);
    }

    /// Lets up every modifier, `fn` included. For when Alan starts: a run
    /// that was killed while it held a key could not let it up itself, and the
    /// system keeps a key down until something lets it up — the modifiers
    /// change what every other key types, so they are the ones to see to.
    pub fn unstick_modifiers() {
        let ups: Vec<Sent> = MODIFIERS.iter().map(|(_, code, _)| Sent { key: *code, down: false, flags: CGEventFlags::empty(), main: false, again: false }).collect();
        let _ = send(&ups);
    }

    /// One press's keys go down. Held (`id`), the press stays in the bookkeeping
    /// until it is let up; `None` is a press on its way out.
    fn press(action: &Action, id: Option<u64>) -> Result<(), String> {
        let mut presses = PRESSED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let sent = presses.put_down(action, id)?;
        // Put down, then found not to be sendable: back up, so nothing stays down.
        if let Err(error) = send(&sent) {
            let undo = presses.let_up(action).unwrap_or_default();
            let _ = send(&undo);
            return Err(error);
        }
        instant(action)
    }

    /// What a press does at once, besides any key it puts down: a media key,
    /// which travels as an event of its own, and a scroll, which is a whole
    /// wheel turn every time — so a key held down goes on scrolling, the way a
    /// held key repeats. Nothing for an ordinary shortcut.
    fn instant(action: &Action) -> Result<(), String> {
        match *action {
            Action::Media { usage } => media_key(usage, true),
            Action::Scroll { direction, target, speed } => scroll(direction, target, speed),
            _ => Ok(()),
        }
    }

    /// One press's keys come up: the newest press that put them down.
    fn release(action: &Action) -> Result<(), String> {
        let mut presses = PRESSED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let sent = presses.let_up(action)?;
        send(&sent)?;
        if let Action::Media { usage } = action {
            media_key(*usage, false)?;
        }
        Ok(())
    }

    /// Repeats a held press the way the Mac repeats a key of its own, until it
    /// is let up.
    fn repeating(id: u64, action: Action) {
        let Some((first, again)) = repeat_times() else { return };
        sleep(first);
        loop {
            {
                let mut presses = PRESSED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                if !presses.is_held(id) {
                    return;
                }
                let repeated = match presses.again(&action) {
                    Ok(sent) => send(&sent),
                    Err(error) => Err(error),
                };
                if let Err(error) = repeated {
                    log::warn!("could not repeat {action:?}: {error}");
                    return;
                }
                // A media key or a scroll has no key to put down again: the whole of it goes.
                let _ = instant(&action);
            }
            sleep(again);
        }
    }

    /// Puts `fn` down, or lets it up, and keeps track of which. macOS answers
    /// only its real `fn` key by itself — this changes no input source — so it
    /// is for what listens to the key: an input method that speaks while `fn`
    /// is held. A press with `fn` in it counts the same way: `fn` comes up
    /// when nothing holds it any more.
    pub fn fn_key(down: bool) -> Result<(), String> {
        if !trusted() {
            return Err(super::NO_ACCESS.to_string());
        }
        {
            let mut presses = PRESSED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            // Already as asked: nothing goes out, and it is not let up twice.
            if !presses.count(FN_KEY_CODE, !down) {
                return Ok(());
            }
        }
        // Going down, it raises its own flag; coming up, it carries none.
        send(&[Sent { key: FN_KEY_CODE, down, flags: if down { CGEventFlags::MaskSecondaryFn } else { CGEventFlags::empty() }, main: true, again: false }])
    }

    /// A tap of the Mac's `fn` key, where that key is set to change the input
    /// source: the key goes down and up, then Alan moves on to the next input
    /// source itself, since macOS does not answer a pressed `fn`.
    fn fn_tap() -> Result<(), String> {
        fn_key(true)?;
        sleep(FN_HOLD);
        fn_key(false)?;
        next_input_source()
    }

    /// Switches to the input source after the current one, the way a tap of
    /// the Mac's `fn` key walks through the Input menu.
    pub fn next_input_source() -> Result<(), String> {
        on_main(|| unsafe {
            let sources = Owned(TISCreateInputSourceList(std::ptr::null(), false));
            let current = Owned(TISCopyCurrentKeyboardInputSource());
            let menu = input_menu(sources.0);
            let at = menu.iter().position(|source| CFEqual(*source, current.0));
            let Some(next) = next_one(menu.len(), at) else {
                return Err("这台 Mac 只启用了一个输入法，没有可切换的".to_string());
            };
            if TISSelectInputSource(menu[next]) != 0 {
                return Err("切换输入法没有成功".to_string());
            }
            Ok(())
        })
    }

    /// What the Input menu lists, in its order: the keyboard layouts and input
    /// modes that are on — not the palettes, nor an input method that stands
    /// for its modes.
    ///
    /// # Safety
    /// `list` is a `CFArrayRef` of input sources that is alive meanwhile.
    unsafe fn input_menu(list: *mut c_void) -> Vec<*mut c_void> {
        let keyboard = kTISCategoryKeyboardInputSource as *const c_void;
        (0..CFArrayGetCount(list))
            .map(|index| CFArrayGetValueAtIndex(list, index) as *mut c_void)
            .filter(|source| {
                let property = |key: usize| TISGetInputSourceProperty(*source, key as *const c_void);
                let category = property(kTISPropertyInputSourceCategory);
                let selectable = property(kTISPropertyInputSourceIsSelectCapable);
                !category.is_null() && CFEqual(category, keyboard) && !selectable.is_null() && CFBooleanGetValue(selectable)
            })
            .collect()
    }

    /// Where the one after `at` is, in a ring of `len` — the first one when
    /// the current is not among them; `None` when there is no other.
    fn next_one(len: usize, at: Option<usize>) -> Option<usize> {
        match at {
            Some(at) if len > 1 => Some((at + 1) % len),
            None if len > 0 => Some(0),
            _ => None,
        }
    }

    /// How this Mac repeats a key that is held down: how long before the
    /// first repeat, then how far apart. System Settings keeps both, in steps
    /// of 15 ms; with nothing kept, macOS takes 375 ms and 90 ms. `None` when
    /// repeating is off.
    fn repeat_times() -> Option<(Duration, Duration)> {
        let setting = |name: &str| {
            let value = global_setting(name);
            let mut steps = 0.0;
            // SAFETY: asked for a double, into a double.
            (!value.0.is_null() && unsafe { CFNumberGetValue(value.0, 6, &mut steps as *mut f64 as *mut c_void) }).then_some(steps)
        };
        repeat_from(setting("InitialKeyRepeat"), setting("KeyRepeat"))
    }

    /// A setting macOS keeps for every app, as the System Settings panes write
    /// them; nothing kept is a null, which is `Owned` without an object.
    fn global_setting(name: &str) -> Owned {
        let name = CFString::from_str(name);
        // SAFETY: the key is Alan's CFString, the domain the global one; the value is let go with the `Owned`.
        Owned(unsafe { CFPreferencesCopyAppValue(CFRetained::as_ptr(&name).cast().as_ptr(), kCFPreferencesAnyApplication as *const c_void) })
    }

    /// The two settings, in their 15 ms steps, as the two waits. "Off" is
    /// kept as a very long interval; so is anything that is not a number.
    fn repeat_from(first: Option<f64>, again: Option<f64>) -> Option<(Duration, Duration)> {
        const OFF: f64 = 2_000.0;
        let steps = |steps: f64| Duration::from_secs_f64(steps * 0.015);
        let first = first.filter(|steps| *steps > 0.0).unwrap_or(25.0);
        let again = again.filter(|steps| *steps > 0.0).unwrap_or(6.0);
        (again < OFF).then(|| (steps(first), steps(again)))
    }

    impl Presses {
        /// Whether the press known as `id` is still held.
        fn is_held(&self, id: u64) -> bool {
            self.down.iter().any(|press| press.id == Some(id))
        }

        /// One more press needs `key` down, or one fewer. Whether that is the
        /// moment the key goes down, or the moment it comes up.
        fn count(&mut self, key: CGKeyCode, up: bool) -> bool {
            if !up {
                let count = self.keys.entry(key).or_default();
                *count += 1;
                return *count == 1;
            }
            let Some(count) = self.keys.get_mut(&key) else { return false };
            if *count > 1 {
                *count -= 1;
                return false;
            }
            self.keys.remove(&key);
            true
        }

        /// What an action presses on a Mac keyboard: its modifiers, then the
        /// one key. A media key is none of these: it travels as an event of its own.
        ///
        /// Option goes down last and comes up first, the other modifiers being
        /// down around it. Put down first, it is pressed on its own — which is
        /// all a double tap of Option is to anything watching for one, as
        /// WeCom (企业微信) does to open its assistant: two ⌘⌥ presses close
        /// together read as one, and the assistant opens over what was being
        /// done. With ⌘ already down as ⌥ goes down, it is no tap of Option at
        /// all. Option with nothing else to go first still looks like what it is.
        fn keys_of(action: &Action) -> Result<(Vec<(CGKeyCode, CGEventFlags)>, Option<CGKeyCode>), String> {
            match *action {
                Action::HoldSelection | Action::ToggleSelection => Err("选择动作由按键引擎处理".into()),
                Action::Nothing | Action::Media { .. } | Action::Scroll { .. } => Ok((Vec::new(), None)),
                Action::Shortcut { mods, usage } => {
                    let key = key_code(usage).ok_or_else(|| format!("这台 Mac 没有这个键（0x{usage:02X}）"))?;
                    let mut modifiers: Vec<_> = MODIFIERS.iter().filter(|(bit, _, _)| mods & bit != 0).map(|(_, code, flag)| (*code, *flag)).collect();
                    modifiers.sort_by_key(|(_, flag)| *flag == CGEventFlags::MaskAlternate);
                    Ok((modifiers, Some(key)))
                }
            }
        }

        /// Every modifier flag of an action.
        fn own_flags(action: &Action) -> CGEventFlags {
            match *action {
                Action::Shortcut { mods, .. } => MODIFIERS.iter().filter(|(bit, _, _)| mods & bit != 0).fold(CGEventFlags::empty(), |flags, (_, _, flag)| flags | *flag),
                _ => CGEventFlags::empty(),
            }
        }

        /// The flag the main key of an action goes with, beyond the modifiers
        /// down. A Mac types F1–F12 as media keys unless `fn` is held; a rule
        /// that says F1 means the function key, so it always goes with that flag.
        fn flag_of(action: &Action) -> CGEventFlags {
            match *action {
                Action::Shortcut { usage: 0x3A..=0x45, .. } => CGEventFlags::MaskSecondaryFn,
                _ => CGEventFlags::empty(),
            }
        }

        /// Puts an action's keys down. A key another press holds stays as it is:
        /// it is already down. Each event carries the flags of this action's
        /// own modifiers — what a press is, is what it says, whatever else is held.
        fn put_down(&mut self, action: &Action, id: Option<u64>) -> Result<Vec<Sent>, String> {
            let (modifiers, key) = Self::keys_of(action)?;
            self.down.push(Press { id, action: action.clone() });
            let mut sent = Vec::new();
            let mut held = CGEventFlags::empty();
            for (code, flag) in &modifiers {
                held |= *flag;
                if self.count(*code, false) {
                    sent.push(Sent { key: *code, down: true, flags: held, main: false, again: false });
                }
            }
            if let Some(key) = key {
                if self.count(key, false) {
                    sent.push(Sent { key, down: true, flags: held | Self::flag_of(action), main: true, again: false });
                }
            }
            Ok(sent)
        }

        /// Lets an action's keys up again: the newest press that put them down.
        /// Nothing of it was down, so nothing is sent. A key another press
        /// still holds stays down.
        fn let_up(&mut self, action: &Action) -> Result<Vec<Sent>, String> {
            let Some(at) = self.down.iter().rposition(|press| press.action == *action) else {
                return Ok(Vec::new());
            };
            self.down.remove(at);
            let (modifiers, key) = Self::keys_of(action)?;
            let mut sent = Vec::new();
            if let Some(key) = key {
                let all = Self::own_flags(action);
                if self.count(key, true) {
                    sent.push(Sent { key, down: false, flags: all | Self::flag_of(action), main: true, again: false });
                }
            }
            // Coming up, each event carries this action's modifiers still down after it.
            let mut left = Self::own_flags(action);
            for (code, flag) in modifiers.into_iter().rev() {
                left -= flag;
                if self.count(code, true) {
                    sent.push(Sent { key: code, down: false, flags: left, main: false, again: false });
                }
            }
            Ok(sent)
        }

        /// The main key down once more, as the Mac's own repeat of it. Nothing
        /// to send for a press that has no such key.
        fn again(&mut self, action: &Action) -> Result<Vec<Sent>, String> {
            let (.., key) = Self::keys_of(action)?;
            Ok(key.map(|key| Sent { key, down: true, flags: Self::own_flags(action) | Self::flag_of(action), main: false, again: true }).into_iter().collect())
        }
    }

    /// Sends key events as they are, in order. The main key of a press is
    /// given a moment to itself on either side of its modifiers, long enough
    /// for the system to see them as separate presses.
    fn send(sent: &[Sent]) -> Result<(), String> {
        let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState).ok_or("无法创建键盘事件")?;
        for one in sent {
            if one.main && one.down {
                pause();
            }
            let event = CGEvent::new_keyboard_event(Some(&source), one.key, one.down).ok_or("无法创建键盘事件")?;
            CGEvent::set_flags(Some(&event), one.flags);
            if one.again {
                CGEvent::set_integer_value_field(Some(&event), CGEventField::KeyboardEventAutorepeat, 1);
            }
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
            if one.main && !one.down {
                pause();
            }
        }
        Ok(())
    }

    /// One media key event, down or up. Media keys travel as system-defined
    /// events. CoreGraphics alone does not seem to write one the system acts
    /// on; AppKit's does, so it is used.
    fn media_key(usage: u16, down: bool) -> Result<(), String> {
        let key = system_key(usage).ok_or_else(|| format!("这台 Mac 没有这个媒体键（0x{usage:02X}）"))?;
        let state: usize = if down { 0xa } else { 0xb };
        // What a real media key carries: subtype 8, the key in the high half
        // of `data1`, down or up in its second byte.
        let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
            NSEventType::SystemDefined,
            NSPoint::new(0.0, 0.0),
            NSEventModifierFlags(state << 8),
            0.0,
            0,
            None,
            8,
            ((key as isize) << 16) | ((state as isize) << 8),
            -1,
        )
        .ok_or("无法创建媒体键事件")?;
        if let Some(event) = event.CGEvent() {
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
        }
        Ok(())
    }

    /// Scrolls once, the way one notch of a wheel does: towards `direction`,
    /// as far as `speed` says. At the pointer; or — for
    /// [`ScrollTarget::Window`] — at the reading of the window in front, which
    /// is what sits above its box to type in (`anchor.rs`), wherever the
    /// pointer is. Nothing is clicked on the way, so the window in front keeps
    /// whatever had the focus in it, the selection, and the text typed into it
    /// so far.
    ///
    /// macOS takes a scroll event to whatever is under the point the event
    /// names — measured here on an AppKit window and on a web view — and takes
    /// the pointer there too, however the event is posted (`CGEventPostToPid`
    /// does not deliver a scroll at all). So the pointer is put straight back
    /// where the hand left it: the scroll has already gone where the event
    /// said (it goes by the event's own point, not by where the pointer is by
    /// the time the app gets to it), and the pointer is away for some ten
    /// microseconds, too brief to be seen. What an app does notice, when the
    /// pointer is in another window, is the pointer entering its window at
    /// that point and leaving again: a hover there may blink.
    /// Where the last scroll meant for the window went — to what window, and
    /// to what point in it — written down when it changes (`reading_of`), to
    /// be read afterwards when a scroll did not land where it seemed it
    /// should.
    static LAST_READING: Mutex<Option<(i32, CGRect, CGPoint)>> = Mutex::new(None);

    fn scroll(direction: ScrollDirection, target: ScrollTarget, speed: ScrollSpeed) -> Result<(), String> {
        // A bare event is made with where the pointer is: that is where it is to be left.
        let home = CGEvent::new(None).map(|mouse| CGEvent::location(Some(&mouse))).unwrap_or(CGPoint::ZERO);
        let at = match target {
            ScrollTarget::Pointer => home,
            // The app in front has no window on screen — it lives in the menu bar, or all is hidden: the pointer's.
            ScrollTarget::Window => apps::front().map(|front| reading_of(&front)).unwrap_or(home),
        };
        post_scroll(wheel_points(direction, speed, natural_scrolling()), at)
    }

    /// Where to read in the window in front (`anchor::body_point`), and — when
    /// it is another window than last time, or another place in it — that
    /// written down.
    fn reading_of(front: &apps::Front) -> CGPoint {
        let at = anchor::body_point(front);
        let mut last = LAST_READING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if last.is_none_or(|last| last != (front.pid, front.bounds, at)) {
            *last = Some((front.pid, front.bounds, at));
            log::info!(
                "scrolling: the window in front is of process {} at ({}, {}), {} by {}, and the point is ({}, {})",
                front.pid, front.bounds.origin.x, front.bounds.origin.y, front.bounds.size.width, front.bounds.size.height, at.x, at.y
            );
        }
        at
    }

    /// Posts one turn of the wheel at `at`: `points` towards the end of the page
    /// with a negative number ([`wheel_points`]).
    fn post_scroll(points: i32, at: CGPoint) -> Result<(), String> {
        let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState).ok_or("无法创建滚动事件")?;
        let event = CGEvent::new_scroll_wheel_event2(Some(&source), CGScrollEventUnit::Pixel, 1, points, 0, 0).ok_or("无法创建滚动事件")?;
        // A bare event is made with where the pointer is: that is where it is to be left.
        let home = CGEvent::new(None).map(|mouse| CGEvent::location(Some(&mouse))).unwrap_or(CGPoint::ZERO);
        CGEvent::set_location(Some(&event), at);
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
        if at != home && CGWarpMouseCursorPosition(home) != CGError::Success {
            log::warn!("could not put the pointer back at ({}, {})", home.x, home.y);
        }
        Ok(())
    }

    /// How far the wheel turns, and which way. A scroll event says "towards
    /// the end of the page" with a negative number. A wheel of the Mac's own
    /// is turned around by the "natural" setting before any app sees it; a
    /// posted one is not (measured, with the setting on) — so it is done
    /// here, and a turn to the right reads on the same on every Mac.
    fn wheel_points(direction: ScrollDirection, speed: ScrollSpeed, natural: bool) -> i32 {
        let sign = if (direction == ScrollDirection::Down) == natural { 1 } else { -1 };
        sign * speed.points()
    }

    /// Whether this Mac scrolls the natural way (System Settings → Mouse or
    /// Trackpad → Scroll direction). With nothing kept it is on, as a Mac
    /// comes.
    fn natural_scrolling() -> bool {
        let value = global_setting("com.apple.swipescrolldirection");
        value.0.is_null() || unsafe { CFBooleanGetValue(value.0) }
    }

    /// Long enough for the system to see the keys as separate presses.
    fn pause() {
        sleep(Duration::from_millis(8));
    }

    /// Opens System Settings on one of the Privacy lists, e.g. [`super::ACCESSIBILITY_PANE`].
    pub fn open_settings(pane: &str) {
        let _ = std::process::Command::new("open")
            .arg(format!("x-apple.systempreferences:com.apple.preference.security?{pane}"))
            .status();
    }

    #[cfg(test)]
    mod tests {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use super::*;

        /// Every main key on the on-screen keyboard, by HID usage (`VK_ROWS`
        /// and `VK_EXTRA_KEYS` in `src/device/protocol.ts`).
        const ON_SCREEN: &[u16] = &[
            0x29, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, //
            0x35, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2d, 0x2e, 0x2a, //
            0x2b, 0x14, 0x1a, 0x08, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30, 0x31, //
            0x39, 0x04, 0x16, 0x07, 0x09, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34, 0x28, //
            0x1d, 0x1b, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0x2c, //
            0x50, 0x52, 0x51, 0x4f, 0x4a, 0x4d, 0x4b, 0x4e, 0x4c, //
            0x68, 0x69, 0x6a, 0x6b, 0x6c, 0x6d, 0x6e, 0x6f,
        ];

        #[test]
        fn every_key_the_screen_keyboard_offers_can_be_pressed() {
            let missing: Vec<String> = ON_SCREEN.iter().filter(|usage| key_code(**usage).is_none()).map(|usage| format!("0x{usage:02X}")).collect();
            assert!(missing.is_empty(), "no Mac key for {missing:?}");
        }

        #[test]
        fn a_few_known_keys_land_where_they_should() {
            // A, 5, Enter, Esc, Tab, Space, F5, F13, ⌦, ←
            let keys: Vec<CGKeyCode> = [0x04, 0x22, 0x28, 0x29, 0x2b, 0x2c, 0x3e, 0x68, 0x4c, 0x50].iter().map(|usage| key_code(*usage).unwrap()).collect();
            assert_eq!(keys, [0x00, 0x17, 0x24, 0x35, 0x30, 0x31, 0x60, 0x69, 0x75, 0x7B]);
            assert_eq!(key_code(0), None);
        }

        #[test]
        fn every_media_key_offered_is_a_system_key() {
            // `MEDIA_GROUPS` in `src/device/protocol.ts`.
            let offered = [0xb6, 0xcd, 0xb5, 0xb7, 0xea, 0xe9, 0xe2, 0x70, 0x6f];
            for usage in offered {
                assert!(system_key(usage).is_some(), "no system key for 0x{usage:02X}");
            }
            assert_eq!(system_key(0x0f09), None);
        }

        /// Presses the mute key twice on this Mac, so it needs Accessibility
        /// trust and flips the mute state for a moment. Run it by hand:
        /// `cargo test --lib presses_a_media_key -- --ignored`.
        #[test]
        #[ignore]
        fn presses_a_media_key_on_this_mac() {
            assert!(trusted(), "this process is not trusted to press keys");
            let muted = || {
                let output = std::process::Command::new("osascript")
                    .args(["-e", "output muted of (get volume settings)"])
                    .output()
                    .expect("osascript");
                String::from_utf8_lossy(&output.stdout).trim() == "true"
            };
            let before = muted();
            perform(Action::Media { usage: 0xE2 }).unwrap();
            sleep(Duration::from_millis(400));
            let after = muted();
            // Back to how it was.
            perform(Action::Media { usage: 0xE2 }).unwrap();
            sleep(Duration::from_millis(400));
            assert_ne!(before, after, "the mute key did nothing");
            assert_eq!(muted(), before, "could not put the mute state back");
        }

        #[test]
        fn a_modifier_bit_is_one_key() {
            let bits: Vec<u16> = MODIFIERS.iter().map(|(bit, _, _)| *bit).collect();
            assert_eq!(bits, [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, FN]);
        }

        #[test]
        fn the_next_input_source_is_the_one_after_around_the_menu() {
            // ABC, Japanese, Doubao: on from the last one wraps round to the first.
            assert_eq!(next_one(3, Some(0)), Some(1));
            assert_eq!(next_one(3, Some(2)), Some(0));
            // The current one is not in the menu: start at the first.
            assert_eq!(next_one(3, None), Some(0));
            // Nothing to change to.
            assert_eq!(next_one(1, Some(0)), None);
            assert_eq!(next_one(0, None), None);
        }

        const CONTROL_OPTION_SPACE: Action = Action::Shortcut { mods: 0x05, usage: 0x2c };
        const COMMAND_A: Action = Action::Shortcut { mods: 0x08, usage: 0x04 };
        const COMMAND_C: Action = Action::Shortcut { mods: 0x08, usage: 0x06 };

        const CONTROL: CGKeyCode = 0x3B;
        const OPTION: CGKeyCode = 0x3A;
        const BOTH: CGEventFlags = CGEventFlags::MaskControl.union(CGEventFlags::MaskAlternate);
        const COMMAND: CGKeyCode = 0x37;
        const SPACE: CGKeyCode = 0x31;
        const A: CGKeyCode = 0x00;
        const C: CGKeyCode = 0x08;

        fn sent(key: CGKeyCode, down: bool, flags: CGEventFlags, main: bool) -> Sent {
            Sent { key, down, flags, main, again: false }
        }

        #[test]
        fn a_press_goes_down_with_the_flags_of_what_is_down_after_it() {
            let mut presses = Presses::default();
            // Modifiers first, in the order a hand puts them down, then the key.
            let down = vec![sent(CONTROL, true, CGEventFlags::MaskControl, false), sent(OPTION, true, BOTH, false), sent(SPACE, true, BOTH, true)];
            assert_eq!(presses.put_down(&CONTROL_OPTION_SPACE, None).unwrap(), down);
            // The key first, then the modifiers, each carrying those still down after it.
            let up = vec![sent(SPACE, false, BOTH, true), sent(OPTION, false, CGEventFlags::MaskControl, false), sent(CONTROL, false, CGEventFlags::empty(), false)];
            assert_eq!(presses.let_up(&CONTROL_OPTION_SPACE).unwrap(), up);
            assert!(presses.keys.is_empty(), "something is still down");
            assert!(presses.down.is_empty(), "a press is still listed");
        }

        #[test]
        fn option_goes_down_last_and_comes_up_first() {
            const COMMAND_OPTION_RIGHT: Action = Action::Shortcut { mods: 0x0c, usage: 0x4f };
            let right = key_code(0x4f).unwrap();
            let both = CGEventFlags::MaskCommand.union(CGEventFlags::MaskAlternate);
            let mut presses = Presses::default();
            // ⌘ is down by the time ⌥ goes down, and still down once ⌥ has come up: ⌥ is never pressed on its own, which is what WeCom takes two of to open its assistant.
            let down = vec![sent(COMMAND, true, CGEventFlags::MaskCommand, false), sent(OPTION, true, both, false), sent(right, true, both, true)];
            assert_eq!(presses.put_down(&COMMAND_OPTION_RIGHT, None).unwrap(), down);
            let up = vec![sent(right, false, both, true), sent(OPTION, false, CGEventFlags::MaskCommand, false), sent(COMMAND, false, CGEventFlags::empty(), false)];
            assert_eq!(presses.let_up(&COMMAND_OPTION_RIGHT).unwrap(), up);
            // Two presses close together are two of ⌘ and none of ⌥ on its own.
            assert_eq!(presses.put_down(&COMMAND_OPTION_RIGHT, None).unwrap(), down);
            // Option with nothing else to go first is pressed on its own, as a keyboard presses it.
            let mut alone = Presses::default();
            let option_left = Action::Shortcut { mods: 0x04, usage: 0x50 };
            assert_eq!(alone.put_down(&option_left, None).unwrap(), vec![sent(OPTION, true, CGEventFlags::MaskAlternate, false), sent(key_code(0x50).unwrap(), true, CGEventFlags::MaskAlternate, true)]);
        }

        #[test]
        fn a_modifier_another_press_holds_is_not_let_up() {
            let mut presses = Presses::default();
            presses.put_down(&COMMAND_A, Some(1)).unwrap();
            // ⌘ is down already: only the key goes down, and only the key comes up.
            assert_eq!(presses.put_down(&COMMAND_C, None).unwrap(), vec![sent(C, true, CGEventFlags::MaskCommand, true)]);
            assert_eq!(presses.let_up(&COMMAND_C).unwrap(), vec![sent(C, false, CGEventFlags::MaskCommand, true)]);
            assert_eq!(presses.keys.get(&COMMAND), Some(&1), "⌘ is still held by the first press");
            // The last one to let go of ⌘ is the one that lets it up.
            assert_eq!(presses.let_up(&COMMAND_A).unwrap(), vec![sent(A, false, CGEventFlags::MaskCommand, true), sent(COMMAND, false, CGEventFlags::empty(), false)]);
            assert!(presses.keys.is_empty());
        }

        #[test]
        fn letting_up_what_was_never_down_sends_nothing() {
            let mut presses = Presses::default();
            assert!(presses.let_up(&COMMAND_A).unwrap().is_empty());
            // Not even when the same modifier is down by another press.
            presses.put_down(&COMMAND_C, Some(1)).unwrap();
            assert!(presses.let_up(&COMMAND_A).unwrap().is_empty());
            assert_eq!(presses.keys.get(&COMMAND), Some(&1), "the other press's ⌘ was let up");
        }

        #[test]
        fn a_repeat_is_the_main_key_down_again_and_only_while_held() {
            let mut presses = Presses::default();
            presses.put_down(&CONTROL_OPTION_SPACE, Some(7)).unwrap();
            assert_eq!(presses.again(&CONTROL_OPTION_SPACE).unwrap(), vec![Sent { key: SPACE, down: true, flags: BOTH, main: false, again: true }]);
            assert!(presses.is_held(7));
            presses.let_up(&CONTROL_OPTION_SPACE).unwrap();
            assert!(!presses.is_held(7), "let go: its repeat has to stop");
        }

        #[test]
        fn a_function_key_goes_with_the_fn_flag() {
            let f5 = Action::Shortcut { mods: 0x08, usage: 0x3e };
            let mut presses = Presses::default();
            assert_eq!(presses.put_down(&f5, None).unwrap(), vec![sent(COMMAND, true, CGEventFlags::MaskCommand, false), Sent { key: key_code(0x3e).unwrap(), down: true, flags: CGEventFlags::MaskCommand | CGEventFlags::MaskSecondaryFn, main: true, again: false }]);
            // No main key to repeat for a media key, and nothing to hold for nothing.
            assert!(presses.again(&Action::Media { usage: 0xe2 }).unwrap().is_empty());
            assert!(presses.again(&Action::Nothing).unwrap().is_empty());
        }

        #[test]
        fn the_repeat_waits_as_the_settings_say() {
            let ms = |first: u64, again: u64| (Duration::from_millis(first), Duration::from_millis(again));
            // Nothing kept: what macOS goes by.
            assert_eq!(repeat_from(None, None), Some(ms(375, 90)));
            assert_eq!(repeat_from(Some(35.0), Some(2.0)), Some(ms(525, 30)));
            // Off is kept as a very long interval.
            assert_eq!(repeat_from(Some(25.0), Some(300_000.0)), None);
            // What makes no sense is read as nothing kept.
            assert_eq!(repeat_from(Some(0.0), Some(-1.0)), Some(ms(375, 90)));
        }

        #[test]
        fn a_wheel_says_down_with_a_negative_number_whatever_the_mac_s_setting() {
            // A Mac that scrolls the other way would turn a wheel of its own around; a posted one it leaves, so it is turned here.
            assert_eq!(wheel_points(ScrollDirection::Down, ScrollSpeed::Normal, false), -100);
            assert_eq!(wheel_points(ScrollDirection::Up, ScrollSpeed::Normal, false), 100);
            assert_eq!(wheel_points(ScrollDirection::Down, ScrollSpeed::Normal, true), 100);
            assert_eq!(wheel_points(ScrollDirection::Up, ScrollSpeed::Slow, true), -40);
            assert_eq!(wheel_points(ScrollDirection::Down, ScrollSpeed::Fast, false), -300);
        }

        #[test]
        fn a_scroll_puts_no_key_down_and_lets_none_up() {
            let scroll = Action::Scroll { direction: ScrollDirection::Down, target: ScrollTarget::Pointer, speed: ScrollSpeed::Normal };
            let mut presses = Presses::default();
            assert!(presses.put_down(&scroll, Some(1)).unwrap().is_empty());
            assert!(presses.again(&scroll).unwrap().is_empty());
            assert!(presses.let_up(&scroll).unwrap().is_empty());
            assert!(presses.keys.is_empty(), "a scroll holds a key down");
        }

        /// Scrolls whatever is under the pointer on this Mac, so it needs
        /// Accessibility trust and moves a page of the app in front. Run it by
        /// hand: `cargo test --lib scrolls_under_the_pointer -- --ignored`.
        #[test]
        #[ignore]
        fn scrolls_once_under_the_pointer_on_this_mac() {
            assert!(trusted(), "this process is not trusted to press keys");
            let home = CGEvent::new(None).map(|mouse| CGEvent::location(Some(&mouse))).unwrap();
            scroll(ScrollDirection::Down, ScrollTarget::Window, ScrollSpeed::Normal).unwrap();
            // The pointer is where it was: the scroll went to the window's body, and came back.
            let now = CGEvent::new(None).map(|mouse| CGEvent::location(Some(&mouse))).unwrap();
            assert_eq!(now, home, "the pointer was left somewhere else");
            // What was sent is seen by the system a moment later — and a process that leaves at once can take its event with it.
            sleep(Duration::from_millis(200));
        }

        /// Turns the knob by hand, the way the app does: `REAI_TURNS` scrolls
        /// meant for the window in front, `REAI_EVERY_MS` apart (`up`, or
        /// `down` with `REAI_DIRECTION=down`), saying each time where the
        /// scroll goes — to see whether the point holds while the app in
        /// front is busy scrolling. With `REAI_LOOK_AT` set to a process, it
        /// is that app's window rather than the one in front. Takes it all
        /// back afterwards, slowly.
        #[test]
        #[ignore]
        fn a_series_of_turns_by_hand() {
            use std::time::Instant;
            assert!(trusted(), "this process is not trusted to press keys");
            let number: usize = std::env::var("REAI_TURNS").ok().and_then(|value| value.parse().ok()).unwrap_or(8);
            let every = Duration::from_millis(std::env::var("REAI_EVERY_MS").ok().and_then(|value| value.parse().ok()).unwrap_or(150));
            let look_at = std::env::var("REAI_LOOK_AT").ok().and_then(|value| value.parse::<i32>().ok());
            let down = std::env::var("REAI_DIRECTION").as_deref() == Ok("down");
            let (way, back) = if down { (ScrollDirection::Down, ScrollDirection::Up) } else { (ScrollDirection::Up, ScrollDirection::Down) };
            let points = |direction| wheel_points(direction, ScrollSpeed::Normal, natural_scrolling());
            for turn in 0..number {
                let started = Instant::now();
                let front = match look_at {
                    Some(pid) => apps::front_of(pid),
                    None => apps::front(),
                };
                let at = front.as_ref().map(|front| anchor::body_point(front));
                println!("turn {turn}: window {:?} → point {:?}, asked in {:?}", front, at, started.elapsed());
                post_scroll(points(way), at.unwrap_or(CGPoint::new(-20000.0, -20000.0))).unwrap();
                sleep(every);
            }
            println!("taking it back");
            let at = match look_at {
                Some(pid) => apps::front_of(pid),
                None => apps::front(),
            };
            for _ in 0..number {
                post_scroll(points(back), anchor::body_point(&at.clone().unwrap())).unwrap();
                sleep(Duration::from_millis(250));
            }
            sleep(Duration::from_millis(300));
        }

        #[test]
        fn letting_everything_up_ends_with_nothing_down() {
            let mut presses = Presses::default();
            presses.put_down(&COMMAND_A, Some(1)).unwrap();
            presses.put_down(&CONTROL_OPTION_SPACE, Some(2)).unwrap();
            assert!(!presses.keys.is_empty());
            release_all();
            let presses = PRESSED.lock().unwrap();
            assert!(presses.keys.is_empty(), "{:?}", presses.keys);
            assert!(presses.down.is_empty());
        }

        // A tap on this Mac's session, to count what Alan sends; and the run loop that delivers it.
        #[link(name = "CoreGraphics", kind = "framework")]
        extern "C" {
            fn CGEventTapCreate(tap: u32, place: u32, options: u32, events_of_interest: u64, callback: extern "C" fn(*mut c_void, u32, *mut c_void, *mut c_void) -> *mut c_void, user_info: *mut c_void) -> *mut c_void;
            fn CGEventGetIntegerValueField(event: *mut c_void, field: u32) -> isize;
        }
        #[link(name = "CoreFoundation", kind = "framework")]
        extern "C" {
            static kCFRunLoopDefaultMode: *const c_void;
            fn CFRunLoopGetCurrent() -> *mut c_void;
            fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source_handled: bool) -> c_int;
            fn CFMachPortCreateRunLoopSource(allocator: *const c_void, port: *mut c_void, order: isize) -> *mut c_void;
            fn CFRunLoopAddSource(rl: *mut c_void, source: *mut c_void, mode: *const c_void);
        }

        /// The key downs of F20 that went by, and how many of them were repeats.
        static F20_DOWNS: AtomicUsize = AtomicUsize::new(0);
        static F20_REPEATS: AtomicUsize = AtomicUsize::new(0);
        static F20_UPS: AtomicUsize = AtomicUsize::new(0);

        /// Lets the three keys of this test up, whatever the bookkeeping says:
        /// for a run that died with them down — the system keeps a key down
        /// until something lets it up, whatever process put it there.
        fn unstick() {
            let ups = [Sent { key: key_code(0x6f).unwrap(), down: false, flags: BOTH, main: true, again: false }, Sent { key: OPTION, down: false, flags: CGEventFlags::MaskControl, main: false, again: false }, Sent { key: CONTROL, down: false, flags: CGEventFlags::empty(), main: false, again: false }];
            let _ = send(&ups);
        }

        /// On the stack for the whole test, so that a failed assertion cannot leave the keys down.
        struct LetUp;

        impl Drop for LetUp {
            fn drop(&mut self) {
                release_all();
                unstick();
            }
        }

        extern "C" fn count_f20(_: *mut c_void, kind: u32, event: *mut c_void, _: *mut c_void) -> *mut c_void {
            // kCGEventKeyDown 10, kCGEventKeyUp 11; the key is in kCGKeyboardEventKeycode 9.
            let is_f20 = || unsafe { CGEventGetIntegerValueField(event, 9) == 0x5A };
            if !is_f20() {
                return event;
            }
            match kind {
                10 if unsafe { CGEventGetIntegerValueField(event, 8) } == 1 => F20_REPEATS.fetch_add(1, Ordering::SeqCst),
                10 => F20_DOWNS.fetch_add(1, Ordering::SeqCst),
                11 => F20_UPS.fetch_add(1, Ordering::SeqCst),
                _ => 0,
            };
            event
        }

        /// Holds ⌃⌥F20 — a key no app waits for — for a moment on this Mac, so
        /// it needs Accessibility trust and, for a moment, holds two modifiers.
        /// Run it by hand: `cargo test --lib holds_a_key -- --ignored`.
        #[test]
        #[ignore]
        fn holds_a_key_down_on_this_mac_until_it_is_let_up() {
            assert!(trusted(), "this process is not trusted to press keys");
            let action = Action::Shortcut { mods: 0x41, usage: 0x6f };
            let key = key_code(0x6f).unwrap();
            let down = || CGEventSource::key_state(CGEventSourceStateID::HIDSystemState, key);
            let flags = || CGEventSource::flags_state(CGEventSourceStateID::HIDSystemState);
            println!("before: F20 down {}, flags {:?}", down(), flags());
            let _let_up = LetUp;
            unstick();

            // What is sent is seen by the system a moment later, not at once: wait for it.
            let settle = |want: bool| {
                let until = std::time::Instant::now() + Duration::from_millis(500);
                while down() != want && std::time::Instant::now() < until {
                    sleep(Duration::from_millis(10));
                }
                down() == want
            };
            assert!(settle(false), "F20 is down already, and could not be let up");

            // kCGSessionEventTap 1, kCGHeadInsertEventTap 0, kCGEventTapOptionListenOnly 1; key down and key up.
            let port = unsafe { CGEventTapCreate(1, 0, 1, (1 << 10) | (1 << 11), count_f20, std::ptr::null_mut()) };
            let source = if port.is_null() { std::ptr::null_mut() } else { unsafe { CFMachPortCreateRunLoopSource(std::ptr::null(), port, 0) } };
            let pump = |seconds: f64| unsafe {
                if !source.is_null() {
                    CFRunLoopAddSource(CFRunLoopGetCurrent(), source, kCFRunLoopDefaultMode);
                }
                CFRunLoopRunInMode(kCFRunLoopDefaultMode, seconds, false)
            };
            let seen = || (F20_DOWNS.load(Ordering::SeqCst), F20_REPEATS.load(Ordering::SeqCst), F20_UPS.load(Ordering::SeqCst));

            press_down(&action).unwrap();
            // Down, and down for the system: the key and both modifiers.
            assert!(settle(true), "F20 did not go down");
            assert!(flags().contains(CGEventFlags::MaskControl | CGEventFlags::MaskAlternate), "the modifiers are not down: {:?}", flags());
            // 375 ms before the first repeat, then one every 90 ms: 700 ms makes about four.
            pump(0.7);
            let while_held = seen();
            assert!(down(), "F20 came up while it is held");

            press_up(&action).unwrap();
            assert!(settle(false), "F20 is still down after it was let up");
            pump(0.4);
            let after = seen();
            println!("while held for 0.7 s (presses, repeats, let-gos): {while_held:?}; 0.4 s after letting go: {after:?}");

            if port.is_null() {
                println!("no tap: the repeats could not be counted (this process is not allowed to listen)");
            } else {
                // One press at first, repeats while held, one let-go — and no repeat after it.
                assert_eq!(while_held.0, 1, "the key went down more than once by Alan's doing");
                assert!(while_held.1 >= 3, "too few repeats while held: {while_held:?}");
                assert_eq!(while_held.2, 0, "the key came up while held: {while_held:?}");
                assert_eq!(after.2, 1, "the key has to come up exactly once: {after:?}");
                assert_eq!(after.1, while_held.1, "it kept repeating after it was let up: {after:?}");
            }
            release_all();
            assert!(settle(false), "something is still down");
        }

        // A serial queue of Alan's own for the tests, and what holds its work back.
        extern "C" {
            fn dispatch_queue_create(label: *const std::ffi::c_char, attr: *mut c_void) -> *mut c_void;
            fn dispatch_suspend(object: *mut c_void);
            fn dispatch_resume(object: *mut c_void);
            fn dispatch_release(object: *mut c_void);
        }

        /// A serial queue, let go when dropped.
        struct Queue(*mut c_void);

        impl Queue {
            fn new() -> Self {
                let label = c"com.reai.board-alan.test";
                // SAFETY: a plain name; the queue is Alan's to let go.
                Queue(unsafe { dispatch_queue_create(label.as_ptr(), std::ptr::null_mut()) })
            }
        }

        impl Drop for Queue {
            fn drop(&mut self) {
                // SAFETY: made by `new`; let go once, here.
                unsafe { dispatch_release(self.0) };
            }
        }

        // The switch itself — that the main thread takes it, and the input
        // source really changes — is `tests/main_thread.rs`: it needs the
        // real main thread, which a test harness never gives up.

        #[test]
        fn work_handed_over_runs_on_the_queue_and_its_answer_comes_back() {
            let queue = Queue::new();
            assert!(!queue.0.is_null(), "no queue was made");
            let here = std::thread::current().id();
            let ran_on: Mutex<Option<std::thread::ThreadId>> = Mutex::new(None);
            let answer = unsafe {
                hand_to(queue.0, Duration::from_secs(5), || {
                    *ran_on.lock().unwrap() = Some(std::thread::current().id());
                    Ok(String::from("the work's answer"))
                })
            };
            assert_eq!(answer, Some(Ok(String::from("the work's answer"))));
            // On the queue's thread, not on the one that asked.
            assert_ne!(ran_on.lock().unwrap().unwrap(), here);
        }

        #[test]
        fn work_a_queue_does_not_take_is_not_waited_for_forever() {
            let queue = Queue::new();
            unsafe { dispatch_suspend(queue.0) };
            let started = std::time::Instant::now();
            let answer: Option<Result<(), String>> = unsafe { hand_to(queue.0, Duration::from_millis(200), || Ok(())) };
            assert!(answer.is_none(), "nothing can come back from a queue that is held");
            assert!(started.elapsed() >= Duration::from_millis(200));
            // A queue must not be let go while it is held, so let the work go first.
            unsafe { dispatch_resume(queue.0) };
        }
    }
}

#[cfg(target_os = "macos")]
pub use platform::{fn_key, next_input_source, open_settings, perform, press_down, press_up, release_all, request_access, trusted, unstick_modifiers};

#[cfg(not(target_os = "macos"))]
mod platform {
    use super::NO_ACCESS;
    use crate::rules::Action;

    pub fn trusted() -> bool {
        false
    }

    pub fn request_access() {}

    pub fn open_settings(_: &str) {}

    pub fn perform(action: Action) -> Result<(), String> {
        if matches!(action, Action::Nothing) {
            return Ok(());
        }
        Err(format!("{NO_ACCESS}（仅支持 macOS）"))
    }

    pub fn fn_key(_: bool) -> Result<(), String> {
        Err(format!("{NO_ACCESS}（仅支持 macOS）"))
    }

    pub fn next_input_source() -> Result<(), String> {
        Err("切换输入法仅支持 macOS".to_string())
    }

    pub fn press_down(_: &Action) -> Result<(), String> {
        Err(format!("{NO_ACCESS}（仅支持 macOS）"))
    }

    pub fn press_up(_: &Action) -> Result<(), String> {
        Err(format!("{NO_ACCESS}（仅支持 macOS）"))
    }

    pub fn release_all() {}

    pub fn unstick_modifiers() {}
}

#[cfg(not(target_os = "macos"))]
pub use platform::{fn_key, next_input_source, open_settings, perform, press_down, press_up, release_all, request_access, trusted, unstick_modifiers};
