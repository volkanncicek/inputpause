mod gestures;
mod hooks;
pub mod lock;
mod overlay;

use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

/// Lets the lock process put its window in front. Windows grants that only while this process is in front itself, and without it touchpad gestures are not blocked.
pub fn allow_foreground(process_id: u32) {
    // SAFETY: takes no pointers. On failure the lock still blocks everything else.
    let _ = unsafe { AllowSetForegroundWindow(process_id) };
}
