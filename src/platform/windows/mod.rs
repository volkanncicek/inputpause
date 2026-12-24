mod gestures;
mod hooks;
pub mod lock;
mod overlay;

pub use hooks::held_keys;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DwmSetWindowAttribute};

use crate::theme::Rgb;

/// Gives the title bar the colour of the window below it. Windows 10 does not know the setting and keeps its own colour.
pub fn tint_title_bar(window: isize, [red, green, blue]: Rgb) {
    let color = u32::from_le_bytes([red, green, blue, 0]);
    // SAFETY: `color` outlives the call and has the size given.
    let _ = unsafe { DwmSetWindowAttribute(HWND(window as *mut _), DWMWA_CAPTION_COLOR, (&raw const color).cast(), size_of_val(&color) as u32) };
}
