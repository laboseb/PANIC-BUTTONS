//! L'application : etat, fenetre complete, overlay, zone de notification,
//! menus, minuteries.
//!
//! # Reentrance
//!
//! L'etat vit dans un `RefCell` local au fil d'execution. Plusieurs appels
//! Win32 (boites de message, menus, `SetWindowPos`, `UpdateLayeredWindow`,
//! creation et destruction de fenetres) envoient des messages de facon
//! synchrone et rappellent donc la procedure de fenetre pendant qu'on est
//! encore dedans. Pour qu'aucun emprunt ne soit jamais pris deux fois :
//!
//! * les gestionnaires ne font, sous emprunt, que des appels qui ne
//!   rappellent pas la procedure de fenetre, et renvoient la liste des
//!   « effets » ([`Fx`]) a executer ensuite, emprunt relache ;
//! * si un message arrive malgre tout pendant un emprunt, il part a
//!   `DefWindowProcW` au lieu de provoquer une erreur.

use panic_core::i18n::t;
use panic_core::tf;
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, ClientToScreen, EndPaint, InvalidateRect, ScreenToClient, UpdateWindow,
    PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    NMTTDISPINFOW, TOOLTIPS_CLASSW, TTDT_AUTOPOP, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_SETDELAYTIME,
    TTM_SETMAXTIPWIDTH, TTN_GETDISPINFOW, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, SetCapture, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT,
    VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use panic_core::arm::{self, ClickOutcome, Panel, Phase};
use panic_core::config::{self, Config, GreenAction, Guard, UiMode};
use panic_core::geom::{ButtonKind, Layout};
use panic_core::policy::{self, Locks};
use panic_core::updates::{self, Reminder};
use panic_core::uptime;

use super::draw::{self, ButtonView, WindowView};
use super::gdip::{argb, Canvas};
use super::util::{self, debug, log, wide, Icon};
use super::{actions, reg, sound};

// ---------------------------------------------------------------------------
//  Classes, messages, identifiants
// ---------------------------------------------------------------------------

pub const CLASS_MAIN: &str = "PanicButtonMainWnd";
pub const CLASS_OVERLAY: &str = "PanicButtonOverlayWnd";

const WM_TRAY: u32 = WM_APP + 1;
const TIMER_TICK: usize = 1;

const ID_QUIT: usize = 1;
const ID_SETTINGS: usize = 2;
const ID_LOCKPOS: usize = 3;
const ID_SWITCH: usize = 4;
const ID_RECENTER: usize = 5;
const ID_HELP: usize = 6;
const ID_UPDATES: usize = 7;
const ID_OPEN_WU: usize = 8;

const ID_G_LOCK: usize = 11;
const ID_G_TASKMGR: usize = 12;
const ID_G_SWITCH: usize = 13;
const ID_G_LOGOFF: usize = 14;
const ID_G_SERVICES: usize = 15;
const ID_G_SLEEP: usize = 16;
const ID_G_HIBERNATE: usize = 17;

/// Messages enregistres, communs a toutes les instances : une seconde
/// instance s'en sert pour reveiller la premiere.
pub struct Msgs {
    pub show: u32,
    pub settings: u32,
    pub reload: u32,
    pub taskbar: u32,
}

pub fn msgs() -> Msgs {
    let r = |s: &str| {
        let w = wide(s);
        unsafe { RegisterWindowMessageW(w.as_ptr()) }
    };
    Msgs {
        show: r("PanicButton.Show"),
        settings: r("PanicButton.Settings"),
        reload: r("PanicButton.Reload"),
        taskbar: r("TaskbarCreated"),
    }
}

// ---------------------------------------------------------------------------
//  Etat
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum View {
    Window,
    Overlay,
}

/// Un bouton place dans la zone client.
#[derive(Clone, Copy, Debug)]
struct Placed {
    kind: ButtonKind,
    cx: f32,
    cy: f32,
    r: f32,
    protected: bool,
}

struct Press {
    start: POINT,
    win: POINT,
    dragging: bool,
    slot: Option<usize>,
    frac: (f32, f32),
}

pub struct App {
    /// Reglages de l'utilisateur : defauts + HKCU (+ --config --run).
    pub user: Config,
    /// Configuration effective : reglages + strategies + ligne de commande.
    pub cfg: Config,
    pub locks: Locks,
    pub force_mode: Option<UiMode>,
    msgs: Msgs,

    view: View,
    hwnd: HWND,
    tip: HWND,
    tip_buf: Vec<u16>,
    scale: f32,
    placed: Vec<Placed>,
    panel: Panel,
    switching: bool,
    timer_ms: u32,
    uptime_text: String,

    // fenetre complete
    width: i32,
    height: i32,
    col_w: f32,
    titles_y: f32,
    caption_y: f32,
    gear: (f32, f32, f32),
    gear_hot: bool,
    focus: usize,
    kb_focus: bool,

    // overlay
    ox: i32,
    oy: i32,
    docked: bool,
    collapsed: bool,
    peek_until: u64,
    out_since: Option<u64>,
    /// Gardien de l'overlay : prochaine verification (position, visibilite,
    /// premier plan) et derniere remise au premier plan.
    guard_next: u64,
    /// Prochain releve des ressources Windows du processus (journal).
    resources_next: u64,
    guard_raised: u64,
    press: Option<Press>,
    tray: bool,

    sas_warned: bool,

    // mises a jour Windows en attente
    updates: Reminder,
    updates_checked: Option<u64>,
    updates_why: Vec<String>,
    /// Dernier releve de l'Agent Windows Update.
    wua_last: Option<super::wua::WuaReport>,
    /// Afficher le resultat du prochain releve (menu « Verifier »).
    wua_report: bool,
    /// Clic sur la pastille : releve frais, puis proposition (ou « a jour »).
    fresh_prompt: bool,
    /// Survol du lisere replie : depuis quand.
    hover_since: Option<u64>,
    /// Nombre de mises a jour disponibles, non installees.
    updates_available: usize,
    /// Ce que signale la derniere notification (clic sur la bulle).
    balloon_kind: Notice,
    /// Redemarrage d'entretien : seuil de fonctionnement atteint (memes
    /// regles de rappel que les mises a jour : `Stage::Restart` = actif).
    maint: Reminder,
    /// Windows Update vient d'etre ouvert : releves rapproches jusqu'a cette
    /// heure, pour enchainer sans attendre sur la proposition de redemarrer.
    wu_watch_until: u64,
}

/// Ce que signale la derniere notification (clic sur la bulle).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Notice {
    None,
    Install,
    Restart,
    Maintenance,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    /// Fenetres secondaires, gardees hors de l'etat pour la boucle de messages.
    pub static SETTINGS_HWND: Cell<HWND> = const { Cell::new(std::ptr::null_mut()) };
    pub static HELP_HWND: Cell<HWND> = const { Cell::new(std::ptr::null_mut()) };
}

/// Execute `f` sur l'etat, s'il est disponible et libre.
pub fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|c| match c.try_borrow_mut() {
        Ok(mut g) => g.as_mut().map(f),
        Err(_) => None,
    })
}

pub fn install(app: App) {
    APP.with(|c| *c.borrow_mut() = Some(app));
}

/// Effets a executer une fois l'emprunt relache.
pub enum Fx {
    Present,
    Fire(usize),
    Menu(i32, i32),
    Message(String, String, Icon),
    OpenSettings,
    OpenHelp,
    Quit,
    Rebuild,
    Move(i32, i32, i32, i32),
    /// Recree les info-bulles (la geometrie a change).
    ResetTips,
    /// Proposition de redemarrer pour appliquer les mises a jour.
    UpdatePrompt,
    /// Fenetre de proposition ouverte : nouveau releve, contenu a jour.
    PromptRefresh,
    /// Fenetre « Etat de Windows Update » (vue simplifiee ou expert).
    DiagOpen,
    /// Fenetre « Etat de Windows Update » ouverte : nouveau releve.
    DiagRefresh,
}

// ---------------------------------------------------------------------------
//  Construction
// ---------------------------------------------------------------------------

/// Construit la configuration effective a partir du registre.
pub fn load_config(user: &Config, force: Option<UiMode>) -> (Config, Locks) {
    let layers = reg::read_layers();
    let mut cfg = *user;
    let mut locks = Locks::new();
    for name in policy::apply_layer(&mut cfg, &mut locks, &layers.policy_user) {
        log(&format!("strategie HKCU : valeur inconnue {name}"));
    }
    for name in policy::apply_layer(&mut cfg, &mut locks, &layers.policy_machine) {
        log(&format!("strategie HKLM : valeur inconnue {name}"));
    }
    if let Some(m) = force {
        cfg.mode = m;
    }
    cfg.sanitize();
    reg::apply_language(cfg.lang);
    (cfg, locks)
}

/// Reglages de l'utilisateur : valeurs par defaut puis HKCU.
pub fn load_user() -> Config {
    let mut user = Config::default();
    let layers = reg::read_layers();
    for name in policy::apply_user(&mut user, &layers.user) {
        debug(&format!("reglage inconnu ignore : {name}"));
    }
    user
}

impl App {
    pub fn new(user: Config, force_mode: Option<UiMode>) -> App {
        let (cfg, locks) = load_config(&user, force_mode);
        App {
            user,
            cfg,
            locks,
            force_mode,
            msgs: msgs(),
            view: View::Window,
            hwnd: null_mut(),
            tip: null_mut(),
            tip_buf: vec![0],
            scale: 1.0,
            placed: Vec::new(),
            panel: Panel::new(0),
            switching: false,
            timer_ms: 0,
            uptime_text: String::new(),
            width: 0,
            height: 0,
            col_w: 0.0,
            titles_y: 0.0,
            caption_y: 0.0,
            gear: (0.0, 0.0, 0.0),
            gear_hot: false,
            focus: 0,
            kb_focus: false,
            ox: 0,
            oy: 0,
            docked: false,
            collapsed: false,
            peek_until: 0,
            out_since: None,
            guard_next: 0,
            resources_next: util::now_ms() + 60_000,
            guard_raised: 0,
            press: None,
            tray: false,
            sas_warned: false,
            updates: Reminder::new(),
            updates_checked: None,
            updates_why: Vec::new(),
            wua_last: None,
            wua_report: false,
            fresh_prompt: false,
            hover_since: None,
            updates_available: 0,
            balloon_kind: Notice::None,
            maint: Reminder::new(),
            wu_watch_until: 0,
        }
    }

    pub fn main_hwnd(&self) -> HWND {
        self.hwnd
    }

    fn wanted_view(&self) -> View {
        match self.cfg.mode {
            UiMode::Overlay => View::Overlay,
            // Le mode direct n'a pas d'interface : s'il y en a une malgre tout
            // (Maj au lancement, --settings), c'est la fenetre complete.
            UiMode::Window | UiMode::Direct => View::Window,
        }
    }

    fn uptime_line(&mut self) -> bool {
        let t = uptime::format(util::uptime_secs());
        if t != self.uptime_text {
            self.uptime_text = t;
            true
        } else {
            false
        }
    }

    fn rearm_ms(&self, kind: ButtonKind) -> u64 {
        arm::rearm_delay(kind, self.cfg.sound, self.cfg.voice)
    }

    // -- geometrie --------------------------------------------------------

    fn layout_window(&mut self, scale: f32, max_w: i32) {
        let n = self.cfg.visible_buttons().max(1) as f32;
        let mut s = scale;
        loop {
            // En fenetre complete, les boutons sont 40 % plus grands qu'en
            // overlay : la meme echelle de tailles, decalee d'un cran.
            // Les tailles reduites (25 a 75 %) visent l'overlay des portables :
            // en fenetre complete, le bouton garde une taille lisible.
            let r = (self.cfg.size.plate_radius() * 1.4).max(35.0) * s;
            let col_w = (2.3 * r).max(270.0 * s);
            let w = n * col_w + 32.0 * s;
            if w <= max_w as f32 * 0.96 || s < 0.5 {
                self.scale = s;
                let band = 9.0 * s;
                self.titles_y = band + 70.0 * s;
                let cy = self.titles_y + 24.0 * s + 1.1 * r;
                self.caption_y = cy + 1.12 * r + 16.0 * s;
                self.col_w = col_w;
                self.width = w.ceil() as i32;
                self.height =
                    (self.caption_y + 60.0 * s + 56.0 * s + 34.0 * s + band).ceil() as i32;
                self.gear = (w - 30.0 * s, band + 28.0 * s, 12.0 * s);
                let layout = Layout::build(&self.cfg, 1.0);
                self.placed = layout
                    .slots
                    .iter()
                    .map(|sl| Placed {
                        kind: sl.kind,
                        cx: 16.0 * s + col_w * (sl.index as f32 + 0.5),
                        cy,
                        r,
                        protected: sl.protected,
                    })
                    .collect();
                break;
            }
            s *= 0.9;
        }
    }

    fn layout_overlay(&mut self, scale: f32) {
        self.scale = scale;
        let l = Layout::build(&self.cfg, scale);
        self.width = l.width.ceil() as i32;
        self.height = l.height.ceil() as i32;
        let r = l.geo.plate_radius;
        self.placed = l
            .slots
            .iter()
            .map(|sl| Placed {
                kind: sl.kind,
                cx: sl.cx,
                cy: sl.cy,
                r,
                protected: sl.protected,
            })
            .collect();
    }

