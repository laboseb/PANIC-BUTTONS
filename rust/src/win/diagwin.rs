//! Fenetre « PANIC — Etat de Windows Update » (menu « Verifier les mises a
//! jour Windows »), dessinee en GDI+ comme les fenetres de proposition.
//!
//! Deux presentations, au choix dans les Parametres (`diagview`) :
//!
//! * **vue simplifiee** — le verdict en grand, trois ou quatre lignes a
//!   pastille de couleur ; le detail technique n'apparait que si un signal
//!   est actif ;
//! * **vue expert** — le verdict, trois cartes (mises a jour, redemarrage,
//!   entretien avec sa jauge), le tableau des signaux (Agent Windows Update,
//!   registre) et les reglages en vigueur.
//!
//! La fenetre s'ouvre aussitot avec le dernier releve et se met a jour en
//! direct quand l'Agent Windows Update repond. « Copier le diagnostic » met
//! le texte complet dans le presse-papiers, pour un ticket ou un courriel.

use panic_core::i18n::t;
use panic_core::tf;
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, EndPaint, InvalidateRect, ScreenToClient, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_ESCAPE, VK_RETURN, VK_SHIFT, VK_SPACE, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::app;
use super::draw;
use super::gdip::{argb, Brush, Canvas, Font, Path, Pen, FONT_BOLD, FONT_REGULAR};
use super::util::{self, wide};

const CLASS: &str = "PanicDiagWnd";
const TIMER_COPIED: usize = 1;

const WHITE: u32 = argb(255, 255, 255, 255);
const INK: u32 = argb(255, 20, 20, 20);
const TEXT: u32 = argb(255, 51, 51, 51);
const SOFT: u32 = argb(255, 105, 105, 105);
const LINE: u32 = argb(255, 232, 235, 239);
const BLUE: u32 = argb(255, 27, 78, 155);
const BLUE_HOT: u32 = argb(255, 38, 98, 190);
const GREEN: u32 = argb(255, 46, 158, 74);
const GREEN_TXT: u32 = argb(255, 46, 125, 50);
const ORANGE: u32 = argb(255, 255, 154, 26);
const ORANGE_TXT: u32 = argb(255, 210, 110, 0);
const SKY: u32 = argb(255, 47, 155, 232);
const SKY_TXT: u32 = argb(255, 31, 111, 214);
const GREY: u32 = argb(255, 154, 163, 174);
const RED_TXT: u32 = argb(255, 198, 40, 40);
const SECTION_BG: u32 = argb(255, 218, 234, 252);
const SECTION_INK: u32 = argb(255, 22, 62, 130);
const PANEL_TOP: u32 = argb(255, 46, 51, 61);
const PANEL_BOTTOM: u32 = argb(255, 26, 29, 35);

/// Ce que dit la fenetre en premier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Rien a faire.
    UpToDate,
    /// Etape 1 : des mises a jour sont a installer.
    Install(usize),
    /// Etape 2 : redemarrer pour les finaliser.
    Restart,
    /// Redemarrage d'entretien conseille.
    Maintenance,
    /// Windows Update n'a pas pu etre interroge, et rien d'autre a signaler.
    Unknown,
}

/// Contenu de la fenetre.
pub struct View {
    pub expert: bool,
    pub verdict: Verdict,
    /// Releve en cours (l'Agent Windows Update n'a pas encore repondu).
    pub checking: bool,
    /// « Vérifié à l'instant », « Vérifié il y a 3 min »...
    pub checked: String,
    /// « Windows 11 24H2 · build 26100 ».
    pub windows: String,
    /// Mises a jour a installer (hors facultatives).
    pub required: usize,
    /// Pilotes facultatifs, seulement signales.
    pub optional_drivers: usize,
    /// Titres des mises a jour a installer (vue expert).
    pub titles: Vec<String>,
    /// Redemarrage requis (tous signaux confondus).
    pub restart_required: bool,
    /// Indicateur « redemarrage requis » de l'Agent Windows Update.
    pub agent_reboot: bool,
    /// Installees depuis le demarrage.
    pub since_boot: usize,
    /// Ecartees d'apres l'historique (le cache ne les avait pas rayees).
    pub settled: usize,
    /// Ce que l'Agent n'a pas pu dire.
    pub errors: Vec<String>,
    /// Signaux du registre : (nom, present, seulement indicatif).
    pub signals: Vec<(String, bool, bool)>,
    /// Temps de fonctionnement, en clair, et en secondes.
    pub uptime: String,
    pub uptime_secs: u64,
    /// Seuil d'entretien en heures (0 : desactive), et en clair.
    pub threshold_hours: u32,
    pub threshold: String,
    /// Reglages en vigueur, en clair.
    pub update_mode: String,
    /// Texte complet (presse-papiers).
    pub report: String,
}

