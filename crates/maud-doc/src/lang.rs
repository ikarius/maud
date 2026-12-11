//! La langue de l'interface : le français par défaut, ou l'anglais. Une
//! langue courante pour tout le programme, posée au démarrage et à
//! chaque relecture de la configuration ; un test peut la changer pour son
//! seul fil (C119).

use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Fr,
    En,
}

impl Lang {
    /// Une langue écrite dans la configuration : `fr` ou `en`.
    pub fn parse(name: &str) -> Option<Lang> {
        match name.trim().to_ascii_lowercase().as_str() {
            "fr" => Some(Lang::Fr),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    /// La langue des variables de l'environnement, dans l'ordre de POSIX :
    /// la première posée et non vide décide ; l'anglais si elle commence par
    /// `en`, le français sinon (C115).
    pub fn from_env(lc_all: Option<&str>, lc_messages: Option<&str>, lang: Option<&str>) -> Lang {
        match [lc_all, lc_messages, lang].into_iter().flatten().find(|v| !v.is_empty()) {
            Some(v) if v.starts_with("en") => Lang::En,
            _ => Lang::Fr,
        }
    }

    /// Celle de l'environnement de ce processus.
    pub fn of_env() -> Lang {
        let var = |k: &str| std::env::var(k).ok();
        Lang::from_env(var("LC_ALL").as_deref(), var("LC_MESSAGES").as_deref(), var("LANG").as_deref())
    }

    /// Le texte de cette langue.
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

/// Pose la langue de tout le programme.
pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

/// Pose la langue de ce seul fil, qui passe avant celle du programme ; `None`
/// la retire. Pour les tests, qui tournent en parallèle (C119).
pub fn set_local(lang: Option<Lang>) {
    LOCAL.with(|l| l.set(lang));
}

/// La langue courante.
pub fn current() -> Lang {
    LOCAL.with(Cell::get).unwrap_or(if CURRENT.load(Ordering::Relaxed) == Lang::En as u8 { Lang::En } else { Lang::Fr })
}

/// `format!` dans la langue courante : le gabarit français, puis l'anglais ;
/// l'un sans l'autre ne compile pas.
#[macro_export]
macro_rules! tr {
    ($fr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        match $crate::lang::current() {
            $crate::lang::Lang::Fr => format!($fr $(, $arg)*),
            $crate::lang::Lang::En => format!($en $(, $arg)*),
        }
    };
}

/// Le texte de la langue courante.
pub fn tr(fr: &'static str, en: &'static str) -> &'static str {
    current().tr(fr, en)
}

#[cfg(test)]
mod tests {
    use super::*;

    // C119 — la langue d'un fil ne vaut que pour lui ; un autre voit celle du
    // programme.
    #[test]
    fn c119_local_language_stays_on_its_thread() {
        set_local(Some(Lang::En));
        assert_eq!(tr("oui", "yes"), "yes", "témoin : ce fil parle anglais");
        let other = std::thread::spawn(|| tr("oui", "yes")).join().unwrap();
        assert_eq!(other, "oui", "la langue d'un fil a fui vers les autres");
        set_local(None);
    }

    // C115 — l'environnement : la première variable posée décide.
    #[test]
    fn c115_language_from_environment() {
        use Lang::*;
        assert_eq!(Lang::from_env(None, None, Some("en_US.UTF-8")), En);
        assert_eq!(Lang::from_env(None, None, Some("fr_FR.UTF-8")), Fr);
        assert_eq!(Lang::from_env(Some("fr_FR.UTF-8"), None, Some("en_US.UTF-8")), Fr, "LC_ALL d'abord");
        assert_eq!(Lang::from_env(None, Some("en_GB.UTF-8"), Some("fr_FR.UTF-8")), En, "LC_MESSAGES avant LANG");
        assert_eq!(Lang::from_env(Some(""), None, Some("en_US")), En, "une variable vide ne décide pas");
        assert_eq!(Lang::from_env(None, None, Some("de_DE.UTF-8")), Fr, "ni français ni anglais : français");
        assert_eq!(Lang::from_env(None, None, None), Fr, "rien : français");
        assert_eq!([Lang::parse("en"), Lang::parse(" FR "), Lang::parse("de")], [Some(En), Some(Fr), None]);
    }
}
