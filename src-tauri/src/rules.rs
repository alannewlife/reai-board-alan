//! What Alan does on this Mac on the keyboard's behalf: the chords, and the
//! single keys the app presses itself. The window owns the file and its shape
//! (`src/device/protocol.ts`); this side only reads it — and drops whatever it
//! cannot make sense of, rather than acting on it.
//!
//! Besides the default rules the file holds the application profiles
//! ([`Profile`]), each with only what it sets itself; [`Saved`] is the whole file.

use serde::{Deserialize, Deserializer, Serialize};

use crate::dial::Mode;

/// The `fn` bit of [`Action::Shortcut`]`::mods`. It is no HID modifier: the
/// keyboard has no code for it, so only Alan can press it.
pub const FN: u16 = 0x100;

/// Everything [`Action::Shortcut`]`::mods` may hold: eight HID modifier bits and [`FN`].
const MOD_BITS: u16 = 0xff | FN;
pub(crate) const INDEPENDENT_KEY_MODES_VERSION: u32 = 3;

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

/// Which way an [`Action::Scroll`] moves what it scrolls. "Down" is towards
/// the end of the page, whatever way this Mac's own wheel is set to turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrollDirection {
    Up,
    Down,
}

/// What an [`Action::Scroll`] scrolls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrollTarget {
    /// Whatever is under the pointer, as a wheel on a mouse does.
    Pointer,
    /// The window in front, where a page's body usually is (`executor.rs`),
    /// wherever the pointer is: the hand never leaves the knob for the mouse.
    Window,
}

/// How far one turn of an [`Action::Scroll`] goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrollSpeed {
    Slow,
    Normal,
    Fast,
}

impl ScrollSpeed {
    /// How far one turn goes, in points on the screen.
    pub fn points(self) -> i32 {
        match self {
            Self::Slow => 40,
            Self::Normal => 100,
            Self::Fast => 300,
        }
    }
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
    /// One turn of a wheel, sent from the Mac: a knob turned to read on. A
    /// turn of the knob is one scroll; a key held down keeps scrolling until
    /// it is let go, the way a held key repeats.
    Scroll { direction: ScrollDirection, target: ScrollTarget, speed: ScrollSpeed },
    /// Nothing at all: a key mapped to nothing. Only a key on its own can do
    /// nothing — a chord that does nothing is no chord, except where a
    /// profile switched one off ([`Profile::chords`]).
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

/// One chord, as every chord is since file version 5: live in one dial
/// position, the way a key's own setting is. A chord for several positions is
/// several rules, each with its own action — and each to be changed, removed
/// or given back to the default rules on its own. A chord the file still
/// describes the old way, by the positions it was live in, is split into
/// those rules as it is read ([`chords_from_file`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ChordRule {
    pub id: String,
    /// Held while `trigger` goes down: one or two keys.
    pub held: Vec<u8>,
    pub trigger: u8,
    pub action: Action,
    /// The dial position this chord is live in.
    pub mode: Mode,
}

/// A chord as the file has it: `mode`, the one position it is live in; or,
/// from before positions were told apart, `modes` — the positions it was
/// live in, or `null` for every one.
#[derive(Deserialize)]
struct ChordAsSaved {
    id: String,
    held: Vec<u8>,
    trigger: u8,
    action: Action,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    modes: Option<Vec<String>>,
}

impl ChordAsSaved {
    /// The rules this chord is: one for each position it is live in. A chord
    /// for one position keeps its id, so a profile's chord of a default one's
    /// id still takes its place there; one for several is given
    /// `<id>@<position>` each. Nothing, when what was said is not a position.
    fn rules(self) -> Vec<ChordRule> {
        let positions: Vec<Mode> = match (&self.mode, &self.modes) {
            (Some(mode), _) => Mode::named(mode).into_iter().collect(),
            // Every position was said by saying nothing.
            (None, None) => [Mode::Yolo, Mode::Chat, Mode::Plan].to_vec(),
            (None, Some(names)) => {
                let mut said = Vec::new();
                for name in names {
                    // A list with a position nobody knows in it, or none at all, is no chord.
                    match Mode::named(name) {
                        Some(mode) if !said.contains(&mode) => said.push(mode),
                        Some(_) => {}
                        None => return Vec::new(),
                    }
                }
                // In the dial's order, whatever order they were said in.
                [Mode::Yolo, Mode::Chat, Mode::Plan].into_iter().filter(|mode| said.contains(mode)).collect()
            }
        };
        let one = positions.len() == 1;
        positions
            .into_iter()
            .map(|mode| {
                let id = if one { self.id.clone() } else { format!("{}@{}", self.id, mode.name()) };
                ChordRule { id, held: self.held.clone(), trigger: self.trigger, action: self.action.clone(), mode }
            })
            .collect()
    }
}

