//! Runs [`engine::Engine`] for real: presses on this Mac what it decides, and
//! tells the window what went out.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};
use tokio::runtime::Handle;

use crate::engine::{Input, Step};
use crate::dial::Mode;
use crate::edge_profile::{self, Profiles};
use crate::events::BridgeEvent;
use crate::executor;
use crate::rules::{Action, FN, Rules};

/// Where the window keeps the rules; the same file [`crate::BoardService`]
/// reads them from.
const RULES_FILE: &str = "chords.json";

/// What goes out for the board key that is the Mac's `fn` key.
const FN_KEY: Action = Action::Shortcut { mods: FN, usage: 0 };

/// How long that key may be down and still count as a tap, which is what
/// changes the input source. Held longer it is a hold — an input method that
/// speaks while `fn` is held has taken it — and changes nothing else.
const FN_TAP: Duration = Duration::from_millis(300);

pub struct Runner {
    app: AppHandle,
    runtime: Handle,
    engine: Mutex<Profiles>,
    /// One input dealt with at a time, so what the engine asks for goes out
    /// in the order it asks.
    stepping: Mutex<()>,
    /// When the `fn` key went down; `None` while it is up.
    fn_since: Mutex<Option<Instant>>,
}

impl Runner {
    pub fn new(app: AppHandle, runtime: Handle) -> Arc<Self> {
        let runner = Arc::new(Self {
            app,
            runtime,
            engine: Mutex::new(Profiles::default()),
            stepping: Mutex::new(()),
            fn_since: Mutex::new(None),
        });
        runner.reload();
        // Monitor while idle for the menu bar. Key events recheck synchronously.
        let weak = Arc::downgrade(&runner);
        runner.runtime.spawn(async move {
            while let Some(runner) = weak.upgrade() {
                runner.refresh_profile();
                drop(runner);
                tokio::time::sleep(Duration::from_millis(350)).await;
            }
        });
        runner
    }

    pub fn reload(&self) {
        match self.rules_path().and_then(|path| std::fs::read_to_string(path).ok()) {
            Some(text) => self.set_rules_text(&text),
            None => {
                self.set_rules(Rules::default());
                log::info!("no rules saved yet");
            }
        }
    }

    fn rules_path(&self) -> Option<PathBuf> {
        self.app.path().app_config_dir().ok().map(|dir| dir.join(RULES_FILE))
    }

    /// The rules as the window wrote them. Anything in there that cannot work
    /// is left out, so a bad file never presses the wrong keys.
    pub fn set_rules_text(&self, text: &str) {
        match Rules::parse(text) {
            Ok(rules) => self.set_rules(rules),
            Err(error) => {
                // Keep whatever was there before rather than acting on half a file.
                log::error!("rules not usable, the ones before stay: {error}");
            }
        }
    }

    pub fn set_rules(&self, rules: Rules) {
        let (chords, keys) = (rules.chords.len(), rules.keys.len());
        let _guard = self.stepping.lock().unwrap_or_else(|e| e.into_inner());
        let steps = self.engine.lock().unwrap().set_rules(rules);
        self.run(steps);
        log::info!("rules in use: {chords} chords, {keys} keys pressed by the app");
    }

    fn refresh_profile(&self) {
        let Ok(_guard) = self.stepping.try_lock() else { return };
        self.sync_profile();
    }

    fn sync_profile(&self) {
        let active = edge_profile::frontmost();
        let switched = self.engine.lock().unwrap().switch(active);
        if let Some(steps) = switched {
            self.fn_since.lock().unwrap().take();
            self.run(steps);
            self.profile_title(false);
            log::info!("temporary Edge profile {}", if active { "entered" } else { "left" });
        }
    }

    fn profile_title(&self, selecting: bool) {
        let edge = self.engine.lock().unwrap().in_edge;
        let title = match (edge, selecting) {
            (true, true) => Some("Edge · 选择中"),
            (true, false) => Some("Edge"),
            (false, true) => Some("选择中"),
            _ => None,
        };
        if let Some(tray) = self.app.tray_by_id("main") {
            let _ = tray.set_title(title);
        }
    }

    pub fn feed(&self, input: Input) {
        let _one_at_a_time = self.stepping.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        self.sync_profile();
        let steps = self.engine.lock().unwrap().feed(input);
        self.run(steps);
    }

    /// The keyboard went away: no key is down any more, and where its dial
    /// is is not known until the keyboard says.
    pub fn reset(&self) {
        let _one_at_a_time = self.stepping.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let steps = {
            let mut engine = self.engine.lock().unwrap();
            let mut steps = engine.reset();
            steps.extend(engine.feed(Input::DialUnknown));
            steps
        };
        self.fn_since.lock().unwrap().take();
        self.run(steps);
    }

    /// Where the dial is, as far as Alan can tell (`dial.rs`): from here on a
    /// rule scoped to that position is live, and the others are not.
    pub fn dial_at(&self, mode: Mode, how: &str) {
        let _one_at_a_time = self.stepping.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        self.sync_profile();
        let steps = self.engine.lock().unwrap().feed(Input::Mode(mode.name().to_string()));
        self.run(steps);
        log::info!("dial at {}: {how}", mode.name());
    }

