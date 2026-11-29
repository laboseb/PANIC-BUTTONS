//! Armement des boutons : la machine a etats des protections.
//!
//! Chaque bouton visible a un etat. Une protection (capot ou glace) se lit
//! ainsi :
//!
//! ```text
//!   Closed --clic--> Opening --(OPEN_MS)--> Open --clic--> Firing
//!                       |                     |
//!                       +----(delai ecoule)---+--> Closing --(CLOSE_MS)--> Closed
//! ```
//!
//! * Un seul bouton arme a la fois : armer l'un referme les autres.
//! * Delai de re-armement : 6 secondes, ou duree de l'annonce + 2 secondes si
//!   elle est plus longue (comportement documente de la version C++).
//! * Un declenchement exige un **second** clic, au moins
//!   [`MIN_FIRE_DELAY_MS`] apres l'armement : un double-clic ne peut donc pas
//!   eteindre le PC par accident.
//! * Un bouton sans protection part au premier clic.
//!
//! Le temps est fourni par l'appelant (millisecondes monotones), ce qui rend
//! le module entierement testable.

use crate::config::VoiceSex;
use crate::geom::ButtonKind;

/// Duree de l'ouverture du capot / de l'eclatement de la glace.
pub const OPEN_MS: u64 = 280;
/// Duree de la fermeture du capot / de la reformation de la glace.
pub const CLOSE_MS: u64 = 320;
/// Duree du vol des eclats de glace.
pub const SHATTER_MS: u64 = 750;
/// Delai minimal entre armement et declenchement.
pub const MIN_FIRE_DELAY_MS: u64 = 400;
/// Delai de re-armement de base.
pub const BASE_REARM_MS: u64 = 6000;
/// Marge ajoutee a la duree de l'annonce.
pub const VOICE_MARGIN_MS: u64 = 2000;

/// Durees des quatre annonces, `[nature][voix]`, en millisecondes. Ce sont
/// exactement celles de la version C++ (`VOICE_MS`), retrouvees aussi dans les
/// fichiers WAV extraits du binaire.
pub const VOICE_MS: [[u64; 2]; 2] = [[4635, 4320], [6188, 5089]];

/// Duree de l'annonce d'un bouton, s'il en a une.
pub fn voice_ms(kind: ButtonKind, voice: VoiceSex) -> Option<u64> {
    match kind {
        ButtonKind::Off => Some(VOICE_MS[0][voice.index()]),
        ButtonKind::Reboot => Some(VOICE_MS[1][voice.index()]),
        ButtonKind::Sas => None,
    }
}

/// Delai au bout duquel une protection ouverte se referme seule.
pub fn rearm_delay(kind: ButtonKind, sound: bool, voice: VoiceSex) -> u64 {
    let v = if sound { voice_ms(kind, voice) } else { None };
    match v {
        Some(ms) => BASE_REARM_MS.max(ms + VOICE_MARGIN_MS),
        None => BASE_REARM_MS,
    }
}

/// Etat d'un bouton.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// Protection en place (ou bouton libre au repos).
    Closed,
    /// Protection en cours d'ouverture.
    Opening,
    /// Protection ouverte : le prochain clic declenche.
    Open,
    /// Protection en train de se remettre en place.
    Closing,
    /// Action declenchee.
    Firing,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SlotState {
    pub phase: Phase,
    /// Instant d'entree dans la phase courante.
    pub since: u64,
    /// Instant ou la protection se refermera (phases Opening et Open).
    pub deadline: u64,
    /// Duree totale de l'armement, pour le decompte.
    pub span: u64,
    /// Point d'impact, en fraction du bouton (eclats de glace).
    pub hit: (f32, f32),
}

impl SlotState {
    fn closed() -> Self {
        SlotState {
            phase: Phase::Closed,
            since: 0,
            deadline: 0,
            span: 1,
            hit: (0.5, 0.5),
        }
    }
}

/// Resultat d'un clic sur un bouton.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClickOutcome {
    /// La protection s'ouvre ; `voice` dit s'il faut jouer l'annonce.
    Armed { voice: bool },
    /// L'action part.
    Fire,
    /// Clic trop rapproche de l'armement, ou action deja en cours.
    Ignored,
}

/// L'ensemble des boutons visibles, dans l'ordre d'affichage.
#[derive(Clone, Debug)]
pub struct Panel {
    pub slots: Vec<SlotState>,
}