/// The chords of a file, each in as many rules as it has positions.
fn chords_from_file<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<ChordRule>, D::Error> {
    let saved = Vec::<ChordAsSaved>::deserialize(deserializer)?;
    Ok(saved.into_iter().flat_map(ChordAsSaved::rules).collect())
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
    #[serde(deserialize_with = "chords_from_file")]
    pub chords: Vec<ChordRule>,
    pub keys: Vec<KeyRule>,
}

/// One application profile as the window saved it: only what it sets itself.
/// Whatever a profile does not set, it takes from the default rules, and goes
/// on taking it as those are changed (`profiles.rs`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Bundle identifiers of the apps it is for, as macOS tells them apart.
    pub apps: Vec<String>,
    /// Whether the keyboard switches to it by itself when one of its apps is
    /// in front. Off, the profile is only looked at and edited on the home page.
    #[serde(default = "switches_by_itself")]
    pub enabled: bool,
    /// What the window draws it in, that it be told from the other profiles
    /// and from the default rules at a glance. Kept as it was said; nothing
    /// here looks at it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// What the profile sets itself. A chord that does nothing — `Action::Nothing` —
    /// is one the person switched off in this profile: it holds the default
    /// rules' chord made the same way back, and goes no further than `profiles.rs`.
    #[serde(deserialize_with = "chords_from_file")]
    pub chords: Vec<ChordRule>,
    pub keys: Vec<KeyRule>,
}

/// A profile switches by itself unless the window said it does not.
fn switches_by_itself() -> bool {
    true
}

/// Everything in the file the window writes: the default rules, and the
/// profiles that differ from them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    #[serde(flatten)]
    pub rules: Rules,
    /// Empty until the person makes one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<Profile>,
}

impl Saved {
    /// The file as the window wrote it, with anything unusable left out.
    pub fn parse(text: &str) -> Result<Saved, String> {
        let saved = match serde_json::from_str::<Saved>(text) {
            Ok(saved) => saved,
            // A bare set of rules — `[]`, as a file with nothing in it could look — is the default rules, and no profiles.
            Err(error) => Rules::parse(text).map(|rules| Saved { rules, profiles: Vec::new() }).map_err(|_| error.to_string())?,
        };
        Ok(saved.tidied())
    }

    pub fn tidied(mut self) -> Saved {
        self.rules = self.rules.tidied();
        let version = self.rules.version;
        for profile in &mut self.profiles {
            let chords = std::mem::take(&mut profile.chords);
            let keys = std::mem::take(&mut profile.keys);
            // A chord switched off is kept: it is what holds the default one back.
            (profile.chords, profile.keys) = tidy(chords, keys, version, true);
            // Each app once, where it was first put.
            let mut apps = std::collections::BTreeSet::new();
            profile.apps.retain(|app| !app.is_empty() && apps.insert(app.clone()));
        }
        self.profiles.retain(|profile| !profile.id.trim().is_empty());
        self
    }
}

impl Rules {
    /// The file as the window wrote it, with anything unusable left out.
    pub fn parse(text: &str) -> Result<Rules, String> {
        let rules: Rules = serde_json::from_str(text).map_err(|error| error.to_string())?;
        Ok(rules.tidied())
    }

    pub fn tidied(self) -> Rules {
        let (chords, keys) = tidy(self.chords, self.keys, self.version, false);
        Rules { version: self.version, chords, keys }
    }

    /// The chord made of exactly these keys in `mode`, if there is one. Of two
    /// — which no window writes — the first goes, as it does when a key is pressed.
    pub(crate) fn chord(&self, held: &[u8], trigger: u8, mode: Mode) -> Option<&ChordRule> {
        self.chords.iter().find(|rule| rule.mode == mode && rule.trigger == trigger && rule.held == held)
    }

