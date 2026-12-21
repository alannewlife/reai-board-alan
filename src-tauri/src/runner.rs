//! Runs [`engine::Engine`] for real: presses on this Mac what it decides, and
//! tells the window what went out. The rules it runs on are the default ones,
//! or a profile's own over them — whichever is for the app in front
//! (`profiles.rs`). When that changes, whatever the one before still holds is
//! let go, so nothing is carried into the next app.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};
use tokio::runtime::Handle;

use crate::apps;
use crate::dial::Mode;
use crate::engine::{Engine, Input, Step};
use crate::events::BridgeEvent;
use crate::executor;
use crate::rules::{Action, FN, Saved};

/// Where the window keeps the rules; the same file [`crate::BoardService`]
/// reads them from.
const RULES_FILE: &str = "chords.json";

/// What goes out for the board key that is the Mac's `fn` key.
const FN_KEY: Action = Action::Shortcut { mods: FN, usage: 0 };

/// How long that key may be down and still count as a tap, which is what
/// changes the input source. Held longer it is a hold — an input method that
/// speaks while `fn` is held has taken it — and changes nothing else.
const FN_TAP: Duration = Duration::from_millis(300);

/// How often the app in front is looked at while no key comes in, which is
/// what keeps the menu bar true. A key looks right before it is dealt with.
const LOOK: Duration = Duration::from_millis(350);

/// A profile the keyboard is working for, as the menu bar and the log name it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct InCharge {
    id: String,
    name: String,
}

/// What the engine runs on: the profile in charge, and the revision of the
/// saved rules its rules were made from.
#[derive(Debug, PartialEq, Eq)]
struct Applied {
    revision: u64,
    profile: Option<InCharge>,
}

/// A profile as the log names it; the default rules when there is none.
fn named(profile: &Option<InCharge>) -> &str {
    profile.as_ref().map_or("the default rules", |profile| profile.name.as_str())
}

pub struct Runner {
    app: AppHandle,
    runtime: Handle,
    /// The one engine. Which rules it runs on changes with the app in front.
    engine: Mutex<Engine>,
    /// One input dealt with at a time, so what the engine asks for goes out
    /// in the order it asks.
    stepping: Mutex<()>,
    /// When the `fn` key went down; `None` while it is up.
    fn_since: Mutex<Option<Instant>>,
    /// Everything as the window saved it: the default rules and every profile.
    saved: Mutex<Saved>,
    /// Counted up whenever `saved` changes: what the engine runs on is stale then.
    revision: Mutex<u64>,
    applied: Mutex<Applied>,
    /// The app that was in front before this one, by bundle identifier.
    before_alan: Mutex<Option<String>>,
}

impl Runner {
    pub fn new(app: AppHandle, runtime: Handle) -> Arc<Self> {
        let runner = Arc::new(Self {
            app,
            runtime,
            engine: Mutex::new(Engine::default()),
            stepping: Mutex::new(()),
            fn_since: Mutex::new(None),
            saved: Mutex::new(Saved::default()),
            revision: Mutex::new(0),
            applied: Mutex::new(Applied { revision: 0, profile: None }),
            before_alan: Mutex::new(None),
        });
        runner.reload();
        // Look while idle, for the menu bar. A key looks right before it is dealt with.
        let weak = Arc::downgrade(&runner);
        runner.runtime.spawn(async move {
            while let Some(runner) = weak.upgrade() {
                runner.refresh_profile();
                drop(runner);
                tokio::time::sleep(LOOK).await;
            }
        });
        runner
    }