    fn strip_h(&self) -> i32 {
        (6.0 * self.scale).round().max(4.0) as i32
    }

    fn slot_at(&self, x: f32, y: f32) -> Option<usize> {
        self.placed.iter().position(|p| {
            let dx = x - p.cx;
            let dy = y - p.cy;
            dx * dx + dy * dy <= p.r * p.r
        })
    }

    /// Le point est-il sur la pastille orange du bouton bleu ? Un clic dessus
    /// ouvre la proposition (installer ou redemarrer) au lieu d'agir.
    fn over_badge(&self, x: f32, y: f32) -> bool {
        if self.badge_kind() == draw::Badge::None {
            return false;
        }
        self.placed.iter().any(|p| {
            if p.kind != ButtonKind::Reboot {
                return false;
            }
            // Meme geometrie que draw::button, un peu elargie pour le doigt.
            let br = (p.r * 0.28).max(6.0) * 1.25;
            let dx = x - (p.cx + p.r * 0.7);
            let dy = y - (p.cy - p.r * 0.7);
            dx * dx + dy * dy <= br * br
        })
    }

    /// Pastille du bouton bleu : les mises a jour passent avant l'entretien.
    fn badge_kind(&self) -> draw::Badge {
        if self.updates.badge(self.cfg.updates) {
            draw::Badge::Update
        } else if self.maint.restart_required() {
            draw::Badge::Maintenance
        } else {
            draw::Badge::None
        }
    }

    /// Clic sur la pastille : mises a jour (avec releve frais) ou entretien.
    fn badge_clicked(&mut self) -> Vec<Fx> {
        // La fenetre s'ouvre tout de suite avec le dernier releve ; un releve
        // frais part en arriere-plan et la met a jour en direct (pied :
        // « Vérification… », puis liste et etape actualisees).
        if self.badge_kind() == draw::Badge::Update {
            let now = util::now_ms();
            super::wua::start();
            self.updates_checked = Some(now);
        }
        vec![Fx::UpdatePrompt]
    }

    /// Redemarrage d'entretien : etat a jour selon le temps de fonctionnement.
    /// Masque tant qu'une etape de mise a jour est affichee. Renvoie `true`
    /// si l'etat a change.
    fn evaluate_maintenance(&mut self, now: u64) -> bool {
        let due = uptime::maintenance_due(util::uptime_secs(), self.cfg.restart_after)
            && !self.updates.badge(self.cfg.updates);
        let stage = if due {
            updates::Stage::Restart
        } else {
            updates::Stage::None
        };
        let changed = self.maint.observe(stage, now);
        if changed {
            log(if due {
                "entretien : seuil de fonctionnement atteint, redemarrage conseille"
            } else {
                "entretien : plus rien a signaler"
            });
            self.update_tray_tip();
        }
        if self.maint.announce(panic_core::config::UpdateMode::Prompt) {
            self.balloon_kind = Notice::Maintenance;
            self.balloon(
                t("Redémarrage d'entretien conseillé", "Maintenance restart recommended"),
                &tf!(
                    "Votre PC fonctionne depuis {} sans redémarrage. Cliquez ici pour en savoir plus.",
                    "Your PC has been running for {} without a restart. Click here to learn more.",
                    uptime::format_short(util::uptime_secs())
                ),
            );
        }
        changed
    }

    fn frac(&self, i: usize, x: f32, y: f32) -> (f32, f32) {
        let p = self.placed[i];
        (
            ((x - p.cx + p.r) / (2.0 * p.r)).clamp(0.0, 1.0),
            ((y - p.cy + p.r) / (2.0 * p.r)).clamp(0.0, 1.0),
        )
    }

    fn over_gear(&self, x: f32, y: f32) -> bool {
        self.view == View::Window && {
            let (gx, gy, gr) = self.gear;
            let d = gr * 1.6;
            (x - gx).abs() <= d && (y - gy).abs() <= d
        }
    }

    // -- position de l'overlay ---------------------------------------------

    /// Centre du haut de l'ecran principal.
    fn home_position(&self) -> (i32, i32) {
        let (_, work) = util::monitor_rects(util::primary_monitor());
        let x = (work.left + work.right) / 2 - self.width / 2;
        let y = if self.cfg.dock {
            work.top
        } else {
            work.top + (24.0 * self.scale) as i32
        };
        (x, y)
    }

    fn top_of_work_area(&self, x: i32, y: i32) -> i32 {
        let (_, work) = util::monitor_rects(util::monitor_at(x + self.width / 2, y.max(-30000)));
        work.top
    }

    fn update_dock_state(&mut self) {
        let top = self.top_of_work_area(self.ox, self.oy);
        let threshold = (12.0 * self.scale) as i32;
        self.docked = self.cfg.dock && self.oy <= top + threshold;
        if self.docked {
            self.oy = top;
        }
    }

    fn save_position(&mut self) {
        self.user.x = self.ox;
        self.user.y = self.oy;
        self.cfg.x = self.ox;
        self.cfg.y = self.oy;
        reg::write_dwords(
            reg::HKCU,
            config::REG_USER_KEY,
            &[("OverlayX", self.ox), ("OverlayY", self.oy)],
        );
    }

    /// Dimensions courantes de la fenetre overlay (repliee ou non).
    fn overlay_size(&self) -> (i32, i32) {
        if self.collapsed {
            (self.width, self.strip_h())
        } else {
            (self.width, self.height)
        }
    }

    // -- rendu --------------------------------------------------------------

