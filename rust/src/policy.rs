//! Stratégies de groupe (GPO).
//!
//! PANIC lit, par priorite croissante :
//!
//! 1. ses valeurs par defaut ;
//! 2. les reglages de l'utilisateur, `HKCU\Software\PanicButton` ;
//! 3. `HKCU\SOFTWARE\Policies\PanicButton` ;
//! 4. `HKLM\SOFTWARE\Policies\PanicButton` — la machine gagne ;
//! 5. la ligne de commande.
//!
//! Tout reglage present aux etapes 3 et 4 est **verrouille** : applique a
//! chaque demarrage, grise dans la fenetre Parametres, signale par un bandeau.
//! L'utilisateur le voit mais ne peut plus le changer. Les reglages absents de
//! la stratégie restent libres et sont conserves dans
//! `HKCU\Software\PanicButton`.
//!
//! Les valeurs de stratégie sont toutes de type `REG_DWORD` et portent les
//! noms releves dans le binaire : `UiMode`, `BtnSize5`, `ShowOff`,
//! `ShowReboot`, `ShowSas`, `GreenAction`, `SafetyCover`, `GuardType`,
//! `GuardGreen`, `ProtectQuit`, `LockPos`, `DockTop`, `TopMost`, `Voice`,
//! `VoiceSex`, `AutoStart`.
//!
//! Ce module ne lit pas le registre : il recoit des couples deja extraits par
//! la coquille Win32, ce qui le rend testable partout.

use crate::config::{find_setting, find_setting_by_reg, Config};
use std::collections::BTreeSet;

/// Reglages imposes par une stratégie, donc non modifiables par l'utilisateur.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Locks(BTreeSet<&'static str>);

impl Locks {
    pub fn new() -> Self {
        Locks(BTreeSet::new())
    }

    /// Verrouille un reglage designe par une cle de ligne de commande.
    pub fn lock(&mut self, key: &str) -> bool {
        self.insert(find_setting(key).or_else(|| find_setting_by_reg(key)))
    }

    /// Verrouille un reglage designe par un **nom de valeur du registre**.
    ///
    /// Les deux espaces de noms se chevauchent sur un point : `Voice` au
    /// registre designe l'annonce vocale (cle `sound`), tandis que `voice` en
    /// ligne de commande designe la voix (registre `VoiceSex`). C'est pourquoi
    /// une stratégie passe par ici et l'interface par [`Locks::lock`].
    pub fn lock_reg(&mut self, name: &str) -> bool {
        self.insert(find_setting_by_reg(name).or_else(|| find_setting(name)))
    }

    /// `cover` et `guard` pilotent la meme case dans l'interface : verrouiller
    /// l'un verrouille l'autre, sinon une stratégie posant `SafetyCover`
    /// laisserait l'utilisateur contourner la consigne par `GuardType`.
    fn insert(&mut self, setting: Option<&'static crate::config::Setting>) -> bool {
        let Some(s) = setting else { return false };
        self.0.insert(s.keys[0]);
        if s.keys[0] == "cover" || s.keys[0] == "guard" {
            self.0.insert("cover");
            self.0.insert("guard");
        }
        true
    }

    /// Ce reglage est-il verrouille ? Accepte une cle, un alias ou un nom de
    /// valeur du registre.
    pub fn is_locked(&self, key: &str) -> bool {
        match find_setting(key).or_else(|| find_setting_by_reg(key)) {
            Some(s) => self.0.contains(s.keys[0]),
            None => false,
        }
    }

    /// Y a-t-il au moins un reglage verrouille ? C'est ce qui declenche le
    /// bandeau d'information dans la fenetre Parametres.
    pub fn any(&self) -> bool {
        !self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Cles canoniques verrouillees, triees.
    pub fn keys(&self) -> impl Iterator<Item = &&'static str> {
        self.0.iter()
    }
}

/// Applique une couche de stratégies a la configuration.
///
/// `entries` vient d'une des deux cles `...\Policies\PanicButton` : des
/// couples (nom de valeur, `REG_DWORD`). Appeler la fonction deux fois, HKCU
/// puis HKLM, donne la bonne priorite.
///
/// Renvoie les noms de valeurs inconnus. Une valeur illisible ou hors domaine
/// est ignoree, jamais fatale : un poste ne doit pas rester sans bouton
/// d'arret a cause d'une faute de frappe dans une GPO.
pub fn apply_layer(cfg: &mut Config, locks: &mut Locks, entries: &[(String, i32)]) -> Vec<String> {
    let mut unknown = Vec::new();
    for (name, value) in entries {
        if cfg.apply_registry(name, *value) {
            locks.lock_reg(name);
        } else {
            unknown.push(name.clone());
        }
    }
    cfg.sanitize();
    unknown
}

/// Applique la couche des reglages de l'utilisateur,
/// `HKCU\Software\PanicButton`, qui ne verrouille rien.
pub fn apply_user(cfg: &mut Config, entries: &[(String, i32)]) -> Vec<String> {
    let mut unknown = Vec::new();
    for (name, value) in entries {
        if !cfg.apply_registry(name, *value) {
            unknown.push(name.clone());
        }
    }
    cfg.sanitize();
    unknown
}

