use std::collections::HashSet;
use std::io;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Key, Ui, pos2};
use eframe::egui_wgpu::WgpuSetup;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::combo::{Combo, ComboError};
use crate::config::{self, Settings};
use crate::i18n::{Language, Texts};
use crate::lock_client::{LockClient, LockEnd};
use crate::platform::windows::{held_keys, tint_title_bar};
use crate::theme::{CASE, SOFT};
use crate::widgets::{HEIGHT, MARGIN, WIDTH, big_key, bottom_button, cancel_button, caption, color, line, set_fonts, small_caption, small_key, step_button};

/// Time to take the hands off the keyboard, or to change one's mind.
const COUNTDOWN: Duration = Duration::from_secs(3);
/// How long the window says that the input is back.
const RESUMED_SHOWN: Duration = Duration::from_secs(5);
const ESC: u16 = 0x1B;

pub fn run() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).expect("the icon is part of the exe");
    let viewport = egui::ViewportBuilder::default().with_icon(icon).with_inner_size([WIDTH, HEIGHT]).with_resizable(false).with_maximize_button(false);
    let mut options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        // By default the graphics memory is claimed in blocks sized for games, far more than one still window needs.
        let describe = Arc::clone(&setup.device_descriptor);
        setup.device_descriptor = Arc::new(move |adapter| wgpu::DeviceDescriptor { memory_hints: wgpu::MemoryHints::MemoryUsage, ..describe(adapter) });
    }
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
        recording: Option<Recording>,
        error: Option<ComboError>,
    },
}

/// Settings is waiting for a new combo.
struct Recording {
    /// Down since before the recording, as Enter is when it started the recording. These count only once released and pressed again.
    already_held: HashSet<u16>,
}

struct App {
    settings: Settings,
    /// The duration in the settings file. A new one is written when a pause starts, not at every step on the way to it.
    saved_minutes: u8,
    /// Wheel movement that has not added up to a whole step yet.
    scrolled: f32,
    state: State,
    notice: Option<&'static str>,
    /// When the last pause ended, for as long as the window says so.
    resumed: Option<Instant>,
}

impl App {
    fn new(settings: Settings) -> Self {
        Self { saved_minutes: settings.duration_minutes, settings, scrolled: 0.0, state: State::Idle, notice: None, resumed: None }
    }

    fn language(&self) -> Language {
        self.settings.language.unwrap_or_else(Language::of_system)
    }

    fn save(&mut self) -> io::Result<()> {
        config::save(&self.settings)?;
        self.saved_minutes = self.settings.duration_minutes;
        Ok(())
    }

