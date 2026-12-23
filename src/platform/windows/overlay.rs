use std::cell::RefCell;
use std::time::Duration;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::{
    self, GdipCreateFromHDC, GdipCreatePen1, GdipDeleteGraphics, GdipDeletePen, GdipDrawArc, GdipSetSmoothingMode, GdiplusStartup, GdiplusStartupInput, SmoothingModeAntiAlias, UnitPixel,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Error, PCWSTR, Result, w};

use crate::combo::Combo;
use crate::i18n::Language;

const CLASS_NAME: PCWSTR = w!("InputPauseOverlay");
const WHITE: COLORREF = COLORREF(0x00F2_F2F2);
const GREY: COLORREF = COLORREF(0x00B0_B0B0);

struct View {
    remaining: String,
    remaining_label: &'static str,
    hold: &'static str,
    hint: String,
    ring_progress: f32,
    monitors_changed: bool,
}

thread_local! {
    /// What the overlays show. Windows calls the window procedure without any context of ours, always on the lock thread.
    static VIEW: RefCell<Option<View>> = const { RefCell::new(None) };
}

/// One black window over each monitor, showing the time left and the unlock ring.
pub struct Overlays(Vec<HWND>);

impl Overlays {
    pub fn show(remaining: Duration, combo: Combo, language: Language) -> Result<Self> {
        let texts = language.texts();
        VIEW.set(Some(View {
            remaining: clock(remaining),
            remaining_label: texts.remaining,
            hold: texts.hold,
            hint: texts.unlock_hint.replace("{combo}", &combo.to_string()),
            ring_progress: 0.0,
            monitors_changed: false,
        }));
        // SAFETY: the class name, the callback and the module all live as long as the program, and `token` as long as the call.
        unsafe {
            let mut token = 0;
            let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
            GdiplusStartup(&mut token, &input, std::ptr::null_mut());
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
        Ok(Self(cover_monitors()?))
    }

    /// Returns true when the monitors changed and the ring moved with them.
    pub fn update(&mut self, remaining: Duration, ring_progress: f32) -> Result<bool> {
        let (time_changed, ring_changed, monitors_changed) = VIEW.with_borrow_mut(|view| {
            let Some(view) = view else { return (false, false, false) };
            let remaining = clock(remaining);
            let changes = (view.remaining != remaining, view.ring_progress != ring_progress, view.monitors_changed);
            view.remaining = remaining;
            view.ring_progress = ring_progress;
            view.monitors_changed = false;
            changes
        });
        if monitors_changed {
            // The old windows go only after the new ones are up, so nothing is ever uncovered.
            let old = std::mem::replace(self, Self(cover_monitors()?));
            drop(old);
            return Ok(true);
        }
        for window in &self.0 {
            let layout = Layout::of(*window);
            if time_changed {
                redraw(*window, layout.time());
            }
            if ring_changed {
                redraw(*window, layout.ring());
            }
        }
        Ok(false)
    }

    /// The ring on every monitor, in screen coordinates.
    pub fn ring_rects(&self) -> Vec<RECT> {
        let on_screen = |window: &HWND| {
            let mut frame = RECT::default();
            // SAFETY: `frame` outlives the call.
            unsafe { GetWindowRect(*window, &mut frame).ok()? };
            Some(shifted(Layout::of(*window).ring(), frame.left, frame.top))
        };
        self.0.iter().filter_map(on_screen).collect()
    }
}

impl Drop for Overlays {
    fn drop(&mut self) {
        for window in &self.0 {
            // SAFETY: the windows belong to this thread.
            let _ = unsafe { DestroyWindow(*window) };
        }
    }
}

fn cover_monitors() -> Result<Vec<HWND>> {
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
        // SAFETY: the window was made above. Windows drops the registration together with the window.
        unsafe { WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION)? };
    }
    // Windows hands touchpad gestures only to the foreground process.
    // SAFETY: the window was made above.
    if !unsafe { SetForegroundWindow(overlays.0[0]) }.as_bool() {
        eprintln!("the overlay is not in the foreground");
    }
    Ok(std::mem::take(&mut overlays.0))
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
        WM_DISPLAYCHANGE | WM_DPICHANGED => VIEW.with_borrow_mut(|view| {
            if let Some(view) = view {
                view.monitors_changed = true;
            }
        }),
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

