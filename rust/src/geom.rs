//! Geometrie proportionnelle des boutons — calculs purs, sans GDI+.
//!
//! Principe : une seule grandeur commande tout, le rayon de l'embase. Toutes
//! les autres cotes en sont des multiples, et l'unite `u = rayon / 40`
//! vaut 1 a la taille normale (100 %). Changer de taille ou de mise a
//! l'echelle DPI ne touche donc qu'un seul nombre.
//!
//! La structure des creneaux porte aussi la correction du plantage de la
//! version C++ (voir [`Layout::build`]).

use crate::config::{BtnSize, Config};

/// Rayon de reference : celui de la taille normale (100 %), a 96 ppp.
/// Embase de 80 px de diametre, bouton de 88 px avec sa marge.
pub const REF_PLATE_RADIUS: f32 = 40.0;

/// Cotes d'un bouton, en pixels, pour une taille et une mise a l'echelle DPI.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Geo {
    /// Rayon de l'embase.
    pub plate_radius: f32,
    /// Unite proportionnelle : `plate_radius / REF_PLATE_RADIUS`.
    pub u: f32,
    /// Rayon du dome, le champignon lui-meme.   — a confirmer : 0.72
    pub dome_radius: f32,
    /// Rayon de la cuvette sous le dome.        — a confirmer : 0.84
    pub cup_radius: f32,
    /// Epaisseur de l'anneau d'armement.        — a confirmer : 0.075
    pub ring_width: f32,
    /// Marge entre l'embase et le bord du volet. — a confirmer : 0.10
    pub margin: f32,
}

impl Geo {
    /// Construit la geometrie pour un rayon d'embase donne.
    pub fn from_plate_radius(plate_radius: f32) -> Self {
        let u = plate_radius / REF_PLATE_RADIUS;
        Geo {
            plate_radius,
            u,
            dome_radius: plate_radius * 0.72,
            cup_radius: plate_radius * 0.84,
            ring_width: plate_radius * 0.075,
            margin: plate_radius * 0.10,
        }
    }

    /// Construit la geometrie pour une taille et une mise a l'echelle DPI.
    ///
    /// `scale` vaut 1.0 a 96 ppp, 1.5 a 144 ppp, etc.
    pub fn new(size: BtnSize, scale: f32) -> Self {
        Self::from_plate_radius(size.plate_radius() * scale)
    }

    /// Cote du carre occupe par un bouton, volet compris.
    pub fn cell(&self) -> f32 {
        2.0 * (self.plate_radius + self.margin)
    }
}

/// Nature d'un bouton. L'ordre est celui d'affichage, de gauche a droite.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonKind {
    /// ROUGE : arret force immediat, `shutdown /s /f /t 0`.
    Off = 0,
    /// BLEU : redemarrage force, `shutdown /r /f /t 0`, applique les mises a
    /// jour en attente et remet a zero le compteur d'activite.
    Reboot = 1,
    /// VERT : equivalent Ctrl + Alt + Suppr, selon `Config::green`.
    Sas = 2,
}

impl ButtonKind {
    /// Y a-t-il une annonce vocale pour ce bouton ?
    ///
    /// Non pour le bouton vert : son action n'a rien de destructeur. C'est le
    /// comportement decrit par l'aide de la version C++.
    pub fn has_voice(self) -> bool {
        self != ButtonKind::Sas
    }

    /// Indice de la ressource WAV, `201 + 2 * nature + voix`.
    pub fn voice_resource(self, voice_index: usize) -> Option<u16> {
        if !self.has_voice() {
            return None;
        }
        Some(201 + 2 * (self as u16) + voice_index as u16)
    }
}

/// Un bouton place dans la surface de dessin.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Slot {
    /// Rang dans la rangee, de gauche a droite, 0 pour le premier visible.
    pub index: usize,
    /// Nature du bouton, qui decide couleur, texte et action.
    pub kind: ButtonKind,
    /// Centre du bouton dans la surface.
    pub cx: f32,
    pub cy: f32,
    /// Ce bouton porte-t-il une protection a ouvrir ?
    pub protected: bool,
}

/// Disposition complete : la rangee de boutons visibles et la taille utile.
#[derive(Clone, PartialEq, Debug)]
pub struct Layout {
    pub geo: Geo,
    pub slots: Vec<Slot>,
    pub width: f32,
    pub height: f32,
}

