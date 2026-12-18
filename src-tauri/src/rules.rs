//! What Alan does on this Mac on the keyboard's behalf: the chords, and the
//! single keys the app presses itself. The window owns the file and its shape
//! (`src/device/protocol.ts`); this side only reads it — and drops whatever it
//! cannot make sense of, rather than acting on it.

use serde::{Deserialize, Serialize};

use crate::dial::Mode;

/// The `fn` bit of [`Action::Shortcut`]`::mods`. It is no HID modifier: the
/// keyboard has no code for it, so only Alan can press it.
pub const FN: u16 = 0x100;

/// Everything [`Action::Shortcut`]`::mods` may hold: eight HID modifier bits and [`FN`].
const MOD_BITS: u16 = 0xff | FN;
const INDEPENDENT_KEY_MODES_VERSION: u32 = 3;

/// Keys that can be held down: the knob push, the voice key, ACTION, ENTER, TAB, NEW, ESC.
pub fn holdable(key: u8) -> bool {
    (2..=8).contains(&key)
}

/// Keys that are ever pressed as far as Alan can see: 0–10. The middle dial
/// position (11, CHAT) is only ever derived from a release, so nothing can hang on it.
pub fn can_press(key: u8) -> bool {
    key <= 10
}

/// Keys that can set a chord off: the two knob turns and everything holdable.
pub fn can_trigger(key: u8) -> bool {
    key <= 8
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    ToggleSelection,
    HoldSelection,
    /// `mods` holds the keyboard's modifier bits plus [`FN`]; `usage` is a
    /// keyboard-page usage (0x04 A … 0x52 ↓), or 0 for `fn` on its own.
    Shortcut { mods: u16, usage: u16 },
    /// A consumer-page usage, e.g. 0xE2 mute.
    Media { usage: u16 },
    /// Nothing at all: a key mapped to nothing. Only a key on its own can do
    /// nothing — a chord that does nothing is no chord.
    Nothing,
}

impl Action {
    /// `fn` and nothing else: the board key it is bound to is the Mac's `fn`
    /// key. A tap of it changes the input source; held, it holds `fn` down,
    /// which is what an input method can listen for (speech while held).
    pub fn is_fn_alone(&self) -> bool {
        matches!(self, Action::Shortcut { mods, usage: 0 } if *mods == FN)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChordRule {
    pub id: String,
    /// Held while `trigger` goes down: one or two keys.
    pub held: Vec<u8>,
    pub trigger: u8,
    pub action: Action,
    /// Dial positions this chord is live in; `None` = every one.
    pub modes: Option<Vec<String>>,
}

/// A key whose action Alan presses itself. The keyboard keeps such a key on
/// its factory code: the system ignores that code, and Alan sees the key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyRule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    pub index: u8,
    pub action: Action,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub version: u32,
    pub chords: Vec<ChordRule>,
    pub keys: Vec<KeyRule>,
}

impl Rules {
    /// The file as the window wrote it, with anything unusable left out.
    pub fn parse(text: &str) -> Result<Rules, String> {
        let rules: Rules = serde_json::from_str(text).map_err(|error| error.to_string())?;
        Ok(rules.tidied())
    }

    pub fn tidied(mut self) -> Rules {
        // One rule per key and scope: a later entry replaces an earlier one.
        let mut keys: Vec<KeyRule> = Vec::new();
        for rule in self.keys.drain(..) {
            if rule.mode.as_deref().is_some_and(|m| Mode::named(m).is_none()) || !can_press(rule.index) || !valid_key_action(rule.index, &rule.action) {
                continue;
            }
            keys.retain(|kept| kept.index != rule.index || kept.mode != rule.mode);
            keys.push(rule);
        }
        let is_fn_key = |key: u8| {
            if self.version >= INDEPENDENT_KEY_MODES_VERSION {
                return key_action(&keys, self.version, key, None).is_some_and(|action| action.is_fn_alone());
            }
            keys.iter().any(|rule| rule.index == key && rule.mode.is_none() && rule.action.is_fn_alone())
                && !keys.iter().any(|rule| rule.index == key && rule.mode.is_some() && !rule.action.is_fn_alone())
        };
        // A key that is the Mac's `fn` key is held down as `fn`, so no chord can be made with it.
        self.chords.retain(|rule| {
            let mut held = rule.held.clone();
            held.sort_unstable();
            held.dedup();
            (1..=2).contains(&held.len())
                && held.iter().all(|key| holdable(*key))
                && can_trigger(rule.trigger)
                && !held.contains(&rule.trigger)
                && !(held.iter().chain(std::iter::once(&rule.trigger)).any(|key| is_fn_key(*key)))
                && valid_key_action(rule.trigger, &rule.action)
                && !matches!(rule.action, Action::Nothing)
                && valid_modes(&rule.modes)
        });
        for rule in &mut self.chords {
            rule.held.sort_unstable();
            rule.held.dedup();
        }
        self.keys = keys;
        self
    }

