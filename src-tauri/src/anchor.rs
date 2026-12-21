//! Where a scroll meant for "the window" goes (`executor.rs`): the reading
//! that is above the box a person types in. The app in front is asked, through
//! the Accessibility API, where that box is; the body is what sits directly
//! above it in its column — in a conversation, the messages over the composer.
//! Nothing in that is guessed from the window's size, so it holds whatever
//! shape the window has, and it is the column being typed in, not a list
//! beside it.
//!
//! The point is in the margin of that column, near its lower end: over no
//! message, so nothing lights up as the pointer passes, and over no box of a
//! message's own that might scroll instead. Measured on Codex: the margin and
//! the middle both scroll the conversation by exactly what was asked, while a
//! point just above the text's own place does not — it is still in the
//! composer, which has padding of its own around the text. With no box to go
//! by, or no time to find one, it is the window's own middle, a little above
//! its centre, as was gone by before.
//!
//! Asking is not free: each question to an app costs about a tenth of a
//! millisecond, and an app busy writing an answer is slower still. So the box
//! is asked for where a conversation keeps it — up from the middle of the
//! window's lower edge — and walked the whole window for only when that comes
//! to nothing; once found it is asked of itself, not looked for again
//! ([`body_point`]). A web view — Codex's window is one — shows what it holds
//! only to assistive technology: it is switched on when that is what is met
//! with, and until it has opened there is the guess to go by.
//!
//! An app is asked one thing for `apps.rs` too: whether it has the keyboard
//! ([`has_the_keyboard`]). A floating panel can have it while macOS still
//! names the app behind it as the one in front.

use objc2_core_foundation::{CGPoint, CGRect};

use crate::apps::Front;

/// How far in from the left edge of the column, and up from its lower end, the point is.
const MARGIN: f64 = 12.0;
const INSET: f64 = 20.0;
/// How far above the box the point goes when the layout did not say what is
/// above it: clear of the padding a composer draws around its text.
const ABOVE_THE_BOX: f64 = 40.0;
/// How far up from the window's lower edge the window is walked through for
/// the box to type in: a conversation keeps it there, and what does not reach
/// down into that is not gone into.
const UP_FROM_THE_BOTTOM_OF_THE_WALK: f64 = 320.0;

/// Whether what is shown in `frame` reaches down into the lower part of the
/// window: where a conversation keeps its box to type in.
fn reaches_down(frame: CGRect, window: CGRect) -> bool {
    !frame.is_empty() && frame.min().y <= window.max().y && frame.max().y >= window.max().y - UP_FROM_THE_BOTTOM_OF_THE_WALK
}

/// What the app in front said about its box to type in, and what was made of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// The text's own place.
    pub input: CGRect,
    /// The box drawn around it — its padding, its buttons: the first thing
    /// around the text that is more than the text's place.
    pub around: CGRect,
    /// What sits directly above that box, in its column. `None` when the
    /// layout does not have it so.
    pub above: Option<CGRect>,
}

/// How far short of where the box begins what is above it may end: a gap
/// of this much is still what sits directly above.
const A_GAP_ABOVE_THE_BOX: f64 = 16.0;
/// How much higher than the box what is above it rises at least, in heights
/// of the text's place: a body to read, not a title bar or a divider.
const A_BODY_RISES: f64 = 3.0;

/// Whether `candidate` is what is read above `of`, in the column `input` is
/// in: under the same parent, taking in the middle of the text's place, and
/// ending where `of` begins or no higher than a gap above it — or going on
/// behind it, as a column does when the box is drawn over its lower end
/// (measured on Codex: its conversation runs on behind the composer by a
/// hundred and fourteen points) — and rising well above `of` all the same.
fn directly_above(input: CGRect, of: CGRect, candidate: CGRect) -> bool {
    let middle = input.mid().x;
    candidate.max().y >= of.min().y - A_GAP_ABOVE_THE_BOX
        && candidate.min().y <= of.min().y - input.size.height * A_BODY_RISES
        && candidate.min().x <= middle
        && middle <= candidate.max().x
        && !candidate.is_empty()
}

/// The first frame around the text that is more than the text's place.
fn larger(frame: CGRect, input: CGRect) -> bool {
    frame.size.height >= input.size.height + 4.0 || frame.size.width >= input.size.width + 4.0
}

/// Where to scroll, as the layout says: in the margin of what is above the
/// box, near its lower end; or, with nothing known to be above it, straight up
/// from the text, clear of the box.
fn point_of(layout: &Layout, window: CGRect) -> CGPoint {
    let at = match layout.above {
        Some(above) => {
            // The box as drawn is as far down as goes, were the column be told of as showing from behind it: the point stays over the column, never over the box.
            let down_to = above.max().y.min(layout.around.min().y);
            CGPoint::new(above.min().x + MARGIN.min(above.size.width / 8.0), down_to - INSET.min((down_to - above.min().y) / 4.0))
        }
        None => CGPoint::new(layout.input.mid().x, layout.around.min().y - ABOVE_THE_BOX),
    };
    inside(window, at)
}

/// The window's own middle, a little above its centre: where the reading
/// usually is, and a box to type in usually is not. A guess that costs
/// nothing, not a look at what the window holds.
fn guess(window: CGRect) -> CGPoint {
    CGPoint::new(window.origin.x + window.size.width * 0.5, window.origin.y + window.size.height * 0.4)
}

