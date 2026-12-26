use std::collections::{HashMap, HashSet};

/// The left and right key of each modifier, by the virtual-key codes low-level hooks report.
pub const CTRL: [u16; 2] = [0xA2, 0xA3];
pub const SHIFT: [u16; 2] = [0xA0, 0xA1];
pub const ALT: [u16; 2] = [0xA4, 0xA5];
pub const WIN: [u16; 2] = [0x5B, 0x5C];

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Swallow,
    Pass,
}

/// One physical key and what it means at the moment.
#[derive(Debug, Clone, Copy)]
pub struct Key {
    /// Stays the same from key-down to key-up, unlike `code`: a numpad 6 pressed with Shift goes down as Right and comes up as 6.
    pub place: u16,
    /// The virtual-key code.
    pub code: u16,
}

/// Decides per key event whether other apps may see it, so that no app ever gets a key-down without its key-up.
pub struct KeyTracker {
    swallowing: bool,
    /// By place, with the code each key went down with.
    held: HashMap<u16, u16>,
    /// Codes of keys down since before the lock: other apps saw the key-down, so they must also see the key-up.
    held_before: HashSet<u16>,
    /// Places whose key-down was swallowed, so the key-up must be too, even after the lock.
    swallowed: HashSet<u16>,
}

impl KeyTracker {
    pub fn new(already_held: HashSet<u16>) -> Self {
        Self { swallowing: true, held: HashMap::new(), held_before: already_held, swallowed: HashSet::new() }
    }

    /// The codes of all keys that are down.
    pub fn held(&self) -> HashSet<u16> {
        self.held.values().chain(&self.held_before).copied().collect()
    }

    pub fn ctrl_alt_del_held(&self) -> bool {
        let del_or_numpad_del = [0x2E, 0x6E];
        let held = self.held();
        [CTRL, ALT, del_or_numpad_del].iter().all(|pair| pair.iter().any(|key| held.contains(key)))
    }

    pub fn stop_swallowing(&mut self) {
        self.swallowing = false;
    }

    pub fn all_swallowed_released(&self) -> bool {
        self.swallowed.is_empty()
    }

    /// The codes of keys pressed during the lock that have not come up yet.
    pub fn unreleased(&self) -> Vec<u16> {
        self.swallowed.iter().filter_map(|place| self.held.get(place)).copied().collect()
    }

    /// For when key-ups may have gone unseen, as on the Ctrl+Alt+Del screen: otherwise those keys count as held forever and the combo never matches.
    pub fn forget_keys(&mut self) {
        self.held.clear();
        self.held_before.clear();
        self.swallowed.clear();
    }

    pub fn down(&mut self, key: Key) -> Verdict {
        if !self.held_before.contains(&key.code) {
            // A held key repeats its key-down; the first code stands.
            self.held.entry(key.place).or_insert(key.code);
            if self.swallowing {
                self.swallowed.insert(key.place);
            }
        }
        // One swallowed during the lock keeps being swallowed after it.
        if self.swallowing || self.swallowed.contains(&key.place) { Verdict::Swallow } else { Verdict::Pass }
    }

    pub fn up(&mut self, key: Key) -> Verdict {
        self.held.remove(&key.place);
        self.held_before.remove(&key.code);
        if self.swallowed.remove(&key.place) { Verdict::Swallow } else { Verdict::Pass }
    }

    /// For an event that is no key of its own, and so says nothing about what is held.
    pub fn untracked(&self) -> Verdict {
        if self.swallowing { Verdict::Swallow } else { Verdict::Pass }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u16 = 0x41;
    const LEFT_CTRL: u16 = CTRL[0];

    fn key(code: u16) -> Key {
        Key { place: code, code }
    }

    fn tracker(already_held: &[u16]) -> KeyTracker {
        KeyTracker::new(already_held.iter().copied().collect())
    }

    #[test]
    fn swallowed_down_swallows_its_up() {
        let mut keys = tracker(&[]);
        assert_eq!(keys.down(key(A)), Verdict::Swallow);
        assert_eq!(keys.up(key(A)), Verdict::Swallow);
    }

    #[test]
    fn repeat_of_held_key_is_swallowed_but_its_up_passes() {
        let mut keys = tracker(&[LEFT_CTRL]);
        assert_eq!(keys.down(key(LEFT_CTRL)), Verdict::Swallow);
        assert_eq!(keys.up(key(LEFT_CTRL)), Verdict::Pass);
    }

    #[test]
    fn held_key_pressed_again_is_an_ordinary_key() {
        let mut keys = tracker(&[LEFT_CTRL]);
        keys.up(key(LEFT_CTRL));
        assert_eq!(keys.down(key(LEFT_CTRL)), Verdict::Swallow);
        assert_eq!(keys.up(key(LEFT_CTRL)), Verdict::Swallow);
    }

    #[test]
    fn after_stop_a_still_held_key_stays_swallowed_until_released() {
        let mut keys = tracker(&[]);
        keys.down(key(A));
        keys.stop_swallowing();
        assert_eq!(keys.down(key(A)), Verdict::Swallow);
        assert!(!keys.all_swallowed_released());
        assert_eq!(keys.up(key(A)), Verdict::Swallow);
        assert!(keys.all_swallowed_released());
        assert_eq!(keys.down(key(A)), Verdict::Pass);
        assert_eq!(keys.up(key(A)), Verdict::Pass);
    }

    #[test]
    fn after_stop_new_keys_pass() {
        let mut keys = tracker(&[]);
        keys.stop_swallowing();
        assert_eq!(keys.down(key(A)), Verdict::Pass);
        assert!(keys.all_swallowed_released());
    }

    #[test]
    fn held_reflects_physical_state() {
        let mut keys = tracker(&[LEFT_CTRL]);
        keys.down(key(A));
        assert_eq!(keys.held(), HashSet::from([LEFT_CTRL, A]));
        keys.up(key(LEFT_CTRL));
        assert_eq!(keys.held(), HashSet::from([A]));
    }

    #[test]
    fn ctrl_alt_del_needs_all_three() {
        assert!(tracker(&[LEFT_CTRL, 0xA4, 0x2E]).ctrl_alt_del_held());
        assert!(tracker(&[0xA3, 0xA5, 0x6E, A]).ctrl_alt_del_held());
        assert!(!tracker(&[LEFT_CTRL, 0xA4]).ctrl_alt_del_held());
        assert!(!tracker(&[LEFT_CTRL, 0xA3, 0x2E]).ctrl_alt_del_held());
    }

    #[test]
    fn forget_keys_clears_everything_but_keeps_swallowing() {
        let mut keys = tracker(&[LEFT_CTRL]);
        keys.down(key(A));
        keys.forget_keys();
        assert!(keys.held().is_empty());
        assert!(keys.all_swallowed_released());
        assert_eq!(keys.down(key(LEFT_CTRL)), Verdict::Swallow);
        assert_eq!(keys.up(key(LEFT_CTRL)), Verdict::Swallow);
    }

    #[test]
    fn a_key_that_changes_its_code_while_down_is_still_released() {
        let mut keys = tracker(&[]);
        assert_eq!(keys.down(Key { place: 0x4D, code: 0x27 }), Verdict::Swallow);
        assert_eq!(keys.down(Key { place: 0x4D, code: 0x66 }), Verdict::Swallow);
        assert_eq!(keys.held(), HashSet::from([0x27]));
        assert_eq!(keys.up(Key { place: 0x4D, code: 0x66 }), Verdict::Swallow);
        assert!(keys.held().is_empty());
        assert!(keys.all_swallowed_released());
    }
}
