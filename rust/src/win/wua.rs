//! Interrogation de l'Agent Windows Update (WUA), par COM.
//!
//! Trois questions, posees sur un fil d'execution a part pour ne jamais
//! figer l'interface :
//!
//! 1. `SystemInformation.RebootRequired` — l'indicateur officiel de Windows
//!    Update : des mises a jour sont installees et attendent le redemarrage.
//! 2. Une recherche **hors ligne** (cache local, aucun acces au reseau ni au
//!    serveur WSUS) des mises a jour pas encore installees : systeme, et
//!    pilotes (y compris facultatifs, seulement montres). Un redemarrage ne
//!    les installe PAS : PANIC propose d'ouvrir Windows Update.
//! 3. L'historique : ce qui a ete installe avec succes (pour ecarter ce que le
//!    cache n'a pas encore raye, et lister ce qui attend le redemarrage).
//!
//! Le registre seul ne suffit pas : selon la version de Windows 10/11 et le
//! mode de distribution (Windows Update, WSUS, orchestrateur), les cles
//! `RebootRequired` et `RebootPending` ne sont pas toujours posees.

use panic_core::i18n::t;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

use panic_core::updates::{kb_numbers, Item};
use windows::core::{Interface, BSTR};
use windows::Win32::Foundation::VARIANT_FALSE;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::UpdateAgent::{
    orcSucceeded, orcSucceededWithErrors, uoInstallation, utDriver, ISystemInformation, IUpdate,
    IUpdate3, IUpdateSearcher, IUpdateSession, SystemInformation, UpdateSession,
};

/// Resultat d'une interrogation.
#[derive(Clone, Debug, Default)]
pub struct WuaReport {
    /// Heure du releve (`util::now_ms`).
    pub at: u64,
    /// Windows Update signale qu'un redemarrage est requis.
    pub reboot_required: bool,
    /// Mises a jour pas encore installees (systeme et pilotes). Un simple
    /// redemarrage ne les installe pas : c'est Windows Update qui s'en
    /// charge, a son heure ou a la demande.
    pub available: Vec<Item>,
    /// Installees avec succes depuis le dernier demarrage : ce que le
    /// redemarrage va finaliser.
    pub since_boot: Vec<String>,
    /// Mises a jour que le cache local donne encore « a installer » alors que
    /// l'historique les montre installees avec succes : ecartees.
    pub settled: usize,
    /// Ce qui n'a pas pu etre interroge (service arrete, strategie...).
    pub errors: Vec<String>,
}

impl WuaReport {
    /// Nombre de mises a jour qui comptent pour l'alerte (hors facultatives).
    pub fn required(&self) -> usize {
        panic_core::updates::required(&self.available)
    }
}

/// Non installees, non masquees. Les facultatives (BrowseOnly) sont tries
/// ensuite : pilotes gardes (montres seulement), apercus ecartes.
const CRITERIA: &str = "IsInstalled=0 and IsHidden=0";

/// Classification « Definition Updates » (Defender et consorts).
const DEFINITION_UPDATES: &str = "e0789628-ce08-4437-be74-2495b842f43b";
/// Classification « Security Updates ».
const SECURITY_UPDATES: &str = "0fa1201d-4330-4fa8-8ae9-b877473b6441";

fn categories(u: &IUpdate) -> Vec<String> {
    unsafe {
        let Ok(cats) = u.Categories() else {
            return Vec::new();
        };
        let n = cats.Count().unwrap_or(0);
        (0..n)
            .filter_map(|i| {
                cats.get_Item(i)
                    .and_then(|c| c.CategoryID())
                    .ok()
                    .map(|id| id.to_string().to_ascii_lowercase())
            })
            .collect()
    }
}

/// Taille de telechargement (DECIMAL entier, en octets).
fn size_of(u: &IUpdate) -> u64 {
    unsafe {
        match u.MaxDownloadSize() {
            Ok(d) if d.Hi32 == 0 => d.Anonymous2.Lo64,
            _ => 0,
        }
    }
}

/// Ce que l'historique de Windows Update montre comme installe avec succes.
#[derive(Default)]
struct Installed {
    ids: HashSet<String>,
    kbs: HashSet<String>,
    since_boot: Vec<String>,
}

