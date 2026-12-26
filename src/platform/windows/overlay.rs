use std::cell::RefCell;
use std::time::Duration;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::{
    self, CombineModeReplace, FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath,
    GdipFillPath, GdipSetClipRect, GdipSetSmoothingMode, GdiplusStartup, GdiplusStartupInput, GpGraphics, SmoothingModeAntiAlias,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Error, PCWSTR, Result, w};

use crate::combo::Combo;
use crate::i18n::Language;
use crate::theme::{CASE, DIGITS_FONT, Rgb, TEXT_FONT, mix};

const CLASS_NAME: PCWSTR = w!("InputPauseOverlay");

#[derive(Default)]
struct View {
    remaining: String,
    hold: &'static str,
    hint: String,
    hold_progress: f32,
    monitors_changed: bool,
}

thread_local! {
    /// What the overlays show. Windows calls the window procedure without any context of ours, always on the lock thread.
    static VIEW: RefCell<View> = RefCell::default();
}

/// One black window over each monitor, showing the time left and the unlock button.
pub struct Overlays(Vec<HWND>);

impl Overlays {
    pub fn show(remaining: Duration, combo: Combo, language: Language) -> Result<Self> {
        let texts = language.texts();
        VIEW.set(View { remaining: clock(remaining), hold: texts.hold, hint: texts.unlock_hint.replace("{combo}", &combo.to_string()), hold_progress: 0.0, monitors_changed: false });
        // SAFETY: the class name, the callback and the module all live as long as the program, and `token` as long as the call.
        unsafe {
            let mut token = 0;
            let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
            GdiplusStartup(&mut token, &input, std::ptr::null_mut());
            for font in [TEXT_FONT, DIGITS_FONT] {
                let mut count = 0;
                AddFontMemResourceEx(font.as_ptr().cast(), font.len() as u32, None, &raw mut count);
            }
            let class = WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: GetModuleHandleW(None)?.into(),
                lpszClassName: CLASS_NAME,
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            };
            RegisterClassW(&class);
        }
        let overlays = cover_monitors()?;
        if !overlays.stay_in_front() {
            eprintln!("the overlay is not in the foreground");
        }
        Ok(overlays)
    }

    /// Returns true when the monitors changed and the button moved with them.
    pub fn update(&mut self, remaining: Duration, hold_progress: f32) -> Result<bool> {
        let (time_changed, hold_changed, monitors_changed) = VIEW.with_borrow_mut(|view| {
            let remaining = clock(remaining);
            let changes = (view.remaining != remaining, view.hold_progress != hold_progress, view.monitors_changed);
            view.remaining = remaining;
            view.hold_progress = hold_progress;
            view.monitors_changed = false;
            changes
        });
        self.stay_in_front();
        if monitors_changed {
            // The old windows go only after the new ones are up, so nothing is ever uncovered.
            *self = cover_monitors()?;
            return Ok(true);
        }
        if time_changed || hold_changed {
            for window in &self.0 {
                redraw(*window, Layout::of(*window).button());
            }
        }
        Ok(false)
    }

    /// Windows hands touchpad gestures only to the process in the foreground, so another window there would let them through.
    fn stay_in_front(&self) -> bool {
        // SAFETY: the array outlives the call, and the window belongs to this thread.
        unsafe {
            if self.0.contains(&GetForegroundWindow()) {
                return true;
            }
            // Windows lets a process take the foreground when it had the last input. This input does nothing, but it counts; PowerToys does the same.
            let nothing = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
            SendInput(&[nothing], size_of::<INPUT>() as i32);
            SetForegroundWindow(self.0[0]).as_bool()
        }
    }

    /// The unlock button on every monitor, in screen coordinates.
    pub fn unlock_button_rects(&self) -> Vec<RECT> {
        let on_screen = |window: &HWND| {
            let mut frame = RECT::default();
            // SAFETY: `frame` outlives the call.
            unsafe { GetWindowRect(*window, &mut frame).ok()? };
            Some(shifted(Layout::of(*window).button(), frame.left, frame.top))
        };
        self.0.iter().filter_map(on_screen).collect()
    }
}

impl Drop for Overlays {
    fn drop(&mut self) {
        for window in &self.0 {
            // SAFETY: the windows belong to this thread, and are still there to be unregistered.
            unsafe {
                let _ = WTSUnRegisterSessionNotification(*window);
                let _ = DestroyWindow(*window);
            }
        }
    }
}

fn cover_monitors() -> Result<Overlays> {
    let mut monitors: Vec<RECT> = Vec::new();
    // SAFETY: `collect_monitor` gets the address of `monitors` back during this call only.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(collect_monitor), LPARAM(&raw mut monitors as isize)) };
    if monitors.is_empty() {
        return Err(Error::from_thread());
    }

    // An early return drops this and closes the windows made so far.
    let mut overlays = Overlays(Vec::new());
    for monitor in monitors {
        let (width, height) = (monitor.right - monitor.left, monitor.bottom - monitor.top);
        // SAFETY: the class was registered in `show`.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                CLASS_NAME,
                w!("InputPause"),
                WS_POPUP | WS_VISIBLE,
                monitor.left,
                monitor.top,
                width,
                height,
                None,
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?
        };
        overlays.0.push(window);
        // SAFETY: the window was made above. `Overlays::drop` ends the registration.
        if let Err(error) = unsafe { WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) } {
            eprintln!("Win+L will not end the lock: {error}");
        }
    }
    Ok(overlays)
}