impl Panel {
    pub fn new(count: usize) -> Self {
        Panel {
            slots: vec![SlotState::closed(); count],
        }
    }

    /// Indice du bouton arme, s'il y en a un.
    pub fn armed(&self) -> Option<usize> {
        self.slots
            .iter()
            .position(|s| matches!(s.phase, Phase::Opening | Phase::Open))
    }

    /// Une action est-elle en cours ?
    pub fn firing(&self) -> bool {
        self.slots.iter().any(|s| s.phase == Phase::Firing)
    }

    /// Un clic sur le bouton `i`.
    ///
    /// `protected` : le bouton porte-t-il une protection ?
    /// `rearm` : delai de re-armement pour ce bouton (voir [`rearm_delay`]).
    pub fn click(
        &mut self,
        i: usize,
        protected: bool,
        rearm: u64,
        now: u64,
        hit: (f32, f32),
    ) -> ClickOutcome {
        if i >= self.slots.len() || self.firing() {
            return ClickOutcome::Ignored;
        }
        if !protected {
            self.close_others(i, now);
            return ClickOutcome::Fire;
        }
        let s = self.slots[i];
        match s.phase {
            Phase::Closed | Phase::Closing => {
                self.close_others(i, now);
                self.slots[i] = SlotState {
                    phase: Phase::Opening,
                    since: now,
                    deadline: now + rearm,
                    span: rearm.max(1),
                    hit,
                };
                ClickOutcome::Armed { voice: true }
            }
            Phase::Opening | Phase::Open => {
                if now.saturating_sub(s.since) < MIN_FIRE_DELAY_MS {
                    ClickOutcome::Ignored
                } else {
                    ClickOutcome::Fire
                }
            }
            Phase::Firing => ClickOutcome::Ignored,
        }
    }

    /// Marque le bouton `i` comme en cours d'action.
    pub fn set_firing(&mut self, i: usize, now: u64) {
        if let Some(s) = self.slots.get_mut(i) {
            s.phase = Phase::Firing;
            s.since = now;
        }
    }

    /// L'action a echoue, ou elle est terminee (bouton vert) : on referme.
    pub fn release(&mut self, i: usize, now: u64) {
        if let Some(s) = self.slots.get_mut(i) {
            if s.phase != Phase::Closed {
                s.phase = Phase::Closing;
                s.since = now;
            }
        }
    }

    /// Referme tout, sans animation (changement de configuration).
    pub fn reset(&mut self) {
        for s in &mut self.slots {
            *s = SlotState::closed();
        }
    }

    fn close_others(&mut self, i: usize, now: u64) {
        for (j, s) in self.slots.iter_mut().enumerate() {
            if j != i && matches!(s.phase, Phase::Opening | Phase::Open) {
                s.phase = Phase::Closing;
                s.since = now;
            }
        }
    }

    /// Fait avancer le temps. Renvoie `true` si quelque chose a change.
    pub fn tick(&mut self, now: u64) -> bool {
        let mut changed = false;
        for s in &mut self.slots {
            match s.phase {
                Phase::Opening if now >= s.since + OPEN_MS => {
                    s.phase = Phase::Open;
                    changed = true;
                }
                _ => {}
            }
            match s.phase {
                Phase::Opening | Phase::Open if now >= s.deadline => {
                    s.phase = Phase::Closing;
                    s.since = now;
                    changed = true;
                }
                Phase::Closing if now >= s.since + CLOSE_MS => {
                    s.phase = Phase::Closed;
                    changed = true;
                }
                _ => {}
            }
        }
        changed
    }

    /// Faut-il redessiner en continu ? (animation ou decompte en cours)
    pub fn animating(&self) -> bool {
        self.slots.iter().any(|s| s.phase != Phase::Closed)
    }

    /// Ouverture de la protection, de 0 (fermee) a 1 (ouverte).
    pub fn openness(&self, i: usize, now: u64) -> f32 {
        let Some(s) = self.slots.get(i) else {
            return 0.0;
        };
        let t = now.saturating_sub(s.since) as f32;
        match s.phase {
            Phase::Closed => 0.0,
            Phase::Opening => (t / OPEN_MS as f32).clamp(0.0, 1.0),
            Phase::Open | Phase::Firing => 1.0,
            Phase::Closing => 1.0 - (t / CLOSE_MS as f32).clamp(0.0, 1.0),
        }
    }

