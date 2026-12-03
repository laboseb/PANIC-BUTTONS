//! Dessin vectoriel GDI+ : boutons coup-de-poing, capot, glace, anneau de
//! decompte, liseré d'ancrage, et la fenetre complete.
//!
//! Tout est proportionnel au rayon de l'embase : le meme code sert de la
//! taille normale de l'overlay au bouton agrandi a 250 % sur un ecran 4K.

use panic_core::i18n::t;
use std::f32::consts::PI;

use panic_core::arm::{Phase, SHATTER_MS};
use panic_core::config::{GreenAction, Guard, StripAnim};
use panic_core::geom::ButtonKind;
use panic_core::uptime::Level;

use super::gdip::{
    argb, fade, mix, shade, Brush, Canvas, Font, Path, Pen, FONT_BOLD, FONT_REGULAR,
};

// ---------------------------------------------------------------------------
//  Palette
// ---------------------------------------------------------------------------

struct Colors {
    dome: u32,
    plate: u32,
}

fn colors(kind: ButtonKind) -> Colors {
    match kind {
        // rouge sur socle jaune
        ButtonKind::Off => Colors {
            dome: argb(255, 214, 32, 28),
            plate: argb(255, 246, 196, 0),
        },
        // bleu sur socle acier
        ButtonKind::Reboot => Colors {
            dome: argb(255, 30, 108, 214),
            plate: argb(255, 168, 177, 188),
        },
        // vert sur socle vert-de-gris
        ButtonKind::Sas => Colors {
            dome: argb(255, 28, 160, 74),
            plate: argb(255, 112, 163, 148),
        },
    }
}

pub const RED_ALERT: u32 = argb(255, 230, 30, 30);
const WHITE: u32 = argb(255, 255, 255, 255);

pub fn level_color(l: Level) -> u32 {
    match l {
        Level::Fresh => argb(255, 60, 200, 90),
        Level::Aging => argb(255, 255, 160, 30),
        Level::Stale => argb(255, 240, 60, 50),
    }
}

// ---------------------------------------------------------------------------
//  Textes associes aux boutons
// ---------------------------------------------------------------------------

pub fn dome_label(kind: ButtonKind, green: GreenAction) -> &'static str {
    match kind {
        ButtonKind::Off => t("ARRÊT", "SHUTDOWN"),
        ButtonKind::Reboot => t("REDÉMARRER", "RESTART"),
        ButtonKind::Sas => match green {
            GreenAction::Menu | GreenAction::Sas => t("SÉCURITÉ", "SECURITY"),
            GreenAction::Lock => t("VERROU", "LOCK"),
            GreenAction::TaskMgr => t("TÂCHES", "TASKS"),
            GreenAction::Switch => t("UTILISATEUR", "SWITCH"),
            GreenAction::Logoff => t("SESSION", "SIGN OUT"),
            GreenAction::Services => "SERVICES",
            GreenAction::Sleep => t("VEILLE", "SLEEP"),
            GreenAction::Hibernate => t("HIBERNER", "HIBERNATE"),
        },
    }
}

pub fn column_title(kind: ButtonKind) -> &'static str {
    match kind {
        ButtonKind::Off => t("ARRÊT D'URGENCE", "EMERGENCY SHUTDOWN"),
        ButtonKind::Reboot => t("REDÉMARRAGE D'URGENCE", "EMERGENCY RESTART"),
        ButtonKind::Sas => t("SÉCURITÉ WINDOWS", "WINDOWS SECURITY"),
    }
}

/// Legende en deux lignes, reprise de la version C++.
pub fn caption(kind: ButtonKind, green: GreenAction) -> (&'static str, &'static str) {
    match kind {
        ButtonKind::Off => (
            t("ARRÊT — extinction forcée immédiate", "SHUTDOWN — instant forced stop"),
            t("Ferme tout de force, sans délai ni confirmation.", "Closes everything by force, no delay, no confirmation."),
        ),
        ButtonKind::Reboot => (
            t("REDÉMARRER LE PC — cycle complet", "RESTART THE PC — full cycle"),
            t("Finalise les mises à jour Windows déjà installées.", "Finishes the Windows updates already installed."),
        ),
        ButtonKind::Sas => match green {
            GreenAction::Menu => (
                t("SÉCURITÉ — équivalent Ctrl+Alt+Suppr", "SECURITY — Ctrl+Alt+Del equivalent"),
                t("Verrouiller, gestionnaire des tâches, session…", "Lock, Task Manager, session…"),
            ),
            GreenAction::Sas => (
                t("CTRL + ALT + SUPPR", "CTRL + ALT + DEL"),
                t("Accès rapide à l'écran de sécurité Windows", "Quick access to the Windows security screen"),
            ),
            GreenAction::Lock => (
                t("VERROUILLER LA SESSION", "LOCK THE SESSION"),
                t("Accès rapide à l'écran de sécurité Windows", "Quick access to the Windows security screen"),
            ),
            GreenAction::TaskMgr => (
                t("GESTIONNAIRE DES TÂCHES", "TASK MANAGER"),
                t("Accès rapide à l'écran de sécurité Windows", "Quick access to the Windows security screen"),
            ),
            GreenAction::Switch => (
                t("CHANGER D'UTILISATEUR", "SWITCH USER"),
                t("Accès rapide à l'écran de sécurité Windows", "Quick access to the Windows security screen"),
            ),
            GreenAction::Logoff => (
                t("FERMER LA SESSION", "SIGN OUT"),
                t("Accès rapide à l'écran de sécurité Windows", "Quick access to the Windows security screen"),
            ),
            GreenAction::Services => (
                t("SERVICES WINDOWS", "WINDOWS SERVICES"),
                t("Ouvre la console des services (services.msc).", "Opens the services console (services.msc)."),
            ),
            GreenAction::Sleep => (
                t("METTRE EN VEILLE", "SLEEP"),
                t("Veille immédiate : réveil en quelques secondes.", "Immediate sleep: wakes up in seconds."),
            ),
            GreenAction::Hibernate => (
                t("MISE EN VEILLE PROLONGÉE", "HIBERNATE"),
                t("Session enregistrée sur le disque, PC éteint.", "Session saved to disk, PC switched off."),
            ),
        },
    }
}

