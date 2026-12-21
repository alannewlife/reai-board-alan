//! Where the dial is: YOLO, CHAT or PLAN.
//!
//! Rules can be scoped to a dial position, so where the dial is has to be
//! right at the moment a key goes down. Of what the keyboard says about its
//! dial, one thing can be counted on and one cannot.
//!
//! The dial's own key value can. Arriving at YOLO or at PLAN, it sends that
//! endpoint's code (0x0F0A, 0x0F0B) on the keyboard's Consumer channel, and
//! nothing else sends that: when it comes in, the dial is there.
//!
//! The SDK's "CHAT" cannot. The middle position has no contact of its own, so
//! the SDK calls it CHAT when the Consumer channel goes empty — and that
//! channel carries one key value at a time. Letting go of any key empties it:
//! with the dial on YOLO, every key press ended in "CHAT" though the dial had
//! not moved. Worse the other way round: once any key had been reported, the
//! endpoint's code was gone from the channel, and moving the dial back to the
//! middle was not reported at all — YOLO's chords went on firing in CHAT.
//!
//! So the SDK's "CHAT" is not believed, and neither is a key's release. What
//! is believed is the keyboard's answer to a question — its work mode, asked
//! over the command channel — which is right whenever it is asked. Alan asks:
//!
//! * when the keyboard connects, and until it answers;
//! * when the SDK says "CHAT": it may be right, and it is cheap to know;
//! * before a key goes down, whenever the keyboard was quiet for a moment
//!   before it and nothing is held: the hand may have been at the dial, and
//!   on an endpoint a key has been touched on since the dial arrived, nothing
//!   would say it left. The key waits for the answer — a tenth of a second,
//!   give or take — and only for the first key of a gesture;
//! * every couple of seconds while the window is open on the idle keyboard,
//!   to keep its picture of the dial true.
//!
//! Between a question and its answer the dial stays where Alan last thought
//! it was. This keeps time and asks nothing itself: that is `board.rs`.

/// A dial position, as the SDK names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Mode {
    Yolo,
    Chat,
    Plan,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Yolo => "YOLO",
            Self::Chat => "CHAT",
            Self::Plan => "PLAN",
        }
    }

    /// The position the SDK calls `name`, if it is one.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "YOLO" => Some(Self::Yolo),
            "CHAT" => Some(Self::Chat),
            "PLAN" => Some(Self::Plan),
            _ => None,
        }
    }

    /// YOLO and PLAN: the positions the dial reports by itself.
    pub fn is_endpoint(self) -> bool {
        self != Self::Chat
    }
}

/// One thing the keyboard did, as far as the dial is concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// The keyboard is back. Where its dial is, is not known.
    Connected,
    /// The keyboard is gone.
    Gone,
    /// The dial's own key value came in: it rests on that endpoint.
    Arrived(Mode),
    /// The SDK says the dial was let go. It has no way to know that: it saw
    /// the Consumer channel go empty, which any key let go does.
    MaybeLeft,
    /// A key went down or up, or the knob turned.
    Touched,
}

/// What the caller has to do about a piece of news.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The dial is at `mode`: put that to work, and tell the window.
    At(Mode),
    /// Nothing is known about the dial: put that to work, and tell the window.
    Unknown,
    /// Ask the keyboard where its dial is.
    Ask,
}

/// What is true of the keyboard this moment, as far as asking about the dial
/// goes. `board.rs` reads it off the clock and the keys; the dial only decides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Now {
    /// Nothing is held and nothing was reported for a while: the hand is off
    /// the board, and so may have been at the dial.
    pub idle: bool,
    /// The window is on screen, showing where the dial is.
    pub shown: bool,
    /// The keyboard answered within the last little while.
    pub recent: bool,
}

/// Pure decision making about the dial: it neither keeps time nor asks anything.
#[derive(Debug, Default)]
pub struct Dial {
    /// Where the dial is, as far as Alan can tell.
    at: Option<Mode>,
    /// Whether the keyboard would keep still if the dial left where it is now.
    /// It would from the moment the keyboard connects — the SDK has not seen
    /// the dial arrive — and from the first key reported after an arrival: the
    /// Consumer channel carries one key value at a time, and the endpoint's
    /// went out with that key. Only the dial arriving somewhere ends it.
    silent: bool,
    /// Counted up at every arrival and every time the keyboard comes or goes,
    /// so that an answer the keyboard gave before one of them is not used after it.
    era: u64,
}

impl Dial {
    /// The number to ask the keyboard under (see [`Dial::answered`]).
    pub fn era(&self) -> u64 {
        self.era
    }

