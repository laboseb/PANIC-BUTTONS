//! Petits outils communs a toute la coquille Win32 : chaines larges, journal,
//! boites de message, horloge, mise a l'echelle DPI.

use panic_core::i18n::t;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND,
    MB_TOPMOST,
};

/// Chaine terminee par un zero, en UTF-16, pour l'API Windows.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Chaine UTF-16 sans zero final (pour GDI+, qui prend une longueur).
pub fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Relit une chaine UTF-16 terminee par un zero.
pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Horloge monotone en millisecondes.
pub fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

/// Secondes ecoulees depuis le demarrage du noyau (comme le « Temps
/// d'activite » du Gestionnaire des taches : la veille est comptee).
///
/// Pour essai : `PANIC_SIMULER_ALLUMAGE=<heures>` ajoute ce nombre d'heures,
/// pour voir le redemarrage d'entretien sans attendre des jours.
pub fn uptime_secs() -> u64 {
    use std::sync::OnceLock;
    static EXTRA: OnceLock<u64> = OnceLock::new();
    let extra = *EXTRA.get_or_init(|| {
        std::env::var("PANIC_SIMULER_ALLUMAGE")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map_or(0, |h| h * 3600)
    });
    now_ms() / 1000 + extra
}

// ---------------------------------------------------------------------------
//  Boites de message
// ---------------------------------------------------------------------------

/// Titre des boites de message.
pub fn app_title() -> &'static str {
    t("PANIC — Arrêt / Redémarrage d'urgence", "PANIC — Emergency shutdown / restart")
}

pub enum Icon {
    Info,
    Warning,
    Error,
}

pub fn message(owner: HWND, title: &str, text: &str, icon: Icon) {
    let t = wide(title);
    let m = wide(text);
    let i = match icon {
        Icon::Info => MB_ICONINFORMATION,
        Icon::Warning => MB_ICONWARNING,
        Icon::Error => MB_ICONERROR,
    };
    unsafe {
        MessageBoxW(
            owner,
            m.as_ptr(),
            t.as_ptr(),
            MB_OK | i | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
}

// ---------------------------------------------------------------------------
//  Journal %TEMP%\PANIC.log
// ---------------------------------------------------------------------------

struct Log {
    path: PathBuf,
    debug: bool,
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);

/// Active le journal. `debug` ajoute les evenements verbeux.
pub fn log_open(debug: bool) {
    let path = std::env::temp_dir().join("PANIC.log");
    if let Ok(mut g) = LOG.lock() {
        *g = Some(Log { path, debug });
    }
}

fn log_write(text: &str, verbose: bool) {
    let Ok(g) = LOG.lock() else { return };
    let Some(log) = g.as_ref() else { return };
    if verbose && !log.debug {
        return;
    }
    let mut st = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut st) };
    let line = format!(
        "{:02}:{:02}:{:02}.{:03}  {}\r\n",
        st.wHour, st.wMinute, st.wSecond, st.wMilliseconds, text
    );
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log.path) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// Evenement du journal (ecrit seulement avec --log).
pub fn log(text: &str) {
    log_write(text, false);
}

/// Evenement verbeux (ecrit seulement avec --debug).
pub fn debug(text: &str) {
    log_write(text, true);
}

// ---------------------------------------------------------------------------
//  Ecrans et DPI
// ---------------------------------------------------------------------------

/// Facteur d'echelle d'un moniteur (1.0 a 96 ppp).
pub fn monitor_scale(mon: HMONITOR) -> f32 {
    let mut x = 96u32;
    let mut y = 96u32;
    let hr = unsafe { GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    if hr != 0 || x == 0 {
        return 1.0;
    }
    x as f32 / 96.0
}

pub fn monitor_at(x: i32, y: i32) -> HMONITOR {
    unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) }
}

pub fn primary_monitor() -> HMONITOR {
    unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) }
}

pub fn monitor_of(hwnd: HWND) -> HMONITOR {
    unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }
}

/// Rectangles complet et utile (sans barre des taches) d'un moniteur.
pub fn monitor_rects(mon: HMONITOR) -> (RECT, RECT) {
    let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if unsafe { GetMonitorInfoW(mon, &mut mi) } == 0 {
        let r = RECT {
            left: 0,
            top: 0,
            right: 1024,
            bottom: 768,
        };
        return (r, r);
    }
    (mi.rcMonitor, mi.rcWork)
}

/// Le point est-il sur un moniteur reellement branche ?
pub fn point_on_a_monitor(x: i32, y: i32) -> bool {
    use windows_sys::Win32::Graphics::Gdi::MONITOR_DEFAULTTONULL;
    !unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) }.is_null()
}