pub fn firing_text(kind: ButtonKind) -> &'static str {
    match kind {
        ButtonKind::Off => t("ARRÊT EN COURS…", "SHUTTING DOWN…"),
        ButtonKind::Reboot => t("REDÉMARRAGE EN COURS…", "RESTARTING…"),
        ButtonKind::Sas => t("OUVERTURE…", "OPENING…"),
    }
}

// ---------------------------------------------------------------------------
//  Un bouton
// ---------------------------------------------------------------------------

/// Tout ce qu'il faut pour dessiner un bouton a un instant donne.
pub struct ButtonView {
    pub kind: ButtonKind,
    pub cx: f32,
    pub cy: f32,
    /// Rayon de l'embase.
    pub r: f32,
    pub guard: Guard,
    pub protected: bool,
    pub phase: Phase,
    /// Ouverture de la protection, 0..1.
    pub open: f32,
    /// Temps restant avant re-armement, 1..0.
    pub remaining: f32,
    /// Millisecondes depuis l'armement (eclats de glace).
    pub since_armed: Option<u64>,
    /// Point d'impact, en fraction du bouton.
    pub hit: (f32, f32),
    pub green: GreenAction,
    /// Anneau de decompte autour du bouton (overlay).
    pub ring: bool,
    pub focused: bool,
    /// Pastille « mises a jour en attente » (bouton bleu).
    pub badge: Badge,
}

pub fn button(c: &Canvas, v: &ButtonView) {
    let (cx, cy, r) = (v.cx, v.cy, v.r);
    let col = colors(v.kind);
    let pressed = v.phase == Phase::Firing;

    // Ombre portee.
    c.fill_circle(
        &Brush::solid(argb(70, 0, 0, 0)),
        cx,
        cy + r * 0.05,
        r * 1.01,
    );

    // Embase.
    let plate = Brush::radial(
        cx - r,
        cy - r,
        2.0 * r,
        2.0 * r,
        cx - r * 0.35,
        cy - r * 0.4,
        shade(col.plate, 0.45),
        shade(col.plate, -0.35),
    );
    c.fill_circle(&plate, cx, cy, r);
    c.draw_circle(
        &Pen::new(argb(160, 0, 0, 0), (r * 0.025).max(1.0)),
        cx,
        cy,
        r - r * 0.0125,
    );

    // Bandes de danger sur le socle jaune.
    if v.kind == ButtonKind::Off && r >= 30.0 {
        let ring_r = r * 0.92;
        let pen = Pen::new(argb(150, 20, 20, 20), r * 0.10);
        for k in 0..12 {
            let a = k as f32 * 30.0;
            c.draw_arc(&pen, cx, cy, ring_r - r * 0.02, a, 12.0);
        }
    }

    // Cuvette.
    let cup = r * 0.84;
    c.fill_circle(
        &Brush::linear(
            cx - cup,
            cy - cup,
            2.0 * cup,
            2.0 * cup,
            argb(255, 18, 18, 20),
            argb(255, 70, 70, 76),
            true,
        ),
        cx,
        cy,
        cup,
    );

    // Champignon.
    let d = r * if pressed { 0.66 } else { 0.72 };
    let dy = if pressed { r * 0.03 } else { 0.0 };
    let base = if pressed {
        shade(col.dome, -0.25)
    } else {
        col.dome
    };
    let dome = Brush::radial(
        cx - d,
        cy - d + dy,
        2.0 * d,
        2.0 * d,
        cx - d * 0.3,
        cy - d * 0.35 + dy,
        shade(base, 0.35),
        shade(base, -0.45),
    );
    c.fill_circle(&dome, cx, cy + dy, d);
    c.draw_circle(
        &Pen::new(fade(shade(base, -0.6), 0.8), (d * 0.03).max(1.0)),
        cx,
        cy + dy,
        d,
    );
    // Reflet.
    let hw = d * 1.2;
    let hh = d * 0.62;
    c.fill_ellipse(
        &Brush::linear(
            cx - hw / 2.0,
            cy - d * 0.9 + dy,
            hw,
            hh,
            argb(150, 255, 255, 255),
            argb(0, 255, 255, 255),
            true,
        ),
        cx - hw / 2.0,
        cy - d * 0.9 + dy,
        hw,
        hh,
    );

    symbol(c, v.kind, v.green, cx, cy + dy, d);

    // Protection.
    if v.protected {
        match v.guard {
            Guard::Cover => cover(c, v, col.dome),
            Guard::Glass => glass(c, v),
            Guard::None => {}
        }
    }

    // Decompte en anneau (overlay).
    if v.ring && matches!(v.phase, Phase::Opening | Phase::Open) {
        let w = (r * 0.09).max(2.5);
        let rr = r - w / 2.0;
        c.draw_circle(&Pen::new(argb(110, 0, 0, 0), w), cx, cy, rr);
        c.draw_arc(
            &Pen::round(RED_ALERT, w),
            cx,
            cy,
            rr,
            -90.0,
            360.0 * v.remaining,
        );
    }

    match v.badge {
        Badge::None => {}
        Badge::Update => update_badge(c, cx + r * 0.7, cy - r * 0.7, (r * 0.28).max(6.0)),
        Badge::Maintenance => maintenance_badge(c, cx + r * 0.7, cy - r * 0.7, (r * 0.28).max(6.0)),
    }

    if v.focused {
        let pen = Pen::new(argb(200, 255, 255, 255), (r * 0.03).max(1.5));
        c.draw_circle(&pen, cx, cy, r * 1.06);
    }
}

