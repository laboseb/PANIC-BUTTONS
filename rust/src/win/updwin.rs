//! Fenetre « PANIC — Mises a jour Windows » : la proposition de l'etape 1
//! (installer) ou de l'etape 2 (redemarrer), dessinee en GDI+.
//!
//! Une boite de dialogue standard ne sait ni grossir ni mettre en gras une
//! partie du texte : or la liste des mises a jour doit se lire d'un coup
//! d'oeil. On dessine donc tout : en-tete, liste numerotee (systeme en gras
//! et en grand, puis, sous un double trait, les pilotes), mode d'emploi,
//! gros bouton d'action et deux boutons de report.
//!
//! La fenetre est modale : la fenetre de PANIC est desactivee le temps de
//! la reponse. Entree valide le bouton qui a le focus, Tab passe au suivant,
//! Echap reporte d'une heure.

use panic_core::i18n::t;
use panic_core::tf;
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, EndPaint, InvalidateRect, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetKeyState, IsWindowEnabled, VK_ESCAPE, VK_RETURN, VK_SHIFT, VK_SPACE, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use panic_core::arm::Phase;
use panic_core::config::{GreenAction, Guard};
use panic_core::geom::ButtonKind;
use panic_core::updates::{size_label, Item};

use super::app;
use super::draw::{self, ButtonView};
use super::gdip::{
    argb, Brush, Canvas, Font, Path, Pen, FONT_BOLD, FONT_BOLD_ITALIC, FONT_REGULAR,
};
use super::util::{self, wide};

const CLASS: &str = "PanicUpdatesWnd";

const WHITE: u32 = argb(255, 255, 255, 255);
const INK: u32 = argb(255, 17, 17, 17);
const TEXT: u32 = argb(255, 51, 51, 51);
const SOFT: u32 = argb(255, 102, 102, 102);
const BLUE: u32 = argb(255, 27, 78, 155);
const BLUE_HOT: u32 = argb(255, 38, 98, 190);
const ORANGE: u32 = argb(255, 255, 154, 26);
const STEP: u32 = argb(255, 255, 176, 40);
const SKY: u32 = argb(255, 127, 196, 255);
const NUM_BLUE: u32 = argb(255, 47, 127, 209);
const GREY: u32 = argb(255, 138, 146, 158);
const LINE: u32 = argb(255, 232, 235, 239);
const RED: u32 = argb(255, 198, 40, 40);
const GREEN: u32 = argb(255, 46, 125, 50);
const TAG_GREY: u32 = argb(255, 117, 117, 117);
const PANEL_TOP: u32 = argb(255, 46, 51, 61);
const PANEL_BOTTOM: u32 = argb(255, 26, 29, 35);

/// Reponse de l'utilisateur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// « Ouvrir Windows Update » (etape 1) ou « Redemarrer maintenant » (etape 2).
    Primary,
    /// Me le rappeler dans 1 heure (aussi : Echap, fermeture).
    Later,
    /// Me le rappeler dans 4 heures.
    MuchLater,
    /// Fermee par PANIC : il n'y a plus rien a faire.
    Dismissed,
}

/// Quelle proposition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Mises a jour, etape 1 : installer depuis Windows Update.
    Install,
    /// Mises a jour, etape 2 : redemarrer pour les finaliser.
    Restart,
    /// Redemarrage d'entretien : le PC tourne depuis trop longtemps.
    Maintenance,
}

/// Ce qu'il faut montrer.
pub struct View {
    pub kind: Kind,
    /// Pastille dessinee sur le bouton de l'en-tete.
    pub badge: draw::Badge,
    /// Temps de fonctionnement, en clair (« 9 jours 4 h »).
    pub uptime: String,
    /// Seuil d'entretien, en clair (« 5 jours »), vide si desactive.
    pub threshold: String,
    /// Etape 2 : le seuil d'entretien est aussi depasse.
    pub overdue: bool,
    /// Mises a jour du systeme, deja ordonnees (`updates::arrange`).
    pub system: Vec<Item>,
    /// Pilotes, deja ordonnes.
    pub drivers: Vec<Item>,
    /// Etape 2 : installees depuis le demarrage, en attente du redemarrage.
    pub installed: Vec<String>,
    /// Etape 2 : signaux qui ont declenche la proposition.
    pub why: String,
    /// Pied de fenetre (compteur, fraicheur du releve).
    pub footer: String,
}

struct State {
    view: View,
    /// Lignes affichees au plus (systeme, pilotes) : reduites si l'ecran est petit.
    max_sys: usize,
    max_drv: usize,
    buttons: [(f32, f32, f32, f32); 3],
    hover: Option<usize>,
    focus: usize,
}

thread_local! {
    static ST: RefCell<Option<State>> = const { RefCell::new(None) };
    static RESULT: Cell<Option<Choice>> = const { Cell::new(None) };
    static OPEN: Cell<HWND> = const { Cell::new(null_mut()) };
    static DONE: Cell<bool> = const { Cell::new(false) };
    /// Etape affichee au moment de la fermeture.
    static LAST_KIND: Cell<Option<Kind>> = const { Cell::new(None) };
}

fn with_st<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    ST.with(|c| match c.try_borrow_mut() {
        Ok(mut g) => g.as_mut().map(f),
        Err(_) => None,
    })
}

/// La fenetre est-elle ouverte ?
pub fn is_open() -> bool {
    !OPEN.with(|c| c.get()).is_null()
}