    pub fn hear(&mut self, news: News) -> Vec<Change> {
        match news {
            News::Connected => {
                self.era = self.era.wrapping_add(1);
                self.silent = true;
                let mut changes = self.move_to(None);
                changes.push(Change::Ask);
                changes
            }
            News::Gone => {
                self.era = self.era.wrapping_add(1);
                self.silent = false;
                self.move_to(None)
            }
            News::Arrived(mode) if mode.is_endpoint() => {
                self.era = self.era.wrapping_add(1);
                self.silent = false;
                self.move_to(Some(mode))
            }
            // Said to be CHAT, in a way that is no proof of it.
            News::Arrived(_) => self.hear_maybe_left(),
            News::MaybeLeft => self.hear_maybe_left(),
            News::Touched => {
                self.silent = true;
                Vec::new()
            }
        }
    }

    fn hear_maybe_left(&self) -> Vec<Change> {
        // At the middle already, the SDK is saying what is known.
        if self.at == Some(Mode::Chat) {
            Vec::new()
        } else {
            vec![Change::Ask]
        }
    }

    /// The dial is at `at` now; what that changes.
    fn move_to(&mut self, at: Option<Mode>) -> Vec<Change> {
        if self.at == at {
            return Vec::new();
        }
        self.at = at;
        match at {
            Some(mode) => vec![Change::At(mode)],
            None => vec![Change::Unknown],
        }
    }

    /// The keyboard's answer to a question asked at `era`. Nothing comes of
    /// it if the dial was heard from since: an arrival is newer than the
    /// answer, and right. So is the keyboard going away and coming back.
    pub fn answered(&mut self, era: u64, mode: Mode) -> Vec<Change> {
        if era != self.era {
            return Vec::new();
        }
        // The dial was not seen arriving there, so it will not be seen leaving either.
        if mode.is_endpoint() && self.at != Some(mode) {
            self.silent = true;
        }
        self.move_to(Some(mode))
    }

    /// The keyboard's answer to someone else's question: the SDK asks once
    /// when it connects. As good as Alan's own, as of now.
    pub fn told(&mut self, mode: Mode) -> Vec<Change> {
        self.answered(self.era, mode)
    }

    /// Whether the dial may be somewhere other than where Alan last knew it:
    /// nothing is known, or it rests on an endpoint that a key has been
    /// touched on since the dial arrived there — and so may have been left
    /// without a word.
    pub fn unsure(&self) -> bool {
        self.at.is_none() || self.rests_unheard()
    }

    /// On an endpoint it may have left unheard.
    fn rests_unheard(&self) -> bool {
        self.at.is_some_and(|at| at.is_endpoint() && self.silent)
    }

    /// Whether a key about to go down must have the keyboard say where the
    /// dial is first: the dial is unsure, and the hand may have been at it —
    /// nothing held, nothing reported for a while before this press. In the
    /// middle of a gesture the hand is on the board, and the dial was made
    /// sure of when the gesture began.
    pub fn to_ask(&self, now: &Now) -> bool {
        self.unsure() && now.idle
    }

