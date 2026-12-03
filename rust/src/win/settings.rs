//! Fenetre « PANIC — Parametres ».
//!
//! Deux colonnes de rubriques, chacune annoncee par un bandeau bleu pale.
//! Controles Windows standard (boutons radio, cases, listes), police Segoe UI
//! a l'echelle de l'ecran ; vignettes des boutons, pastilles de couleur et
//! apercu anime du lisere dessines en GDI+. Les reglages imposes par une
//! strategie sont grises et un bandeau jaune le signale.

use panic_core::i18n::t;
use panic_core::tf;
use std::cell::RefCell;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint, GetSysColor,
    InvalidateRect, SetBkColor, SetTextColor, CLEARTYPE_QUALITY, COLOR_BTNFACE, DEFAULT_CHARSET,
    FW_BOLD, FW_NORMAL, HBRUSH, HDC, HFONT, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, IsWindowEnabled, SetFocus, VK_SPACE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use panic_core::arm::Phase;
use panic_core::config::{
    Lang,
    BtnSize, Config, DiagView, GreenAction, Guard, StripAnim, UiMode, UpdateMode, VoiceSex,
};
use panic_core::geom::ButtonKind;
use panic_core::policy::Locks;
use panic_core::uptime;

use super::app::{self, with_app, SETTINGS_HWND};
use super::draw::{self, ButtonView};
use super::gdip::{argb, Canvas};
use super::util::{self, wide};

const CLASS: &str = "PanicSettingsWnd";
const CLASS_CANVAS: &str = "PanicSetCanvas";

const IDOK: i32 = 1;
const IDCANCEL: i32 = 2;
const ID_MODE: i32 = 100; // 100, 101, 102
const ID_SIZE: i32 = 110;
const ID_LOCK: i32 = 111;
const ID_DOCK: i32 = 112;
const ID_TOPMOST: i32 = 113;
const ID_SHOW: i32 = 120; // 120, 121, 122
const ID_VIGNETTE: i32 = 125; // 125, 126, 127
const ID_GUARD: i32 = 130;
const ID_GUARDGREEN: i32 = 131;
const ID_GREEN: i32 = 132;
const ID_SOUND: i32 = 133;
const ID_VOICE: i32 = 134;
const ID_LISTEN: i32 = 135;
const ID_PROTECT: i32 = 136;
const ID_AUTOSTART: i32 = 137;
const ID_HELP: i32 = 140;
const ID_UPDATES: i32 = 138;
const ID_DOCKDELAY: i32 = 139;
const ID_BANNER: i32 = 141;
const ID_MAINT: i32 = 142;
const ID_MAINTVAL: i32 = 143;
const ID_MAINTUNIT: i32 = 144;

// Styles de controle statique (winuser.h).
const SS_CENTER: u32 = 0x0001;
const SS_CENTERIMAGE: u32 = 0x0200;
const SS_ETCHEDHORZ: u32 = 0x0010;

/// Hauteur logique de la fenetre, a 96 ppp.
const BODY_H: f32 = 580.0 + LANG_H;
/// Hauteur de la ligne « Langue ».
const LANG_H: f32 = 44.0;
const BANNER_H: f32 = 36.0;
const BASE_W: f32 = 900.0;

/// Hauteur logique : le bandeau GPO, s'il est affiche, s'ajoute.
fn base_h(banner: bool) -> f32 {
    if banner {
        BODY_H + BANNER_H
    } else {
        BODY_H
    }
}

// Rubriques (bandeaux bleu pale), couleurs du lisere.
const ID_SECTION: i32 = 300; // 300 a 309
const ID_DIAGVIEW: i32 = 154;
const ID_STRIPCOLOR: i32 = 150;
const ID_STRIPCOLOR2: i32 = 151;
const ID_STRIPANIM: i32 = 152;
const ID_STRIPPREVIEW: i32 = 153;
const TIMER_PREVIEW: usize = 7;
/// Choix d'une langue (poste par la toile du drapeau).
const WM_APP_LANG: u32 = WM_APP + 21;
/// Valeurs GWLP_USERDATA des toiles dessinees (0 a 2 : vignettes).
const CANVAS_SWATCH1: isize = 10;
const CANVAS_SWATCH2: isize = 11;
const CANVAS_PREVIEW: isize = 12;
const CANVAS_LANG_FR: isize = 13;
const CANVAS_LANG_EN: isize = 14;
const ID_LANG_FR: i32 = 155;
const ID_LANG_EN: i32 = 156;
const SECTION_BG: (u8, u8, u8) = (218, 234, 252);
const SECTION_INK: (u8, u8, u8) = (22, 62, 130);

struct State {
    hwnd: HWND,
    font: HFONT,
    bold: HFONT,
    banner_brush: HBRUSH,
    section_brush: HBRUSH,
    children: Vec<HWND>,
    /// Couleurs du lisere en cours de choix (0xRRGGBB).
    strip_color: u32,
    strip_color2: u32,
    /// Couleurs personnalisees du selecteur Windows (COLORREF).
    custom: [COLORREF; 16],
    scale: f32,
    locks: Locks,
    base: Config,
    /// Langue choisie dans la fenetre (pas encore validee).
    lang: Lang,
}

thread_local! {
    static ST: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_st<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    ST.with(|c| match c.try_borrow_mut() {
        Ok(mut g) => g.as_mut().map(f),
        Err(_) => None,
    })
}

pub fn register() {
    unsafe {
        let hinst = GetModuleHandleW(null());
        let n = wide(CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(proc_),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: app::load_icon(GetSystemMetrics(SM_CXICON)),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as usize as HBRUSH,
            lpszMenuName: null(),
            lpszClassName: n.as_ptr(),
            hIconSm: app::load_icon(GetSystemMetrics(SM_CXSMICON)),
        };
        RegisterClassExW(&wc);
        let n2 = wide(CLASS_CANVAS);
        let wc2 = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(canvas_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: n2.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc2);
    }
}

