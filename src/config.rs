use std::path::{Path, PathBuf};
use std::{env, fs, io};

use toml::{Table, Value};

use crate::combo::Combo;
use crate::i18n::Language;

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub duration_minutes: u8,
    pub combo: Combo,
    /// `None` follows the system language.
    pub language: Option<Language>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { duration_minutes: 2, combo: Combo::default(), language: None }
    }
}

impl Settings {
    /// Reads each value on its own, so one bad value costs only its own setting.
    fn from_toml(text: &str) -> Self {
        let table: Table = text.parse().unwrap_or_default();
        let text_of = |key: &str| table.get(key).and_then(Value::as_str);
        let default = Self::default();
        Self {
            duration_minutes: match table.get("duration_minutes").and_then(Value::as_integer) {
                Some(minutes) => minutes.clamp(1, 10) as u8,
                None => default.duration_minutes,
            },
            combo: text_of("combo").and_then(|combo| combo.parse().ok()).unwrap_or(default.combo),
            language: text_of("language").and_then(Language::from_code),
        }
    }

    fn to_toml(&self) -> String {
        let mut table = Table::new();
        table.insert("duration_minutes".into(), i64::from(self.duration_minutes).into());
        table.insert("combo".into(), self.combo.to_string().into());
        if let Some(language) = self.language {
            table.insert("language".into(), language.code().into());
        }
        table.to_string()
    }
}

/// Never fails: the app must start whatever state the file is in.
pub fn load() -> Settings {
    load_from(&config_paths())
}

pub fn save(settings: &Settings) -> io::Result<()> {
    save_to(settings, &config_paths())
}

fn config_paths() -> Vec<PathBuf> {
    let beside_exe = env::current_exe().ok().map(|exe| exe.with_file_name("inputpause.toml"));
    let app_data = env::var_os("APPDATA").map(|dir| Path::new(&dir).join("InputPause").join("inputpause.toml"));
    beside_exe.into_iter().chain(app_data).collect()
}

/// The newest file wins: when the one beside the exe turns read-only, later saves land in the fallback and the first copy goes stale.
fn load_from(paths: &[PathBuf]) -> Settings {
    let newest = paths.iter().filter_map(|path| Some((fs::metadata(path).ok()?.modified().ok()?, path))).max();
    let text = newest.and_then(|(_, path)| fs::read_to_string(path).ok()).unwrap_or_default();
    Settings::from_toml(&text)
}

fn save_to(settings: &Settings, paths: &[PathBuf]) -> io::Result<()> {
    let text = settings.to_toml();
    let mut result = Err(io::Error::other("no folder to save the settings in"));
    for path in paths {
        result = write_file(path, &text);
        if result.is_ok() {
            break;
        }
    }
    result
}

fn write_file(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use tempfile::TempDir;

    use super::*;

    fn load_text(text: &str) -> Settings {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("inputpause.toml");
        fs::write(&path, text).unwrap();
        load_from(&[path])
    }

    fn sample() -> Settings {
        Settings { duration_minutes: 5, combo: "Ctrl+Alt+P".parse().unwrap(), language: Some(Language::Turkish) }
    }

    #[test]
    fn missing_file_gives_default() {
        let dir = TempDir::new().unwrap();
        assert_eq!(load_from(&[dir.path().join("nope.toml")]), Settings::default());
    }

    #[test]
    fn garbage_file_gives_default() {
        assert_eq!(load_text("not = [toml"), Settings::default());
    }

    #[test]
    fn bad_value_gives_its_default_and_keeps_the_rest() {
        let settings = load_text("duration_minutes = 5\ncombo = \"u\"\nlanguage = \"tr\"");
        assert_eq!(settings, Settings { combo: Combo::default(), ..sample() });
        let settings = load_text("duration_minutes = \"five\"\ncombo = \"Ctrl+Alt+P\"\nlanguage = \"xx\"");
        assert_eq!(settings, Settings { duration_minutes: 2, language: None, ..sample() });
    }

    #[test]
    fn duration_is_clamped() {
        assert_eq!(load_text("duration_minutes = 0").duration_minutes, 1);
        assert_eq!(load_text("duration_minutes = -3").duration_minutes, 1);
        assert_eq!(load_text("duration_minutes = 999").duration_minutes, 10);
    }

    #[test]
    fn save_then_load_roundtrip() {
        let dir = TempDir::new().unwrap();
        let paths = [dir.path().join("new folder").join("inputpause.toml")];
        for settings in [sample(), Settings::default()] {
            save_to(&settings, &paths).unwrap();
            assert_eq!(load_from(&paths), settings);
        }
    }

    #[test]
    fn save_falls_back_when_the_first_path_is_unwritable() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("a file, not a folder");
        fs::write(&file, "").unwrap();
        let paths = [file.join("inputpause.toml"), dir.path().join("fallback.toml")];
        save_to(&sample(), &paths).unwrap();
        assert_eq!(load_from(&paths), sample());
        assert!(save_to(&sample(), &paths[..1]).is_err());
    }

    #[test]
    fn newest_file_wins() {
        let dir = TempDir::new().unwrap();
        let paths = [dir.path().join("old.toml"), dir.path().join("new.toml")];
        save_to(&Settings::default(), &paths[..1]).unwrap();
        save_to(&sample(), &paths[1..]).unwrap();
        let an_hour_ago = SystemTime::now() - Duration::from_secs(3600);
        fs::File::options().write(true).open(&paths[0]).unwrap().set_modified(an_hour_ago).unwrap();
        assert_eq!(load_from(&paths), sample());
    }
}
