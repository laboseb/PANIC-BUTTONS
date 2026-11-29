//! Mises a jour Windows : quand alerter, quand proposer, quand rappeler.
//!
//! La detection elle-meme (registre, Agent Windows Update) est dans la
//! coquille Win32. Ce module ne garde que la logique, testable partout.
//!
//! Deux etapes, que l'utilisateur franchit l'une apres l'autre :
//!
//! 1. [`Stage::Install`] — des mises a jour sont disponibles mais pas encore
//!    installees. Un redemarrage ne les installe pas : on invite a ouvrir
//!    Windows Update pour les telecharger et les installer.
//! 2. [`Stage::Restart`] — des mises a jour sont installees et n'attendent
//!    plus que le redemarrage : on propose le bouton bleu.
//!
//! Dans les deux cas : pastille sur le bouton bleu, notification une fois,
//! proposition [`FIRST_DELAY_MS`] apres la detection (jamais a la seconde ou
//! la session s'ouvre), reports d'une ou quatre heures, rien pendant qu'une
//! protection est ouverte. Le passage d'une etape a l'autre relance le
//! cycle ; quand Windows ne signale plus rien, tout s'efface.

use crate::config::UpdateMode;

/// Delai entre la detection et la premiere proposition.
pub const FIRST_DELAY_MS: u64 = 2 * 60 * 1000;
/// Frequence de verification.
pub const CHECK_EVERY_MS: u64 = 10 * 60 * 1000;
/// Juste apres l'ouverture de Windows Update par PANIC : releve toutes les
/// deux minutes pendant une heure, pour proposer le redemarrage des que
/// l'installation est terminee.
pub const WATCH_EVERY_MS: u64 = 2 * 60 * 1000;
pub const WATCH_FOR_MS: u64 = 60 * 60 * 1000;
/// Reports proposes a l'utilisateur.
pub const SNOOZE_SHORT_MS: u64 = 60 * 60 * 1000;
pub const SNOOZE_LONG_MS: u64 = 4 * 60 * 60 * 1000;

/// Ce que l'utilisateur a a faire.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// Rien.
    #[default]
    None,
    /// Installer les mises a jour disponibles, depuis Windows Update.
    Install,
    /// Redemarrer pour finaliser les mises a jour installees.
    Restart,
}

impl Stage {
    /// Etape a partir des deux constats ; le redemarrage passe d'abord.
    pub fn from(restart_required: bool, available: usize) -> Self {
        if restart_required {
            Stage::Restart
        } else if available > 0 {
            Stage::Install
        } else {
            Stage::None
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reminder {
    stage: Stage,
    /// Prochaine proposition, s'il y en a une de prevue.
    next: Option<u64>,
    /// La notification de cette etape a-t-elle deja ete montree ?
    announced: bool,
}

impl Reminder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// Des mises a jour attendent-elles un redemarrage ?
    pub fn restart_required(&self) -> bool {
        self.stage == Stage::Restart
    }

    /// Nouveau releve. Renvoie `true` si l'etape a change.
    pub fn observe(&mut self, stage: Stage, now: u64) -> bool {
        if stage == self.stage {
            return false;
        }
        self.stage = stage;
        self.announced = false;
        self.next = if stage == Stage::None {
            None
        } else {
            Some(now + FIRST_DELAY_MS)
        };
        true
    }

    /// Faut-il montrer maintenant la proposition ?
    pub fn due(&self, now: u64, mode: UpdateMode, busy: bool) -> bool {
        mode == UpdateMode::Prompt
            && self.stage != Stage::None
            && !busy
            && self.next.is_some_and(|t| now >= t)
    }

    /// La proposition vient d'etre montree et reportee de `ms`.
    pub fn snooze(&mut self, now: u64, ms: u64) {
        if self.stage != Stage::None {
            self.next = Some(now + ms);
        }
    }

    /// A appeler une seule fois par etape : `true` la premiere fois, pour
    /// une notification (zone de notification).
    pub fn announce(&mut self, mode: UpdateMode) -> bool {
        if self.stage != Stage::None && !self.announced && mode != UpdateMode::Off {
            self.announced = true;
            true
        } else {
            false
        }
    }

    /// Le bouton bleu doit-il porter la pastille ?
    pub fn badge(&self, mode: UpdateMode) -> bool {
        self.stage != Stage::None && mode != UpdateMode::Off
    }
}

/// Une mise a jour connue de Windows Update, non installee.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub title: String,
    /// Deja telechargee sur le poste.
    pub downloaded: bool,
    /// Pilote de peripherique.
    pub driver: bool,
    /// Facultative (« BrowseOnly ») : Windows ne l'installe pas de lui-meme.
    pub optional: bool,
    /// Classee « Mises a jour de securite » ou dotee d'une severite MSRC.
    pub security: bool,
    /// Taille de telechargement maximale, en octets (0 : inconnue).
    pub size: u64,
}

impl Item {
    /// Mise a jour cumulative (le gros paquet mensuel de Windows).
    pub fn cumulative(&self) -> bool {
        let t = self.title.to_lowercase();
        t.contains("cumulative") || t.contains("cumulatif")
    }