    /// Whether a rule scoped to `modes` is live in `mode`. A rule for every
    /// position is live everywhere; one for a single position is not assumed
    /// live until the dial's position is known.
    pub fn in_mode(modes: &Option<Vec<String>>, mode: Option<&str>) -> bool {
        match (modes, mode) {
            (Some(scoped), Some(current)) => scoped.iter().any(|name| name == current),
            (Some(_), None) => false,
            (None, _) => true,
        }
    }

    /// What a key does on its own, if Alan is the one pressing it.
    pub fn key_action(&self, index: u8, mode: Option<&str>) -> Option<Action> {
        key_action(&self.keys, self.version, index, mode)
    }

    /// Whether this key is the Mac's `fn` key: pressed by Alan, as `fn` on its own.
    pub fn is_fn_key(&self, key: u8, mode: Option<&str>) -> bool {
        self.key_action(key, mode).is_some_and(|action| action.is_fn_alone())
    }

    /// What a key does when pressed on its own and let go, if that is something.
    pub fn solo_action(&self, index: u8, mode: Option<&str>) -> Option<Action> {
        self.key_action(index, mode).filter(|action| !matches!(action, Action::Nothing))
    }

    /// Whether `key` is held in any chord. Such a key has to wait before it
    /// acts on its own, to give a chord the chance to go first.
    pub fn is_held_in_a_chord(&self, key: u8, mode: Option<&str>) -> bool {
        self.chords.iter().any(|rule| rule.held.contains(&key) && Self::in_mode(&rule.modes, mode))
    }
}

fn key_action(keys: &[KeyRule], version: u32, index: u8, mode: Option<&str>) -> Option<Action> {
    let in_mode = |mode| {
        keys.iter()
            .find(|rule| rule.index == index && rule.mode.as_deref() == mode)
            .map(|rule| rule.action)
    };
    if version < INDEPENDENT_KEY_MODES_VERSION {
        return in_mode(mode).or_else(|| in_mode(None));
    }
    if index > 8 {
        // The dial endpoints are physical controls with one action each.
        return in_mode(None);
    }
    if mode.is_some() {
        return in_mode(mode);
    }
    // Until the dial is known, an action is usable only if all three agree.
    let action = in_mode(Some(Mode::Yolo.name()))?;
    [Mode::Chat, Mode::Plan]
        .into_iter()
        .all(|position| in_mode(Some(position.name())) == Some(action))
        .then_some(action)
}

/// What a key on its own may do: something, or nothing at all.
fn valid_key_action(index: u8, action: &Action) -> bool {
    match *action {
        Action::HoldSelection => holdable(index),
        Action::ToggleSelection | Action::Nothing => true,
        // `fn` on its own is a whole action; every other shortcut needs a main key.
        Action::Shortcut { mods, usage } => mods & !MOD_BITS == 0 && (usage != 0 || mods == FN),
        Action::Media { usage } => usage != 0,
    }
}

fn valid_modes(modes: &Option<Vec<String>>) -> bool {
    modes.as_ref().map_or(true, |names| !names.is_empty() && names.iter().all(|name| Mode::named(name).is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZAP: Action = Action::Shortcut { mods: 0, usage: 0x2d };

    fn chord(id: &str, held: &[u8], trigger: u8, action: Action, modes: Option<&[&str]>) -> ChordRule {
        ChordRule {
            id: id.to_string(),
            held: held.to_vec(),
            trigger,
            action,
            modes: modes.map(|names| names.iter().map(|name| name.to_string()).collect()),
        }
    }

    fn key_rule(index: u8, action: Action) -> KeyRule {
        KeyRule { index, action, mode: None }
    }

    fn ids(rules: &Rules) -> Vec<&str> {
        rules.chords.iter().map(|rule| rule.id.as_str()).collect()
    }

    #[test]
    fn hold_selection_requires_a_physical_release() {
        let rules = Rules::parse(r#"{"version":2,"keys":[
            {"index":2,"action":{"kind":"hold_selection"}},
            {"index":1,"action":{"kind":"hold_selection"}},
            {"index":9,"action":{"kind":"hold_selection"}}],
            "chords":[{"id":"ok","held":[3],"trigger":7,"action":{"kind":"hold_selection"},"modes":null},
            {"id":"turn","held":[3],"trigger":0,"action":{"kind":"hold_selection"},"modes":null}]}"#).unwrap();
        assert_eq!(rules.keys, [key_rule(2, Action::HoldSelection)]);
        assert_eq!(ids(&rules), ["ok"]);
        assert_eq!(rules.chords[0].action, Action::HoldSelection);
    }

    #[test]
    fn selection_switch_round_trips() {
        let text = r#"{"version":2,"keys":[{"index":2,"action":{"kind":"toggle_selection"}}],
            "chords":[{"id":"select","held":[7],"trigger":8,"action":{"kind":"toggle_selection"},"modes":null}]}"#;
        let rules = Rules::parse(text).unwrap();
        assert_eq!(rules.key_action(2, None), Some(Action::ToggleSelection));
        assert_eq!(rules.chords[0].action, Action::ToggleSelection);
        assert_eq!(serde_json::to_value(&rules).unwrap(), serde_json::from_str::<serde_json::Value>(text).unwrap());
    }

    #[test]
    fn the_window_s_shape_is_read() {
        let text = r#"{
            "version": 2,
            "chords": [
                {"id": "a", "held": [2], "trigger": 0, "action": {"kind": "shortcut", "mods": 256, "usage": 190}, "modes": null},
                {"id": "b", "held": [7], "trigger": 1, "action": {"kind": "media", "usage": 226}, "modes": ["PLAN"]}
            ],
            "keys": [{"index": 5, "action": {"kind": "media", "usage": 233}, "modes": null}]
        }"#;
        let rules = Rules::parse(text).unwrap();
        assert_eq!(rules.version, 2);
        assert_eq!(rules.chords.len(), 2);
        assert_eq!(rules.chords[0].action, Action::Shortcut { mods: FN, usage: 190 });
        assert_eq!(rules.chords[1].modes.as_deref(), Some(&["PLAN".to_string()][..]));
        assert_eq!(rules.keys, vec![key_rule(5, Action::Media { usage: 233 })]);
    }

