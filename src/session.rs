use std::time::{Duration, Instant};

/// How long a key that never comes up can hold back the end of the lock.
const RELEASE_LIMIT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    Locked {
        deadline: Instant,
    },
    /// Input is back, but key-ups of keys pressed during the lock are still swallowed so other apps never see half a key press.
    Releasing {
        since: Instant,
    },
    Done,
}

/// Decides when a lock ends. The caller passes the time in, so tests need no waiting.
pub struct Session {
    phase: Phase,
}

impl Session {
    pub fn start(duration: Duration, now: Instant) -> Self {
        Self { phase: Phase::Locked { deadline: now + duration } }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn remaining(&self, now: Instant) -> Duration {
        match self.phase {
            Phase::Locked { deadline } => deadline.saturating_duration_since(now),
            Phase::Releasing { .. } | Phase::Done => Duration::ZERO,
        }
    }

    pub fn unlock(&mut self, now: Instant) {
        if let Phase::Locked { .. } = self.phase {
            self.phase = Phase::Releasing { since: now };
        }
    }

    pub fn tick(&mut self, now: Instant, all_keys_released: bool) {
        match self.phase {
            Phase::Locked { deadline } if now >= deadline => self.unlock(now),
            Phase::Releasing { since } if all_keys_released || now >= since + RELEASE_LIMIT => self.phase = Phase::Done,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    fn locked() -> (Session, Instant) {
        let start = Instant::now();
        (Session::start(MINUTE, start), start)
    }

    #[test]
    fn starts_locked_with_deadline() {
        let (session, start) = locked();
        assert_eq!(session.phase(), Phase::Locked { deadline: start + MINUTE });
    }

    #[test]
    fn tick_before_deadline_stays_locked() {
        let (mut session, start) = locked();
        session.tick(start + seconds(59), true);
        assert_eq!(session.phase(), Phase::Locked { deadline: start + MINUTE });
    }

    #[test]
    fn tick_at_deadline_releases() {
        let (mut session, start) = locked();
        session.tick(start + MINUTE, false);
        assert_eq!(session.phase(), Phase::Releasing { since: start + MINUTE });
    }

    #[test]
    fn tick_long_after_deadline_releases_at_once() {
        let (mut session, start) = locked();
        let after_sleep = start + seconds(3600);
        session.tick(after_sleep, false);
        assert_eq!(session.phase(), Phase::Releasing { since: after_sleep });
    }

    #[test]
    fn unlock_releases_early() {
        let (mut session, start) = locked();
        session.unlock(start + seconds(10));
        assert_eq!(session.phase(), Phase::Releasing { since: start + seconds(10) });
    }

    #[test]
    fn unlock_while_releasing_keeps_original_since() {
        let (mut session, start) = locked();
        session.unlock(start + seconds(10));
        session.unlock(start + seconds(12));
        assert_eq!(session.phase(), Phase::Releasing { since: start + seconds(10) });
    }

    #[test]
    fn unlock_when_done_stays_done() {
        let (mut session, start) = locked();
        session.unlock(start);
        session.tick(start, true);
        session.unlock(start + seconds(1));
        assert_eq!(session.phase(), Phase::Done);
    }

    #[test]
    fn releasing_waits_for_keys() {
        let (mut session, start) = locked();
        session.unlock(start);
        session.tick(start + seconds(4), false);
        assert_eq!(session.phase(), Phase::Releasing { since: start });
        session.tick(start + seconds(4), true);
        assert_eq!(session.phase(), Phase::Done);
    }

    #[test]
    fn releasing_gives_up_after_5s() {
        let (mut session, start) = locked();
        session.unlock(start);
        session.tick(start + seconds(5), false);
        assert_eq!(session.phase(), Phase::Done);
    }

    #[test]
    fn remaining_counts_down_to_zero() {
        let (mut session, start) = locked();
        assert_eq!(session.remaining(start), MINUTE);
        assert_eq!(session.remaining(start + seconds(45)), seconds(15));
        assert_eq!(session.remaining(start + seconds(90)), Duration::ZERO);
        session.unlock(start);
        assert_eq!(session.remaining(start), Duration::ZERO);
    }
}