    fn views(&self, now: u64, ring: bool) -> Vec<ButtonView> {
        self.placed
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let st = self.panel.slots[i];
                ButtonView {
                    kind: p.kind,
                    cx: p.cx,
                    cy: p.cy,
                    r: p.r,
                    guard: self.cfg.guard,
                    protected: p.protected,
                    phase: st.phase,
                    open: self.panel.openness(i, now),
                    remaining: self.panel.remaining(i, now),
                    since_armed: self.panel.since_armed(i, now),
                    hit: st.hit,
                    green: self.cfg.green,
                    ring,
                    focused: !ring && self.kb_focus && self.view == View::Window && i == self.focus,
                    badge: if p.kind == ButtonKind::Reboot {
                        self.badge_kind()
                    } else {
                        draw::Badge::None
                    },
                }
            })
            .collect()
    }

    fn status(&self) -> (String, u32) {
        let red = argb(255, 255, 90, 80);
        if let Some(i) = self
            .panel
            .slots
            .iter()
            .position(|s| s.phase == Phase::Firing)
        {
            return (draw::firing_text(self.placed[i].kind).to_string(), red);
        }
        if self.panel.armed().is_some() {
            return (t("ARMÉ  —  appuyez sur le champignon", "ARMED  —  press the mushroom button").into(), red);
        }
        if self.updates.badge(self.cfg.updates) {
            let orange = argb(255, 255, 170, 40);
            return match self.updates.stage() {
                updates::Stage::Restart => (
                    t("ÉTAPE 2/2 : REDÉMARREZ  —  cliquez sur la pastille orange", "STEP 2/2: RESTART  —  click the orange badge").into(),
                    orange,
                ),
                _ => (
                    t("ÉTAPE 1/2 : MISES À JOUR À INSTALLER  —  cliquez sur la pastille orange", "STEP 1/2: UPDATES TO INSTALL  —  click the orange badge")
                        .into(),
                    orange,
                ),
            };
        }
        if self.badge_kind() == draw::Badge::Maintenance {
            return (
                tf!(
                    "ENTRETIEN : PC allumé depuis {}  —  cliquez sur la pastille bleue",
                    "MAINTENANCE: PC running for {}  —  click the blue badge",
                    uptime::format_short(util::uptime_secs())
                ),
                argb(255, 127, 196, 255),
            );
        }
        if !self.placed.iter().any(|p| p.protected) {
            return (t("ARMÉ  —  un clic suffit", "ARMED  —  one click is enough").into(), argb(255, 255, 170, 60));
        }
        let t = if self.cfg.guard == Guard::Glass {
            t("VERROUILLÉ  —  brisez la glace", "LOCKED  —  break the glass")
        } else {
            t("VERROUILLÉ  —  cliquez sur un capot", "LOCKED  —  click a cover")
        };
        (t.into(), argb(255, 120, 210, 140))
    }

    fn paint_window(&mut self, hdc: windows_sys::Win32::Graphics::Gdi::HDC) {
        let now = util::now_ms();
        let Some(mut c) = Canvas::new(self.width, self.height, false) else {
            return;
        };
        let views = self.views(now, false);
        let (status, status_color) = self.status();
        let secs = util::uptime_secs();
        let up = tf!("PC redémarré depuis : {}", "PC restarted: {} ago", uptime::format(secs));
        let footer = if self.cfg.protect {
            t("Quitter protégé (voir Paramètres)   ·   roue dentée : paramètres", "Exit protected (see Settings)   ·   gear: settings")
        } else {
            t("Échap : quitter   ·   roue dentée : paramètres", "Esc: exit   ·   gear: settings")
        };
        draw::window(
            &c,
            &WindowView {
                width: self.width as f32,
                height: self.height as f32,
                scale: self.scale,
                buttons: &views,
                titles_y: self.titles_y,
                caption_y: self.caption_y,
                col_w: self.col_w,
                status: &status,
                status_color,
                uptime: &up,
                uptime_color: draw::level_color(uptime::level_for(secs, self.cfg.restart_after)),
                footer,
                gear: self.gear,
                gear_hot: self.gear_hot,
            },
        );
        c.flush();
        unsafe { BitBlt(hdc, 0, 0, self.width, self.height, c.dc, 0, 0, SRCCOPY) };
    }

    /// Image de l'overlay, prete pour `UpdateLayeredWindow`.
    /// Apparence du lisere replie, selon les reglages.
    fn strip_style(&self) -> draw::StripStyle {
        draw::StripStyle {
            color: self.cfg.strip_color,
            color2: self.cfg.strip_color2,
            anim: self.cfg.strip_anim,
            t: util::now_ms(),
        }
    }

    /// Le lisere replie est-il anime en ce moment ?
    fn strip_animated(&self) -> bool {
        self.view == View::Overlay
            && self.collapsed
            && self.cfg.strip_anim != panic_core::config::StripAnim::Off
    }

    fn render_overlay(&self) -> Option<Canvas> {
        let (w, h) = self.overlay_size();
        let mut c = Canvas::new(w, h, true)?;
        if self.collapsed {
            draw::strip(&c, w as f32, h as f32, self.scale, &self.strip_style());
        } else {
            for v in self.views(util::now_ms(), true) {
                draw::button(&c, &v);
            }
        }
        c.flush();
        Some(c)
    }

    fn redraw(&mut self) -> Vec<Fx> {
        match self.view {
            View::Window => {
                unsafe { InvalidateRect(self.hwnd, null(), 0) };
                vec![]
            }
            View::Overlay => vec![Fx::Present],
        }
    }

    // -- minuterie ------------------------------------------------------------

    fn schedule(&mut self) {
        let fast = self.panel.animating() || self.press.is_some();
        let ms = if fast {
            16
        } else if self.hover_since.is_some() {
            30
        } else if self.strip_animated() {
            // Lisere anime : 25 images par seconde.
            40
        } else if self.view == View::Overlay && self.docked && !self.collapsed {
            100
        } else {
            1000
        };
        if ms != self.timer_ms && !self.hwnd.is_null() {
            unsafe { SetTimer(self.hwnd, TIMER_TICK, ms, None) };
            self.timer_ms = ms;
        }
    }

    fn on_tick(&mut self) -> Vec<Fx> {
        let now = util::now_ms();
        let was_animating = self.panel.animating();
        let changed = self.panel.tick(now);
        let mut fx = Vec::new();
        let mut dirty = changed || was_animating;
        // Lisere anime : une image a chaque tic.
        dirty |= self.strip_animated();

        if self.uptime_line() {
            dirty = true;
            self.update_tray_tip();
        }

        // Survol du lisere replie : les boutons sortent apres le delai.
        if let Some(since) = self.hover_since {
            let mut pt = POINT { x: 0, y: 0 };
            unsafe { GetCursorPos(&mut pt) };
            let over = self.collapsed
                && pt.x >= self.ox
                && pt.x < self.ox + self.width
                && pt.y >= self.oy - 2
                && pt.y < self.oy + self.strip_h() + 2;
            if !over {
                self.hover_since = None;
            } else if now.saturating_sub(since) >= self.cfg.dock_delay.max(0) as u64 {
                fx.extend(self.expand());
            }
        }

        // Releve de l'Agent Windows Update termine ?
        if let Some(r) = super::wua::take() {
            for e in &r.errors {
                log(&format!("Agent Windows Update : {e}"));
            }
            self.wua_last = Some(r);
            dirty |= self.evaluate_updates(now);
            dirty |= self.evaluate_maintenance(now);
            if super::updwin::is_open() {
                fx.push(Fx::PromptRefresh);
            }
            if std::mem::take(&mut self.fresh_prompt) {
                if self.badge_kind() == draw::Badge::Maintenance {
                    fx.push(Fx::UpdatePrompt);
                } else if self.updates.stage() == updates::Stage::None {
                    fx.push(Fx::Message(
                        t("PANIC — Mises à jour Windows", "PANIC — Windows Update").into(),
                        t("Votre PC est à jour : plus rien à installer ni à redémarrer.", "Your PC is up to date: nothing left to install or restart.").into(),
                        Icon::Info,
                    ));
                } else {
                    fx.push(Fx::UpdatePrompt);
                }
            }
            // Fenetre « Etat de Windows Update » ouverte : mise a jour en direct.
            self.wua_report = false;
            if super::diagwin::is_open() {
                fx.push(Fx::DiagRefresh);
            }
        }

        // Mises a jour Windows en attente : releve periodique.
        if self
            .updates_checked
            .is_none_or(|t| now.saturating_sub(t) >= self.check_interval(now))
        {
            dirty |= self.check_updates(now);
        }
        let busy = self.panel.animating() || self.press.is_some();
        if self.updates.due(now, self.cfg.updates, busy) {
            // Report immediat : la boite est modale et la minuterie continue
            // de tourner pendant qu'elle est affichee.
            self.updates.snooze(now, updates::SNOOZE_SHORT_MS);
            fx.push(Fx::UpdatePrompt);
        }

        // Redemarrage d'entretien.
        dirty |= self.evaluate_maintenance(now);
        if self
            .maint
            .due(now, panic_core::config::UpdateMode::Prompt, busy)
        {
            self.maint.snooze(now, updates::SNOOZE_SHORT_MS);
            fx.push(Fx::UpdatePrompt);
        }

        // Ressources Windows du processus : une minute apres le demarrage,
        // puis tous les quarts d'heure. Une fuite (objets GDI, poignees)
        // se verrait ici bien avant de gener le poste.
        if now >= self.resources_next {
            self.resources_next = now + resources_interval();
            log_resources();
        }

        // Gardien de l'overlay (toutes les deux secondes).
        if self.view == View::Overlay && now >= self.guard_next {
            self.guard_next = now + 2000;
            fx.extend(self.watchdog(now));
        }

        // Repli automatique du liseré.
        if self.view == View::Overlay && self.docked && !self.collapsed {
            let busy = self.panel.animating() || self.press.is_some() || now < self.peek_until;
            let mut pt = POINT { x: 0, y: 0 };
            unsafe { GetCursorPos(&mut pt) };
            let m = (8.0 * self.scale) as i32;
            let inside = pt.x >= self.ox - m
                && pt.x < self.ox + self.width + m
                && pt.y >= self.oy - m
                && pt.y < self.oy + self.height + m;
            if busy || inside {
                self.out_since = None;
            } else {
                let since = *self.out_since.get_or_insert(now);
                if now - since >= 1000 {
                    self.collapsed = true;
                    self.out_since = None;
                    let (w, h) = self.overlay_size();
                    fx.push(Fx::Move(self.ox, self.oy, w, h));
                    dirty = true;
                }
            }
        }

        if dirty {
            fx.extend(self.redraw());
        }
        self.schedule();
        fx
    }

    /// Gardien de l'overlay. Windows peut deplacer, masquer ou faire passer
    /// sous d'autres fenetres « toujours au premier plan » la fenetre des
    /// boutons : mise en veille de l'ecran, ecran debranche ou rebranche,
    /// bureau a distance, changement de resolution ou de mise a l'echelle,
    /// redemarrage de l'Explorateur, autre application qui se met au premier
    /// plan... Le liseré replie, haut de quelques pixels, semblait alors avoir
    /// disparu : aucun survol ne lui parvenait plus. On verifie et on corrige,
    /// en le notant au journal (--log).
    fn watchdog(&mut self, now: u64) -> Vec<Fx> {
        use windows_sys::Win32::System::Threading::GetCurrentProcessId;
        use windows_sys::Win32::UI::Shell::{
            SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE,
            QUNS_RUNNING_D3D_FULL_SCREEN,
        };
        if self.hwnd.is_null() || self.press.is_some() || self.panel.animating() {
            return vec![];
        }
        let hwnd = self.hwnd;
        let mut fx = Vec::new();
        unsafe {
            // 1. Position : la notre doit etre sur un ecran branche.
            if !util::point_on_a_monitor(self.ox + self.width / 2, self.oy + self.height / 2)
                && !util::point_on_a_monitor(self.ox + self.width / 2, self.oy)
            {
                log("gardien : position hors ecran, boutons replaces au centre");
                return self.recenter();
            }
            // 2. Visible ?
            if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                log("gardien : fenetre des boutons masquee par Windows, reaffichee");
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                fx.push(Fx::Present);
            }
            // 3. A sa place ? (Windows deplace les fenetres quand un ecran
            //    s'eteint ou se rebranche.)
            let (w, h) = self.overlay_size();
            let mut rc: RECT = std::mem::zeroed();
            GetWindowRect(hwnd, &mut rc);
            if rc.left != self.ox
                || rc.top != self.oy
                || rc.right - rc.left != w
                || rc.bottom - rc.top != h
            {
                log(&format!(
                    "gardien : fenetre deplacee par Windows ({}, {}, {}x{}) — remise en ({}, {}, {}x{})",
                    rc.left,
                    rc.top,
                    rc.right - rc.left,
                    rc.bottom - rc.top,
                    self.ox,
                    self.oy,
                    w,
                    h
                ));
                fx.push(Fx::Move(self.ox, self.oy, w, h));
            }
            // 4. Toujours au premier plan ?
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let mut raise = ex & WS_EX_TOPMOST == 0;
            if raise {
                log("gardien : attribut « premier plan » perdu, retabli");
            } else {
                // Recouverte par une autre fenetre « toujours au premier
                // plan » ? On regarde qui est sous le centre du liseré ou des
                // boutons. On ne dispute pas la place a une application en
                // plein ecran (video, presentation, jeu).
                // Un point opaque : le centre du liseré, ou celui d'un bouton
                // (les pixels transparents laissent passer la souris).
                let pt = match (self.collapsed, self.placed.first()) {
                    (false, Some(p)) => POINT {
                        x: self.ox + p.cx as i32,
                        y: self.oy + p.cy as i32,
                    },
                    _ => POINT {
                        x: self.ox + w / 2,
                        y: self.oy + h / 2,
                    },
                };
                let top = WindowFromPoint(pt);
                let root = if top.is_null() {
                    top
                } else {
                    GetAncestor(top, GA_ROOT)
                };
                let mut pid = 0u32;
                if !root.is_null() {
                    GetWindowThreadProcessId(root, &mut pid);
                }
                let ours = root == hwnd || pid == GetCurrentProcessId();
                let mut state = 0;
                SHQueryUserNotificationState(&mut state);
                let fullscreen = matches!(
                    state,
                    QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE
                );
                if !root.is_null() && !ours && !fullscreen && now >= self.guard_raised + 10_000 {
                    log(
                        "gardien : boutons recouverts par une autre fenetre, remis au premier plan",
                    );
                    raise = true;
                }
            }
            if raise {
                self.guard_raised = now;
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
        }
        if !fx.is_empty() && !fx.iter().any(|f| matches!(f, Fx::Present)) {
            fx.push(Fx::Present);
        }
        fx
    }

    fn expand(&mut self) -> Vec<Fx> {
        if !self.collapsed {
            return vec![];
        }
        self.collapsed = false;
        self.out_since = None;
        self.hover_since = None;
        self.schedule();
        vec![
            Fx::Move(self.ox, self.oy, self.width, self.height),
            Fx::Present,
        ]
    }

    // -- clics -----------------------------------------------------------------

    fn click_slot(&mut self, i: usize, frac: (f32, f32)) -> Vec<Fx> {
        let now = util::now_ms();
        let p = self.placed[i];
        let rearm = self.rearm_ms(p.kind);
        let out = self.panel.click(i, p.protected, rearm, now, frac);
        debug(&format!("clic bouton {:?} : {:?}", p.kind, out));
        let mut fx = Vec::new();
        match out {
            ClickOutcome::Armed { voice } => {
                if voice && self.cfg.sound && p.kind.has_voice() {
                    sound::play(p.kind, self.cfg.voice);
                } else {
                    sound::stop();
                }
                self.focus = i;
                fx.extend(self.redraw());
            }
            ClickOutcome::Fire => fx.push(Fx::Fire(i)),
            ClickOutcome::Ignored => {}
        }
        self.schedule();
        fx
    }

    fn on_lbutton_down(&mut self, x: i32, y: i32) -> Vec<Fx> {
        let (fx_, fy_) = (x as f32, y as f32);
        match self.view {
            View::Window => {
                if self.over_gear(fx_, fy_) {
                    return vec![Fx::OpenSettings];
                }
                if self.over_badge(fx_, fy_) {
                    return self.badge_clicked();
                }
                match self.slot_at(fx_, fy_) {
                    Some(i) => {
                        let f = self.frac(i, fx_, fy_);
                        self.click_slot(i, f)
                    }
                    None => vec![],
                }
            }
            View::Overlay => {
                if self.collapsed {
                    return self.expand();
                }
                if self.over_badge(fx_, fy_) {
                    return self.badge_clicked();
                }
                let mut pt = POINT { x: 0, y: 0 };
                unsafe { GetCursorPos(&mut pt) };
                let slot = self.slot_at(fx_, fy_);
                let frac = slot.map(|i| self.frac(i, fx_, fy_)).unwrap_or((0.5, 0.5));
                self.press = Some(Press {
                    start: pt,
                    win: POINT {
                        x: self.ox,
                        y: self.oy,
                    },
                    dragging: false,
                    slot,
                    frac,
                });
                unsafe { SetCapture(self.hwnd) };
                self.schedule();
                vec![]
            }
        }
    }

    fn on_mouse_move(&mut self, x: i32, y: i32) -> Vec<Fx> {
        match self.view {
            View::Window => {
                let hot = self.over_gear(x as f32, y as f32);
                if hot != self.gear_hot {
                    self.gear_hot = hot;
                    return self.redraw();
                }
                vec![]
            }
            View::Overlay => {
                if self.collapsed {
                    // Le lisere ne deplie les boutons qu'apres un survol
                    // prolonge (`dockdelay`) : un passage de la souris en haut
                    // de l'ecran ne les fait pas surgir.
                    if self.cfg.dock_delay <= 0 {
                        return self.expand();
                    }
                    if self.hover_since.is_none() {
                        self.hover_since = Some(util::now_ms());
                        self.schedule();
                    }
                    return vec![];
                }
                let lock = self.cfg.lock;
                let threshold = (5.0 * self.scale).max(3.0) as i32;
                let Some(p) = self.press.as_mut() else {
                    return vec![];
                };
                let mut pt = POINT { x: 0, y: 0 };
                unsafe { GetCursorPos(&mut pt) };
                let (dx, dy) = (pt.x - p.start.x, pt.y - p.start.y);
                if !p.dragging && !lock && (dx.abs() > threshold || dy.abs() > threshold) {
                    p.dragging = true;
                }
                if p.dragging {
                    let (nx, ny) = (p.win.x + dx, p.win.y + dy);
                    self.ox = nx;
                    self.oy = ny;
                    self.docked = false;
                    return vec![Fx::Move(nx, ny, self.width, self.height)];
                }
                vec![]
            }
        }
    }

    fn on_lbutton_up(&mut self, x: i32, y: i32) -> Vec<Fx> {
        if self.view != View::Overlay {
            return vec![];
        }
        let Some(p) = self.press.take() else {
            return vec![];
        };
        unsafe { ReleaseCapture() };
        let mut fx = Vec::new();
        if p.dragging {
            // Fin du deplacement : ancrage eventuel, puis memorisation.
            self.update_dock_state();
            if self.docked {
                self.peek_until = util::now_ms() + 600;
            }
            self.save_position();
            fx.push(Fx::Move(self.ox, self.oy, self.width, self.height));
            if let Some(f) = self.check_dpi() {
                fx.extend(f);
            }
        } else if let Some(i) = p.slot {
            if self.slot_at(x as f32, y as f32) == Some(i) {
                fx.extend(self.click_slot(i, p.frac));
            }
        }
        self.schedule();
        fx
    }

    /// Le deplacement a pu amener l'overlay sur un ecran d'une autre
    /// definition : on recalcule alors l'echelle.
    fn check_dpi(&mut self) -> Option<Vec<Fx>> {
        let mon = util::monitor_at(self.ox + self.width / 2, self.oy + self.height / 2);
        let s = util::monitor_scale(mon);
        if (s - self.scale).abs() < 0.01 {
            return None;
        }
        let cx = self.ox + self.width / 2;
        self.layout_overlay(s);
        self.ox = cx - self.width / 2;
        self.update_dock_state();
        self.save_position();
        Some(vec![
            Fx::Move(self.ox, self.oy, self.width, self.height),
            Fx::Present,
            Fx::ResetTips,
        ])
    }

    fn on_key(&mut self, vk: u16) -> Vec<Fx> {
        if self.view != View::Window || self.placed.is_empty() {
            return vec![];
        }
        let n = self.placed.len();
        if matches!(
            vk,
            VK_LEFT | VK_UP | VK_RIGHT | VK_DOWN | VK_TAB | VK_SPACE | VK_RETURN
        ) {
            self.kb_focus = true;
        }
        match vk {
            VK_ESCAPE => {
                if self.cfg.protect {
                    vec![]
                } else {
                    vec![Fx::Quit]
                }
            }
            VK_LEFT | VK_UP => {
                self.focus = (self.focus + n - 1) % n;
                self.redraw()
            }
            VK_RIGHT | VK_DOWN | VK_TAB => {
                self.focus = (self.focus + 1) % n;
                self.redraw()
            }
            VK_SPACE | VK_RETURN => {
                let i = self.focus.min(n - 1);
                self.click_slot(i, (0.5, 0.5))
            }
            _ => vec![],
        }
    }

    // -- zone de notification ----------------------------------------------

    fn tray_data(&self) -> NOTIFYICONDATAW {
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd;
        nid.uID = 1;
        nid
    }

    fn tray_tip_text(&self) -> String {
        let mut s = tf!(
            "PANIC — PC redémarré depuis : {}",
            "PANIC — PC restarted: {} ago",
            uptime::format(util::uptime_secs())
        );
        if self.updates.badge(self.cfg.updates) {
            s.push_str(match self.updates.stage() {
                updates::Stage::Restart => t("\nMises à jour installées : redémarrez (bouton bleu)", "\nUpdates installed: restart (blue button)"),
                _ => t("\nMises à jour à installer : ouvrez Windows Update", "\nUpdates to install: open Windows Update"),
            });
        } else if self.maint.restart_required() {
            s.push_str(t("\nRedémarrage d'entretien conseillé (bouton bleu)", "\nMaintenance restart recommended (blue button)"));
        }
        s
    }

    /// Intervalle entre deux releves : rapproche juste apres l'ouverture de
    /// Windows Update, pour voir arriver le « redemarrage requis ».
    fn check_interval(&self, now: u64) -> u64 {
        // Tant que la pastille est affichee, on verifie souvent (recherche
        // locale, sans reseau) : elle s'efface des que Windows a fini.
        if now < self.wu_watch_until || self.updates.stage() != updates::Stage::None {
            updates::WATCH_EVERY_MS
        } else {
            updates::CHECK_EVERY_MS
        }
    }

    /// Windows Update vient d'etre ouvert par PANIC.
    pub fn watch_windows_update(&mut self) {
        let now = util::now_ms();
        self.wu_watch_until = now + updates::WATCH_FOR_MS;
        // Le rappel « a installer » attend : l'utilisateur est en train de le faire.
        if self.updates.stage() == updates::Stage::Install {
            self.updates.snooze(now, updates::SNOOZE_SHORT_MS);
        }
    }

    /// Releve le registre. Renvoie `true` si l'etat a change.
    /// Releve : registre tout de suite, Agent Windows Update en arriere-plan
    /// (son resultat arrive par `on_tick`). Renvoie `true` si l'etat a change.
    pub fn check_updates(&mut self, now: u64) -> bool {
        self.updates_checked = Some(now);
        if self.cfg.updates != panic_core::config::UpdateMode::Off {
            super::wua::start();
        }
        self.evaluate_updates(now)
    }

    /// Combine les signaux du registre et le dernier releve de l'Agent.
    fn evaluate_updates(&mut self, now: u64) -> bool {
        let mut why: Vec<String> = reg::pending_updates()
            .iter()
            .map(|s| s.to_string())
            .collect();
        // Seuls comptent ici les signaux qu'un redemarrage resout : mises a
        // jour deja installees qui attendent le redemarrage pour se finaliser.
        if let Some(r) = &self.wua_last {
            if r.reboot_required {
                why.push(t("Windows Update : redémarrage requis", "Windows Update: restart required").into());
            }
        }
        // Mises a jour seulement « disponibles » : un redemarrage ne les
        // installe pas. Etape 1 : les installer depuis Windows Update.
        // Un releve bloque depuis longtemps (service Windows Update occupe)
        // ne fait plus foi : on n'affiche pas d'apres un etat perime.
        let stale = super::wua::stuck(now, updates::CHECK_EVERY_MS);
        let available = if stale {
            0
        } else {
            self.wua_last.as_ref().map_or(0, |r| r.required())
        };
        let available_changed = available != self.updates_available;
        self.updates_available = available;
        let stage = updates::Stage::from(!why.is_empty(), available);
        let changed = self.updates.observe(stage, now);
        if changed {
            log(&match stage {
                updates::Stage::None => "mises a jour : plus rien en attente".to_string(),
                updates::Stage::Install => {
                    format!("mises a jour : {available} disponible(s), a installer")
                }
                updates::Stage::Restart => format!(
                    "mises a jour en attente de redemarrage : {}",
                    why.join(", ")
                ),
            });
        }
        if changed || available_changed {
            self.update_tray_tip();
        }
        self.updates_why = why;
        if self.updates.announce(self.cfg.updates) {
            self.balloon_kind = if stage == updates::Stage::Restart {
                Notice::Restart
            } else {
                Notice::Install
            };
            match stage {
                updates::Stage::Restart => self.balloon(
                    t("Étape 2/2 : redémarrez le PC", "Step 2/2: restart the PC"),
                    t("Les mises à jour sont installées. Cliquez ici, ou redémarrez avec le \
                     bouton bleu, pour les finaliser.", "The updates are installed. Click here, or restart with the \
                     blue button, to finish them."),
                ),
                _ => self.balloon(
                    t("Étape 1/2 : mises à jour Windows à installer", "Step 1/2: Windows updates to install"),
                    t("Cliquez ici pour ouvrir Windows Update, puis sur « Télécharger et \
                     installer ».", "Click here to open Windows Update, then on \"Download & \
                     install\"."),
                ),
            }
        }
        changed
    }

    /// Diagnostic detaille (menu « Verifier les mises a jour Windows »).
    fn updates_diagnosis(&self) -> String {
        let yes = |b: bool| if b { t("OUI", "YES") } else { t("non", "no") };
        let mut out = format!(
            "{}\n\n",
            match self.updates.stage() {
                updates::Stage::None if self.maint.restart_required() => tf!(
                    "À faire : redémarrage d'entretien conseillé (PC allumé depuis {}).",
                    "To do: maintenance restart recommended (PC running for {}).",
                    uptime::format_short(util::uptime_secs())
                ),
                updates::Stage::None => t("À faire : rien, le PC est à jour.", "To do: nothing, the PC is up to date.").to_string(),
                updates::Stage::Install => tf!(
                    "À faire — étape 1 sur 2 : installer {} mise(s) à jour depuis Windows Update \
                     (menu « Ouvrir Windows Update »).",
                    "To do — step 1 of 2: install {} update(s) from Windows Update \
                     (\"Open Windows Update\" menu).",
                    self.updates_available
                ),
                updates::Stage::Restart => t("À faire — étape 2 sur 2 : redémarrer le PC (bouton \
                                            bleu) pour finaliser les mises à jour installées.",
                    "To do — step 2 of 2: restart the PC (blue button) to finish the installed updates.")
                    .to_string(),
            }
        );
        out.push_str(&format!("Windows : build {}\n\n", reg::windows_build()));
        out.push_str(t("Agent Windows Update :\n", "Windows Update Agent:\n"));
        match &self.wua_last {
            Some(r) => {
                out.push_str(&tf!(
                    "  • redémarrage requis : {}\n",
                    "  • restart required: {}\n",
                    yes(r.reboot_required)
                ));
                let (system, drivers) = updates::arrange(&r.available);
                out.push_str(&tf!(
                    "  • mises à jour du système non installées : {}\n",
                    "  • system updates not installed: {}\n",
                    system.len()
                ));
                let mut n = 0;
                for i in &system {
                    n += 1;
                    let etat = if i.downloaded {
                        t("téléchargée", "downloaded")
                    } else {
                        t("à télécharger", "to download")
                    };
                    out.push_str(&format!("      {n}. {}  ({etat})\n", i.title));
                }
                if !system.is_empty() {
                    out.push_str(t(
                        "    Un redémarrage ne les installe pas : utilisez Windows Update\n    \
                         (menu « Ouvrir Windows Update »).\n",
                        "    A restart does not install them: use Windows Update\n    \
                         (\"Open Windows Update\" menu).\n",
                    ));
                }
                if !drivers.is_empty() {
                    out.push_str(&tf!("  • pilotes : {}\n", "  • drivers: {}\n", drivers.len()));
                    for i in &drivers {
                        n += 1;
                        let etat = if i.optional {
                            t("facultatif", "optional")
                        } else {
                            t("automatique", "automatic")
                        };
                        out.push_str(&format!("      {n}. {}  ({etat})\n", i.title));
                    }
                }
                if !r.since_boot.is_empty() {
                    out.push_str(&tf!(
                        "  • installées depuis le démarrage : {}\n",
                        "  • installed since startup: {}\n",
                        r.since_boot.len()
                    ));
                }
                if r.settled > 0 {
                    out.push_str(&tf!(
                        "  • déjà installées d'après l'historique, ignorées : {}\n",
                        "  • already installed according to the history, ignored: {}\n",
                        r.settled
                    ));
                }
                if super::wua::stuck(util::now_ms(), updates::CHECK_EVERY_MS) {
                    out.push_str(t(
                        "  • interrogation bloquée (service Windows Update occupé) : ignorée\n",
                        "  • query stuck (Windows Update service busy): ignored\n",
                    ));
                }
                for e in &r.errors {
                    out.push_str(&tf!("  • non interrogé : {e}\n", "  • not queried: {e}\n"));
                }
            }
            None => out.push_str(t("  • pas encore interrogé\n", "  • not queried yet\n")),
        }
        out.push_str(t("\nRegistre :\n", "\nRegistry:\n"));
        for (what, on) in reg::update_signals() {
            if what.starts_with("simulation") && !on {
                continue;
            }
            out.push_str(&format!(
                "  • {what} : {}\n",
                if on { t("présent", "present") } else { t("absent", "absent") }
            ));
        }
        out.push_str(&tf!(
            "\nRéglage « Mises à jour Windows » : {}",
            "\n\"Windows Update\" setting: {}",
            self.cfg.updates.label()
        ));
        let secs = util::uptime_secs();
        out.push_str(&if self.cfg.restart_after == 0 {
            tf!(
                "\nRedémarrage d'entretien : désactivé (PC allumé depuis {})",
                "\nMaintenance restart: off (PC running for {})",
                uptime::format_short(secs)
            )
        } else {
            tf!(
                "\nRedémarrage d'entretien : conseillé après {} — PC allumé depuis {} : {}",
                "\nMaintenance restart: recommended after {} — PC running for {}: {}",
                uptime::threshold_label(self.cfg.restart_after),
                uptime::format_short(secs),
                if uptime::maintenance_due(secs, self.cfg.restart_after) {
                    t("seuil atteint", "threshold reached")
                } else {
                    t("seuil non atteint", "threshold not reached")
                }
            )
        });
        out
    }

    /// Notification discrete de la zone de notification (mode overlay).
    fn balloon(&self, title: &str, text: &str) {
        if !self.tray {
            return;
        }
        let mut nid = self.tray_data();
        nid.uFlags = NIF_INFO;
        let t: Vec<u16> = title
            .encode_utf16()
            .take(nid.szInfoTitle.len() - 1)
            .collect();
        nid.szInfoTitle[..t.len()].copy_from_slice(&t);
        let m: Vec<u16> = text.encode_utf16().take(nid.szInfo.len() - 1).collect();
        nid.szInfo[..m.len()].copy_from_slice(&m);
        nid.dwInfoFlags = NIIF_INFO;
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
    }

    /// Une mise a jour attend-elle ? (pour la boite de proposition)
    pub fn updates_reasons(&self) -> String {
        self.updates_why.join(" ; ")
    }

    pub fn snooze_updates(&mut self, ms: u64) {
        self.updates.snooze(util::now_ms(), ms);
    }

    /// Contenu de la fenetre « Etat de Windows Update ».
    pub fn diag_view(&self) -> super::diagwin::View {
        use super::diagwin::Verdict;
        let empty = super::wua::WuaReport::default();
        let report = self.wua_last.as_ref().unwrap_or(&empty);
        let secs = util::uptime_secs();
        let stage = self.updates.stage();
        let verdict = match stage {
            updates::Stage::Restart => Verdict::Restart,
            updates::Stage::Install => Verdict::Install(self.updates_available),
            updates::Stage::None if self.maint.restart_required() => Verdict::Maintenance,
            updates::Stage::None if !report.errors.is_empty() => Verdict::Unknown,
            updates::Stage::None => Verdict::UpToDate,
        };
        let checking = super::wua::running();
        let checked = if report.at == 0 {
            t("pas encore vérifié", "not checked yet").to_string()
        } else {
            match util::now_ms().saturating_sub(report.at) / 60_000 {
                0 => t("vérifié à l'instant", "checked just now").to_string(),
                m => tf!("vérifié il y a {m} min", "checked {m} min ago"),
            }
        };
        let (system, drivers) = updates::arrange(&report.available);
        let signals = reg::update_signals()
            .into_iter()
            .filter(|(what, on)| *on || !what.starts_with("simulation"))
            .map(|(what, on)| {
                let label = if what.contains("RebootRequired") {
                    "RebootRequired (Windows Update)".to_string()
                } else if what.contains("RebootPending") {
                    t("RebootPending (composants)", "RebootPending (components)").to_string()
                } else if what.contains("PackagesPending") {
                    t("PackagesPending (indicatif)", "PackagesPending (indicative)").to_string()
                } else if what.contains("UpdateExeVolatile") {
                    "UpdateExeVolatile".to_string()
                } else {
                    what.to_string()
                };
                (label, on, what.contains("indicatif"))
            })
            .collect();
        super::diagwin::View {
            expert: self.cfg.diag_view == panic_core::config::DiagView::Expert,
            verdict,
            checking,
            checked,
            windows: reg::windows_label(),
            required: self.updates_available,
            optional_drivers: drivers.iter().filter(|d| d.optional).count(),
            titles: system
                .iter()
                .filter(|i| i.counts())
                .map(|i| i.title.clone())
                .collect(),
            restart_required: self.updates.restart_required(),
            agent_reboot: report.reboot_required,
            since_boot: report.since_boot.len(),
            settled: report.settled,
            errors: report.errors.clone(),
            signals,
            uptime: uptime::format_short(secs),
            uptime_secs: secs,
            threshold_hours: self.cfg.restart_after,
            threshold: if self.cfg.restart_after == 0 {
                String::new()
            } else {
                uptime::threshold_label(self.cfg.restart_after)
            },
            update_mode: self.cfg.updates.label().to_string(),
            report: tf!(
                "PANIC {} — État de Windows Update\n{}\n\n{}",
                "PANIC {} — Windows Update status\n{}\n\n{}",
                panic_core::VERSION,
                reg::windows_label(),
                self.updates_diagnosis()
            ),
        }
    }

    /// Contenu de la fenetre de proposition, selon l'etat du moment : etape
    /// de mise a jour d'abord, entretien ensuite ; `None` s'il n'y a rien.
    pub fn prompt_view(&self) -> Option<super::updwin::View> {
        use super::updwin::Kind;
        let shown = self.updates.badge(self.cfg.updates);
        let kind = match self.updates.stage() {
            updates::Stage::Install if shown => Kind::Install,
            updates::Stage::Restart if shown => Kind::Restart,
            _ if self.maint.restart_required() => Kind::Maintenance,
            _ => return None,
        };
        let empty = super::wua::WuaReport::default();
        let report = self.wua_last.as_ref().unwrap_or(&empty);
        let secs = util::uptime_secs();
        let threshold = self.cfg.restart_after;
        let (system, drivers) = updates::arrange(&report.available);
        let fresh = if super::wua::running() {
            t(" · Vérification auprès de Windows Update…", " · Checking with Windows Update…").to_string()
        } else if report.at == 0 {
            String::new()
        } else {
            let age_min = util::now_ms().saturating_sub(report.at) / 60_000;
            if age_min == 0 {
                t(" · Vérifié à l'instant auprès de Windows Update", " · Checked with Windows Update just now").to_string()
            } else {
                tf!(" · Vérifié il y a {age_min} min auprès de Windows Update", " · Checked with Windows Update {age_min} min ago")
            }
        };
        let footer = if kind == Kind::Maintenance {
            tf!(
                "Réglage : Paramètres > Redémarrage d'entretien ({}) · GPO : RestartAfterHours",
                "Setting: Settings > Maintenance restart ({}) · GPO: RestartAfterHours",
                uptime::threshold_label(threshold)
            )
        } else {
            tf!("PC redémarré depuis : {}{fresh}", "PC restarted: {} ago{fresh}", uptime::format(secs))
        };
        Some(super::updwin::View {
            kind,
            badge: if kind == Kind::Maintenance {
                draw::Badge::Maintenance
            } else {
                draw::Badge::Update
            },
            uptime: uptime::format_short(secs),
            threshold: if threshold == 0 {
                String::new()
            } else {
                uptime::threshold_label(threshold)
            },
            overdue: uptime::maintenance_due(secs, threshold),
            system,
            drivers,
            installed: report.since_boot.clone(),
            why: self.updates_reasons(),
            footer,
        })
    }

    pub fn snooze_maintenance(&mut self, ms: u64) {
        self.maint.snooze(util::now_ms(), ms);
    }

    fn set_tip(nid: &mut NOTIFYICONDATAW, text: &str) {
        let w: Vec<u16> = text.encode_utf16().take(nid.szTip.len() - 1).collect();
        nid.szTip[..w.len()].copy_from_slice(&w);
        nid.szTip[w.len()] = 0;
    }

    fn add_tray(&mut self) {
        let mut nid = self.tray_data();
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = load_icon(small_icon_size());
        Self::set_tip(&mut nid, &self.tray_tip_text());
        self.tray = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) } != 0;
    }

    fn update_tray_tip(&self) {
        if !self.tray {
            return;
        }
        let mut nid = self.tray_data();
        nid.uFlags = NIF_TIP;
        Self::set_tip(&mut nid, &self.tray_tip_text());
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
    }

    fn remove_tray(&mut self) {
        if self.tray {
            let nid = self.tray_data();
            unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
            self.tray = false;
        }
    }

    // -- info-bulles -----------------------------------------------------------

    fn create_tooltips(&mut self) {
        unsafe {
            let tip = CreateWindowExW(
                WS_EX_TOPMOST,
                TOOLTIPS_CLASSW,
                null(),
                WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                self.hwnd,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if tip.is_null() {
                return;
            }
            SendMessageW(tip, TTM_SETMAXTIPWIDTH, 0, (420.0 * self.scale) as isize);
            SendMessageW(tip, TTM_SETDELAYTIME, TTDT_AUTOPOP as usize, 15000);
            for (i, p) in self.placed.iter().enumerate() {
                let mut ti: TTTOOLINFOW = std::mem::zeroed();
                ti.cbSize = std::mem::size_of::<TTTOOLINFOW>() as u32;
                ti.uFlags = TTF_SUBCLASS;
                ti.hwnd = self.hwnd;
                ti.uId = i + 1;
                ti.rect = RECT {
                    left: (p.cx - p.r) as i32,
                    top: (p.cy - p.r) as i32,
                    right: (p.cx + p.r) as i32,
                    bottom: (p.cy + p.r) as i32,
                };
                ti.lpszText = usize::MAX as *mut u16; // LPSTR_TEXTCALLBACKW
                SendMessageW(tip, TTM_ADDTOOLW, 0, &ti as *const _ as isize);
            }
            self.tip = tip;
        }
    }

    fn tooltip_text(&mut self, id: usize) -> *mut u16 {
        let up = uptime::format(util::uptime_secs());
        let text = match id.checked_sub(1).and_then(|i| self.placed.get(i)) {
            Some(p) => {
                let (a, b) = draw::caption(p.kind, self.cfg.green);
                let off = self.cfg.updates == panic_core::config::UpdateMode::Off;
                let maj = if p.kind != ButtonKind::Reboot || off {
                    String::new()
                } else if self.updates.stage() == updates::Stage::Restart {
                    t("\nÉtape 2/2 : les mises à jour sont installées, ce bouton les finalise. \
                     Cliquez sur la pastille orange pour être guidé.",
                     "\nStep 2/2: the updates are installed, this button finishes them. \
                     Click the orange badge to be guided.")
                        .into()
                } else if self.updates.stage() == updates::Stage::Install {
                    tf!(
                        "\nÉtape 1/2 : {} mise(s) à jour à installer d'abord depuis Windows Update \
                         — cliquez sur la pastille orange pour être guidé. Ce bouton ne les installe pas.",
                        "\nStep 1/2: {} update(s) to install first from Windows Update \
                         — click the orange badge to be guided. This button does not install them.",
                        self.updates_available
                    )
                } else {
                    String::new()
                };
                let maj = if p.kind == ButtonKind::Reboot && self.maint.restart_required() {
                    tf!(
                        "{maj}\nEntretien : PC allumé depuis {} — un redémarrage est conseillé. \
                         Cliquez sur la pastille bleue pour en savoir plus.",
                        "{maj}\nMaintenance: PC running for {} — a restart is recommended. \
                         Click the blue badge to learn more.",
                        uptime::format_short(util::uptime_secs())
                    )
                } else {
                    maj
                };
                if self.view == View::Overlay {
                    tf!("{a}\n{b}\nPC redémarré depuis : {up}{maj}\n\nGlissez pour déplacer, clic droit pour le menu.",
                        "{a}\n{b}\nPC restarted: {up} ago{maj}\n\nDrag to move, right-click for the menu.")
                } else {
                    tf!("{a}\n{b}\nPC redémarré depuis : {up}{maj}", "{a}\n{b}\nPC restarted: {up} ago{maj}")
                }
            }
            None => tf!("PANIC — PC redémarré depuis : {up}", "PANIC — PC restarted: {up} ago"),
        };
        self.tip_buf = wide(&text);
        self.tip_buf.as_mut_ptr()
    }

    // -- menus -------------------------------------------------------------------

    fn build_menu(&self) -> HMENU {
        unsafe {
            let m = CreatePopupMenu();
            let add = |id: usize, text: &str, flags: u32| {
                let w = wide(text);
                AppendMenuW(m, MF_STRING | flags, id, w.as_ptr());
            };
            let grey = |locked: bool| if locked { MF_GRAYED } else { 0 };
            add(ID_SETTINGS, t("Paramètres…", "Settings…"), 0);
            if self.view == View::Overlay {
                add(
                    ID_LOCKPOS,
                    t("Verrouiller la position", "Lock position"),
                    (if self.cfg.lock { MF_CHECKED } else { 0 })
                        | grey(self.locks.is_locked("lock")),
                );
                add(ID_RECENTER, t("Replacer les boutons au centre", "Move the buttons back to the centre"), 0);
                add(
                    ID_SWITCH,
                    t("Basculer en mode fenêtre", "Switch to window mode"),
                    grey(self.locks.is_locked("mode")),
                );
            } else {
                add(
                    ID_SWITCH,
                    t("Basculer en mode overlay", "Switch to overlay mode"),
                    grey(self.locks.is_locked("mode")),
                );
                add(ID_RECENTER, t("Replacer la fenêtre au centre", "Move the window back to the centre"), 0);
            }
            add(ID_UPDATES, t("Vérifier les mises à jour Windows", "Check Windows updates"), 0);
            add(ID_OPEN_WU, t("Ouvrir Windows Update", "Open Windows Update"), 0);
            add(ID_HELP, t("Aide…", "Help…"), 0);
            AppendMenuW(m, MF_SEPARATOR, 0, null());
            if self.cfg.protect {
                add(ID_QUIT, t("Quitter  (protégé — voir Paramètres)", "Exit  (protected — see Settings)"), MF_GRAYED);
            } else {
                add(ID_QUIT, t("Quitter", "Exit"), 0);
            }
            m
        }
    }

    fn on_menu_command(&mut self, id: usize) -> Vec<Fx> {
        match id {
            ID_QUIT => {
                if self.cfg.protect {
                    vec![]
                } else {
                    vec![Fx::Quit]
                }
            }
            ID_SETTINGS => vec![Fx::OpenSettings],
            ID_HELP => vec![Fx::OpenHelp],
            ID_OPEN_WU => {
                self.watch_windows_update();
                actions::open_windows_update();
                vec![]
            }
            ID_UPDATES => {
                // La fenetre s'ouvre aussitot avec le dernier releve ; un
                // releve frais part en arriere-plan et la met a jour.
                self.wua_report = true;
                super::wua::start();
                let now = util::now_ms();
                self.updates_checked = Some(now);
                self.evaluate_updates(now);
                self.schedule();
                let mut fx = self.redraw();
                fx.push(Fx::DiagOpen);
                fx
            }
            ID_LOCKPOS => {
                if !self.locks.is_locked("lock") {
                    self.user.lock = !self.cfg.lock;
                    self.cfg.lock = self.user.lock;
                    reg::write_dwords(
                        reg::HKCU,
                        config::REG_USER_KEY,
                        &[("LockPos", self.user.lock as i32)],
                    );
                }
                vec![]
            }
            ID_SWITCH => {
                if self.locks.is_locked("mode") {
                    return vec![];
                }
                let m = if self.view == View::Overlay {
                    UiMode::Window
                } else {
                    UiMode::Overlay
                };
                self.user.mode = m;
                self.force_mode = None;
                reg::write_dwords(
                    reg::HKCU,
                    config::REG_USER_KEY,
                    &[("UiMode", m.index() as i32)],
                );
                self.reload();
                vec![Fx::Rebuild]
            }
            ID_RECENTER => self.recenter(),
            _ => vec![],
        }
    }

    pub fn recenter(&mut self) -> Vec<Fx> {
        match self.view {
            View::Overlay => {
                let (x, y) = self.home_position();
                self.ox = x;
                self.oy = y;
                self.update_dock_state();
                self.collapsed = false;
                self.peek_until = util::now_ms() + 3000;
                self.save_position();
                self.schedule();
                vec![
                    Fx::Move(self.ox, self.oy, self.width, self.height),
                    Fx::Present,
                ]
            }
            View::Window => {
                let (_, work) = util::monitor_rects(util::primary_monitor());
                let mut rc = RECT {
                    left: 0,
                    top: 0,
                    right: self.width,
                    bottom: self.height,
                };
                unsafe {
                    AdjustWindowRectEx(&mut rc, window_style(), 0, window_ex_style(&self.cfg))
                };
                let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
                vec![Fx::Move(
                    (work.left + work.right - w) / 2,
                    (work.top + work.bottom - h) / 2,
                    w,
                    h,
                )]
            }
        }
    }

    /// Relit registre et strategies (apres --config d'une autre instance,
    /// ou apres les Parametres).
    pub fn reload(&mut self) {
        let (cfg, locks) = load_config(&self.user, self.force_mode);
        self.cfg = cfg;
        self.locks = locks;
    }

    /// Applique les valeurs de la boite Parametres : seuls les reglages non
    /// imposes par une strategie sont recopies dans les reglages de
    /// l'utilisateur, puis enregistres.
    pub fn apply_settings(&mut self, draft: &Config) -> Vec<Fx> {
        let before = self.cfg;
        for s in config::SETTINGS {
            let key = s.keys[0];
            if key == "x" || key == "y" || key == "cover" || self.locks.is_locked(key) {
                continue;
            }
            if let Some(v) = draft.text_of(key) {
                let _ = self.user.apply(key, &v);
            }
        }
        self.user.sanitize();
        // Le mode choisi dans les Parametres l'emporte sur --overlay/--window.
        if !self.locks.is_locked("mode") {
            self.force_mode = None;
        }
        let ok = reg::write_dwords(reg::HKCU, config::REG_USER_KEY, &self.user.to_registry());
        self.reload();
        if self.cfg.autostart != before.autostart || self.locks.is_locked("autostart") {
            reg::set_autostart(self.cfg.autostart);
        }
        log(&format!("parametres appliques ; {}", self.cfg.log_line()));
        let mut fx = vec![Fx::Rebuild];
        if !ok {
            fx.push(Fx::Message(
                t("PANIC — Paramètres", "PANIC — Settings").into(),
                t("Les réglages n'ont pas pu être enregistrés dans le registre \
                 (HKCU\\Software\\PanicButton). Ils restent actifs jusqu'à la fermeture.",
                 "The settings could not be saved to the registry \
                 (HKCU\\Software\\PanicButton). They remain active until PANIC is closed.")
                    .into(),
                Icon::Warning,
            ));
        }
        if self.cfg.mode == UiMode::Direct && before.mode != UiMode::Direct {
            fx.push(Fx::Message(
                util::app_title().into(),
                t("Mode direct activé.\n\nAu prochain lancement, PANIC.exe éteindra le PC \
                 immédiatement, sans afficher d'interface.\n\nPour revenir aux réglages :\n  \
                 • maintenez la touche Maj (Shift) pendant le lancement,\n  \
                 • ou lancez  PANIC.exe --settings",
                 "Direct mode enabled.\n\nNext time it starts, PANIC.exe will shut the PC down \
                 immediately, without any interface.\n\nTo get back to the settings:\n  \
                 • hold the Shift key while starting it,\n  \
                 • or run  PANIC.exe --settings")
                    .into(),
                Icon::Info,
            ));
        }
        fx
    }

    pub fn green_action(&self) -> GreenAction {
        self.cfg.green
    }
}

