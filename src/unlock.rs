use std::collections::HashSet;
use std::time::{Duration, Instant};

use crate::combo::Combo;

const BUTTON_HOLD: Duration = Duration::from_secs(3);
const COMBO_HOLD: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PointerEvent {
    /// `synthesized` marks a click Windows made out of a touch, which a cloth on a touch screen produces too.
    Down {
        inside: bool,
        synthesized: bool,
    },
    Move {
        inside: bool,
    },
    Up,
}

/// Early unlock by holding the left button on the button.
#[derive(Default)]
pub struct ButtonHold {
    since: Option<Instant>,
}

impl ButtonHold {
    pub fn pointer(&mut self, event: PointerEvent, now: Instant) {
        match event {
            PointerEvent::Down { inside: true, synthesized: false } => self.since = Some(now),
            PointerEvent::Move { inside: true } => {}
            PointerEvent::Down { .. } | PointerEvent::Move { inside: false } | PointerEvent::Up => self.since = None,
        }
    }

    /// From 0.0 to 1.0, for drawing the button.
    pub fn progress(&self, now: Instant) -> f32 {
        (held_for(self.since, now).as_secs_f32() / BUTTON_HOLD.as_secs_f32()).min(1.0)
    }

    pub fn complete(&self, now: Instant) -> bool {
        held_for(self.since, now) >= BUTTON_HOLD
    }
}

/// Early unlock by holding the key combo and nothing else.
pub struct ComboHold {
    combo: Combo,
    since: Option<Instant>,
}

impl ComboHold {
    pub fn new(combo: Combo) -> Self {
        Self { combo, since: None }
    }

    /// Call on every key event with the keys that are down after it.
    pub fn keys(&mut self, held: &HashSet<u16>, now: Instant) {
        // Key repeat calls this again and again; the hold still counts from the first time.
        self.since = if self.combo.held_alone(held) { self.since.or(Some(now)) } else { None };
    }

    pub fn complete(&self, now: Instant) -> bool {
        held_for(self.since, now) >= COMBO_HOLD
    }
}

fn held_for(since: Option<Instant>, now: Instant) -> Duration {
    since.map_or(Duration::ZERO, |since| now.saturating_duration_since(since))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRESS: PointerEvent = PointerEvent::Down { inside: true, synthesized: false };
    const CTRL: u16 = 0xA2;
    const RIGHT_CTRL: u16 = 0xA3;
    const SHIFT: u16 = 0xA0;
    const U: u16 = 0x55;

    fn millis(count: u64) -> Duration {
        Duration::from_millis(count)
    }

    fn button(events: &[(u64, PointerEvent)]) -> (ButtonHold, Instant) {
        let start = Instant::now();
        let mut button = ButtonHold::default();
        for (at, event) in events {
            button.pointer(*event, start + millis(*at));
        }
        (button, start)
    }

    fn combo(events: &[(u64, &[u16])]) -> (ComboHold, Instant) {
        let start = Instant::now();
        let mut hold = ComboHold::new(Combo::default());
        for (at, held) in events {
            hold.keys(&held.iter().copied().collect(), start + millis(*at));
        }
        (hold, start)
    }

    #[test]
    fn button_hold_3s_completes() {
        let (button, start) = button(&[(0, PRESS), (1500, PointerEvent::Move { inside: true })]);
        assert!(!button.complete(start + millis(2999)));
        assert!(button.complete(start + millis(3000)));
        assert_eq!(button.progress(start + millis(1500)), 0.5);
        assert_eq!(button.progress(start + millis(9000)), 1.0);
    }

    #[test]
    fn button_release_or_leaving_cancels() {
        for event in [PointerEvent::Up, PointerEvent::Move { inside: false }] {
            let (button, start) = button(&[(0, PRESS), (2000, event), (2100, PointerEvent::Move { inside: true })]);
            assert!(!button.complete(start + millis(9000)), "{event:?}");
            assert_eq!(button.progress(start + millis(9000)), 0.0);
        }
    }

    #[test]
    fn button_ignores_presses_outside_and_from_touch() {
        for event in [PointerEvent::Down { inside: false, synthesized: false }, PointerEvent::Down { inside: true, synthesized: true }] {
            let (button, start) = button(&[(0, event), (100, PointerEvent::Move { inside: true })]);
            assert!(!button.complete(start + millis(9000)), "{event:?}");
        }
    }

    #[test]
    fn combo_hold_2s_completes() {
        let (hold, start) = combo(&[(0, &[CTRL]), (100, &[CTRL, SHIFT]), (1000, &[CTRL, SHIFT, U]), (1500, &[CTRL, SHIFT, U])]);
        assert!(!hold.complete(start + millis(2999)));
        assert!(hold.complete(start + millis(3000)));
    }

    #[test]
    fn combo_right_modifier_counts() {
        let (hold, start) = combo(&[(0, &[RIGHT_CTRL, SHIFT, U])]);
        assert!(hold.complete(start + millis(2000)));
    }

    #[test]
    fn combo_partial_or_with_extra_key_never_completes() {
        for held in [&[CTRL, U][..], &[CTRL, SHIFT], &[CTRL, SHIFT, U, 0x41], &[CTRL, SHIFT, U, 0xA4], &[]] {
            let (hold, start) = combo(&[(0, held)]);
            assert!(!hold.complete(start + millis(9000)), "{held:?}");
        }
    }

    #[test]
    fn combo_disturbed_starts_over() {
        let (hold, start) = combo(&[(0, &[CTRL, SHIFT, U]), (1900, &[CTRL, SHIFT, U, 0x41]), (1950, &[CTRL, SHIFT, U])]);
        assert!(!hold.complete(start + millis(3949)));
        assert!(hold.complete(start + millis(3950)));
    }
}