    /// Whether the window's picture of the dial is worth a question on the
    /// tick: the dial is unsure, the keyboard is idle, the window is open,
    /// and the last answer is not fresh.
    pub fn to_show(&self, now: &Now) -> bool {
        self.unsure() && now.idle && now.shown && !now.recent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keyboard idle: the hand off the board, nothing reported for a while.
    fn idle() -> Now {
        Now { idle: true, ..Now::default() }
    }

    /// In the middle of a gesture: a key just reported, or one held.
    fn busy() -> Now {
        Now::default()
    }

    /// The window open on the idle keyboard.
    fn watching() -> Now {
        Now { idle: true, shown: true, ..Now::default() }
    }

    #[test]
    fn the_dial_s_own_key_is_believed_at_once() {
        let mut dial = Dial::default();
        assert_eq!(dial.hear(News::Arrived(Mode::Yolo)), [Change::At(Mode::Yolo)]);
        assert_eq!(dial.at, Some(Mode::Yolo));
        // Nothing has been touched since it arrived: the keyboard says so itself if the dial leaves.
        assert!(!dial.to_ask(&idle()));
        assert!(!dial.to_show(&watching()));
        // Said to be there again: nothing new.
        assert!(dial.hear(News::Arrived(Mode::Yolo)).is_empty());
    }

    #[test]
    fn a_key_let_go_does_not_move_the_dial() {
        let mut dial = Dial::default();
        dial.hear(News::Arrived(Mode::Yolo));
        let era = dial.era();
        // A key held and let go while the dial stays on YOLO: the SDK says CHAT.
        dial.hear(News::Touched);
        assert_eq!(dial.hear(News::MaybeLeft), [Change::Ask]);
        // That is only asked about. The dial is where it was until the keyboard says otherwise.
        assert_eq!(dial.at, Some(Mode::Yolo));
        assert!(dial.answered(era, Mode::Yolo).is_empty());
        assert_eq!(dial.at, Some(Mode::Yolo));
    }

    #[test]
    fn a_real_move_to_the_middle_is_the_keyboard_s_word() {
        let mut dial = Dial::default();
        dial.hear(News::Arrived(Mode::Plan));
        let era = dial.era();
        assert_eq!(dial.hear(News::MaybeLeft), [Change::Ask]);
        assert_eq!(dial.answered(era, Mode::Chat), [Change::At(Mode::Chat)]);
        assert_eq!(dial.at, Some(Mode::Chat));
    }

    #[test]
    fn once_a_key_has_been_touched_an_endpoint_may_have_been_left_unheard() {
        let mut dial = Dial::default();
        dial.hear(News::Arrived(Mode::Plan));
        // The SDK said nothing since, and no "CHAT" came. Still, once the
        // keyboard is idle, nothing would say the dial left: a key that goes
        // down then waits for the keyboard first.
        dial.hear(News::Touched);
        assert!(dial.to_ask(&idle()));
        assert!(dial.to_show(&watching()));
        // In the middle of a gesture the hand is on the board, and the dial was made sure of when it began.
        assert!(!dial.to_ask(&busy()));
        // The window shut: a key that goes down is still looked after, the picture is not.
        assert!(!dial.to_show(&idle()));
        // The keyboard said the dial is still there. The picture is up to date for a moment.
        let era = dial.era();
        assert!(dial.answered(era, Mode::Plan).is_empty());
        assert!(!dial.to_show(&Now { recent: true, ..watching() }));
        assert!(dial.to_show(&watching()));
        // A key that goes down once the keyboard is idle asks again all the
        // same: the dial may have left since, and nothing would say.
        assert!(dial.to_ask(&idle()));
    }

    #[test]
    fn the_middle_is_left_by_arriving_and_that_is_reported() {
        let mut dial = Dial::default();
        dial.hear(News::Connected);
        dial.told(Mode::Chat);
        dial.hear(News::Touched);
        // From CHAT the dial can only go to an endpoint, and the endpoint's own key says so.
        assert!(!dial.to_ask(&idle()));
        assert!(!dial.to_show(&watching()));
        // A "CHAT" from the SDK says what is known already.
        assert!(dial.hear(News::MaybeLeft).is_empty());
        assert_eq!(dial.hear(News::Arrived(Mode::Yolo)), [Change::At(Mode::Yolo)]);
    }

    #[test]
    fn with_the_keyboard_back_nothing_is_known_until_it_answers() {
        let mut dial = Dial::default();
        assert_eq!(dial.hear(News::Connected), [Change::Ask]);
        assert_eq!(dial.at, None);
        // Nothing is known, so the window keeps asking while the keyboard is idle. Not in the middle of a gesture: there every key asks for itself.
        assert!(dial.to_show(&watching()));
        assert!(!dial.to_show(&Now { shown: true, ..Now::default() }));
        // Any key that goes down once the keyboard is idle waits for the keyboard first.
        assert!(dial.to_ask(&idle()));
        let era = dial.era();
        assert_eq!(dial.answered(era, Mode::Yolo), [Change::At(Mode::Yolo)]);
        // Heard from the keyboard's side only: the dial may leave again unheard,
        // so a key still asks, and so does the window once the answer is old.
        assert!(dial.to_ask(&idle()));
        assert!(!dial.to_show(&Now { recent: true, ..watching() }));
    }

    #[test]
    fn an_answer_older_than_an_arrival_is_not_used() {
        let mut dial = Dial::default();
        dial.hear(News::Connected);
        let asked = dial.era();
        // The dial arrives at PLAN while the question is on its way back.
        assert_eq!(dial.hear(News::Arrived(Mode::Plan)), [Change::At(Mode::Plan)]);
        assert!(dial.answered(asked, Mode::Chat).is_empty());
        assert_eq!(dial.at, Some(Mode::Plan));
        // A fresh question is good.
        assert_eq!(dial.answered(dial.era(), Mode::Chat), [Change::At(Mode::Chat)]);
    }

    #[test]
    fn an_answer_from_before_the_keyboard_went_away_is_not_used_after_it_is_back() {
        let mut dial = Dial::default();
        dial.hear(News::Connected);
        dial.hear(News::Arrived(Mode::Yolo));
        let asked = dial.era();
        assert_eq!(dial.hear(News::Gone), [Change::Unknown]);
        assert_eq!(dial.hear(News::Connected), [Change::Ask]);
        assert!(dial.answered(asked, Mode::Yolo).is_empty());
        assert_eq!(dial.at, None);
    }

    #[test]
    fn what_the_keyboard_said_when_no_one_saw_the_dial_arrive_leaves_it_unheard() {
        let mut dial = Dial::default();
        dial.hear(News::Connected);
        assert_eq!(dial.told(Mode::Yolo), [Change::At(Mode::Yolo)]);
        // Told, not seen: nothing ends the silence, so the idle keyboard is asked.
        assert!(dial.to_ask(&idle()));
        assert!(dial.to_show(&watching()));
        // Arriving is seen: from there the keyboard speaks for itself.
        dial.hear(News::Arrived(Mode::Plan));
        assert!(!dial.to_ask(&idle()));
    }

    /// What the pump makes of the keyboard, in the order the SDK reports it
    /// (seen in the log of 17 December, over Bluetooth).
    mod reported {
        use super::*;

        /// A key went down or up: `Touched`, as the pump sends it.
        pub fn key(dial: &mut Dial) {
            dial.hear(News::Touched);
        }

        /// The SDK said the dial is at `name`, from the key stream: the
        /// endpoint's own key, or its guess at CHAT. What it asked the
        /// keyboard as a result, if it did.
        pub fn said(dial: &mut Dial, name: &str) -> Option<u64> {
            let changes = dial.hear(match Mode::named(name) {
                Some(at) if at.is_endpoint() => News::Arrived(at),
                _ => News::MaybeLeft,
            });
            assert!(!changes.contains(&Change::At(Mode::Chat)), "the SDK's CHAT must not move the dial: {changes:?}");
            changes.contains(&Change::Ask).then(|| dial.era())
        }

        /// The keyboard answered a question: always the truth, `name`.
        pub fn answered(dial: &mut Dial, asked: Option<u64>, name: &str) {
            if let Some(era) = asked {
                dial.answered(era, Mode::named(name).unwrap());
            }
        }
    }

    /// 17:53, as the log has it: the dial on YOLO, the knob held and turned
    /// 36 times, let go — and "CHAT" after the release, with the dial still
    /// on YOLO. Then a key pressed after a pause, with the dial moved to the
    /// middle in silence.
    #[test]
    fn an_afternoon_on_the_board_as_the_log_has_it() {
        use reported::{answered, key, said};
        let mut dial = Dial::default();
        // Connected: the SDK asked the keyboard, which said CHAT.
        dial.hear(News::Connected);
        dial.told(Mode::Chat);
        // The dial to YOLO: "key 9 down", then "dial at YOLO".
        key(&mut dial);
        assert_eq!(said(&mut dial, "YOLO"), None);
        assert_eq!(dial.at, Some(Mode::Yolo));

        // The knob held, and turned 36 times.
        key(&mut dial);
        for _ in 0..36 {
            key(&mut dial);
            key(&mut dial);
        }
        // Let go: "key 2 up", then the SDK's "CHAT". It is asked about, and
        // the keyboard says YOLO.
        key(&mut dial);
        let asked = said(&mut dial, "CHAT");
        assert!(asked.is_some(), "the SDK's CHAT is asked about");
        answered(&mut dial, asked, "YOLO");
        assert_eq!(dial.at, Some(Mode::Yolo), "the dial has not moved");

        // Now it really is moved to the middle, and nothing says so. A key
        // pressed after a pause waits for the keyboard, which says CHAT.
        assert!(dial.to_ask(&idle()));
        let asked = dial.era();
        assert_eq!(dial.answered(asked, Mode::Chat), [Change::At(Mode::Chat)]);
        // From there the dial can only go to an endpoint, which says so itself.
        key(&mut dial);
        assert!(!dial.to_ask(&idle()));
        key(&mut dial);
        assert_eq!(said(&mut dial, "PLAN"), None);
        assert_eq!(dial.at, Some(Mode::Plan));
    }

    #[test]
    fn positions_are_named_as_the_sdk_names_them() {
        for mode in [Mode::Yolo, Mode::Chat, Mode::Plan] {
            assert_eq!(Mode::named(mode.name()), Some(mode));
        }
        assert_eq!(Mode::named("chat"), None);
        assert_eq!(Mode::named(""), None);
    }
}