/// `at`, had the layout put it out of the window.
fn inside(window: CGRect, at: CGPoint) -> CGPoint {
    if window.size.width < 8.0 || window.size.height < 8.0 {
        return window.mid();
    }
    CGPoint::new(
        at.x.clamp(window.min().x + 2.0, window.max().x - 2.0),
        at.y.clamp(window.min().y + 2.0, window.max().y - 2.0),
    )
}

/// Where a scroll meant for the window in front goes: above the box to type
/// in, when the app in front tells of one; else the window's own middle. The
/// app is asked at most every few hundred milliseconds, so a knob turned fast
/// is not held up by the asking.
pub fn body_point(front: &Front) -> CGPoint {
    imp::reading_spot(front.pid, front.bounds).unwrap_or_else(|| guess(front.bounds))
}

/// Whether the app `pid` has the keyboard — whether what has the keyboard
/// focus on the desktop is in it — as the app itself says: an app the keyboard
/// is not in answers that nothing in it has it. For the app in front to be
/// known when a floating panel of another app has the keyboard, without that
/// app becoming the active one (`apps.rs`). `None` when it did not say in
/// time.
pub fn has_the_keyboard(pid: i32) -> Option<bool> {
    imp::has_the_keyboard(pid)
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use objc2_core_foundation::{CGPoint, CGRect};

    /// Nothing tells of a box to type in on another system.
    pub fn reading_spot(_: i32, _: CGRect) -> Option<CGPoint> {
        None
    }

    /// Nor of whether an app has the keyboard.
    pub fn has_the_keyboard(_: i32) -> Option<bool> {
        None
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::cell::Cell;
    use std::ffi::c_void;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use objc2_core_foundation::{CFBoolean, CFRetained, CFString, CGPoint, CGRect, CGSize};

    use super::{directly_above, larger, point_of, reaches_down, Layout};

    /// How long each look for the box, and each look around it, may take
    /// before going on without: a turn of the knob is waiting.
    const LOOK: Duration = Duration::from_millis(40);
    /// How long the box is asked of itself again, when what it said is kept
    /// and only made sure of: a few questions, and an answer comes in a
    /// couple of milliseconds — unless the app is busy, and then it is not
    /// made sure of.
    const MADE_SURE_OF_WITHIN: Duration = Duration::from_millis(15);
    /// What was asked of the app in front is kept this long while its window
    /// neither moves nor changes size: a composer grows as text is typed in
    /// it, and an app that had nothing to say may have opened up since.
    const KEPT_FOR: Duration = Duration::from_millis(400);
    /// How long it is kept once the box did not say in time when asked of
    /// again. An app is slow to say just after it was scrolled — measured on
    /// ZCode: half a millisecond a question when idle, ten to twenty times
    /// that while it scrolls — and asked again at once, it would not say
    /// either.
    const KEPT_LONGER_ONCE_IT_DID_NOT_SAY: Duration = Duration::from_millis(1000);
    /// How many times in a row the box may not say in time before the window
    /// is looked through again for it.
    const NOT_SAYING_BEFORE_A_LOOK: usize = 5;
    /// How many elements are walked through at most, so a window holding a
    /// whole book does not hold up the knob.
    const WALK_AT_MOST: usize = 2500;
    /// How far up from the box its family is asked what sits beside each of them.
    const CLIMB: usize = 24;
    /// How long the app in front has to answer any one question. An app busy
    /// writing an answer may be slow to say; the knob is not going to wait.
    const ANSWER_WITHIN: f32 = 0.1;
    /// What a window that tells of no more than this tells of: next to
    /// nothing. A web view that has not been switched on tells of a handful of
    /// bare groups and no box to type in (measured on Codex: eleven).
    const NEXT_TO_NOTHING: usize = 60;
    /// How far a window's place may be from the one the window server gave, for it to be the same window.
    const THE_SAME_WITHIN: f64 = 2.0;
    /// Where a conversation keeps its box to type in: up the middle from the
    /// lower edge of the window, these distances down the list until one
    /// lands in it. A composer has a row of buttons under its text, and grows
    /// as the text does.
    const UP_FROM_THE_BOTTOM: [f64; 6] = [64.0, 100.0, 28.0, 150.0, 210.0, 280.0];
    /// What the Accessibility API calls what is looked for.
    const BOXES_TO_TYPE_IN: [&str; 3] = ["AXTextArea", "AXTextField", "AXComboBox"];
    /// What it calls what holds many things of a kind, none of them the box
    /// to type in: a list is not gone into.
    const LISTS: [&str; 7] = ["AXList", "AXOutline", "AXTable", "AXTree", "AXGrid", "AXMenu", "AXBrowser"];

    /// `AXError`, of a question answered.
    const ANSWERED: i32 = 0;
    /// `AXValueType`: what an `AXValue` holds.
    const A_POINT: i32 = 1;
    const A_SIZE: i32 = 2;

    // The Accessibility API (HIServices/AXUIElement.h): to ask the app in front what its window holds.
    // The names it goes by are not linkable on a current SDK, so they are made as strings (`Names`): it goes by what they say.
    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXUIElementCreateApplication(pid: i32) -> *mut c_void;
        /// (`element`, `attribute`: an `AXUIElementRef` and a `CFStringRef`; the answer is any CF object.)
        fn AXUIElementCopyAttributeValue(element: *const c_void, attribute: *const c_void, value: *mut *mut c_void) -> i32;
        /// (`element`: the app's, or any of its elements'; the answer an `AXUIElementRef` of what is shown at the point.)
        fn AXUIElementCopyElementAtPosition(element: *const c_void, x: f32, y: f32, found: *mut *mut c_void) -> i32;
        fn AXUIElementSetAttributeValue(element: *const c_void, attribute: *const c_void, value: *const c_void) -> i32;
        fn AXUIElementSetMessagingTimeout(element: *const c_void, timeout: f32) -> i32;
        /// (`value`: an `AXValueRef`.)
        fn AXValueGetValue(value: *const c_void, the_type: i32, value: *mut c_void) -> bool;
        fn AXUIElementGetTypeID() -> usize;
        fn AXValueGetTypeID() -> usize;
        fn CFGetTypeID(value: *const c_void) -> usize;
        fn CFArrayGetTypeID() -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFArrayGetCount(array: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(array: *const c_void, index: isize) -> *const c_void;
        fn CFEqual(a: *const c_void, b: *const c_void) -> bool;
        fn CFRetain(value: *const c_void) -> *const c_void;
        fn CFRelease(value: *const c_void);
    }

    /// A Core Foundation object Alan holds, let go when dropped; a copy of it holds on to one more.
    struct Cf(*const c_void);

    // SAFETY: an Accessibility element may be asked from any thread — the API is thread-safe — and the other objects held are only read.
    unsafe impl Send for Cf {}

    impl Cf {
        fn retained(pointer: *const c_void) -> Option<Cf> {
            (!pointer.is_null()).then(|| Cf(unsafe { CFRetain(pointer) }))
        }

        /// What sort of CF object it is.
        fn kind(&self) -> usize {
            unsafe { CFGetTypeID(self.0) }
        }

        /// What it says, when it is a string: a role, usually.
        fn text(&self) -> Option<String> {
            // SAFETY: it is a CF string, as its kind was just told, and it is only read.
            (self.kind() == string_kind()).then(|| unsafe { &*self.0.cast::<CFString>() }.to_string())
        }

        fn same_as(&self, other: &Cf) -> bool {
            unsafe { CFEqual(self.0, other.0) }
        }
    }

    impl Clone for Cf {
        fn clone(&self) -> Self {
            Cf(unsafe { CFRetain(self.0) })
        }
    }

    impl Drop for Cf {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) }
        }
    }

    /// The names the API goes by.
    struct Names {
        children: CFRetained<CFString>,
        parent: CFRetained<CFString>,
        role: CFRetained<CFString>,
        position: CFRetained<CFString>,
        size: CFRetained<CFString>,
        windows: CFRetained<CFString>,
        focused_window: CFRetained<CFString>,
        focused: CFRetained<CFString>,
    }

    fn names() -> Names {
        Names {
            children: CFString::from_str("AXChildren"),
            parent: CFString::from_str("AXParent"),
            role: CFString::from_str("AXRole"),
            position: CFString::from_str("AXPosition"),
            size: CFString::from_str("AXSize"),
            windows: CFString::from_str("AXWindows"),
            focused_window: CFString::from_str("AXFocusedWindow"),
            focused: CFString::from_str("AXFocusedUIElement"),
        }
    }

    /// What sort of CF object a list is, a string is, an element is, an `AXValue` is.
    // SAFETY: each only tells a number the framework keeps; nothing is dereferenced.
    fn array_kind() -> usize {
        unsafe { CFArrayGetTypeID() }
    }
    // SAFETY: as above.
    fn string_kind() -> usize {
        unsafe { CFStringGetTypeID() }
    }
    // SAFETY: as above.
    fn element_kind() -> usize {
        unsafe { AXUIElementGetTypeID() }
    }
    // SAFETY: as above.
    fn value_kind() -> usize {
        unsafe { AXValueGetTypeID() }
    }

    /// Whether a place is to type text in.
    fn is_a_box_to_type_in(role: &str) -> bool {
        BOXES_TO_TYPE_IN.contains(&role)
    }

    /// Whether a role is that of a list of things.
    fn is_a_list(role: &str) -> bool {
        LISTS.contains(&role)
    }

    /// What an app said, kept to go by without asking again until something may have changed.
    struct Kept {
        pid: i32,
        window: CGRect,
        /// `None` while the app told of no box.
        at: Option<CGPoint>,
        /// Whether where to read was told of as the body above the box, rather
        /// than made up from the box alone.
        body: bool,
        /// How many times in a row the box, asked of again, did not say in time.
        did_not_say: usize,
        asked: Instant,
        /// The box it told of, to be asked of itself next time rather than looked for.
        text_box: Option<(Cf, CGRect)>,
    }

    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

    /// The apps already asked to show what a web view in them holds; each is asked once.
    static ASKED: Mutex<Vec<i32>> = Mutex::new(Vec::new());

    /// Where to read in the window of the app `pid`; `None` when the app told
    /// of no box to type in, and the window's own middle is to be gone by.
    pub fn reading_spot(pid: i32, window: CGRect) -> Option<CGPoint> {
        let mut kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut before = kept.as_mut().filter(|kept| kept.pid == pid && kept.window == window);
        if let Some(kept) = before.as_mut() {
            let kept_for = if kept.did_not_say == 0 { KEPT_FOR } else { KEPT_LONGER_ONCE_IT_DID_NOT_SAY };
            if kept.asked.elapsed() < kept_for {
                return kept.at;
            }
            // The box it told of last time, asked of itself again: a few questions, not a look through the window.
            if let Some((text_box, _)) = kept.text_box.as_ref() {
                match Asking::within(MADE_SURE_OF_WITHIN).around(text_box, window) {
                    // It said, and as well as before: with the body above the box, had it told of one.
                    Some(layout) if !kept.body || layout.above.is_some() => {
                        let at = point_of(&layout, window);
                        kept.at = Some(at);
                        kept.body = layout.above.is_some();
                        kept.did_not_say = 0;
                        kept.asked = Instant::now();
                        return Some(at);
                    }
                    // It did not say in time — busy, most likely, with the scrolling it was just sent — or ran out of time before it came to what is above the box. What it said before is gone by for a while: a hurried look through the whole window comes to a lesser box, a search field in a sidebar, and keeps to that.
                    _ => {
                        kept.did_not_say += 1;
                        kept.asked = Instant::now();
                        if kept.did_not_say < NOT_SAYING_BEFORE_A_LOOK && kept.at.is_some() {
                            return kept.at;
                        }
                    }
                }
            }
        }
        let (layout, text_box) = open(pid).map_or((None, None), |(asking, app)| asking.find(&app, window, pid));
        let said = layout.as_ref().map(|layout| (point_of(layout, window), layout.above.is_some()));
        // A look that came to less than what is gone by — the box but not what is above it, for the app was busy — throws nothing away.
        let (at, body) = match (said, before.as_deref()) {
            (Some((at, true)), _) => (Some(at), true),
            (Some((at, false)), None) => (Some(at), false),
            (_, Some(kept)) if kept.body && kept.at.is_some() => (kept.at, true),
            (Some((at, false)), _) => (Some(at), false),
            (None, Some(kept)) => (kept.at, kept.body),
            (None, None) => (None, false),
        };
        let text_box = text_box.or_else(|| before.as_deref().and_then(|kept| kept.text_box.clone()));
        let did_not_say = before.map_or(0, |kept| if body { 0 } else { kept.did_not_say + 1 });
        *kept = Some(Kept { pid, window, at, body, did_not_say, asked: Instant::now(), text_box });
        at
    }

    /// Whether the app `pid` has the keyboard, asked of the app itself: what
    /// has the keyboard focus is in it or it is not, and an app it is not in
    /// says so.
    pub fn has_the_keyboard(pid: i32) -> Option<bool> {
        let (asking, app) = open(pid)?;
        Some(asking.ask(&app, &names().focused).is_some())
    }

    /// What asking one app came to, to be looked at by hand.
    #[cfg(test)]
    pub struct Report {
        pub window: CGRect,
        pub layout: Option<Layout>,
        pub took: Duration,
        pub questions: usize,
    }

    /// For a look at one app by itself: what it says of its largest window on
    /// screen, and what asking took. `None` when there is no window.
    #[cfg(test)]
    pub fn look_at(pid: i32) -> Option<Report> {
        let started = Instant::now();
        let (asking, app) = open(pid)?;
        let (_, window) = asking.windows(&app)?.into_iter().max_by_key(|(_, frame)| (frame.size.width * frame.size.height) as i64)?;
        let asking = Asking::start();
        let (layout, _) = asking.find(&app, window, pid);
        Some(Report { window, layout, took: started.elapsed(), questions: asking.questions.get() })
    }

    /// The app `pid` as the Accessibility API shows it, ready to be asked —
    /// never Alan itself. Asked from here, on a thread of its own, a question
    /// to Alan is answered on that same thread, and what Alan's window holds
    /// is a web view, which is to be asked from the main thread only: asked
    /// from another, it makes the app quit on the spot.
    fn open(pid: i32) -> Option<(Asking, Cf)> {
        if pid == std::process::id() as i32 {
            return None;
        }
        // SAFETY: any process id is taken, and a null answer means no app.
        let app = Cf(unsafe { AXUIElementCreateApplication(pid) });
        if app.0.is_null() {
            return None;
        }
        // SAFETY: the timeout is this thread's own, for the questions that follow.
        unsafe { AXUIElementSetMessagingTimeout(app.0, ANSWER_WITHIN) };
        Some((Asking::start(), app))
    }

    /// Asks a web view's app to show what the web view holds. It is what
    /// assistive technology does; the app opens up over the next few seconds,
    /// and stays open for as long as it runs.
    fn switch_on(app: &Cf, pid: i32) {
        let mut asked = ASKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if asked.contains(&pid) {
            return;
        }
        asked.push(pid);
        let (enhanced, yes) = (CFString::from_str("AXEnhancedUserInterface"), CFBoolean::new(true));
        // SAFETY: the name and the value are CF objects made a line ago. A Chromium web view answers "not implemented" and does it all the same (measured).
        unsafe {
            AXUIElementSetAttributeValue(
                app.0,
                CFRetained::as_ptr(&enhanced).cast::<c_void>().as_ptr(),
                std::ptr::from_ref(yes).cast::<c_void>(),
            )
        };
        log::info!("scrolling: asked the app in front (process {pid}) to show what its window holds");
    }

    /// Whether a frame is something shown in the window, with room to type
    /// in. What is scrolled out of sight is told of with no height.
    fn on_screen(frame: CGRect, window: CGRect) -> bool {
        frame.size.height >= 12.0
            && frame.size.width >= 40.0
            && frame.min().x >= window.min().x - 1.0
            && frame.max().x <= window.max().x + 1.0
            && frame.min().y >= window.min().y - 1.0
            && frame.max().y <= window.max().y + 1.0
    }

    /// Whether two places are the same one, as far as a window's bounds are told twice.
    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() <= THE_SAME_WITHIN
    }

    /// One look through one app, for as long as `LOOK` allows.
    struct Asking {
        names: Names,
        until: Instant,
        questions: Cell<usize>,
    }

    /// What a look through a window came up with.
    struct Looked {
        /// The box to type in, and its place.
        text_box: Option<(Cf, CGRect)>,
        /// How many elements the window told of, when it was walked through.
        seen: usize,
    }

    impl Asking {
        fn start() -> Asking {
            Asking::within(LOOK)
        }

        /// An asking that goes on no longer than `budget`.
        fn within(budget: Duration) -> Asking {
            Asking { names: names(), until: Instant::now() + budget, questions: Cell::new(0) }
        }

        fn out_of_time(&self) -> bool {
            Instant::now() >= self.until
        }

        /// What the element says of `attribute`, when it says anything.
        fn ask(&self, element: &Cf, attribute: &CFRetained<CFString>) -> Option<Cf> {
            self.questions.set(self.questions.get() + 1);
            let mut value: *mut c_void = std::ptr::null_mut();
            // SAFETY: `attribute` is a CF string and `value` a place for the answer; the answer, when there is one, is Alan's to let go of.
            let error = unsafe { AXUIElementCopyAttributeValue(element.0, CFRetained::as_ptr(attribute).cast::<c_void>().as_ptr(), &mut value) };
            (error == ANSWERED && !value.is_null()).then(|| Cf(value))
        }

        /// The role of the element, when it says.
        fn role(&self, element: &Cf) -> Option<String> {
            self.ask(element, &self.names.role).and_then(|role| role.text())
        }

        /// The app's windows, each with its place.
        fn windows(&self, app: &Cf) -> Option<Vec<(Cf, CGRect)>> {
            let list = self.ask(app, &self.names.windows)?;
            let windows: Vec<(Cf, CGRect)> =
                self.elements_in(&list).into_iter().map(|element| self.frame(&element).map(|frame| (element, frame))).flatten().collect();
            (!windows.is_empty()).then_some(windows)
        }

        /// The app's window that is at `window` — the window server's, asked
        /// of the app; else the one that has the focus; else the first.
        fn window_of(&self, app: &Cf, window: CGRect) -> Option<Cf> {
            let windows = self.windows(app)?;
            let is_it = |frame: CGRect| {
                near(frame.origin.x, window.origin.x) && near(frame.origin.y, window.origin.y) && near(frame.size.width, window.size.width) && near(frame.size.height, window.size.height)
            };
            windows
                .iter()
                .find(|(_, frame)| is_it(*frame))
                .map(|(element, _)| element.clone())
                .or_else(|| self.ask(app, &self.names.focused_window))
                .or_else(|| windows.first().map(|(element, _)| element.clone()))
        }

        /// What `list` holds, each held on to.
        fn elements_in(&self, list: &Cf) -> Vec<Cf> {
            if list.kind() != array_kind() {
                return Vec::new();
            }
            let mut elements = Vec::new();
            // SAFETY: the list is a CF array, as its kind was just told.
            let count = unsafe { CFArrayGetCount(list.0) };
            for at in 0..count {
                // SAFETY: `at` is within the list; what is got is asked its kind at once, and held on to before the list can go.
                let pointer = unsafe { CFArrayGetValueAtIndex(list.0, at) };
                if !pointer.is_null() && unsafe { CFGetTypeID(pointer) } == element_kind() {
                    elements.extend(Cf::retained(pointer));
                }
            }
            elements
        }

        /// Where the element is on the whole desktop, as the window server measures too.
        fn frame(&self, element: &Cf) -> Option<CGRect> {
            let origin = self.ask(element, &self.names.position)?;
            let size = self.ask(element, &self.names.size)?;
            if origin.kind() != value_kind() || size.kind() != value_kind() {
                return None;
            }
            let mut point = CGPoint::new(0.0, 0.0);
            let mut dimensions = CGSize::new(0.0, 0.0);
            // SAFETY: each value is an `AXValue`, as its kind was just told, of the type its attribute says; each is read into a place of that type.
            let read = unsafe {
                AXValueGetValue(origin.0, A_POINT, &mut point as *mut CGPoint as *mut c_void)
                    && AXValueGetValue(size.0, A_SIZE, &mut dimensions as *mut CGSize as *mut c_void)
            };
            read.then(|| CGRect::new(point, dimensions))
        }

        fn children(&self, element: &Cf) -> Vec<Cf> {
            self.ask(element, &self.names.children).map_or_else(Vec::new, |list| self.elements_in(&list))
        }

        /// The box to type in, and what is around it; or — with no box —
        /// whether the app was asked to show what it holds.
        fn find(&self, app: &Cf, window: CGRect, pid: i32) -> (Option<Layout>, Option<(Cf, CGRect)>) {
            let looked = self.look(app, window);
            let Some(text_box) = looked.text_box else {
                // A window that tells of next to nothing has a web view in it that shows nothing until assistive technology asks.
                if looked.seen <= NEXT_TO_NOTHING {
                    switch_on(app, pid);
                }
                return (None, None);
            };
            // A look of its own, so that finding the box took nothing from looking around it.
            (Asking::start().around(&text_box.0, window), Some(text_box))
        }

        /// The box to type in of the window — the one being typed in, if it is
        /// one down where a conversation keeps it (a search field in a sidebar
        /// has the keyboard as well, and is not what is read above); else one
        /// up the middle from the lower edge of the window; else the one
        /// lowest in the window — and, from the walk, how much the window
        /// told of.
        fn look(&self, app: &Cf, window: CGRect) -> Looked {
            if let Some(focused) = self.ask(app, &self.names.focused) {
                if self.role(&focused).is_some_and(|role| is_a_box_to_type_in(&role)) {
                    if let Some(frame) = self.frame(&focused).filter(|frame| on_screen(*frame, window) && reaches_down(*frame, window)) {
                        return Looked { text_box: Some((focused, frame)), seen: 0 };
                    }
                }
            }
            let (x, bottom) = (window.mid().x, window.max().y);
            for up in UP_FROM_THE_BOTTOM {
                let y = bottom - up;
                if y < window.min().y {
                    break;
                }
                if let Some(found) = self.shown_at(app, x as f32, y as f32, window) {
                    return Looked { text_box: Some(found), seen: 0 };
                }
            }
            self.window_of(app, window).map_or(Looked { text_box: None, seen: 0 }, |root| self.walk(&root, window))
        }

        /// The box to type in shown at a point, or that the thing shown there
        /// is in: what is there, and up from it a way.
        fn shown_at(&self, app: &Cf, x: f32, y: f32, window: CGRect) -> Option<(Cf, CGRect)> {
            let mut shown: *mut c_void = std::ptr::null_mut();
            // SAFETY: any point is asked of, and `shown` is a place for what is there; it is Alan's to let go of.
            let error = unsafe { AXUIElementCopyElementAtPosition(app.0, x, y, &mut shown) };
            if error != ANSWERED || shown.is_null() {
                return None;
            }
            let mut current = Cf(shown);
            for _ in 0..8 {
                if self.role(&current).is_some_and(|role| is_a_box_to_type_in(&role)) {
                    return self.frame(&current).filter(|frame| on_screen(*frame, window)).map(|frame| (current, frame));
                }
                current = self.ask(&current, &self.names.parent)?;
            }
            None
        }

        /// A walk through what the window holds, for when the box is nowhere
        /// it was looked for first: the box to type in that is lowest on the
        /// screen — in a conversation, the one in hand — and its place; and
        /// how much the window told of. It is walked depth first, into
        /// whatever reaches lowest and lies nearest the middle of the window
        /// before the rest, and no further than the first box: a composer is
        /// the lowest thing in the column it is in. What does not reach down
        /// into the lower part of the window ([`reaches_down`]) is not gone
        /// into, nor is a list — a sidebar's sessions, a conversation's
        /// messages — so a window that holds a great deal is walked through
        /// in a moment.
        fn walk(&self, root: &Cf, window: CGRect) -> Looked {
            let mut walked = Looked { text_box: None, seen: 0 };
            // A stack: what was put on last is gone into first.
            let mut stack = vec![root.clone()];
            while let Some(next) = stack.pop() {
                walked.seen += 1;
                // What tells of no place is gone into all the same: a web view that has not been switched on tells of bare groups, some of them without one.
                let frame = self.frame(&next);
                if frame.is_some_and(|frame| !reaches_down(frame, window)) {
                    continue;
                }
                let role = self.role(&next);
                if role.as_deref().is_some_and(is_a_box_to_type_in) {
                    if let Some(frame) = frame.filter(|frame| on_screen(*frame, window)) {
                        walked.text_box = Some((next, frame));
                        break;
                    }
                }
                if role.as_deref().is_some_and(is_a_list) || walked.seen >= WALK_AT_MOST || self.out_of_time() {
                    continue;
                }
                let children = self.children(&next);
                if self.out_of_time() {
                    break;
                }
                stack.extend(self.lowest_first(children, window));
            }
            walked
        }

        /// The elements with the one to go into first last: whichever reaches
        /// lowest in the window, and of equally low ones the one nearest the
        /// middle of the window. What tells of no place goes last.
        fn lowest_first(&self, elements: Vec<Cf>, window: CGRect) -> Vec<Cf> {
            let mut ordered: Vec<(f64, f64, Cf)> = elements
                .into_iter()
                .map(|element| {
                    let key = match self.frame(&element) {
                        Some(frame) => (-frame.max().y, (frame.mid().x - window.mid().x).abs()),
                        None => (f64::INFINITY, f64::INFINITY),
                    };
                    (key.0, key.1, element)
                })
                .collect();
            ordered.sort_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap_or(std::cmp::Ordering::Equal));
            ordered.into_iter().map(|(_, _, element)| element).collect()
        }

        /// What is around the box, asked of the box itself: `None` when it is
        /// no longer a box on screen. From the box on up, the first frame that
        /// is more than the text's place is the box as drawn; and at each step
        /// up, what sits under the same parent, ending where this one begins,
        /// is what is above it. The first such, from the bottom up, is the body.
        fn around(&self, text_box: &Cf, window: CGRect) -> Option<Layout> {
            if !self.role(text_box).is_some_and(|role| is_a_box_to_type_in(&role)) {
                return None;
            }
            let input = self.frame(text_box).filter(|frame| on_screen(*frame, window))?;
            let mut layout = Layout { input, around: input, above: None };
            let mut current = text_box.clone();
            for _ in 0..CLIMB {
                let frame = self.frame(&current)?;
                let parent = self.ask(&current, &self.names.parent)?;
                if layout.above.is_none() {
                    for sibling in self.children(&parent) {
                        if sibling.same_as(&current) {
                            continue;
                        }
                        if let Some(beside) = self.frame(&sibling).filter(|beside| directly_above(input, frame, *beside)) {
                            // Of several, the one that takes in the most.
                            if layout.above.is_none_or(|kept| beside.size.width * beside.size.height > kept.size.width * kept.size.height) {
                                layout.above = Some(beside);
                            }
                        }
                    }
                }
                if layout.around == input && larger(frame, input) {
                    layout.around = frame;
                }
                if frame == window || self.out_of_time() {
                    break;
                }
                current = parent;
            }
            Some(layout)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use objc2_core_foundation::CGSize;

    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> CGRect {
        CGRect::new(CGPoint::new(x, y), CGSize::new(width, height))
    }

    /// Codex as it was measured: a conversation over a composer, in a window
    /// 1021 by 1389 at (−2186, −1149). The text's place is the upper part of
    /// the composer, which has a row of buttons under it.
    const WINDOW: CGRect = CGRect::new(CGPoint::new(-2186.0, -1149.0), CGSize::new(1021.0, 1389.0));
    const INPUT: CGRect = CGRect::new(CGPoint::new(-2032.0, 140.0), CGSize::new(713.0, 40.0));
    const COMPOSER: CGRect = CGRect::new(CGPoint::new(-2060.0, 126.0), CGSize::new(769.0, 98.0));
    const CONVERSATION: CGRect = CGRect::new(CGPoint::new(-2060.0, -1129.0), CGSize::new(769.0, 1255.0));

    fn codex() -> Layout {
        Layout { input: INPUT, around: COMPOSER, above: Some(CONVERSATION) }
    }

    #[test]
    fn the_point_is_in_the_margin_of_what_is_above_the_box() {
        // Twelve points in from the column's left edge and twenty up from its lower end.
        let at = point_of(&codex(), WINDOW);
        assert_eq!(at, CGPoint::new(-2048.0, 106.0));
        // The messages start sixteen points in, so the point is over the margin alone — and it is above the composer, not in it.
        assert!(at.x < -2044.0 && at.y < COMPOSER.min().y);
    }

    #[test]
    fn a_narrow_or_short_column_gets_a_smaller_margin() {
        let column = Layout { input: rect(0.0, 150.0, 40.0, 20.0), around: rect(0.0, 150.0, 60.0, 30.0), above: Some(rect(0.0, 0.0, 60.0, 40.0)) };
        // An eighth of 60 is 7.5, and a quarter of 40 is 10.
        assert_eq!(point_of(&column, rect(0.0, 0.0, 60.0, 200.0)), CGPoint::new(7.5, 30.0));
    }

    #[test]
    fn a_column_told_of_as_reaching_behind_the_box_is_read_only_down_to_the_box() {
        // Codex while its composer grew to hold a message on its way (measured, the window's left edge at zero): the column was told of as reaching a hundred points behind the box.
        let behind = Layout { input: rect(28.0, 144.0, 713.0, 40.0), around: rect(0.0, 97.0, 769.0, 131.0), above: Some(rect(0.0, -1125.0, 769.0, 1322.0)) };
        let at = point_of(&behind, rect(0.0, -1145.0, 1021.0, 1389.0));
        assert_eq!(at, CGPoint::new(12.0, 77.0));
        assert!(at.y < behind.around.min().y, "not over the box");
    }

    #[test]
    fn what_is_directly_above_is_told_from_what_is_beside_or_far_or_flat() {
        assert!(directly_above(INPUT, COMPOSER, CONVERSATION));
        // A gap of sixteen above the box is still directly above; seventeen is not.
        assert!(directly_above(INPUT, COMPOSER, rect(-2060.0, -1145.0, 769.0, 1255.0)));
        assert!(!directly_above(INPUT, COMPOSER, rect(-2060.0, -1146.0, 769.0, 1255.0)));
        // Going on behind the box is directly above too — the column shown from behind the box drawn over it.
        assert!(directly_above(INPUT, COMPOSER, rect(-2060.0, -1127.0, 769.0, 1255.0)));
        assert!(directly_above(INPUT, COMPOSER, rect(-2060.0, -1126.0, 769.0, 1255.0)));
        assert!(directly_above(INPUT, COMPOSER, rect(-2060.0, -900.0, 769.0, 1255.0)));
        // Not another column: one at the side does not take in the middle of the text's place.
        assert!(!directly_above(INPUT, COMPOSER, rect(-2186.0, -1129.0, 120.0, 1255.0)));
        assert!(!directly_above(INPUT, COMPOSER, rect(-1280.0, -1129.0, 90.0, 1255.0)));
        // Not what is flat: nothing shown, or a line.
        assert!(!directly_above(INPUT, COMPOSER, rect(-2175.0, 126.0, 999.0, 0.0)));
        assert!(!directly_above(INPUT, COMPOSER, rect(-2060.0, 122.0, 769.0, 4.0)));
    }

    /// A title bar over the content is not what is read above the box in it,
    /// however directly it sits above the content: it does not rise above it.
    #[test]
    fn a_title_bar_is_not_what_is_above_the_box() {
        let content = rect(-2186.0, -1103.0, 1021.0, 1278.0);
        assert!(!directly_above(INPUT, content, rect(-2186.0, -1149.0, 1021.0, 46.0)));
        // What does rise above the content, ending where it begins, is.
        assert!(directly_above(INPUT, content, rect(-2186.0, -2400.0, 1021.0, 1297.0)));
    }

    #[test]
    fn with_nothing_known_to_be_above_the_point_is_clear_above_the_box() {
        let layout = Layout { input: INPUT, around: COMPOSER, above: None };
        // Forty points above the composer as drawn: into the conversation, which ends there.
        let at = point_of(&layout, WINDOW);
        assert_eq!((at.x, at.y), (-1675.5, 86.0));
        assert!(at.y < CONVERSATION.max().y);
    }

    #[test]
    fn the_first_frame_around_the_text_that_is_more_than_it_is_the_box() {
        assert!(!larger(INPUT, INPUT));
        // A wrapper the breadth of a border is not the box.
        assert!(!larger(rect(-2033.0, 139.0, 715.0, 42.0), INPUT));
        assert!(larger(COMPOSER, INPUT));
        assert!(larger(rect(-2032.0, 100.0, 713.0, 80.0), INPUT));
    }

    #[test]
    fn without_a_box_the_window_s_own_middle_is_gone_by() {
        // Half way across, two fifths down: above the middle, clear of a box to type in at the bottom.
        for (width, height, x, y) in [(1200.0, 800.0, 600.0, 320.0), (1600.0, 1000.0, 800.0, 400.0), (1920.0, 1080.0, 960.0, 432.0), (2560.0, 1440.0, 1280.0, 576.0)] {
            assert_eq!(guess(rect(0.0, 0.0, width, height)), CGPoint::new(x, y));
        }
        assert_eq!(guess(rect(1515.0, -68.0, 1913.0, 990.0)), CGPoint::new(2471.5, 328.0));
    }

    #[test]
    fn a_point_the_layout_put_out_of_the_window_is_brought_back_in() {
        // A column at the window's very edge.
        let column = Layout { input: rect(0.0, 150.0, 200.0, 30.0), around: rect(0.0, 140.0, 200.0, 50.0), above: Some(rect(0.0, 0.0, 200.0, 140.0)) };
        assert_eq!(point_of(&column, rect(0.0, 0.0, 200.0, 200.0)), CGPoint::new(12.0, 120.0));
        // A box right under the title bar, with nothing known to be above it.
        let under_the_title = Layout { input: rect(10.0, 10.0, 100.0, 20.0), around: rect(10.0, 6.0, 100.0, 30.0), above: None };
        assert_eq!(point_of(&under_the_title, rect(0.0, 0.0, 300.0, 300.0)), CGPoint::new(60.0, 2.0));
        // A window too small to be inside of: its middle.
        assert_eq!(inside(rect(0.0, 0.0, 4.0, 4.0), CGPoint::new(50.0, 50.0)), CGPoint::new(2.0, 2.0));
    }

    /// With no box to go by the window's own middle is gone by, the same each time.
    #[test]
    fn with_no_app_to_ask_the_window_s_own_middle_is_gone_by() {
        // No process has that id.
        let front = Front { pid: i32::MAX - 1, bounds: rect(0.0, 0.0, 800.0, 600.0) };
        assert_eq!(body_point(&front), guess(front.bounds));
        assert_eq!(body_point(&Front { bounds: rect(10.0, 0.0, 800.0, 600.0), ..front }), guess(rect(10.0, 0.0, 800.0, 600.0)));
    }

    /// Alan does not ask itself: with its own window in front there is no box
    /// to go by, only the window's middle, and nothing is asked of its web
    /// view from a thread of Alan's own — asked there, it quits.
    #[cfg(target_os = "macos")]
    #[test]
    fn alan_does_not_ask_itself() {
        let mine = std::process::id() as i32;
        let window = rect(100.0, 100.0, 800.0, 600.0);
        assert_eq!(imp::reading_spot(mine, window), None);
        assert_eq!(imp::has_the_keyboard(mine), None);
        assert_eq!(body_point(&Front { pid: mine, bounds: window }), guess(window));
    }

    /// Only what reaches down into the lower part of the window is gone into
    /// when the box to type in is looked for: a conversation keeps it there.
    #[test]
    fn only_what_reaches_down_is_walked_into() {
        let window = rect(0.0, 0.0, 1506.0, 1371.0);
        // The box to type in, the composer around it, and the conversation over it.
        assert!(reaches_down(rect(400.0, 1290.0, 1029.0, 40.0), window));
        assert!(reaches_down(rect(390.0, 1270.0, 1060.0, 100.0), window));
        assert!(reaches_down(rect(390.0, 50.0, 1060.0, 1220.0), window));
        // A search field at the top of a sidebar, and a message halfway up the conversation.
        assert!(!reaches_down(rect(10.0, 10.0, 300.0, 28.0), window));
        assert!(!reaches_down(rect(500.0, 600.0, 800.0, 200.0), window));
        // Nothing shown at all.
        assert!(!reaches_down(rect(400.0, 1300.0, 0.0, 0.0), window));
    }

    /// Asks a real app — the one whose process is in `REAI_LOOK_AT` — where to
    /// read, and says what it answered and what asking took.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn asks_a_real_app_where_to_read() {
        let Some(pid) = std::env::var("REAI_LOOK_AT").ok().and_then(|value| value.parse::<i32>().ok()) else { return };
        let Some(report) = imp::look_at(pid) else { return };
        println!("process {pid}: window {:?}; asking took {:?} in {} questions", report.window, report.took, report.questions);
        println!("layout: {:?}", report.layout);
        let at = report.layout.as_ref().map_or_else(|| guess(report.window), |layout| point_of(layout, report.window));
        println!("point: ({}, {})", at.x, at.y);
        assert_eq!(inside(report.window, at), at, "the point is in the window");
        if let Some(layout) = &report.layout {
            assert!(at.y < layout.input.min().y, "the point is above the box");
        }
        // What a turn of the knob would pay: the first ask, one straight after, and one once what was said has grown old.
        let front = Front { pid, bounds: report.window };
        let (started, first) = (Instant::now(), body_point(&front));
        println!("body_point, first: {:?} → ({}, {})", started.elapsed(), first.x, first.y);
        let (started, again) = (Instant::now(), body_point(&front));
        println!("body_point, kept:  {:?} → ({}, {})", started.elapsed(), again.x, again.y);
        std::thread::sleep(Duration::from_millis(500));
        let (started, afresh) = (Instant::now(), body_point(&front));
        println!("body_point, anew:  {:?} → ({}, {})", started.elapsed(), afresh.x, afresh.y);
        assert_eq!((again, afresh), (first, first));
    }
}