/// Pictogramme ou inscription sur le champignon.
fn symbol(c: &Canvas, kind: ButtonKind, green: GreenAction, cx: f32, cy: f32, d: f32) {
    let ink = argb(235, 255, 255, 255);
    let w = (d * 0.12).max(1.5);
    match kind {
        ButtonKind::Off => {
            let pen = Pen::round(ink, w);
            c.draw_arc(&pen, cx, cy + d * 0.04, d * 0.36, -55.0, 290.0);
            c.line(&pen, cx, cy - d * 0.42, cx, cy - d * 0.02);
        }
        ButtonKind::Reboot => {
            let pen = Pen::round(ink, w);
            let rr = d * 0.36;
            let start = -40.0f32;
            let sweep = 290.0f32;
            c.draw_arc(&pen, cx, cy, rr, start, sweep);
            // Pointe de fleche au bout de l'arc, dans le sens de rotation.
            let a = (start + sweep).to_radians();
            let (px, py) = (cx + rr * a.cos(), cy + rr * a.sin());
            let (tx, ty) = (-a.sin(), a.cos()); // tangente, sens horaire
            let (nx, ny) = (a.cos(), a.sin()); // normale sortante
            let s = d * 0.2;
            let tip = (px + tx * s * 1.1, py + ty * s * 1.1);
            let p1 = (px + nx * s * 0.8, py + ny * s * 0.8);
            let p2 = (px - nx * s * 0.8, py - ny * s * 0.8);
            c.fill_polygon(&Brush::solid(ink), &[tip, p1, p2]);
        }
        ButtonKind::Sas => {
            let label = dome_label(kind, green);
            fit_text(c, label, cx, cy, d * 1.55, d * 0.7, d * 0.36, ink);
        }
    }
}

/// Ecrit un texte en gras, reduit si necessaire pour tenir dans `w`.
fn fit_text(c: &Canvas, s: &str, cx: f32, cy: f32, w: f32, h: f32, max_px: f32, color: u32) {
    // `w` : largeur maximale du texte, centre en (cx, cy).
    let mut px = max_px.max(4.0);
    let mut f = Font::new(px, FONT_BOLD);
    for _ in 0..10 {
        if c.measure(s, &f) <= w || px <= 5.0 {
            break;
        }
        px *= 0.88;
        f = Font::new(px, FONT_BOLD);
    }
    let pad = px;
    c.text(
        s,
        &f,
        color,
        cx - w / 2.0 - pad,
        cy - h / 2.0,
        w + 2.0 * pad,
        h,
        true,
    );
}