/// Remplace le contenu de la fenetre ouverte (nouveau releve) et ajuste sa
/// hauteur.
pub fn replace(view: View) {
    let h = OPEN.with(|c| c.get());
    if h.is_null() {
        return;
    }
    let s = scale_of(h);
    let (cw, _) = client(h);
    let ch = with_st(|st| {
        st.view = view;
        st.hover = None;
        measure(st, cw, s)
    });
    if let Some(ch) = ch {
        let mut wr: RECT = unsafe { std::mem::zeroed() };
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: cw,
            bottom: ch,
        };
        unsafe {
            GetWindowRect(h, &mut wr);
            AdjustWindowRectEx(&mut rc, STYLE, 0, EX_STYLE);
            let mon = util::monitor_of(h);
            let (_, work) = util::monitor_rects(mon);
            let max_h = ((work.bottom - work.top) as f32 * 0.92) as i32;
            let wh = (rc.bottom - rc.top).min(max_h);
            let top = wr.top.min(work.bottom - wh).max(work.top);
            SetWindowPos(
                h,
                null_mut(),
                wr.left,
                top,
                wr.right - wr.left,
                wh,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            InvalidateRect(h, null(), 0);
        }
    }
}

/// Ferme la fenetre sans choix (rien a faire : le PC est a jour).
pub fn dismiss() {
    let h = OPEN.with(|c| c.get());
    if !h.is_null() {
        RESULT.with(|c| c.set(Some(Choice::Dismissed)));
        unsafe { DestroyWindow(h) };
    }
}

/// La fenetre est-elle deja affichee ? (on la ramene alors au premier plan)
pub fn bring_to_front() -> bool {
    let h = OPEN.with(|c| c.get());
    if h.is_null() {
        return false;
    }
    unsafe { SetForegroundWindow(h) };
    true
}

fn register() {
    unsafe {
        let n = wide(CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(proc_),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: GetModuleHandleW(null()),
            hIcon: app::load_icon(GetSystemMetrics(SM_CXICON)),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: n.as_ptr(),
            hIconSm: app::load_icon(GetSystemMetrics(SM_CXSMICON)),
        };
        // Deja enregistree : sans consequence.
        RegisterClassExW(&wc);
    }
}

/// Affiche la fenetre et attend la reponse. `None` : la fenetre n'a pas pu
/// etre creee (l'appelant se rabat sur une boite standard).
pub fn show(owner: HWND, view: View) -> Option<(Choice, Kind)> {
    register();
    let mon = if owner.is_null() {
        util::primary_monitor()
    } else {
        util::monitor_of(owner)
    };
    let (_, work) = util::monitor_rects(mon);
    let s = util::monitor_scale(mon);
    let cw = ((700.0 * s) as i32).min(work.right - work.left - (40.0 * s) as i32);
    let max_h = ((work.bottom - work.top) as f32 * 0.92) as i32;

    // Hauteur : on mesure, et on reduit la liste si l'ecran est trop petit.
    let mut st = State {
        view,
        max_sys: 8,
        max_drv: 6,
        buttons: [(0.0, 0.0, 0.0, 0.0); 3],
        hover: None,
        focus: 0,
    };
    let frame = |ch: i32| -> (i32, i32) {
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: cw,
            bottom: ch,
        };
        unsafe { AdjustWindowRectEx(&mut rc, STYLE, 0, EX_STYLE) };
        (rc.right - rc.left, rc.bottom - rc.top)
    };
    let ch = loop {
        let ch = measure(&st, cw, s);
        let (_, wh) = frame(ch);
        if wh <= max_h || (st.max_sys <= 2 && st.max_drv <= 1) {
            break ch.min(max_h);
        }
        if st.max_drv > 1 {
            st.max_drv -= 1;
        } else {
            st.max_sys -= 1;
        }
    };
    // Etape 1 : le bouton d'action a le focus (il ne ferme rien). Etape 2 :
    // redemarrer ferme les applications, le focus va sur « plus tard ».
    st.focus = if st.view.kind == Kind::Install { 0 } else { 1 };
    let (ww, wh) = frame(ch);

    ST.with(|c| *c.borrow_mut() = Some(st));
    RESULT.with(|c| c.set(None));
    DONE.with(|c| c.set(false));

    let cls = wide(CLASS);
    let title = wide(t("PANIC — Mises à jour Windows", "PANIC — Windows Update"));
    let hwnd = unsafe {
        CreateWindowExW(
            EX_STYLE,
            cls.as_ptr(),
            title.as_ptr(),
            STYLE,
            (work.left + work.right - ww) / 2,
            (work.top + work.bottom - wh) / 2,
            ww,
            wh,
            owner,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        )
    };
    if hwnd.is_null() {
        ST.with(|c| *c.borrow_mut() = None);
        return None;
    }
    OPEN.with(|c| c.set(hwnd));
    let owner_enabled = !owner.is_null() && unsafe { IsWindowEnabled(owner) } != 0;
    unsafe {
        if owner_enabled {
            EnableWindow(owner, 0);
        }
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(hwnd);
    }

    // Boucle modale.
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while !DONE.with(|c| c.get()) {
        let r = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if r == 0 {
            // WM_QUIT : on le rend a la boucle principale.
            unsafe {
                if IsWindow(hwnd) != 0 {
                    DestroyWindow(hwnd);
                }
                PostQuitMessage(msg.wParam as i32);
            }
            break;
        }
        if r == -1 {
            break;
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    unsafe {
        if owner_enabled {
            EnableWindow(owner, 1);
        }
    }
    let kind = LAST_KIND.with(|c| c.get()).unwrap_or(Kind::Install);
    Some((RESULT.with(|c| c.get()).unwrap_or(Choice::Later), kind))
}

const STYLE: u32 = WS_POPUP | WS_CAPTION | WS_SYSMENU;
const EX_STYLE: u32 = WS_EX_DLGMODALFRAME | WS_EX_TOPMOST;

fn finish(hwnd: HWND, choice: Choice) {
    RESULT.with(|c| c.set(Some(choice)));
    unsafe { DestroyWindow(hwnd) };
}

fn scale_of(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        1.0
    } else {
        dpi as f32 / 96.0
    }
}