// ---------------------------------------------------------------------------
//  Styles et ressources
// ---------------------------------------------------------------------------

fn window_style() -> u32 {
    WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX
}

fn window_ex_style(cfg: &Config) -> u32 {
    if cfg.topmost {
        WS_EX_TOPMOST
    } else {
        0
    }
}

fn small_icon_size() -> i32 {
    unsafe { GetSystemMetrics(SM_CXSMICON) }
}

/// Icone de l'application (ressource 101), a la taille demandee.
///
/// `LR_SHARED` : Windows charge l'icone une fois par taille et la partage.
/// Sans lui, chaque appel (zone de notification recreee, fenetres de
/// proposition, aide...) creait une nouvelle icone jamais liberee : une
/// petite fuite d'objets GDI sur un poste qui tourne des semaines.
pub fn load_icon(size: i32) -> HICON {
    unsafe {
        LoadImageW(
            GetModuleHandleW(null()),
            101usize as *const u16,
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR | LR_SHARED,
        ) as HICON
    }
}

pub fn register_classes() {
    unsafe {
        let hinst = GetModuleHandleW(null());
        let cursor = LoadCursorW(null_mut(), IDC_ARROW);
        for name in [CLASS_MAIN, CLASS_OVERLAY] {
            let n = wide(name);
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(main_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: load_icon(GetSystemMetrics(SM_CXICON)),
                hCursor: cursor,
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: n.as_ptr(),
                hIconSm: load_icon(small_icon_size()),
            };
            RegisterClassExW(&wc);
        }
    }
}