fn redraw(window: HWND, area: RECT) {
    // SAFETY: `area` outlives the call.
    let _ = unsafe { InvalidateRect(Some(window), Some(&area), false) };
}

/// Draws into a bitmap first and copies it over in one step, so the ring does not flicker while it fills.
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
        VIEW.with_borrow(|view| {
            if let Some(view) = view {
                draw(canvas, POINT { x: area.left, y: area.top }, &layout, view);
            }
        });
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

    /// A full-width band, placed relative to the middle of the screen.
    fn band(&self, top: i32, height: i32) -> RECT {
        let top = self.height / 2 + self.pixels(top);
        RECT { left: 0, top, right: self.width, bottom: top + self.pixels(height) }
    }

    fn time(&self) -> RECT {
        self.band(-240, 150)
    }

    fn time_label(&self) -> RECT {
        self.band(-90, 30)
    }

    fn ring(&self) -> RECT {
        let band = self.band(-20, 160);
        let half = (band.bottom - band.top) / 2;
        RECT { left: self.width / 2 - half, right: self.width / 2 + half, ..band }
    }

    fn hint(&self) -> RECT {
        self.band(170, 30)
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
    write(canvas, &view.remaining, place(layout.time()), layout.pixels(130), WHITE);
    write(canvas, view.remaining_label, place(layout.time_label()), layout.pixels(20), GREY);
    draw_ring(canvas, place(layout.ring()), layout.scale, view.ring_progress);
    write(canvas, view.hold, place(layout.ring()), layout.pixels(20), WHITE);
    write(canvas, &view.hint, place(layout.hint()), layout.pixels(20), WHITE);
}

fn write(canvas: HDC, text: &str, mut area: RECT, size: i32, color: COLORREF) {
    let mut font = LOGFONTW { lfHeight: -size, lfQuality: ANTIALIASED_QUALITY, ..Default::default() };
    for (slot, letter) in font.lfFaceName.iter_mut().zip("Segoe UI".encode_utf16()) {
        *slot = letter;
    }
    let mut text: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: the font is deselected before it is deleted, and all pointers outlive the calls.
    unsafe {
        let font = CreateFontIndirectW(&font);
        let previous = SelectObject(canvas, font.into());
        SetTextColor(canvas, color);
        DrawTextW(canvas, &mut text, &mut area, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(canvas, previous);
        let _ = DeleteObject(font.into());
    }
}

/// GDI+ instead of GDI, whose curves have jagged edges.
fn draw_ring(canvas: HDC, area: RECT, scale: f32, progress: f32) {
    let line = 10.0 * scale;
    let (x, y, size) = (area.left as f32 + line, area.top as f32 + line, (area.right - area.left) as f32 - 2.0 * line);
    // SAFETY: GDI+ was started in `Overlays::show`; everything created here is deleted here.
    unsafe {
        let mut graphics = std::ptr::null_mut();
        if GdipCreateFromHDC(canvas, &mut graphics) != GdiPlus::Ok {
            return;
        }
        GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
        for (color, sweep) in [(0xFF60_6060, 360.0), (0xFF3D_DC84, 360.0 * progress)] {
            let mut pen = std::ptr::null_mut();
            GdipCreatePen1(color, line, UnitPixel, &mut pen);
            GdipDrawArc(graphics, pen, x, y, size, size, -90.0, sweep);
            GdipDeletePen(pen);
        }
        GdipDeleteGraphics(graphics);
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
        assert!(layout.time().top >= 0);
        assert!(layout.hint().bottom <= layout.height);
    }
}
