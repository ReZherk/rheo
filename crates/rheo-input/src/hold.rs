use crate::Key;

/// What to do after a key event, or after the time that was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldStep {
    /// Ask again in a while.
    Wait,
    /// There is nothing to wait for.
    Forget,
    /// SUPER has been held alone for long enough.
    Show,
    /// It is no longer held, or another key was pressed.
    Hide,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum State {
    #[default]
    Released,
    Waiting,
    Shown,
    /// Held, but for something else.
    Used,
}

/// Notices when SUPER is held alone, to offer the guide of shortcuts. It only
/// remembers whether SUPER is down, and not which other key was pressed.
#[derive(Debug, Default)]
pub struct Hold(State);

impl Hold {
    /// Looks at a key event.
    pub fn handle(&mut self, key: Key, down: bool) -> Option<HoldStep> {
        // Those of SUPER+Shift+something are part of what the guide shows.
        const MODIFIERS: [u8; 9] = [0x10, 0x11, 0x12, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5];
        let logo = matches!(key.0, 0x5B | 0x5C);
        let next = match (logo, down, self.0) {
            (true, true, State::Released) => State::Waiting,
            (true, false, _) => State::Released,
            (false, true, State::Waiting | State::Shown) if !MODIFIERS.contains(&key.0) => {
                State::Used
            }
            _ => return None,
        };
        self.go(next)
    }

    /// The time is over. `held` is whether SUPER is still down: its release is
    /// not seen on the lock screen, for example.
    pub fn elapsed(&mut self, held: bool) -> Option<HoldStep> {
        match (self.0, held) {
            (State::Waiting, true) => self.go(State::Shown),
            (State::Waiting | State::Shown, false) => self.go(State::Released),
            (State::Shown, true) => Some(HoldStep::Wait),
            _ => None,
        }
    }

    /// Whether this is SUPER repeating itself with the guide in sight. If
    /// Windows saw it, it would open the Start menu on release.
    pub fn is_repetition(&self, key: Key, down: bool) -> bool {
        down && self.0 == State::Shown && matches!(key.0, 0x5B | 0x5C)
    }

    /// Starts again, e.g. because the keyboard is no longer ours.
    pub fn reset(&mut self) -> Option<HoldStep> {
        self.go(State::Released)
    }

    fn go(&mut self, next: State) -> Option<HoldStep> {
        match (std::mem::replace(&mut self.0, next), next) {
            (_, State::Waiting) => Some(HoldStep::Wait),
            (_, State::Shown) => Some(HoldStep::Show),
            (State::Waiting, _) => Some(HoldStep::Forget),
            (State::Shown, _) => Some(HoldStep::Hide),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUPER: Key = Key(0x5B);
    const SHIFT: Key = Key(0xA0);
    const Q: Key = Key(b'Q');

    #[test]
    fn it_shows_only_when_held_alone_and_until_released() {
        let mut hold = Hold::default();
        assert_eq!(hold.handle(SUPER, true), Some(HoldStep::Wait));
        // Repetitions do not start it again.
        assert_eq!(hold.handle(SUPER, true), None);
        assert_eq!(hold.handle(SHIFT, true), None);
        assert_eq!(hold.elapsed(true), Some(HoldStep::Show));
        assert_eq!(hold.elapsed(true), Some(HoldStep::Wait));
        assert_eq!(hold.handle(SUPER, false), Some(HoldStep::Hide));
        assert_eq!(hold.elapsed(false), None);
    }

    #[test]
    fn a_shortcut_cancels_it_until_the_next_time() {
        let mut hold = Hold::default();
        hold.handle(SUPER, true);
        assert_eq!(hold.handle(Q, true), Some(HoldStep::Forget));
        assert_eq!(hold.elapsed(true), None);
        assert_eq!(hold.handle(Q, false), None);
        assert_eq!(hold.handle(SUPER, true), None);
        assert_eq!(hold.handle(SUPER, false), None);
        hold.handle(SUPER, true);
        hold.elapsed(true);
        assert_eq!(hold.handle(Q, true), Some(HoldStep::Hide));
    }

    #[test]
    fn only_the_repetitions_of_super_with_the_guide_are_hidden() {
        let mut hold = Hold::default();
        hold.handle(SUPER, true);
        assert!(!hold.is_repetition(SUPER, true));
        hold.elapsed(true);
        assert!(hold.is_repetition(SUPER, true));
        assert!(!hold.is_repetition(SHIFT, true));
        // Or the key would remain pressed for everybody else.
        assert!(!hold.is_repetition(SUPER, false));
        hold.handle(SUPER, false);
        assert!(!hold.is_repetition(SUPER, true));
    }

    #[test]
    fn a_release_that_was_not_seen_does_not_leave_it_open() {
        let mut hold = Hold::default();
        hold.handle(SUPER, true);
        assert_eq!(hold.elapsed(false), Some(HoldStep::Forget));
        hold.handle(SUPER, true);
        hold.elapsed(true);
        assert_eq!(hold.elapsed(false), Some(HoldStep::Hide));
        hold.handle(SUPER, true);
        assert_eq!(hold.reset(), Some(HoldStep::Forget));
        assert_eq!(hold.reset(), None);
    }
}