/// Le capot articule : une coque translucide de la couleur du bouton, qui
/// pivote autour d'une charniere en haut de l'embase.
fn cover(c: &Canvas, v: &ButtonView, tint: u32) {
    let (cx, cy, r) = (v.cx, v.cy, v.r);
    let theta = (v.open * 94.0).to_radians();
    let k = theta.cos(); // hauteur projetee
    let lr = r * 0.97;
    let hinge = cy - lr;

    // Charniere.
    let hw = r * 0.5;
    let hh = (r * 0.09).max(2.0);
    let hp = Path::new();
    hp.round_rect(cx - hw / 2.0, hinge - hh * 0.6, hw, hh, hh / 2.0);
    c.fill_path(&Brush::solid(argb(230, 40, 40, 44)), &hp);

    let h = 2.0 * lr * k;
    let (top, height, inner) = if h >= 0.0 {
        (hinge, h.max(1.0), false)
    } else {
        (hinge + h, (-h).max(1.0), true)
    };
    let alpha = if inner { 0.55 } else { 0.72 - 0.15 * v.open };
    let base = if inner { shade(tint, -0.35) } else { tint };
    let lid = Brush::radial(
        cx - lr,
        top,
        2.0 * lr,
        height,
        cx - lr * 0.3,
        top + height * 0.3,
        fade(shade(base, 0.5), alpha),
        fade(shade(base, -0.2), alpha + 0.12),
    );
    c.fill_ellipse(&lid, cx - lr, top, 2.0 * lr, height);
    c.draw_ellipse(
        &Pen::new(fade(shade(base, -0.5), 0.9), (r * 0.03).max(1.0)),
        cx - lr,
        top,
        2.0 * lr,
        height,
    );
    if !inner && v.open < 0.3 {
        // Reflet du plastique.
        let rw = lr * 1.1;
        c.fill_ellipse(
            &Brush::solid(argb((90.0 * (1.0 - v.open * 3.0)) as u8, 255, 255, 255)),
            cx - rw / 2.0,
            top + height * 0.08,
            rw,
            height * 0.28,
        );
        if r >= 34.0 && v.open < 0.05 {
            let bw = lr * 1.3;
            let bh = r * 0.2;
            let by = cy + lr * 0.42;
            let band = Path::new();
            band.round_rect(cx - bw / 2.0, by, bw, bh, bh * 0.3);
            c.fill_path(&Brush::solid(argb(200, 20, 20, 24)), &band);
            fit_text(
                c,
                t("SOULEVEZ LE CAPOT", "LIFT THE COVER"),
                cx,
                by + bh / 2.0,
                bw * 0.9,
                bh,
                bh * 0.72,
                argb(240, 255, 255, 255),
            );
        }
    }
}

/// Generateur pseudo-aleatoire deterministe : memes eclats a chaque image.
fn hash(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    (x & 0xFFFF) as f32 / 65535.0
}

/// Nombre d'eclats, comme la version C++.
const SHARDS: usize = 13;

/// La glace de securite dans son cadre a vis.
fn glass(c: &Canvas, v: &ButtonView) {
    let (cx, cy, r) = (v.cx, v.cy, v.r);
    let pane_r = r * 0.95;

    // Cadre metallique.
    let fw = (r * 0.08).max(2.0);
    c.draw_circle(&Pen::new(argb(255, 120, 126, 134), fw), cx, cy, pane_r);
    c.draw_circle(
        &Pen::new(argb(255, 210, 214, 220), (fw * 0.35).max(1.0)),
        cx,
        cy,
        pane_r - fw * 0.25,
    );
    // Les vis ne se distinguent plus sous 20 px de rayon (tailles 25-50 %).
    let screws = if r >= 20.0 { 4 } else { 0 };
    for k in 0..screws {
        let a = (45.0 + 90.0 * k as f32).to_radians();
        let (sx, sy) = (cx + pane_r * a.cos(), cy + pane_r * a.sin());
        let sr = (r * 0.06).max(1.6);
        c.fill_circle(&Brush::solid(argb(255, 190, 194, 200)), sx, sy, sr);
        c.line(
            &Pen::new(argb(255, 80, 84, 90), (sr * 0.35).max(0.8)),
            sx - sr * 0.6,
            sy,
            sx + sr * 0.6,
            sy,
        );
    }

    let pane = |alpha: f32| {
        let b = Brush::radial(
            cx - pane_r,
            cy - pane_r,
            2.0 * pane_r,
            2.0 * pane_r,
            cx - pane_r * 0.4,
            cy - pane_r * 0.4,
            fade(argb(255, 235, 250, 255), 0.55 * alpha),
            fade(argb(255, 150, 200, 225), 0.42 * alpha),
        );
        c.fill_circle(&b, cx, cy, pane_r - fw * 0.5);
        // Reflets obliques.
        let pen = Pen::new(fade(WHITE, 0.55 * alpha), (r * 0.05).max(1.0));
        c.line(
            &pen,
            cx - pane_r * 0.55,
            cy - pane_r * 0.05,
            cx - pane_r * 0.05,
            cy - pane_r * 0.55,
        );
        c.line(
            &pen,
            cx - pane_r * 0.35,
            cy + pane_r * 0.2,
            cx + pane_r * 0.2,
            cy - pane_r * 0.35,
        );
        // Bandeau serigraphie « BRISER LA GLACE », en bas de la vitre.
        if r >= 34.0 {
            let bw = pane_r * 1.3;
            let bh = r * 0.2;
            let by = cy + pane_r * 0.42;
            let band = Path::new();
            band.round_rect(cx - bw / 2.0, by, bw, bh, bh * 0.3);
            c.fill_path(
                &Brush::solid(fade(argb(255, 200, 24, 24), 0.85 * alpha)),
                &band,
            );
            fit_text(
                c,
                t("BRISER LA GLACE", "BREAK THE GLASS"),
                cx,
                by + bh / 2.0,
                bw * 0.9,
                bh,
                bh * 0.72,
                fade(WHITE, alpha),
            );
        }
    };

    match v.phase {
        Phase::Closed => pane(1.0),
        Phase::Closing => pane(1.0 - v.open),
        Phase::Opening | Phase::Open | Phase::Firing => {
            let t = v.since_armed.unwrap_or(SHATTER_MS) as f32;
            if t < SHATTER_MS as f32 {
                shards(c, v, pane_r - fw * 0.5, t / SHATTER_MS as f32);
            }
        }
    }
}