impl Installed {
    fn contains_update(&self, u: &IUpdate) -> bool {
        unsafe {
            if let Ok(id) = u.Identity().and_then(|i| i.UpdateID()) {
                if self.ids.contains(&id.to_string().to_ascii_lowercase()) {
                    return true;
                }
            }
            let title = u.Title().map(|t| t.to_string()).unwrap_or_default();
            let kbs = kb_numbers(&title);
            !kbs.is_empty() && kbs.iter().all(|k| self.kbs.contains(k))
        }
    }
}

/// Date OLE (jours depuis le 30/12/1899, UTC) du dernier demarrage.
fn boot_ole_date() -> f64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let boot = now - super::util::uptime_secs() as f64;
    boot / 86_400.0 + 25_569.0
}

/// Installations reussies, d'apres l'historique (les 300 dernieres entrees).
fn installed_history(searcher: &IUpdateSearcher) -> Installed {
    let mut h = Installed::default();
    let boot = boot_ole_date();
    unsafe {
        let total = searcher.GetTotalHistoryCount().unwrap_or(0);
        if total <= 0 {
            return h;
        }
        let Ok(list) = searcher.QueryHistory(0, total.min(300)) else {
            return h;
        };
        let n = list.Count().unwrap_or(0);
        for i in 0..n {
            let Ok(e) = list.get_Item(i) else { continue };
            if e.Operation().ok() != Some(uoInstallation) {
                continue;
            }
            let ok =
                matches!(e.ResultCode(), Ok(c) if c == orcSucceeded || c == orcSucceededWithErrors);
            if !ok {
                continue;
            }
            if let Ok(id) = e.UpdateIdentity().and_then(|i| i.UpdateID()) {
                h.ids.insert(id.to_string().to_ascii_lowercase());
            }
            let title = e.Title().map(|t| t.to_string()).unwrap_or_default();
            h.kbs.extend(kb_numbers(&title));
            // Une minute de marge : l'horloge et la date d'historique ne
            // sont pas au meme instant pres.
            let recent = e.Date().is_ok_and(|d| d > boot - 1.0 / 1440.0);
            if recent && !title.is_empty() && !h.since_boot.contains(&title) {
                h.since_boot.push(title);
            }
        }
    }
    h
}

static RUNNING: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicU64 = AtomicU64::new(0);

/// Une interrogation est-elle en cours ?
pub fn running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

/// Une interrogation tourne-t-elle depuis plus de `ms` ? (service Windows
/// Update bloque) — son dernier resultat ne doit alors plus faire foi.
pub fn stuck(now: u64, ms: u64) -> bool {
    RUNNING.load(Ordering::SeqCst) && now.saturating_sub(STARTED.load(Ordering::SeqCst)) > ms
}

static RESULT: Mutex<Option<WuaReport>> = Mutex::new(None);

/// Lance une interrogation en arriere-plan, si aucune n'est en cours.
pub fn start() {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    STARTED.store(super::util::now_ms(), Ordering::SeqCst);
    let spawned = std::thread::Builder::new().name("wua".into()).spawn(|| {
        let report = query();
        if let Ok(mut g) = RESULT.lock() {
            *g = Some(report);
        }
        RUNNING.store(false, Ordering::SeqCst);
    });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::SeqCst);
    }
}

/// Recupere le resultat de la derniere interrogation terminee, s'il y en a un.
pub fn take() -> Option<WuaReport> {
    RESULT.lock().ok().and_then(|mut g| g.take())
}