/// Ouvre la fenetre, ou la ramene au premier plan si elle l'est deja.
pub fn open() {
    let existing = SETTINGS_HWND.with(|c| c.get());
    if !existing.is_null() {
        unsafe {
            ShowWindow(existing, SW_RESTORE);
            SetForegroundWindow(existing);
        }
        return;
    }
    let Some((owner, cfg, locks)) = with_app(|a| (a.main_hwnd(), a.cfg, a.locks.clone())) else {
        return;
    };
    let mon = if owner.is_null() {
        util::primary_monitor()
    } else {
        util::monitor_of(owner)
    };
    let (_, work) = util::monitor_rects(mon);
    let banner = locks.any();
    let scale = fit_scale(util::monitor_scale(mon), &work, banner);
    let (w, h) = outer_size(scale, banner);
    let title = wide(&window_title());
    let cls = wide(CLASS);
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT | WS_EX_APPWINDOW,
            cls.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            (work.left + work.right - w) / 2,
            (work.top + work.bottom - h) / 2,
            w,
            h,
            owner,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        )
    };
    if hwnd.is_null() {
        return;
    }
    SETTINGS_HWND.with(|c| c.set(hwnd));
    ST.with(|c| {
        *c.borrow_mut() = Some(State {
            hwnd,
            font: null_mut(),
            bold: null_mut(),
            banner_brush: unsafe { CreateSolidBrush(rgb(255, 236, 160)) },
            section_brush: unsafe {
                CreateSolidBrush(rgb(SECTION_BG.0, SECTION_BG.1, SECTION_BG.2))
            },
            children: Vec::new(),
            strip_color: cfg.strip_color,
            strip_color2: cfg.strip_color2,
            custom: [rgb(255, 255, 255); 16],
            scale,
            locks,
            base: cfg,
            lang: cfg.lang,
        })
    });
    build(hwnd, &cfg, scale);
    unsafe {
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(hwnd);
    }
}

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | ((g as u32) << 8) | ((b as u32) << 16)
}

/// Echelle effective : celle de l'ecran, reduite si la fenetre n'y tient pas.
fn fit_scale(dpi_scale: f32, work: &RECT, banner: bool) -> f32 {
    let avail_h = (work.bottom - work.top) as f32 * 0.94;
    let avail_w = (work.right - work.left) as f32 * 0.94;
    dpi_scale
        .min(avail_h / (base_h(banner) + 40.0))
        .min(avail_w / BASE_W)
        .max(0.6)
}

fn outer_size(scale: f32, banner: bool) -> (i32, i32) {
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: (BASE_W * scale) as i32,
        bottom: (base_h(banner) * scale) as i32,
    };
    unsafe {
        AdjustWindowRectEx(
            &mut rc,
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
            0,
            WS_EX_DLGMODALFRAME,
        )
    };
    (rc.right - rc.left, rc.bottom - rc.top)
}

