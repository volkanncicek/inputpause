use crate::combo::{Combo, ComboError};
use crate::i18n::Language;

#[derive(Debug, PartialEq)]
pub enum Mode {
    App,
    Lock(LockArgs),
}

#[derive(Debug, PartialEq)]
pub struct LockArgs {
    pub seconds: u64,
    pub combo: Combo,
    pub language: Language,
    /// Get ready, but lock only once a line arrives on standard input.
    pub wait: bool,
}

pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Mode, String> {
    let mut args = args.into_iter().skip(1);
    let mut seconds = None;
    let mut combo = None;
    let mut language = None;
    let mut wait = false;

    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--lock" => seconds = Some(parse_seconds(&value()?)?),
            "--combo" => combo = Some(value()?.parse().map_err(|error: ComboError| error.to_string())?),
            "--language" => language = Some(parse_language(&value()?)?),
            "--wait" => wait = true,
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }

    match seconds {
        Some(seconds) => Ok(Mode::Lock(LockArgs { seconds, combo: combo.unwrap_or_default(), language: language.unwrap_or(Language::English), wait })),
        None if combo.is_some() || language.is_some() || wait => Err("--combo, --language and --wait only work with --lock".into()),
        None => Ok(Mode::App),
    }
}

fn parse_seconds(text: &str) -> Result<u64, String> {
    match text.parse() {
        Ok(seconds @ 1..=600) => Ok(seconds),
        _ => Err(format!("--lock takes 1 to 600 seconds, not {text}")),
    }
}

fn parse_language(code: &str) -> Result<Language, String> {
    Language::from_code(code).ok_or(format!("--language takes en or tr, not {code}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Mode, String> {
        parse_args(args.iter().map(|arg| arg.to_string()))
    }

    fn lock(seconds: u64, combo: &str, language: Language) -> Result<Mode, String> {
        Ok(Mode::Lock(LockArgs { seconds, combo: combo.parse().unwrap(), language, wait: false }))
    }

    #[test]
    fn no_args_is_app() {
        assert_eq!(parse(&["inputpause"]), Ok(Mode::App));
    }

    #[test]
    fn lock_with_all_args() {
        assert_eq!(parse(&["x", "--lock", "120", "--combo", "Ctrl+Alt+P", "--language", "tr"]), lock(120, "Ctrl+Alt+P", Language::Turkish));
    }

    #[test]
    fn lock_uses_defaults() {
        assert_eq!(parse(&["x", "--lock", "60"]), lock(60, "Ctrl+Shift+U", Language::English));
    }

    #[test]
    fn wait_needs_lock() {
        assert!(matches!(parse(&["x", "--lock", "60", "--wait"]), Ok(Mode::Lock(LockArgs { wait: true, .. }))));
        assert!(parse(&["x", "--wait"]).unwrap_err().contains("--lock"));
    }

    #[test]
    fn lock_missing_seconds_is_error() {
        assert!(parse(&["x", "--lock"]).unwrap_err().contains("--lock"));
    }

    #[test]
    fn lock_seconds_out_of_range_is_error() {
        for seconds in ["0", "601", "-5", "abc"] {
            assert!(parse(&["x", "--lock", seconds]).unwrap_err().contains("1 to 600"), "{seconds}");
        }
    }

    #[test]
    fn lock_options_without_lock_are_error() {
        assert!(parse(&["x", "--language", "tr"]).unwrap_err().contains("--lock"));
    }

    #[test]
    fn bad_combo_is_error() {
        assert!(parse(&["x", "--lock", "60", "--combo", "ctrl+foo"]).unwrap_err().contains("foo"));
    }

    #[test]
    fn unknown_language_is_error() {
        assert!(parse(&["x", "--lock", "60", "--language", "de"]).unwrap_err().contains("de"));
    }

    #[test]
    fn unknown_flag_is_error() {
        assert!(parse(&["x", "--frobnicate"]).unwrap_err().contains("--frobnicate"));
    }
}
