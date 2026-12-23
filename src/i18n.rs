#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Language {
    English,
    Turkish,
}

impl Language {
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "en" => Some(Self::English),
            "tr" => Some(Self::Turkish),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Turkish => "tr",
        }
    }

    pub fn texts(self) -> &'static Texts {
        match self {
            Self::English => &ENGLISH,
            Self::Turkish => &TURKISH,
        }
    }
}

/// Every text the user sees. A struct, so the compiler refuses a language with a missing one.
pub struct Texts {
    pub remaining: &'static str,
    pub hold: &'static str,
    /// `{combo}` stands for the unlock combo.
    pub unlock_hint: &'static str,
}

const ENGLISH: Texts = Texts { remaining: "remaining", hold: "Hold", unlock_hint: "To resume early, hold the ring for 3 seconds or {combo} for 2 seconds." };

const TURKISH: Texts = Texts { remaining: "kaldı", hold: "Basılı tut", unlock_hint: "Erken devam etmek için halkayı 3 saniye ya da {combo} tuşlarını 2 saniye basılı tut." };
