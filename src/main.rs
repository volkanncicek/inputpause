#![windows_subsystem = "windows"]

mod cli;
mod combo;
#[allow(dead_code)]
mod config;
mod i18n;
mod keys;
#[allow(dead_code)]
mod lock_client;
mod platform;
mod session;
mod unlock;

use cli::Mode;
use eframe::egui;

struct App;

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| ui.heading("InputPause"));
    }
}

fn main() -> eframe::Result {
    match cli::parse_args(std::env::args()) {
        Ok(Mode::App) => eframe::run_native("InputPause", eframe::NativeOptions::default(), Box::new(|_cc| Ok(Box::new(App)))),
        Ok(Mode::Lock(args)) => {
            if let Err(error) = platform::windows::lock::run(args) {
                eprintln!("the lock failed: {error}");
                std::process::exit(1);
            }
            Ok(())
        }
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    }
}