unsafe extern "system" fn collect_monitor(_: HMONITOR, _: HDC, monitor: *mut RECT, monitors: LPARAM) -> BOOL {
    // SAFETY: Windows passes a valid rectangle, and `monitors` is the vector `cover_monitors` handed in.
    unsafe { (*(monitors.0 as *mut Vec<RECT>)).push(*monitor) };
    true.into()
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_PAINT => paint(window),
        // Painting covers every pixel itself; erasing first would only flicker.
        WM_ERASEBKGND => return LRESULT(1),
        WM_DISPLAYCHANGE | WM_DPICHANGED => VIEW.with_borrow_mut(|view| view.monitors_changed = true),
        // Another program may close the window, as taskkill does. That has to end the whole lock, or input would stay blocked with nothing on the screen.
        // SAFETY: takes no pointers.
        WM_CLOSE => unsafe { PostQuitMessage(0) },
        // Win+L cannot be blocked, and the hooks also reach the sign-in screen's front page: staying on would keep the user out until the timer ends.
        // SAFETY: takes no pointers.
        WM_WTSSESSION_CHANGE if wparam.0 as u32 == WTS_SESSION_LOCK => unsafe { PostQuitMessage(0) },
        // SAFETY: passes on exactly what Windows handed in.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

/// Paints at once instead of waiting for a turn: while the button is held it changes on every message, so the first window would always be due again before the next one ever got painted.
fn redraw(window: HWND, area: RECT) {
    // SAFETY: `area` outlives the calls. `VIEW` is not borrowed here, which painting needs.
    unsafe {
        let _ = InvalidateRect(Some(window), Some(&area), false);
        let _ = UpdateWindow(window);
    }
}

/// Draws into a bitmap first and copies it over in one step, so the button does not flicker while it fills.
fn paint(window: HWND) {
    let layout = Layout::of(window);
    // SAFETY: every handle made here is released here, after the objects using it are deselected.
    unsafe {
        let mut request = PAINTSTRUCT::default();
        let screen = BeginPaint(window, &mut request);
        let area = request.rcPaint;
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let canvas = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let previous = SelectObject(canvas, bitmap.into());
        VIEW.with_borrow(|view| draw(canvas, POINT { x: area.left, y: area.top }, &layout, view));
        let _ = BitBlt(screen, area.left, area.top, width, height, Some(canvas), 0, 0, SRCCOPY);
        SelectObject(canvas, previous);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(canvas);
        let _ = EndPaint(window, &request);
    }
}

/// Where things go on one monitor, in that window's own coordinates.
struct Layout {
    width: i32,
    height: i32,
    /// Pixels per point: 1.0 at 100 % display scaling.
    scale: f32,
}

impl Layout {
    fn of(window: HWND) -> Self {
        let mut client = RECT::default();
        // SAFETY: `client` outlives the call. On failure it stays empty and nothing is drawn.
        let dpi = unsafe {
            let _ = GetClientRect(window, &mut client);
            GetDpiForWindow(window)
        };
        Self { width: client.right, height: client.bottom, scale: dpi as f32 / 96.0 }
    }

    fn pixels(&self, points: i32) -> i32 {
        (points as f32 * self.scale) as i32
    }

    /// An area in points, placed relative to the middle of the screen.
    fn area(&self, left: i32, top: i32, width: i32, height: i32) -> RECT {
        let (left, top) = (self.width / 2 + self.pixels(left), self.height / 2 + self.pixels(top));
        RECT { left, top, right: left + self.pixels(width), bottom: top + self.pixels(height) }
    }

    fn button(&self) -> RECT {
        self.area(-140, -190, 280, 270)
    }

    fn hint(&self) -> RECT {
        self.area(-400, 110, 800, 30)
    }
}

/// `origin` is the point of the window that lands in the top left corner of `canvas`.
fn draw(canvas: HDC, origin: POINT, layout: &Layout, view: &View) {
    let place = |area: RECT| shifted(area, -origin.x, -origin.y);
    // SAFETY: takes no pointers; a new bitmap starts out black, but this also covers a reused one.
    unsafe {
        let _ = PatBlt(canvas, 0, 0, layout.width, layout.height, BLACKNESS);
        SetBkMode(canvas, TRANSPARENT);
    }
    let body = place(layout.button());
    // The key goes down under the finger, as the one in the main window does.
    let travel = if view.hold_progress > 0.0 { layout.pixels(14) } else { 0 };
    let body = RECT { top: body.top + travel, ..body };
    let (side, rim) = (layout.pixels(16), layout.pixels(6));
    let top = RECT { left: body.left + side, top: body.top + rim, right: body.right - side, bottom: body.top + layout.pixels(240) };
    draw_key(canvas, body, top, layout.scale, view.hold_progress);
    write(canvas, w!("InputPause Digits"), &view.remaining, RECT { bottom: top.bottom - layout.pixels(50), ..top }, layout.pixels(96), [0xFF; 3]);
    write(canvas, w!("InputPause Text"), view.hold, RECT { top: top.bottom - layout.pixels(76), ..top }, layout.pixels(20), [0xFF; 3]);
    write(canvas, w!("InputPause Text"), &view.hint, place(layout.hint()), layout.pixels(20), [0xB6, 0xBC, 0xCB]);
}

fn write(canvas: HDC, font: PCWSTR, text: &str, mut area: RECT, size: i32, [red, green, blue]: Rgb) {
    let mut description = LOGFONTW { lfHeight: -size, lfQuality: ANTIALIASED_QUALITY, ..Default::default() };
    let mut text: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: the font is deselected before it is deleted, and all pointers outlive the calls.
    unsafe {
        for (slot, letter) in description.lfFaceName.iter_mut().zip(font.as_wide()) {
            *slot = *letter;
        }
        let font = CreateFontIndirectW(&description);
        let previous = SelectObject(canvas, font.into());
        SetTextColor(canvas, COLORREF(u32::from_le_bytes([red, green, blue, 0])));
        DrawTextW(canvas, &mut text, &mut area, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(canvas, previous);
        let _ = DeleteObject(font.into());
    }
}

/// The big key, filling from the bottom up while it is held. GDI+ instead of GDI, whose curves have jagged edges.
fn draw_key(canvas: HDC, body: RECT, top: RECT, scale: f32, progress: f32) {
    let black = [0; 3];
    let filled = (top.bottom - top.top) as f32 * progress;
    // SAFETY: GDI+ was started in `Overlays::show`; everything created here is deleted here.
    unsafe {
        let mut graphics = std::ptr::null_mut();
        if GdipCreateFromHDC(canvas, &mut graphics) != GdiPlus::Ok {
            return;
        }
        GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
        fill_rounded(graphics, body, 32.0 * scale, mix(black, CASE, 0.5));
        fill_rounded(graphics, top, 24.0 * scale, mix(black, CASE, 0.25));
        GdipSetClipRect(graphics, top.left as f32, top.bottom as f32 - filled, (top.right - top.left) as f32, filled + 1.0, CombineModeReplace);
        fill_rounded(graphics, top, 24.0 * scale, CASE);
        GdipDeleteGraphics(graphics);
    }
}

/// # Safety
/// `graphics` must be a live GDI+ graphics object.
unsafe fn fill_rounded(graphics: *mut GpGraphics, area: RECT, radius: f32, [red, green, blue]: Rgb) {
    let size = 2.0 * radius;
    let (left, top, right, bottom) = (area.left as f32, area.top as f32, area.right as f32 - size, area.bottom as f32 - size);
    // SAFETY: the caller vouches for `graphics`; the path and the brush are created and deleted here.
    unsafe {
        let (mut path, mut brush) = (std::ptr::null_mut(), std::ptr::null_mut());
        GdipCreatePath(FillModeAlternate, &mut path);
        for (x, y, start) in [(left, top, 180.0), (right, top, 270.0), (right, bottom, 0.0), (left, bottom, 90.0)] {
            GdipAddPathArc(path, x, y, size, size, start, 90.0);
        }
        GdipClosePathFigure(path);
        GdipCreateSolidFill(u32::from_be_bytes([0xFF, red, green, blue]), &mut brush);
        GdipFillPath(graphics, brush.cast(), path);
        GdipDeleteBrush(brush.cast());
        GdipDeletePath(path);
    }
}

fn shifted(area: RECT, x: i32, y: i32) -> RECT {
    RECT { left: area.left + x, top: area.top + y, right: area.right + x, bottom: area.bottom + y }
}

/// Rounds up, so a two-minute lock starts at 2:00 and the clock reaches 0:00 only when the lock ends.
fn clock(remaining: Duration) -> String {
    let seconds = remaining.as_millis().div_ceil(1000);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_rounds_up() {
        assert_eq!(clock(Duration::from_secs(120)), "2:00");
        assert_eq!(clock(Duration::from_millis(119_001)), "2:00");
        assert_eq!(clock(Duration::from_millis(9_000)), "0:09");
        assert_eq!(clock(Duration::from_millis(1)), "0:01");
        assert_eq!(clock(Duration::ZERO), "0:00");
    }

    #[test]
    fn everything_fits_a_small_scaled_screen() {
        let layout = Layout { width: 1366, height: 768, scale: 1.25 };
        assert!(layout.button().top >= 0);
        assert!(layout.hint().bottom <= layout.height);
    }
}