impl View {
    fn has_action(&self) -> bool {
        matches!(self.verdict, Verdict::Install(_))
    }
}

/// Reponse de l'utilisateur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Close,
    OpenWindowsUpdate,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Btn {
    OpenWu,
    Copy,
    Close,
}

struct State {
    view: View,
    buttons: Vec<(Btn, (f32, f32, f32, f32))>,
    hover: Option<Btn>,
    focus: Btn,
    copied: bool,
}

thread_local! {
    static ST: RefCell<Option<State>> = const { RefCell::new(None) };
    static OPEN: Cell<HWND> = const { Cell::new(null_mut()) };
    static DONE: Cell<bool> = const { Cell::new(false) };
    static RESULT: Cell<Choice> = const { Cell::new(Choice::Close) };
}

fn with_st<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    ST.with(|c| match c.try_borrow_mut() {
        Ok(mut g) => g.as_mut().map(f),
        Err(_) => None,
    })
}

pub fn is_open() -> bool {
    !OPEN.with(|c| c.get()).is_null()
}

/// Deja ouverte : on la ramene au premier plan.
pub fn bring_to_front() -> bool {
    let h = OPEN.with(|c| c.get());
    if h.is_null() {
        return false;
    }
    unsafe { SetForegroundWindow(h) };
    true
}

const STYLE: u32 = WS_POPUP | WS_CAPTION | WS_SYSMENU;
const EX_STYLE: u32 = WS_EX_DLGMODALFRAME | WS_EX_TOPMOST;

fn logical_width(expert: bool) -> f32 {
    if expert {
        620.0
    } else {
        500.0
    }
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
        RegisterClassExW(&wc);
    }
}

fn frame(cw: i32, ch: i32) -> (i32, i32) {
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: cw,
        bottom: ch,
    };
    unsafe { AdjustWindowRectEx(&mut rc, STYLE, 0, EX_STYLE) };
    (rc.right - rc.left, rc.bottom - rc.top)
}

fn measure(st: &State, cw: i32, s: f32) -> i32 {
    let Some(c) = Canvas::new(cw, 1, false) else {
        return (500.0 * s) as i32;
    };
    render(&c, st, cw as f32, s).0.ceil() as i32
}

/// Affiche la fenetre et attend sa fermeture.
pub fn show(owner: HWND, view: View) -> Choice {
    register();
    let mon = if owner.is_null() {
        util::primary_monitor()
    } else {
        util::monitor_of(owner)
    };
    let (_, work) = util::monitor_rects(mon);
    let s = util::monitor_scale(mon);
    let cw = ((logical_width(view.expert) * s) as i32).min(work.right - work.left - 40);
    let max_h = ((work.bottom - work.top) as f32 * 0.92) as i32;
    let st = State {
        focus: if view.has_action() {
            Btn::OpenWu
        } else {
            Btn::Close
        },
        view,
        buttons: Vec::new(),
        hover: None,
        copied: false,
    };
    let ch = measure(&st, cw, s).min(max_h);
    let (ww, wh) = frame(cw, ch);
    ST.with(|c| *c.borrow_mut() = Some(st));
    DONE.with(|c| c.set(false));
    RESULT.with(|c| c.set(Choice::Close));
    let cls = wide(CLASS);
    let title = wide(&tf!(
        "PANIC {} — État de Windows Update",
        "PANIC {} — Windows Update status",
        panic_core::VERSION
    ));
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
        return Choice::Close;
    }
    OPEN.with(|c| c.set(hwnd));
    unsafe {
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(hwnd);
    }
    // Boucle locale : la fenetre de PANIC reste vivante (minuteries,
    // releves) pendant que celle-ci est ouverte.
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while !DONE.with(|c| c.get()) {
        let r = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if r == 0 {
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
    RESULT.with(|c| c.get())
}

/// Nouveau releve : contenu remplace, hauteur ajustee.
pub fn replace(view: View) {
    let h = OPEN.with(|c| c.get());
    if h.is_null() {
        return;
    }
    let s = scale_of(h);
    let mut rc: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(h, &mut rc) };
    let cw = rc.right - rc.left;
    let Some(ch) = with_st(|st| {
        // La vue (simple ou expert) reste celle de l'ouverture.
        let expert = st.view.expert;
        st.view = View { expert, ..view };
        measure(st, cw, s)
    }) else {
        return;
    };
    unsafe {
        let mut wr: RECT = std::mem::zeroed();
        GetWindowRect(h, &mut wr);
        let (_, work) = util::monitor_rects(util::monitor_of(h));
        let max_h = ((work.bottom - work.top) as f32 * 0.92) as i32;
        let (ww, wh) = frame(cw, ch.min(max_h));
        let top = wr.top.min(work.bottom - wh).max(work.top);
        SetWindowPos(
            h,
            null_mut(),
            wr.left,
            top,
            ww,
            wh,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        InvalidateRect(h, null(), 0);
    }
}

fn scale_of(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        1.0
    } else {
        dpi as f32 / 96.0
    }
}

