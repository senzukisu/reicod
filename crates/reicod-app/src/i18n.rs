//! Interface language. Strings are written in place as `t("рус", "eng")`
//! so both versions stay next to each other; there are only two languages.

use std::sync::atomic::{AtomicBool, Ordering};

static RUSSIAN: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ru,
    En,
}

impl Lang {
    /// From settings ("ru", "en"); anything else means the system language.
    pub fn from_setting(value: Option<&str>) -> Self {
        match value.map(str::to_lowercase).as_deref() {
            Some("ru") => Lang::Ru,
            Some("en") => Lang::En,
            _ => Self::system(),
        }
    }

    pub fn system() -> Self {
        match sys_locale::get_locale() {
            Some(locale) if locale.to_lowercase().starts_with("ru") => Lang::Ru,
            _ => Lang::En,
        }
    }
}

pub fn set(lang: Lang) {
    RUSSIAN.store(lang == Lang::Ru, Ordering::Relaxed);
}

pub fn is_ru() -> bool {
    RUSSIAN.load(Ordering::Relaxed)
}

/// Picks the string for the current language.
pub fn t(ru: &'static str, en: &'static str) -> &'static str {
    if is_ru() {
        ru
    } else {
        en
    }
}

/// `format!` with a Russian and an English template.
#[macro_export]
macro_rules! tr {
    ($ru:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::is_ru() {
            format!($ru $(, $arg)*)
        } else {
            format!($en $(, $arg)*)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_language() {
        assert_eq!(Lang::from_setting(Some("RU")), Lang::Ru);
        assert_eq!(Lang::from_setting(Some("en")), Lang::En);
        set(Lang::Ru);
        let n = 3;
        assert_eq!(t("да", "yes"), "да");
        assert_eq!(tr!("файлов: {n}", "{n} files"), "файлов: 3");
        set(Lang::En);
        assert_eq!(tr!("файлов: {n}", "{n} files"), "3 files");
    }
}