// ---------------------------------------------------------------------------
//  Creation et destruction de l'interface
// ---------------------------------------------------------------------------

/// Cree la fenetre (ou l'overlay) selon la configuration courante.
pub fn create_view() {
    let Some((view, ex, style, class, x, y, w, h, title)) = with_app(|a| {
        a.view = a.wanted_view();
        a.panel = Panel::new(a.cfg.visible_buttons());
        a.focus = 0;
        a.timer_ms = 0;
        a.press = None;
        a.uptime_line();
        match a.view {
            View::Window => {
                let mon = util::primary_monitor();
                let (_, work) = util::monitor_rects(mon);
                a.layout_window(util::monitor_scale(mon), work.right - work.left);
                let mut rc = RECT {
                    left: 0,
                    top: 0,
                    right: a.width,
                    bottom: a.height,
                };
                let ex = window_ex_style(&a.cfg);
                unsafe { AdjustWindowRectEx(&mut rc, window_style(), 0, ex) };
                let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
                (
                    View::Window,
                    ex,
                    window_style(),
                    CLASS_MAIN,
                    (work.left + work.right - w) / 2,
                    (work.top + work.bottom - h) / 2,
                    w,
                    h,
                    util::app_title().to_string(),
                )
            }
            View::Overlay => {
                // Echelle de l'ecran ou se trouvera l'overlay.
                let (px, py) = if a.cfg.x != config::POS_AUTO && a.cfg.y != config::POS_AUTO {
                    (a.cfg.x, a.cfg.y)
                } else {
                    let (_, work) = util::monitor_rects(util::primary_monitor());
                    ((work.left + work.right) / 2, work.top)
                };
                a.layout_overlay(util::monitor_scale(util::monitor_at(px, py)));
                let auto = a.cfg.x == config::POS_AUTO || a.cfg.y == config::POS_AUTO;
                let (x, y) = if auto {
                    a.home_position()
                } else {
                    (a.cfg.x, a.cfg.y)
                };
                a.ox = x;
                a.oy = y;
                // La position enregistree tombe-t-elle sur un ecran branche ?
                if !util::point_on_a_monitor(a.ox + a.width / 2, a.oy + a.height / 2)
                    && !util::point_on_a_monitor(a.ox + a.width / 2, a.oy)
                {
                    let (x, y) = a.home_position();
                    a.ox = x;
                    a.oy = y;
                }
                a.update_dock_state();
                a.collapsed = false;
                a.peek_until = util::now_ms() + 3000;
                (
                    View::Overlay,
                    WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                    WS_POPUP,
                    CLASS_OVERLAY,
                    a.ox,
                    a.oy,
                    a.width,
                    a.height,
                    "PANIC".to_string(),
                )
            }
        }
    }) else {
        return;
    };

    let cls = wide(class);
    let title_w = wide(&title);
    let hwnd = unsafe {
        CreateWindowExW(
            ex,
            cls.as_ptr(),
            title_w.as_ptr(),
            style,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        )
    };
    if hwnd.is_null() {
        util::message(
            null_mut(),
            t("PANIC — erreur interne", "PANIC — internal error"),
            t("La fenêtre de PANIC n'a pas pu être créée.", "The PANIC window could not be created."),
            Icon::Error,
        );
        unsafe { PostQuitMessage(1) };
        return;
    }
    with_app(|a| {
        a.hwnd = hwnd;
        a.switching = false;
        // L'echelle reelle est celle de l'ecran ou Windows a pose la fenetre.
        if view == View::Window {
            let dpi = unsafe { GetDpiForWindow(hwnd) };
            let s = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
            if (s - a.scale).abs() > 0.01 {
                let (_, work) = util::monitor_rects(util::monitor_of(hwnd));
                a.layout_window(s, work.right - work.left);
            }
        }
        a.create_tooltips();
        if view == View::Overlay {
            a.add_tray();
        }
        a.schedule();
        log(&format!(
            "interface créée : {} echelle={:.2}",
            if view == View::Window {
                "fenetre"
            } else {
                "overlay"
            },
            a.scale
        ));
    });
    match view {
        View::Window => {
            let fx = with_app(|a| a.recenter()).unwrap_or_default();
            run_fx(fx);
            unsafe {
                ShowWindow(hwnd, SW_SHOWNORMAL);
                UpdateWindow(hwnd);
                SetForegroundWindow(hwnd);
            }
        }
        View::Overlay => {
            present();
            unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        }
    }
}

