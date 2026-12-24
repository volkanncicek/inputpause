use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, SetThreadExecutionState};
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, MSG, SetTimer};
use windows::core::{Error, Result};

use super::gestures::GestureBlock;
use super::hooks::{Hooks, InputEvent};
use super::overlay::Overlays;
use crate::cli::LockArgs;
use crate::lock_client::HUNG;
use crate::session::{Phase, Session};
use crate::unlock::{ButtonHold, ComboHold};

/// The whole life of the lock process: returns once input is back.
pub fn run(args: LockArgs) -> Result<()> {
    // SAFETY: takes no pointers. Without it Windows scales our window sizes, and the hook's mouse positions no longer match them.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };

    // No line means the main window is gone or the user cancelled.
    if args.wait && !matches!(std::io::stdin().read_line(&mut String::new()), Ok(1..)) {
        return Ok(());
    }

    let duration = Duration::from_secs(args.seconds);
    // Well past the seconds a held key can delay the end, so it never cuts a working lock short.
    end_process_after(duration + Duration::from_secs(10));
    let mut session = Session::start(duration, Instant::now());
    let mut overlays = Some(Overlays::show(duration, args.combo, args.language)?);
    // SAFETY: takes no pointers. It holds until this thread, and with it the process, ends.
    unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED) };
    let (sink, events) = channel();
    let hooks = Hooks::install(sink)?;
    hooks.set_unlock_button_rects(overlays.iter().flat_map(Overlays::unlock_button_rects).collect());
    // SAFETY: takes no pointers; there is no callback.
    if unsafe { SetTimer(None, 0, 50, None) } == 0 {
        return Err(Error::from_thread());
    }
    // Gestures are extra protection: a lock without them is still worth having.
    let mut gestures = GestureBlock::start().inspect_err(|error| eprintln!("touchpad gestures stay on: {error}")).ok();

    let mut button = ButtonHold::default();
    let mut combo = ComboHold::new(args.combo);

    // For trying out what ends a lock that hangs.
    if cfg!(debug_assertions) && std::env::var_os("INPUTPAUSE_DEBUG_HANG").is_some() {
        thread::sleep(Duration::MAX);
    }

    let mut message = MSG::default();
    // SAFETY: `message` outlives each call. The result is -1 on error, which must end the lock as well.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        // SAFETY: `message` was filled in by GetMessageW.
        unsafe { DispatchMessageW(&message) };

        // The clock decides when the lock ends, whichever message woke the loop.
        let now = Instant::now();
        for event in events.try_iter() {
            match event {
                InputEvent::Keys { held } => combo.keys(&held, now),
                InputEvent::Pointer(event) => button.pointer(event, now),
                InputEvent::CtrlAltDel => session.unlock(now),
            }
        }
        if button.complete(now) || combo.complete(now) {
            session.unlock(now);
        }
        session.tick(now, hooks.all_swallowed_released());

        if !matches!(session.phase(), Phase::Locked { .. }) && overlays.take().is_some() {
            hooks.release();
            gestures.take();
        }
        if let Some(overlays) = &mut overlays
            && overlays.update(session.remaining(now), button.progress(now))?
        {
            hooks.set_unlock_button_rects(overlays.unlock_button_rects());
        }
        if session.phase() == Phase::Done {
            let unreleased = hooks.unreleased();
            if !unreleased.is_empty() {
                eprintln!("ended without a key-up for {unreleased:#04x?}");
            }
            break;
        }
    }
    Ok(())
}

/// The last resort for a lock whose main thread hangs: Windows removes the hooks and the overlay of a process that has ended.
fn end_process_after(limit: Duration) {
    thread::spawn(move || {
        thread::sleep(limit);
        // SAFETY: ends only this process. Unlike std::process::exit it runs no cleanup code that could hang as well.
        let _ = unsafe { TerminateProcess(GetCurrentProcess(), HUNG) };
    });
}
