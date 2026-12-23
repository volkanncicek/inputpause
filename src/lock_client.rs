use std::process::{Child, Command};
use std::time::{Duration, Instant};
use std::{env, io};

use crate::combo::Combo;
use crate::i18n::Language;

/// Time past the lock's own length before it counts as hung. The lock process ends itself earlier than this, so it covers only a process that cannot even do that; starting up slowly must not count.
const MARGIN: Duration = Duration::from_secs(20);

#[derive(Debug, PartialEq)]
pub enum LockEnd {
    Finished,
    Failed,
    Killed,
}

/// The main window's side of a lock: starts the lock process and kills it if it overruns.
pub struct LockClient {
    process: Child,
    started: Instant,
    duration: Duration,
}

impl LockClient {
    pub fn start(duration: Duration, combo: Combo, language: Language) -> io::Result<Self> {
        let process = Command::new(env::current_exe()?).args(["--lock", &duration.as_secs().to_string()]).args(["--combo", &combo.to_string()]).args(["--language", language.code()]).spawn()?;
        Ok(Self { process, started: Instant::now(), duration })
    }

    /// `None` while the lock runs. Call it regularly: this is the watchdog.
    pub fn poll(&mut self, now: Instant) -> Option<LockEnd> {
        match self.process.try_wait() {
            Ok(Some(status)) if status.success() => Some(LockEnd::Finished),
            Ok(Some(_)) => Some(LockEnd::Failed),
            Ok(None) | Err(_) if overdue(self.started, self.duration, now) => {
                let _ = self.process.kill();
                Some(LockEnd::Killed)
            }
            Ok(None) | Err(_) => None,
        }
    }
}

fn overdue(started: Instant, duration: Duration, now: Instant) -> bool {
    now.saturating_duration_since(started) > duration + MARGIN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overdue_only_after_the_margin() {
        let start = Instant::now();
        let after = |seconds| overdue(start, Duration::from_secs(60), start + Duration::from_secs(seconds));
        assert!(!after(60));
        assert!(!after(80));
        assert!(after(81));
    }
}
