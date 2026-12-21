//! Application profiles: what the keyboard does while a certain app is in
//! front. A profile keeps only what the person set for it; everything else it
//! takes from the default rules, and goes on taking as those change.
//! [`Saved::composed`] puts the two together into the one set of rules the
//! engine runs on.
//!
//! Which profile is in charge is not asked of anyone: it follows the app in
//! front ([`Saved::profile_for`]). The one the person is *editing* on the home
//! page is the window's business, and need not be the same one.

use crate::dial::Mode;
use crate::rules::{Action, ChordRule, INDEPENDENT_KEY_MODES_VERSION, KeyRule, Profile, Rules, Saved};

impl Saved {
    /// The profile called `id`.
    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|profile| profile.id == id)
    }

    /// The profile the keyboard goes by while the app `bundle_id` is in front:
    /// the first one that is switched on and lists it. `None` — an app nobody
    /// made a profile for, one macOS could not name, a profile switched off —
    /// is the default rules.
    pub fn profile_for(&self, bundle_id: Option<&str>) -> Option<&Profile> {
        let bundle_id = bundle_id?;
        self.profiles.iter().find(|profile| profile.enabled && profile.apps.iter().any(|app| app == bundle_id))
    }

    /// The rules the keyboard goes by with `profile` in front; `None` is the
    /// default rules.
    pub fn composed(&self, profile: Option<&Profile>) -> Rules {
        compose(&self.rules, profile)
    }
}

/// `profile`'s own settings over the default rules. What a key does is looked
/// for, and the first one found is the one that goes:
///
/// 1. in the profile, for the dial's position;
/// 2. in the profile, for every position;
/// 3. in the default rules, for the dial's position (then for every one, as
///    files from before positions could say);
/// 4. nowhere else: the key is left to what it holds from the factory.
///
/// "Nothing at all", set on purpose, is a setting like any other: it is found
/// first, and holds the default action back.
///
/// Chords are told apart by dial position the same way, each position on its
/// own: a profile's YOLO takes after the default rules' YOLO, its CHAT after
/// their CHAT ([`chords_over`]).
pub fn compose(base: &Rules, profile: Option<&Profile>) -> Rules {
    let Some(profile) = profile else {
        return base.clone();
    };
    let own = |index: u8, mode: Option<&str>| {
        profile.keys.iter().find(|rule| rule.index == index && rule.mode.as_deref() == mode).map(|rule| rule.action)
    };
    let mut keys = Vec::new();
    for index in 0..=8 {
        for mode in [Mode::Yolo, Mode::Chat, Mode::Plan] {
            let action = own(index, Some(mode.name()))
                .or_else(|| own(index, None))
                .or_else(|| base.key_action(index, Some(mode.name())))
                .or_else(|| base.key_action(index, None));
            if let Some(action) = action {
                keys.push(KeyRule { mode: Some(mode.name().to_string()), index, action });
            }
        }
    }
    // The dial endpoints have one setting each, whatever position the dial is in.
    for index in [9, 10] {
        if let Some(action) = own(index, None).or_else(|| base.key_action(index, None)) {
            keys.push(KeyRule { mode: None, index, action });
        }
    }
    Rules {
        // One rule per key and position, the way files have been written since version 3.
        version: base.version.max(INDEPENDENT_KEY_MODES_VERSION),
        chords: chords_over(&base.chords, &profile.chords),
        keys,
    }
}

/// The chords of a profile over the default ones. In each dial position on
/// its own, a chord of the profile's takes the place of the default chord
/// made that way there:
///
/// * one kept under the default chord's id, or under the id that chord for
///   several positions was split from (`tabs@CHAT` and `tabs` are one chord);
/// * one made of the same keys, whatever its id;
/// * one switched off — a chord of the profile's that does nothing — holds the
///   default chord back, and goes nowhere itself: in that position those keys
///   are no chord, and each key in them acts on its own.
fn chords_over(base: &[ChordRule], own: &[ChordRule]) -> Vec<ChordRule> {
    let mut chords: Vec<ChordRule> = Vec::new();
    chords.extend(own.iter().filter(|mine| mine.action != Action::Nothing).cloned());
    for chord in base {
        if own.iter().any(|mine| mine.mode == chord.mode && (same_id(&mine.id, &chord.id) || same_keys(mine, chord))) {
            continue;
        }
        chords.push(chord.clone());
    }
    chords
}

