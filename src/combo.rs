use std::collections::HashSet;
use std::fmt;
use std::str::FromStr;

use crate::i18n::Language;
use crate::keys::{ALT, CTRL, SHIFT, WIN};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
}

/// The keys that end a lock early. `key` is a Windows virtual-key code.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Combo {
    pub modifiers: Modifiers,
    pub key: u16,
}

#[derive(Debug, PartialEq)]
pub enum ComboError {
    NoModifier,
    NoKey,
    TwoKeys,
    /// A name that is not a key, on the command line or in the settings file.
    UnknownKey(String),
    /// A real key, pressed in Settings, that has no name here.
    UnsupportedKey,
    /// Windows locks the session on Win+L before any app sees it, so it could never unlock anything.
    WinL,
}

const NAMED_KEYS: [(&str, u16); 5] = [("Backspace", 0x08), ("Tab", 0x09), ("Enter", 0x0D), ("Esc", 0x1B), ("Space", 0x20)];

impl Default for Combo {
    fn default() -> Self {
        Self { modifiers: Modifiers { ctrl: true, shift: true, ..Modifiers::default() }, key: b'U'.into() }
    }
}

impl Combo {
    /// Reads the combo off the keys that are down. `None` until a key besides Ctrl, Shift, Alt and Win is.
    ///
    /// Settings records a new combo with this and the lock recognises it with this, so whatever can be recorded also works.
    pub fn from_held(held: &HashSet<u16>) -> Option<Result<Self, ComboError>> {
        let any = |pair: [u16; 2]| pair.iter().any(|key| held.contains(key));
        let modifiers = Modifiers { ctrl: any(CTRL), shift: any(SHIFT), alt: any(ALT), win: any(WIN) };
        let mut others = held.iter().filter(|key| ![CTRL, SHIFT, ALT, WIN].iter().any(|pair| pair.contains(key)));
        let key = *others.next()?;
        Some(if others.next().is_some() { Err(ComboError::TwoKeys) } else { Self::new(modifiers, key) })
    }

    fn new(modifiers: Modifiers, key: u16) -> Result<Self, ComboError> {
        if modifiers == Modifiers::default() {
            return Err(ComboError::NoModifier);
        }
        if modifiers == (Modifiers { win: true, ..Modifiers::default() }) && key == u16::from(b'L') {
            return Err(ComboError::WinL);
        }
        key_name(key).ok_or(ComboError::UnsupportedKey)?;
        Ok(Self { modifiers, key })
    }

    /// True when the combo's keys are down and no other key is.
    pub fn held_alone(&self, held: &HashSet<u16>) -> bool {
        Self::from_held(held) == Some(Ok(*self))
    }
}

impl FromStr for Combo {
    type Err = ComboError;

    fn from_str(text: &str) -> Result<Self, ComboError> {
        let mut modifiers = Modifiers::default();
        let mut key = None;
        for part in text.split('+').map(str::trim) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" => modifiers.ctrl = true,
                "shift" => modifiers.shift = true,
                "alt" => modifiers.alt = true,
                "win" => modifiers.win = true,
                _ if key.is_some() => return Err(ComboError::TwoKeys),
                _ => key = Some(key_code(part).ok_or(ComboError::UnknownKey(part.into()))?),
            }
        }
        if modifiers == Modifiers::default() {
            return Err(ComboError::NoModifier);
        }
        Self::new(modifiers, key.ok_or(ComboError::NoKey)?)
    }
}

impl fmt::Display for Combo {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Modifiers { ctrl, shift, alt, win } = self.modifiers;
        for (used, name) in [(ctrl, "Ctrl"), (shift, "Shift"), (alt, "Alt"), (win, "Win")] {
            if used {
                write!(f, "{name}+")?;
            }
        }
        write!(f, "{}", key_name(self.key).unwrap_or_default())
    }
}

/// For the command line, which speaks English. The settings window uses the user's language.
impl fmt::Display for ComboError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", Language::English.texts().combo_error(self))
    }
}