fn client(hwnd: HWND) -> (i32, i32) {
    let mut rc: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(hwnd, &mut rc) };
    (rc.right - rc.left, rc.bottom - rc.top)
}

fn measure(st: &State, cw: i32, s: f32) -> i32 {
    let Some(c) = Canvas::new(cw, 1, false) else {
        return (600.0 * s) as i32;
    };
    let (h, _) = render(&c, st, cw as f32, s);
    h.ceil() as i32
}

// ---------------------------------------------------------------------------
//  Dessin
// ---------------------------------------------------------------------------

struct Fonts {
    step: Font,
    h1: Font,
    intro: Font,
    sec: Font,
    pill: Font,
    num: Font,
    num_small: Font,
    os: Font,
    meta: Font,
    tag: Font,
    drv: Font,
    body: Font,
    body_bold: Font,
    btn: Font,
    btn_sub: Font,
    btn2: Font,
    foot: Font,
}

impl Fonts {
    fn new(s: f32) -> Fonts {
        Fonts {
            step: Font::new(13.0 * s, FONT_BOLD),
            h1: Font::new(22.0 * s, FONT_BOLD),
            intro: Font::new(14.0 * s, FONT_REGULAR),
            sec: Font::new(13.0 * s, FONT_BOLD),
            pill: Font::new(11.5 * s, FONT_BOLD),
            num: Font::new(15.0 * s, FONT_BOLD),
            num_small: Font::new(13.0 * s, FONT_BOLD),
            os: Font::new(16.5 * s, FONT_BOLD),
            meta: Font::new(12.5 * s, FONT_REGULAR),
            tag: Font::new(10.5 * s, FONT_BOLD),
            drv: Font::new(14.0 * s, FONT_REGULAR),
            body: Font::new(14.0 * s, FONT_REGULAR),
            body_bold: Font::new(14.0 * s, FONT_BOLD),
            btn: Font::new(17.0 * s, FONT_BOLD),
            btn_sub: Font::new(12.5 * s, FONT_REGULAR),
            btn2: Font::new(14.0 * s, FONT_REGULAR),
            foot: Font::new(12.0 * s, FONT_REGULAR),
        }
    }
}

fn round_rect(c: &Canvas, b: &Brush, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let p = Path::new();
    p.round_rect(x, y, w, h, r);
    c.fill_path(b, &p);
}

fn round_outline(c: &Canvas, pen: &Pen, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let p = Path::new();
    p.round_rect(x, y, w, h, r);
    c.draw_path(pen, &p);
}

/// Etiquette coloree (« SÉCURITÉ ») ; renvoie sa largeur.
fn tag(c: &Canvas, f: &Font, text: &str, color: u32, x: f32, y: f32, s: f32) -> f32 {
    let w = c.measure(text, f) + 12.0 * s;
    let h = 17.0 * s;
    round_rect(c, &Brush::solid(color), x, y, w, h, 3.0 * s);
    c.text(text, f, WHITE, x, y, w, h, true);
    w + 6.0 * s
}

/// Pastille numerotee.
fn number(c: &Canvas, f: &Font, n: usize, cx: f32, cy: f32, r: f32, color: u32) {
    c.fill_circle(&Brush::solid(color), cx, cy, r);
    c.text(
        &n.to_string(),
        f,
        WHITE,
        cx - r,
        cy - r,
        2.0 * r,
        2.0 * r,
        true,
    );
}

/// Titre de section avec son compteur ; renvoie la hauteur.
fn section(
    c: &Canvas,
    f: &Fonts,
    text: &str,
    count: usize,
    color: u32,
    x: f32,
    y: f32,
    s: f32,
) -> f32 {
    let h = 22.0 * s;
    c.text(text, &f.sec, color, x, y, 2000.0, h, false);
    let w = c.measure(text, &f.sec);
    let label = count.to_string();
    let pw = c.measure(&label, &f.pill) + 14.0 * s;
    let px = x + w + 8.0 * s;
    let py = y + (h - 17.0 * s) / 2.0;
    round_rect(c, &Brush::solid(color), px, py, pw, 17.0 * s, 8.5 * s);
    c.text(&label, &f.pill, WHITE, px, py, pw, 17.0 * s, true);
    h + 6.0 * s
}

