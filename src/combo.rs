use std::collections::HashSet;
use std::fmt;
use std::str::FromStr;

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
    UnknownKey(String),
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
    /// True when the combo's keys are down and no other key is. Low-level hooks report the left and right modifier keys under their own codes, and either one counts.
    pub fn held_alone(&self, held: &HashSet<u16>) -> bool {
        let Modifiers { ctrl, shift, alt, win } = self.modifiers;
        let modifiers = [(ctrl, [0xA2, 0xA3]), (shift, [0xA0, 0xA1]), (alt, [0xA4, 0xA5]), (win, [0x5B, 0x5C])];
        let modifiers_match = modifiers.iter().all(|(wanted, codes)| *wanted == codes.iter().any(|code| held.contains(code)));
        let mut other_keys = held.iter().filter(|key| !modifiers.iter().any(|(_, codes)| codes.contains(key)));
        modifiers_match && other_keys.next() == Some(&self.key) && other_keys.next().is_none()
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
        let key = key.ok_or(ComboError::NoKey)?;
        if modifiers == (Modifiers { win: true, ..Modifiers::default() }) && key == u16::from(b'L') {
            return Err(ComboError::WinL);
        }
        Ok(Self { modifiers, key })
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
        write!(f, "{}", key_name(self.key))
    }
}

impl fmt::Display for ComboError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::NoModifier => write!(f, "the combo needs Ctrl, Shift, Alt or Win"),
            Self::NoKey => write!(f, "the combo needs a key besides Ctrl, Shift, Alt and Win"),
            Self::TwoKeys => write!(f, "the combo takes only one key besides Ctrl, Shift, Alt and Win"),
            Self::WinL => write!(f, "Windows keeps Win+L for itself"),
            Self::UnknownKey(name) => write!(f, "unknown key: {name}"),
        }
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

fn key_name(code: u16) -> String {
    match NAMED_KEYS.iter().find(|(_, known)| *known == code) {
        Some((name, _)) => name.to_string(),
        None if (0x70..=0x7B).contains(&code) => format!("F{}", code - 0x6F),
        None => char::from_u32(code.into()).unwrap_or('?').to_string(),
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
}
