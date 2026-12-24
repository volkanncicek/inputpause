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
    pub minutes: &'static str,
    pub pause_hint: &'static str,
    pub hands_off: &'static str,
    pub resume_hint: &'static str,
    pub resumed: &'static str,
    pub cancel: &'static str,
    pub settings: &'static str,
    pub done: &'static str,
    pub combo_label: &'static str,
    pub combo_change: &'static str,
    pub combo_recording: &'static str,
    pub language_label: &'static str,
    pub system_language: &'static str,
    pub lock_failed: &'static str,
    pub lock_hung: &'static str,
    pub save_failed: &'static str,
    pub hold: &'static str,
    /// `{combo}` stands for the unlock combo.
    pub unlock_hint: &'static str,
    pub combo_no_modifier: &'static str,
    pub combo_no_key: &'static str,
    pub combo_two_keys: &'static str,
    /// `{key}` stands for what the user typed.
    pub combo_unknown_key: &'static str,
    pub combo_unsupported_key: &'static str,
    pub combo_win_l: &'static str,
}

const ENGLISH: Texts = Texts {
    minutes: "minutes",
    pause_hint: "Press the key to pause",
    hands_off: "Take your hands off the keyboard",
    resume_hint: "To resume early, hold the key on the black screen",
    resumed: "Your keyboard and mouse are back",
    cancel: "Cancel",
    settings: "Settings",
    done: "Done",
    combo_label: "Keys that resume early",
    combo_change: "Click the keys to change them",
    combo_recording: "Press the new keys together, or Esc to go back",
    language_label: "Language",
    system_language: "Automatic",
    lock_failed: "The pause did not work, try again.",
    lock_hung: "The pause stopped responding and was ended.",
    save_failed: "The settings could not be saved.",
    hold: "Hold to resume",
    unlock_hint: "or hold {combo} for 2 seconds",
    combo_no_modifier: "Add Ctrl, Shift, Alt or Win.",
    combo_no_key: "Add a key besides Ctrl, Shift, Alt and Win.",
    combo_two_keys: "Use only one key besides Ctrl, Shift, Alt and Win.",
    combo_unknown_key: "Unknown key: {key}",
    combo_unsupported_key: "Use a letter, a digit or F1 to F12.",
    combo_win_l: "Windows keeps Win+L for itself.",
};

const TURKISH: Texts = Texts {
    minutes: "dakika",
    pause_hint: "Duraklatmak için tuşa bas",
    hands_off: "Ellerini klavyeden çek",
    resume_hint: "Erken açmak için siyah ekrandaki tuşu basılı tut",
    resumed: "Klavyen ve faren geri geldi",
    cancel: "Vazgeç",
    settings: "Ayarlar",
    done: "Bitti",
    combo_label: "Erken devam etme tuşları",
    combo_change: "Değiştirmek için tuşlara tıkla",
    combo_recording: "Yeni tuşlara birlikte bas, vazgeçmek için Esc",
    language_label: "Dil",
    system_language: "Otomatik",
    lock_failed: "Duraklatma çalışmadı, tekrar dene.",
    lock_hung: "Duraklatma yanıt vermedi, sonlandırıldı.",
    save_failed: "Ayarlar kaydedilemedi.",
    hold: "Açmak için basılı tut",
    unlock_hint: "ya da {combo} tuşlarını 2 saniye basılı tut",
    combo_no_modifier: "Ctrl, Shift, Alt ya da Win ekle.",
    combo_no_key: "Ctrl, Shift, Alt ve Win dışında bir tuş ekle.",
    combo_two_keys: "Ctrl, Shift, Alt ve Win dışında tek bir tuş kullan.",
    combo_unknown_key: "Bilinmeyen tuş: {key}",
    combo_unsupported_key: "Harf, rakam ya da F1-F12 kullan.",
    combo_win_l: "Win+L'yi Windows kendisi kullanıyor.",
};

impl Texts {
    pub fn combo_error(&self, error: &ComboError) -> String {
        match error {
            ComboError::NoModifier => self.combo_no_modifier.into(),
            ComboError::NoKey => self.combo_no_key.into(),
            ComboError::TwoKeys => self.combo_two_keys.into(),
            ComboError::UnknownKey(key) => self.combo_unknown_key.replace("{key}", key),
            ComboError::UnsupportedKey => self.combo_unsupported_key.into(),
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