fn query() -> WuaReport {
    let mut r = WuaReport::default();
    unsafe {
        let init = CoInitializeEx(None, COINIT_MULTITHREADED);
        // 1. Indicateur de redemarrage.
        match CoCreateInstance::<_, ISystemInformation>(&SystemInformation, None, CLSCTX_ALL) {
            Ok(si) => match si.RebootRequired() {
                Ok(v) => r.reboot_required = v.as_bool(),
                Err(e) => r.errors.push(format!("RebootRequired : {e}")),
            },
            Err(e) => r.errors.push(format!("SystemInformation : {e}")),
        }
        // 2 et 3. Mises a jour non installees (cache local), historique.
        match CoCreateInstance::<_, IUpdateSession>(&UpdateSession, None, CLSCTX_ALL) {
            Ok(session) => {
                let _ = session.SetClientApplicationID(&BSTR::from("PANIC"));
                match session.CreateUpdateSearcher() {
                    Ok(searcher) => {
                        let _ = searcher.SetOnline(VARIANT_FALSE);
                        let done = installed_history(&searcher);
                        r.since_boot = done.since_boot.clone();
                        match searcher.Search(&BSTR::from(CRITERIA)) {
                            Ok(result) => {
                                if let Ok(list) = result.Updates() {
                                    let n = list.Count().unwrap_or(0);
                                    for i in 0..n {
                                        let Ok(u) = list.get_Item(i) else { continue };
                                        if let Some(item) = examine(&u, &done, &mut r.settled) {
                                            r.available.push(item);
                                        }
                                    }
                                }
                            }
                            Err(e) => r.errors.push(format!("recherche : {e}")),
                        }
                    }
                    Err(e) => r.errors.push(format!("CreateUpdateSearcher : {e}")),
                }
            }
            Err(e) => r.errors.push(format!("UpdateSession : {e}")),
        }
        if init.is_ok() {
            CoUninitialize();
        }
    }
    simulate(&mut r);
    r.at = super::util::now_ms();
    r
}

/// Une mise a jour du cache : a montrer, ou a ecarter (`None`).
fn examine(u: &IUpdate, done: &Installed, settled: &mut usize) -> Option<Item> {
    unsafe {
        let cats = categories(u);
        // Definitions antivirus : Windows les installe seul, en silence,
        // plusieurs fois par jour. Rien a demander.
        if cats.iter().any(|c| c == DEFINITION_UPDATES) {
            return None;
        }
        let driver = u.Type().is_ok_and(|t| t == utDriver);
        let optional = u
            .cast::<IUpdate3>()
            .and_then(|u3| u3.BrowseOnly())
            .is_ok_and(|b| b.as_bool());
        // Facultatives hors pilotes (apercus, previews) : ecartees.
        if optional && !driver {
            return None;
        }
        // Deja installee d'apres l'historique : le cache local n'est pas
        // encore a jour. Ne plus la compter.
        if done.contains_update(u) {
            *settled += 1;
            return None;
        }
        let severity = u.MsrcSeverity().map(|s| s.to_string()).unwrap_or_default();
        Some(Item {
            title: u
                .Title()
                .map(|t| t.to_string())
                .unwrap_or_else(|_| t("Mise à jour", "Update").into()),
            downloaded: u.IsDownloaded().is_ok_and(|b| b.as_bool()),
            driver,
            optional,
            security: !severity.is_empty() || cats.iter().any(|c| c == SECURITY_UPDATES),
            size: size_of(u),
        })
    }
}

/// Pour essai : `PANIC_SIMULER_MAJ=installer` simule l'etape 1 (avec deux
/// pilotes facultatifs), `PANIC_SIMULER_MAJ=pilotes` seulement des pilotes
/// facultatifs (aucune alerte attendue).
fn simulate(r: &mut WuaReport) {
    let Ok(v) = std::env::var("PANIC_SIMULER_MAJ") else {
        return;
    };
    let v = v.to_ascii_lowercase();
    let mo = 1024 * 1024;
    if v == "installer" {
        r.available.push(Item {
            title: t("Mise à jour de sécurité pour Microsoft .NET 8.0 (KB5133966) — simulation",
                "Security Update for Microsoft .NET 8.0 (KB5133966) — simulation")
                .into(),
            security: true,
            size: 68 * mo,
            ..Item::default()
        });
        r.available.push(Item {
            title: t("Mise à jour cumulative pour Windows 11, version 24H2 (KB5066835) — simulation",
                "Cumulative Update for Windows 11, version 24H2 (KB5066835) — simulation")
                .into(),
            downloaded: true,
            security: true,
            size: 412 * mo,
            ..Item::default()
        });
    }
    if v == "installer" || v == "pilotes" {
        r.available.push(Item {
            title: "Intel Corporation — Display — 32.0.101.6913 (simulation)".into(),
            driver: true,
            optional: true,
            size: 610 * mo,
            ..Item::default()
        });
        r.available.push(Item {
            title: "Realtek Semiconductor Corp. — Audio — 6.0.9737.1 (simulation)".into(),
            driver: true,
            optional: true,
            size: 45 * mo,
            ..Item::default()
        });
    }
}