fn finish(hwnd: HWND, choice: Choice) {
    RESULT.with(|c| c.set(choice));
    unsafe { DestroyWindow(hwnd) };
}

// ---------------------------------------------------------------------------
//  Dessin
// ---------------------------------------------------------------------------

struct Fonts {
    step: Font,
    h1: Font,
    icon: Font,
    key: Font,
    val: Font,
    sub: Font,
    row: Font,
    row_bold: Font,
    sec: Font,
    small: Font,
    btn: Font,
    btn_bold: Font,
}

impl Fonts {
    fn new(s: f32) -> Fonts {
        Fonts {
            step: Font::new(12.0 * s, FONT_BOLD),
            h1: Font::new(21.0 * s, FONT_BOLD),
            icon: Font::new(24.0 * s, FONT_BOLD),
            key: Font::new(11.0 * s, FONT_BOLD),
            val: Font::new(16.0 * s, FONT_BOLD),
            sub: Font::new(11.5 * s, FONT_REGULAR),
            row: Font::new(13.5 * s, FONT_REGULAR),
            row_bold: Font::new(13.5 * s, FONT_BOLD),
            sec: Font::new(12.0 * s, FONT_BOLD),
            small: Font::new(11.5 * s, FONT_REGULAR),
            btn: Font::new(13.5 * s, FONT_REGULAR),
            btn_bold: Font::new(13.5 * s, FONT_BOLD),
        }
    }
}