// ===========================================================================
//  Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{BtnSize, Guard, UiMode};

    fn pairs(v: &[(&str, i32)]) -> Vec<(String, i32)> {
        v.iter().map(|(a, b)| (a.to_string(), *b)).collect()
    }

    #[test]
    fn a_policy_applies_and_locks() {
        let mut c = Config::default();
        let mut l = Locks::new();
        let unknown = apply_layer(&mut c, &mut l, &pairs(&[("UiMode", 0)]));
        assert!(unknown.is_empty());
        assert_eq!(c.mode, UiMode::Window);
        assert!(l.is_locked("mode"));
        assert!(l.is_locked("UiMode"));
        assert!(l.any());
        assert_eq!(l.len(), 1);
    }

    #[test]
    fn a_lock_is_recognized_through_every_alias() {
        let mut c = Config::default();
        let mut l = Locks::new();
        apply_layer(&mut c, &mut l, &pairs(&[("ShowSas", 0)]));
        for alias in ["security", "securite", "SÉCURITÉ", "vert", "ShowSas"] {
            assert!(l.is_locked(alias), "alias non reconnu : {alias}");
        }
        assert!(!l.is_locked("mode"));
    }

    #[test]
    fn the_machine_layer_wins_over_the_user_layer() {
        let mut c = Config::default();
        let mut l = Locks::new();
        apply_layer(&mut c, &mut l, &pairs(&[("BtnSize5", 4)])); // HKCU
        apply_layer(&mut c, &mut l, &pairs(&[("BtnSize5", 2)])); // HKLM
        assert_eq!(c.size, BtnSize::P160);
    }

    #[test]
    fn user_settings_lock_nothing() {
        let mut c = Config::default();
        let unknown = apply_user(&mut c, &pairs(&[("TopMost", 0), ("LockPos", 0)]));
        assert!(unknown.is_empty());
        assert!(!c.topmost && !c.lock);
        assert!(!Locks::new().any());
    }

    #[test]
    fn the_two_protection_values_lock_the_same_control() {
        let mut c = Config::default();
        let mut l = Locks::new();
        apply_layer(&mut c, &mut l, &pairs(&[("SafetyCover", 1)]));
        assert!(l.is_locked("guard"), "GuardType doit etre verrouille aussi");
        assert!(l.is_locked("cover"));

        let mut l = Locks::new();
        l.lock("GuardType");
        assert!(l.is_locked("cover"));
    }

    #[test]
    fn a_policy_can_impose_the_glass() {
        let mut c = Config::default();
        let mut l = Locks::new();
        apply_layer(
            &mut c,
            &mut l,
            &pairs(&[("GuardType", 2), ("GuardGreen", 1)]),
        );
        assert_eq!(c.guard, Guard::Glass);
        assert!(c.guardgreen);
        assert!(l.is_locked("guardgreen"));
    }

    #[test]
    fn a_broken_policy_is_reported_and_skipped() {
        let mut c = Config::default();
        let mut l = Locks::new();
        let unknown = apply_layer(
            &mut c,
            &mut l,
            &pairs(&[("UiMode", 99), ("Couleur", 1), ("Voice", 0)]),
        );
        assert_eq!(unknown, vec!["Couleur".to_string()]);
        // La valeur valide est passee, les deux autres n'ont rien casse.
        assert!(!c.sound);
        assert_eq!(c.mode, UiMode::Overlay);
        assert!(l.is_locked("sound"));
    }

    #[test]
    fn a_policy_cannot_leave_the_machine_without_a_button() {
        let mut c = Config::default();
        let mut l = Locks::new();
        apply_layer(
            &mut c,
            &mut l,
            &pairs(&[("ShowOff", 0), ("ShowReboot", 0), ("ShowSas", 0)]),
        );
        assert_eq!(c.visible_buttons(), 1);
    }

    #[test]
    fn no_policy_means_nothing_locked() {
        let mut c = Config::default();
        let mut l = Locks::new();
        assert!(apply_layer(&mut c, &mut l, &[]).is_empty());
        assert!(!l.any() && l.is_empty());
        assert_eq!(c, Config::default());
    }

    #[test]
    fn every_policy_name_announced_by_the_binary_is_accepted() {
        for name in [
            "UiMode",
            "BtnSize5",
            "ShowOff",
            "ShowReboot",
            "ShowSas",
            "GreenAction",
            "SafetyCover",
            "GuardType",
            "GuardGreen",
            "ProtectQuit",
            "LockPos",
            "DockTop",
            "TopMost",
            "Voice",
            "VoiceSex",
            "AutoStart",
        ] {
            let mut c = Config::default();
            let mut l = Locks::new();
            let unknown = apply_layer(&mut c, &mut l, &pairs(&[(name, 1)]));
            assert!(unknown.is_empty(), "nom refuse : {name}");
            assert!(l.any(), "nom non verrouille : {name}");
        }
    }
}
