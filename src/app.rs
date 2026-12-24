use std::io;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Key, Ui, pos2};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::combo::{Combo, ComboError};
use crate::config::{self, Settings};
use crate::i18n::{Language, Texts};
use crate::lock_client::{LockClient, LockEnd};
use crate::platform::windows::{allow_foreground, tint_title_bar};
use crate::theme::{CASE, SOFT};
use crate::widgets::{HEIGHT, MARGIN, WIDTH, big_key, bottom_button, caption, color, line, set_fonts, small_key, step_button};

/// Time to take the hands off the keyboard, or to change one's mind.
const COUNTDOWN: Duration = Duration::from_secs(3);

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
        // One notch of an ordinary wheel, in the points egui counts.
        let notch = 40.0;
        self.scrolled += wheel;
        let wheel_steps = (self.scrolled / notch).trunc();
        self.scrolled -= wheel_steps * notch;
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
                Pressed::Combo(combo) => self.settings.combo = combo,
                Pressed::Unusable(why) => *error = Some(why),
                Pressed::Escape => {}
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

/// What the user pressed while the settings wait for a new combo.
#[derive(Debug, PartialEq)]
enum Pressed {
    Combo(Combo),
    Unusable(ComboError),
    /// Esc on its own, to keep the old combo.
    Escape,
}

/// `None` until the last key of the combo is down.
fn pressed_combo(events: &[egui::Event], held: egui::Modifiers) -> Option<Pressed> {
    events.iter().find_map(|event| match event {
        egui::Event::Key { key: Key::Escape, pressed: true, modifiers, .. } if modifiers.is_none() => Some(Pressed::Escape),
        // egui reports these as keys of their own, but they only begin a combo.
        egui::Event::Key { key: Key::ControlLeft | Key::ControlRight | Key::ShiftLeft | Key::ShiftRight | Key::AltLeft | Key::AltRight | Key::SuperLeft | Key::SuperRight, .. } => None,
        egui::Event::Key { key, pressed: true, modifiers, .. } => Some(combo_from(*key, *modifiers)),
        // egui turns these two shortcuts into events of their own.
        egui::Event::Copy => Some(combo_from(Key::C, held)),
        egui::Event::Cut => Some(combo_from(Key::X, held)),
        _ => None,
    })
}

fn combo_from(key: Key, modifiers: egui::Modifiers) -> Pressed {
    let held = [(modifiers.ctrl, "Ctrl"), (modifiers.shift, "Shift"), (modifiers.alt, "Alt")];
    let name = if key == Key::Escape { "Esc" } else { key.name() };
    let names: Vec<&str> = held.into_iter().filter_map(|(held, name)| held.then_some(name)).chain([name]).collect();
    names.join("+").parse().map_or_else(Pressed::Unusable, Pressed::Combo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressed_keys_become_a_combo() {
        let ctrl_alt = egui::Modifiers { ctrl: true, alt: true, ..Default::default() };
        for (key, text) in [(Key::P, "Ctrl+Alt+P"), (Key::Num1, "Ctrl+Alt+1"), (Key::F5, "Ctrl+Alt+F5"), (Key::Escape, "Ctrl+Alt+Esc"), (Key::Space, "Ctrl+Alt+Space"), (Key::Enter, "Ctrl+Alt+Enter")]
        {
            assert_eq!(combo_from(key, ctrl_alt), Pressed::Combo(text.parse().unwrap()));
        }
        assert_eq!(combo_from(Key::P, egui::Modifiers::NONE), Pressed::Unusable(ComboError::NoModifier));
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
        assert_eq!(press(Key::U, ctrl_shift), Some(Pressed::Combo(Combo::default())));
        assert_eq!(press(Key::Escape, egui::Modifiers::NONE), Some(Pressed::Escape));
        assert_eq!(pressed_combo(&[egui::Event::Copy], ctrl), Some(Pressed::Combo("Ctrl+C".parse().unwrap())));
    }
}