/// Treize eclats qui partent en etoile depuis le point d'impact, tournent et
/// retombent en s'effacant.
fn shards(c: &Canvas, v: &ButtonView, pr: f32, t: f32) {
    let (cx, cy, r) = (v.cx, v.cy, v.r);
    // Point d'impact, ramene a l'interieur de la vitre.
    let mut hx = cx + (v.hit.0 - 0.5) * 2.0 * r;
    let mut hy = cy + (v.hit.1 - 0.5) * 2.0 * r;
    let (dx, dy) = (hx - cx, hy - cy);
    let dist = (dx * dx + dy * dy).sqrt();
    if dist > pr * 0.8 {
        hx = cx + dx / dist * pr * 0.8;
        hy = cy + dy / dist * pr * 0.8;
    }

    // Felures instantanees au moment du choc.
    if t < 0.18 {
        let pen = Pen::new(argb(220, 255, 255, 255), (r * 0.02).max(1.0));
        for k in 0..SHARDS {
            let a = (k as f32 / SHARDS as f32) * 2.0 * PI + hash(k as u32 + 7) * 0.4;
            c.line(&pen, hx, hy, cx + pr * a.cos(), cy + pr * a.sin());
        }
    }

    let alpha = (1.0 - t).powf(1.4);
    let fill = fade(argb(255, 220, 245, 255), 0.65 * alpha);
    let edge = Pen::new(fade(WHITE, 0.85 * alpha), (r * 0.018).max(0.8));
    for k in 0..SHARDS {
        let a0 = (k as f32 / SHARDS as f32) * 2.0 * PI + hash(k as u32) * 0.3;
        let a1 = ((k + 1) as f32 / SHARDS as f32) * 2.0 * PI + hash(k as u32 + 1) * 0.3;
        let p1 = (cx + pr * a0.cos(), cy + pr * a0.sin());
        let p2 = (cx + pr * a1.cos(), cy + pr * a1.sin());
        let mid = ((hx + p1.0 + p2.0) / 3.0, (hy + p1.1 + p2.1) / 3.0);
        // Deplacement : vers l'exterieur, plus la chute.
        let (ox, oy) = (mid.0 - hx, mid.1 - hy);
        let n = (ox * ox + oy * oy).sqrt().max(0.001);
        let speed = r * (0.9 + hash(k as u32 + 31)) * 1.1;
        let tx = ox / n * speed * t;
        let ty = oy / n * speed * t + r * 1.6 * t * t;
        let rot = (hash(k as u32 + 57) - 0.5) * 540.0 * t;
        let pts = [
            (hx - mid.0, hy - mid.1),
            (p1.0 - mid.0, p1.1 - mid.1),
            (p2.0 - mid.0, p2.1 - mid.1),
        ];
        c.transform(mid.0 + tx, mid.1 + ty, rot);
        c.fill_polygon(&Brush::solid(fill), &pts);
        let p = Path::new();
        p.polygon(&pts);
        c.draw_path(&edge, &p);
        c.reset_transform();
    }
}

// ---------------------------------------------------------------------------
//  Liseré d'ancrage (overlay replié en haut d'ecran)
// ---------------------------------------------------------------------------

/// Apparence du lisere replie : couleur, seconde couleur et animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StripStyle {
    /// Couleur principale, 0xRRGGBB.
    pub color: u32,
    /// Seconde couleur de l'animation, 0xRRGGBB.
    pub color2: u32,
    pub anim: StripAnim,
    /// Instant de l'animation, en millisecondes.
    pub t: u64,
}

