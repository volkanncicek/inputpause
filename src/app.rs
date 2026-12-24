use std::io;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, CursorIcon, FontFamily, FontId, Id, Key, Pos2, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::combo::{Combo, ComboError};
use crate::config::{self, Settings};
use crate::i18n::{Language, Texts};
use crate::lock_client::{LockClient, LockEnd};
use crate::platform::windows::{allow_foreground, tint_title_bar};
use crate::theme::{CASE, DIGITS_FONT, INK, Rgb, SOFT, TEXT_FONT, mix};

/// Time to take the hands off the keyboard, or to change one's mind.
const COUNTDOWN: Duration = Duration::from_secs(3);
const WIDTH: f32 = 390.0;
const HEIGHT: f32 = 370.0;
const MARGIN: f32 = 28.0;

pub fn run() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).expect("the icon is part of the exe");
    let viewport = egui::ViewportBuilder::default().with_icon(icon).with_inner_size([WIDTH, HEIGHT]).with_resizable(false).with_maximize_button(false);
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    eframe::run_native(
        "InputPause",
        options,
        Box::new(|cc| {
            if let Ok(RawWindowHandle::Win32(handle)) = cc.window_handle().map(|handle| handle.as_raw()) {
                tint_title_bar(handle.hwnd.get(), CASE);
            }
            set_fonts(&cc.egui_ctx);
            Ok(Box::new(App::new(config::load())))
        }),
    )
}

enum State {
    Idle,
    /// The lock process starts in the background: it takes longer than a frame, and waiting for it here would freeze the key halfway down.
    Countdown {
        ends: Instant,
        starting: JoinHandle<io::Result<LockClient>>,
    },
    Locked(LockClient),
    Settings {
        recording: bool,
        error: Option<ComboError>,
    },
}

struct App {
    settings: Settings,
    /// The duration in the settings file, which is written only when a pause starts with another one.
    saved_minutes: u8,
    /// Wheel movement that has not added up to a whole step yet.
    scrolled: f32,
    state: State,
    notice: Option<&'static str>,
}

impl App {
    fn new(settings: Settings) -> Self {
        Self { saved_minutes: settings.duration_minutes, settings, scrolled: 0.0, state: State::Idle, notice: None }
    }

    fn language(&self) -> Language {
        self.settings.language.unwrap_or_else(Language::of_system)
    }

    fn start_countdown(&mut self, now: Instant) {
        self.notice = None;
        if self.saved_minutes != self.settings.duration_minutes {
            self.saved_minutes = self.settings.duration_minutes;
            // Not worth a message: the lock works, only the next start shows the old duration.
            let _ = config::save(&self.settings);
        }
        // Started now and not after the countdown, because virus scanners can hold up a new process for seconds.
        let (duration, combo, language) = (Duration::from_secs(u64::from(self.settings.duration_minutes) * 60), self.settings.combo, self.language());
        let starting = thread::spawn(move || LockClient::prepare(duration, combo, language));
        self.state = State::Countdown { ends: now + COUNTDOWN, starting };
    }

    fn advance(&mut self, now: Instant) {
        let texts = self.language().texts();
        self.state = match std::mem::replace(&mut self.state, State::Idle) {
            State::Countdown { ends, starting } if now < ends || !starting.is_finished() => State::Countdown { ends, starting },
            State::Countdown { starting, .. } => match begin(starting, now) {
                Ok(lock) => State::Locked(lock),
                Err(_) => {
                    self.notice = Some(texts.lock_failed);
                    State::Idle
                }
            },
            State::Locked(mut lock) => match lock.poll(now) {
                None => State::Locked(lock),
                Some(end) => {
                    self.notice = match end {
                        LockEnd::Finished => None,
                        LockEnd::Failed => Some(texts.lock_failed),
                        LockEnd::Killed => Some(texts.lock_killed),
                    };
                    State::Idle
                }
            },
            other => other,
        };
    }

    fn view(&mut self, ui: &mut Ui, now: Instant) {
        let texts = self.language().texts();
        match &self.state {
            State::Idle => self.idle_view(ui, texts, now),
            State::Countdown { ends, .. } => self.countdown_view(ui, texts, ends.saturating_duration_since(now)),
            State::Settings { .. } => self.settings_view(ui, texts),
            // Hidden behind the lock's own black screen.
            State::Locked(_) => {
                big_key(ui, true, &self.settings.duration_minutes.to_string(), texts.minutes);
            }
        }
    }

