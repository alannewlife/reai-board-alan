//! Turns the keyboard's presses into what Alan does on this Mac. What a key
//! does stays down as long as the key does, and comes up with it, as on any
//! keyboard. A chord goes off the moment its last key goes down. A key that
//! takes part in a chord acts on its own only when it is let go, so holding it
//! to press something else never sets off its own action first.

use std::collections::{BTreeMap, BTreeSet};

use crate::rules::{Action, ChordRule, Rules, holdable};

/// One thing the keyboard did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Key { index: u8, pressed: bool },
    /// Where the dial is: "YOLO", "CHAT" or "PLAN".
    Mode(String),
    /// The keyboard is gone, or back and has not said where its dial is yet.
    DialUnknown,
}

/// What the caller has to do about an input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Selection(bool),
    /// Press the action now, all at once: for a knob turn, which has no hold.
    Fire(Action),
    /// Put the action's keys down and leave them down: the board key that does
    /// it went down, and is still down.
    Hold(Action),
    /// Let an action's keys up again: the board key that held them was let go.
    Release(Action),
    /// Put `fn` down and leave it down: the board key that is the Mac's `fn`
    /// key went down.
    FnDown,
    /// Let `fn` up again: that key was let go. Whether that was a tap — which
    /// changes the input source — is for the caller to time.
    FnUp,
}

/// Pure decision making: it neither keeps time nor presses anything.
#[derive(Debug, Default)]
pub struct Engine {
    rules: Rules,
    selection_latched: bool,
    selection_holds: BTreeSet<u8>,
    // Arrows to stop repeating if the selection key comes up first.
    shifted_arrows: BTreeSet<u8>,
    /// Every key that is down right now.
    down: BTreeSet<u8>,
    mode: Option<String>,
    /// Keys that are down and must not act on their own any more: they
    /// already did, or a chord has used them up.
    spent: BTreeSet<u8>,
    /// The board key that is the Mac's `fn` key, while it is down.
    fn_held: Option<u8>,
    /// The keys whose action is down on the Mac, and what it is: since they
    /// went down, until they are let go.
    held: BTreeMap<u8, Action>,
}

impl Engine {
    pub fn set_rules(&mut self, rules: Rules) -> Vec<Step> {
        if self.rules == rules {
            return Vec::new();
        }
        self.rules = rules;
        self.end_selection()
    }

    fn selecting(&self) -> bool {
        self.selection_latched || !self.selection_holds.is_empty()
    }

    fn selection_changed(&mut self, before: bool) -> Vec<Step> {
        let active = self.selecting();
        if before == active {
            return Vec::new();
        }
        let mut steps = Vec::new();
        if !active {
            for index in std::mem::take(&mut self.shifted_arrows) {
                if let Some(action) = self.held.remove(&index) {
                    steps.push(Step::Release(action));
                }
            }
        }
        steps.push(Step::Selection(active));
        steps
    }

    fn end_selection(&mut self) -> Vec<Step> {
        let before = self.selecting();
        self.selection_latched = false;
        self.selection_holds.clear();
        self.selection_changed(before)
    }

    /// Forget every key as down. For when the keyboard goes away: nothing
    /// should act on a release that is never going to come — but whatever is
    /// down on the Mac must not be left down, so letting it all up is what
    /// this asks for: the last key held first, `fn` last.
    pub fn reset(&mut self) -> Vec<Step> {
        self.down.clear();
        self.spent.clear();
        let mut steps: Vec<Step> = std::mem::take(&mut self.held).into_values().rev().map(Step::Release).collect();
        if self.fn_held.take().is_some() {
            steps.push(Step::FnUp);
        }
        steps.extend(self.end_selection());
        steps
    }

    pub fn feed(&mut self, input: Input) -> Vec<Step> {
        match input {
            Input::Mode(mode) => {
                if self.mode.as_ref() == Some(&mode) { return Vec::new(); }
                // A pending solo tap from the previous scope must not fire in the new one.
                self.spent.extend(self.down.iter().copied());
                self.mode = Some(mode);
                self.end_selection()
            }
            // Nothing is known about the dial: a rule scoped to a position is
            // not live until the keyboard says where the dial is.
            Input::DialUnknown => {
                if self.mode.take().is_none() { return Vec::new(); }
                self.spent.extend(self.down.iter().copied());
                self.end_selection()
            }
            Input::Key { index, pressed: true } => self.key_down(index),
            Input::Key { index, pressed: false } => self.key_up(index),
        }
    }

    /// Whether a key that can be held is down right now.
    pub fn holding(&self) -> bool {
        self.down.iter().any(|key| holdable(*key))
    }

    /// Where the dial is, as far as the engine knows (`Input::Mode`).
    pub fn mode(&self) -> Option<&str> {
        self.mode.as_deref()
    }

