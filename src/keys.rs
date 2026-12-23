use std::collections::HashSet;

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Swallow,
    Pass,
}

/// Decides per key event whether other apps may see it, so that no app ever gets a key-down without its key-up.
pub struct KeyTracker {
    swallowing: bool,
    held: HashSet<u16>,
    /// Down since before the lock: other apps saw the key-down, so they must also see the key-up.
    held_before: HashSet<u16>,
    /// Key-down was swallowed, so the key-up must be too, even after the lock.
    swallowed: HashSet<u16>,
}

impl KeyTracker {
    pub fn new(already_held: HashSet<u16>) -> Self {
        Self { swallowing: true, held: already_held.clone(), held_before: already_held, swallowed: HashSet::new() }
    }

    pub fn held(&self) -> &HashSet<u16> {
        &self.held
    }

    pub fn ctrl_alt_del_held(&self) -> bool {
        let any = |codes: [u16; 2]| codes.iter().any(|code| self.held.contains(code));
        let (ctrl, alt, del_or_numpad_del) = ([0xA2, 0xA3], [0xA4, 0xA5], [0x2E, 0x6E]);
        any(ctrl) && any(alt) && any(del_or_numpad_del)
    }

    pub fn stop_swallowing(&mut self) {
        self.swallowing = false;
    }

    pub fn all_swallowed_released(&self) -> bool {
        self.swallowed.is_empty()
    }

    /// Keys pressed during the lock that have not come up yet.
    pub fn swallowed(&self) -> &HashSet<u16> {
        &self.swallowed
    }

    /// For when key-ups may have gone unseen, as on the Ctrl+Alt+Del screen: otherwise those keys count as held forever and the combo never matches.
    pub fn forget_keys(&mut self) {
        self.held.clear();
        self.held_before.clear();
        self.swallowed.clear();
    }

    pub fn down(&mut self, vk: u16) -> Verdict {
        self.held.insert(vk);
        if self.swallowing && !self.held_before.contains(&vk) {
            self.swallowed.insert(vk);
        }
        // A held key repeats its key-down, so one swallowed during the lock keeps being swallowed after it.
        if self.swallowing || self.swallowed.contains(&vk) { Verdict::Swallow } else { Verdict::Pass }
    }

    pub fn up(&mut self, vk: u16) -> Verdict {
        self.held.remove(&vk);
        self.held_before.remove(&vk);
        if self.swallowed.remove(&vk) { Verdict::Swallow } else { Verdict::Pass }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u16 = 0x41;
    const CTRL: u16 = 0xA2;

    fn tracker(already_held: &[u16]) -> KeyTracker {
        KeyTracker::new(already_held.iter().copied().collect())
    }

    #[test]
    fn swallowed_down_swallows_its_up() {
        let mut keys = tracker(&[]);
        assert_eq!(keys.down(A), Verdict::Swallow);
        assert_eq!(keys.up(A), Verdict::Swallow);
    }

    #[test]
    fn repeat_of_held_key_is_swallowed_but_its_up_passes() {
        let mut keys = tracker(&[CTRL]);
        assert_eq!(keys.down(CTRL), Verdict::Swallow);
        assert_eq!(keys.up(CTRL), Verdict::Pass);
    }

    #[test]
    fn held_key_pressed_again_is_an_ordinary_key() {
        let mut keys = tracker(&[CTRL]);
        keys.up(CTRL);
        assert_eq!(keys.down(CTRL), Verdict::Swallow);
        assert_eq!(keys.up(CTRL), Verdict::Swallow);
    }

    #[test]
    fn after_stop_a_still_held_key_stays_swallowed_until_released() {
        let mut keys = tracker(&[]);
        keys.down(A);
        keys.stop_swallowing();
        assert_eq!(keys.down(A), Verdict::Swallow);
        assert!(!keys.all_swallowed_released());
        assert_eq!(keys.up(A), Verdict::Swallow);
        assert!(keys.all_swallowed_released());
        assert_eq!(keys.down(A), Verdict::Pass);
        assert_eq!(keys.up(A), Verdict::Pass);
    }

    #[test]
    fn after_stop_new_keys_pass() {
        let mut keys = tracker(&[]);
        keys.stop_swallowing();
        assert_eq!(keys.down(A), Verdict::Pass);
        assert!(keys.all_swallowed_released());
    }

    #[test]
    fn held_reflects_physical_state() {
        let mut keys = tracker(&[CTRL]);
        keys.down(A);
        assert_eq!(keys.held(), &HashSet::from([CTRL, A]));
        keys.up(CTRL);
        assert_eq!(keys.held(), &HashSet::from([A]));
    }

    #[test]
    fn ctrl_alt_del_needs_all_three() {
        assert!(tracker(&[CTRL, 0xA4, 0x2E]).ctrl_alt_del_held());
        assert!(tracker(&[0xA3, 0xA5, 0x6E, A]).ctrl_alt_del_held());
        assert!(!tracker(&[CTRL, 0xA4]).ctrl_alt_del_held());
        assert!(!tracker(&[CTRL, 0xA3, 0x2E]).ctrl_alt_del_held());
    }

    #[test]
    fn forget_keys_clears_everything_but_keeps_swallowing() {
        let mut keys = tracker(&[CTRL]);
        keys.down(A);
        keys.forget_keys();
        assert!(keys.held().is_empty());
        assert!(keys.all_swallowed_released());
        assert_eq!(keys.down(CTRL), Verdict::Swallow);
        assert_eq!(keys.up(CTRL), Verdict::Swallow);
    }
}
