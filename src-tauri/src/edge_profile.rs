//! Temporary application profile. The normal engine keeps the physical dial;
//! this profile never writes to it or to the user's configuration.
use crate::engine::{Engine, Input, Step};
use crate::rules::{Action, Rules, holdable};
use std::collections::BTreeSet;

const TAB: u8 = 3;
const NEW: u8 = 4;
const ACTION: u8 = 7;
const NEW_TAB: Action = Action::Shortcut { mods: 0x08, usage: 0x17 };
const NEXT: Action = Action::Shortcut { mods: 0x0c, usage: 0x4f };
const PREVIOUS: Action = Action::Shortcut { mods: 0x0c, usage: 0x50 };

#[cfg(target_os = "macos")]
pub fn frontmost() -> bool {
    objc2::rc::autoreleasepool(|_| {
        objc2_app_kit::NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .and_then(|app| app.bundleIdentifier())
            .is_some_and(|id| id.to_string() == "com.microsoft.edgemac")
    })
}

#[cfg(not(target_os = "macos"))]
pub fn frontmost() -> bool { false }

#[derive(Default)]
pub struct EdgeProfile {
    // Controls outside the browser shortcuts use the current dial position.
    shared: Engine,
    down: BTreeSet<u8>,
    used_action: bool,
}

impl EdgeProfile {
    pub fn set_rules(&mut self, mut rules: Rules) -> Vec<Step> {
        let reserved = |key: u8| matches!(key, TAB | NEW | ACTION);
        // Keep ACTION's configured solo action for presses without TAB.
        rules.keys.retain(|r| !matches!(r.index, TAB | NEW));
        rules.chords.retain(|r| r.modes.is_none() && !reserved(r.trigger) && !r.held.iter().copied().any(reserved));
        self.shared.set_rules(rules)
    }

    pub fn reset(&mut self) -> Vec<Step> {
        self.down.clear();
        self.used_action = false;
        self.shared.reset()
    }

    /// Whether a key that can be held is down right now.
    pub fn holding(&self) -> bool {
        self.down.iter().any(|key| holdable(*key)) || self.shared.holding()
    }

    pub fn feed(&mut self, input: Input) -> Vec<Step> {
        let Input::Key { index, pressed } = input else {
            if self.down.contains(&ACTION) {
                self.used_action = true;
            }
            return self.shared.feed(input);
        };
        if !matches!(index, TAB | NEW | ACTION) {
            return self.shared.feed(input);
        }
        // Send a single complete keystroke per press. Never leave Command
        // down or start a repeat thread for a browser command.
        if pressed {
            if !self.down.insert(index) {
                return Vec::new();
            }
            match index {
                NEW => vec![Step::Fire(NEW_TAB)],
                TAB if self.down.contains(&ACTION) => {
                    self.used_action = true;
                    vec![Step::Fire(PREVIOUS)]
                }
                TAB => vec![Step::Fire(NEXT)],
                _ => {
                    self.used_action = false;
                    Vec::new()
                }
            }
        } else {
            if self.down.remove(&index) && index == ACTION && !self.used_action {
                let solo = self.shared.solo_action(ACTION).filter(|action| !action.is_fn_alone());
                if let Some(action @ (Action::Shortcut { .. } | Action::Media { .. })) = solo {
                    return vec![Step::Fire(action)];
                }
            }
            Vec::new()
        }
    }
}

/// Keep the application experiment outside the normal rules engine. Feed the
/// physical dial even while the temporary layer owns key events.
#[derive(Default)]
pub struct Profiles {
    physical: Engine,
    edge: EdgeProfile,
    pub in_edge: bool,
}

impl Profiles {
    pub fn set_rules(&mut self, rules: Rules) -> Vec<Step> {
        let edge = self.edge.set_rules(rules.clone());
        let physical = self.physical.set_rules(rules);
        if self.in_edge { edge } else { physical }
    }

    pub fn switch(&mut self, edge: bool) -> Option<Vec<Step>> {
        if edge == self.in_edge { return None; }
        let release = self.reset();
        self.in_edge = edge;
        Some(release)
    }

    pub fn feed(&mut self, input: Input) -> Vec<Step> {
        if matches!(input, Input::Key { .. }) {
            return if self.in_edge { self.edge.feed(input) } else { self.physical.feed(input) };
        }
        let edge = self.edge.feed(input.clone());
        let physical = self.physical.feed(input);
        if self.in_edge { edge } else { physical }
    }

    pub fn reset(&mut self) -> Vec<Step> {
        if self.in_edge { self.edge.reset() } else { self.physical.reset() }
    }

