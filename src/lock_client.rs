use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use std::{env, io};

use crate::combo::Combo;
use crate::i18n::Language;

/// Time past the lock's own length before it counts as hung. The lock process ends itself earlier than this, so it covers only a process that cannot even do that; starting up slowly must not count.
const MARGIN: Duration = Duration::from_secs(20);

/// The exit code of a lock process that hung and ended itself.
pub const HUNG: u32 = 3;

#[derive(Debug, PartialEq)]
pub enum LockEnd {
    Finished,
    /// It could not start, or broke off.
    Failed,
    /// It stopped responding and was ended, by itself or from here.
    Hung,
}

/// The main window's side of a lock: starts the lock process and kills it if it overruns. Dropping it before `begin` cancels the lock.
pub struct LockClient {
    process: Child,
    duration: Duration,
    locked_since: Option<Instant>,
}

impl LockClient {
    /// Starts the process, which then waits for `begin`.
    pub fn prepare(duration: Duration, combo: Combo, language: Language) -> io::Result<Self> {
        let process = Command::new(env::current_exe()?)
            .args(["--lock", &duration.as_secs().to_string(), "--wait"])
            .args(["--combo", &combo.to_string()])
            .args(["--language", language.code()])
            .stdin(Stdio::piped())
            .spawn()?;
        Ok(Self { process, duration, locked_since: None })
    }

    pub fn process_id(&self) -> u32 {
        self.process.id()
    }

    pub fn begin(&mut self, now: Instant) -> io::Result<()> {
        let pipe = self.process.stdin.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        pipe.write_all(b"\n")?;
        self.locked_since = Some(now);
        Ok(())
    }

    /// `None` while the lock runs. Call it regularly: this is the watchdog.
    pub fn poll(&mut self, now: Instant) -> Option<LockEnd> {
        match self.process.try_wait() {
            Ok(Some(status)) if status.success() => Some(LockEnd::Finished),
            Ok(Some(status)) if status.code() == Some(HUNG as i32) => Some(LockEnd::Hung),
            Ok(Some(_)) => Some(LockEnd::Failed),
            Ok(None) | Err(_) if self.locked_since.is_some_and(|since| overdue(since, self.duration, now)) => {
                let _ = self.process.kill();
                Some(LockEnd::Hung)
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
