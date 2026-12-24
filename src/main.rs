//! One exe, two roles: the main window, and with `--lock` the process that blocks the input.

#![windows_subsystem = "windows"]

mod app;
mod cli;
mod combo;
mod config;
mod i18n;
mod keys;
mod lock_client;
mod platform;
mod session;
mod theme;
mod unlock;
mod widgets;

use cli::Mode;

fn main() -> eframe::Result {
    match cli::parse_args(std::env::args()) {
        Ok(Mode::App) => app::run(),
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