/// Coupe un texte trop long pour une ligne, avec « … ».
fn fit(c: &Canvas, text: &str, font: &Font, w: f32) -> String {
    if c.measure(text, font) <= w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut n = chars.len();
    while n > 1 {
        n -= 1;
        let t: String = chars[..n].iter().collect::<String>() + "…";
        if c.measure(&t, font) <= w {
            return t;
        }
    }
    "…".into()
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

/// Verdict : couleur de l'icone, symbole, sur-titre, titre.
fn verdict_texts(v: &View) -> (u32, &'static str, String, String) {
    match v.verdict {
        Verdict::UpToDate => (
            GREEN,
            "✓",
            t("TOUT EST EN ORDRE", "ALL IS WELL").into(),
            t("Votre PC est à jour", "Your PC is up to date").into(),
        ),
        Verdict::Install(n) => (
            ORANGE,
            "!",
            t("ÉTAPE 1 SUR 2", "STEP 1 OF 2").into(),
            tf!(
                "{n} mise{} à jour à installer",
                "{n} update{} to install",
                if n > 1 { "s" } else { "" }
            ),
        ),
        Verdict::Restart => (
            ORANGE,
            "!",
            t("ÉTAPE 2 SUR 2", "STEP 2 OF 2").into(),
            t("Redémarrez le PC pour terminer", "Restart the PC to finish").into(),
        ),
        Verdict::Maintenance => (
            SKY,
            "↻",
            t("ENTRETIEN DU PC", "PC MAINTENANCE").into(),
            t("Un redémarrage est conseillé", "A restart is recommended").into(),
        ),
        Verdict::Unknown => (
            GREY,
            "?",
            t("VÉRIFICATION INCOMPLÈTE", "CHECK INCOMPLETE").into(),
            t("Windows Update n'a pas répondu", "Windows Update did not answer").into(),
        ),
    }
}

/// Etat de l'entretien : couleur de pastille, de texte, et part du seuil.
fn maintenance_state(v: &View) -> (u32, u32, f32) {
    if v.threshold_hours == 0 {
        return (GREY, TEXT, 0.0);
    }
    let ratio = v.uptime_secs as f32 / (v.threshold_hours as f32 * 3600.0);
    if ratio >= 1.0 {
        (SKY, SKY_TXT, 1.0)
    } else if ratio >= 0.5 {
        (ORANGE, ORANGE_TXT, ratio)
    } else {
        (GREEN, INK, ratio)
    }
}

fn render(c: &Canvas, st: &State, w: f32, s: f32) -> (f32, Vec<(Btn, (f32, f32, f32, f32))>) {
    let v = &st.view;
    let f = Fonts::new(s);
    let pad = 20.0 * s;
    let inner = w - 2.0 * pad;
    c.clear(WHITE);

    // --- en-tete : verdict --------------------------------------------------
    let band = 6.0 * s;
    draw::hazard(c, 0.0, w, band, s);
    let head_h = 78.0 * s;
    c.fill_rect(
        &Brush::linear(0.0, band, w, head_h, PANEL_TOP, PANEL_BOTTOM, true),
        0.0,
        band,
        w,
        head_h,
    );
    let (col, sym, step, h1) = verdict_texts(v);
    let r = 24.0 * s;
    let (cx, cy) = (pad + r, band + head_h / 2.0);
    c.fill_circle(&Brush::solid(col), cx, cy, r);
    c.draw_circle(&Pen::new(WHITE, 3.0 * s), cx, cy, r);
    // Symboles traces (une police n'a pas toujours ✓ ou ↻).
    match sym {
        "✓" => {
            let pen = Pen::round(WHITE, 4.0 * s);
            c.line(
                &pen,
                cx - 10.0 * s,
                cy + 1.0 * s,
                cx - 3.0 * s,
                cy + 8.0 * s,
            );
            c.line(
                &pen,
                cx - 3.0 * s,
                cy + 8.0 * s,
                cx + 11.0 * s,
                cy - 8.0 * s,
            );
        }
        "↻" => draw::maintenance_badge(c, cx, cy, r * 0.95),
        _ => c.text(sym, &f.icon, WHITE, cx - r, cy - r, 2.0 * r, 2.0 * r, true),
    }
    let tx = pad + 2.0 * r + 16.0 * s;
    let step = if v.checking {
        t("VÉRIFICATION AUPRÈS DE WINDOWS UPDATE…", "CHECKING WITH WINDOWS UPDATE…").to_string()
    } else {
        format!("{step}  ·  {}", v.checked.to_uppercase())
    };
    let step_col = match v.verdict {
        Verdict::UpToDate => argb(255, 143, 224, 165),
        Verdict::Maintenance => argb(255, 127, 196, 255),
        Verdict::Unknown => argb(255, 190, 196, 204),
        _ => argb(255, 255, 176, 40),
    };
    c.text(
        &step,
        &f.step,
        step_col,
        tx,
        band + 14.0 * s,
        w - tx - pad,
        18.0 * s,
        false,
    );
    c.text(
        &h1,
        &f.h1,
        WHITE,
        tx,
        band + 34.0 * s,
        w - tx - pad,
        30.0 * s,
        false,
    );
    let mut y = band + head_h + 14.0 * s;

    if v.expert {
        y = render_expert(c, v, &f, pad, inner, s, y);
    } else {
        y = render_simple(c, v, &f, pad, inner, s, y);
    }

    // --- boutons ----------------------------------------------------------------
    y += 6.0 * s;
    let fh = 58.0 * s;
    c.fill_rect(&Brush::solid(argb(255, 243, 244, 246)), 0.0, y, w, fh);
    c.line(&Pen::new(argb(255, 227, 230, 234), s), 0.0, y, w, y);
    let bh = 32.0 * s;
    let by = y + (fh - bh) / 2.0;
    let mut rects = Vec::new();
    let mut x = pad;
    let mut place = |btn: Btn, label: &str, primary: bool, right: bool, x: &mut f32| {
        let font = if primary { &f.btn_bold } else { &f.btn };
        let bw = c.measure(label, font) + 30.0 * s;
        let bx = if right { w - pad - bw } else { *x };
        if !right {
            *x += bw + 8.0 * s;
        }
        let hot = st.hover == Some(btn);
        let (bg, ink) = if primary {
            (if hot { BLUE_HOT } else { BLUE }, WHITE)
        } else {
            (if hot { argb(255, 232, 240, 252) } else { WHITE }, BLUE)
        };
        round_rect(c, &Brush::solid(bg), bx, by, bw, bh, 5.0 * s);
        if !primary {
            round_outline(
                c,
                &Pen::new(argb(255, 185, 192, 202), s),
                bx,
                by,
                bw,
                bh,
                5.0 * s,
            );
        }
        c.text(label, font, ink, bx, by, bw, bh, true);
        if st.focus == btn {
            round_outline(
                c,
                &Pen::new(ORANGE, 2.0 * s),
                bx - 3.0 * s,
                by - 3.0 * s,
                bw + 6.0 * s,
                bh + 6.0 * s,
                7.0 * s,
            );
        }
        rects.push((btn, (bx, by, bw, bh)));
    };
    let action = v.has_action();
    if action || v.expert {
        place(Btn::OpenWu, t("Ouvrir Windows Update", "Open Windows Update"), action, false, &mut x);
    }
    let copy_label = if st.copied {
        t("Diagnostic copié", "Diagnostic copied")
    } else {
        t("Copier le diagnostic", "Copy diagnostic")
    };
    place(Btn::Copy, copy_label, false, false, &mut x);
    place(Btn::Close, t("Fermer", "Close"), !action, true, &mut x);
    (y + fh, rects)
}

/// Vue simplifiee : quelques lignes a pastille.
fn render_simple(c: &Canvas, v: &View, f: &Fonts, pad: f32, inner: f32, s: f32, mut y: f32) -> f32 {
    let row =
        |c: &Canvas, y: f32, dot: u32, label: &str, value: &str, vcol: u32, extra: &str| -> f32 {
            let h = 34.0 * s;
            c.fill_circle(&Brush::solid(dot), pad + 7.0 * s, y + h / 2.0, 6.0 * s);
            c.text(label, &f.row, INK, pad + 22.0 * s, y, inner, h, false);
            let ew = if extra.is_empty() {
                0.0
            } else {
                c.measure(extra, &f.row) + 2.0 * s
            };
            let vw = c.measure(value, &f.row_bold) + 4.0 * s;
            c.text(
                value,
                &f.row_bold,
                vcol,
                pad + inner - ew - vw,
                y,
                vw + 4.0 * s,
                h,
                false,
            );
            if !extra.is_empty() {
                c.text(
                    extra,
                    &f.row,
                    SOFT,
                    pad + inner - ew,
                    y,
                    ew + 4.0 * s,
                    h,
                    false,
                );
            }
            c.line(&Pen::new(LINE, s), pad, y + h, pad + inner, y + h);
            y + h + 1.0
        };
    let (dot, txt, value) = if v.required > 0 {
        (ORANGE, ORANGE_TXT, v.required.to_string())
    } else {
        (GREEN, GREEN_TXT, t("aucune", "none").to_string())
    };
    y = row(c, y, dot, t("Mises à jour à installer", "Updates to install"), &value, txt, "");
    let (dot, txt, value) = if v.restart_required {
        (ORANGE, ORANGE_TXT, t("oui", "yes"))
    } else {
        (GREEN, GREEN_TXT, t("non", "no"))
    };
    y = row(c, y, dot, t("Redémarrage requis", "Restart required"), value, txt, "");
    let (mdot, mtxt, _) = maintenance_state(v);
    let extra = if v.threshold_hours == 0 {
        String::new()
    } else {
        format!(" / {}", v.threshold)
    };
    y = row(c, y, mdot, t("PC allumé depuis", "PC running for"), &v.uptime, mtxt, &extra);
    y = row(c, y, GREY, &v.windows, "", SOFT, "");

    // Une phrase : tout va bien, ou ce qui est actif.
    let active: Vec<&str> = v
        .signals
        .iter()
        .filter(|(_, on, ind)| *on && !*ind)
        .map(|(n, _, _)| n.as_str())
        .collect();
    let note = if !v.errors.is_empty() && v.verdict == Verdict::Unknown {
        t("Windows Update n'a pas pu être interrogé (service arrêté, stratégie de l'entreprise ?). \
         « Copier le diagnostic » donne le détail pour le support.",
         "Windows Update could not be queried (service stopped, organisation policy?). \
         \"Copy diagnostic\" gives the details for support.")
            .to_string()
    } else if active.is_empty() && !v.agent_reboot && v.required > 0 {
        t("Des mises à jour attendent d'être installées : « Ouvrir Windows Update », puis \
           « Télécharger et installer ». Aucun redémarrage n'est demandé pour l'instant.",
          "Updates are waiting to be installed: \"Open Windows Update\", then \
           \"Download & install\". No restart is requested yet.")
            .to_string()
    } else if active.is_empty() && !v.agent_reboot {
        t("Tous les signaux sont au vert (Agent Windows Update et registre). Détail : bouton « Copier \
         le diagnostic ».", "All signals are green (Windows Update Agent and registry). Details: \
         \"Copy diagnostic\" button.")
            .to_string()
    } else {
        let mut out = String::from(t("Signal actif : ", "Active signal: "));
        if v.agent_reboot {
            out.push_str(t("Windows Update demande un redémarrage", "Windows Update asks for a restart"));
            if !active.is_empty() {
                out.push_str(" ; ");
            }
        }
        out.push_str(&active.join(" ; "));
        out.push('.');
        out
    };
    y += 10.0 * s;
    y += c.paragraph(&note, &f.small, SOFT, pad, y, inner, false);
    if v.optional_drivers > 0 {
        y += 4.0 * s;
        let pl = if v.optional_drivers > 1 { "s" } else { "" };
        let msg = tf!(
            "{} pilote{pl} facultatif{pl} disponible{pl} dans Windows Update (sans urgence).",
            "{} optional driver{pl} available in Windows Update (not urgent).",
            v.optional_drivers
        );
        y += c.paragraph(&msg, &f.small, SOFT, pad, y, inner, false);
    }
    y + 8.0 * s
}

/// Vue expert : cartes, signaux, reglages.
fn render_expert(c: &Canvas, v: &View, f: &Fonts, pad: f32, inner: f32, s: f32, mut y: f32) -> f32 {
    // --- trois cartes -------------------------------------------------------
    let gap = 10.0 * s;
    let cw = (inner - 2.0 * gap) / 3.0;
    let ch = 92.0 * s;
    let (mdot, mtxt, ratio) = maintenance_state(v);
    let cards: [(&str, u32, u32, String, String); 3] = [
        (
            t("MISES À JOUR", "UPDATES"),
            if v.required > 0 { ORANGE } else { GREEN },
            if v.required > 0 { ORANGE_TXT } else { INK },
            if v.required > 0 {
                tf!("{} à installer", "{} to install", v.required)
            } else {
                t("Aucune", "None").into()
            },
            {
                let pl = if v.optional_drivers > 1 { "s" } else { "" };
                tf!("{} pilote{pl} facultatif{pl}", "{} optional driver{pl}", v.optional_drivers)
            },
        ),
        (
            t("REDÉMARRAGE", "RESTART"),
            if v.restart_required { ORANGE } else { GREEN },
            if v.restart_required { ORANGE_TXT } else { INK },
            if v.restart_required {
                t("Requis", "Required").into()
            } else {
                t("Non requis", "Not required").into()
            },
            {
                let pl = if v.since_boot > 1 { "s" } else { "" };
                tf!("{} installée{pl} depuis le démarrage", "{} installed since startup", v.since_boot)
            },
        ),
        (
            t("ENTRETIEN", "MAINTENANCE"),
            mdot,
            mtxt,
            v.uptime.clone(),
            if v.threshold_hours == 0 {
                t("désactivé", "off").into()
            } else {
                tf!("seuil : {}", "threshold: {}", v.threshold)
            },
        ),
    ];
    for (i, (key, dot, vcol, value, sub)) in cards.iter().enumerate() {
        let x = pad + i as f32 * (cw + gap);
        round_rect(
            c,
            &Brush::solid(argb(255, 248, 249, 251)),
            x,
            y,
            cw,
            ch,
            7.0 * s,
        );
        round_outline(
            c,
            &Pen::new(argb(255, 223, 227, 232), s),
            x,
            y,
            cw,
            ch,
            7.0 * s,
        );
        let ix = x + 12.0 * s;
        let iw = cw - 24.0 * s;
        c.text(key, &f.key, SOFT, ix, y + 9.0 * s, iw, 16.0 * s, false);
        c.fill_circle(&Brush::solid(*dot), ix + 6.0 * s, y + 39.0 * s, 6.0 * s);
        c.text(
            value,
            &f.val,
            *vcol,
            ix + 18.0 * s,
            y + 27.0 * s,
            iw - 18.0 * s,
            24.0 * s,
            false,
        );
        c.paragraph(sub, &f.sub, SOFT, ix, y + 54.0 * s, iw, false);
        if i == 2 && v.threshold_hours > 0 {
            let by = y + ch - 14.0 * s;
            round_rect(
                c,
                &Brush::solid(argb(255, 230, 233, 238)),
                ix,
                by,
                iw,
                6.0 * s,
                3.0 * s,
            );
            let fw = (iw * ratio.clamp(0.0, 1.0)).max(6.0 * s);
            round_rect(c, &Brush::solid(*dot), ix, by, fw, 6.0 * s, 3.0 * s);
        }
    }
    y += ch + 12.0 * s;

    // --- tableau --------------------------------------------------------------
    let section = |c: &Canvas, y: f32, t: &str| -> f32 {
        c.fill_rect(&Brush::solid(SECTION_BG), pad, y, inner, 24.0 * s);
        c.text(
            t,
            &f.sec,
            SECTION_INK,
            pad + 10.0 * s,
            y,
            inner,
            24.0 * s,
            false,
        );
        y + 28.0 * s
    };
    let row = |c: &Canvas, y: f32, label: &str, value: &str, col: u32, bold: bool| -> f32 {
        let h = 24.0 * s;
        let vf = if bold { &f.row_bold } else { &f.row };
        let vw = c.measure(value, vf) + 4.0 * s;
        let lw = inner - vw - 20.0 * s;
        let label = fit(c, label, &f.row, lw);
        c.text(
            &label,
            &f.row,
            INK,
            pad + 8.0 * s,
            y,
            lw + 8.0 * s,
            h,
            false,
        );
        c.text(
            value,
            vf,
            col,
            pad + inner - vw - 6.0 * s,
            y,
            vw + 6.0 * s,
            h,
            false,
        );
        c.line(&Pen::new(LINE, s), pad, y + h, pad + inner, y + h);
        y + h + 1.0
    };
    let yes_no = |on: bool| {
        if on {
            (t("oui", "yes"), ORANGE_TXT)
        } else {
            (t("non", "no"), GREEN_TXT)
        }
    };
    y = section(c, y, t("DÉTAILS TECHNIQUES (POUR LE SUPPORT)", "TECHNICAL DETAILS (FOR SUPPORT)"));
    y = row(c, y, "Windows", &v.windows, SOFT, false);
    let (yn, col) = yes_no(v.agent_reboot);
    y = row(
        c,
        y,
        t("Agent Windows Update — redémarrage requis", "Windows Update Agent — restart required"),
        yn,
        col,
        true,
    );
    y = row(
        c,
        y,
        t("Agent — mises à jour non installées", "Agent — updates not installed"),
        &v.required.to_string(),
        if v.required > 0 {
            ORANGE_TXT
        } else {
            GREEN_TXT
        },
        true,
    );
    for ti in v.titles.iter().take(5) {
        y = row(c, y, &format!("      {ti}"), "", SOFT, false);
    }
    if v.titles.len() > 5 {
        y = row(
            c,
            y,
            &tf!("      … et {} autre(s)", "      … and {} more", v.titles.len() - 5),
            "",
            SOFT,
            false,
        );
    }
    y = row(
        c,
        y,
        t("Agent — pilotes facultatifs", "Agent — optional drivers"),
        &v.optional_drivers.to_string(),
        SOFT,
        true,
    );
    y = row(
        c,
        y,
        t("Agent — installées depuis le démarrage", "Agent — installed since startup"),
        &v.since_boot.to_string(),
        SOFT,
        true,
    );
    if v.settled > 0 {
        y = row(
            c,
            y,
            t("Agent — écartées d'après l'historique", "Agent — set aside per the history"),
            &v.settled.to_string(),
            SOFT,
            true,
        );
    }
    for e in &v.errors {
        y = row(
            c,
            y,
            &tf!("Agent — non interrogé : {e}", "Agent — not queried: {e}"),
            "",
            RED_TXT,
            false,
        );
    }
    for (name, on, indicative) in &v.signals {
        let label = tf!("Registre — {name}", "Registry — {name}");
        let (state, col) = if *on {
            (t("présent", "present"), if *indicative { SOFT } else { ORANGE_TXT })
        } else {
            (t("absent", "absent"), GREEN_TXT)
        };
        y = row(c, y, &label, state, col, true);
    }
    y += 8.0 * s;
    y = section(c, y, t("RÉGLAGES", "SETTINGS"));
    y = row(c, y, t("Mises à jour Windows", "Windows updates"), &v.update_mode, SOFT, true);
    let maint = if v.threshold_hours == 0 {
        t("désactivé", "off").to_string()
    } else {
        tf!("conseillé après {}", "recommended after {}", v.threshold)
    };
    y = row(c, y, t("Redémarrage d'entretien", "Maintenance restart"), &maint, SOFT, true);
    y = row(
        c,
        y,
        t("Présentation de cette fenêtre", "Layout of this window"),
        t("vue expert", "expert view"),
        SOFT,
        true,
    );
    y + 6.0 * s
}

fn paint(hwnd: HWND, hdc: windows_sys::Win32::Graphics::Gdi::HDC) {
    let mut rc: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(hwnd, &mut rc) };
    let (cw, ch) = (rc.right - rc.left, rc.bottom - rc.top);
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

fn button_at(lp: LPARAM) -> Option<Btn> {
    let x = (lp & 0xFFFF) as i16 as f32;
    let y = ((lp >> 16) & 0xFFFF) as i16 as f32;
    with_st(|st| {
        st.buttons
            .iter()
            .find(|(_, (bx, by, bw, bh))| x >= *bx && x < bx + bw && y >= *by && y < by + bh)
            .map(|(b, _)| *b)
    })
    .flatten()
}

/// Met le texte dans le presse-papiers (CF_UNICODETEXT).
fn copy_to_clipboard(hwnd: HWND, text: &str) -> bool {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
    };
    const CF_UNICODETEXT: u32 = 13;
    let w: Vec<u16> = text
        .replace('\n', "\r\n")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return false;
        }
        EmptyClipboard();
        let mem = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
        if mem.is_null() {
            CloseClipboard();
            return false;
        }
        let p = GlobalLock(mem) as *mut u16;
        if p.is_null() {
            GlobalFree(mem);
            CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
        GlobalUnlock(mem);
        let ok = !SetClipboardData(CF_UNICODETEXT, mem as _).is_null();
        if !ok {
            // Le presse-papiers n'a pas pris la memoire : on la rend.
            GlobalFree(mem);
        }
        CloseClipboard();
        ok
    }
}