    /// Whether `rule` may go with the dial in `mode`. Once the position is
    /// known: only in its own, as each position has its own chords. Until it
    /// is known, nothing is assumed — the chord goes only where every other
    /// position has it too, made the same way and doing the same thing, as
    /// with what a key does on its own ([`Rules::key_action`]).
    pub fn chord_live(&self, rule: &ChordRule, mode: Option<&str>) -> bool {
        match mode {
            Some(current) => rule.mode.name() == current,
            None => [Mode::Yolo, Mode::Chat, Mode::Plan]
                .into_iter()
                .all(|position| self.chord(&rule.held, rule.trigger, position).is_some_and(|other| other.action == rule.action)),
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

    /// Whether `key` is held in any chord that may go in `mode`. Such a key has
    /// to wait before it acts on its own, to give a chord the chance to go first.
    pub fn is_held_in_a_chord(&self, key: u8, mode: Option<&str>) -> bool {
        self.chords.iter().any(|rule| rule.held.contains(&key) && self.chord_live(rule, mode))
    }
}

/// One set of rules with what cannot work left out, so a bad file never
/// presses the wrong keys: the default rules, or a profile's own. `switched_off`
/// keeps a chord that does nothing, which only a profile can have.
fn tidy(mut chords: Vec<ChordRule>, saved: Vec<KeyRule>, version: u32, switched_off: bool) -> (Vec<ChordRule>, Vec<KeyRule>) {
    // One rule per key and scope: a later entry replaces an earlier one.
    let mut keys: Vec<KeyRule> = Vec::new();
    for rule in saved {
        if rule.mode.as_deref().is_some_and(|m| Mode::named(m).is_none()) || !can_press(rule.index) || !valid_key_action(rule.index, &rule.action) {
            continue;
        }
        keys.retain(|kept| kept.index != rule.index || kept.mode != rule.mode);
        keys.push(rule);
    }
    let is_fn_key = |key: u8| {
        if version >= INDEPENDENT_KEY_MODES_VERSION {
            return key_action(&keys, version, key, None).is_some_and(|action| action.is_fn_alone());
        }
        keys.iter().any(|rule| rule.index == key && rule.mode.is_none() && rule.action.is_fn_alone())
            && !keys.iter().any(|rule| rule.index == key && rule.mode.is_some() && !rule.action.is_fn_alone())
    };
    // A key that is the Mac's `fn` key is held down as `fn`, so no chord can be made with it.
    // A chord that does nothing is no chord — unless a profile switched it off.
    chords.retain(|rule| {
        let mut held = rule.held.clone();
        held.sort_unstable();
        held.dedup();
        (1..=2).contains(&held.len())
            && held.iter().all(|key| holdable(*key))
            && can_trigger(rule.trigger)
            && !held.contains(&rule.trigger)
            && !(held.iter().chain(std::iter::once(&rule.trigger)).any(|key| is_fn_key(*key)))
            && valid_key_action(rule.trigger, &rule.action)
            && (switched_off || !matches!(rule.action, Action::Nothing))
    });
    // One rule per chord and position: a later entry replaces an earlier one, where it stood.
    let mut one_each: Vec<ChordRule> = Vec::new();
    for rule in chords {
        match one_each.iter().position(|kept| kept.id == rule.id && kept.mode == rule.mode) {
            Some(at) => one_each[at] = rule,
            None => one_each.push(rule),
        }
    }
    for rule in &mut one_each {
        rule.held.sort_unstable();
        rule.held.dedup();
    }
    (one_each, keys)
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
        // Any key can scroll, and a knob turn is a key: what it says is always whole.
        Action::Scroll { .. } => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZAP: Action = Action::Shortcut { mods: 0, usage: 0x2d };

    /// A chord live in every dial position, as files have said it since version 5.
    fn chord(id: &str, held: &[u8], trigger: u8, action: Action) -> ChordRule {
        ChordRule { id: id.to_string(), held: held.to_vec(), trigger, action, mode: Mode::Yolo }
    }

    fn key_rule(index: u8, action: Action) -> KeyRule {
        KeyRule { index, action, mode: None }
    }

    fn ids(rules: &Rules) -> Vec<&str> {
        rules.chords.iter().map(|rule| rule.id.as_str()).collect()
    }

    #[test]
    fn a_chord_for_several_positions_is_read_as_one_rule_for_each() {
        let rules = Rules::parse(
            r#"{"version":4,"chords":[
                {"id":"everywhere","held":[2],"trigger":0,"action":{"kind":"media","usage":233},"modes":null},
                {"id":"pair","held":[2],"trigger":1,"action":{"kind":"media","usage":226},"modes":["CHAT","YOLO","CHAT"]},
                {"id":"chat","held":[7],"trigger":3,"action":{"kind":"media","usage":233},"modes":["CHAT"]},
                {"id":"current","held":[7],"trigger":4,"action":{"kind":"media","usage":233},"mode":"PLAN"},
                {"id":"bad","held":[2],"trigger":7,"action":{"kind":"media","usage":233},"modes":["YOLO","NOPE"]},
                {"id":"none","held":[2],"trigger":8,"action":{"kind":"media","usage":233},"modes":[]},
                {"id":"bad-one","held":[2],"trigger":6,"action":{"kind":"media","usage":233},"mode":"NOPE"}]}"#,
        )
        .unwrap();
        assert_eq!(rules.version, 4);
        // One kept under its own id, so a profile's chord of that id still takes its place.
        assert_eq!(ids(&rules), ["everywhere@YOLO", "everywhere@CHAT", "everywhere@PLAN", "pair@YOLO", "pair@CHAT", "chat", "current"]);
        let positions: Vec<Mode> = rules.chords.iter().map(|rule| rule.mode).collect();
        assert_eq!(positions, [Mode::Yolo, Mode::Chat, Mode::Plan, Mode::Yolo, Mode::Chat, Mode::Chat, Mode::Plan]);
        assert!(rules.chords.iter().all(|rule| rule.action == Action::Media { usage: if rule.trigger == 1 { 226 } else { 233 } }));
        // What is written is what is read back, position by position.
        let text = serde_json::to_string(&rules).unwrap();
        assert!(text.contains(r#""mode":"PLAN""#), "{text}");
        assert_eq!(Rules::parse(&text).unwrap(), rules);
    }

    #[test]
    fn one_rule_per_chord_and_position_the_later_one_wins() {
        let later = Action::Media { usage: 0xe9 };
        let rules = Rules {
            version: 5,
            chords: vec![
                ChordRule { mode: Mode::Chat, ..chord("a", &[2], 0, ZAP) },
                ChordRule { mode: Mode::Plan, ..chord("a", &[2], 0, ZAP) },
                ChordRule { mode: Mode::Chat, ..chord("a", &[2], 0, later) },
            ],
            keys: Vec::new(),
        };
        let kept = rules.tidied();
        assert_eq!(ids(&kept), ["a", "a"]);
        assert_eq!((kept.chords[0].mode, kept.chords[0].action.clone()), (Mode::Chat, later));
        assert_eq!(kept.chords[1].mode, Mode::Plan);
    }

    #[test]
    fn a_chord_goes_in_its_own_position_and_until_the_dial_is_known_only_where_all_agree() {
        let mute = Action::Media { usage: 0xe2 };
        let rules = Rules {
            version: 5,
            chords: vec![
                ChordRule { mode: Mode::Chat, ..chord("only-chat", &[2], 0, ZAP) },
                ChordRule { mode: Mode::Yolo, ..chord("knob@YOLO", &[7], 3, mute) },
                ChordRule { mode: Mode::Chat, ..chord("knob@CHAT", &[7], 3, mute) },
                ChordRule { mode: Mode::Plan, ..chord("knob@PLAN", &[7], 3, ZAP) },
                ChordRule { mode: Mode::Yolo, ..chord("both@YOLO", &[7, 8], 0, mute) },
                ChordRule { mode: Mode::Chat, ..chord("both@CHAT", &[7, 8], 0, mute) },
                ChordRule { mode: Mode::Plan, ..chord("both@PLAN", &[7, 8], 0, mute) },
            ],
            keys: Vec::new(),
        };
        let (only_chat, knob, both) = (&rules.chords[0], &rules.chords[1], &rules.chords[4]);
        assert!(rules.chord_live(only_chat, Some("CHAT")) && !rules.chord_live(only_chat, Some("PLAN")));
        // Each is its own: YOLO's does not stand in for PLAN's.
        assert!(rules.chord_live(knob, Some("YOLO")) && rules.chord_live(&rules.chords[2], Some("CHAT")));
        assert!(!rules.chord_live(knob, Some("PLAN")) && !rules.chord_live(knob, Some("CHAT")));
        // PLAN's knob does something else: with the dial not known, the knob is nobody's.
        assert!(!rules.chord_live(knob, None));
        // Made the same way and doing the same thing everywhere: it goes wherever the dial is.
        assert!(rules.chord_live(both, None) && rules.chord_live(&rules.chords[5], Some("CHAT")));
        // So a key of that chord waits for its release even with the dial not known.
        assert!(rules.is_held_in_a_chord(8, None) && rules.is_held_in_a_chord(7, None));
        assert!(rules.is_held_in_a_chord(7, Some("CHAT")));
    }

    #[test]
    fn a_chord_switched_off_in_a_profile_is_kept_and_is_no_chord_in_the_default_rules() {
        let saved = Saved::parse(
            r#"{"version":5,"chords":[{"id":"off","held":[2],"trigger":0,"action":{"kind":"nothing"},"mode":"YOLO"}],
                "profiles":[{"id":"p","name":"P","apps":[],"chords":[
                    {"id":"off","held":[2],"trigger":0,"action":{"kind":"nothing"},"mode":"CHAT"},
                    {"id":"off","held":[1],"trigger":0,"action":{"kind":"nothing"},"mode":"YOLO"}]}]}"#,
        )
        .unwrap();
        assert!(saved.rules.chords.is_empty());
        // Kept as it was said; one that could not work as a chord is not.
        assert_eq!(saved.profiles[0].chords, vec![ChordRule { mode: Mode::Chat, ..chord("off", &[2], 0, Action::Nothing) }]);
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
        assert_eq!(ids(&rules), ["ok@YOLO", "ok@CHAT", "ok@PLAN"]);
        assert_eq!(rules.chords[0].action, Action::HoldSelection);
    }

    #[test]
    fn selection_switch_round_trips() {
        let text = r#"{"version":2,"keys":[{"index":2,"action":{"kind":"toggle_selection"}}],
            "chords":[{"id":"select","held":[7],"trigger":8,"action":{"kind":"toggle_selection"},"mode":"CHAT"}]}"#;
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
        assert_eq!(rules.chords.len(), 4);
        assert_eq!(rules.chords[0].action, Action::Shortcut { mods: FN, usage: 190 });
        assert_eq!(rules.chords[3].mode, Mode::Plan);
        assert_eq!(rules.keys, vec![key_rule(5, Action::Media { usage: 233 })]);
    }

