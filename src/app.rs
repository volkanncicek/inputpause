use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Button, Color32, FontFamily, FontId, Key, Pos2, Rect, Response, RichText, Role, Sense, TextEdit, Ui, WidgetInfo, pos2, vec2};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::combo::ComboError;
use crate::config::{self, Settings};
use crate::i18n::{Language, Texts};
use crate::lock_client::{LockClient, LockEnd};
use crate::platform::windows::{allow_foreground, tint_title_bar};
use crate::theme::{CASE, DIGITS_FONT, INK, Rgb, SOFT, TEXT_FONT, mix};

/// Time to take the hands off the keyboard, or to change one's mind.
const COUNTDOWN: Duration = Duration::from_secs(3);
const WIDTH: f32 = 390.0;
const HEIGHT: f32 = 370.0;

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
            set_style(&cc.egui_ctx);
            Ok(Box::new(App::new(config::load())))
        }),
    )
}

enum State {
    Idle,
    Countdown { ends: Instant, lock: LockClient },
    Locked(LockClient),
    Settings(SettingsForm),
}

struct SettingsForm {
    combo: String,
    language: Option<Language>,
    error: Option<ComboError>,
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
        match LockClient::prepare(Duration::from_secs(u64::from(self.settings.duration_minutes) * 60), self.settings.combo, self.language()) {
            Ok(lock) => self.state = State::Countdown { ends: now + COUNTDOWN, lock },
            Err(_) => self.notice = Some(self.language().texts().lock_failed),
        }
    }

    fn advance(&mut self, now: Instant) {
        let texts = self.language().texts();
        self.state = match std::mem::replace(&mut self.state, State::Idle) {
            State::Countdown { ends, lock } if now < ends => State::Countdown { ends, lock },
            State::Countdown { mut lock, .. } => {
                allow_foreground(lock.process_id());
                match lock.begin(now) {
                    Ok(()) => State::Locked(lock),
                    Err(_) => {
                        self.notice = Some(texts.lock_failed);
                        State::Idle
                    }
                }
            }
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
            State::Settings(_) => self.settings_view(ui, texts),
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
            self.state = State::Settings(SettingsForm { combo: self.settings.combo.to_string(), language: self.settings.language, error: None });
        }
    }

    fn countdown_view(&mut self, ui: &mut Ui, texts: &Texts, left: Duration) {
        big_key(ui, true, &left.as_millis().div_ceil(1000).to_string(), "");
        caption(ui, texts.hands_off);
        if bottom_button(ui, texts.cancel) || ui.input(|input| input.key_pressed(Key::Escape)) {
            // Dropping the client closes its pipe, and the waiting process ends without having locked anything.
            self.state = State::Idle;
        }
    }

    fn settings_view(&mut self, ui: &mut Ui, texts: &Texts) {
        let State::Settings(form) = &mut self.state else { return };
        let area = Rect::from_min_max(pos2(28.0, 22.0), pos2(WIDTH - 28.0, HEIGHT - 20.0));
        let (save, cancel) = ui
            .scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                ui.label(RichText::new(texts.settings).size(26.0));
                ui.add_space(18.0);
                let combo_label = ui.label(texts.combo_label);
                ui.add_space(4.0);
                ui.add(TextEdit::singleline(&mut form.combo).desired_width(f32::INFINITY).margin(vec2(12.0, 10.0))).labelled_by(combo_label.id);
                ui.label(form.error.as_ref().map(|error| texts.combo_error(error)).unwrap_or_default());
                ui.add_space(12.0);
                ui.label(texts.language_label);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for (language, name) in [(None, texts.system_language), (Some(Language::English), "English"), (Some(Language::Turkish), "Türkçe")] {
                        ui.selectable_value(&mut form.language, language, name);
                    }
                });
                ui.add_space(28.0);
                ui.horizontal(|ui| {
                    let clicks = (ui.button(texts.save).clicked(), ui.button(texts.cancel).clicked());
                    ui.add_space(12.0);
                    ui.colored_label(color(SOFT), concat!("InputPause ", env!("CARGO_PKG_VERSION")));
                    clicks
                })
                .inner
            })
            .inner;

        if save {
            match form.combo.parse() {
                Ok(combo) => {
                    self.settings.combo = combo;
                    self.settings.language = form.language;
                    self.notice = config::save(&self.settings).err().map(|_| texts.save_failed);
                    self.state = State::Idle;
                }
                Err(error) => form.error = Some(error),
            }
        } else if cancel {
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

/// The one thing to do in this window: a key the size of the window, which goes down when pressed.
fn big_key(ui: &mut Ui, held_down: bool, number: &str, label: &str) -> Response {
    let body = Rect::from_center_size(pos2(WIDTH / 2.0, 132.0), vec2(240.0, 232.0));
    let response = ui.allocate_rect(body, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{number} {label}")));

    let down = held_down || response.is_pointer_button_down_on();
    let travel = 16.0 * ui.ctx().animate_bool_with_time(response.id.with("down"), down, 0.07);
    let painter = ui.painter();
    let body = body.with_min_y(body.top() + travel);
    let shadow = egui::Shadow { offset: [0, 18 - travel as i8], blur: 30, spread: 0, color: color(INK).gamma_multiply(0.7) };
    painter.add(shadow.as_shape(body, 30));
    shaded_rect(painter, body, 30.0, [0xD6, 0xD9, 0xDF], [0xA9, 0xAF, 0xBA]);
    let top = Rect::from_min_size(body.min + vec2(15.0, 6.0), vec2(210.0, 196.0));
    shaded_rect(painter, top, 24.0, [0xFF, 0xFF, 0xFF], [0xE6, 0xE9, 0xEF]);
    if response.has_focus() {
        painter.rect_stroke(top.shrink(6.0), 18, egui::Stroke::new(2.0, color(CASE)), egui::StrokeKind::Inside);
    }
    painter.text(top.left_top() + vec2(22.0, 10.0), Align2::LEFT_TOP, number, FontId::new(118.0, digits()), color(INK));
    painter.text(top.left_bottom() + vec2(26.0, -18.0), Align2::LEFT_BOTTOM, label, FontId::proportional(20.0), color(INK));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn step_button(ui: &mut Ui, x: f32, sign: &str, enabled: bool) -> bool {
    let area = Rect::from_center_size(pos2(x, 124.0), vec2(44.0, 64.0));
    ui.add_enabled_ui(enabled, |ui| ui.put(area, Button::new(RichText::new(sign).size(32.0)).frame_when_inactive(false))).inner.clicked()
}

fn caption(ui: &Ui, text: &str) {
    ui.painter().text(pos2(WIDTH / 2.0, 284.0), Align2::CENTER_CENTER, text, FontId::proportional(18.0), Color32::WHITE);
}

fn bottom_button(ui: &mut Ui, text: &str) -> bool {
    let area = Rect::from_center_size(pos2(WIDTH / 2.0, HEIGHT - 32.0), vec2(120.0, 34.0));
    ui.put(area, Button::new(RichText::new(text).size(16.0).color(color(SOFT))).frame_when_inactive(false)).clicked()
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

fn set_style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("text".into(), egui::FontData::from_static(TEXT_FONT).into());
    fonts.font_data.insert("digits".into(), egui::FontData::from_static(DIGITS_FONT).into());
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "text".into());
    fonts.families.insert(digits(), vec!["digits".into()]);
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        for font in style.text_styles.values_mut() {
            font.size = 16.0;
        }
        style.spacing.button_padding = vec2(14.0, 8.0);
        style.visuals.override_text_color = Some(Color32::WHITE);
        style.visuals.text_edit_bg_color = Some(color(INK));
        style.visuals.selection.bg_fill = color(INK);
        let widgets = &mut style.visuals.widgets;
        for (widget, share) in [(&mut widgets.inactive, 0.12), (&mut widgets.hovered, 0.22), (&mut widgets.active, 0.05), (&mut widgets.open, 0.12)] {
            widget.weak_bg_fill = color(mix(CASE, [0xFF; 3], share));
            widget.bg_stroke = egui::Stroke::NONE;
            widget.corner_radius = 8.into();
            widget.expansion = 0.0;
        }
        widgets.active.bg_stroke = egui::Stroke::new(1.5, Color32::WHITE);
    });
}

fn digits() -> FontFamily {
    FontFamily::Name("digits".into())
}

fn color([red, green, blue]: Rgb) -> Color32 {
    Color32::from_rgb(red, green, blue)
}