impl Default for StripStyle {
    fn default() -> Self {
        StripStyle {
            color: panic_core::config::STRIP_COLOR_DEFAULT,
            color2: panic_core::config::STRIP_COLOR2_DEFAULT,
            anim: StripAnim::Off,
            t: 0,
        }
    }
}

/// Duree d'un passage du degrade d'un bord a l'autre.
pub const STRIP_PERIOD_MS: u64 = 2400;

fn opaque(rgb: u32) -> u32 {
    0xFF00_0000 | (rgb & 0x00FF_FFFF)
}

/// Couleur du lisere a l'abscisse relative `u` (0 a 1) : la couleur
/// principale, traversee par une vague douce de la seconde couleur qui
/// glisse d'un bord a l'autre.
pub fn strip_color_at(style: &StripStyle, u: f32) -> u32 {
    let c1 = opaque(style.color);
    if style.anim == StripAnim::Off {
        return c1;
    }
    let phase = (style.t % STRIP_PERIOD_MS) as f32 / STRIP_PERIOD_MS as f32;
    let d = match style.anim {
        StripAnim::RightToLeft => u + phase,
        _ => u - phase,
    };
    let wave = 0.5 + 0.5 * (std::f32::consts::TAU * d).cos();
    mix(c1, opaque(style.color2), wave * wave)
}

pub fn strip(c: &Canvas, w: f32, h: f32, scale: f32, style: &StripStyle) {
    // Bord inferieur biseaute : corps en tranches verticales, chacune avec
    // son degrade clair (haut) vers sombre (bas).
    let bevel = h.min(4.0 * scale);
    let slices = if style.anim == StripAnim::Off {
        1
    } else {
        ((w / (3.0 * scale)).ceil() as usize).clamp(24, 160)
    };
    let sw = w / slices as f32;
    for i in 0..slices {
        let x0 = i as f32 * sw;
        let x1 = if i + 1 == slices { w } else { x0 + sw + 0.6 };
        let base = strip_color_at(style, (x0 + sw / 2.0) / w);
        let top = shade(base, 0.22);
        let bottom = shade(base, -0.38);
        // Coins biseautes : les tranches extremes suivent le biseau.
        let bl = if x0 < bevel { bevel.max(x0) } else { x0 };
        let br = if x1 > w - bevel {
            (w - bevel).min(x1)
        } else {
            x1
        };
        let poly = [(x0, 0.0), (x1, 0.0), (br.max(bl), h), (bl, h)];
        c.fill_polygon(
            &Brush::linear(x0, 0.0, x1 - x0, h, top, bottom, true),
            &poly,
        );
    }
    // Poignee centrale.
    let gw = (w * 0.18).clamp(16.0 * scale, 60.0 * scale);
    let gh = (h * 0.35).max(1.0);
    c.fill_rect(
        &Brush::solid(argb(200, 255, 240, 235)),
        (w - gw) / 2.0,
        (h - gh) / 2.0,
        gw,
        gh,
    );
}

// ---------------------------------------------------------------------------
//  Fenetre complete
// ---------------------------------------------------------------------------

pub struct WindowView<'a> {
    /// Dimensions de la scene (la fenetre, ou sa miniature dans l'aide).
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub buttons: &'a [ButtonView],
    pub titles_y: f32,
    pub caption_y: f32,
    pub col_w: f32,
    pub status: &'a str,
    pub status_color: u32,
    pub uptime: &'a str,
    pub uptime_color: u32,
    pub footer: &'a str,
    pub gear: (f32, f32, f32),
    pub gear_hot: bool,
}

/// Bandes de danger jaunes et noires.
pub fn hazard(c: &Canvas, y: f32, w: f32, h: f32, s: f32) {
    c.fill_rect(&Brush::solid(argb(255, 245, 196, 0)), 0.0, y, w, h);
    c.clip_rect(0.0, y, w, h);
    let step = 22.0 * s;
    let black = Brush::solid(argb(255, 25, 25, 25));
    let mut x = -h;
    while x < w + h {
        c.fill_polygon(
            &black,
            &[
                (x, y + h),
                (x + step * 0.5, y + h),
                (x + step * 0.5 + h, y),
                (x + h, y),
            ],
        );
        x += step;
    }
    c.reset_clip();
}