    pub fn solo_action(&self, index: u8) -> Option<Action> {
        self.rules.solo_action(index, self.mode.as_deref())
    }

    fn key_down(&mut self, index: u8) -> Vec<Step> {
        // The keyboard reports changes, so a key that is down cannot go down
        // again; should one arrive anyway, it is not a new press.
        if !self.down.insert(index) {
            return Vec::new();
        }
        // A key that is the Mac's `fn` key goes down as `fn` at once and comes
        // up with it. It takes no part in a chord: holding it is holding `fn`.
        if self.rules.is_fn_key(index, self.mode.as_deref()) {
            self.spent.insert(index);
            self.fn_held = Some(index);
            return vec![Step::FnDown];
        }
        // A chord that was only waiting for this key goes now, and nothing
        // it used may still act on its own afterwards.
        if let Some((action, used)) = self.chord_ready(index) {
            for key in used {
                self.spent.insert(key);
            }
            self.spent.insert(index);
            return self.act(index, action);
        }
        // No chord (yet). A key that takes part in one may still become part
        // of one while it is down, so its own action waits for its release.
        // A selection key must already be active before a chord's first turn.
        if self.rules.is_held_in_a_chord(index, self.mode.as_deref()) && self.solo_action(index) != Some(Action::HoldSelection) {
            return Vec::new();
        }
        match self.solo_action(index) {
            Some(action) => {
                self.spent.insert(index);
                self.act(index, action)
            }
            None => Vec::new(),
        }
    }

    /// A key goes down with an action to do. Held down, its keys stay down on
    /// the Mac and come up with it; a knob turn is over at once, so its action
    /// is one press.
    fn act(&mut self, index: u8, action: Action) -> Vec<Step> {
        self.dispatch(action, holdable(index).then_some(index))
    }

    // The switch lives here. Only a navigation event carries Shift, never
    // the interval between turns. Keep the resolved action for key-up.
    fn dispatch(&mut self, action: Action, owner: Option<u8>) -> Vec<Step> {
        let action = match action {
            Action::ToggleSelection => {
                let before = self.selecting();
                self.selection_latched = !self.selection_latched;
                return self.selection_changed(before);
            }
            Action::HoldSelection => {
                let before = self.selecting();
                if let Some(index) = owner {
                    self.selection_holds.insert(index);
                }
                return self.selection_changed(before);
            }
            Action::Shortcut { mods, usage: usage @ 0x4f..=0x52 } if self.selecting() && mods & 0x22 == 0 => {
                if let Some(index) = owner {
                    self.shifted_arrows.insert(index);
                }
                let mods = mods | 0x02;
                Action::Shortcut { mods, usage }
            }
            other => other,
        };
        if let Some(index) = owner {
            self.held.insert(index, action);
            vec![Step::Hold(action)]
        } else {
            vec![Step::Fire(action)]
        }
    }

    fn key_up(&mut self, index: u8) -> Vec<Step> {
        // It was not down — the keyboard went away in between, or it is the
        // release of a press that was never seen — so there is nothing to answer.
        if !self.down.remove(&index) {
            return Vec::new();
        }
        if self.selection_holds.remove(&index) {
            self.spent.remove(&index);
            return self.selection_changed(true);
        }
        self.shifted_arrows.remove(&index);
        // Its action has been down on the Mac all along: it comes up now.
        if let Some(action) = self.held.remove(&index) {
            self.spent.remove(&index);
            return vec![Step::Release(action)];
        }
        if self.spent.remove(&index) {
            // The `fn` key let go: `fn` comes up with it.
            if self.fn_held == Some(index) {
                self.fn_held = None;
                return vec![Step::FnUp];
            }
            return Vec::new();
        }
        // Let go without a chord having taken it: that was a press of this
        // key on its own, however long it was held.
        self.solo_action(index).map_or_else(Vec::new, |action| self.dispatch(action, None))
    }

