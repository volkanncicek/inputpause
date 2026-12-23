use std::time::{Duration, Instant};

use eframe::egui::{self, Button, Key, RichText, TextEdit, Ui};

use crate::combo::ComboError;
use crate::config::{self, Settings};
use crate::i18n::{Language, Texts};
use crate::lock_client::{LockClient, LockEnd};
use crate::platform::windows::allow_foreground;

/// Time to take the hands off the keyboard, or to change one's mind.
const COUNTDOWN: Duration = Duration::from_secs(3);

pub fn run() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).expect("the icon is part of the exe");
    let viewport = egui::ViewportBuilder::default().with_icon(icon).with_inner_size([400.0, 330.0]).with_resizable(false).with_maximize_button(false);
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    eframe::run_native("InputPause", options, Box::new(|_cc| Ok(Box::new(App::new(config::load())))))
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
    /// What the minutes field holds, valid or not. The presets write into it too.
    minutes: String,
    state: State,
    notice: Option<&'static str>,
}

impl App {
    fn new(settings: Settings) -> Self {
        Self { minutes: settings.duration_minutes.to_string(), settings, state: State::Idle, notice: None }
    }

    fn language(&self) -> Language {
        self.settings.language.unwrap_or_else(Language::of_system)
    }

    fn start_countdown(&mut self, minutes: u8, now: Instant) {
        self.notice = None;
        if self.settings.duration_minutes != minutes {
            self.settings.duration_minutes = minutes;
            // Not worth a message: the lock works, only the next start shows the old duration.
            let _ = config::save(&self.settings);
        }
        // Started now and not after the countdown, because virus scanners can hold up a new process for seconds.
        match LockClient::prepare(Duration::from_secs(u64::from(minutes) * 60), self.settings.combo, self.language()) {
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

    fn idle_view(&mut self, ui: &mut Ui, texts: &Texts, now: Instant) {
        ui.label(texts.tagline);
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            for preset in ["1", "2", "5"] {
                if ui.add(Button::selectable(self.minutes == preset, RichText::new(preset).size(18.0)).min_size([48.0, 36.0].into())).clicked() {
                    self.minutes = preset.into();
                }
            }
            ui.add(TextEdit::singleline(&mut self.minutes).desired_width(40.0).font(egui::FontId::proportional(18.0)).align(egui::Align2::CENTER_CENTER));
            ui.label(texts.minutes);
        });
        let minutes = parse_minutes(&self.minutes);
        ui.add_space(4.0);
        ui.label(if minutes.is_some() { "" } else { texts.minutes_invalid });
        ui.add_space(8.0);

        let pause = Button::new(RichText::new(texts.pause).size(20.0)).min_size([ui.available_width(), 52.0].into());
        if ui.add_enabled(minutes.is_some(), pause).clicked()
            && let Some(minutes) = minutes
        {
            self.start_countdown(minutes, now);
        }
        ui.add_space(8.0);
        if ui.button(texts.settings).clicked() {
            self.notice = None;
            self.state = State::Settings(SettingsForm { combo: self.settings.combo.to_string(), language: self.settings.language, error: None });
        }
        if let Some(notice) = self.notice {
            ui.add_space(8.0);
            ui.colored_label(ui.visuals().error_fg_color, notice);
        }
    }

    fn countdown_view(&mut self, ui: &mut Ui, texts: &Texts, left: Duration) {
        ui.add_space(20.0);
        ui.vertical_centered(|ui| {
            ui.label(texts.pausing_in);
            ui.label(RichText::new(left.as_millis().div_ceil(1000).to_string()).size(72.0));
            let cancel = Button::new(RichText::new(texts.cancel).size(18.0)).min_size([140.0, 40.0].into());
            if ui.add(cancel).clicked() || ui.input(|input| input.key_pressed(Key::Escape)) {
                // Dropping the client closes its pipe, and the waiting process ends without having locked anything.
                self.state = State::Idle;
            }
        });
    }

    fn settings_view(&mut self, ui: &mut Ui, texts: &Texts) {
        let State::Settings(form) = &mut self.state else { return };
        ui.label(texts.combo_label);
        ui.add(TextEdit::singleline(&mut form.combo).desired_width(200.0));
        ui.label(form.error.as_ref().map(|error| texts.combo_error(error)).unwrap_or_default());
        ui.add_space(8.0);
        ui.label(texts.language_label);
        ui.horizontal(|ui| {
            for (language, name) in [(None, texts.system_language), (Some(Language::English), "English"), (Some(Language::Turkish), "Türkçe")] {
                ui.selectable_value(&mut form.language, language, name);
            }
        });
        ui.add_space(20.0);
        let (save, cancel) = ui.horizontal(|ui| (ui.button(texts.save).clicked(), ui.button(texts.cancel).clicked())).inner;
        ui.add_space(12.0);
        ui.weak(env!("CARGO_PKG_VERSION"));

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
        let texts = self.language().texts();
        egui::CentralPanel::default().frame(egui::Frame::central_panel(ui.style()).inner_margin(24.0)).show(ui, |ui| {
            ui.heading(RichText::new("InputPause").size(26.0));
            ui.add_space(4.0);
            match &self.state {
                State::Idle => self.idle_view(ui, texts, now),
                State::Countdown { ends, .. } => self.countdown_view(ui, texts, ends.saturating_duration_since(now)),
                State::Settings(_) => self.settings_view(ui, texts),
                // Hidden behind the lock's own black screen.
                State::Locked(_) => {}
            }
        });
        if matches!(self.state, State::Countdown { .. } | State::Locked(_)) {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
    }
}

fn parse_minutes(text: &str) -> Option<u8> {
    text.trim().parse().ok().filter(|minutes| (1..=10).contains(minutes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minutes_accept_only_1_to_10() {
        assert_eq!(parse_minutes("1"), Some(1));
        assert_eq!(parse_minutes(" 10 "), Some(10));
        for text in ["", "0", "11", "300", "-1", "2.5", "abc"] {
            assert_eq!(parse_minutes(text), None, "{text}");
        }
    }
}
