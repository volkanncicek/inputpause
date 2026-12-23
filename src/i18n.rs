use crate::combo::ComboError;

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

    pub fn of_system() -> Self {
        Self::of_locale(&sys_locale::get_locale().unwrap_or_default())
    }

    fn of_locale(locale: &str) -> Self {
        if locale.split('-').next() == Some("tr") { Self::Turkish } else { Self::English }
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
    pub tagline: &'static str,
    pub minutes: &'static str,
    pub minutes_invalid: &'static str,
    pub pause: &'static str,
    pub pausing_in: &'static str,
    pub cancel: &'static str,
    pub settings: &'static str,
    pub save: &'static str,
    pub combo_label: &'static str,
    pub language_label: &'static str,
    pub system_language: &'static str,
    pub lock_failed: &'static str,
    pub lock_killed: &'static str,
    pub save_failed: &'static str,
    pub remaining: &'static str,
    pub hold: &'static str,
    /// `{combo}` stands for the unlock combo.
    pub unlock_hint: &'static str,
    pub combo_no_modifier: &'static str,
    pub combo_no_key: &'static str,
    pub combo_two_keys: &'static str,
    /// `{key}` stands for what the user typed.
    pub combo_unknown_key: &'static str,
    pub combo_win_l: &'static str,
}

const ENGLISH: Texts = Texts {
    tagline: "Pause keyboard, mouse and touchpad while you clean.",
    minutes: "minutes",
    minutes_invalid: "Enter a whole number from 1 to 10.",
    pause: "Pause input",
    pausing_in: "Take your hands off the keyboard",
    cancel: "Cancel",
    settings: "Settings",
    save: "Save",
    combo_label: "Keys that resume early",
    language_label: "Language",
    system_language: "Same as Windows",
    lock_failed: "The pause could not start.",
    lock_killed: "The pause stopped responding and was ended.",
    save_failed: "The settings could not be saved.",
    remaining: "remaining",
    hold: "Hold",
    unlock_hint: "To resume early, hold the ring for 3 seconds or {combo} for 2 seconds.",
    combo_no_modifier: "Add Ctrl, Shift, Alt or Win.",
    combo_no_key: "Add a key besides Ctrl, Shift, Alt and Win.",
    combo_two_keys: "Use only one key besides Ctrl, Shift, Alt and Win.",
    combo_unknown_key: "Unknown key: {key}",
    combo_win_l: "Windows keeps Win+L for itself.",
};

const TURKISH: Texts = Texts {
    tagline: "Temizlik yaparken klavye, fare ve touchpad'i duraklat.",
    minutes: "dakika",
    minutes_invalid: "1 ile 10 arasında bir tam sayı yaz.",
    pause: "Duraklat",
    pausing_in: "Ellerini klavyeden çek",
    cancel: "Vazgeç",
    settings: "Ayarlar",
    save: "Kaydet",
    combo_label: "Erken devam etme tuşları",
    language_label: "Dil",
    system_language: "Windows ile aynı",
    lock_failed: "Duraklatma başlatılamadı.",
    lock_killed: "Duraklatma yanıt vermedi, sonlandırıldı.",
    save_failed: "Ayarlar kaydedilemedi.",
    remaining: "kaldı",
    hold: "Basılı tut",
    unlock_hint: "Erken devam etmek için halkayı 3 saniye ya da {combo} tuşlarını 2 saniye basılı tut.",
    combo_no_modifier: "Ctrl, Shift, Alt ya da Win ekle.",
    combo_no_key: "Ctrl, Shift, Alt ve Win dışında bir tuş ekle.",
    combo_two_keys: "Ctrl, Shift, Alt ve Win dışında tek bir tuş kullan.",
    combo_unknown_key: "Bilinmeyen tuş: {key}",
    combo_win_l: "Win+L'yi Windows kendisi kullanıyor.",
};

impl Texts {
    pub fn combo_error(&self, error: &ComboError) -> String {
        match error {
            ComboError::NoModifier => self.combo_no_modifier.into(),
            ComboError::NoKey => self.combo_no_key.into(),
            ComboError::TwoKeys => self.combo_two_keys.into(),
            ComboError::UnknownKey(key) => self.combo_unknown_key.replace("{key}", key),
            ComboError::WinL => self.combo_win_l.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_turkish_locales_are_turkish() {
        for (locale, language) in [("tr-TR", Language::Turkish), ("tr", Language::Turkish), ("en-US", Language::English), ("de-DE", Language::English), ("", Language::English)] {
            assert_eq!(Language::of_locale(locale), language, "{locale}");
        }
    }
}
