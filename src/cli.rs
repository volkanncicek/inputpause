#[derive(Debug, PartialEq)]
pub enum Mode {
    App,
    Lock(LockArgs),
}

#[derive(Debug, PartialEq)]
pub struct LockArgs {
    pub seconds: u64,
    pub combo: String,
    pub language: String,
}

pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Mode, String> {
    let mut args = args.into_iter().skip(1);
    let mut seconds = None;
    let mut combo = None;
    let mut language = None;

    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--lock" => seconds = Some(parse_seconds(&value()?)?),
            "--combo" => combo = Some(value()?),
            "--language" => language = Some(parse_language(value()?)?),
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }

    match seconds {
        Some(seconds) => Ok(Mode::Lock(LockArgs {
            seconds,
            combo: combo.unwrap_or("Ctrl+Shift+U".into()),
            language: language.unwrap_or("en".into()),
        })),
        None if combo.is_some() || language.is_some() => Err("--combo and --language only work with --lock".into()),
        None => Ok(Mode::App),
    }
}

fn parse_seconds(text: &str) -> Result<u64, String> {
    match text.parse() {
        Ok(seconds @ 1..=600) => Ok(seconds),
        _ => Err(format!("--lock takes 1 to 600 seconds, not {text}")),
    }
}

fn parse_language(text: String) -> Result<String, String> {
    match text.as_str() {
        "en" | "tr" => Ok(text),
        _ => Err(format!("--language takes en or tr, not {text}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Mode, String> {
        parse_args(args.iter().map(|arg| arg.to_string()))
    }

    fn lock(seconds: u64, combo: &str, language: &str) -> Result<Mode, String> {
        Ok(Mode::Lock(LockArgs { seconds, combo: combo.into(), language: language.into() }))
    }

    #[test]
    fn no_args_is_app() {
        assert_eq!(parse(&["inputpause"]), Ok(Mode::App));
    }

    #[test]
    fn lock_with_all_args() {
        assert_eq!(parse(&["x", "--lock", "120", "--combo", "Ctrl+Alt+P", "--language", "tr"]), lock(120, "Ctrl+Alt+P", "tr"));
    }

    #[test]
    fn lock_uses_defaults() {
        assert_eq!(parse(&["x", "--lock", "60"]), lock(60, "Ctrl+Shift+U", "en"));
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
    fn unknown_language_is_error() {
        assert!(parse(&["x", "--lock", "60", "--language", "de"]).unwrap_err().contains("de"));
    }

    #[test]
    fn unknown_flag_is_error() {
        assert!(parse(&["x", "--frobnicate"]).unwrap_err().contains("--frobnicate"));
    }
}