/// Dessine tout ; renvoie la hauteur totale et les rectangles des boutons
/// (action, 1 heure, 4 heures).
fn render(c: &Canvas, st: &State, w: f32, s: f32) -> (f32, [(f32, f32, f32, f32); 3]) {
    let v = &st.view;
    let f = Fonts::new(s);
    let pad = 22.0 * s;
    let inner = w - 2.0 * pad;

    c.clear(WHITE);

    // --- en-tete -------------------------------------------------------
    let band = 7.0 * s;
    draw::hazard(c, 0.0, w, band, s);
    let head_h = 84.0 * s;
    c.fill_rect(
        &Brush::linear(0.0, band, w, head_h, PANEL_TOP, PANEL_BOTTOM, true),
        0.0,
        band,
        w,
        head_h,
    );
    let r = 25.0 * s;
    let logo = ButtonView {
        kind: ButtonKind::Reboot,
        cx: pad + r + 2.0 * s,
        cy: band + head_h / 2.0,
        r,
        guard: Guard::None,
        protected: false,
        phase: Phase::Closed,
        open: 0.0,
        remaining: 0.0,
        since_armed: None,
        hit: (0.5, 0.5),
        green: GreenAction::Menu,
        ring: false,
        focused: false,
        badge: v.badge,
    };
    draw::button(c, &logo);
    let tx = pad + 2.0 * r + 22.0 * s;
    let (step, h1, step_color) = match v.kind {
        Kind::Restart => (t("ÉTAPE 2 SUR 2", "STEP 2 OF 2"), t("Redémarrez le PC pour terminer", "Restart the PC to finish"), STEP),
        Kind::Install => (t("ÉTAPE 1 SUR 2", "STEP 1 OF 2"), t("Des mises à jour sont à installer", "Updates are waiting to be installed"), STEP),
        Kind::Maintenance => (t("ENTRETIEN DU PC", "PC MAINTENANCE"), t("Un redémarrage est conseillé", "A restart is recommended"), SKY),
    };
    c.text(
        step,
        &f.step,
        step_color,
        tx,
        band + 17.0 * s,
        w - tx - pad,
        20.0 * s,
        false,
    );
    c.text(
        h1,
        &f.h1,
        WHITE,
        tx,
        band + 37.0 * s,
        w - tx - pad,
        32.0 * s,
        false,
    );

    let mut y = band + head_h + 16.0 * s;

    // --- introduction --------------------------------------------------
    if v.kind == Kind::Maintenance {
        return render_maintenance(c, st, &f, w, s, y);
    }
    let intro = if v.kind == Kind::Restart {
        let mut out = String::from(t(
            "Les mises à jour sont installées. Elles ne seront terminées qu'après un vrai redémarrage du PC.",
            "The updates are installed. They will only be finished after a real restart of the PC.",
        ));
        if v.overdue {
            out.push_str(&tf!(
                " Votre PC tourne aussi depuis {} sans redémarrage : ce sera l'occasion de le relancer.",
                " Your PC has also been running for {} without a restart: a good time to restart it.",
                v.uptime
            ));
        }
        out
    } else {
        t("Windows a préparé ces mises à jour pour votre PC. Un redémarrage seul ne les installe pas.",
          "Windows has prepared these updates for your PC. A restart alone does not install them.")
            .to_string()
    };
    y += c.paragraph(&intro, &f.intro, TEXT, pad, y, inner, false) + 12.0 * s;

    let mut n = 0usize;

    // --- liste du systeme ------------------------------------------------
    let text_x = pad + 44.0 * s;
    let text_w = w - text_x - pad;
    if v.kind == Kind::Restart {
        if !v.installed.is_empty() {
            y += section(
                c,
                &f,
                t("INSTALLÉES — EN ATTENTE DU REDÉMARRAGE", "INSTALLED — WAITING FOR THE RESTART"),
                v.installed.len(),
                BLUE,
                pad,
                y,
                s,
            );
            for title in v.installed.iter().take(st.max_sys) {
                n += 1;
                let top = y + 7.0 * s;
                number(
                    c,
                    &f.num,
                    n,
                    pad + 15.0 * s,
                    top + 15.0 * s,
                    15.0 * s,
                    ORANGE,
                );
                let th = c.paragraph(title, &f.os, INK, text_x, top, text_w, false);
                let ty = top + th + 4.0 * s;
                tag(c, &f.tag, t("INSTALLÉE", "INSTALLED"), GREEN, text_x, ty, s);
                let bottom = (ty + 17.0 * s).max(top + 30.0 * s) + 8.0 * s;
                c.line(&Pen::new(LINE, s), pad, bottom, w - pad, bottom);
                y = bottom + 1.0;
            }
            y = more(c, &f, v.installed.len(), st.max_sys, text_x, y, s);
        } else {
            let msg = tf!(
                "Windows signale que des mises à jour attendent le redémarrage ({}).",
                "Windows reports updates waiting for the restart ({}).",
                v.why
            );
            y += c.paragraph(&msg, &f.body, TEXT, pad, y, inner, false) + 6.0 * s;
        }
    } else if !v.system.is_empty() {
        y += section(
            c,
            &f,
            t("MISES À JOUR DU SYSTÈME WINDOWS", "WINDOWS SYSTEM UPDATES"),
            v.system.len(),
            BLUE,
            pad,
            y,
            s,
        );
        for it in v.system.iter().take(st.max_sys) {
            n += 1;
            let top = y + 7.0 * s;
            number(
                c,
                &f.num,
                n,
                pad + 15.0 * s,
                top + 15.0 * s,
                15.0 * s,
                ORANGE,
            );
            let th = c.paragraph(&it.title, &f.os, INK, text_x, top, text_w, false);
            let ty = top + th + 4.0 * s;
            let mut x = text_x;
            if it.cumulative() {
                x += tag(c, &f.tag, t("CUMULATIVE", "CUMULATIVE"), BLUE, x, ty, s);
            } else if it.security {
                x += tag(c, &f.tag, t("SÉCURITÉ", "SECURITY"), RED, x, ty, s);
            }
            x += if it.downloaded {
                tag(c, &f.tag, t("TÉLÉCHARGÉE", "DOWNLOADED"), GREEN, x, ty, s)
            } else {
                tag(c, &f.tag, t("À TÉLÉCHARGER", "TO DOWNLOAD"), TAG_GREY, x, ty, s)
            };
            c.text(
                &size_label(it.size),
                &f.meta,
                SOFT,
                x,
                ty,
                200.0 * s,
                17.0 * s,
                false,
            );
            let bottom = (ty + 17.0 * s).max(top + 30.0 * s) + 8.0 * s;
            c.line(&Pen::new(LINE, s), pad, bottom, w - pad, bottom);
            y = bottom + 1.0;
        }
        y = more(c, &f, v.system.len(), st.max_sys, text_x, y, s);
    }

    // --- pilotes, sous un double trait ---------------------------------
    if !v.drivers.is_empty() {
        y += 10.0 * s;
        let pen = Pen::new(GREY, (1.2 * s).max(1.0));
        c.line(&pen, pad, y, w - pad, y);
        c.line(&pen, pad, y + 3.5 * s, w - pad, y + 3.5 * s);
        y += 14.0 * s;
        let optional_only = v.drivers.iter().all(|d| d.optional);
        let label = if optional_only {
            t("PILOTES — MISES À JOUR FACULTATIVES", "DRIVERS — OPTIONAL UPDATES")
        } else {
            t("PILOTES DE PÉRIPHÉRIQUES", "DEVICE DRIVERS")
        };
        y += section(c, &f, label, v.drivers.len(), GREY, pad, y, s);
        let dx = pad + 40.0 * s;
        let dw = w - dx - pad;
        for it in v.drivers.iter().take(st.max_drv) {
            n += 1;
            let top = y + 6.0 * s;
            number(
                c,
                &f.num_small,
                n,
                pad + 13.0 * s,
                top + 13.0 * s,
                13.0 * s,
                GREY,
            );
            let th = c.paragraph(&it.title, &f.drv, TEXT, dx, top, dw, false);
            let mut meta = if it.optional {
                t("Facultatif · à installer seulement si besoin", "Optional · install only if needed").to_string()
            } else {
                t("Installé par Windows avec les autres mises à jour", "Installed by Windows with the other updates").to_string()
            };
            let size = size_label(it.size);
            if !size.is_empty() {
                meta.push_str(" · ");
                meta.push_str(&size);
            }
            let my = top + th + 1.0 * s;
            c.text(&meta, &f.meta, SOFT, dx, my, dw, 17.0 * s, false);
            let bottom = (my + 17.0 * s).max(top + 26.0 * s) + 6.0 * s;
            c.line(&Pen::new(LINE, s), pad, bottom, w - pad, bottom);
            y = bottom + 1.0;
        }
        y = more(c, &f, v.drivers.len(), st.max_drv, dx, y, s);
        if v.drivers.iter().any(|d| d.optional) {
            y += 8.0 * s;
            let note = t("Les pilotes facultatifs se trouvent dans Windows Update > Options avancées > \
                        Mises à jour facultatives. À eux seuls, ils ne déclenchent ni pastille ni rappel.",
                        "Optional drivers are in Windows Update > Advanced options > Optional updates. \
                        On their own, they trigger neither badge nor reminder.");
            let nx = pad + 13.0 * s;
            let nh = c.measure_block(note, &f.meta, inner - 20.0 * s);
            c.fill_rect(
                &Brush::solid(argb(255, 245, 247, 250)),
                pad,
                y,
                inner,
                nh + 12.0 * s,
            );
            c.fill_rect(&Brush::solid(GREY), pad, y, 3.0 * s, nh + 12.0 * s);
            c.paragraph(
                note,
                &f.meta,
                argb(255, 85, 85, 85),
                nx,
                y + 6.0 * s,
                inner - 20.0 * s,
                false,
            );
            y += nh + 12.0 * s;
        }
    }

    // --- mode d'emploi -------------------------------------------------
    y += 14.0 * s;
    c.text(
        t("Comment faire", "How to do it"),
        &f.body_bold,
        INK,
        pad,
        y,
        inner,
        20.0 * s,
        false,
    );
    y += 21.0 * s;
    let how = if v.kind == Kind::Restart {
        t("Enregistrez votre travail, puis cliquez sur « Redémarrer maintenant ». Éteindre puis \
         rallumer ne suffit pas, à cause du démarrage rapide de Windows.",
         "Save your work, then click \"Restart now\". Shutting down and switching on again \
         is not enough, because of Windows fast startup.")
    } else {
        t("Cliquez sur « Ouvrir Windows Update », puis sur « Télécharger et installer » (ou « Installer \
         tout »). Vous pouvez continuer à travailler. Quand ce sera fini, PANIC vous proposera de \
         redémarrer : ce sera l'étape 2.",
         "Click \"Open Windows Update\", then \"Download & install\" (or \"Install \
         all\"). You can keep working. When it is done, PANIC will offer to \
         restart: that is step 2.")
    };
    y += c.paragraph(how, &f.body, TEXT, pad, y, inner, false) + 14.0 * s;

    buttons_and_footer(c, st, &f, w, s, y)
}

