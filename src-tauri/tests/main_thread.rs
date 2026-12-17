//! The switch of input source has to run on the main thread. Called anywhere
//! else, macOS stops the app (`dispatch_assert_queue`) — which is what killed
//! Alan each time the keyboard's `fn` key was tapped.
//!
//! The unit tests cannot show that the switch gets there: a test harness keeps
//! the main thread waiting, so it never runs the main queue, and work handed to
//! it is waited for in vain. This file brings its own `main` instead, which
//! keeps the main thread on its run loop the way the app's event loop does,
//! while a worker asks for the switch the way the keyboard runner does.
//!
//! It changes this Mac's input source for a moment and puts it back, so
//! `cargo test` leaves it out. Run it by hand:
//! `cargo test --test main_thread -- --ignored`.

use std::ffi::{c_int, c_void};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use reai_board_alan_lib::next_input_source;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
        static kCFRunLoopDefaultMode: *const c_void;
        fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source_handled: bool) -> c_int;
        fn CFEqual(a: *const c_void, b: *const c_void) -> bool;
        fn CFRelease(cf: *const c_void);
}

// The input sources of this Mac (Carbon, TextInputSources.h), as `executor` asks about them.
#[link(name = "Carbon", kind = "framework")]
extern "C" {
        fn TISCopyCurrentKeyboardInputSource() -> *mut c_void;
        fn TISSelectInputSource(source: *mut c_void) -> i32;
}

/// What the switch answers on a Mac with a single input source: nothing to go to.
const ONE_INPUT_SOURCE: &str = "这台 Mac 只启用了一个输入法，没有可切换的";

fn main() {
    if !std::env::args().any(|arg| arg == "--ignored") {
        println!("ignored: it changes this Mac's input source for a moment. Run it by hand: cargo test --test main_thread -- --ignored");
        return;
    }

    // SAFETY: asked on the main thread, where input sources may be asked about.
    let before = unsafe { TISCopyCurrentKeyboardInputSource() };
    assert!(!before.is_null(), "macOS did not say which input source is current");

    // The app's shape: a multi-thread runtime whose blocking workers do the asking.
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("the tokio runtime");
    let (give, take) = mpsc::channel();
    runtime.spawn(async move {
        // As the keyboard runner does when the `fn` key is let go: asked for from a blocking thread.
        let switched = tokio::task::spawn_blocking(next_input_source).await;
        let _ = give.send(switched.unwrap_or_else(|panic| Err(panic.to_string())));
    });

    // ...while the main thread stays on its run loop, as the app's event loop keeps it.
    let switched = on_the_run_loop(Duration::from_secs(10), || take.try_recv().ok())
        .expect("the switch never came back: the main thread never took it");
    if switched.as_ref().err().is_some_and(|error| error.contains(ONE_INPUT_SOURCE)) {
        println!("skipped: {}", switched.unwrap_err());
        // SAFETY: Alan's last use of it.
        unsafe { CFRelease(before) };
        return;
    }
    switched.expect("the switch did not work");

    // SAFETY: `before` is alive until the end, and `current_is` lets go of what it reads.
    unsafe {
        let changed = wait_until(Duration::from_secs(5), || current_is(|now| !CFEqual(now, before)));
        assert!(changed, "the input source is still the one it was");

        // Back to how it was.
        assert_eq!(TISSelectInputSource(before), 0, "could not put the input source back");
        let restored = wait_until(Duration::from_secs(5), || current_is(|now| CFEqual(now, before)));
        assert!(restored, "the input source did not come back");
        CFRelease(before);
    }
    println!("ok: the switch ran on the main thread; the input source changed and came back");
}

/// Keeps the main thread on its run loop until `so` holds — `false` if it has
/// not within `limit`.
fn wait_until(limit: Duration, mut so: impl FnMut() -> bool) -> bool {
    on_the_run_loop(limit, || so().then_some(())).is_some()
}

/// Keeps the main thread on its run loop, in short passes, until `ready` has
/// something — `None` if it never has within `limit`.
fn on_the_run_loop<T>(limit: Duration, mut ready: impl FnMut() -> Option<T>) -> Option<T> {
    let started = Instant::now();
    loop {
        if let Some(answer) = ready() {
            return Some(answer);
        }
        if started.elapsed() >= limit {
            return None;
        }
        // SAFETY: the default mode, for a moment.
        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.02, false) };
    }
}

/// Whether the current input source is one `is` says.
///
/// # Safety
/// Called on the main thread, where input sources may be asked about.
unsafe fn current_is(is: impl FnOnce(*mut c_void) -> bool) -> bool {
    let now = TISCopyCurrentKeyboardInputSource();
    let answer = is(now);
    if !now.is_null() {
        CFRelease(now);
    }
    answer
}
