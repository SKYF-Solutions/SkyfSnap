//! Interface language: Vietnamese and English.
//!
//! Both texts sit side by side where they are used: `tr("Lưu", "Save")`, or `tf!` when the text has
//! placeholders.

use std::sync::atomic::{AtomicBool, Ordering};

/// Language the user picked, or `Auto` to follow the operating system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanguageChoice {
    Auto,
    Vietnamese,
    English,
}

impl LanguageChoice {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Vietnamese => "vi",
            Self::English => "en",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "vi" => Some(Self::Vietnamese),
            "en" => Some(Self::English),
            _ => None,
        }
    }

    pub fn is_english(self) -> bool {
        match self {
            Self::Auto => SYSTEM_ENGLISH.load(Ordering::Relaxed),
            Self::Vietnamese => false,
            Self::English => true,
        }
    }
}

static SYSTEM_ENGLISH: AtomicBool = AtomicBool::new(false);
static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Record what `Auto` means on this machine; call once at startup, before `use_language`.
pub fn set_system_is_vietnamese(vietnamese: bool) {
    SYSTEM_ENGLISH.store(!vietnamese, Ordering::Relaxed);
}

/// Switch every text drawn from now on.
pub fn use_language(choice: LanguageChoice) {
    ENGLISH.store(choice.is_english(), Ordering::Relaxed);
}

pub fn is_english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// Pick the text for the current language.
pub fn tr<T>(vietnamese: T, english: T) -> T {
    if is_english() {
        english
    } else {
        vietnamese
    }
}

/// `format!` with a Vietnamese and an English template sharing the same arguments.
#[macro_export]
macro_rules! tf {
    ($vietnamese:literal, $english:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::is_english() {
            format!($english $(, $arg)*)
        } else {
            format!($vietnamese $(, $arg)*)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choice_roundtrips_and_resolves() {
        for c in [
            LanguageChoice::Auto,
            LanguageChoice::Vietnamese,
            LanguageChoice::English,
        ] {
            assert_eq!(LanguageChoice::parse(c.as_str()), Some(c));
        }
        assert_eq!(LanguageChoice::parse("fr"), None);
        assert!(LanguageChoice::English.is_english());
        assert!(!LanguageChoice::Vietnamese.is_english());
    }
}