pub fn window(c: &Canvas, v: &WindowView) {
    let s = v.scale;
    let w = v.width;
    let h = v.height;
    c.fill_rect(
        &Brush::linear(
            0.0,
            0.0,
            w,
            h,
            argb(255, 40, 44, 52),
            argb(255, 22, 24, 29),
            true,
        ),
        0.0,
        0.0,
        w,
        h,
    );
    let band = 9.0 * s;
    hazard(c, 0.0, w, band, s);
    hazard(c, h - band, w, band, s);

    // Titre.
    let title = Font::new(26.0 * s, FONT_BOLD);
    let sub = Font::new(13.0 * s, FONT_REGULAR);
    c.text(
        "PANIC",
        &title,
        argb(255, 255, 255, 255),
        18.0 * s,
        band + 8.0 * s,
        200.0 * s,
        34.0 * s,
        false,
    );
    c.text(
        t("Extinction ou redémarrage immédiat et forcé", "Immediate, forced shutdown or restart"),
        &sub,
        argb(255, 170, 178, 190),
        18.0 * s,
        band + 40.0 * s,
        w - 80.0 * s,
        20.0 * s,
        false,
    );
    gear(c, v.gear.0, v.gear.1, v.gear.2, v.gear_hot);

    // Colonnes.
    let col_title = Font::new(13.5 * s, FONT_BOLD);
    let cap1 = Font::new(12.0 * s, FONT_BOLD);
    let cap2 = Font::new(11.5 * s, FONT_REGULAR);
    for b in v.buttons {
        let x0 = b.cx - v.col_w / 2.0;
        c.text(
            column_title(b.kind),
            &col_title,
            argb(255, 230, 232, 236),
            x0,
            v.titles_y,
            v.col_w,
            20.0 * s,
            true,
        );
        button(c, b);
        // Barre de decompte.
        let bw = b.r * 2.0;
        let by = b.cy + b.r * 1.12;
        let bh = 6.0 * s;
        c.fill_rect(
            &Brush::solid(argb(255, 55, 60, 70)),
            b.cx - bw / 2.0,
            by,
            bw,
            bh,
        );
        if matches!(b.phase, Phase::Opening | Phase::Open) {
            c.fill_rect(
                &Brush::solid(RED_ALERT),
                b.cx - bw / 2.0,
                by,
                bw * b.remaining,
                bh,
            );
        }
        let (l1, l2) = caption(b.kind, b.green);
        c.text(
            l1,
            &cap1,
            argb(255, 235, 236, 240),
            x0 + 6.0 * s,
            v.caption_y,
            v.col_w - 12.0 * s,
            18.0 * s,
            true,
        );
        c.text(
            l2,
            &cap2,
            argb(255, 160, 168, 180),
            x0 + 6.0 * s,
            v.caption_y + 18.0 * s,
            v.col_w - 12.0 * s,
            34.0 * s,
            true,
        );
    }

    // Etat, compteur, pied de page.
    let st = Font::new(16.0 * s, FONT_BOLD);
    let up = Font::new(13.0 * s, FONT_BOLD);
    let ft = Font::new(11.5 * s, FONT_REGULAR);
    let y = v.caption_y + 60.0 * s;
    c.text(v.status, &st, v.status_color, 0.0, y, w, 24.0 * s, true);
    c.text(
        v.uptime,
        &up,
        v.uptime_color,
        0.0,
        y + 28.0 * s,
        w,
        20.0 * s,
        true,
    );
    c.text(
        v.footer,
        &ft,
        argb(255, 130, 138, 150),
        0.0,
        h - band - 26.0 * s,
        w,
        20.0 * s,
        true,
    );
}

/// Roue dentee (acces aux parametres).
pub fn gear(c: &Canvas, cx: f32, cy: f32, r: f32, hot: bool) {
    let col = if hot {
        argb(255, 255, 255, 255)
    } else {
        argb(255, 170, 178, 190)
    };
    let b = Brush::solid(col);
    for k in 0..8 {
        let a = k as f32 * 45.0;
        c.transform(cx, cy, a);
        c.fill_rect(&b, -r * 0.18, -r, r * 0.36, r * 0.4);
        c.reset_transform();
    }
    c.fill_circle(&b, cx, cy, r * 0.75);
    c.fill_circle(&Brush::solid(argb(255, 34, 37, 44)), cx, cy, r * 0.32);
}

/// Pastille orange « mises a jour en attente » : une fleche vers le bas
/// (telechargement), dessinee sans police.
/// Pastille du bouton bleu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Badge {
    #[default]
    None,
    /// Orange, fleche vers le bas : mises a jour Windows.
    Update,
    /// Bleu clair, fleche circulaire : redemarrage d'entretien conseille.
    Maintenance,
}

/// Pastille bleu clair a fleche circulaire : redemarrage d'entretien.
pub fn maintenance_badge(c: &Canvas, x: f32, y: f32, br: f32) {
    c.fill_circle(
        &Brush::solid(argb(90, 0, 0, 0)),
        x,
        y + br * 0.12,
        br * 1.06,
    );
    c.fill_circle(
        &Brush::radial(
            x - br,
            y - br,
            2.0 * br,
            2.0 * br,
            x - br * 0.3,
            y - br * 0.35,
            argb(255, 120, 200, 255),
            argb(255, 30, 140, 225),
        ),
        x,
        y,
        br,
    );
    c.draw_circle(&Pen::new(WHITE, (br * 0.16).max(1.0)), x, y, br);
    // Fleche circulaire : arc de 300 degres et pointe.
    let rr = br * 0.48;
    let pen = Pen::round(WHITE, (br * 0.2).max(1.2));
    c.draw_arc(&pen, x, y, rr, -60.0, 290.0);
    let a = (-60.0f32).to_radians();
    let (px, py) = (x + rr * a.cos(), y + rr * a.sin());
    c.fill_polygon(
        &Brush::solid(WHITE),
        &[
            (px + br * 0.30, py - br * 0.02),
            (px - br * 0.14, py - br * 0.30),
            (px - br * 0.06, py + br * 0.22),
        ],
    );
}