    pub fn reload(&self) {
        match self.rules_path().and_then(|path| std::fs::read_to_string(path).ok()) {
            Some(text) => self.set_rules_text(&text),
            None => {
                self.set_rules(Saved::default());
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
        match Saved::parse(text) {
            Ok(saved) => self.set_rules(saved),
            Err(error) => {
                // Keep whatever was there before rather than acting on half a file.
                log::error!("rules not usable, the ones before stay: {error}");
            }
        }
    }

    pub fn set_rules(&self, saved: Saved) {
        let (chords, keys, profiles) = (saved.rules.chords.len(), saved.rules.keys.len(), saved.profiles.len());
        let _guard = self.stepping.lock().unwrap_or_else(|e| e.into_inner());
        *self.saved.lock().unwrap() = saved;
        *self.revision.lock().unwrap() += 1;
        self.reconcile();
        log::info!("rules in use: {chords} chords, {keys} keys pressed by the app, {profiles} profiles");
    }

    fn refresh_profile(&self) {
        let Ok(_guard) = self.stepping.try_lock() else { return };
        self.reconcile();
    }

    /// Makes the engine run on the rules for the app in front, unless it does
    /// already — on rules made from what is saved now. With `stepping` held.
    fn reconcile(&self) {
        let front = apps::frontmost();
        // The person was in that app before Alan: a profile may be made for it.
        if front.as_deref().is_some_and(|front| front != self.app.config().identifier.as_str()) {
            *self.before_alan.lock().unwrap() = front.clone();
        }
        let revision = *self.revision.lock().unwrap();
        let profile = {
            let saved = self.saved.lock().unwrap();
            saved.profile_for(front.as_deref()).map(|profile| InCharge { id: profile.id.clone(), name: profile.name.clone() })
        };
        let before = {
            let applied = self.applied.lock().unwrap();
            if applied.revision == revision && applied.profile == profile {
                return;
            }
            applied.profile.clone()
        };
        let rules = {
            let saved = self.saved.lock().unwrap();
            saved.composed(profile.as_ref().and_then(|in_charge| saved.profile(&in_charge.id))).tidied()
        };
        let mut steps = Vec::new();
        {
            let mut engine = self.engine.lock().unwrap();
            // Another profile takes over: whatever the one before still holds
            // is let go — it must not be carried into the next app — and the new
            // one starts clean. The dial stays where the hand left it. A `fn`
            // let go this way is no tap.
            if before != profile {
                steps.extend(engine.reset());
                self.fn_since.lock().unwrap().take();
            }
            steps.extend(engine.set_rules(rules));
        }
        *self.applied.lock().unwrap() = Applied { revision, profile: profile.clone() };
        self.run(steps);
        self.profile_title(false);
        if before != profile {
            log::info!("the keyboard goes by {} now, before it was {}", named(&profile), named(&before));
        }
    }

    fn profile_title(&self, selecting: bool) {
        let profile = self.applied.lock().unwrap().profile.clone();
        let title = match (profile.as_ref().map(|profile| profile.name.as_str()), selecting) {
            (Some(name), true) => Some(format!("{name} · 选择中")),
            (Some(name), false) => Some(name.to_string()),
            (None, true) => Some("选择中".to_string()),
            (None, false) => None,
        };
        if let Some(tray) = self.app.tray_by_id("main") {
            let _ = tray.set_title(title);
        }
    }

    pub fn feed(&self, input: Input) {
        let _one_at_a_time = self.stepping.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        self.reconcile();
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
        self.reconcile();
        let steps = self.engine.lock().unwrap().feed(Input::Mode(mode.name().to_string()));
        self.run(steps);
        log::info!("dial at {}: {how}", mode.name());
    }

    /// Nothing is known about the dial (`dial.rs`): a rule scoped to a
    /// position is live nowhere until the keyboard says.
    pub fn dial_unknown(&self) {
        let _one_at_a_time = self.stepping.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        self.reconcile();
        let steps = self.engine.lock().unwrap().feed(Input::DialUnknown);
        self.run(steps);
        log::info!("dial not known");
    }

    /// Whether a key that can be held is down right now.
    pub fn holding(&self) -> bool {
        self.engine.lock().unwrap().holding()
    }

    /// The app the person was in before Alan, by bundle identifier.
    pub fn before_alan(&self) -> Option<String> {
        self.before_alan.lock().unwrap().clone()
    }

    /// Takes `bundle_id` as the app the person was in before Alan. Noted as
    /// the window is brought forward, before Alan has the keyboard: the poll
    /// may have seen nothing else yet, right after launch.
    pub fn was_in(&self, bundle_id: String) {
        *self.before_alan.lock().unwrap() = Some(bundle_id);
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

    /// Plays a chord on the rules of the profile `profile`, as if the keyboard
    /// had sent it, so a chord can be tried with no keyboard at hand. That is
    /// the profile the window is editing, which need not be the one in charge.
    pub async fn simulate(&self, held: Vec<u8>, trigger: u8, profile: Option<String>) {
        let mut engine = {
            let _one_at_a_time = self.stepping.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            self.reconcile();
            let saved = self.saved.lock().unwrap();
            let profile = profile.as_deref().and_then(|id| saved.profile(id));
            let mut engine = Engine::default();
            engine.set_rules(saved.composed(profile).tidied());
            // Live where the dial is, as the real chord would be.
            if let Some(mode) = self.engine.lock().unwrap().mode() {
                engine.feed(Input::Mode(mode.to_string()));
            }
            engine
        };
        let play = |engine: &mut Engine, index: u8, pressed: bool| {
            let steps = engine.feed(Input::Key { index, pressed });
            self.run(steps);
        };
        for key in &held {
            play(&mut engine, *key, true);
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
        play(&mut engine, trigger, true);
        tokio::time::sleep(Duration::from_millis(40)).await;
        play(&mut engine, trigger, false);
        tokio::time::sleep(Duration::from_millis(60)).await;
        for key in held.iter().rev() {
            play(&mut engine, *key, false);
        }
    }

    fn run(&self, steps: Vec<Step>) {
        for step in steps {
            match step {
                Step::Selection(active) => {
                    self.profile_title(active);
                    let _ = self.app.emit("board-event", BridgeEvent::Selection { active });
                }
                // Sent from here, at once and one after the other, so that one
                // turn follows the last and a turn back answers at once: an
                // arrow, and a scroll.
                Step::Fire(action @ (Action::Shortcut { usage: 0x4f..=0x52, .. } | Action::Scroll { .. })) => {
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
