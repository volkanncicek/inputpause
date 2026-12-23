//! The look both windows share, although egui draws one and GDI the other.

pub type Rgb = [u8; 3];

/// The keyboard the one big key sits in.
pub const CASE: Rgb = [0x2A, 0x4B, 0xD7];
/// Printing on the key, and the darkest shade of the case.
pub const INK: Rgb = [0x16, 0x25, 0x6B];
/// Secondary text on the case.
pub const SOFT: Rgb = [0xC9, 0xD4, 0xFF];

/// Archivo, cut down to the letters the app needs; its licence is next to the files.
pub const TEXT_FONT: &[u8] = include_bytes!("../assets/fonts/text.ttf");
/// The narrower, heavier cut for the big numbers.
pub const DIGITS_FONT: &[u8] = include_bytes!("../assets/fonts/digits.ttf");

/// Mixes from `a` at 0.0 to `b` at 1.0.
pub fn mix(a: Rgb, b: Rgb, share: f32) -> Rgb {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * share) as u8)
}