    #[test]
    fn a_file_from_before_single_keys_existed_still_loads() {
        let rules = Rules::parse(
            r#"{"version":1,"chords":[{"id":"a","held":[2],"trigger":0,"action":{"kind":"media","usage":233},"modes":null}]}"#,
        )
        .unwrap();
        assert!(rules.keys.is_empty());
        assert_eq!(ids(&rules), ["a"]);
    }

    #[test]
    fn nothing_yet_is_no_rules() {
        assert!(Rules::parse("").is_err());
        assert!(Rules::parse("not json").is_err());
        assert_eq!(Rules::parse("{}").unwrap(), Rules::default());
        // serde also takes a list; an empty one is simply no rules.
        assert_eq!(Rules::parse("[]").unwrap(), Rules::default());
    }

    #[test]
    fn chords_that_cannot_work_are_dropped() {
        let no_usage = Action::Shortcut { mods: 0, usage: 0 };
        let rules = Rules {
            version: 2,
            chords: vec![
                chord("no-held", &[], 0, ZAP, None),
                chord("three-held", &[2, 3, 4], 0, ZAP, None),
                chord("turn-held", &[0, 2], 1, ZAP, None),
                chord("dial-held", &[9, 2], 1, ZAP, None),
                chord("dial-trigger", &[2], 9, ZAP, None),
                chord("both-ways", &[2, 7], 7, ZAP, None),
                chord("bad-mode", &[2], 0, ZAP, Some(&["YOLO", "NOPE"])),
                chord("empty-mode", &[2], 0, ZAP, Some(&[])),
                chord("no-usage", &[2], 0, no_usage, None),
                chord("ok", &[2, 7], 0, ZAP, None),
                chord("ok-scoped", &[2], 0, ZAP, Some(&["CHAT"])),
            ],
            keys: Vec::new(),
        };
        assert_eq!(ids(&rules.tidied()), ["ok", "ok-scoped"]);
    }

    #[test]
    fn a_key_may_do_nothing_but_no_chord_can() {
        let rules = Rules {
            version: 2,
            chords: vec![chord("nothing", &[2], 0, Action::Nothing, None), chord("ok", &[2], 0, ZAP, None)],
            keys: vec![key_rule(4, Action::Nothing), key_rule(11, Action::Nothing)],
        };
        let kept = rules.tidied();
        assert_eq!(ids(&kept), ["ok"]);
        assert_eq!(kept.keys, vec![key_rule(4, Action::Nothing)]);
        assert_eq!(kept.solo_action(4, None), None);
    }