    fn idle_view(&mut self, ui: &mut Ui, texts: &Texts, now: Instant) {
        let minutes = &mut self.settings.duration_minutes;
        let less = step_button(ui, 40.0, "−", *minutes > 1);
        let more = step_button(ui, WIDTH - 40.0, "+", *minutes < 10);
        let (up, down, wheel) = ui.input(|input| (input.key_pressed(Key::ArrowUp), input.key_pressed(Key::ArrowDown), input.smooth_scroll_delta.y));
        self.scrolled += wheel;
        let wheel_steps = (self.scrolled / 40.0).trunc();
        self.scrolled -= wheel_steps * 40.0;
        let steps = wheel_steps as i32 + i32::from(more || up) - i32::from(less || down);
        *minutes = (i32::from(*minutes) + steps).clamp(1, 10) as u8;

        if big_key(ui, false, &minutes.to_string(), texts.minutes).clicked() {
            self.start_countdown(now);
        }
        caption(ui, self.notice.unwrap_or(texts.pause_hint));
        if bottom_button(ui, texts.settings) {
            self.notice = None;
            self.state = State::Settings { recording: false, error: None };
        }
    }

    fn countdown_view(&mut self, ui: &mut Ui, texts: &Texts, left: Duration) {
        // Never 0: the lock process may need a moment longer than the countdown.
        big_key(ui, true, &left.as_millis().div_ceil(1000).max(1).to_string(), "");
        caption(ui, texts.hands_off);
        if bottom_button(ui, texts.cancel) || ui.input(|input| input.key_pressed(Key::Escape)) {
            // Dropping the client, here or when its thread ends, closes its pipe, and the waiting process ends without having locked anything.
            self.state = State::Idle;
        }
    }

    /// Every change takes effect at once, so there is nothing to save or to discard.
    fn settings_view(&mut self, ui: &mut Ui, texts: &Texts) {
        let State::Settings { recording, error } = &mut self.state else { return };
        let before = self.settings.clone();
        line(ui, 38.0, texts.settings, 26.0, Color32::WHITE);
        ui.painter().text(pos2(WIDTH - MARGIN, 40.0), Align2::RIGHT_CENTER, env!("CARGO_PKG_VERSION"), FontId::proportional(14.0), color(SOFT));

        line(ui, 84.0, texts.combo_label, 16.0, Color32::WHITE);
        let mut left = MARGIN;
        for name in self.settings.combo.to_string().split('+') {
            let width = (32.0 + 10.0 * name.len() as f32).max(54.0);
            if small_key(ui, "combo", left, 102.0, width, name, *recording).clicked() {
                *recording = !*recording;
                *error = None;
            }
            left += width + 8.0;
        }
        if *recording && let Some(pressed) = ui.input(|input| pressed_combo(&input.events, input.modifiers)) {
            *recording = false;
            match pressed {
                Some(Ok(combo)) => self.settings.combo = combo,
                Some(Err(wrong)) => *error = Some(wrong),
                None => {}
            }
        }
        let note = match error {
            _ if *recording => texts.combo_recording.into(),
            Some(error) => texts.combo_error(error),
            None => texts.combo_change.into(),
        };
        line(ui, 176.0, &note, 15.0, color(SOFT));

        line(ui, 218.0, texts.language_label, 16.0, Color32::WHITE);
        let width = (WIDTH - 2.0 * MARGIN - 16.0) / 3.0;
        for (i, (language, name)) in [(None, texts.system_language), (Some(Language::English), "English"), (Some(Language::Turkish), "Türkçe")].into_iter().enumerate() {
            if small_key(ui, "language", MARGIN + i as f32 * (width + 8.0), 236.0, width, name, self.settings.language == language).clicked() {
                self.settings.language = language;
            }
        }

        if self.settings != before {
            self.notice = config::save(&self.settings).err().map(|_| texts.save_failed);
        }
        if bottom_button(ui, texts.done) {
            self.state = State::Idle;
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        self.advance(now);
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(color(CASE))).show(ui, |ui| self.view(ui, now));
        if matches!(self.state, State::Countdown { .. } | State::Locked(_)) {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
    }
}

fn begin(starting: JoinHandle<io::Result<LockClient>>, now: Instant) -> io::Result<LockClient> {
    let mut lock = starting.join().map_err(|_| io::Error::other("the starting thread panicked"))??;
    allow_foreground(lock.process_id());
    lock.begin(now)?;
    Ok(lock)
}

/// The sizes that make a key look like one, for a key of a given height.
struct KeyShape {
    side: f32,
    rim: f32,
    /// The front of the key below its top, which is what disappears when it goes down.
    front: f32,
    radius: f32,
    travel: f32,
    shadow: u8,
}

const BIG: KeyShape = KeyShape { side: 15.0, rim: 6.0, front: 30.0, radius: 30.0, travel: 16.0, shadow: 30 };
const SMALL: KeyShape = KeyShape { side: 4.0, rim: 2.0, front: 9.0, radius: 11.0, travel: 6.0, shadow: 8 };

/// Draws a key that goes down while it is pressed or `held_down`. Returns its top, for the printing.
fn key(ui: &mut Ui, id: Id, area: Rect, shape: &KeyShape, held_down: bool) -> (Response, Rect) {
    // A fixed id: egui's automatic ones depend on what else is on the screen, and the movement would jump whenever that changes.
    let response = ui.interact(area, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let down = held_down || response.is_pointer_button_down_on() || response.clicked();
    let travel = shape.travel * ui.ctx().animate_bool_with_time(id.with("down"), down, 0.07);
    let painter = ui.painter();
    let body = area.with_min_y(area.top() + travel);
    let shadow = egui::Shadow { offset: [0, (shape.front * 0.6 - travel) as i8], blur: shape.shadow, spread: 0, color: color(INK).gamma_multiply(0.7) };
    painter.add(shadow.as_shape(body, shape.radius as u8));
    shaded_rect(painter, body, shape.radius, [0xD6, 0xD9, 0xDF], [0xA9, 0xAF, 0xBA]);
    let size = vec2(area.width() - 2.0 * shape.side, area.height() - shape.rim - shape.front);
    let top = Rect::from_min_size(body.min + vec2(shape.side, shape.rim), size);
    shaded_rect(painter, top, shape.radius * 0.8, [0xFF, 0xFF, 0xFF], [0xE6, 0xE9, 0xEF]);
    if response.has_focus() {
        painter.rect_stroke(top.shrink(2.0), shape.radius * 0.7, egui::Stroke::new(2.0, color(CASE)), egui::StrokeKind::Inside);
    }
    (response, top)
}

/// The one thing to do in this window: a key the size of the window.
fn big_key(ui: &mut Ui, held_down: bool, number: &str, label: &str) -> Response {
    let area = Rect::from_center_size(pos2(WIDTH / 2.0, 132.0), vec2(240.0, 232.0));
    let (response, top) = key(ui, Id::unique("big key"), area, &BIG, held_down);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{number} {label}")));
    ui.painter().text(top.left_top() + vec2(22.0, 10.0), Align2::LEFT_TOP, number, FontId::new(118.0, digits()), color(INK));
    ui.painter().text(top.left_bottom() + vec2(26.0, -18.0), Align2::LEFT_BOTTOM, label, FontId::proportional(20.0), color(INK));
    response
}

fn small_key(ui: &mut Ui, group: &str, left: f32, top: f32, width: f32, text: &str, held_down: bool) -> Response {
    let area = Rect::from_min_size(pos2(left, top), vec2(width, 54.0));
    let (response, top) = key(ui, Id::unique((group, text)), area, &SMALL, held_down);
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, held_down, text));
    ui.painter().text(top.center(), Align2::CENTER_CENTER, text, FontId::proportional(16.0), color(INK));
    response
}