fn key_code(name: &str) -> Option<u16> {
    if let Some((_, code)) = NAMED_KEYS.iter().find(|(known, _)| known.eq_ignore_ascii_case(name)) {
        return Some(*code);
    }
    // Windows gives letters and digits the code of their upper-case ASCII character, and F1 to F12 the codes from 0x70.
    match name.as_bytes() {
        [character] if character.is_ascii_alphanumeric() => Some(character.to_ascii_uppercase().into()),
        [b'f' | b'F', ..] => name[1..].parse().ok().filter(|number| (1..=12).contains(number)).map(|number: u16| 0x6F + number),
        _ => None,
    }
}

fn key_name(code: u16) -> Option<String> {
    if let Some((name, _)) = NAMED_KEYS.iter().find(|(_, known)| *known == code) {
        return Some(name.to_string());
    }
    match code {
        0x70..=0x7B => Some(format!("F{}", code - 0x6F)),
        _ => u8::try_from(code).ok().filter(|letter| letter.is_ascii_uppercase() || letter.is_ascii_digit()).map(|letter| char::from(letter).to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default() {
        let combo: Combo = "ctrl+shift+u".parse().unwrap();
        assert_eq!(combo, Combo { modifiers: Modifiers { ctrl: true, shift: true, alt: false, win: false }, key: 0x55 });
        assert_eq!(combo, Combo::default());
    }

    #[test]
    fn case_and_spaces_ignored() {
        assert_eq!(" Ctrl + SHIFT + u ".parse(), Ok(Combo::default()));
    }

    #[test]
    fn rejects_incomplete_or_unknown() {
        let error = |text: &str| text.parse::<Combo>().unwrap_err();
        assert_eq!(error("u"), ComboError::NoModifier);
        assert_eq!(error("ctrl+shift"), ComboError::NoKey);
        assert_eq!(error("ctrl+a+b"), ComboError::TwoKeys);
        assert_eq!(error("ctrl+foo"), ComboError::UnknownKey("foo".into()));
        assert_eq!(error("ctrl+f13"), ComboError::UnknownKey("f13".into()));
        assert_eq!(error("ctrl+ü"), ComboError::UnknownKey("ü".into()));
        assert_eq!(error("win+l"), ComboError::WinL);
        assert_eq!(error(""), ComboError::UnknownKey("".into()));
    }

    #[test]
    fn display_roundtrip() {
        assert_eq!(Combo::default().to_string(), "Ctrl+Shift+U");
        for text in ["Ctrl+A", "Shift+7", "Alt+F1", "Win+F12", "Ctrl+Shift+Alt+Win+Space", "Ctrl+Esc", "Alt+Enter", "Alt+Tab", "Ctrl+Backspace"] {
            assert_eq!(text.parse::<Combo>().unwrap().to_string(), text);
        }
    }

    #[test]
    fn from_held_waits_for_the_last_key_and_names_what_is_wrong() {
        let from = |held: &[u16]| Combo::from_held(&held.iter().copied().collect());
        let (ctrl, shift, right_alt, win) = (CTRL[0], SHIFT[1], ALT[1], WIN[0]);
        assert_eq!(from(&[]), None);
        assert_eq!(from(&[ctrl, shift]), None);
        assert_eq!(from(&[ctrl, shift, 0x55]), Some(Ok(Combo::default())));
        assert_eq!(from(&[ctrl, right_alt, 0x50]), Some("Ctrl+Alt+P".parse()));
        assert_eq!(from(&[win, ctrl, 0x55]), Some("Ctrl+Win+U".parse()));
        assert_eq!(from(&[0x55]), Some(Err(ComboError::NoModifier)));
        assert_eq!(from(&[ctrl, 0x41, 0x42]), Some(Err(ComboError::TwoKeys)));
        assert_eq!(from(&[win, 0x4C]), Some(Err(ComboError::WinL)));
        // Numpad 1, Insert, and the dotted i of a Turkish keyboard.
        for key in [0x61, 0x2D, 0xDE] {
            assert_eq!(from(&[ctrl, key]), Some(Err(ComboError::UnsupportedKey)), "{key:#x}");
        }
    }
}