    #[test]
    fn fn_on_its_own_is_a_whole_action() {
        let fn_alone = Action::Shortcut { mods: FN, usage: 0 };
        let rules = Rules {
            version: 2,
            chords: vec![
                chord("fn-tap", &[2], 0, fn_alone, None),
                // `fn` and something else, with nothing to press: not a whole action.
                chord("fn-and-shift", &[2], 0, Action::Shortcut { mods: FN | 0x02, usage: 0 }, None),
                chord("shift-only", &[2], 0, Action::Shortcut { mods: 0x02, usage: 0 }, None),
            ],
            keys: vec![key_rule(4, fn_alone), key_rule(5, Action::Shortcut { mods: 0x08, usage: 0 })],
        };
        let kept = rules.tidied();
        assert_eq!(ids(&kept), ["fn-tap"]);
        assert_eq!(kept.keys, vec![key_rule(4, fn_alone)]);
    }

    #[test]
    fn no_chord_is_made_with_the_fn_key() {
        let rules = Rules {
            version: 2,
            chords: vec![
                chord("fn-held", &[2, 4], 0, ZAP, None),
                chord("fn-triggers", &[7], 4, ZAP, None),
                chord("ok", &[7], 3, ZAP, None),
            ],
            keys: vec![key_rule(4, Action::Shortcut { mods: FN, usage: 0 })],
        };
        let kept = rules.tidied();
        assert_eq!(ids(&kept), ["ok"]);
        assert!(kept.is_fn_key(4, None) && !kept.is_fn_key(7, None));
    }

    #[test]
    fn held_keys_are_sorted_so_their_order_does_not_matter() {
        let rules = Rules { version: 2, chords: vec![chord("a", &[8, 2, 8], 0, ZAP, None)], keys: Vec::new() };
        assert_eq!(rules.tidied().chords[0].held, [2, 8]);
    }

    #[test]
    fn single_keys_keep_one_rule_per_key_and_never_the_chat_position() {
        let rules = Rules {
            version: 2,
            chords: Vec::new(),
            keys: vec![key_rule(3, ZAP), key_rule(11, ZAP), key_rule(12, ZAP), key_rule(4, Action::Media { usage: 0 }), key_rule(3, Action::Media { usage: 233 })],
        };
        let kept: Vec<_> = rules.tidied().keys.iter().map(|rule| (rule.index, rule.action)).collect();
        assert_eq!(kept, [(3, Action::Media { usage: 233 })]);
    }

    #[test]
    fn a_rule_scoped_to_a_dial_position_is_live_only_there() {
        let scoped = Some(vec!["PLAN".to_string(), "YOLO".to_string()]);
        assert!(Rules::in_mode(&scoped, Some("PLAN")));
        assert!(!Rules::in_mode(&scoped, Some("CHAT")));
        // Nothing is known about the dial yet: not assumed live either way.
        assert!(!Rules::in_mode(&scoped, None));
        assert!(Rules::in_mode(&None, Some("CHAT")));
        assert!(Rules::in_mode(&None, None));
    }

    #[test]
    fn independent_single_key_settings_use_only_the_selected_position() {
        let rules = Rules::parse(r#"{"version":3,"keys":[
            {"index":5,"mode":"YOLO","action":{"kind":"shortcut","mods":0,"usage":42}},
            {"index":5,"mode":"CHAT","action":{"kind":"nothing"}},
            {"index":4,"mode":"YOLO","action":{"kind":"media","usage":233}},
            {"index":4,"mode":"CHAT","action":{"kind":"media","usage":233}},
            {"index":4,"mode":"PLAN","action":{"kind":"media","usage":233}},
            {"index":9,"action":{"kind":"media","usage":226}}
        ]}"#).unwrap();
        assert_eq!(rules.key_action(5, Some("YOLO")), Some(Action::Shortcut { mods: 0, usage: 42 }));
        assert_eq!(rules.key_action(5, Some("CHAT")), Some(Action::Nothing));
        assert_eq!(rules.key_action(5, Some("PLAN")), None);
        assert_eq!(rules.key_action(5, None), None);
        assert_eq!(rules.key_action(4, None), Some(Action::Media { usage: 233 }));
        assert_eq!(rules.key_action(9, Some("YOLO")), Some(Action::Media { usage: 226 }));
    }

    #[test]
    fn what_the_board_s_keys_can_do() {
        assert!(holdable(2) && holdable(8));
        assert!(!holdable(1) && !holdable(9));
        assert!(can_trigger(0) && can_trigger(8));
        assert!(!can_trigger(9));
        assert!(can_press(10));
        assert!(!can_press(11));
    }
}