    #[test]
    fn a_file_from_before_single_keys_existed_still_loads() {
        let rules = Rules::parse(
            r#"{"version":1,"chords":[{"id":"a","held":[2],"trigger":0,"action":{"kind":"media","usage":233},"modes":null}]}"#,
        )
        .unwrap();
        assert!(rules.keys.is_empty());
        assert_eq!(ids(&rules), ["a@YOLO", "a@CHAT", "a@PLAN"]);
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
        let rules = Rules::parse(
            r#"{"version":5,"chords":[
                {"id":"no-held","held":[],"trigger":0,"action":{"kind":"shortcut","mods":0,"usage":45},"mode":"YOLO"},
                {"id":"three-held","held":[2,3,4],"trigger":0,"action":{"kind":"shortcut","mods":0,"usage":45},"mode":"YOLO"},
                {"id":"turn-held","held":[0,2],"trigger":1,"action":{"kind":"shortcut","mods":0,"usage":45},"mode":"YOLO"},
                {"id":"dial-held","held":[9,2],"trigger":1,"action":{"kind":"shortcut","mods":0,"usage":45},"mode":"YOLO"},
                {"id":"dial-trigger","held":[2],"trigger":9,"action":{"kind":"shortcut","mods":0,"usage":45},"mode":"YOLO"},
                {"id":"both-ways","held":[2,7],"trigger":7,"action":{"kind":"shortcut","mods":0,"usage":45},"mode":"YOLO"},
                {"id":"bad-mode","held":[2],"trigger":0,"action":{"kind":"shortcut","mods":0,"usage":45},"modes":["YOLO","NOPE"]},
                {"id":"empty-mode","held":[2],"trigger":0,"action":{"kind":"shortcut","mods":0,"usage":45},"modes":[]},
                {"id":"no-usage","held":[2],"trigger":0,"action":{"kind":"shortcut","mods":0,"usage":0},"mode":"YOLO"},
                {"id":"ok","held":[2,7],"trigger":0,"action":{"kind":"shortcut","mods":0,"usage":45},"mode":"YOLO"},
                {"id":"ok-scoped","held":[2],"trigger":0,"action":{"kind":"shortcut","mods":0,"usage":45},"mode":"CHAT"}]}"#,
        )
        .unwrap();
        assert_eq!(ids(&rules), ["ok", "ok-scoped"]);
    }

    #[test]
    fn a_key_may_do_nothing_but_no_chord_can() {
        let rules = Rules {
            version: 2,
            chords: vec![chord("nothing", &[2], 0, Action::Nothing), chord("ok", &[2], 0, ZAP)],
            keys: vec![key_rule(4, Action::Nothing), key_rule(11, Action::Nothing)],
        };
        let kept = rules.tidied();
        assert_eq!(ids(&kept), ["ok"]);
        assert_eq!(kept.keys, vec![key_rule(4, Action::Nothing)]);
        assert_eq!(kept.solo_action(4, None), None);
    }

    #[test]
    fn a_scroll_is_read_as_it_is_written_and_any_key_may_do_it() {
        let scroll = |direction, target, speed| Action::Scroll { direction, target, speed };
        let rules = Rules::parse(
            r#"{"version":5,"keys":[
                {"index":0,"mode":"CHAT","action":{"kind":"scroll","direction":"up","target":"window","speed":"normal"}},
                {"index":1,"mode":"CHAT","action":{"kind":"scroll","direction":"down","target":"pointer","speed":"fast"}},
                {"index":7,"mode":"CHAT","action":{"kind":"scroll","direction":"down","target":"window","speed":"slow"}},
                {"index":9,"action":{"kind":"scroll","direction":"down","target":"window","speed":"slow"}}],
                "chords":[{"id":"fast","held":[7],"trigger":0,"mode":"CHAT","action":{"kind":"scroll","direction":"up","target":"window","speed":"fast"}}]}"#,
        )
        .unwrap();
        // A knob turn, a key that can be held, and the dial's endpoint too.
        assert_eq!(rules.key_action(0, Some("CHAT")), Some(scroll(ScrollDirection::Up, ScrollTarget::Window, ScrollSpeed::Normal)));
        assert_eq!(rules.key_action(1, Some("CHAT")), Some(scroll(ScrollDirection::Down, ScrollTarget::Pointer, ScrollSpeed::Fast)));
        assert_eq!(rules.key_action(7, Some("CHAT")), Some(scroll(ScrollDirection::Down, ScrollTarget::Window, ScrollSpeed::Slow)));
        assert_eq!(rules.key_action(9, None), Some(scroll(ScrollDirection::Down, ScrollTarget::Window, ScrollSpeed::Slow)));
        assert_eq!(rules.chord(&[7], 0, Mode::Chat).map(|rule| rule.action), Some(scroll(ScrollDirection::Up, ScrollTarget::Window, ScrollSpeed::Fast)));
        // What is written is what is read back.
        let text = serde_json::to_string(&rules).unwrap();
        assert!(text.contains(r#""action":{"kind":"scroll","direction":"up","target":"window","speed":"fast"}"#), "{text}");
        assert_eq!(Rules::parse(&text).unwrap(), rules);
        // A scroll said in a way nobody knows is no action at all.
        assert!(Rules::parse(r#"{"keys":[{"index":0,"action":{"kind":"scroll","direction":"sideways","target":"window","speed":"slow"}}]}"#).is_err());
    }

    #[test]
    fn each_speed_goes_as_far_as_it_says() {
        assert_eq!([ScrollSpeed::Slow, ScrollSpeed::Normal, ScrollSpeed::Fast].map(ScrollSpeed::points), [40, 100, 300]);
    }

    #[test]
    fn fn_on_its_own_is_a_whole_action() {
        let fn_alone = Action::Shortcut { mods: FN, usage: 0 };
        let rules = Rules {
            version: 2,
            chords: vec![
                chord("fn-tap", &[2], 0, fn_alone),
                // `fn` and something else, with nothing to press: not a whole action.
                chord("fn-and-shift", &[2], 0, Action::Shortcut { mods: FN | 0x02, usage: 0 }),
                chord("shift-only", &[2], 0, Action::Shortcut { mods: 0x02, usage: 0 }),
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
                chord("fn-held", &[2, 4], 0, ZAP),
                chord("fn-triggers", &[7], 4, ZAP),
                chord("ok", &[7], 3, ZAP),
            ],
            keys: vec![key_rule(4, Action::Shortcut { mods: FN, usage: 0 })],
        };
        let kept = rules.tidied();
        assert_eq!(ids(&kept), ["ok"]);
        assert!(kept.is_fn_key(4, None) && !kept.is_fn_key(7, None));
    }

    #[test]
    fn held_keys_are_sorted_so_their_order_does_not_matter() {
        let rules = Rules { version: 2, chords: vec![chord("a", &[8, 2, 8], 0, ZAP)], keys: Vec::new() };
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
    fn a_file_with_no_profiles_is_what_it_was() {
        let saved = Saved::parse(r#"{"version":3,"keys":[{"index":9,"action":{"kind":"media","usage":226}}],"chords":[]}"#).unwrap();
        assert!(saved.profiles.is_empty());
        assert_eq!(saved.rules.key_action(9, None), Some(Action::Media { usage: 226 }));
        assert_eq!(Saved::parse("{}").unwrap(), Saved::default());
        // A bare set of rules is taken as the default ones.
        assert_eq!(Saved::parse("[]").unwrap(), Saved::default());
        assert!(Saved::parse("").is_err());
        assert!(Saved::parse("not json").is_err());
    }

    #[test]
    fn a_profile_reads_as_it_was_written() {
        let new_tab = Action::Shortcut { mods: 8, usage: 20 };
        let previous_tab = Action::Shortcut { mods: 12, usage: 80 };
        let saved = Saved::parse(
            r#"{"version":3,"chords":[],"keys":[],
                "profiles":[{"id":"browser","name":"浏览器","apps":["com.microsoft.edgemac","com.google.chrome"],
                    "keys":[{"index":4,"mode":"YOLO","action":{"kind":"shortcut","mods":8,"usage":20}}],
                    "chords":[{"id":"back","held":[7],"trigger":3,"action":{"kind":"shortcut","mods":12,"usage":80},"modes":null}]}]}"#,
        )
        .unwrap();
        let browser = &saved.profiles[0];
        assert_eq!((browser.id.as_str(), browser.name.as_str()), ("browser", "浏览器"));
        assert!(browser.enabled, "a profile switches by itself unless said not to");
        assert_eq!(browser.apps, ["com.microsoft.edgemac", "com.google.chrome"]);
        assert_eq!(browser.keys, vec![KeyRule { mode: Some("YOLO".to_string()), index: 4, action: new_tab }]);
        assert_eq!(ids(&Rules { chords: browser.chords.clone(), ..Rules::default() }), ["back@YOLO", "back@CHAT", "back@PLAN"]);
        assert!(browser.chords.iter().all(|chord| chord.action == previous_tab));
        // What is written is what is read back.
        let text = serde_json::to_string(&saved).unwrap();
        assert_eq!(Saved::parse(&text).unwrap(), saved);
        assert!(!text.contains("\"profiles\":[]"), "no profiles, nothing about them in the file");
    }

    #[test]
    fn a_profile_that_does_not_switch_by_itself_stays_and_one_without_a_name_does_not() {
        let saved = Saved::parse(
            r#"{"version":3,"profiles":[{"id":"off","name":"关着的","apps":[],"enabled":false},{"id":"","name":"空的","apps":[]},{"id":"  ","name":"也是空的","apps":[]}]}"#,
        )
        .unwrap();
        assert_eq!(saved.profiles.len(), 1);
        assert!(!saved.profiles[0].enabled);
    }

    #[test]
    fn what_a_profile_set_that_cannot_work_is_left_out() {
        let saved = Saved::parse(
            r#"{"version":3,"profiles":[{"id":"p","name":"P","apps":["a","a","","b"],
                "keys":[{"index":3,"mode":"NOPE","action":{"kind":"nothing"}},{"index":11,"action":{"kind":"nothing"}},
                        {"index":4,"action":{"kind":"shortcut","mods":0,"usage":0}}],
                "chords":[{"id":"none","held":[2],"trigger":0,"action":{"kind":"nothing"},"mode":"CHAT"},
                          {"id":"ok","held":[8,2,8],"trigger":0,"action":{"kind":"media","usage":226},"mode":"YOLO"}]}]}"#,
        )
        .unwrap();
        let profile = &saved.profiles[0];
        assert!(profile.keys.is_empty());
        // The one that does nothing is kept: in a profile that means "switched off".
        assert_eq!(ids(&Rules { chords: profile.chords.clone(), ..Rules::default() }), ["none", "ok"]);
        assert_eq!(profile.chords[1].held, [2, 8]);
        assert_eq!(profile.apps, ["a", "b"]);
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