/// Corps de la proposition d'entretien (sous l'en-tete).
fn render_maintenance(
    c: &Canvas,
    st: &State,
    f: &Fonts,
    w: f32,
    s: f32,
    mut y: f32,
) -> (f32, [(f32, f32, f32, f32); 3]) {
    let v = &st.view;
    let pad = 22.0 * s;
    let inner = w - 2.0 * pad;

    // Encadre : depuis combien de temps.
    let bh = 54.0 * s;
    round_rect(
        c,
        &Brush::solid(argb(255, 255, 244, 242)),
        pad,
        y,
        inner,
        bh,
        6.0 * s,
    );
    round_outline(
        c,
        &Pen::new(argb(255, 243, 201, 194), s),
        pad,
        y,
        inner,
        bh,
        6.0 * s,
    );
    c.text(
        t("Votre PC fonctionne sans redémarrage depuis", "Your PC has been running without a restart for"),
        &f.intro,
        TEXT,
        pad + 16.0 * s,
        y,
        inner,
        bh,
        false,
    );
    let big = Font::new(26.0 * s, FONT_BOLD);
    let tw = c.measure(&v.uptime, &big);
    c.text(
        &v.uptime,
        &big,
        RED,
        pad + inner - tw - 18.0 * s,
        y,
        tw + 8.0 * s,
        bh,
        false,
    );
    y += bh + 14.0 * s;

    let intro = tf!(
        "Seuil conseillé : {} (Microsoft recommande de redémarrer au moins une fois par semaine). \
         Un redémarrage :",
        "Recommended threshold: {} (Microsoft recommends restarting at least once a week). \
         A restart:",
        v.threshold
    );
    y += c.paragraph(&intro, &f.intro, TEXT, pad, y, inner, false) + 6.0 * s;

    // Trois raisons, numerotees. La premiere contient une image, en italique
    // et entre guillemets : tout n'est pas efface.
    let text_x = pad + 44.0 * s;
    let text_w = w - text_x - pad;
    let reason = Font::new(15.5 * s, FONT_BOLD);
    let reason_it = Font::new(15.5 * s, FONT_BOLD_ITALIC);
    let rows: [(&str, &str, &str); 3] = [
        (
            t("libère la mémoire et ", "frees the memory and "),
            t("« relance Windows à neuf »", "\"starts Windows afresh\""),
            t("C'est une image : vos documents, fichiers et réglages sont conservés.", "A figure of speech: your documents, files and settings are kept."),
        ),
        (
            t("redémarre les applications, services et pilotes qui se dégradent avec le temps", "restarts the applications, services and drivers that degrade over time"),
            "",
            "",
        ),
        (
            t("termine les installations qui attendent un redémarrage", "finishes installations waiting for a restart"),
            "",
            "",
        ),
    ];
    for (i, (a, it, sub)) in rows.iter().enumerate() {
        let top = y + 7.0 * s;
        number(
            c,
            &f.num,
            i + 1,
            pad + 15.0 * s,
            top + 15.0 * s,
            15.0 * s,
            NUM_BLUE,
        );
        let line_h = 22.0 * s;
        let mut th;
        if it.is_empty() {
            th = c.paragraph(a, &reason, INK, text_x, top + 3.0 * s, text_w, false);
        } else {
            let aw = c.measure(a, &reason);
            let iw = c.measure(it, &reason_it);
            if aw + iw <= text_w {
                c.text(
                    a,
                    &reason,
                    INK,
                    text_x,
                    top + 3.0 * s,
                    aw + 4.0 * s,
                    line_h,
                    false,
                );
                c.text(
                    it,
                    &reason_it,
                    INK,
                    text_x + aw,
                    top + 3.0 * s,
                    iw + 8.0 * s,
                    line_h,
                    false,
                );
                th = line_h;
            } else {
                th = c.paragraph(a, &reason, INK, text_x, top + 3.0 * s, text_w, false);
                c.text(
                    it,
                    &reason_it,
                    INK,
                    text_x,
                    top + 3.0 * s + th,
                    text_w,
                    line_h,
                    false,
                );
                th += line_h;
            }
        }
        if !sub.is_empty() {
            th += c.paragraph(
                sub,
                &f.meta,
                SOFT,
                text_x,
                top + 5.0 * s + th,
                text_w,
                false,
            ) + 2.0 * s;
        }
        let bottom = (top + 3.0 * s + th).max(top + 30.0 * s) + 8.0 * s;
        c.line(&Pen::new(LINE, s), pad, bottom, w - pad, bottom);
        y = bottom + 1.0;
    }

    // Demarrage rapide.
    y += 10.0 * s;
    let note = t("Éteindre puis rallumer ne suffit pas : avec le démarrage rapide de Windows, le \
                système n'est pas vraiment redémarré. Utilisez « Redémarrer maintenant » ou le \
                bouton bleu.", "Shutting down and switching on again is not enough: with Windows fast startup, the \
                system is not really restarted. Use \"Restart now\" or the \
                blue button.");
    let nh = c.measure_block(note, &f.meta, inner - 20.0 * s);
    c.fill_rect(
        &Brush::solid(argb(255, 245, 247, 250)),
        pad,
        y,
        inner,
        nh + 12.0 * s,
    );
    c.fill_rect(&Brush::solid(GREY), pad, y, 3.0 * s, nh + 12.0 * s);
    c.paragraph(
        note,
        &f.meta,
        argb(255, 85, 85, 85),
        pad + 13.0 * s,
        y + 6.0 * s,
        inner - 20.0 * s,
        false,
    );
    y += nh + 12.0 * s;

    y += 14.0 * s;
    c.text(
        t("Comment faire", "How to do it"),
        &f.body_bold,
        INK,
        pad,
        y,
        inner,
        20.0 * s,
        false,
    );
    y += 21.0 * s;
    let how = t("Enregistrez votre travail, puis cliquez sur « Redémarrer maintenant ». Le \
               redémarrage prend une à deux minutes.", "Save your work, then click \"Restart now\". \
               The restart takes one to two minutes.");
    y += c.paragraph(how, &f.body, TEXT, pad, y, inner, false) + 14.0 * s;

    buttons_and_footer(c, st, f, w, s, y)
}

