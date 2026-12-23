use windows::UI::Input::{TouchpadGesturesController, TouchpadGlobalGestureKinds};
use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize};
use windows::core::{Error, Result};

/// Takes the three-, four- and five-finger touchpad gestures away from Windows and ignores them, for as long as this process is in the foreground.
pub struct GestureBlock(TouchpadGesturesController);

impl GestureBlock {
    /// Needs a thread with a message loop. Fails on Windows versions without the API.
    pub fn start() -> Result<Self> {
        // SAFETY: called on the lock thread, which uses no other COM threading model.
        unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
        if !TouchpadGesturesController::IsSupported()? {
            return Err(Error::new(windows::Win32::Foundation::E_NOTIMPL, "this Windows version does not support it"));
        }
        let controller = TouchpadGesturesController::CreateForProcess()?;
        let every_kind = TouchpadGlobalGestureKinds(0b11_1111);
        controller.SetSupportedGestures(every_kind)?;
        controller.SetEnabled(true)?;
        Ok(Self(controller))
    }
}

impl Drop for GestureBlock {
    fn drop(&mut self) {
        // Nothing to do on failure: the registration ends with the process anyway.
        let _ = self.0.SetEnabled(false);
    }
}