pub fn update_badge(c: &Canvas, x: f32, y: f32, br: f32) {
    c.fill_circle(
        &Brush::solid(argb(90, 0, 0, 0)),
        x,
        y + br * 0.12,
        br * 1.06,
    );
    c.fill_circle(
        &Brush::radial(
            x - br,
            y - br,
            2.0 * br,
            2.0 * br,
            x - br * 0.3,
            y - br * 0.35,
            argb(255, 255, 196, 80),
            argb(255, 230, 120, 10),
        ),
        x,
        y,
        br,
    );
    c.draw_circle(&Pen::new(WHITE, (br * 0.16).max(1.0)), x, y, br);
    let pen = Pen::round(WHITE, (br * 0.22).max(1.2));
    c.line(&pen, x, y - br * 0.5, x, y + br * 0.15);
    c.fill_polygon(
        &Brush::solid(WHITE),
        &[
            (x, y + br * 0.55),
            (x - br * 0.38, y + br * 0.08),
            (x + br * 0.38, y + br * 0.08),
        ],
    );
}

// ---------------------------------------------------------------------------
//  Petits drapeaux du choix de la langue
// ---------------------------------------------------------------------------

/// Drapeau francais : bleu, blanc, rouge.
pub fn flag_fr(c: &Canvas, x: f32, y: f32, w: f32, h: f32) {
    let b = w / 3.0;
    c.fill_rect(&Brush::solid(argb(255, 0, 85, 164)), x, y, b, h);
    c.fill_rect(&Brush::solid(argb(255, 255, 255, 255)), x + b, y, b, h);
    c.fill_rect(&Brush::solid(argb(255, 239, 65, 53)), x + 2.0 * b, y, w - 2.0 * b, h);
}

/// Drapeau du Royaume-Uni (Union Jack simplifie).
pub fn flag_uk(c: &Canvas, x: f32, y: f32, w: f32, h: f32) {
    let red = argb(255, 200, 16, 46);
    let white = argb(255, 255, 255, 255);
    c.clip_rect(x, y, w, h);
    c.fill_rect(&Brush::solid(argb(255, 1, 33, 105)), x, y, w, h);
    let t = h / 5.0;
    let diag = |pen: &Pen| {
        c.line(pen, x, y, x + w, y + h);
        c.line(pen, x + w, y, x, y + h);
    };
    diag(&Pen::new(white, t));
    diag(&Pen::new(red, t * 0.4));
    c.fill_rect(&Brush::solid(white), x + w / 2.0 - t * 0.85, y, t * 1.7, h);
    c.fill_rect(&Brush::solid(white), x, y + h / 2.0 - t * 0.85, w, t * 1.7);
    c.fill_rect(&Brush::solid(red), x + w / 2.0 - t * 0.5, y, t, h);
    c.fill_rect(&Brush::solid(red), x, y + h / 2.0 - t * 0.5, w, t);
    c.reset_clip();
}

/// Drapeau des Etats-Unis (simplifie : 13 bandes, canton etoile).
pub fn flag_us(c: &Canvas, x: f32, y: f32, w: f32, h: f32) {
    let red = Brush::solid(argb(255, 178, 34, 52));
    let white = Brush::solid(argb(255, 255, 255, 255));
    let sh = h / 13.0;
    for i in 0..13 {
        let b = if i % 2 == 0 { &red } else { &white };
        c.fill_rect(b, x, y + i as f32 * sh, w, sh + 0.5);
    }
    let (cw, ch) = (w * 0.42, sh * 7.0);
    c.fill_rect(&Brush::solid(argb(255, 60, 59, 110)), x, y, cw, ch);
    let r = (ch / 14.0).max(0.6);
    for row in 0..4 {
        for col in 0..5 {
            let cx = x + cw * (col as f32 + 0.5 + if row % 2 == 1 { 0.25 } else { 0.0 }) / 5.25;
            let cy = y + ch * (row as f32 + 0.5) / 4.0;
            c.fill_circle(&white, cx, cy, r);
        }
    }
}

/// Liseré fin autour d'un drapeau.
pub fn flag_frame(c: &Canvas, x: f32, y: f32, w: f32, h: f32, s: f32) {
    c.draw_path(
        &Pen::new(argb(110, 0, 0, 0), s.max(1.0)),
        Path::new().round_rect(x, y, w, h, 0.5),
    );
}