/// Gros bouton d'action, deux reports, pied de fenetre.
fn buttons_and_footer(
    c: &Canvas,
    st: &State,
    f: &Fonts,
    w: f32,
    s: f32,
    mut y: f32,
) -> (f32, [(f32, f32, f32, f32); 3]) {
    let v = &st.view;
    let pad = 22.0 * s;
    let inner = w - 2.0 * pad;
    // --- boutons --------------------------------------------------------
    let mut rects = [(0.0, 0.0, 0.0, 0.0); 3];
    let bh = 60.0 * s;
    rects[0] = (pad, y, inner, bh);
    let (t1, t2) = if v.kind != Kind::Install {
        (
            t("Redémarrer maintenant", "Restart now"),
            t("Les applications ouvertes seront fermées : enregistrez d'abord votre travail.", "Open applications will be closed: save your work first."),
        )
    } else {
        (
            t("Ouvrir Windows Update", "Open Windows Update"),
            t("Pour télécharger et installer les mises à jour.", "To download and install the updates."),
        )
    };
    let hot = st.hover == Some(0);
    round_rect(
        c,
        &Brush::solid(if hot { BLUE_HOT } else { BLUE }),
        pad,
        y,
        inner,
        bh,
        6.0 * s,
    );
    // Fleche.
    let ax = pad + 18.0 * s;
    let ay = y + bh / 2.0;
    let arrow = Pen::round(WHITE, 2.6 * s);
    c.line(&arrow, ax, ay, ax + 16.0 * s, ay);
    c.line(&arrow, ax + 9.0 * s, ay - 7.0 * s, ax + 16.0 * s, ay);
    c.line(&arrow, ax + 9.0 * s, ay + 7.0 * s, ax + 16.0 * s, ay);
    let bx = pad + 48.0 * s;
    c.text(
        t1,
        &f.btn,
        WHITE,
        bx,
        y + 9.0 * s,
        inner - 60.0 * s,
        24.0 * s,
        false,
    );
    c.text(
        t2,
        &f.btn_sub,
        argb(225, 255, 255, 255),
        bx,
        y + 33.0 * s,
        inner - 60.0 * s,
        18.0 * s,
        false,
    );
    y += bh + 9.0 * s;

    let gap = 9.0 * s;
    let sw = (inner - gap) / 2.0;
    let sh = 42.0 * s;
    for (i, label) in [
        (1usize, t("Me le rappeler dans 1 heure", "Remind me in 1 hour")),
        (2, t("Me le rappeler dans 4 heures", "Remind me in 4 hours")),
    ] {
        let x = pad + (i - 1) as f32 * (sw + gap);
        rects[i] = (x, y, sw, sh);
        let hot = st.hover == Some(i);
        round_rect(
            c,
            &Brush::solid(if hot {
                argb(255, 232, 240, 252)
            } else {
                argb(255, 248, 249, 251)
            }),
            x,
            y,
            sw,
            sh,
            6.0 * s,
        );
        round_outline(
            c,
            &Pen::new(argb(255, 185, 192, 202), s),
            x,
            y,
            sw,
            sh,
            6.0 * s,
        );
        c.text(label, &f.btn2, BLUE, x, y, sw, sh, true);
    }
    // Focus clavier : contour orange.
    let (fx, fy, fw, fh) = rects[st.focus.min(2)];
    round_outline(
        c,
        &Pen::new(ORANGE, 2.5 * s),
        fx - 3.0 * s,
        fy - 3.0 * s,
        fw + 6.0 * s,
        fh + 6.0 * s,
        8.0 * s,
    );
    y += sh + 16.0 * s;

    // --- pied ------------------------------------------------------------
    let fh = 32.0 * s;
    c.fill_rect(&Brush::solid(argb(255, 243, 244, 246)), 0.0, y, w, fh);
    c.line(&Pen::new(argb(255, 227, 230, 234), s), 0.0, y, w, y);
    c.text(&v.footer, &f.foot, SOFT, pad, y, inner, fh, false);
    y += fh;

    (y, rects)
}

