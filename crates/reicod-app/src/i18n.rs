//! Interface language. Strings are written in place as `t("рус", "eng")`
//! so the two main versions stay next to each other. Ukrainian is looked up
//! by the Russian text in `i18n_uk`; `tr!` templates carry it as a third string.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::LazyLock;

static LANG: AtomicU8 = AtomicU8::new(Lang::En as u8);

static UKRAINIAN: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| crate::i18n_uk::STRINGS.iter().copied().collect());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Lang {
    Ru,
    En,
    Uk,
}

impl Lang {
    /// From settings ("ru", "en", "uk"); anything else means the system language.
    pub fn from_setting(value: Option<&str>) -> Self {
        match value.map(str::to_lowercase).as_deref() {
            Some("ru") => Lang::Ru,
            Some("en") => Lang::En,
            Some("uk" | "ua") => Lang::Uk,
            _ => Self::system(),
        }
    }

    pub fn system() -> Self {
        match sys_locale::get_locale().map(|l| l.to_lowercase()) {
            Some(locale) if locale.starts_with("ru") => Lang::Ru,
            Some(locale) if locale.starts_with("uk") => Lang::Uk,
            _ => Lang::En,
        }
    }
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::Ru => "ru",
            Lang::En => "en",
            Lang::Uk => "uk",
        }
    }
}

pub fn set(lang: Lang) {
    LANG.store(lang as u8, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    match LANG.load(Ordering::Relaxed) {
        0 => Lang::Ru,
        2 => Lang::Uk,
        _ => Lang::En,
    }
}

/// Russian only: Ukrainian gets the English docs and links.
pub fn is_ru() -> bool {
    lang() == Lang::Ru
}

/// Picks the string for the current language.
pub fn t(ru: &'static str, en: &'static str) -> &'static str {
    match lang() {
        Lang::Ru => ru,
        Lang::En => en,
        Lang::Uk => UKRAINIAN.get(ru).copied().unwrap_or(en),
    }
}

/// `format!` with Russian, English and Ukrainian templates.
#[macro_export]
macro_rules! tr {
    ($ru:literal, $en:literal, $uk:literal $(, $arg:expr)* $(,)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::Ru => format!($ru $(, $arg)*),
            $crate::i18n::Lang::Uk => format!($uk $(, $arg)*),
            $crate::i18n::Lang::En => format!($en $(, $arg)*),
        }
    };
}

/// The Slavic plural form for `n`: 1 файл, 2 файла, 5 файлов.
pub fn plural(n: i64, forms: [&str; 3]) -> &str {
    let (a, b) = (n.abs() % 10, n.abs() % 100);
    if a == 1 && b != 11 {
        forms[0]
    } else if (2..=4).contains(&a) && !(12..=14).contains(&b) {
        forms[1]
    } else {
        forms[2]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_language() {
        assert_eq!(Lang::from_setting(Some("RU")), Lang::Ru);
        assert_eq!(Lang::from_setting(Some("en")), Lang::En);
        assert_eq!(Lang::from_setting(Some("uk")), Lang::Uk);
        set(Lang::Ru);
        let n = 3;
        assert_eq!(t("Сохранить", "Save"), "Сохранить");
        assert_eq!(tr!("файлов: {n}", "{n} files", "файлів: {n}"), "файлов: 3");
        set(Lang::Uk);
        assert_eq!(t("Сохранить", "Save"), "Зберегти");
        assert_eq!(t("нет такой строки", "no such string"), "no such string");
        assert_eq!(tr!("файлов: {n}", "{n} files", "файлів: {n}"), "файлів: 3");
        set(Lang::En);
        assert_eq!(tr!("файлов: {n}", "{n} files", "файлів: {n}"), "3 files");
    }

    #[test]
    fn plurals() {
        assert_eq!(plural(1, ["день", "дня", "дней"]), "день");
        assert_eq!(plural(3, ["день", "дня", "дней"]), "дня");
        assert_eq!(plural(11, ["день", "дня", "дней"]), "дней");
        assert_eq!(plural(22, ["день", "дня", "дней"]), "дня");
    }

    /// A `t("…", "…")` without a Ukrainian line would quietly show English.
    #[test]
    fn every_string_has_ukrainian() {
        let table: std::collections::HashSet<&str> =
            crate::i18n_uk::STRINGS.iter().map(|(ru, _)| *ru).collect();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = Vec::new();
        let mut checked = 0;
        let mut paths = vec![dir];
        while let Some(path) = paths.pop() {
            if path.is_dir() {
                let entries = std::fs::read_dir(path).unwrap();
                paths.extend(entries.map(|e| e.unwrap().path()));
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name.starts_with("i18n") {
                continue;
            }
            let text = std::fs::read_to_string(&path)
                .unwrap()
                .replace("\r\n", "\n");
            let mut rest = text.as_str();
            while let Some(at) = rest.find("t(") {
                let before = rest[..at].chars().next_back();
                rest = &rest[at + 2..];
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
                    continue;
                }
                let Some(literal) = first_literal(rest) else {
                    continue;
                };
                checked += 1;
                if !table.contains(literal.as_str()) {
                    missing.push(format!("{name}: {literal}"));
                }
            }
        }
        assert!(checked > 300, "only {checked} strings found");
        assert!(
            missing.is_empty(),
            "no Ukrainian for:\n{}",
            missing.join("\n")
        );
    }

    /// The value of a string literal right at the start (after spaces), with
    /// `\"` and line continuations resolved the way the compiler does.
    fn first_literal(text: &str) -> Option<String> {
        let text = text.trim_start();
        let mut chars = text.strip_prefix('"')?.chars();
        let mut out = String::new();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    '\n' => {
                        let rest: String = chars.collect();
                        chars = String::leak(rest.trim_start().to_owned()).chars();
                    }
                    'n' => out.push('\n'),
                    other => out.push(other),
                },
                c => out.push(c),
            }
        }
        None
    }

    #[test]
    fn every_ukrainian_key_is_unique() {
        let mut seen = std::collections::HashSet::new();
        for (ru, _) in crate::i18n_uk::STRINGS {
            assert!(seen.insert(ru), "twice: {ru}");
        }
    }
}