fn destroy_view() {
    let h = with_app(|a| {
        a.switching = true;
        a.remove_tray();
        let h = a.hwnd;
        a.hwnd = null_mut();
        a.tip = null_mut();
        h
    });
    debug(&format!(
        "destruction de l'interface : etat {}",
        if h.is_some() { "disponible" } else { "occupe" }
    ));
    if let Some(h) = h {
        if !h.is_null() {
            unsafe { DestroyWindow(h) };
        }
    }
}

/// Recree l'interface apres un changement de configuration.
pub fn rebuild() {
    debug("reconstruction de l'interface");
    destroy_view();
    debug("ancienne interface detruite");
    create_view();
}

/// Intervalle du releve des ressources (`PANIC_RELEVE_RESSOURCES=<s>` pour
/// essai).
fn resources_interval() -> u64 {
    std::env::var("PANIC_RELEVE_RESSOURCES")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map_or(15 * 60_000, |s| s.max(1) * 1000)
}

/// Note au journal les objets GDI et USER et les poignees du processus.
fn log_resources() {
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetGuiResources, GetProcessHandleCount, GR_GDIOBJECTS, GR_USEROBJECTS,
    };
    let (gdi, user, mut handles) = unsafe {
        let p = GetCurrentProcess();
        (
            GetGuiResources(p, GR_GDIOBJECTS),
            GetGuiResources(p, GR_USEROBJECTS),
            0u32,
        )
    };
    unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut handles) };
    let alert = if gdi > 5000 || user > 5000 || handles > 5000 {
        "  ATTENTION : valeur anormalement haute"
    } else {
        ""
    };
    log(&format!(
        "ressources : GDI={gdi} USER={user} poignees={handles}{alert}"
    ));
}

/// Envoie l'image de l'overlay a l'ecran.
fn present() {
    let Some(Some((hwnd, canvas, x, y))) = with_app(|a| {
        if a.view != View::Overlay || a.hwnd.is_null() {
            return None;
        }
        a.render_overlay().map(|c| (a.hwnd, c, a.ox, a.oy))
    }) else {
        return;
    };
    unsafe {
        use windows_sys::Win32::Foundation::SIZE;
        use windows_sys::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let pos = POINT { x, y };
        let size = SIZE {
            cx: canvas.w,
            cy: canvas.h,
        };
        let src = POINT { x: 0, y: 0 };
        UpdateLayeredWindow(
            hwnd,
            null_mut(),
            &pos,
            &size,
            canvas.dc,
            &src,
            0,
            &blend,
            ULW_ALPHA,
        );
    }
    drop(canvas);
}

// ---------------------------------------------------------------------------
//  Effets
// ---------------------------------------------------------------------------