/// Printing on the case that can be clicked. It only brightens under the pointer: a frame would flash up each time the pointer crosses it on its way to the key.
fn text_button(ui: &mut Ui, area: Rect, text: &str, size: f32, enabled: bool) -> bool {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let mut response = ui.interact(area, Id::unique(("text button", area.center().x as i32, area.center().y as i32)), sense);
    if enabled {
        response = response.on_hover_cursor(CursorIcon::PointingHand);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));
    let bright = ui.ctx().animate_bool_with_time(response.id, enabled && (response.hovered() || response.has_focus()), 0.12);
    let shade = if enabled { mix(SOFT, [0xFF; 3], bright) } else { mix(CASE, SOFT, 0.35) };
    ui.painter().text(area.center(), Align2::CENTER_CENTER, text, FontId::proportional(size), color(shade));
    if response.has_focus() {
        ui.painter().rect_stroke(area, 8, egui::Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Inside);
    }
    response.clicked()
}

fn step_button(ui: &mut Ui, x: f32, sign: &str, enabled: bool) -> bool {
    text_button(ui, Rect::from_center_size(pos2(x, 124.0), vec2(48.0, 72.0)), sign, 34.0, enabled)
}

fn bottom_button(ui: &mut Ui, text: &str) -> bool {
    text_button(ui, Rect::from_center_size(pos2(WIDTH / 2.0, HEIGHT - 32.0), vec2(120.0, 36.0)), text, 16.0, true)
}

fn caption(ui: &Ui, text: &str) {
    ui.painter().text(pos2(WIDTH / 2.0, 284.0), Align2::CENTER_CENTER, text, FontId::proportional(18.0), Color32::WHITE);
}

fn line(ui: &Ui, y: f32, text: &str, size: f32, color: Color32) {
    ui.painter().text(pos2(MARGIN, y), Align2::LEFT_CENTER, text, FontId::proportional(size), color);
}