/// Whether two ids name the same chord: equal without the position a chord
/// for several was split into (`rules.rs`), `tabs@CHAT` and `tabs` being one.
fn same_id(a: &str, b: &str) -> bool {
    a.split('@').next() == b.split('@').next()
}

/// Whether two chords are made the same way, whatever they do.
fn same_keys(a: &ChordRule, b: &ChordRule) -> bool {
    a.trigger == b.trigger && a.held == b.held
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Engine, Input, Step};
    use crate::rules::Action;

    const EDGE: &str = "com.microsoft.edgemac";
    const FINDER: &str = "com.apple.finder";
    const NEW_TAB: Action = Action::Shortcut { mods: 0x08, usage: 0x17 };
    const NEW_WINDOW: Action = Action::Shortcut { mods: 0x08, usage: 0x18 };
    const CLOSE_TAB: Action = Action::Shortcut { mods: 0x08, usage: 0x19 };
    const NEXT_TAB: Action = Action::Shortcut { mods: 0x0c, usage: 0x4f };
    const ZOOM_IN: Action = Action::Shortcut { mods: 0x08, usage: 0x1d };
    const BRIGHTER: Action = Action::Shortcut { mods: 0x100, usage: 0x3b };
    const MUTE: Action = Action::Media { usage: 0xe2 };

    fn profile(id: &str) -> Profile {
        Profile {
            id: id.to_string(),
            name: id.to_string(),
            apps: vec![format!("com.example.{id}")],
            enabled: true,
            color: None,
            chords: Vec::new(),
            keys: Vec::new(),
        }
    }

    fn key(index: u8, mode: Option<&str>, action: Action) -> KeyRule {
        KeyRule { index, action, mode: mode.map(str::to_string) }
    }

    fn chord(id: &str, held: &[u8], trigger: u8, action: Action, mode: &str) -> ChordRule {
        ChordRule { id: id.to_string(), held: held.to_vec(), trigger, action, mode: Mode::named(mode).unwrap() }
    }

    /// The default rules: New differs per position, the dial says so at YOLO,
    /// a chord in every position and the knob's own action in CHAT.
    fn saved() -> Saved {
        Saved::parse(
            r#"{"version":5,
                "keys":[{"index":4,"mode":"YOLO","action":{"kind":"shortcut","mods":8,"usage":23}},
                        {"index":4,"mode":"CHAT","action":{"kind":"shortcut","mods":8,"usage":24}},
                        {"index":1,"mode":"CHAT","action":{"kind":"shortcut","mods":8,"usage":29}},
                        {"index":9,"action":{"kind":"media","usage":226}}],
                "chords":[{"id":"tabs@YOLO","held":[7],"trigger":3,"action":{"kind":"shortcut","mods":12,"usage":79},"mode":"YOLO"},
                          {"id":"tabs@CHAT","held":[7],"trigger":3,"action":{"kind":"shortcut","mods":12,"usage":79},"mode":"CHAT"},
                          {"id":"tabs@PLAN","held":[7],"trigger":3,"action":{"kind":"shortcut","mods":12,"usage":79},"mode":"PLAN"},
                          {"id":"zoom@YOLO","held":[2],"trigger":1,"action":{"kind":"shortcut","mods":8,"usage":29},"mode":"YOLO"},
                          {"id":"zoom@CHAT","held":[2],"trigger":1,"action":{"kind":"shortcut","mods":8,"usage":29},"mode":"CHAT"},
                          {"id":"zoom@PLAN","held":[2],"trigger":1,"action":{"kind":"shortcut","mods":8,"usage":29},"mode":"PLAN"}]}"#,
        )
        .unwrap()
    }

    fn ids(rules: &Rules) -> Vec<&str> {
        rules.chords.iter().map(|rule| rule.id.as_str()).collect()
    }

    fn what_goes(rules: &Rules, held: &[u8], trigger: u8, mode: &str) -> Option<Action> {
        rules.chord(&held.to_vec(), trigger, Mode::named(mode).unwrap()).map(|rule| rule.action.clone())
    }

    #[test]
    fn with_no_profile_the_rules_are_the_default_ones_unchanged() {
        let saved = saved();
        assert_eq!(saved.composed(None), saved.rules);
    }

    #[test]
    fn a_key_is_looked_for_in_the_profile_first_and_stops_at_the_first_one_found() {
        let saved = saved();
        let rules = saved.rules.clone();
        // The profile has its own say for CHAT only: that goes there, the
        // default's YOLO setting still goes in YOLO, and PLAN has nothing — the factory.
        let mut browser = profile("browser");
        browser.keys = vec![key(4, Some("CHAT"), CLOSE_TAB)];
        let rules = compose(&rules, Some(&browser)).tidied();
        assert_eq!(rules.key_action(4, Some("CHAT")), Some(CLOSE_TAB));
        assert_eq!(rules.key_action(4, Some("YOLO")), Some(NEW_TAB));
        assert_eq!(rules.key_action(4, Some("PLAN")), None);
        // With the dial not known, only what all three agree on is usable.
        assert_eq!(rules.key_action(4, None), None);

        // A setting for every position is found before the default's for the position.
        let mut every = profile("every");
        every.keys = vec![key(4, None, NEW_WINDOW)];
        let rules = compose(&saved.rules, Some(&every)).tidied();
        for mode in ["YOLO", "CHAT", "PLAN"] {
            assert_eq!(rules.key_action(4, Some(mode)), Some(NEW_WINDOW), "{mode}");
        }
        assert_eq!(rules.key_action(4, None), Some(NEW_WINDOW));
        // But the same profile's setting for the position is found first.
        every.keys.push(key(4, Some("CHAT"), CLOSE_TAB));
        let rules = compose(&saved.rules, Some(&every)).tidied();
        assert_eq!(rules.key_action(4, Some("CHAT")), Some(CLOSE_TAB));
        assert_eq!(rules.key_action(4, Some("YOLO")), Some(NEW_WINDOW));
    }

    #[test]
    fn the_dial_positions_follow_too() {
        let saved = saved();
        let mut browser = profile("browser");
        browser.keys = vec![key(9, None, Action::Media { usage: 0xe9 })];
        let rules = compose(&saved.rules, Some(&browser)).tidied();
        assert_eq!(rules.key_action(9, Some("PLAN")), Some(Action::Media { usage: 0xe9 }));
        assert_eq!(rules.key_action(9, None), Some(Action::Media { usage: 0xe9 }));
        // PLAN's key was set by nobody: nothing is pressed for it.
        assert_eq!(rules.key_action(10, None), None);
    }

    #[test]
    fn nothing_set_on_purpose_holds_the_default_action_back() {
        let saved = saved();
        let mut browser = profile("browser");
        browser.keys = vec![key(4, Some("YOLO"), Action::Nothing), key(1, Some("CHAT"), Action::Nothing)];
        let rules = compose(&saved.rules, Some(&browser)).tidied();
        assert_eq!(rules.key_action(4, Some("YOLO")), Some(Action::Nothing));
        assert_eq!(rules.solo_action(4, Some("YOLO")), None);
        assert_eq!(rules.solo_action(4, Some("CHAT")), Some(NEW_WINDOW));

        let mut engine = Engine::default();
        engine.set_rules(rules);
        engine.feed(Input::Mode("YOLO".into()));
        let turn = |engine: &mut Engine| {
            let steps = engine.feed(Input::Key { index: 1, pressed: true });
            steps.into_iter().chain(engine.feed(Input::Key { index: 1, pressed: false })).collect::<Vec<_>>()
        };
        assert!(engine.feed(Input::Key { index: 4, pressed: true }).is_empty());
        assert!(engine.feed(Input::Key { index: 4, pressed: false }).is_empty());
        // The knob is the same: the profile's "nothing" is found before the default's zoom.
        engine.feed(Input::Mode("CHAT".into()));
        assert!(turn(&mut engine).is_empty());
        // The default rules alone would have pressed both.
        let mut engine = Engine::default();
        engine.set_rules(saved.composed(None).tidied());
        engine.feed(Input::Mode("YOLO".into()));
        assert_eq!(engine.feed(Input::Key { index: 4, pressed: true }), [Step::Hold(NEW_TAB)]);
    }

    #[test]
    fn what_the_profile_does_not_set_follows_the_default_rules_as_they_change() {
        let mut saved = saved();
        let browser = profile("browser");
        let rules = saved.composed(Some(&browser)).tidied();
        assert_eq!(rules.key_action(1, Some("CHAT")), Some(ZOOM_IN));
        // The default's knob is changed: the profile, having nothing of its own, goes along.
        saved.rules.keys[2].action = BRIGHTER;
        assert_eq!(saved.composed(Some(&browser)).tidied().key_action(1, Some("CHAT")), Some(BRIGHTER));
        // With a setting of its own, it stays with that.
        let mut browser = browser;
        browser.keys = vec![key(1, Some("CHAT"), MUTE)];
        assert_eq!(saved.composed(Some(&browser)).tidied().key_action(1, Some("CHAT")), Some(MUTE));
    }

    #[test]
    fn a_chord_kept_under_the_default_one_s_id_takes_its_place_in_that_position() {
        let saved = saved();
        let mut browser = profile("browser");
        // The id a chord for several positions was split from counts as the default chord's.
        browser.chords = vec![chord("tabs", &[7], 3, CLOSE_TAB, "CHAT")];
        let rules = saved.composed(Some(&browser)).tidied();
        assert_eq!(ids(&rules), ["tabs", "tabs@YOLO", "tabs@PLAN", "zoom@YOLO", "zoom@CHAT", "zoom@PLAN"]);
        assert_eq!(rules.chords[0].action, CLOSE_TAB);
        // In CHAT there is one chord made this way, and it is the profile's.
        assert_eq!(what_goes(&rules, &[7], 3, "CHAT"), Some(CLOSE_TAB));
        // The other positions are the default's own, and go on following them.
        assert_eq!(what_goes(&rules, &[7], 3, "YOLO"), Some(NEXT_TAB));
        assert_eq!(what_goes(&rules, &[7], 3, "PLAN"), Some(NEXT_TAB));

        let mut engine = Engine::default();
        engine.set_rules(rules);
        engine.feed(Input::Mode("CHAT".into()));
        assert!(engine.feed(Input::Key { index: 7, pressed: true }).is_empty());
        assert_eq!(engine.feed(Input::Key { index: 3, pressed: true }), [Step::Hold(CLOSE_TAB)]);
        engine.feed(Input::Key { index: 3, pressed: false });
        engine.feed(Input::Key { index: 7, pressed: false });
        engine.feed(Input::Mode("YOLO".into()));
        assert!(engine.feed(Input::Key { index: 7, pressed: true }).is_empty());
        assert_eq!(engine.feed(Input::Key { index: 3, pressed: true }), [Step::Hold(NEXT_TAB)]);
    }

    #[test]
    fn a_chord_made_the_same_way_under_another_id_goes_in_its_position_only() {
        let saved = saved();
        // The knob turned right, in PLAN only, does something else in the browser.
        let mut browser = profile("browser");
        browser.chords = vec![chord("zoom-plan", &[2], 1, MUTE, "PLAN")];
        let rules = saved.composed(Some(&browser)).tidied();
        assert_eq!(ids(&rules), ["zoom-plan", "tabs@YOLO", "tabs@CHAT", "tabs@PLAN", "zoom@YOLO", "zoom@CHAT"]);
        let mut engine = Engine::default();
        engine.set_rules(rules);
        let turn_right = |engine: &mut Engine| {
            let mut steps = engine.feed(Input::Key { index: 2, pressed: true });
            steps.extend(engine.feed(Input::Key { index: 1, pressed: true }));
            engine.feed(Input::Key { index: 1, pressed: false });
            engine.feed(Input::Key { index: 2, pressed: false });
            steps
        };
        engine.feed(Input::Mode("PLAN".into()));
        assert_eq!(turn_right(&mut engine), [Step::Fire(MUTE)]);
        engine.feed(Input::Mode("CHAT".into()));
        assert_eq!(turn_right(&mut engine), [Step::Fire(ZOOM_IN)]);

        // In every position, it leaves nothing of the default's.
        browser.chords = ["YOLO", "CHAT", "PLAN"].iter().map(|&mode| chord("zoom-plan", &[2], 1, MUTE, mode)).collect();
        assert_eq!(ids(&saved.composed(Some(&browser)).tidied()), ["zoom-plan", "zoom-plan", "zoom-plan", "tabs@YOLO", "tabs@CHAT", "tabs@PLAN"]);

        // A chord made of other keys leaves the default's alone.
        browser.chords = vec![chord("other", &[7, 8], 1, MUTE, "PLAN")];
        assert_eq!(
            ids(&saved.composed(Some(&browser)).tidied()),
            ["other", "tabs@YOLO", "tabs@CHAT", "tabs@PLAN", "zoom@YOLO", "zoom@CHAT", "zoom@PLAN"]
        );
    }

    #[test]
    fn a_chord_switched_off_in_a_profile_holds_the_default_one_back_there() {
        let saved = saved();
        let mut browser = profile("browser");
        browser.chords = vec![chord("off", &[7], 3, Action::Nothing, "CHAT")];
        let rules = saved.composed(Some(&browser)).tidied();
        // Nothing of it goes to the keyboard, and the default's chord in CHAT does not either.
        assert_eq!(ids(&rules), ["tabs@YOLO", "tabs@PLAN", "zoom@YOLO", "zoom@CHAT", "zoom@PLAN"]);
        assert!(!rules.is_held_in_a_chord(7, Some("CHAT")) && rules.is_held_in_a_chord(7, Some("YOLO")));
        let mut engine = Engine::default();
        engine.set_rules(rules);
        engine.feed(Input::Mode("CHAT".into()));
        // ACTION and Tab are two keys of their own here — neither is held back for a chord —
        // and nobody gave them anything to do on their own.
        assert!(engine.feed(Input::Key { index: 7, pressed: true }).is_empty());
        assert!(engine.feed(Input::Key { index: 3, pressed: true }).is_empty());
        assert!(engine.feed(Input::Key { index: 3, pressed: false }).is_empty());
        assert!(engine.feed(Input::Key { index: 7, pressed: false }).is_empty());
        engine.feed(Input::Mode("PLAN".into()));
        assert!(engine.feed(Input::Key { index: 7, pressed: true }).is_empty());
        assert_eq!(engine.feed(Input::Key { index: 3, pressed: true }), [Step::Hold(NEXT_TAB)]);
    }

    #[test]
    fn the_profile_in_charge_follows_the_app_in_front_and_whether_it_switches_by_itself() {
        let mut saved = saved();
        let mut browser = profile("browser");
        browser.apps = vec![EDGE.to_string(), "com.google.chrome".to_string()];
        let mut editor = profile("editor");
        editor.apps = vec![FINDER.to_string()];
        let mut off = profile("off");
        off.apps = vec!["com.apple.TextEdit".to_string()];
        off.enabled = false;
        saved.profiles = vec![browser, editor, off];
        let in_charge = |front: Option<&str>| saved.profile_for(front).map(|profile| profile.id.as_str());
        assert_eq!(in_charge(Some(EDGE)), Some("browser"));
        assert_eq!(in_charge(Some("com.google.chrome")), Some("browser"));
        assert_eq!(in_charge(Some(FINDER)), Some("editor"));
        // Switched off: it might as well not be there.
        assert_eq!(in_charge(Some("com.apple.TextEdit")), None);
        // An app nobody made a profile for, or one macOS could not name.
        assert_eq!(in_charge(Some("com.apple.Safari")), None);
        assert_eq!(in_charge(None), None);
        assert_eq!(saved.profile("browser").map(|profile| profile.name.as_str()), Some("browser"));
        assert_eq!(saved.profile("nope"), None);
        // With the browser profile switched off, Edge is back on the default rules.
        saved.profiles[0].enabled = false;
        assert_eq!(saved.profile_for(Some(EDGE)), None);
    }

    #[test]
    fn switching_profiles_leaves_nothing_of_the_one_before() {
        // What the keyboard does as the app in front changes, on the rules of
        // the profile in charge each time.
        let mut saved = saved();
        let mut browser = profile("browser");
        browser.apps = vec![EDGE.to_string()];
        browser.keys = vec![key(4, Some("YOLO"), CLOSE_TAB)];
        saved.profiles = vec![browser];
        let mut engine = Engine::default();
        engine.feed(Input::Mode("YOLO".into()));
        engine.set_rules(saved.composed(saved.profile_for(None)).tidied());
        assert_eq!(engine.feed(Input::Key { index: 4, pressed: true }), [Step::Hold(NEW_TAB)]);
        // Edge comes in front while New is held: what was held comes up, and the new profile starts clean.
        let mut steps = engine.reset();
        steps.extend(engine.set_rules(saved.composed(saved.profile_for(Some(EDGE))).tidied()));
        assert_eq!(steps, [Step::Release(NEW_TAB)]);
        assert!(engine.feed(Input::Key { index: 4, pressed: false }).is_empty());
        // The dial is where it was.
        assert_eq!(engine.mode(), Some("YOLO"));
        assert_eq!(engine.feed(Input::Key { index: 4, pressed: true }), [Step::Hold(CLOSE_TAB)]);
    }
}
