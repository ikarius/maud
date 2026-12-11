//! The interface language: French by default, or English. A
//! current language for the whole program, set at startup and on
//! each reload of the configuration; a test can change it for its
//! own thread only (C119).

use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Fr,
    En,
}

impl Lang {
    /// A language written in the configuration: `fr` or `en`.
    pub fn parse(name: &str) -> Option<Lang> {
        match name.trim().to_ascii_lowercase().as_str() {
            "fr" => Some(Lang::Fr),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    /// The language of the environment variables, in POSIX order:
    /// the first one set and non-empty decides; English if it starts with
    /// `en`, French otherwise (C115).
    pub fn from_env(lc_all: Option<&str>, lc_messages: Option<&str>, lang: Option<&str>) -> Lang {
        match [lc_all, lc_messages, lang].into_iter().flatten().find(|v| !v.is_empty()) {
            Some(v) if v.starts_with("en") => Lang::En,
            _ => Lang::Fr,
        }
    }

    /// The one from this process's environment.
    pub fn of_env() -> Lang {
        let var = |k: &str| std::env::var(k).ok();
        Lang::from_env(var("LC_ALL").as_deref(), var("LC_MESSAGES").as_deref(), var("LANG").as_deref())
    }

    /// The text in this language.
    pub fn tr(self, fr: &'static str, en: &'static str) -> &'static str {
        match self {
            Lang::Fr => fr,
            Lang::En => en,
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

thread_local! {
    static LOCAL: Cell<Option<Lang>> = const { Cell::new(None) };
}

/// Sets the language of the whole program.
pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

/// Sets the language of this thread only, which takes precedence over the program's; `None`
/// removes it. For tests, which run in parallel (C119).
pub fn set_local(lang: Option<Lang>) {
    LOCAL.with(|l| l.set(lang));
}

/// The current language.
pub fn current() -> Lang {
    LOCAL.with(Cell::get).unwrap_or(if CURRENT.load(Ordering::Relaxed) == Lang::En as u8 { Lang::En } else { Lang::Fr })
}

/// `format!` in the current language: the French template, then the English one;
/// one without the other does not compile.
#[macro_export]
macro_rules! tr {
    ($fr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        match $crate::lang::current() {
            $crate::lang::Lang::Fr => format!($fr $(, $arg)*),
            $crate::lang::Lang::En => format!($en $(, $arg)*),
        }
    };
}

/// The text in the current language.
pub fn tr(fr: &'static str, en: &'static str) -> &'static str {
    current().tr(fr, en)
}

#[cfg(test)]
mod tests {
    use super::*;

    // C119 — a thread's language applies only to it; another one sees the
    // program's.
    #[test]
    fn c119_local_language_stays_on_its_thread() {
        set_local(Some(Lang::En));
        assert_eq!(tr("oui", "yes"), "yes", "control: this thread speaks English");
        let other = std::thread::spawn(|| tr("oui", "yes")).join().unwrap();
        assert_eq!(other, "oui", "a thread's language leaked to the others");
        set_local(None);
    }

    // C115 — the environment: the first variable set decides.
    #[test]
    fn c115_language_from_environment() {
        use Lang::*;
        assert_eq!(Lang::from_env(None, None, Some("en_US.UTF-8")), En);
        assert_eq!(Lang::from_env(None, None, Some("fr_FR.UTF-8")), Fr);
        assert_eq!(Lang::from_env(Some("fr_FR.UTF-8"), None, Some("en_US.UTF-8")), Fr, "LC_ALL first");
        assert_eq!(Lang::from_env(None, Some("en_GB.UTF-8"), Some("fr_FR.UTF-8")), En, "LC_MESSAGES before LANG");
        assert_eq!(Lang::from_env(Some(""), None, Some("en_US")), En, "an empty variable does not decide");
        assert_eq!(Lang::from_env(None, None, Some("de_DE.UTF-8")), Fr, "neither French nor English: French");
        assert_eq!(Lang::from_env(None, None, None), Fr, "nothing: French");
        assert_eq!([Lang::parse("en"), Lang::parse(" FR "), Lang::parse("de")], [Some(En), Some(Fr), None]);
    }
}