impl Layout {
    /// Calcule la rangee des boutons visibles.
    ///
    /// Les boutons masques ne laissent pas de trou : c'est leur **rang** qui
    /// change, jamais leur nature. La version C++ plantait precisement parce
    /// que rang et nature y etaient confondus — `g_b[1 - i]` donnait `g_b[-1]`
    /// pour le troisieme bouton, une ecriture hors tableau qui ecrasait les
    /// variables globales voisines, dont `ShowSas`. Ici la nature est un
    /// [`ButtonKind`] porte par le creneau, le rang n'est qu'une position, les
    /// creneaux vivent dans un `Vec`, et aucun calcul d'indice ne peut en
    /// sortir.
    pub fn build(cfg: &Config, scale: f32) -> Self {
        let geo = Geo::new(cfg.size, scale);
        let cell = geo.cell();
        let guarded = cfg.guard.is_protected();

        let mut kinds = Vec::with_capacity(3);
        if cfg.shutdown {
            kinds.push(ButtonKind::Off);
        }
        if cfg.reboot {
            kinds.push(ButtonKind::Reboot);
        }
        if cfg.security {
            kinds.push(ButtonKind::Sas);
        }

        let slots = kinds
            .iter()
            .enumerate()
            .map(|(index, &kind)| Slot {
                index,
                kind,
                cx: cell * (index as f32 + 0.5),
                cy: cell * 0.5,
                // Le bouton vert n'est protege que si guardgreen le demande.
                protected: guarded && (kind != ButtonKind::Sas || cfg.guardgreen),
            })
            .collect::<Vec<_>>();

        Layout {
            width: cell * slots.len() as f32,
            height: cell,
            geo,
            slots,
        }
    }

    /// Creneau situe sous le point `(x, y)`, s'il y en a un.
    ///
    /// Le test porte sur l'embase, donc sur un disque : les coins entre deux
    /// boutons ne declenchent rien, comme les zones transparentes de l'overlay
    /// qui laissent passer le clic.
    pub fn hit(&self, x: f32, y: f32) -> Option<&Slot> {
        let r = self.geo.plate_radius;
        self.slots.iter().find(|s| {
            let dx = x - s.cx;
            let dy = y - s.cy;
            dx * dx + dy * dy <= r * r
        })
    }

    /// Position relative du point dans le bouton, dans `[0, 1]`.
    ///
    /// C'est ce couple que la version C++ passait a `Arm(i, hx, hy)` pour faire
    /// partir les eclats de la glace du point exact du choc.
    pub fn hit_fraction(&self, slot: &Slot, x: f32, y: f32) -> (f32, f32) {
        let r = self.geo.plate_radius;
        let fx = (x - slot.cx + r) / (2.0 * r);
        let fy = (y - slot.cy + r) / (2.0 * r);
        (fx.clamp(0.0, 1.0), fy.clamp(0.0, 1.0))
    }
}