    /// Whether a key that can be held is down right now, on the layer that owns the keys.
    pub fn holding(&self) -> bool {
        if self.in_edge { self.edge.holding() } else { self.physical.holding() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(index: u8, pressed: bool) -> Input { Input::Key { index, pressed } }

    #[test]
    fn temporary_mode_tracks_dial_and_does_not_leak_across_apps() {
        let mut profiles = Profiles::default();
        profiles.set_rules(Rules::parse(r#"{"keys":[
            {"index":3,"mode":"YOLO","action":{"kind":"shortcut","mods":0,"usage":43}},
            {"index":3,"mode":"PLAN","action":{"kind":"media","usage":226}}
        ]}"#).unwrap());
        profiles.feed(Input::Mode("YOLO".into()));
        let tab = Action::Shortcut { mods: 0, usage: 43 };
        assert_eq!(profiles.feed(key(TAB, true)), [Step::Hold(tab)]);
        assert_eq!(profiles.switch(true), Some(vec![Step::Release(tab)]));
        assert!(profiles.feed(key(TAB, false)).is_empty());
        for mode in ["YOLO", "CHAT", "PLAN"] {
            profiles.feed(Input::Mode(mode.into()));
            assert_eq!(profiles.feed(key(TAB, true)), [Step::Fire(NEXT)]);
            profiles.feed(key(TAB, false));
        }
        profiles.feed(key(ACTION, true));
        assert_eq!(profiles.switch(false), Some(vec![]));
        assert!(profiles.feed(key(ACTION, false)).is_empty());
        assert_eq!(profiles.feed(key(TAB, true)), [Step::Hold(Action::Media { usage: 226 })]);
    }

    #[test]
    fn new_and_tab_are_one_shot_and_action_can_reverse_repeatedly() {
        let mut edge = EdgeProfile::default();
        edge.set_rules(Rules::parse(r#"{"keys":[{"index":7,"action":{"kind":"shortcut","mods":0,"usage":44}}]}"#).unwrap());
        for (index, expected) in [(NEW, NEW_TAB), (TAB, NEXT)] {
            assert_eq!(edge.feed(key(index, true)), [Step::Fire(expected)]);
            assert!(edge.feed(key(index, true)).is_empty());
            assert!(edge.feed(key(index, false)).is_empty());
        }
        assert!(edge.feed(key(ACTION, true)).is_empty());
        for _ in 0..3 {
            assert_eq!(edge.feed(key(TAB, true)), [Step::Fire(PREVIOUS)]);
            assert!(edge.feed(key(TAB, false)).is_empty());
        }
        assert!(edge.feed(key(ACTION, false)).is_empty());
        assert_eq!(edge.feed(key(TAB, true)), [Step::Fire(NEXT)]);
    }

    #[test]
    fn leaving_edge_cancels_pending_keys_and_keeps_only_shared_mappings() {
        let mut edge = EdgeProfile::default();
        edge.set_rules(Rules::parse(r#"{"keys":[{"index":0,"action":{"kind":"shortcut","mods":0,"usage":82}},
          {"index":0,"mode":"CHAT","action":{"kind":"nothing"}},
          {"index":7,"action":{"kind":"shortcut","mods":0,"usage":44}}]}"#).unwrap());
        edge.feed(key(ACTION, true));
        edge.reset();
        assert!(edge.feed(key(ACTION, false)).is_empty());
        assert_eq!(edge.feed(key(0, true)), [Step::Fire(Action::Shortcut { mods: 0, usage: 82 })]);
        assert_eq!(edge.feed(key(TAB, true)), [Step::Fire(NEXT)]);
    }

    #[test]
    fn the_edge_navigation_keys_stay_fixed_while_other_actions_follow_the_dial() {
        let mut profiles = Profiles::default();
        profiles.set_rules(Rules::parse(r#"{"version":3,"keys":[
            {"index":0,"mode":"YOLO","action":{"kind":"shortcut","mods":0,"usage":82}},
            {"index":0,"mode":"CHAT","action":{"kind":"nothing"}},
            {"index":7,"mode":"CHAT","action":{"kind":"shortcut","mods":0,"usage":44}}
        ]}"#).unwrap());
        profiles.feed(Input::Mode("YOLO".into()));
        profiles.switch(true);
        assert_eq!(profiles.feed(key(0, true)), [Step::Fire(Action::Shortcut { mods: 0, usage: 82 })]);
        profiles.feed(key(0, false));
        profiles.feed(Input::Mode("CHAT".into()));
        assert!(profiles.feed(key(0, true)).is_empty());
        assert_eq!(profiles.feed(key(TAB, true)), [Step::Fire(NEXT)]);
        profiles.feed(key(ACTION, true));
        assert_eq!(profiles.feed(key(ACTION, false)), [Step::Fire(Action::Shortcut { mods: 0, usage: 44 })]);
    }
}
