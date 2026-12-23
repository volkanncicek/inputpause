use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, Result, w};

use super::gestures::GestureBlock;
use super::hooks::{Hooks, InputEvent};
use crate::cli::LockArgs;
use crate::session::{Phase, Session};
use crate::unlock::{ComboHold, RingHold};

/// The whole life of the lock process: returns once input is back.
pub fn run(args: LockArgs) -> Result<()> {
    // SAFETY: takes no pointers. Without it Windows scales our window sizes, and the hook's mouse positions no longer match them.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };

    let duration = Duration::from_secs(args.seconds);
    end_process_after(duration + Duration::from_secs(10));
    let mut session = Session::start(duration, Instant::now());
    let overlay = show_overlay()?;
    let (sink, events) = channel();
    let hooks = Hooks::install(sink)?;
    // SAFETY: takes no pointers; there is no callback.
    if unsafe { SetTimer(None, 0, 50, None) } == 0 {
        return Err(Error::from_thread());
    }
    // Gestures are extra protection: a lock without them is still worth having.
    let mut gestures = GestureBlock::start().inspect_err(|error| eprintln!("touchpad gestures stay on: {error}")).ok();

    let mut ring = RingHold::default();
    let mut combo = ComboHold::new(args.combo);
    let mut released = false;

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
                InputEvent::Pointer(event) => ring.pointer(event, now),
                InputEvent::CtrlAltDel => session.unlock(now),
            }
        }
        if ring.complete(now) || combo.complete(now) {
            session.unlock(now);
        }
        session.tick(now, hooks.all_swallowed_released());

        if !released && !matches!(session.phase(), Phase::Locked { .. }) {
            released = true;
            hooks.release();
            // SAFETY: the window belongs to this thread.
            unsafe { DestroyWindow(overlay)? };
            gestures = None;
        }
        if session.phase() == Phase::Done {
            let unreleased = hooks.unreleased();
            if !unreleased.is_empty() {
                eprintln!("ended without a key-up for {unreleased:#04x?}");
            }
            break;
        }
    }
    drop(gestures);
    Ok(())
}

/// The last resort for a lock whose main thread hangs: Windows removes the hooks and the overlay of a process that has ended.
fn end_process_after(limit: Duration) {
    thread::spawn(move || {
        thread::sleep(limit);
        // SAFETY: ends only this process. Unlike std::process::exit it runs no cleanup code that could hang as well.
        let _ = unsafe { TerminateProcess(GetCurrentProcess(), 3) };
    });
}

fn show_overlay() -> Result<HWND> {
    // SAFETY: the class name, the callback and the module all live as long as the program.
    unsafe {
        let module = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(on_overlay_message),
            hInstance: module.into(),
            lpszClassName: w!("InputPauseOverlay"),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&class);
        let [left, top, width, height] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|metric| GetSystemMetrics(metric));
        let overlay = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, class.lpszClassName, w!("InputPause"), WS_POPUP | WS_VISIBLE, left, top, width, height, None, None, Some(module.into()), None)?;
        if !SetForegroundWindow(overlay).as_bool() {
            eprintln!("the overlay is not in the foreground");
        }
        Ok(overlay)
    }
}

unsafe extern "system" fn on_overlay_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_CLOSE {
        // Another program may close the window, as taskkill does. That has to end the whole lock, or input would stay blocked with nothing on the screen.
        // SAFETY: takes no pointers.
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    // SAFETY: passes on exactly what Windows handed in.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