    /// The one chord whose trigger is `trigger`, whose keys are all down and
    /// that may go where the dial is, as (what it does, the keys it holds).
    /// With two ready at once the more particular one goes: the one holding
    /// more keys. Of two made the same way — which no window writes — the
    /// first, as [`Rules::chord_live`] does.
    fn chord_ready(&self, trigger: u8) -> Option<(Action, Vec<u8>)> {
        let mut ready: Option<&ChordRule> = None;
        for rule in &self.rules.chords {
            if rule.trigger != trigger
                || !rule.held.iter().all(|key| self.down.contains(key))
                || rule.held.iter().any(|key| self.rules.is_fn_key(*key, self.mode.as_deref()))
                || !self.rules.chord_live(rule, self.mode.as_deref())
            {
                continue;
            }
            if ready.is_none_or(|current| rule.held.len() > current.held.len()) {
                ready = Some(rule);
            }
        }
        ready.map(|rule| (rule.action, rule.held.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dial::Mode;
    use crate::rules::{FN, KeyRule, ScrollDirection, ScrollSpeed, ScrollTarget};

    const ZOOM_IN: Action = Action::Shortcut { mods: 0x08, usage: 0x1d };
    const ZOOM_OUT: Action = Action::Shortcut { mods: 0x08, usage: 0x1b };
    const MUTE: Action = Action::Media { usage: 0xe2 };
    const BRIGHTER: Action = Action::Shortcut { mods: FN, usage: 0x3b };
    /// New as the Mac's `fn` key.
    const FN_KEY: Action = Action::Shortcut { mods: FN, usage: 0 };
    const SPACE: Action = Action::Shortcut { mods: 0, usage: 0x2c };

    /// The usual pair: hold the knob push and turn; the knob push mutes on its own.
    fn knob_chords() -> Engine {
        Engine {
            rules: Rules {
                version: 2,
                chords: [everywhere("left", &[2], 0, ZOOM_OUT), everywhere("right", &[2], 1, ZOOM_IN)].concat(),
                keys: vec![KeyRule { mode: None, index: 2, action: MUTE }],
            },
            ..Engine::default()
        }
    }

    fn chord(id: &str, held: &[u8], trigger: u8, action: Action, mode: &str) -> ChordRule {
        ChordRule { id: id.to_string(), held: held.to_vec(), trigger, action, mode: Mode::named(mode).unwrap() }
    }

    /// The same chord in every dial position, as files said it before each position had its own.
    fn everywhere(id: &str, held: &[u8], trigger: u8, action: Action) -> Vec<ChordRule> {
        [Mode::Yolo, Mode::Chat, Mode::Plan].iter().map(|&mode| chord(&format!("{id}@{}", mode.name()), held, trigger, action, mode.name())).collect()
    }

    fn down(engine: &mut Engine, key: u8) -> Vec<Step> {
        engine.feed(Input::Key { index: key, pressed: true })
    }

    fn up(engine: &mut Engine, key: u8) -> Vec<Step> {
        engine.feed(Input::Key { index: key, pressed: false })
    }

    fn knob_turn(engine: &mut Engine, key: u8) -> Vec<Step> {
        let steps = down(engine, key);
        up(engine, key);
        steps
    }

    #[test]
    fn scoped_keys_override_shared_actions_and_release_the_original_press() {
        let mut e = Engine::default();
        e.set_rules(Rules::parse(r#"{"keys":[
            {"index":0,"mode":"CHAT","action":{"kind":"shortcut","mods":8,"usage":29}},
            {"index":0,"action":{"kind":"media","usage":226}},
            {"index":0,"mode":"PLAN","action":{"kind":"nothing"}},
            {"index":4,"mode":"CHAT","action":{"kind":"shortcut","mods":256,"usage":0}},
            {"index":4,"action":{"kind":"media","usage":226}}
        ],"chords":[{"id":"a","held":[4],"trigger":1,"modes":["PLAN"],"action":{"kind":"media","usage":226}}]}"#).unwrap());
        assert_eq!(knob_turn(&mut e, 0), [Step::Fire(MUTE)]);
        e.feed(Input::Mode("YOLO".into()));
        assert_eq!(down(&mut e, 4), [Step::Hold(MUTE)]);
        e.feed(Input::Mode("CHAT".into()));
        assert_eq!(up(&mut e, 4), [Step::Release(MUTE)]);
        assert_eq!(knob_turn(&mut e, 0), [Step::Fire(ZOOM_IN)]);
        assert_eq!(down(&mut e, 4), [Step::FnDown]);
        assert_eq!(up(&mut e, 4), [Step::FnUp]);
        e.feed(Input::Mode("PLAN".into()));
        assert!(knob_turn(&mut e, 0).is_empty());
        assert!(down(&mut e, 4).is_empty());
        assert_eq!(knob_turn(&mut e, 1), [Step::Fire(MUTE)]);
    }

    #[test]
    fn hold_selection_works_as_a_chord_prefix_and_stops_on_release() {
        let mut engine = knob_chords();
        let right = Action::Shortcut { mods: 0, usage: 0x4f };
        engine.rules.keys = vec![KeyRule { mode: None, index: 2, action: Action::HoldSelection }, KeyRule { mode: None, index: 1, action: right }];
        for rule in &mut engine.rules.chords {
            if rule.trigger == 1 {
                rule.action = right;
            }
        }
        assert_eq!(down(&mut engine, 2), [Step::Selection(true)]);
        for _ in 0..2 {
            assert_eq!(knob_turn(&mut engine, 1), [Step::Fire(Action::Shortcut { mods: 2, usage: 0x4f })]);
        }
        assert_eq!(up(&mut engine, 2), [Step::Selection(false)]);
        assert_eq!(knob_turn(&mut engine, 1), [Step::Fire(right)]);
    }

    #[test]
    fn overlapping_holds_and_the_switch_are_independent() {
        let mut engine = Engine::default();
        engine.rules.keys = vec![
            KeyRule { mode: None, index: 2, action: Action::HoldSelection },
            KeyRule { mode: None, index: 4, action: Action::ToggleSelection },
        ];
        engine.rules.chords.extend(everywhere("hold", &[3], 7, Action::HoldSelection));
        down(&mut engine, 3);
        assert_eq!(down(&mut engine, 7), [Step::Selection(true)]);
        assert!(up(&mut engine, 3).is_empty());
        assert!(down(&mut engine, 2).is_empty());
        assert!(up(&mut engine, 7).is_empty());
        assert!(down(&mut engine, 4).is_empty());
        up(&mut engine, 4);
        assert!(up(&mut engine, 2).is_empty());
        assert_eq!(down(&mut engine, 4), [Step::Selection(false)]);
        assert_eq!(down(&mut engine, 2), [Step::Selection(true)]);
        assert_eq!(engine.reset(), [Step::Selection(false)]);
        assert!(up(&mut engine, 2).is_empty());
    }

    #[test]
    fn releasing_selection_stops_a_repeating_arrow_without_collapsing_the_range() {
        let mut engine = Engine::default();
        engine.rules.keys = vec![
            KeyRule { mode: None, index: 7, action: Action::HoldSelection },
            KeyRule { mode: None, index: 8, action: Action::Shortcut { mods: 0, usage: 0x50 } },
        ];
        let shifted = Action::Shortcut { mods: 2, usage: 0x50 };
        assert_eq!(down(&mut engine, 7), [Step::Selection(true)]);
        assert_eq!(down(&mut engine, 8), [Step::Hold(shifted)]);
        assert_eq!(up(&mut engine, 7), [Step::Release(shifted), Step::Selection(false)]);
        assert!(up(&mut engine, 8).is_empty());
    }

    #[test]
    fn selection_is_local_to_navigation_and_keeps_its_anchor_on_exit() {
        let mut engine = knob_chords();
        let right = Action::Shortcut { mods: 0, usage: 0x4f };
        let select_right = Action::Shortcut { mods: 2, usage: 0x4f };
        engine.rules.keys = vec![
            KeyRule { mode: None, index: 2, action: Action::ToggleSelection },
            KeyRule { mode: None, index: 1, action: right },
            KeyRule { mode: None, index: 4, action: ZOOM_IN },
        ];
        assert_eq!(knob_turn(&mut engine, 1), [Step::Fire(right)]);
        // A chord prefix toggles only on a solo tap.
        assert!(down(&mut engine, 2).is_empty());
        assert_eq!(up(&mut engine, 2), [Step::Selection(true)]);
        assert_eq!(knob_turn(&mut engine, 1), [Step::Fire(select_right)]);
        assert_eq!(down(&mut engine, 4), [Step::Hold(ZOOM_IN)]);
        assert_eq!(up(&mut engine, 4), [Step::Release(ZOOM_IN)]);
        down(&mut engine, 2);
        assert_eq!(up(&mut engine, 2), [Step::Selection(false)]);
        assert_eq!(knob_turn(&mut engine, 1), [Step::Fire(right)]);
    }

    #[test]
    fn switching_off_releases_a_held_arrow_as_originally_sent() {
        let mut engine = Engine::default();
        let mut rules = Rules::default();
        rules.keys.push(KeyRule { mode: None, index: 7, action: Action::ToggleSelection });
        rules.keys.push(KeyRule { mode: None, index: 8, action: Action::Shortcut { mods: 0, usage: 0x51 } });
        engine.set_rules(rules);
        let selected = Action::Shortcut { mods: 2, usage: 0x51 };
        assert_eq!(down(&mut engine, 7), [Step::Selection(true)]);
        assert!(up(&mut engine, 7).is_empty());
        assert_eq!(down(&mut engine, 8), [Step::Hold(selected)]);
        assert_eq!(engine.feed(Input::Mode("PLAN".into())), [Step::Release(selected), Step::Selection(false)]);
        assert!(up(&mut engine, 8).is_empty());
        assert_eq!(down(&mut engine, 7), [Step::Selection(true)]);
        assert_eq!(engine.set_rules(Rules::default()), [Step::Selection(false)]);
    }

    #[test]
    fn with_nothing_known_about_the_dial_only_what_every_position_agrees_on_is_live() {
        let mut engine = Engine::default();
        engine.set_rules(Rules::parse(
            r#"{"keys":[
                {"index":7,"action":{"kind":"shortcut","mods":0,"usage":44}},
                {"index":7,"mode":"CHAT","action":{"kind":"media","usage":226}}],
            "chords":[{"id":"a","held":[2],"trigger":0,"modes":["CHAT"],"action":{"kind":"media","usage":233}},
                      {"id":"b","held":[2],"trigger":1,"action":{"kind":"media","usage":226}}]}"#,
        )
        .unwrap());
        engine.feed(Input::Mode("CHAT".into()));
        assert!(down(&mut engine, 2).is_empty());
        assert_eq!(knob_turn(&mut engine, 0), [Step::Fire(Action::Media { usage: 233 })]);
        assert!(up(&mut engine, 2).is_empty());
        assert_eq!(down(&mut engine, 7), [Step::Hold(MUTE)]);
        up(&mut engine, 7);
        // The keyboard went away and has not said where its dial is since.
        engine.feed(Input::DialUnknown);
        assert!(down(&mut engine, 2).is_empty());
        assert!(knob_turn(&mut engine, 0).is_empty());
        // A chord the same in every position still goes.
        assert_eq!(knob_turn(&mut engine, 1), [Step::Fire(MUTE)]);
        assert!(up(&mut engine, 2).is_empty());
        assert_eq!(down(&mut engine, 7), [Step::Hold(SPACE)]);
        up(&mut engine, 7);
        // Until the keyboard says.
        engine.feed(Input::Mode("CHAT".into()));
        assert_eq!(down(&mut engine, 7), [Step::Hold(MUTE)]);
    }

    #[test]
    fn a_key_that_can_be_held_down_is_known_to_be() {
        let mut engine = knob_chords();
        engine.rules.keys.push(KeyRule { mode: None, index: 5, action: BRIGHTER });
        assert!(!engine.holding());
        down(&mut engine, 5);
        assert!(engine.holding());
        up(&mut engine, 5);
        // A knob turn is over at once: it holds nothing.
        knob_turn(&mut engine, 0);
        assert!(!engine.holding());
        // Nor does the dial, which is down the whole time it rests on an endpoint.
        down(&mut engine, 9);
        assert!(!engine.holding());
    }

    #[test]
    fn chord_toggles_once_and_disconnect_clears_selection() {
        let mut engine = knob_chords();
        for rule in &mut engine.rules.chords {
            rule.action = if rule.trigger == 1 { Action::ToggleSelection } else { Action::Shortcut { mods: 4, usage: 0x52 } };
        }
        down(&mut engine, 2);
        assert_eq!(knob_turn(&mut engine, 1), [Step::Selection(true)]);
        assert_eq!(knob_turn(&mut engine, 0), [Step::Fire(Action::Shortcut { mods: 6, usage: 0x52 })]);
        assert!(up(&mut engine, 2).is_empty());
        assert_eq!(engine.reset(), [Step::Selection(false)]);
        assert!(engine.reset().is_empty());
    }

    #[test]
    fn a_chord_goes_the_moment_its_last_key_goes_down() {
        let mut engine = knob_chords();
        assert_eq!(down(&mut engine, 2), vec![]);
        assert_eq!(knob_turn(&mut engine, 0), vec![Step::Fire(ZOOM_OUT)]);
        // The knob push was part of the chord: letting go of it is not also a mute.
        assert_eq!(up(&mut engine, 2), vec![]);
    }

    #[test]
    fn turning_again_while_still_held_is_the_chord_again() {
        let mut engine = knob_chords();
        down(&mut engine, 2);
        knob_turn(&mut engine, 1);
        assert_eq!(knob_turn(&mut engine, 1), vec![Step::Fire(ZOOM_IN)]);
        assert_eq!(up(&mut engine, 2), vec![]);
    }

    #[test]
    fn holding_it_to_turn_never_sets_off_its_own_action() {
        // However long it is held, a key a chord is made with does nothing on
        // its own: only the chord, and only once per turn.
        let mut engine = knob_chords();
        assert_eq!(down(&mut engine, 2), vec![]);
        assert_eq!(knob_turn(&mut engine, 0), vec![Step::Fire(ZOOM_OUT)]);
        assert_eq!(knob_turn(&mut engine, 0), vec![Step::Fire(ZOOM_OUT)]);
        assert_eq!(up(&mut engine, 2), vec![]);
    }

    #[test]
    fn a_press_on_its_own_acts_when_let_go() {
        let mut engine = knob_chords();
        assert_eq!(down(&mut engine, 2), vec![]);
        assert_eq!(up(&mut engine, 2), vec![Step::Fire(MUTE)]);
        // The next press starts over.
        assert_eq!(down(&mut engine, 2), vec![]);
        assert_eq!(up(&mut engine, 2), vec![Step::Fire(MUTE)]);
    }

    #[test]
    fn a_turn_that_matched_no_chord_still_leaves_the_press_its_own_action() {
        let mut engine = knob_chords();
        down(&mut engine, 2);
        assert_eq!(knob_turn(&mut engine, 8), vec![]);
        assert_eq!(up(&mut engine, 2), vec![Step::Fire(MUTE)]);
    }

    #[test]
    fn a_turn_with_nothing_held_is_nothing() {
        let mut engine = knob_chords();
        assert_eq!(knob_turn(&mut engine, 0), vec![]);
        assert_eq!(knob_turn(&mut engine, 1), vec![]);
    }

    #[test]
    fn a_key_that_no_chord_holds_acts_at_once_and_stays_down_with_the_key() {
        let mut engine = knob_chords();
        engine.rules.keys.push(KeyRule { mode: None, index: 5, action: BRIGHTER });
        // Down the moment the key is, up the moment the key is: however long that is in between.
        assert_eq!(down(&mut engine, 5), vec![Step::Hold(BRIGHTER)]);
        assert_eq!(up(&mut engine, 5), vec![Step::Release(BRIGHTER)]);
        // The next press starts over.
        assert_eq!(down(&mut engine, 5), vec![Step::Hold(BRIGHTER)]);
        assert_eq!(up(&mut engine, 5), vec![Step::Release(BRIGHTER)]);
        // A knob turn can be a plain key too. It needs no waiting, and has no hold: one press.
        engine.rules.keys.push(KeyRule { mode: None, index: 0, action: MUTE });
        assert_eq!(knob_turn(&mut engine, 0), vec![Step::Fire(MUTE)]);
    }

    #[test]
    fn two_keys_held_hold_both_and_each_lets_its_own_up() {
        let mut engine = Engine::default();
        engine.set_rules(Rules { version: 2, chords: Vec::new(), keys: vec![KeyRule { mode: None, index: 4, action: ZOOM_IN }, KeyRule { mode: None, index: 5, action: MUTE }] });
        assert_eq!(down(&mut engine, 4), vec![Step::Hold(ZOOM_IN)]);
        assert_eq!(down(&mut engine, 5), vec![Step::Hold(MUTE)]);
        // Let go in the other order than they went down: each lets up what it holds.
        assert_eq!(up(&mut engine, 5), vec![Step::Release(MUTE)]);
        assert_eq!(up(&mut engine, 4), vec![Step::Release(ZOOM_IN)]);
    }

    #[test]
    fn when_the_keyboard_goes_away_what_is_held_comes_up() {
        let mut engine = Engine::default();
        engine.set_rules(Rules { version: 2, chords: Vec::new(), keys: vec![KeyRule { mode: None, index: 4, action: ZOOM_IN }, KeyRule { mode: None, index: 5, action: MUTE }] });
        down(&mut engine, 4);
        down(&mut engine, 5);
        // The last one held first, and nothing else is left for a release to do.
        assert_eq!(engine.reset(), vec![Step::Release(MUTE), Step::Release(ZOOM_IN)]);
        assert_eq!(up(&mut engine, 4), vec![]);
        assert_eq!(engine.reset(), vec![]);
    }

    #[test]
    fn a_key_that_only_matters_to_chords_never_acts_alone() {
        let mut engine = knob_chords();
        engine.rules.keys.clear();
        assert_eq!(down(&mut engine, 2), vec![]);
        assert_eq!(up(&mut engine, 2), vec![]);
    }

    #[test]
    fn a_release_without_a_press_is_nothing() {
        let mut engine = knob_chords();
        assert_eq!(up(&mut engine, 2), vec![]);
        assert_eq!(up(&mut engine, 5), vec![]);
    }

    #[test]
    fn a_key_that_is_down_cannot_go_down_again() {
        let mut engine = knob_chords();
        engine.rules.keys.push(KeyRule { mode: None, index: 5, action: BRIGHTER });
        down(&mut engine, 5);
        assert_eq!(down(&mut engine, 5), vec![]);
    }

    #[test]
    fn two_held_keys() {
        let mut engine = Engine::default();
        engine.set_rules(Rules {
            version: 2,
            chords: [everywhere("both", &[7, 8], 0, ZOOM_IN)].concat(),
            keys: vec![KeyRule { mode: None, index: 7, action: MUTE }, KeyRule { mode: None, index: 8, action: MUTE }],
        });
        assert_eq!(down(&mut engine, 7), vec![]);
        assert_eq!(knob_turn(&mut engine, 0), vec![]);
        assert_eq!(up(&mut engine, 7), vec![Step::Fire(MUTE)]);
        assert_eq!(down(&mut engine, 7), vec![]);
        assert_eq!(down(&mut engine, 8), vec![]);
        assert_eq!(knob_turn(&mut engine, 0), vec![Step::Fire(ZOOM_IN)]);
        // Both were the chord's: neither is a mute when let go.
        assert_eq!(up(&mut engine, 7), vec![]);
        assert_eq!(up(&mut engine, 8), vec![]);
    }

    #[test]
    fn a_board_key_can_be_the_trigger() {
        let mut engine = Engine::default();
        engine.set_rules(Rules {
            version: 2,
            chords: [everywhere("tab", &[7], 3, ZOOM_OUT)].concat(),
            keys: vec![KeyRule { mode: None, index: 3, action: ZOOM_IN }, KeyRule { mode: None, index: 7, action: MUTE }],
        });
        // Tab takes part in no chord as a held key: it is its own key, down for as long as it is.
        assert_eq!(down(&mut engine, 3), vec![Step::Hold(ZOOM_IN)]);
        assert_eq!(up(&mut engine, 3), vec![Step::Release(ZOOM_IN)]);
        // Action held, then Tab: the chord, held for as long as Tab is, and neither key acts on its own.
        assert_eq!(down(&mut engine, 7), vec![]);
        assert_eq!(down(&mut engine, 3), vec![Step::Hold(ZOOM_OUT)]);
        assert_eq!(up(&mut engine, 3), vec![Step::Release(ZOOM_OUT)]);
        assert_eq!(up(&mut engine, 7), vec![]);
    }

    #[test]
    fn the_order_the_held_keys_go_down_in_does_not_matter() {
        let mut engine = Engine::default();
        engine.set_rules(Rules { version: 2, chords: [everywhere("both", &[7, 8], 0, ZOOM_IN)].concat(), keys: Vec::new() });
        down(&mut engine, 8);
        down(&mut engine, 7);
        assert_eq!(knob_turn(&mut engine, 0), vec![Step::Fire(ZOOM_IN)]);
    }

    #[test]
    fn with_two_chords_ready_the_one_with_more_keys_held_goes() {
        let mut engine = Engine::default();
        engine.set_rules(Rules {
            version: 2,
            chords: [everywhere("one", &[7], 0, ZOOM_OUT), everywhere("two", &[7, 8], 0, ZOOM_IN)].concat(),
            keys: Vec::new(),
        });
        down(&mut engine, 7);
        down(&mut engine, 8);
        assert_eq!(knob_turn(&mut engine, 0), vec![Step::Fire(ZOOM_IN)]);
    }

    #[test]
    fn a_chord_for_one_dial_position_is_live_only_there() {
        // ACTION held, the knob turned left: something else again in PLAN.
        let rules = || {
            Rules {
                version: 2,
                chords: vec![
                    chord("elsewhere@YOLO", &[7], 0, ZOOM_IN, "YOLO"),
                    chord("elsewhere@CHAT", &[7], 0, ZOOM_IN, "CHAT"),
                    chord("plan-only", &[7], 0, ZOOM_OUT, "PLAN"),
                ],
                keys: Vec::new(),
            }
        };
        // The dial's position is not known yet, and the positions do not agree: nothing goes.
        let mut engine = Engine::default();
        engine.set_rules(rules());
        down(&mut engine, 7);
        assert_eq!(knob_turn(&mut engine, 0), vec![]);
        assert!(up(&mut engine, 7).is_empty());

        let mut engine = Engine::default();
        engine.set_rules(rules());
        engine.feed(Input::Mode("PLAN".into()));
        down(&mut engine, 7);
        assert_eq!(knob_turn(&mut engine, 0), vec![Step::Fire(ZOOM_OUT)]);
        up(&mut engine, 7);

        engine.feed(Input::Mode("CHAT".into()));
        down(&mut engine, 7);
        assert_eq!(knob_turn(&mut engine, 0), vec![Step::Fire(ZOOM_IN)]);
    }

    #[test]
    fn a_chord_taken_off_the_rules_stops_going() {
        let mut engine = knob_chords();
        down(&mut engine, 2);
        engine.set_rules(Rules::default());
        assert_eq!(knob_turn(&mut engine, 0), vec![]);
        assert_eq!(up(&mut engine, 2), vec![]);
    }

    #[test]
    fn a_key_that_does_nothing_still_takes_part_in_a_chord() {
        let mut engine = Engine::default();
        engine.set_rules(Rules {
            version: 2,
            chords: [everywhere("with-it", &[5], 0, ZOOM_IN)].concat(),
            keys: vec![KeyRule { mode: None, index: 5, action: Action::Nothing }],
        });
        // On its own, pressed or let go, it does nothing.
        assert_eq!(down(&mut engine, 5), vec![]);
        assert_eq!(up(&mut engine, 5), vec![]);
        // Held, it is a key like any other.
        down(&mut engine, 5);
        assert_eq!(knob_turn(&mut engine, 0), vec![Step::Fire(ZOOM_IN)]);
        assert_eq!(up(&mut engine, 5), vec![]);
    }

    #[test]
    fn forgetting_the_keys_leaves_nothing_to_act_on() {
        let mut engine = knob_chords();
        down(&mut engine, 2);
        engine.reset();
        assert_eq!(up(&mut engine, 2), vec![]);
        assert_eq!(knob_turn(&mut engine, 0), vec![]);
        // Once the keyboard is back it starts clean.
        assert_eq!(down(&mut engine, 2), vec![]);
        assert_eq!(up(&mut engine, 2), vec![Step::Fire(MUTE)]);
    }

    /// New is the Mac's `fn` key, and two chords try to be made with it.
    fn fn_key_engine() -> Engine {
        Engine {
            rules: Rules {
                version: 2,
                chords: [everywhere("fn-held", &[4], 0, ZOOM_IN), everywhere("fn-triggers", &[7], 4, ZOOM_OUT)].concat(),
                keys: vec![KeyRule { mode: None, index: 4, action: FN_KEY }],
            },
            ..Engine::default()
        }
    }

    #[test]
    fn a_key_that_is_the_fn_key_holds_fn_while_it_is_down() {
        let mut engine = fn_key_engine();
        assert_eq!(down(&mut engine, 4), vec![Step::FnDown]);
        // However long it is held, nothing else goes off.
        assert_eq!(knob_turn(&mut engine, 0), vec![]);
        assert_eq!(up(&mut engine, 4), vec![Step::FnUp]);
        // The next press starts over.
        assert_eq!(down(&mut engine, 4), vec![Step::FnDown]);
        assert_eq!(up(&mut engine, 4), vec![Step::FnUp]);
    }

    #[test]
    fn the_fn_key_is_no_chord_key() {
        let mut engine = fn_key_engine();
        // Held: the chord it used to be part of does not go.
        down(&mut engine, 4);
        assert_eq!(knob_turn(&mut engine, 0), vec![]);
        assert_eq!(up(&mut engine, 4), vec![Step::FnUp]);
        // Pressed last: it is only the `fn` key, not what sets a chord off.
        down(&mut engine, 7);
        assert_eq!(down(&mut engine, 4), vec![Step::FnDown]);
        assert_eq!(up(&mut engine, 4), vec![Step::FnUp]);
        assert_eq!(up(&mut engine, 7), vec![]);
    }

    #[test]
    fn when_the_keyboard_goes_away_the_fn_key_comes_up() {
        let mut engine = fn_key_engine();
        down(&mut engine, 4);
        assert_eq!(engine.reset(), vec![Step::FnUp]);
        // The release that never came is nothing.
        assert_eq!(up(&mut engine, 4), vec![]);
        assert_eq!(engine.reset(), vec![]);
    }

    #[test]
    fn a_turn_can_scroll_and_a_held_key_scrolls_while_it_is_down() {
        let scroll = |direction| Action::Scroll { direction, target: ScrollTarget::Window, speed: ScrollSpeed::Fast };
        let mut engine = Engine::default();
        engine.set_rules(Rules {
            version: 5,
            chords: vec![chord("fast", &[7], 0, scroll(ScrollDirection::Up), "CHAT")],
            keys: vec![
                KeyRule { mode: Some("CHAT".into()), index: 0, action: scroll(ScrollDirection::Down) },
                KeyRule { mode: Some("CHAT".into()), index: 6, action: scroll(ScrollDirection::Down) },
            ],
        });
        engine.feed(Input::Mode("CHAT".into()));
        // A turn is over at once: one scroll for each, as many times as it is turned.
        assert_eq!(knob_turn(&mut engine, 0), vec![Step::Fire(scroll(ScrollDirection::Down))]);
        assert_eq!(knob_turn(&mut engine, 0), vec![Step::Fire(scroll(ScrollDirection::Down))]);
        // A key that can be held goes down and comes up with the key, as any other does: what is down is its scrolling.
        assert_eq!(down(&mut engine, 6), vec![Step::Hold(scroll(ScrollDirection::Down))]);
        assert_eq!(up(&mut engine, 6), vec![Step::Release(scroll(ScrollDirection::Down))]);
        // ACTION held, the knob turned: the chord, once per turn, and ACTION's own action does not go off.
        down(&mut engine, 7);
        assert_eq!(knob_turn(&mut engine, 0), vec![Step::Fire(scroll(ScrollDirection::Up))]);
        assert_eq!(up(&mut engine, 7), vec![]);
        // While selecting, a scroll is still a scroll: only arrows take Shift.
        engine.rules.keys.push(KeyRule { mode: Some("CHAT".into()), index: 4, action: Action::ToggleSelection });
        assert_eq!(down(&mut engine, 4), vec![Step::Selection(true)]);
        assert_eq!(knob_turn(&mut engine, 0), vec![Step::Fire(scroll(ScrollDirection::Down))]);
    }

    #[test]
    fn it_takes_the_rules_as_they_come_off_the_file() {
        let mut engine = Engine::default();
        engine.set_rules(Rules::parse(r#"{"version":2,"chords":[{"id":"a","held":[2],"trigger":0,"action":{"kind":"shortcut","mods":256,"usage":59},"modes":null}],"keys":[]}"#).unwrap());
        down(&mut engine, 2);
        assert_eq!(knob_turn(&mut engine, 0), vec![Step::Fire(BRIGHTER)]);
    }
}