    /// Temps restant avant re-armement, de 1 (vient d'etre arme) a 0.
    pub fn remaining(&self, i: usize, now: u64) -> f32 {
        let Some(s) = self.slots.get(i) else {
            return 0.0;
        };
        match s.phase {
            Phase::Opening | Phase::Open => {
                (s.deadline.saturating_sub(now) as f32 / s.span as f32).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }

    /// Temps ecoule depuis l'armement (pour le vol des eclats).
    pub fn since_armed(&self, i: usize, now: u64) -> Option<u64> {
        let s = self.slots.get(i)?;
        match s.phase {
            Phase::Opening | Phase::Open | Phase::Firing => {
                Some(now.saturating_sub(s.deadline.saturating_sub(s.span)))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: u64 = 6000;

    #[test]
    fn rearm_delay_follows_the_voice() {
        assert_eq!(rearm_delay(ButtonKind::Sas, true, VoiceSex::Woman), 6000);
        assert_eq!(rearm_delay(ButtonKind::Off, false, VoiceSex::Woman), 6000);
        assert_eq!(rearm_delay(ButtonKind::Off, true, VoiceSex::Man), 6320);
        assert_eq!(rearm_delay(ButtonKind::Reboot, true, VoiceSex::Woman), 8188);
    }

    #[test]
    fn first_click_arms_second_click_fires() {
        let mut p = Panel::new(3);
        assert_eq!(
            p.click(0, true, R, 1000, (0.5, 0.5)),
            ClickOutcome::Armed { voice: true }
        );
        assert_eq!(p.armed(), Some(0));
        assert_eq!(p.click(0, true, R, 2000, (0.5, 0.5)), ClickOutcome::Fire);
    }

    #[test]
    fn a_double_click_cannot_fire() {
        let mut p = Panel::new(1);
        p.click(0, true, R, 1000, (0.5, 0.5));
        assert_eq!(p.click(0, true, R, 1150, (0.5, 0.5)), ClickOutcome::Ignored);
    }

    #[test]
    fn an_unprotected_button_fires_at_once() {
        let mut p = Panel::new(2);
        assert_eq!(p.click(1, false, R, 10, (0.5, 0.5)), ClickOutcome::Fire);
    }

    #[test]
    fn only_one_button_is_armed_at_a_time() {
        let mut p = Panel::new(3);
        p.click(0, true, R, 1000, (0.5, 0.5));
        p.click(2, true, R, 1500, (0.5, 0.5));
        assert_eq!(p.armed(), Some(2));
        assert_eq!(p.slots[0].phase, Phase::Closing);
    }

    #[test]
    fn the_guard_closes_by_itself() {
        let mut p = Panel::new(1);
        p.click(0, true, R, 1000, (0.5, 0.5));
        p.tick(1000 + OPEN_MS);
        assert_eq!(p.slots[0].phase, Phase::Open);
        assert!(p.remaining(0, 4000) > 0.4 && p.remaining(0, 4000) < 0.6);
        p.tick(1000 + R);
        assert_eq!(p.slots[0].phase, Phase::Closing);
        p.tick(1000 + R + CLOSE_MS);
        assert_eq!(p.slots[0].phase, Phase::Closed);
        assert!(!p.animating());
    }

    #[test]
    fn nothing_happens_while_firing() {
        let mut p = Panel::new(2);
        p.click(0, true, R, 1000, (0.5, 0.5));
        p.set_firing(0, 2000);
        assert_eq!(
            p.click(1, false, R, 2100, (0.5, 0.5)),
            ClickOutcome::Ignored
        );
        p.release(0, 3000);
        assert_eq!(p.slots[0].phase, Phase::Closing);
    }

    #[test]
    fn out_of_range_clicks_are_ignored() {
        let mut p = Panel::new(1);
        assert_eq!(p.click(5, true, R, 0, (0.5, 0.5)), ClickOutcome::Ignored);
    }

    #[test]
    fn openness_goes_from_zero_to_one() {
        let mut p = Panel::new(1);
        assert_eq!(p.openness(0, 0), 0.0);
        p.click(0, true, R, 1000, (0.5, 0.5));
        let mid = p.openness(0, 1000 + OPEN_MS / 2);
        assert!(mid > 0.3 && mid < 0.7);
        p.tick(1000 + OPEN_MS);
        assert_eq!(p.openness(0, 1000 + OPEN_MS), 1.0);
    }
}