/// « … et N autre(s) » quand la liste est tronquee.
fn more(c: &Canvas, f: &Fonts, total: usize, shown: usize, x: f32, y: f32, s: f32) -> f32 {
    if total <= shown {
        return y;
    }
    let msg = tf!(
        "… et {} autre(s), visibles dans Windows Update",
        "… and {} more, shown in Windows Update",
        total - shown
    );
    c.text(&msg, &f.meta, SOFT, x, y + 4.0 * s, 2000.0, 18.0 * s, false);
    y + 24.0 * s
}

fn paint(hwnd: HWND, hdc: windows_sys::Win32::Graphics::Gdi::HDC) {
    let (cw, ch) = client(hwnd);
    let s = scale_of(hwnd);
    let Some(mut c) = Canvas::new(cw, ch, false) else {
        return;
    };
    with_st(|st| {
        let (_, rects) = render(&c, st, cw as f32, s);
        st.buttons = rects;
    });
    c.flush();
    unsafe { BitBlt(hdc, 0, 0, cw, ch, c.dc, 0, 0, SRCCOPY) };
}

fn button_at(hwnd: HWND, lp: LPARAM) -> Option<usize> {
    let _ = hwnd;
    let x = (lp & 0xFFFF) as i16 as f32;
    let y = ((lp >> 16) & 0xFFFF) as i16 as f32;
    with_st(|st| {
        st.buttons
            .iter()
            .position(|&(bx, by, bw, bh)| x >= bx && x < bx + bw && y >= by && y < by + bh)
    })
    .flatten()
}

fn choice_of(i: usize) -> Choice {
    match i {
        0 => Choice::Primary,
        2 => Choice::MuchLater,
        _ => Choice::Later,
    }
}

unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint(hwnd, hdc);
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_MOUSEMOVE => {
            let hot = button_at(hwnd, lp);
            let changed = with_st(|st| {
                let c = st.hover != hot;
                st.hover = hot;
                c
            });
            if changed == Some(true) {
                InvalidateRect(hwnd, null(), 0);
            }
            return 0;
        }
        WM_SETCURSOR => {
            if (lp & 0xFFFF) as u32 == HTCLIENT {
                let mut pt = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);
                let at = ((pt.y as u16 as isize) << 16) | (pt.x as u16 as isize);
                if button_at(hwnd, at).is_some() {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                    return 1;
                }
            }
        }
        WM_LBUTTONUP => {
            if let Some(i) = button_at(hwnd, lp) {
                finish(hwnd, choice_of(i));
            }
            return 0;
        }
        WM_KEYDOWN => {
            match wp as u16 {
                VK_ESCAPE => finish(hwnd, Choice::Later),
                VK_RETURN | VK_SPACE => {
                    let f = with_st(|st| st.focus).unwrap_or(1);
                    finish(hwnd, choice_of(f));
                }
                VK_TAB => {
                    let back = GetKeyState(VK_SHIFT as i32) < 0;
                    with_st(|st| {
                        st.focus = if back {
                            (st.focus + 2) % 3
                        } else {
                            (st.focus + 1) % 3
                        }
                    });
                    InvalidateRect(hwnd, null(), 0);
                }
                _ => {}
            }
            return 0;
        }
        WM_DPICHANGED => {
            let r = &*(lp as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        WM_CLOSE => {
            finish(hwnd, Choice::Later);
            return 0;
        }
        WM_DESTROY => {
            OPEN.with(|c| c.set(null_mut()));
            if let Some(k) = with_st(|st| st.view.kind) {
                LAST_KIND.with(|c| c.set(Some(k)));
            }
            ST.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    *g = None;
                }
            });
            DONE.with(|c| c.set(true));
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

/// Exemples des trois fenetres, en images (documentation PDF).
pub fn export_samples(dir: &std::path::Path, s: f32) -> usize {
    let mo = 1024 * 1024;
    let item = |t: &str, dl: bool, drv: bool, opt: bool, sec: bool, size: u64| Item {
        title: t.into(),
        downloaded: dl,
        driver: drv,
        optional: opt,
        security: sec,
        size: size * mo,
    };
    let base = |kind: Kind, badge: draw::Badge| View {
        kind,
        badge,
        uptime: panic_core::uptime::format_short((9 * 24 + 4) * 3600),
        threshold: panic_core::uptime::threshold_label(120),
        overdue: false,
        system: Vec::new(),
        drivers: Vec::new(),
        installed: Vec::new(),
        why: String::new(),
        footer: String::new(),
    };
    let mut install = base(Kind::Install, draw::Badge::Update);
    install.system = vec![
        item(
            t("Mise à jour cumulative pour Windows 11, version 24H2 (KB5066835)", "Cumulative Update for Windows 11, version 24H2 (KB5066835)"),
            true,
            false,
            false,
            true,
            412,
        ),
        item(
            t("Mise à jour de sécurité pour Microsoft .NET 8.0 (KB5133966)", "Security Update for Microsoft .NET 8.0 (KB5133966)"),
            false,
            false,
            false,
            true,
            68,
        ),
    ];
    install.drivers = vec![
        item(
            "Intel Corporation — Display — 32.0.101.6913",
            false,
            true,
            true,
            false,
            610,
        ),
        item(
            "Realtek Semiconductor Corp. — Audio — 6.0.9737.1",
            false,
            true,
            true,
            false,
            45,
        ),
    ];
    install.footer =
        tf!("PC redémarré depuis : {} · Vérifié à l'instant auprès de Windows Update",
            "PC restarted: {} ago · Checked with Windows Update just now",
            panic_core::uptime::format((3 * 24 + 4) * 3600 + 12 * 60));
    let mut restart = base(Kind::Restart, draw::Badge::Update);
    restart.installed = vec![
        t("Mise à jour cumulative pour Windows 11, version 24H2 (KB5066835)", "Cumulative Update for Windows 11, version 24H2 (KB5066835)").into(),
        t("Mise à jour de sécurité pour Microsoft .NET 8.0 (KB5133966)", "Security Update for Microsoft .NET 8.0 (KB5133966)").into(),
    ];
    restart.footer =
        tf!("PC redémarré depuis : {} · Vérifié à l'instant auprès de Windows Update",
            "PC restarted: {} ago · Checked with Windows Update just now",
            panic_core::uptime::format((3 * 24 + 5) * 3600 + 2 * 60));
    let mut maint = base(Kind::Maintenance, draw::Badge::Maintenance);
    maint.footer =
        tf!("Réglage : Paramètres > Redémarrage d'entretien ({}) · GPO : RestartAfterHours",
            "Setting: Settings > Maintenance restart ({}) · GPO: RestartAfterHours",
            panic_core::uptime::threshold_label(120));

    let _ = std::fs::create_dir_all(dir);
    let cw = (700.0 * s) as i32;
    let mut n = 0;
    for (name, view, focus) in [
        ("install", install, 0),
        ("restart", restart, 1),
        ("maintenance", maint, 1),
    ] {
        let st = State {
            view,
            max_sys: 8,
            max_drv: 6,
            buttons: [(0.0, 0.0, 0.0, 0.0); 3],
            hover: None,
            focus,
        };
        let h = measure(&st, cw, s);
        let Some(mut c) = Canvas::new(cw, h, false) else {
            continue;
        };
        render(&c, &st, cw as f32, s);
        c.flush();
        if c.save_bmp(&dir.join(format!("win-{name}.bmp"))) {
            n += 1;
        }
    }
    n
}