// ===========================================================================
//  Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Guard;

    #[test]
    fn unit_is_one_at_medium_size() {
        let g = Geo::new(BtnSize::P100, 1.0);
        assert_eq!(g.plate_radius, REF_PLATE_RADIUS);
        assert!((g.u - 1.0).abs() < 1e-6);
    }

    #[test]
    fn everything_scales_with_dpi() {
        let a = Geo::new(BtnSize::P200, 1.0);
        let b = Geo::new(BtnSize::P200, 1.5);
        for (x, y) in [
            (a.plate_radius, b.plate_radius),
            (a.dome_radius, b.dome_radius),
            (a.cup_radius, b.cup_radius),
            (a.ring_width, b.ring_width),
            (a.margin, b.margin),
            (a.cell(), b.cell()),
        ] {
            assert!((y - x * 1.5).abs() < 1e-3, "{y} != {x} * 1.5");
        }
    }

    #[test]
    fn three_buttons_by_default_in_display_order() {
        let l = Layout::build(&Config::default(), 1.0);
        assert_eq!(l.slots.len(), 3);
        assert_eq!(l.slots[0].kind, ButtonKind::Off);
        assert_eq!(l.slots[1].kind, ButtonKind::Reboot);
        assert_eq!(l.slots[2].kind, ButtonKind::Sas);
        assert!(l.slots[0].cx < l.slots[1].cx && l.slots[1].cx < l.slots[2].cx);
    }

    #[test]
    fn hiding_a_button_shifts_ranks_but_never_kinds() {
        let c = Config {
            reboot: false,
            ..Default::default()
        };
        let l = Layout::build(&c, 1.0);
        assert_eq!(l.slots.len(), 2);
        assert_eq!(l.slots[0].kind, ButtonKind::Off);
        // Le bouton VERT prend le rang 1 tout en restant un bouton VERT.
        assert_eq!(l.slots[1].kind, ButtonKind::Sas);
        assert_eq!(l.slots[1].index, 1);
    }

    /// Le scenario exact du plantage de la version C++ : trois boutons, action
    /// sur le troisieme. Aucun indice ne peut sortir du vecteur.
    #[test]
    fn arming_the_third_button_touches_only_valid_slots() {
        let l = Layout::build(&Config::default(), 1.0);
        let third = l.slots[2];
        let others: Vec<usize> = l
            .slots
            .iter()
            .filter(|s| s.index != third.index)
            .map(|s| s.index)
            .collect();
        assert_eq!(others, vec![0, 1]);
        assert!(others.iter().all(|&i| i < l.slots.len()));
    }

    #[test]
    fn the_green_button_gets_the_same_protection_as_the_others() {
        // C'etait la demande : « le bouton VERT n'a toujours pas de glace
        // comme les deux autres ».
        let c = Config {
            guard: Guard::Glass,
            guardgreen: true,
            ..Default::default()
        };
        let l = Layout::build(&c, 1.0);
        assert!(l.slots.iter().all(|s| s.protected));
    }

    #[test]
    fn guardgreen_off_leaves_only_the_green_button_free() {
        let c = Config {
            guardgreen: false,
            ..Default::default()
        };
        let l = Layout::build(&c, 1.0);
        for s in &l.slots {
            assert_eq!(s.protected, s.kind != ButtonKind::Sas, "{:?}", s.kind);
        }
    }

    #[test]
    fn no_guard_means_no_protection_anywhere() {
        let c = Config {
            guard: Guard::None,
            ..Default::default()
        };
        let l = Layout::build(&c, 1.0);
        assert!(l.slots.iter().all(|s| !s.protected));
    }

    #[test]
    fn only_red_and_blue_announce_themselves() {
        assert!(ButtonKind::Off.has_voice());
        assert!(ButtonKind::Reboot.has_voice());
        assert!(!ButtonKind::Sas.has_voice());
    }

    /// Les quatre ressources WAV extraites de PANIC.exe : 201 rouge/femme,
    /// 202 rouge/homme, 203 bleu/femme, 204 bleu/homme.
    #[test]
    fn voice_resources_match_the_extracted_wavs() {
        assert_eq!(ButtonKind::Off.voice_resource(0), Some(201));
        assert_eq!(ButtonKind::Off.voice_resource(1), Some(202));
        assert_eq!(ButtonKind::Reboot.voice_resource(0), Some(203));
        assert_eq!(ButtonKind::Reboot.voice_resource(1), Some(204));
        assert_eq!(ButtonKind::Sas.voice_resource(0), None);
    }

    #[test]
    fn hit_testing_is_circular() {
        let l = Layout::build(&Config::default(), 1.0);
        let s = l.slots[1];
        assert_eq!(l.hit(s.cx, s.cy).map(|h| h.kind), Some(ButtonKind::Reboot));
        let r = l.geo.plate_radius;
        assert!(l.hit(s.cx + r * 0.9, s.cy + r * 0.9).is_none());
        assert!(l.hit(-10.0, -10.0).is_none());
    }

    #[test]
    fn hit_fraction_is_centered_and_bounded() {
        let l = Layout::build(&Config::default(), 1.0);
        let s = l.slots[0];
        let (fx, fy) = l.hit_fraction(&s, s.cx, s.cy);
        assert!((fx - 0.5).abs() < 1e-6 && (fy - 0.5).abs() < 1e-6);
        assert_eq!(l.hit_fraction(&s, -10000.0, 10000.0), (0.0, 1.0));
    }

    #[test]
    fn a_single_button_layout_is_one_cell_wide() {
        let c = Config {
            reboot: false,
            security: false,
            ..Default::default()
        };
        let l = Layout::build(&c, 1.0);
        assert_eq!(l.slots.len(), 1);
        assert!((l.width - l.geo.cell()).abs() < 1e-6);
        assert!((l.height - l.geo.cell()).abs() < 1e-6);
    }
}