/// What the user pressed as a new combo: nothing yet, `Some(None)` to give up with a lone Esc, or the combo.
fn pressed_combo(events: &[egui::Event], held: egui::Modifiers) -> Option<Option<Result<Combo, ComboError>>> {
    events.iter().find_map(|event| match event {
        egui::Event::Key { key: Key::Escape, pressed: true, modifiers, .. } if modifiers.is_none() => Some(None),
        // egui reports these as keys of their own, but they only begin a combo.
        egui::Event::Key { key: Key::ControlLeft | Key::ControlRight | Key::ShiftLeft | Key::ShiftRight | Key::AltLeft | Key::AltRight | Key::SuperLeft | Key::SuperRight, .. } => None,
        egui::Event::Key { key, pressed: true, modifiers, .. } => Some(Some(combo_from(*key, *modifiers))),
        // egui turns these two shortcuts into events of their own.
        egui::Event::Copy => Some(Some(combo_from(Key::C, held))),
        egui::Event::Cut => Some(Some(combo_from(Key::X, held))),
        _ => None,
    })
}

fn combo_from(key: Key, modifiers: egui::Modifiers) -> Result<Combo, ComboError> {
    let held = [(modifiers.ctrl, "Ctrl"), (modifiers.shift, "Shift"), (modifiers.alt, "Alt")];
    let name = if key == Key::Escape { "Esc" } else { key.name() };
    let names: Vec<&str> = held.into_iter().filter_map(|(held, name)| held.then_some(name)).chain([name]).collect();
    names.join("+").parse()
}

/// egui fills shapes with one colour only, so the shading is a mesh laid over a plain rectangle, whose smooth edge stays visible.
fn shaded_rect(painter: &egui::Painter, area: Rect, radius: f32, top: Rgb, bottom: Rgb) {
    painter.rect_filled(area, radius, color(mix(top, bottom, 0.5)));
    let area = area.shrink(0.5);
    let shade = |point: Pos2| color(mix(top, bottom, (point.y - area.top()) / area.height()));
    let corners = area.shrink(radius);
    let quarters = [(corners.right_bottom(), 0.0), (corners.left_bottom(), 90.0), (corners.left_top(), 180.0), (corners.right_top(), 270.0_f32)];

    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(area.center(), shade(area.center()));
    for (center, start) in quarters {
        for step in 0..=12_u8 {
            let point = center + radius * egui::Vec2::angled((start + 7.5 * f32::from(step)).to_radians());
            mesh.colored_vertex(point, shade(point));
        }
    }
    let rim = mesh.vertices.len() as u32 - 1;
    for i in 0..rim {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % rim);
    }
    painter.add(mesh);
}

fn set_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("text".into(), egui::FontData::from_static(TEXT_FONT).into());
    fonts.font_data.insert("digits".into(), egui::FontData::from_static(DIGITS_FONT).into());
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "text".into());
    fonts.families.insert(digits(), vec!["digits".into()]);
    // Unused, but egui insists on a font for it.
    fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "text".into());
    ctx.set_fonts(fonts);
}

fn digits() -> FontFamily {
    FontFamily::Name("digits".into())
}

fn color([red, green, blue]: Rgb) -> Color32 {
    Color32::from_rgb(red, green, blue)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressed_keys_become_a_combo() {
        let ctrl_alt = egui::Modifiers { ctrl: true, alt: true, ..Default::default() };
        for (key, text) in [(Key::P, "Ctrl+Alt+P"), (Key::Num1, "Ctrl+Alt+1"), (Key::F5, "Ctrl+Alt+F5"), (Key::Escape, "Ctrl+Alt+Esc"), (Key::Space, "Ctrl+Alt+Space"), (Key::Enter, "Ctrl+Alt+Enter")]
        {
            assert_eq!(combo_from(key, ctrl_alt).map(|combo| combo.to_string()), Ok(text.into()));
        }
        assert_eq!(combo_from(Key::P, egui::Modifiers::NONE), Err(ComboError::NoModifier));
    }

    #[test]
    fn a_combo_is_complete_only_with_its_last_key() {
        let press = |key, modifiers| {
            let event = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
            pressed_combo(&[event], modifiers)
        };
        let ctrl = egui::Modifiers { ctrl: true, ..Default::default() };
        let ctrl_shift = egui::Modifiers { ctrl: true, shift: true, ..Default::default() };
        for (key, modifiers) in [(Key::ControlLeft, ctrl), (Key::ShiftRight, ctrl_shift), (Key::AltRight, ctrl), (Key::SuperLeft, ctrl)] {
            assert_eq!(press(key, modifiers), None, "{key:?}");
        }
        assert_eq!(press(Key::U, ctrl_shift), Some(Some(Ok(Combo::default()))));
        assert_eq!(press(Key::Escape, egui::Modifiers::NONE), Some(None));
        assert_eq!(pressed_combo(&[egui::Event::Copy], ctrl), Some(Some("Ctrl+C".parse())));
    }
}