    /// Compte-t-elle pour l'alerte (pastille, rappels) ? Les facultatives
    /// sont seulement montrees : sinon la pastille ne s'eteindrait jamais
    /// sur beaucoup de postes.
    pub fn counts(&self) -> bool {
        !self.optional
    }
}

/// Repartit les mises a jour pour la fenetre : d'abord celles du systeme
/// (cumulatives, puis securite, puis le reste), ensuite les pilotes
/// (obligatoires avant facultatifs). L'ordre de Windows est garde a egalite.
pub fn arrange(items: &[Item]) -> (Vec<Item>, Vec<Item>) {
    let mut system: Vec<Item> = items.iter().filter(|i| !i.driver).cloned().collect();
    let mut drivers: Vec<Item> = items.iter().filter(|i| i.driver).cloned().collect();
    system.sort_by_key(|i| (!i.cumulative(), !i.security));
    drivers.sort_by_key(|i| i.optional);
    (system, drivers)
}

/// Nombre de mises a jour qui comptent pour l'alerte.
pub fn required(items: &[Item]) -> usize {
    items.iter().filter(|i| i.counts()).count()
}

/// Taille lisible : « 412 Mo », « 850 Ko », « 1,2 Go » ; vide si inconnue.
pub fn size_label(bytes: u64) -> String {
    const K: f64 = 1024.0;
    let b = bytes as f64;
    if bytes == 0 {
        String::new()
    } else if b >= K * K * K {
        if crate::i18n::en() {
            format!("{:.1} GB", b / (K * K * K))
        } else {
            format!("{:.1} Go", b / (K * K * K)).replace('.', ",")
        }
    } else if b >= K * K {
        let n = (b / (K * K)).round().max(1.0) as u64;
        crate::tf!("{} Mo", "{} MB", n)
    } else {
        let n = (b / K).round().max(1.0) as u64;
        crate::tf!("{} Ko", "{} KB", n)
    }
}

/// Numeros « KB1234567 » cites dans un titre de mise a jour (pour
/// rapprocher une mise a jour de l'historique de Windows Update).
pub fn kb_numbers(title: &str) -> Vec<String> {
    let up = title.to_ascii_uppercase();
    let b = up.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 2 < b.len() {
        if &b[i..i + 2] == b"KB" && b[i + 2].is_ascii_digit() {
            let mut j = i + 2;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            out.push(up[i..j].to_string());
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_without_pending_updates() {
        let r = Reminder::new();
        assert!(!r.due(10_000_000, UpdateMode::Prompt, false));
        assert!(!r.badge(UpdateMode::Prompt));
    }

    #[test]
    fn the_first_prompt_waits_a_little() {
        let mut r = Reminder::new();
        assert!(r.observe(Stage::Restart, 1000));
        assert!(r.badge(UpdateMode::Badge));
        assert!(!r.due(1000, UpdateMode::Prompt, false));
        assert!(r.due(1000 + FIRST_DELAY_MS, UpdateMode::Prompt, false));
    }

    #[test]
    fn badge_mode_never_prompts_and_off_shows_nothing() {
        let mut r = Reminder::new();
        r.observe(Stage::Restart, 0);
        assert!(!r.due(u64::MAX / 2, UpdateMode::Badge, false));
        assert!(!r.badge(UpdateMode::Off));
        assert!(!r.announce(UpdateMode::Off));
    }

    #[test]
    fn snoozing_postpones_the_prompt() {
        let mut r = Reminder::new();
        r.observe(Stage::Restart, 0);
        let t = FIRST_DELAY_MS;
        assert!(r.due(t, UpdateMode::Prompt, false));
        r.snooze(t, SNOOZE_SHORT_MS);
        assert!(!r.due(t + SNOOZE_SHORT_MS - 1, UpdateMode::Prompt, false));
        assert!(r.due(t + SNOOZE_SHORT_MS, UpdateMode::Prompt, false));
    }

    #[test]
    fn never_while_a_guard_is_open() {
        let mut r = Reminder::new();
        r.observe(Stage::Restart, 0);
        assert!(!r.due(FIRST_DELAY_MS, UpdateMode::Prompt, true));
    }

    #[test]
    fn announced_once_per_detection() {
        let mut r = Reminder::new();
        r.observe(Stage::Restart, 0);
        assert!(r.announce(UpdateMode::Prompt));
        assert!(!r.announce(UpdateMode::Prompt));
        r.observe(Stage::None, 10);
        r.observe(Stage::Restart, 20);
        assert!(r.announce(UpdateMode::Badge));
    }

    #[test]
    fn a_restart_clears_everything() {
        let mut r = Reminder::new();
        r.observe(Stage::Restart, 0);
        assert!(r.observe(Stage::None, 5));
        assert!(!r.badge(UpdateMode::Prompt));
        assert!(!r.due(u64::MAX / 2, UpdateMode::Prompt, false));
        assert!(!r.observe(Stage::None, 6));
    }

    #[test]
    fn restart_wins_over_install() {
        assert_eq!(Stage::from(true, 5), Stage::Restart);
        assert_eq!(Stage::from(false, 5), Stage::Install);
        assert_eq!(Stage::from(false, 0), Stage::None);
    }

    #[test]
    fn available_updates_get_the_badge_and_a_prompt() {
        let mut r = Reminder::new();
        r.observe(Stage::Install, 0);
        assert!(r.badge(UpdateMode::Badge));
        assert!(!r.restart_required());
        assert!(r.due(FIRST_DELAY_MS, UpdateMode::Prompt, false));
    }

    #[test]
    fn once_installed_the_restart_cycle_starts_over() {
        let mut r = Reminder::new();
        r.observe(Stage::Install, 0);
        assert!(r.announce(UpdateMode::Prompt));
        r.snooze(FIRST_DELAY_MS, SNOOZE_LONG_MS);
        // Installees depuis Windows Update : redemarrage requis.
        let t = 30 * 60 * 1000;
        assert!(r.observe(Stage::Restart, t));
        assert!(r.restart_required());
        assert!(r.announce(UpdateMode::Prompt));
        assert!(!r.due(t, UpdateMode::Prompt, false));
        assert!(r.due(t + FIRST_DELAY_MS, UpdateMode::Prompt, false));
    }

    #[test]
    fn kb_numbers_are_found_in_titles() {
        assert_eq!(
            kb_numbers("Mise à jour de sécurité pour Microsoft .NET (KB5133966)"),
            vec!["KB5133966"]
        );
        assert_eq!(
            kb_numbers("2026-10 Cumulative (kb5066835) et KB123"),
            vec!["KB5066835", "KB123"]
        );
        assert!(kb_numbers("Pilote Intel - KB").is_empty());
        assert!(kb_numbers("Mise à jour é KBX").is_empty());
    }

    fn item(title: &str, driver: bool, optional: bool, security: bool) -> Item {
        Item {
            title: title.into(),
            driver,
            optional,
            security,
            ..Item::default()
        }
    }

    #[test]
    fn system_updates_come_first_cumulative_then_security() {
        let items = vec![
            item("Pilote Realtek - Audio", true, true, false),
            item(
                "Mise à jour de sécurité .NET (KB5133966)",
                false,
                false,
                true,
            ),
            item(
                "Outil de suppression de logiciels malveillants",
                false,
                false,
                false,
            ),
            item(
                "Mise à jour cumulative pour Windows 11 (KB5066835)",
                false,
                false,
                true,
            ),
            item("Intel - System", true, false, false),
        ];
        let (sys, drv) = arrange(&items);
        let t: Vec<&str> = sys.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(
            t,
            [
                "Mise à jour cumulative pour Windows 11 (KB5066835)",
                "Mise à jour de sécurité .NET (KB5133966)",
                "Outil de suppression de logiciels malveillants"
            ]
        );
        assert_eq!(drv[0].title, "Intel - System");
        assert!(drv[1].optional);
        assert_eq!(required(&items), 4);
    }

    #[test]
    fn optional_drivers_alone_do_not_alert() {
        let items = vec![item("Pilote Realtek - Audio", true, true, false)];
        assert_eq!(required(&items), 0);
        assert_eq!(Stage::from(false, required(&items)), Stage::None);
    }

    #[test]
    fn sizes_read_naturally() {
        assert_eq!(size_label(0), "");
        assert_eq!(size_label(412 * 1024 * 1024 + 5), "412 Mo");
        assert_eq!(size_label(850 * 1024), "850 Ko");
        assert_eq!(size_label(1288 * 1024 * 1024), "1,3 Go");
    }
}