    fn start_countdown(&mut self, now: Instant) {
        self.notice = None;
        if self.saved_minutes != self.settings.duration_minutes {
            // Not worth a message: the lock works, only the next start shows the old duration.
            let _ = self.save();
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
                    self.resumed = (end == LockEnd::Finished).then_some(now);
                    self.notice = match end {
                        LockEnd::Finished => None,
                        LockEnd::Failed => Some(texts.lock_failed),
                        LockEnd::Hung => Some(texts.lock_hung),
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
        self.resumed = self.resumed.filter(|ended| now < *ended + RESUMED_SHOWN);
        if self.resumed.is_some() {
            ui.ctx().request_repaint_after(RESUMED_SHOWN);
        }
        let resumed = self.resumed.map(|_| texts.resumed);
        caption(ui, self.notice.or(resumed).unwrap_or(texts.pause_hint));
        if bottom_button(ui, texts.settings) {
            self.notice = None;
            self.state = State::Settings { recording: None, error: None };
        }
    }

    fn countdown_view(&mut self, ui: &mut Ui, texts: &Texts, left: Duration) {
        // Never 0: the lock process may need a moment longer than the countdown.
        big_key(ui, true, &left.as_millis().div_ceil(1000).max(1).to_string(), "");
        caption(ui, texts.hands_off);
        small_caption(ui, texts.resume_hint);
        if cancel_button(ui, texts.cancel) || ui.input(|input| input.key_pressed(Key::Escape)) {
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
        // Before the keys are drawn, which egui also clicks with Enter and Space.
        if let Some(running) = recording {
            // The keys are polled, so egui has no events to wake up for.
            ui.ctx().request_repaint_after(Duration::from_millis(15));
            if let Some(pressed) = ui.input(|input| input.focused).then(|| running.pressed(held_keys())).flatten() {
                *recording = None;
                match pressed {
                    Pressed::Combo(combo) => self.settings.combo = combo,
                    Pressed::Unusable(why) => *error = Some(why),
                    Pressed::Escape => {}
                }
            }
        }
        let mut left = MARGIN;
        for name in self.settings.combo.to_string().split('+') {
            let width = (32.0 + 10.0 * name.len() as f32).max(54.0);
            let key = small_key(ui, "combo", left, 102.0, width, name, recording.is_some());
            if key.clicked() {
                key.surrender_focus();
                *recording = if recording.is_some() { None } else { Some(Recording { already_held: held_keys() }) };
                *error = None;
            }
            left += width + 8.0;
        }
        let note = match error {
            _ if recording.is_some() => texts.combo_recording.into(),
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
            self.notice = self.save().err().map(|_| texts.save_failed);
        }
        if bottom_button(ui, texts.done) {
            self.state = State::Idle;
        }
    }
}

impl eframe::App for App {
    /// Runs even while the window is minimised, when egui draws nothing: the countdown and the watch over the lock must go on.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.advance(Instant::now());
        if matches!(self.state, State::Countdown { .. } | State::Locked(_)) {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(color(CASE))).show(ui, |ui| self.view(ui, Instant::now()));
    }
}

fn begin(starting: JoinHandle<io::Result<LockClient>>, now: Instant) -> io::Result<LockClient> {
    let mut lock = starting.join().map_err(|_| io::Error::other("the starting thread panicked"))??;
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

impl Recording {
    /// `None` until the last key of the combo is down.
    fn pressed(&mut self, mut held: HashSet<u16>) -> Option<Pressed> {
        self.already_held.retain(|key| held.contains(key));
        held.retain(|key| !self.already_held.contains(key));
        if held == HashSet::from([ESC]) {
            return Some(Pressed::Escape);
        }
        Combo::from_held(&held).map(|combo| combo.map_or_else(Pressed::Unusable, Pressed::Combo))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{CTRL, SHIFT};

    const ENTER: u16 = 0x0D;

    #[test]
    fn recording_ends_with_the_last_key_of_the_combo() {
        let mut recording = Recording { already_held: HashSet::new() };
        assert_eq!(recording.pressed([CTRL[0]].into()), None);
        assert_eq!(recording.pressed([CTRL[0], SHIFT[0]].into()), None);
        assert_eq!(recording.pressed([CTRL[0], SHIFT[0], 0x55].into()), Some(Pressed::Combo(Combo::default())));
        assert_eq!(recording.pressed([0x55].into()), Some(Pressed::Unusable(ComboError::NoModifier)));
    }

    #[test]
    fn only_a_lone_esc_gives_up() {
        let mut recording = Recording { already_held: HashSet::new() };
        assert_eq!(recording.pressed([ESC].into()), Some(Pressed::Escape));
        assert_eq!(recording.pressed([CTRL[0], ESC].into()), Some(Pressed::Combo("Ctrl+Esc".parse().unwrap())));
    }

    #[test]
    fn the_key_that_started_the_recording_does_not_count_until_pressed_again() {
        let mut recording = Recording { already_held: [ENTER].into() };
        assert_eq!(recording.pressed([ENTER].into()), None);
        assert_eq!(recording.pressed(HashSet::new()), None);
        assert_eq!(recording.pressed([CTRL[0], ENTER].into()), Some(Pressed::Combo("Ctrl+Enter".parse().unwrap())));
    }
}