/// Cree (ou recree, apres un changement d'ecran) tous les controles.
fn build(hwnd: HWND, cfg: &Config, scale: f32) {
    // Destruction des anciens controles et polices, emprunt relache avant
    // DestroyWindow.
    let old = with_st(|st| {
        let v = std::mem::take(&mut st.children);
        let fonts = (st.font, st.bold);
        st.font = null_mut();
        st.bold = null_mut();
        st.scale = scale;
        (v, fonts)
    });
    if let Some((children, (f1, f2))) = old {
        for c in children {
            unsafe { DestroyWindow(c) };
        }
        unsafe {
            if !f1.is_null() {
                DeleteObject(f1);
            }
            if !f2.is_null() {
                DeleteObject(f2);
            }
        }
    }
    let Some(locks) = with_st(|st| st.locks.clone()) else {
        return;
    };

    let s = scale;
    let mk_font = |px: f32, weight: i32| unsafe {
        let face = wide("Segoe UI");
        CreateFontW(
            -(px * s).round() as i32,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            face.as_ptr(),
        )
    };
    let font = mk_font(12.5, FW_NORMAL as i32);
    let bold = mk_font(12.5, FW_BOLD as i32);
    let mut kids: Vec<HWND> = Vec::new();

    let px = |v: f32| (v * s).round() as i32;
    let mut add = |class: &str,
                   text: &str,
                   style: u32,
                   id: i32,
                   x: f32,
                   y: f32,
                   w: f32,
                   h: f32,
                   f: HFONT|
     -> HWND {
        let c = wide(class);
        let t = wide(text);
        let h_ = unsafe {
            CreateWindowExW(
                0,
                c.as_ptr(),
                t.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                px(x),
                px(y),
                px(w),
                px(h),
                hwnd,
                id as usize as HMENU,
                GetModuleHandleW(null()),
                null(),
            )
        };
        unsafe { SendMessageW(h_, WM_SETFONT, f as usize, 1) };
        kids.push(h_);
        h_
    };

    let bs_auto_check = BS_AUTOCHECKBOX as u32 | WS_TABSTOP;
    let bs_radio = BS_AUTORADIOBUTTON as u32;
    let cbs = CBS_DROPDOWNLIST as u32 | WS_VSCROLL | WS_TABSTOP;
    let edit = WS_BORDER | WS_TABSTOP | ES_NUMBER as u32 | ES_RIGHT as u32;
    let m = 16.0;
    let gap = 24.0;
    let cw = (BASE_W - 2.0 * m - gap) / 2.0; // largeur d'une colonne
    let lx = m; // colonne de gauche
    let rx = m + cw + gap; // colonne de droite
    let mut top = 10.0;

    if locks.any() {
        add(
            "STATIC",
            t("Certains réglages sont imposés par la stratégie de l'entreprise (GPO).", "Some settings are enforced by your organisation's policy (GPO)."),
            SS_CENTER | SS_CENTERIMAGE,
            ID_BANNER,
            m,
            top,
            BASE_W - 2.0 * m,
            28.0,
            bold,
        );
        top += BANNER_H;
    }

    // Bandeau de rubrique, bleu pale.
    let mut section_n = 0;
    let mut section =
        |add: &mut dyn FnMut(&str, &str, u32, i32, f32, f32, f32, f32, HFONT) -> HWND,
         title: &str,
         x: f32,
         y: f32| {
            add(
                "STATIC",
                &format!("   {title}"),
                SS_CENTERIMAGE,
                ID_SECTION + section_n,
                x,
                y,
                cw,
                24.0,
                bold,
            );
            section_n += 1;
            y + 32.0
        };

    // =========================== colonne de gauche ===========================
    let x = lx + 10.0;
    let mut y = section(&mut add, t("AFFICHAGE", "DISPLAY"), lx, top);
    add(
        "BUTTON",
        t("Fenêtre complète", "Full window"),
        bs_radio | WS_GROUP | WS_TABSTOP,
        ID_MODE,
        x,
        y,
        cw - 20.0,
        20.0,
        font,
    );
    add(
        "BUTTON",
        t("Overlay : boutons flottants", "Overlay: floating buttons"),
        bs_radio,
        ID_MODE + 1,
        x,
        y + 22.0,
        cw - 20.0,
        20.0,
        font,
    );
    add(
        "BUTTON",
        t("Direct : le lancement éteint le PC, sans interface", "Direct: starting it shuts the PC down, no interface"),
        bs_radio,
        ID_MODE + 2,
        x,
        y + 44.0,
        cw - 20.0,
        20.0,
        font,
    );
    add(
        "STATIC",
        t("(Maj au lancement, ou PANIC.exe --settings, pour revenir ici.)", "(Shift at startup, or PANIC.exe --settings, to come back here.)"),
        0,
        -1,
        x + 20.0,
        y + 64.0,
        cw - 40.0,
        18.0,
        font,
    );
    y += 90.0;
    add("STATIC", t("Taille :", "Size:"), 0, -1, x, y + 4.0, 110.0, 20.0, font);
    add(
        "COMBOBOX",
        "",
        cbs | WS_GROUP,
        ID_SIZE,
        x + 120.0,
        y,
        cw - 140.0,
        200.0,
        font,
    );
    y += 32.0;
    add(
        "BUTTON",
        t("Verrouiller la position des boutons flottants", "Lock the position of the floating buttons"),
        bs_auto_check | WS_GROUP,
        ID_LOCK,
        x,
        y,
        cw - 20.0,
        20.0,
        font,
    );
    add(
        "BUTTON",
        t("Fenêtre toujours au premier plan (mode fenêtre)", "Window always on top (window mode)"),
        bs_auto_check,
        ID_TOPMOST,
        x,
        y + 24.0,
        cw - 20.0,
        20.0,
        font,
    );
    y += 58.0;

    y = section(&mut add, t("LISERÉ EN HAUT DE L'ÉCRAN", "STRIP AT THE TOP OF THE SCREEN"), lx, y);
    add(
        "BUTTON",
        t("Replier les boutons en liseré", "Fold the buttons into a strip"),
        bs_auto_check | WS_GROUP,
        ID_DOCK,
        x,
        y + 2.0,
        220.0,
        20.0,
        font,
    );
    add(
        "STATIC",
        t("délai :", "delay:"),
        0,
        -1,
        x + 232.0,
        y + 4.0,
        46.0,
        20.0,
        font,
    );
    add(
        "EDIT",
        "",
        edit,
        ID_DOCKDELAY,
        x + 280.0,
        y,
        64.0,
        24.0,
        font,
    );
    add("STATIC", "ms", 0, -1, x + 350.0, y + 4.0, 30.0, 20.0, font);
    y += 34.0;
    add("STATIC", t("Couleur :", "Colour:"), 0, -1, x, y + 4.0, 110.0, 20.0, font);
    let sw1 = add(
        CLASS_CANVAS,
        "",
        WS_TABSTOP,
        ID_STRIPCOLOR,
        x + 120.0,
        y,
        64.0,
        24.0,
        font,
    );
    unsafe { SetWindowLongPtrW(sw1, GWLP_USERDATA, CANVAS_SWATCH1) };
    add(
        "STATIC",
        t("seconde couleur :", "second colour:"),
        0,
        -1,
        x + 200.0,
        y + 4.0,
        120.0,
        20.0,
        font,
    );
    let sw2 = add(
        CLASS_CANVAS,
        "",
        WS_TABSTOP,
        ID_STRIPCOLOR2,
        x + 322.0,
        y,
        64.0,
        24.0,
        font,
    );
    unsafe { SetWindowLongPtrW(sw2, GWLP_USERDATA, CANVAS_SWATCH2) };
    y += 34.0;
    add(
        "STATIC",
        t("Animation :", "Animation:"),
        0,
        -1,
        x,
        y + 4.0,
        110.0,
        20.0,
        font,
    );
    add(
        "COMBOBOX",
        "",
        cbs | WS_GROUP,
        ID_STRIPANIM,
        x + 120.0,
        y,
        cw - 140.0,
        120.0,
        font,
    );
    y += 34.0;
    add("STATIC", t("Aperçu :", "Preview:"), 0, -1, x, y + 2.0, 110.0, 20.0, font);
    let pv = add(
        CLASS_CANVAS,
        "",
        0,
        ID_STRIPPREVIEW,
        x + 120.0,
        y + 2.0,
        cw - 140.0,
        16.0,
        font,
    );
    unsafe { SetWindowLongPtrW(pv, GWLP_USERDATA, CANVAS_PREVIEW) };
    y += 34.0;

    y = section(&mut add, t("BOUTONS AFFICHÉS  (au moins un)", "BUTTONS SHOWN  (at least one)"), lx, y);
    let col = (cw - 10.0) / 3.0;
    let names = [t("ARRÊT", "SHUTDOWN"), t("REDÉMARRER", "RESTART"), t("SÉCURITÉ", "SECURITY")];
    for k in 0..3 {
        let x0 = lx + 5.0 + col * k as f32;
        let v = add(
            CLASS_CANVAS,
            "",
            0,
            ID_VIGNETTE + k as i32,
            x0 + col / 2.0 - 31.0,
            y,
            62.0,
            62.0,
            font,
        );
        unsafe { SetWindowLongPtrW(v, GWLP_USERDATA, k as isize) };
        add(
            "BUTTON",
            names[k],
            bs_auto_check | if k == 0 { WS_GROUP } else { 0 },
            ID_SHOW + k as i32,
            x0 + col / 2.0 - 52.0,
            y + 68.0,
            108.0,
            20.0,
            font,
        );
    }
    let left_end = y + 96.0;

    // =========================== colonne de droite ===========================
    let x = rx + 10.0;
    let mut y = section(&mut add, t("PROTECTION ET BOUTON VERT", "PROTECTION AND GREEN BUTTON"), rx, top);
    add(
        "STATIC",
        t("Protection :", "Protection:"),
        0,
        -1,
        x,
        y + 4.0,
        110.0,
        20.0,
        font,
    );
    add(
        "COMBOBOX",
        "",
        cbs | WS_GROUP,
        ID_GUARD,
        x + 120.0,
        y,
        cw - 140.0,
        200.0,
        font,
    );
    y += 32.0;
    add(
        "BUTTON",
        t("Protéger aussi le bouton vert", "Protect the green button too"),
        bs_auto_check | WS_GROUP,
        ID_GUARDGREEN,
        x,
        y,
        cw - 20.0,
        20.0,
        font,
    );
    y += 28.0;
    add(
        "STATIC",
        t("Bouton vert :", "Green button:"),
        0,
        -1,
        x,
        y + 4.0,
        110.0,
        20.0,
        font,
    );
    add(
        "COMBOBOX",
        "",
        cbs | WS_GROUP,
        ID_GREEN,
        x + 120.0,
        y,
        cw - 140.0,
        260.0,
        font,
    );
    y += 46.0;

    y = section(&mut add, t("VOIX ET DÉMARRAGE", "VOICE AND STARTUP"), rx, y);
    add(
        "BUTTON",
        t("Annonce vocale à l'ouverture du capot", "Voice announcement when the cover opens"),
        bs_auto_check | WS_GROUP,
        ID_SOUND,
        x,
        y,
        cw - 20.0,
        20.0,
        font,
    );
    y += 28.0;
    add("STATIC", t("Voix :", "Voice:"), 0, -1, x, y + 4.0, 110.0, 20.0, font);
    add(
        "COMBOBOX",
        "",
        cbs | WS_GROUP,
        ID_VOICE,
        x + 120.0,
        y,
        140.0,
        120.0,
        font,
    );
    add(
        "BUTTON",
        t("Écouter", "Listen"),
        BS_PUSHBUTTON as u32 | WS_TABSTOP,
        ID_LISTEN,
        x + 272.0,
        y - 1.0,
        100.0,
        26.0,
        font,
    );
    y += 34.0;
    add(
        "BUTTON",
        t("Protéger « Quitter » (évite la fermeture par mégarde)", "Protect \"Exit\" (prevents closing by mistake)"),
        bs_auto_check | WS_GROUP,
        ID_PROTECT,
        x,
        y,
        cw - 20.0,
        20.0,
        font,
    );
    add(
        "BUTTON",
        t("Lancer PANIC au démarrage de Windows", "Start PANIC with Windows"),
        bs_auto_check,
        ID_AUTOSTART,
        x,
        y + 24.0,
        cw - 20.0,
        20.0,
        font,
    );
    y += 58.0;

    y = section(&mut add, t("MISES À JOUR ET ENTRETIEN", "UPDATES AND MAINTENANCE"), rx, y);
    add(
        "STATIC",
        t("Mises à jour :", "Updates:"),
        0,
        -1,
        x,
        y + 4.0,
        110.0,
        20.0,
        font,
    );
    add(
        "COMBOBOX",
        "",
        cbs | WS_GROUP,
        ID_UPDATES,
        x + 120.0,
        y,
        cw - 140.0,
        120.0,
        font,
    );
    y += 34.0;
    add(
        "BUTTON",
        t("Conseiller un redémarrage après", "Recommend a restart after"),
        bs_auto_check | WS_GROUP,
        ID_MAINT,
        x,
        y + 2.0,
        270.0,
        20.0,
        font,
    );
    add(
        "EDIT",
        "",
        edit,
        ID_MAINTVAL,
        x + 276.0,
        y,
        40.0,
        24.0,
        font,
    );
    add(
        "COMBOBOX",
        "",
        cbs,
        ID_MAINTUNIT,
        x + 322.0,
        y - 1.0,
        cw - 342.0,
        80.0,
        font,
    );
    y += 28.0;
    add(
        "STATIC",
        t("Recommandé : 5 jours  ·  heures : 4 à 72  ·  jours : 1 à 60", "Recommended: 5 days  ·  hours: 4 to 72  ·  days: 1 to 60"),
        0,
        -1,
        x + 18.0,
        y,
        cw - 38.0,
        18.0,
        font,
    );
    y += 28.0;
    add(
        "STATIC",
        t("Vérification :", "Check window:"),
        0,
        -1,
        x,
        y + 4.0,
        110.0,
        20.0,
        font,
    );
    add(
        "COMBOBOX",
        "",
        cbs | WS_GROUP,
        ID_DIAGVIEW,
        x + 120.0,
        y,
        cw - 140.0,
        100.0,
        font,
    );
    let right_end = y + 34.0;

    // ================================ langue =================================
    let y = left_end.max(right_end) + 4.0;
    add(
        "STATIC",
        t("Langue / Language :", "Language / Langue:"),
        0,
        -1,
        lx + 10.0,
        y + 9.0,
        170.0,
        20.0,
        bold,
    );
    let fr = add(
        CLASS_CANVAS,
        "",
        WS_TABSTOP,
        ID_LANG_FR,
        lx + 190.0,
        y,
        136.0,
        36.0,
        font,
    );
    unsafe { SetWindowLongPtrW(fr, GWLP_USERDATA, CANVAS_LANG_FR) };
    let en = add(
        CLASS_CANVAS,
        "",
        WS_TABSTOP,
        ID_LANG_EN,
        lx + 336.0,
        y,
        176.0,
        36.0,
        font,
    );
    unsafe { SetWindowLongPtrW(en, GWLP_USERDATA, CANVAS_LANG_EN) };
    add(
        "STATIC",
        t("(par défaut : la langue de Windows)", "(default: the Windows language)"),
        0,
        -1,
        lx + 526.0,
        y + 10.0,
        BASE_W - lx - 526.0 - m,
        20.0,
        font,
    );

    // ================================= pied ==================================
    let y = y + LANG_H;
    add(
        "STATIC",
        "",
        SS_ETCHEDHORZ,
        -1,
        m,
        y,
        BASE_W - 2.0 * m,
        2.0,
        font,
    );
    let up = tf!(
        "PC redémarré depuis :  {}",
        "PC restarted:  {} ago",
        uptime::format(util::uptime_secs())
    );
    add("STATIC", &up, 0, -1, m, y + 10.0, 420.0, 20.0, bold);
    add(
        "STATIC",
        &format!("© S.BAILLEUL + AI Claude Opus 5 — PANIC {}", panic_core::VERSION),
        0,
        -1,
        m,
        y + 30.0,
        420.0,
        18.0,
        font,
    );
    let by = y + 14.0;
    add(
        "BUTTON",
        t("Aide…", "Help…"),
        BS_PUSHBUTTON as u32 | WS_TABSTOP | WS_GROUP,
        ID_HELP,
        BASE_W - m - 336.0,
        by,
        104.0,
        30.0,
        font,
    );
    add(
        "BUTTON",
        "OK",
        BS_DEFPUSHBUTTON as u32 | WS_TABSTOP,
        IDOK,
        BASE_W - m - 220.0,
        by,
        104.0,
        30.0,
        font,
    );
    add(
        "BUTTON",
        t("Annuler", "Cancel"),
        BS_PUSHBUTTON as u32 | WS_TABSTOP,
        IDCANCEL,
        BASE_W - m - 104.0,
        by,
        104.0,
        30.0,
        font,
    );
    debug_assert!(by + 30.0 + 12.0 <= base_h(locks.any()) + 1.0);

    with_st(|st| {
        st.children = kids;
        st.font = font;
        st.bold = bold;
    });

    fill(hwnd, cfg, &locks);
}