pub fn run_fx(fx: Vec<Fx>) {
    for f in fx {
        match f {
            Fx::Present => present(),
            Fx::Move(x, y, w, h) => {
                if let Some(hwnd) = with_app(|a| a.hwnd) {
                    unsafe {
                        SetWindowPos(hwnd, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                }
                present();
            }
            Fx::Fire(i) => fire(i),
            Fx::Menu(x, y) => context_menu(x, y),
            Fx::Message(t, m, i) => {
                let owner = with_app(|a| a.hwnd).unwrap_or(null_mut());
                util::message(owner, &t, &m, i);
            }
            Fx::OpenSettings => super::settings::open(),
            Fx::OpenHelp => {
                super::help::open();
            }
            Fx::Quit => {
                with_app(|a| a.switching = false);
                if let Some(h) = with_app(|a| a.hwnd) {
                    unsafe { DestroyWindow(h) };
                }
            }
            Fx::Rebuild => rebuild(),
            Fx::UpdatePrompt => update_prompt(),
            Fx::DiagOpen => diag_open(),
            Fx::DiagRefresh => {
                if let Some(v) = with_app(|a| a.diag_view()) {
                    super::diagwin::replace(v);
                }
            }
            Fx::PromptRefresh => {
                let view = with_app(|a| a.prompt_view()).flatten();
                match view {
                    Some(v) => super::updwin::replace(v),
                    // Plus rien a faire : on ferme et on le dit.
                    None => {
                        super::updwin::dismiss();
                        let owner = with_app(|a| a.hwnd).unwrap_or(null_mut());
                        util::message(
                            owner,
                            t("PANIC — Mises à jour Windows", "PANIC — Windows Update"),
                            t("Votre PC est à jour : plus rien à installer ni à redémarrer.", "Your PC is up to date: nothing left to install or restart."),
                            Icon::Info,
                        );
                    }
                }
            }
            Fx::ResetTips => {
                let old = with_app(|a| std::mem::take(&mut a.tip));
                if let Some(t) = old {
                    if !t.is_null() {
                        unsafe { DestroyWindow(t) };
                    }
                }
                with_app(|a| a.create_tooltips());
            }
        }
    }
}

/// Declenche l'action du bouton `i`.
fn fire(i: usize) {
    let Some((kind, green, hwnd, pt)) = with_app(|a| {
        let p = *a.placed.get(i)?;
        a.panel.set_firing(i, util::now_ms());
        sound::stop();
        log(&format!("declenchement : {:?}", p.kind));
        // Point d'ancrage du menu vert, en coordonnees ecran.
        let mut pt = POINT {
            x: p.cx as i32,
            y: (p.cy + p.r) as i32,
        };
        unsafe { ClientToScreen(a.hwnd, &mut pt) };
        Some((p.kind, a.green_action(), a.hwnd, pt))
    })
    .flatten() else {
        return;
    };
    // Montrer « ARRET EN COURS… » avant de lancer l'action.
    let fx = with_app(|a| a.redraw()).unwrap_or_default();
    run_fx(fx);
    unsafe { UpdateWindow(hwnd) };

    match kind {
        ButtonKind::Off | ButtonKind::Reboot => {
            if let Err(e) = actions::power(kind == ButtonKind::Reboot) {
                util::message(hwnd, util::app_title(), &e, Icon::Error);
                release(i);
            }
            // En cas de succes, Windows ferme la session : on reste tel quel.
        }
        ButtonKind::Sas => {
            green_action(green, hwnd, pt);
            release(i);
        }
    }
}

fn release(i: usize) {
    let fx = with_app(|a| {
        a.panel.release(i, util::now_ms());
        a.schedule();
        a.redraw()
    })
    .unwrap_or_default();
    run_fx(fx);
}

fn green_action(action: GreenAction, hwnd: HWND, pt: POINT) {
    match action {
        GreenAction::Menu => green_menu(hwnd, pt),
        GreenAction::Sas => {
            if !actions::send_sas() {
                let warn =
                    with_app(|a| !std::mem::replace(&mut a.sas_warned, true)).unwrap_or(false);
                if warn {
                    util::message(
                        hwnd,
                        util::app_title(),
                        t("Windows n'autorise pas encore le Ctrl+Alt+Suppr logiciel sur ce poste.\n\n\
                         Quatre conditions sont exigées par le système :\n  \
                         • PANIC.exe compilé avec uiAccess=\"true\" dans son manifeste ;\n  \
                         • PANIC.exe signé numériquement (Authenticode) ;\n  \
                         • installé dans C:\\Program Files\\… ou system32 ;\n  \
                         • stratégie « Disable or enable software Secure Attention Sequence » \
                         activée pour les applications.\n\n\
                         Voir la rubrique « Le bouton vert » dans l'Aide.\n\n\
                         En attendant, le menu de sécurité s'affiche à la place.",
                         "Windows does not allow software Ctrl+Alt+Del on this PC yet.\n\n\
                         The system requires four conditions:\n  \
                         • PANIC.exe built with uiAccess=\"true\" in its manifest;\n  \
                         • PANIC.exe digitally signed (Authenticode);\n  \
                         • installed in C:\\Program Files\\… or system32;\n  \
                         • policy \"Disable or enable software Secure Attention Sequence\" \
                         enabled for applications.\n\n\
                         See \"The green button\" in Help.\n\n\
                         Meanwhile, the security menu is shown instead."),
                        Icon::Info,
                    );
                }
                green_menu(hwnd, pt);
            }
        }
        GreenAction::Lock => {
            actions::lock_session();
        }
        GreenAction::TaskMgr => {
            actions::task_manager();
        }
        GreenAction::Switch => {
            actions::switch_user();
        }
        GreenAction::Logoff => {
            actions::logoff();
        }
        GreenAction::Services => {
            actions::services();
        }
        GreenAction::Sleep => suspend(hwnd, false),
        GreenAction::Hibernate => suspend(hwnd, true),
    }
}

/// Mise en veille ou veille prolongee, avec un message clair si Windows
/// ne le permet pas sur ce PC.
fn suspend(hwnd: HWND, hibernate: bool) {
    if let Err(e) = actions::suspend(hibernate) {
        util::message(hwnd, util::app_title(), &e, Icon::Info);
    }
}

/// Mention ajoutee aux entrees de veille quand des mises a jour attendent le
/// redemarrage : la veille ne les finalise pas.
fn suspend_note() -> &'static str {
    let waiting = with_app(|a| a.updates.stage() == updates::Stage::Restart).unwrap_or(false);
    if waiting {
        t("   (ne finalise pas les mises à jour)", "   (does not finish the updates)")
    } else {
        ""
    }
}

fn green_menu(hwnd: HWND, pt: POINT) {
    let id = unsafe {
        let m = CreatePopupMenu();
        for (id, text) in [
            (ID_G_LOCK, GreenAction::Lock.label()),
            (ID_G_TASKMGR, GreenAction::TaskMgr.label()),
            (ID_G_SWITCH, GreenAction::Switch.label()),
            (ID_G_LOGOFF, GreenAction::Logoff.label()),
        ] {
            let w = wide(text);
            AppendMenuW(m, MF_STRING, id, w.as_ptr());
        }
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        let w = wide(GreenAction::Services.label());
        AppendMenuW(m, MF_STRING, ID_G_SERVICES, w.as_ptr());
        // Veille et veille prolongee : grisees si Windows ne les permet pas.
        let caps = actions::power_caps();
        let note = suspend_note();
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        for (id, action, ok) in [
            (ID_G_SLEEP, GreenAction::Sleep, caps.can_sleep()),
            (ID_G_HIBERNATE, GreenAction::Hibernate, caps.hibernate),
        ] {
            let text = if ok {
                format!("{}{note}", action.label())
            } else if id == ID_G_HIBERNATE {
                format!(
                    "{}{}",
                    action.label(),
                    t("   (désactivée sur ce PC)", "   (disabled on this PC)")
                )
            } else {
                format!(
                    "{}{}",
                    action.label(),
                    t("   (indisponible sur ce PC)", "   (not available on this PC)")
                )
            };
            let w = wide(&text);
            AppendMenuW(m, MF_STRING | if ok { 0 } else { MF_GRAYED }, id, w.as_ptr());
        }
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            m,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_CENTERALIGN | TPM_TOPALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(m);
        id as usize
    };
    match id {
        ID_G_LOCK => {
            actions::lock_session();
        }
        ID_G_TASKMGR => {
            actions::task_manager();
        }
        ID_G_SWITCH => {
            actions::switch_user();
        }
        ID_G_LOGOFF => {
            actions::logoff();
        }
        ID_G_SERVICES => {
            actions::services();
        }
        ID_G_SLEEP => suspend(hwnd, false),
        ID_G_HIBERNATE => suspend(hwnd, true),
        _ => {}
    }
}

fn context_menu(x: i32, y: i32) {
    let Some((m, hwnd)) = with_app(|a| (a.build_menu(), a.hwnd)) else {
        return;
    };
    let id = unsafe {
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, x, y, 0, hwnd, null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(m);
        id as usize
    };
    if id != 0 {
        let fx = with_app(|a| a.on_menu_command(id)).unwrap_or_default();
        run_fx(fx);
    }
}

// ---------------------------------------------------------------------------
//  Procedure de fenetre (fenetre complete et overlay)
// ---------------------------------------------------------------------------

fn lo(l: LPARAM) -> i32 {
    (l & 0xFFFF) as i16 as i32
}
fn hi(l: LPARAM) -> i32 {
    ((l >> 16) & 0xFFFF) as i16 as i32
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            with_app(|a| {
                if a.view == View::Window && a.hwnd == hwnd {
                    a.paint_window(hdc);
                }
            });
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_MOUSEACTIVATE => {
            // L'overlay ne vole jamais le focus a l'application en cours.
            if with_app(|a| a.view == View::Overlay) == Some(true) {
                return MA_NOACTIVATE as isize;
            }
        }
        WM_SETCURSOR => {
            if (lp & 0xFFFF) as u32 == HTCLIENT {
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                ScreenToClient(hwnd, &mut pt);
                let hand = with_app(|a| {
                    a.slot_at(pt.x as f32, pt.y as f32).is_some()
                        || a.over_gear(pt.x as f32, pt.y as f32)
                });
                if hand == Some(true) {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                    return 1;
                }
            }
        }
        WM_LBUTTONDOWN => {
            let fx = with_app(|a| a.on_lbutton_down(lo(lp), hi(lp))).unwrap_or_default();
            run_fx(fx);
            return 0;
        }
        WM_MOUSEMOVE => {
            let fx = with_app(|a| a.on_mouse_move(lo(lp), hi(lp))).unwrap_or_default();
            run_fx(fx);
            return 0;
        }
        WM_LBUTTONUP => {
            let fx = with_app(|a| a.on_lbutton_up(lo(lp), hi(lp))).unwrap_or_default();
            run_fx(fx);
            return 0;
        }
        WM_CAPTURECHANGED => {
            with_app(|a| {
                if a.press.is_some() && (lp as HWND) != a.hwnd {
                    if a.press.as_ref().is_some_and(|p| p.dragging) {
                        a.update_dock_state();
                        a.save_position();
                    }
                    a.press = None;
                }
            });
        }
        WM_RBUTTONUP => {
            let mut pt = POINT {
                x: lo(lp),
                y: hi(lp),
            };
            ClientToScreen(hwnd, &mut pt);
            run_fx(vec![Fx::Menu(pt.x, pt.y)]);
            return 0;
        }
        WM_KEYDOWN => {
            let fx = with_app(|a| a.on_key(wp as u16)).unwrap_or_default();
            run_fx(fx);
            return 0;
        }
        WM_TIMER => {
            if wp == TIMER_TICK {
                let fx = with_app(|a| a.on_tick()).unwrap_or_default();
                run_fx(fx);
            }
            return 0;
        }
        WM_NOTIFY => {
            let hdr = &*(lp as *const windows_sys::Win32::UI::Controls::NMHDR);
            if hdr.code == TTN_GETDISPINFOW {
                let info = &mut *(lp as *mut NMTTDISPINFOW);
                if let Some(p) = with_app(|a| a.tooltip_text(info.hdr.idFrom)) {
                    info.lpszText = p;
                }
                return 0;
            }
        }
        WM_TRAY => {
            let event = (lp & 0xFFFF) as u32;
            match event {
                WM_LBUTTONDBLCLK => {
                    let fx = with_app(|a| a.recenter()).unwrap_or_default();
                    run_fx(fx);
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    let mut pt = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut pt);
                    run_fx(vec![Fx::Menu(pt.x, pt.y)]);
                }
                // Clic sur la notification.
                NIN_BALLOONUSERCLICK => match with_app(|a| a.balloon_kind) {
                    Some(Notice::Install) => open_windows_update(),
                    Some(Notice::Restart) | Some(Notice::Maintenance) => {
                        run_fx(vec![Fx::UpdatePrompt])
                    }
                    _ => {}
                },
                _ => {}
            }
            return 0;
        }
        WM_DPICHANGED => {
            let dpi = (wp & 0xFFFF) as u32;
            let suggested = &*(lp as *const RECT);
            let fx = with_app(|a| {
                let s = dpi as f32 / 96.0;
                match a.view {
                    View::Window => {
                        let (_, work) = util::monitor_rects(util::monitor_of(hwnd));
                        a.layout_window(s, work.right - work.left);
                        let mut rc = RECT {
                            left: 0,
                            top: 0,
                            right: a.width,
                            bottom: a.height,
                        };
                        AdjustWindowRectEx(&mut rc, window_style(), 0, window_ex_style(&a.cfg));
                        vec![
                            Fx::Move(
                                suggested.left,
                                suggested.top,
                                rc.right - rc.left,
                                rc.bottom - rc.top,
                            ),
                            Fx::ResetTips,
                        ]
                    }
                    View::Overlay => a.check_dpi().unwrap_or_default(),
                }
            })
            .unwrap_or_default();
            // Les info-bulles suivent la nouvelle geometrie.
            run_fx(fx);
            return 0;
        }
        WM_DISPLAYCHANGE => {
            log("WM_DISPLAYCHANGE : configuration d'affichage modifiee");
            with_app(|a| a.guard_next = 0);
            let fx = with_app(|a| {
                if a.view == View::Overlay
                    && !util::point_on_a_monitor(a.ox + a.width / 2, a.oy + a.height / 2)
                    && !util::point_on_a_monitor(a.ox + a.width / 2, a.oy)
                {
                    a.recenter()
                } else {
                    vec![]
                }
            })
            .unwrap_or_default();
            run_fx(fx);
        }
        WM_QUERYENDSESSION => return 1,
        WM_SETTINGCHANGE => {
            // Zone de travail modifiee (barre des taches deplacee, masquee...).
            if wp as u32 == SPI_SETWORKAREA {
                log("zone de travail de l'ecran modifiee");
                with_app(|a| a.guard_next = 0);
            }
        }
        WM_POWERBROADCAST => {
            // Sortie de veille : nouveau releve des mises a jour.
            if wp as u32 == PBT_APMRESUMEAUTOMATIC {
                log("sortie de veille");
                with_app(|a| {
                    a.updates_checked = None;
                    // Verifier la fenetre des boutons des la sortie de veille.
                    a.guard_next = 0;
                });
            }
        }
        WM_CLOSE => {
            log(if with_app(|a| a.view == View::Overlay) == Some(true) {
                "overlay : WM_CLOSE reçu"
            } else {
                "fenêtre : WM_CLOSE reçu"
            });
            run_fx(vec![Fx::Quit]);
            return 0;
        }
        WM_DESTROY => {
            let switching = with_app(|a| {
                KillTimer(hwnd, TIMER_TICK);
                if a.hwnd == hwnd {
                    a.remove_tray();
                }
                a.switching
            })
            .unwrap_or(false);
            log(&format!("WM_DESTROY (bascule={})", switching as i32));
            if !switching {
                PostQuitMessage(0);
            }
            return 0;
        }
        _ => {
            let m = with_app(|a| (a.msgs.show, a.msgs.settings, a.msgs.reload, a.msgs.taskbar));
            if let Some((show, settings, reload, taskbar)) = m {
                if msg == show || msg == settings {
                    let fx = with_app(|a| {
                        if a.view == View::Overlay {
                            a.recenter()
                        } else {
                            vec![]
                        }
                    })
                    .unwrap_or_default();
                    run_fx(fx);
                    if with_app(|a| a.view == View::Window) == Some(true) {
                        ShowWindow(hwnd, SW_RESTORE);
                        SetForegroundWindow(hwnd);
                    }
                    if msg == settings {
                        super::settings::open();
                    }
                    return 0;
                }
                if msg == reload {
                    with_app(|a| {
                        a.user = load_user();
                        a.reload();
                    });
                    rebuild();
                    return 0;
                }
                if msg == taskbar {
                    with_app(|a| {
                        if a.view == View::Overlay {
                            a.tray = false;
                            a.add_tray();
                        }
                    });
                    return 0;
                }
            }
        }
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

/// Touche Maj enfoncee au lancement ?
pub fn shift_held() -> bool {
    unsafe {
        (GetAsyncKeyState(windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT as i32) as u16
            & 0x8000)
            != 0
    }
}

// ---------------------------------------------------------------------------
//  Proposition de redemarrage pour les mises a jour
// ---------------------------------------------------------------------------

const BTN_RESTART: i32 = 1001;
const BTN_LATER: i32 = 1002;
const BTN_MUCH_LATER: i32 = 1003;

/// Boite « Mises a jour Windows en attente » : redemarrer maintenant, ou
/// reporter d'une heure ou de quatre heures.
/// Ouvre Windows Update et rapproche les releves qui suivent.
/// Fenetre « Etat de Windows Update ».
fn diag_open() {
    if super::diagwin::bring_to_front() {
        return;
    }
    let Some((hwnd, view)) = with_app(|a| (a.hwnd, a.diag_view())) else {
        return;
    };
    if super::diagwin::show(hwnd, view) == super::diagwin::Choice::OpenWindowsUpdate {
        open_windows_update();
    }
}

fn open_windows_update() {
    with_app(|a| a.watch_windows_update());
    actions::open_windows_update();
}

const BTN_OPEN_WU: i32 = 1004;
const BTN_DISMISSED: i32 = 1005;

/// Proposition, selon l'etape : installer (etape 1) ou redemarrer (etape 2).
fn update_prompt() {
    use windows_sys::Win32::UI::Controls::{
        TaskDialogIndirect, TASKDIALOGCONFIG, TASKDIALOG_BUTTON, TDF_ALLOW_DIALOG_CANCELLATION,
        TDF_POSITION_RELATIVE_TO_WINDOW, TDF_USE_COMMAND_LINKS, TDF_USE_HICON_MAIN,
    };
    if super::updwin::bring_to_front() {
        return;
    }
    let Some((hwnd, why, view, titles)) = with_app(|a| {
        let titles: Vec<String> = a
            .wua_last
            .as_ref()
            .map(|r| {
                r.available
                    .iter()
                    .filter(|i| i.counts())
                    .map(|i| i.title.clone())
                    .collect()
            })
            .unwrap_or_default();
        (a.hwnd, a.updates_reasons(), a.prompt_view(), titles)
    }) else {
        return;
    };
    let Some(view) = view else {
        return;
    };
    use super::updwin::Kind;
    let secs = util::uptime_secs();
    let mut kind = view.kind;
    let install = kind == Kind::Install;
    log(match kind {
        Kind::Install => "proposition d'installer les mises a jour (etape 1)",
        Kind::Restart => "proposition de redemarrage (etape 2)",
        Kind::Maintenance => "proposition de redemarrage d'entretien",
    });
    // La fenetre peut changer d'etape pendant qu'elle est ouverte (releve
    // arrive entre-temps) : c'est l'etape affichee au moment du clic qui
    // compte.
    let picked = super::updwin::show(hwnd, view).map(|(c, shown)| {
        kind = shown;
        match c {
            super::updwin::Choice::Primary if shown == Kind::Install => BTN_OPEN_WU,
            super::updwin::Choice::Primary => BTN_RESTART,
            super::updwin::Choice::Later => BTN_LATER,
            super::updwin::Choice::MuchLater => BTN_MUCH_LATER,
            super::updwin::Choice::Dismissed => BTN_DISMISSED,
        }
    });
    let choice = match picked {
        Some(c) => c,
        None if kind == Kind::Maintenance => {
            let text = wide(&tf!(
                "Votre PC fonctionne depuis {} sans redémarrage.\n\n\
                 Un redémarrage est conseillé. Redémarrer maintenant ? Les applications \
                 ouvertes seront fermées.\n\n(Non : rappel dans 1 heure.)",
                "Your PC has been running for {} without a restart.\n\n\
                 A restart is recommended. Restart now? Open applications \
                 will be closed.\n\n(No: reminder in 1 hour.)",
                uptime::format_short(secs)
            ));
            let title = wide(t("PANIC — Redémarrage d'entretien", "PANIC — Maintenance restart"));
            let r = unsafe {
                MessageBoxW(
                    hwnd,
                    text.as_ptr(),
                    title.as_ptr(),
                    MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                )
            };
            if r == IDYES {
                BTN_RESTART
            } else {
                BTN_LATER
            }
        }
        None => {
            let title = wide(t("PANIC — Mises à jour Windows", "PANIC — Windows Update"));
            let (main_t, content_t, footer_t, b1_t, b1_id) = if install {
                let mut list = String::new();
                for ti in titles.iter().take(4) {
                    list.push_str(&format!("\n  •  {ti}"));
                }
                if titles.len() > 4 {
                    list.push_str(&tf!("\n  •  … et {} autre(s)", "\n  •  … and {} more", titles.len() - 4));
                }
                (
                    t("Étape 1 sur 2 : installer les mises à jour Windows", "Step 1 of 2: install the Windows updates").to_string(),
                    tf!(
                        "Des mises à jour sont prêtes pour votre PC. Pour les installer :\n\n\
                 1.  Cliquez ci-dessous sur « Ouvrir Windows Update ».\n\
                 2.  Dans la fenêtre qui s'ouvre, cliquez sur « Télécharger et installer » \
                 (ou « Installer tout »). Vous pouvez continuer à travailler pendant ce temps.\n\
                 3.  Quand c'est terminé, PANIC vous proposera de redémarrer : ce sera \
                 l'étape 2.{}",
                        "Updates are ready for your PC. To install them:\n\n\
                 1.  Click \"Open Windows Update\" below.\n\
                 2.  In the window that opens, click \"Download & install\" \
                 (or \"Install all\"). You can keep working meanwhile.\n\
                 3.  When it is done, PANIC will offer to restart: that is \
                 step 2.{}",
                        if list.is_empty() {
                            String::new()
                        } else {
                            tf!("\n\nÀ installer :{list}", "\n\nTo install:{list}")
                        }
                    ),
                    t("Le bouton bleu seul n'installe pas ces mises à jour : il faut d'abord passer \
             par Windows Update.", "The blue button alone does not install these updates: go through \
             Windows Update first.")
                        .to_string(),
                    t("Ouvrir Windows Update\nPour télécharger et installer les mises à jour.", "Open Windows Update\nTo download and install the updates.")
                        .to_string(),
                    BTN_OPEN_WU,
                )
            } else {
                (
            t("Étape 2 sur 2 : redémarrer le PC pour finaliser les mises à jour", "Step 2 of 2: restart the PC to finish the updates").to_string(),
            tf!(
                "Les mises à jour sont installées. Elles ne seront terminées qu'après un vrai \
                 redémarrage du PC — éteindre puis rallumer ne suffit pas, à cause du démarrage \
                 rapide de Windows.\n\nPC redémarré depuis : {}.",
                "The updates are installed. They will only be finished after a real \
                 restart of the PC — shutting down and switching on again is not enough, because of \
                 Windows fast startup.\n\nPC restarted: {} ago.",
                uptime::format(util::uptime_secs())
            ),
            tf!("Détecté : {why}", "Detected: {why}"),
            t("Redémarrer maintenant\nLes applications ouvertes seront fermées : enregistrez \
             d'abord votre travail.", "Restart now\nOpen applications will be closed: save \
             your work first.")
                .to_string(),
            BTN_RESTART,
        )
            };
            let main = wide(&main_t);
            let content = wide(&content_t);
            let footer = wide(&footer_t);
            let b1 = wide(&b1_t);
            let b2 = wide(t("Me le rappeler dans 1 heure", "Remind me in 1 hour"));
            let b3 = wide(t("Me le rappeler dans 4 heures", "Remind me in 4 hours"));
            let buttons = [
                TASKDIALOG_BUTTON {
                    nButtonID: b1_id,
                    pszButtonText: b1.as_ptr(),
                },
                TASKDIALOG_BUTTON {
                    nButtonID: BTN_LATER,
                    pszButtonText: b2.as_ptr(),
                },
                TASKDIALOG_BUTTON {
                    nButtonID: BTN_MUCH_LATER,
                    pszButtonText: b3.as_ptr(),
                },
            ];
            let mut cfg: TASKDIALOGCONFIG = unsafe { std::mem::zeroed() };
            cfg.cbSize = std::mem::size_of::<TASKDIALOGCONFIG>() as u32;
            cfg.hwndParent = hwnd;
            cfg.dwFlags = TDF_USE_COMMAND_LINKS
                | TDF_ALLOW_DIALOG_CANCELLATION
                | TDF_POSITION_RELATIVE_TO_WINDOW
                | TDF_USE_HICON_MAIN;
            cfg.pszWindowTitle = title.as_ptr();
            cfg.Anonymous1.hMainIcon = load_icon(unsafe { GetSystemMetrics(SM_CXICON) });
            cfg.pszMainInstruction = main.as_ptr();
            cfg.pszContent = content.as_ptr();
            cfg.cButtons = buttons.len() as u32;
            cfg.pButtons = buttons.as_ptr();
            // Installer ne ferme rien : c'est le choix par defaut. Redemarrer ferme
            // les applications : le defaut reste « plus tard ».
            cfg.nDefaultButton = if install { BTN_OPEN_WU } else { BTN_LATER };
            cfg.pszFooter = footer.as_ptr();
            let mut choice = 0i32;
            let hr = unsafe { TaskDialogIndirect(&cfg, &mut choice, null_mut(), null_mut()) };
            if hr != 0 {
                // Controles communs v6 indisponibles : simple question Oui/Non.
                let text = wide(if install {
                    t("Des mises à jour Windows sont à installer.\n\n\
             Ouvrir Windows Update maintenant ? Cliquez ensuite sur « Télécharger et \
             installer ».\n\n(Non : rappel dans 1 heure.)",
             "Windows updates are waiting to be installed.\n\n\
             Open Windows Update now? Then click \"Download & \
             install\".\n\n(No: reminder in 1 hour.)")
                } else {
                    t("Les mises à jour Windows sont installées et attendent un redémarrage.\n\n\
             Redémarrer maintenant ? Les applications ouvertes seront fermées.\n\n\
             (Non : rappel dans 1 heure.)",
             "The Windows updates are installed and waiting for a restart.\n\n\
             Restart now? Open applications will be closed.\n\n\
             (No: reminder in 1 hour.)")
                });
                let r = unsafe {
                    MessageBoxW(
                        hwnd,
                        text.as_ptr(),
                        title.as_ptr(),
                        MB_YESNO | MB_ICONQUESTION | if install { 0 } else { MB_DEFBUTTON2 },
                    )
                };
                choice = if r == IDYES { b1_id } else { BTN_LATER };
            }
            choice
        }
    };
    match choice {
        // Fermee par PANIC : plus rien a faire, aucun rappel.
        BTN_DISMISSED => {}
        BTN_OPEN_WU => {
            log("mises a jour : ouverture de Windows Update demandee par l'utilisateur");
            open_windows_update();
        }
        BTN_RESTART => {
            log("mises a jour : redemarrage demande par l'utilisateur");
            sound::stop();
            if let Err(e) = actions::power(true) {
                util::message(hwnd, util::app_title(), &e, Icon::Error);
            }
        }
        BTN_MUCH_LATER => {
            with_app(|a| {
                if kind == Kind::Maintenance {
                    a.snooze_maintenance(updates::SNOOZE_LONG_MS)
                } else {
                    a.snooze_updates(updates::SNOOZE_LONG_MS)
                }
            });
        }
        // Plus tard, Echap ou fermeture : rappel dans une heure.
        _ => {
            with_app(|a| {
                if kind == Kind::Maintenance {
                    a.snooze_maintenance(updates::SNOOZE_SHORT_MS)
                } else {
                    a.snooze_updates(updates::SNOOZE_SHORT_MS)
                }
            });
        }
    }
}