    /// Nothing is known about the dial (`dial.rs`): a rule scoped to a
    /// position is live nowhere until the keyboard says.
    pub fn dial_unknown(&self) {
        let _one_at_a_time = self.stepping.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        self.sync_profile();
        let steps = self.engine.lock().unwrap().feed(Input::DialUnknown);
        self.run(steps);
        log::info!("dial not known");
    }

    /// Whether a key that can be held is down right now.
    pub fn holding(&self) -> bool {
        self.engine.lock().unwrap().holding()
    }

    /// Presses an action now, whatever the keyboard is doing. For the window's
    /// "试一下".
    pub async fn press_now(&self, action: Action) -> Result<(), String> {
        let pressed = tokio::task::spawn_blocking(move || executor::perform(action)).await.unwrap_or_else(|error| Err(error.to_string()));
        match &pressed {
            Ok(()) => log::info!("pressed {action:?} (the window asked for it)"),
            Err(error) => log::warn!("could not press {action:?} (the window asked for it): {error}"),
        }
        pressed
    }

    fn run(&self, steps: Vec<Step>) {
        for step in steps {
            match step {
                Step::Selection(active) => {
                    self.profile_title(active);
                    let _ = self.app.emit("board-event", BridgeEvent::Selection { active });
                }
                Step::Fire(action) if self.engine.lock().unwrap().in_edge => {
                    // Never queue a browser command onto the next foreground app.
                    if edge_profile::frontmost() {
                        let error = executor::perform(action).err();
                        let _ = self.app.emit("board-event", BridgeEvent::Executed { action, error });
                    }
                }
                // Keep successive turns in order, including fast reversals.
                Step::Fire(action @ Action::Shortcut { usage: 0x4f..=0x52, .. }) => {
                    let error = executor::perform(action).err();
                    let _ = self.app.emit("board-event", BridgeEvent::Executed { action, error });
                }
                Step::Fire(action) => self.press(action),
                // Sent from here, at once and in order: what one step puts down, a later one may let up.
                Step::Hold(action) => hold(&self.app, &action, true),
                Step::Release(action) => hold(&self.app, &action, false),
                Step::FnDown => {
                    *self.fn_since.lock().unwrap() = Some(Instant::now());
                    // Sent from here, at once: `fn` has to be down before anything a later step sends.
                    report_fn(&self.app, executor::fn_key(true), true);
                }
                Step::FnUp => {
                    let tapped = self.fn_since.lock().unwrap().take().is_some_and(|since| since.elapsed() < FN_TAP);
                    report_fn(&self.app, executor::fn_key(false), false);
                    // A tap of the Mac's `fn` key: on to the next input source.
                    if tapped {
                        let app = self.app.clone();
                        self.runtime.spawn(async move {
                            let switched =
                                tokio::task::spawn_blocking(executor::next_input_source).await.unwrap_or_else(|error| Err(error.to_string()));
                            report_fn(&app, switched, false);
                        });
                    }
                }
            }
        }
    }

    fn press(&self, action: Action) {
        let app = self.app.clone();
        self.runtime.spawn(async move {
            let pressed = tokio::task::spawn_blocking(move || executor::perform(action)).await;
            let error = match pressed {
                Ok(Ok(())) => None,
                Ok(Err(error)) => Some(error),
                Err(error) => Some(error.to_string()),
            };
            match &error {
                None => log::info!("pressed {action:?}"),
                Some(error) => log::warn!("could not press {action:?}: {error}"),
            }
            let _ = app.emit("board-event", BridgeEvent::Executed { action, error });
        });
    }
}

/// A board key held down keeps its keys down on the Mac, and they come up
/// with it. The window gets one success when the action goes down, plus any
/// errors. Releasing the key or repeating it does not renew the success.
fn hold(app: &AppHandle, action: &Action, down: bool) {
    let result = if down { executor::press_down(action) } else { executor::press_up(action) };
    match &result {
        Ok(()) if down => {
            log::info!("holding {action:?}");
            let _ = app.emit("board-event", BridgeEvent::Executed { action: *action, error: None });
        }
        Ok(()) => log::info!("let go {action:?}"),
        Err(error) => {
            log::warn!("could not {} {action:?}: {error}", if down { "hold" } else { "let go" });
            let _ = app.emit("board-event", BridgeEvent::Executed { action: *action, error: Some(error.clone()) });
        }
    }
}

/// Report one success when `fn` goes down, and errors from any part of the press.
fn report_fn(app: &AppHandle, result: Result<(), String>, pressed_down: bool) {
    let error = result.err();
    match &error {
        None => log::info!("pressed {FN_KEY:?}"),
        Some(error) => log::warn!("could not press {FN_KEY:?}: {error}"),
    }
    if pressed_down || error.is_some() {
        let _ = app.emit("board-event", BridgeEvent::Executed { action: FN_KEY, error });
    }
}

