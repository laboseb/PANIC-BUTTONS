//! Langue de l'interface : français ou anglais.
//!
//! Une seule langue est active à la fois, pour tout le processus. Chaque
//! texte visible est écrit dans les deux langues à l'endroit où il sert :
//! `t("Quitter", "Exit")`, ou `tf!("{n} jours", "{n} days")` pour un texte
//! formaté. Par défaut (tests compris) la langue est le français.
//!
//! (c) S. BAILLEUL + AI Claude Opus 5

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Choisit la langue active (`true` = anglais).
pub fn set_english(on: bool) {
    ENGLISH.store(on, Ordering::Relaxed);
}

/// Vrai si l'interface est en anglais.
pub fn en() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// Le texte dans la langue active.
pub fn t(fr: &'static str, en: &'static str) -> &'static str {
    if self::en() {
        en
    } else {
        fr
    }
}

/// `format!` dans la langue active : `tf!("{} jours", "{} days", n)`.
#[macro_export]
macro_rules! tf {
    ($fr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::en() {
            format!($en $(, $arg)*)
        } else {
            format!($fr $(, $arg)*)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn francais_par_defaut() {
        assert_eq!(t("Quitter", "Exit"), "Quitter");
    }
}