fn press(hwnd: HWND, b: Btn) {
    match b {
        Btn::Close => finish(hwnd, Choice::Close),
        Btn::OpenWu => finish(hwnd, Choice::OpenWindowsUpdate),
        Btn::Copy => {
            let text = with_st(|st| st.view.report.clone()).unwrap_or_default();
            if copy_to_clipboard(hwnd, &text) {
                with_st(|st| st.copied = true);
                unsafe {
                    SetTimer(hwnd, TIMER_COPIED, 2500, None);
                    InvalidateRect(hwnd, null(), 0);
                }
            }
        }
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
        WM_TIMER if wp == TIMER_COPIED => {
            KillTimer(hwnd, TIMER_COPIED);
            with_st(|st| st.copied = false);
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        WM_MOUSEMOVE => {
            let hot = button_at(lp);
            if with_st(|st| std::mem::replace(&mut st.hover, hot) != hot) == Some(true) {
                InvalidateRect(hwnd, null(), 0);
            }
            return 0;
        }
        WM_SETCURSOR => {
            if (lp & 0xFFFF) as u32 == HTCLIENT {
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                ScreenToClient(hwnd, &mut pt);
                let at = ((pt.y as u16 as isize) << 16) | (pt.x as u16 as isize);
                if button_at(at).is_some() {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                    return 1;
                }
            }
        }
        WM_LBUTTONUP => {
            if let Some(b) = button_at(lp) {
                press(hwnd, b);
            }
            return 0;
        }
        WM_KEYDOWN => {
            match wp as u16 {
                VK_ESCAPE => finish(hwnd, Choice::Close),
                VK_RETURN | VK_SPACE => {
                    if let Some(b) = with_st(|st| st.focus) {
                        press(hwnd, b);
                    }
                }
                VK_TAB => {
                    let back = GetKeyState(VK_SHIFT as i32) < 0;
                    with_st(|st| {
                        let order: Vec<Btn> = st.buttons.iter().map(|(b, _)| *b).collect();
                        if let Some(i) = order.iter().position(|b| *b == st.focus) {
                            let n = order.len();
                            st.focus = order[if back { (i + n - 1) % n } else { (i + 1) % n }];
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
            finish(hwnd, Choice::Close);
            return 0;
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_COPIED);
            OPEN.with(|c| c.set(null_mut()));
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

/// Exemples des deux vues, en images (documentation PDF).
pub fn export_samples(dir: &std::path::Path, s: f32) -> usize {
    let sample = |expert: bool, verdict: Verdict| View {
        expert,
        verdict,
        checking: false,
        checked: t("vérifié à l'instant", "checked just now").into(),
        windows: "Windows 11 24H2 · build 26100".into(),
        required: if verdict == Verdict::Install(2) { 2 } else { 0 },
        optional_drivers: if verdict == Verdict::Install(2) { 2 } else { 0 },
        titles: if verdict == Verdict::Install(2) {
            vec![
                t("Mise à jour cumulative pour Windows 11, version 24H2 (KB5066835)", "Cumulative Update for Windows 11, version 24H2 (KB5066835)").into(),
                t("Mise à jour de sécurité pour Microsoft .NET 8.0 (KB5133966)", "Security Update for Microsoft .NET 8.0 (KB5133966)").into(),
            ]
        } else {
            Vec::new()
        },
        restart_required: false,
        agent_reboot: false,
        since_boot: 1,
        settled: 0,
        errors: Vec::new(),
        signals: vec![
            ("RebootRequired (Windows Update)".into(), false, false),
            (t("RebootPending (composants)", "RebootPending (components)").into(), false, false),
            (t("PackagesPending (indicatif)", "PackagesPending (indicative)").into(), false, true),
            ("UpdateExeVolatile".into(), false, false),
        ],
        uptime: if verdict == Verdict::Install(2) {
            panic_core::uptime::format_short((3 * 24 + 4) * 3600)
        } else {
            "44 min".into()
        },
        uptime_secs: if verdict == Verdict::Install(2) {
            (3 * 24 + 4) * 3600
        } else {
            44 * 60
        },
        threshold_hours: 120,
        threshold: panic_core::uptime::threshold_label(120),
        update_mode: panic_core::config::UpdateMode::Prompt.label().into(),
        report: String::new(),
    };
    let _ = std::fs::create_dir_all(dir);
    let mut n = 0;
    for (name, view) in [
        ("diag-simple", sample(false, Verdict::UpToDate)),
        ("diag-expert", sample(true, Verdict::UpToDate)),
        ("diag-simple-install", sample(false, Verdict::Install(2))),
        ("diag-expert-install", sample(true, Verdict::Install(2))),
    ] {
        let cw = (logical_width(view.expert) * s) as i32;
        let st = State {
            focus: if view.has_action() {
                Btn::OpenWu
            } else {
                Btn::Close
            },
            view,
            buttons: Vec::new(),
            hover: None,
            copied: false,
        };
        let h = measure(&st, cw, s);
        let Some(mut c) = Canvas::new(cw, h, false) else {
            continue;
        };
        render(&c, &st, cw as f32, s);
        c.flush();
        if c.save_bmp(&dir.join(format!("{name}.bmp"))) {
            n += 1;
        }
    }
    n
}