fn item(hwnd: HWND, id: i32) -> HWND {
    unsafe { GetDlgItem(hwnd, id) }
}

fn set_check(hwnd: HWND, id: i32, on: bool) {
    unsafe { SendMessageW(item(hwnd, id), BM_SETCHECK, on as usize, 0) };
}

fn checked(hwnd: HWND, id: i32) -> bool {
    unsafe { SendMessageW(item(hwnd, id), BM_GETCHECK, 0, 0) == 1 }
}

fn combo_fill(hwnd: HWND, id: i32, items: &[&str], sel: usize) {
    let c = item(hwnd, id);
    for it in items {
        let w = wide(it);
        unsafe { SendMessageW(c, CB_ADDSTRING, 0, w.as_ptr() as isize) };
    }
    unsafe { SendMessageW(c, CB_SETCURSEL, sel, 0) };
}

fn set_text(hwnd: HWND, id: i32, text: &str) {
    let w = wide(text);
    unsafe { SetWindowTextW(item(hwnd, id), w.as_ptr()) };
}

fn get_text(hwnd: HWND, id: i32) -> String {
    let mut buf = [0u16; 32];
    let n = unsafe { GetWindowTextW(item(hwnd, id), buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn combo_sel(hwnd: HWND, id: i32) -> usize {
    let r = unsafe { SendMessageW(item(hwnd, id), CB_GETCURSEL, 0, 0) };
    if r < 0 {
        0
    } else {
        r as usize
    }
}

fn enable(hwnd: HWND, id: i32, on: bool) {
    unsafe { EnableWindow(item(hwnd, id), on as i32) };
}

/// Place les valeurs de `cfg` dans les controles, et grise ceux qu'une
/// strategie impose.
fn fill(hwnd: HWND, cfg: &Config, locks: &Locks) {
    for k in 0..3 {
        set_check(hwnd, ID_MODE + k, cfg.mode.index() == k as usize);
    }
    combo_fill(
        hwnd,
        ID_SIZE,
        &BtnSize::ASCENDING.map(|b| b.label()),
        BtnSize::ASCENDING
            .iter()
            .position(|&b| b == cfg.size)
            .unwrap_or(3),
    );
    set_check(hwnd, ID_LOCK, cfg.lock);
    set_check(hwnd, ID_DOCK, cfg.dock);
    set_text(hwnd, ID_DOCKDELAY, &cfg.dock_delay.to_string());
    set_check(hwnd, ID_TOPMOST, cfg.topmost);
    set_check(hwnd, ID_SHOW, cfg.shutdown);
    set_check(hwnd, ID_SHOW + 1, cfg.reboot);
    set_check(hwnd, ID_SHOW + 2, cfg.security);
    combo_fill(
        hwnd,
        ID_GUARD,
        &[
            t("Aucune — un seul clic déclenche", "None — a single click fires"),
            t("Capot de sécurité à soulever", "Safety cover to lift"),
            t("Glace de sécurité à briser", "Safety glass to break"),
        ],
        cfg.guard.index(),
    );
    set_check(hwnd, ID_GUARDGREEN, cfg.guardgreen);
    combo_fill(
        hwnd,
        ID_GREEN,
        &[
            t("Menu de sécurité (verrouiller, tâches…)", "Security menu (lock, tasks…)"),
            t("Ctrl+Alt+Suppr réel (voir l'Aide)", "Real Ctrl+Alt+Del (see Help)"),
            t("Verrouiller la session", "Lock the session"),
            t("Gestionnaire des tâches", "Task Manager"),
            t("Changer d'utilisateur", "Switch user"),
            t("Fermer la session", "Sign out"),
            t("Services Windows (services.msc)", "Windows Services (services.msc)"),
            t("Mettre en veille", "Sleep"),
            t("Mise en veille prolongée", "Hibernate"),
        ],
        cfg.green.index(),
    );
    combo_fill(
        hwnd,
        ID_STRIPANIM,
        &[
            StripAnim::Off,
            StripAnim::LeftToRight,
            StripAnim::RightToLeft,
        ]
        .map(|a| a.label()),
        cfg.strip_anim.index(),
    );
    combo_fill(
        hwnd,
        ID_DIAGVIEW,
        &[DiagView::Simple, DiagView::Expert].map(|d| d.label()),
        cfg.diag_view.index(),
    );
    with_st(|st| {
        st.strip_color = cfg.strip_color;
        st.strip_color2 = cfg.strip_color2;
    });
    update_preview_timer(hwnd);
    set_check(hwnd, ID_SOUND, cfg.sound);
    combo_fill(hwnd, ID_VOICE, &[t("Femme", "Woman"), t("Homme", "Man")], cfg.voice.index());
    set_check(hwnd, ID_PROTECT, cfg.protect);
    set_check(hwnd, ID_AUTOSTART, cfg.autostart);
    combo_fill(
        hwnd,
        ID_UPDATES,
        &[UpdateMode::Off, UpdateMode::Badge, UpdateMode::Prompt].map(|u| u.label()),
        cfg.updates.index(),
    );

    let ra = cfg.restart_after;
    set_check(hwnd, ID_MAINT, ra > 0);
    let (val, days) = match ra {
        0 => (panic_core::config::RESTART_AFTER_DEFAULT / 24, true),
        h if h % 24 == 0 => (h / 24, true),
        h => (h, false),
    };
    set_text(hwnd, ID_MAINTVAL, &val.to_string());
    combo_fill(hwnd, ID_MAINTUNIT, &[t("heures", "hours"), t("jours", "days")], days as usize);

    let l = |k: &str| !locks.is_locked(k);
    enable(hwnd, ID_MAINT, l("restartafter"));
    enable(hwnd, ID_MAINTVAL, l("restartafter"));
    enable(hwnd, ID_MAINTUNIT, l("restartafter"));
    for k in 0..3 {
        enable(hwnd, ID_MODE + k, l("mode"));
    }
    enable(hwnd, ID_SIZE, l("size"));
    enable(hwnd, ID_LOCK, l("lock"));
    enable(hwnd, ID_DOCK, l("dock"));
    enable(hwnd, ID_DOCKDELAY, l("dockdelay"));
    enable(hwnd, ID_TOPMOST, l("topmost"));
    enable(hwnd, ID_SHOW, l("shutdown"));
    enable(hwnd, ID_SHOW + 1, l("reboot"));
    enable(hwnd, ID_SHOW + 2, l("security"));
    enable(hwnd, ID_GUARD, l("guard"));
    enable(hwnd, ID_GUARDGREEN, l("guardgreen"));
    enable(hwnd, ID_GREEN, l("green"));
    enable(hwnd, ID_SOUND, l("sound"));
    enable(hwnd, ID_VOICE, l("voice"));
    enable(hwnd, ID_PROTECT, l("protect"));
    enable(hwnd, ID_AUTOSTART, l("autostart"));
    enable(hwnd, ID_UPDATES, l("updates"));
    enable(hwnd, ID_STRIPCOLOR, l("stripcolor"));
    enable(hwnd, ID_STRIPCOLOR2, l("stripcolor2"));
    enable(hwnd, ID_STRIPANIM, l("stripanim"));
    enable(hwnd, ID_DIAGVIEW, l("diagview"));
    enable(hwnd, ID_LANG_FR, l("lang"));
    enable(hwnd, ID_LANG_EN, l("lang"));
}

/// Relit les controles.
fn read(hwnd: HWND, base: &Config) -> Config {
    let mut c = *base;
    for k in 0..3 {
        if checked(hwnd, ID_MODE + k) {
            c.mode = UiMode::from_index(k as usize).unwrap_or(c.mode);
        }
    }
    c.size = BtnSize::ASCENDING
        .get(combo_sel(hwnd, ID_SIZE))
        .copied()
        .unwrap_or(c.size);
    c.lock = checked(hwnd, ID_LOCK);
    c.dock = checked(hwnd, ID_DOCK);
    if let Ok(v) = get_text(hwnd, ID_DOCKDELAY).trim().parse::<i32>() {
        c.dock_delay = v.clamp(0, panic_core::config::DOCK_DELAY_MAX);
    }
    c.topmost = checked(hwnd, ID_TOPMOST);
    c.shutdown = checked(hwnd, ID_SHOW);
    c.reboot = checked(hwnd, ID_SHOW + 1);
    c.security = checked(hwnd, ID_SHOW + 2);
    c.guard = Guard::from_index(combo_sel(hwnd, ID_GUARD)).unwrap_or(c.guard);
    c.guardgreen = checked(hwnd, ID_GUARDGREEN);
    c.green = GreenAction::from_index(combo_sel(hwnd, ID_GREEN)).unwrap_or(c.green);
    c.sound = checked(hwnd, ID_SOUND);
    c.voice = VoiceSex::from_index(combo_sel(hwnd, ID_VOICE)).unwrap_or(c.voice);
    c.protect = checked(hwnd, ID_PROTECT);
    c.autostart = checked(hwnd, ID_AUTOSTART);
    c.updates = UpdateMode::from_index(combo_sel(hwnd, ID_UPDATES)).unwrap_or(c.updates);
    c.strip_anim = StripAnim::from_index(combo_sel(hwnd, ID_STRIPANIM)).unwrap_or(c.strip_anim);
    c.diag_view = DiagView::from_index(combo_sel(hwnd, ID_DIAGVIEW)).unwrap_or(c.diag_view);
    if let Some(l) = with_st(|st| st.lang) {
        c.lang = l;
    }
    if let Some((c1, c2)) = with_st(|st| (st.strip_color, st.strip_color2)) {
        c.strip_color = c1;
        c.strip_color2 = c2;
    }
    c.restart_after = if checked(hwnd, ID_MAINT) {
        let n = get_text(hwnd, ID_MAINTVAL)
            .trim()
            .parse::<u32>()
            .unwrap_or(0);
        let hours = if combo_sel(hwnd, ID_MAINTUNIT) == 1 {
            n.saturating_mul(24)
        } else {
            n
        };
        if hours == 0 {
            panic_core::config::RESTART_AFTER_DEFAULT
        } else {
            hours.clamp(
                panic_core::config::RESTART_AFTER_MIN,
                panic_core::config::RESTART_AFTER_MAX,
            )
        }
    } else {
        0
    };
    c
}

fn refresh_vignettes(hwnd: HWND) {
    for k in 0..3 {
        unsafe { InvalidateRect(item(hwnd, ID_VIGNETTE + k), null(), 0) };
    }
}

fn close(hwnd: HWND) {
    unsafe { DestroyWindow(hwnd) };
}

/// L'apercu du lisere s'anime seulement si une animation est choisie.
fn update_preview_timer(hwnd: HWND) {
    let animated =
        StripAnim::from_index(combo_sel(hwnd, ID_STRIPANIM)).is_some_and(|a| a != StripAnim::Off);
    unsafe {
        if animated {
            SetTimer(hwnd, TIMER_PREVIEW, 40, None);
        } else {
            KillTimer(hwnd, TIMER_PREVIEW);
        }
        InvalidateRect(item(hwnd, ID_STRIPPREVIEW), null(), 0);
    }
}

/// 0xRRGGBB <-> COLORREF (0x00BBGGRR).
fn to_colorref(c: u32) -> COLORREF {
    rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn from_colorref(c: COLORREF) -> u32 {
    ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF)
}

/// Selecteur de couleur de Windows pour l'une des deux couleurs du lisere.
fn pick_color(hwnd: HWND, second: bool) {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        ChooseColorW, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW,
    };
    let Some((current, mut custom)) = with_st(|st| {
        (
            if second {
                st.strip_color2
            } else {
                st.strip_color
            },
            st.custom,
        )
    }) else {
        return;
    };
    let mut cc: CHOOSECOLORW = unsafe { std::mem::zeroed() };
    cc.lStructSize = std::mem::size_of::<CHOOSECOLORW>() as u32;
    cc.hwndOwner = hwnd;
    cc.rgbResult = to_colorref(current);
    cc.lpCustColors = custom.as_mut_ptr();
    cc.Flags = CC_RGBINIT | CC_FULLOPEN;
    if unsafe { ChooseColorW(&mut cc) } != 0 {
        let c = from_colorref(cc.rgbResult);
        with_st(|st| {
            if second {
                st.strip_color2 = c;
            } else {
                st.strip_color = c;
            }
            st.custom = custom;
        });
        unsafe {
            InvalidateRect(
                item(
                    hwnd,
                    if second {
                        ID_STRIPCOLOR2
                    } else {
                        ID_STRIPCOLOR
                    },
                ),
                null(),
                0,
            );
            InvalidateRect(item(hwnd, ID_STRIPPREVIEW), null(), 0);
        }
    } else {
        with_st(|st| st.custom = custom);
    }
}

/// Titre de la fenetre, dans la langue active.
fn window_title() -> String {
    tf!("PANIC {} — Paramètres", "PANIC {} — Settings", panic_core::VERSION)
}

/// Clic sur un drapeau : la fenetre passe aussitot dans cette langue, en
/// gardant ce qui a deja ete modifie. Rien n'est enregistre avant OK.
fn choose_lang(hwnd: HWND, lang: Lang) {
    let Some((base, scale)) = with_st(|st| (st.base, st.scale)) else {
        return;
    };
    let mut draft = read(hwnd, &base);
    draft.lang = lang;
    with_st(|st| st.lang = lang);
    super::reg::apply_language(lang);
    build(hwnd, &draft, scale);
    let title = wide(&window_title());
    unsafe {
        SetWindowTextW(hwnd, title.as_ptr());
        SetFocus(item(hwnd, if lang == Lang::En { ID_LANG_EN } else { ID_LANG_FR }));
    }
}

/// Toile d'un choix de langue : drapeau(x) et nom, cadre bleu si choisi.
unsafe fn paint_lang_canvas(hwnd: HWND, hdc: HDC, k: isize, w: i32, h: i32) {
    let Some(mut c) = Canvas::new(w, h, false) else {
        return;
    };
    let face = GetSysColor(COLOR_BTNFACE);
    let bg = argb(
        255,
        (face & 0xFF) as u8,
        ((face >> 8) & 0xFF) as u8,
        ((face >> 16) & 0xFF) as u8,
    );
    c.clear(bg);
    let s = with_st(|st| st.scale).unwrap_or(1.0);
    let english = k == CANVAS_LANG_EN;
    // Langue effective affichee : celle choisie, ou celle de Windows (Auto).
    let current = panic_core::i18n::en();
    let picked = english == current;
    let (wf, hf) = (w as f32, h as f32);
    let frame = super::gdip::Path::new();
    frame.round_rect(1.0, 1.0, wf - 2.0, hf - 2.0, 6.0 * s);
    if picked {
        c.fill_path(
            &super::gdip::Brush::solid(argb(255, SECTION_BG.0, SECTION_BG.1, SECTION_BG.2)),
            &frame,
        );
    }
    let focused = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() == hwnd;
    c.draw_path(
        &super::gdip::Pen::new(
            if picked || focused {
                argb(255, 0, 120, 215)
            } else {
                argb(255, 160, 160, 160)
            },
            if picked { 2.0 * s } else { s },
        ),
        &frame,
    );
    let fh = hf * 0.52;
    let fw = fh * 1.5;
    let fy = (hf - fh) / 2.0;
    let mut x = 8.0 * s;
    if english {
        draw::flag_uk(&c, x, fy, fw * 1.2, fh);
        draw::flag_frame(&c, x, fy, fw * 1.2, fh, s);
        x += fw * 1.2 + 4.0 * s;
        draw::flag_us(&c, x, fy, fw, fh);
        draw::flag_frame(&c, x, fy, fw, fh, s);
        x += fw;
    } else {
        draw::flag_fr(&c, x, fy, fw, fh);
        draw::flag_frame(&c, x, fy, fw, fh, s);
        x += fw;
    }
    let enabled = IsWindowEnabled(hwnd) != 0;
    let font = super::gdip::Font::new(13.0 * s, if picked { 1 } else { 0 });
    c.text(
        if english { "English" } else { "Français" },
        &font,
        if enabled {
            argb(255, 22, 30, 44)
        } else {
            argb(255, 140, 140, 140)
        },
        x + 8.0 * s,
        0.0,
        wf - x - 12.0 * s,
        hf,
        false,
    );
    c.flush();
    BitBlt(hdc, 0, 0, w, h, c.dc, 0, 0, SRCCOPY);
}

fn on_ok(hwnd: HWND) {
    let Some(base) = with_st(|st| st.base) else {
        return;
    };
    let draft = read(hwnd, &base);
    if draft.visible_buttons() == 0 {
        util::message(
            hwnd,
            t("PANIC — Paramètres", "PANIC — Settings"),
            t("Au moins un bouton doit rester affiché.", "At least one button must remain visible."),
            util::Icon::Warning,
        );
        return;
    }
    close(hwnd);
    let fx = with_app(|a| a.apply_settings(&draft)).unwrap_or_default();
    app::run_fx(fx);
}

unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = (wp & 0xFFFF) as i32;
            let code = ((wp >> 16) & 0xFFFF) as u32;
            match id {
                IDOK => on_ok(hwnd),
                IDCANCEL => close(hwnd),
                ID_HELP => {
                    super::help::open();
                }
                ID_LISTEN => {
                    let v =
                        VoiceSex::from_index(combo_sel(hwnd, ID_VOICE)).unwrap_or(VoiceSex::Woman);
                    super::sound::play(ButtonKind::Off, v);
                }
                x if (ID_SHOW..ID_SHOW + 3).contains(&x) && code == BN_CLICKED => {
                    // Au moins un bouton reste affiche.
                    if !(0..3).any(|k| checked(hwnd, ID_SHOW + k)) {
                        set_check(hwnd, x, true);
                    }
                    refresh_vignettes(hwnd);
                }
                ID_GREEN | ID_GUARD if code == CBN_SELCHANGE => refresh_vignettes(hwnd),
                ID_STRIPANIM if code == CBN_SELCHANGE => update_preview_timer(hwnd),
                _ => {}
            }
            return 0;
        }
        WM_APP_LANG => {
            let lang = Lang::from_index(wp).unwrap_or(Lang::Fr);
            choose_lang(hwnd, lang);
            return 0;
        }
        WM_TIMER if wp == TIMER_PREVIEW => {
            InvalidateRect(item(hwnd, ID_STRIPPREVIEW), null(), 0);
            return 0;
        }
        WM_CTLCOLORSTATIC => {
            let ctl = lp as HWND;
            let id = GetDlgCtrlID(ctl);
            if (ID_SECTION..ID_SECTION + 10).contains(&id) {
                // Rubriques : bandeau bleu pale, titre bleu fonce.
                let hdc = wp as HDC;
                SetTextColor(hdc, rgb(SECTION_INK.0, SECTION_INK.1, SECTION_INK.2));
                SetBkColor(hdc, rgb(SECTION_BG.0, SECTION_BG.1, SECTION_BG.2));
                if let Some(b) = with_st(|st| st.section_brush) {
                    return b as isize;
                }
            }
            if id == ID_BANNER {
                let hdc = wp as HDC;
                SetTextColor(hdc, rgb(90, 60, 0));
                SetBkColor(hdc, rgb(255, 236, 160));
                if let Some(b) = with_st(|st| st.banner_brush) {
                    return b as isize;
                }
            }
        }
        WM_DPICHANGED => {
            let suggested = *(lp as *const RECT);
            let dpi_scale = (wp & 0xFFFF) as f32 / 96.0;
            let (_, work) = util::monitor_rects(util::monitor_of(hwnd));
            let banner = with_st(|st| st.locks.any()).unwrap_or(false);
            let scale = fit_scale(dpi_scale, &work, banner);
            let base = with_st(|st| st.base).unwrap_or_default();
            let draft = read(hwnd, &base);
            let (w, h) = outer_size(scale, banner);
            SetWindowPos(
                hwnd,
                null_mut(),
                suggested.left,
                suggested.top,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            build(hwnd, &draft, scale);
            return 0;
        }
        WM_CLOSE => {
            close(hwnd);
            return 0;
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_PREVIEW);
            let res = ST.with(|c| c.try_borrow_mut().ok().and_then(|mut g| g.take()));
            if let Some(st) = res {
                if !st.font.is_null() {
                    DeleteObject(st.font);
                }
                if !st.bold.is_null() {
                    DeleteObject(st.bold);
                }
                DeleteObject(st.banner_brush);
                DeleteObject(st.section_brush);
                let _ = st.hwnd;
            }
            SETTINGS_HWND.with(|c| c.set(null_mut()));
            // Langue essayee puis abandonnee (Annuler) : retour a la langue
            // en vigueur. Apres OK, les reglages relus la reappliquent.
            if let Some(l) = with_app(|a| a.cfg.lang) {
                super::reg::apply_language(l);
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

/// Pastilles de couleur du lisere et apercu (anime) du lisere.
unsafe fn paint_color_canvas(hwnd: HWND, hdc: HDC, parent: HWND, k: isize, w: i32, h: i32) {
    let Some(mut c) = Canvas::new(w, h, false) else {
        return;
    };
    let face = GetSysColor(COLOR_BTNFACE);
    let bg = argb(
        255,
        (face & 0xFF) as u8,
        ((face >> 8) & 0xFF) as u8,
        ((face >> 16) & 0xFF) as u8,
    );
    c.clear(bg);
    let (c1, c2) = with_st(|st| (st.strip_color, st.strip_color2)).unwrap_or((
        panic_core::config::STRIP_COLOR_DEFAULT,
        panic_core::config::STRIP_COLOR2_DEFAULT,
    ));
    let s = with_st(|st| st.scale).unwrap_or(1.0);
    let (wf, hf) = (w as f32, h as f32);
    if k == CANVAS_PREVIEW {
        let anim = StripAnim::from_index(combo_sel(parent, ID_STRIPANIM)).unwrap_or(StripAnim::Off);
        draw::strip(
            &c,
            wf,
            hf,
            s,
            &draw::StripStyle {
                color: c1,
                color2: c2,
                anim,
                t: util::now_ms(),
            },
        );
    } else {
        let col = if k == CANVAS_SWATCH2 { c2 } else { c1 };
        let enabled = IsWindowEnabled(hwnd) != 0;
        let p = super::gdip::Path::new();
        p.round_rect(1.0, 1.0, wf - 2.0, hf - 2.0, 4.0 * s);
        let fill = 0xFF00_0000 | col;
        c.fill_path(
            &super::gdip::Brush::solid(if enabled {
                fill
            } else {
                super::gdip::fade(fill, 0.5)
            }),
            &p,
        );
        let focused = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() == hwnd;
        c.draw_path(
            &super::gdip::Pen::new(
                if focused {
                    argb(255, 0, 120, 215)
                } else {
                    argb(255, 110, 110, 110)
                },
                if focused { 2.0 * s } else { s },
            ),
            &p,
        );
    }
    c.flush();
    BitBlt(hdc, 0, 0, w, h, c.dc, 0, 0, SRCCOPY);
}

/// Vignette d'un bouton : un clic coche ou decoche « Afficher ».
unsafe extern "system" fn canvas_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let k = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as i32;
            let parent = GetParent(hwnd);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
            if k as isize == CANVAS_LANG_FR || k as isize == CANVAS_LANG_EN {
                paint_lang_canvas(hwnd, hdc, k as isize, w, h);
                EndPaint(hwnd, &ps);
                return 0;
            }
            if k as isize >= CANVAS_SWATCH1 {
                paint_color_canvas(hwnd, hdc, parent, k as isize, w, h);
                EndPaint(hwnd, &ps);
                return 0;
            }
            if let Some(mut c) = Canvas::new(w, h, false) {
                let face = GetSysColor(COLOR_BTNFACE);
                let bg = argb(
                    255,
                    (face & 0xFF) as u8,
                    ((face >> 8) & 0xFF) as u8,
                    ((face >> 16) & 0xFF) as u8,
                );
                c.clear(bg);
                let kind = match k {
                    0 => ButtonKind::Off,
                    1 => ButtonKind::Reboot,
                    _ => ButtonKind::Sas,
                };
                let green = GreenAction::from_index(combo_sel(parent, ID_GREEN))
                    .unwrap_or(GreenAction::Menu);
                let on = checked(parent, ID_SHOW + k);
                let r = w.min(h) as f32 / 2.0 * 0.9;
                draw::button(
                    &c,
                    &ButtonView {
                        kind,
                        cx: w as f32 / 2.0,
                        cy: h as f32 / 2.0,
                        r,
                        guard: Guard::None,
                        protected: false,
                        phase: Phase::Closed,
                        open: 0.0,
                        remaining: 0.0,
                        since_armed: None,
                        hit: (0.5, 0.5),
                        green,
                        ring: false,
                        focused: false,
                        badge: draw::Badge::None,
                    },
                );
                if !on {
                    // Bouton masque : vignette voilee.
                    c.fill_rect(
                        &super::gdip::Brush::solid(super::gdip::fade(bg, 0.72)),
                        0.0,
                        0.0,
                        w as f32,
                        h as f32,
                    );
                }
                c.flush();
                BitBlt(hdc, 0, 0, w, h, c.dc, 0, 0, SRCCOPY);
            }
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_LBUTTONDOWN | WM_KEYUP
            if matches!(
                GetWindowLongPtrW(hwnd, GWLP_USERDATA),
                CANVAS_SWATCH1 | CANVAS_SWATCH2
            ) =>
        {
            // Pastille de couleur : clic, ou Espace quand elle a le focus.
            if msg == WM_KEYUP && wp as u16 != VK_SPACE {
                return 0;
            }
            if IsWindowEnabled(hwnd) == 0 {
                return 0;
            }
            SetFocus(hwnd);
            let second = GetWindowLongPtrW(hwnd, GWLP_USERDATA) == CANVAS_SWATCH2;
            pick_color(GetParent(hwnd), second);
            return 0;
        }
        WM_LBUTTONDOWN | WM_KEYUP
            if matches!(
                GetWindowLongPtrW(hwnd, GWLP_USERDATA),
                CANVAS_LANG_FR | CANVAS_LANG_EN
            ) =>
        {
            if msg == WM_KEYUP && wp as u16 != VK_SPACE {
                return 0;
            }
            if IsWindowEnabled(hwnd) == 0 {
                return 0;
            }
            let lang = if GetWindowLongPtrW(hwnd, GWLP_USERDATA) == CANVAS_LANG_EN {
                Lang::En
            } else {
                Lang::Fr
            };
            // La toile est detruite par la reconstruction : on poste.
            PostMessageW(GetParent(hwnd), WM_APP_LANG, lang as usize, 0);
            return 0;
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        WM_LBUTTONDOWN => {
            let k = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as i32;
            if k as isize == CANVAS_PREVIEW {
                return 0;
            }
            let parent = GetParent(hwnd);
            let cb = item(parent, ID_SHOW + k);
            if IsWindowEnabled(cb) != 0 {
                SendMessageW(cb, BM_CLICK, 0, 0);
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}
