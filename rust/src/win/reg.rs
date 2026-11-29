//! Acces au registre : reglages de l'utilisateur, strategies, lancement
//! automatique.

use panic_core::i18n::t;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteValueW, RegEnumValueW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ,
    KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
};

use super::util::{from_wide, wide};
use panic_core::config;

pub use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER as HKCU;

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

fn open(root: HKEY, path: &str, access: u32) -> Option<Key> {
    let p = wide(path);
    let mut h: HKEY = std::ptr::null_mut();
    let r = unsafe { RegOpenKeyExW(root, p.as_ptr(), 0, access, &mut h) };
    (r == ERROR_SUCCESS).then_some(Key(h))
}

fn create(root: HKEY, path: &str) -> Option<Key> {
    let p = wide(path);
    let mut h: HKEY = std::ptr::null_mut();
    let r = unsafe {
        RegCreateKeyExW(
            root,
            p.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_READ | KEY_WRITE,
            std::ptr::null(),
            &mut h,
            std::ptr::null_mut(),
        )
    };
    (r == ERROR_SUCCESS).then_some(Key(h))
}

/// Toutes les valeurs REG_DWORD d'une cle, sous forme de couples (nom, valeur).
/// Une cle absente donne une liste vide : c'est le cas normal sans GPO.
pub fn read_dwords(root: HKEY, path: &str) -> Vec<(String, i32)> {
    let mut out = Vec::new();
    let Some(k) = open(root, path, KEY_READ) else {
        return out;
    };
    let mut index = 0u32;
    loop {
        let mut name = [0u16; 256];
        let mut name_len = name.len() as u32;
        let mut ty = 0u32;
        let mut data = [0u8; 8];
        let mut data_len = data.len() as u32;
        let r = unsafe {
            RegEnumValueW(
                k.0,
                index,
                name.as_mut_ptr(),
                &mut name_len,
                std::ptr::null(),
                &mut ty,
                data.as_mut_ptr(),
                &mut data_len,
            )
        };
        index += 1;
        if r == ERROR_SUCCESS {
            if ty == REG_DWORD && data_len == 4 {
                let v = i32::from_le_bytes([data[0], data[1], data[2], data[3]]);
                out.push((from_wide(&name[..name_len as usize]), v));
            }
        } else if r == windows_sys::Win32::Foundation::ERROR_MORE_DATA {
            // Valeur trop longue pour etre un DWORD : on l'ignore.
            continue;
        } else {
            break;
        }
        if index > 4096 {
            break;
        }
    }
    out
}

/// Lit une valeur DWORD isolee.
pub fn read_dword(root: HKEY, path: &str, name: &str) -> Option<u32> {
    let k = open(root, path, KEY_READ)?;
    let n = wide(name);
    let mut ty = 0u32;
    let mut v = 0u32;
    let mut len = 4u32;
    let r = unsafe {
        RegQueryValueExW(
            k.0,
            n.as_ptr(),
            std::ptr::null(),
            &mut ty,
            &mut v as *mut u32 as *mut u8,
            &mut len,
        )
    };
    (r == ERROR_SUCCESS && ty == REG_DWORD).then_some(v)
}

/// Chaine REG_SZ de `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion`.
fn current_version_string(name: &str) -> Option<String> {
    let k = open(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        KEY_READ,
    )?;
    let n = wide(name);
    let mut ty = 0u32;
    let mut buf = [0u16; 128];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe {
        RegQueryValueExW(
            k.0,
            n.as_ptr(),
            std::ptr::null(),
            &mut ty,
            buf.as_mut_ptr() as *mut u8,
            &mut len,
        )
    };
    (r == ERROR_SUCCESS && ty == REG_SZ).then(|| from_wide(&buf).trim().to_string())
}

#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}

/// Windows est-il affiche en francais (langue d'interface de l'utilisateur) ?
pub fn windows_is_french() -> bool {
    // LANG_FRENCH = 0x0C, quelle que soit la variante (France, Belgique,
    // Canada, Suisse...).
    let lang = unsafe { GetUserDefaultUILanguage() };
    lang & 0x3FF == 0x0C
}

/// Applique la langue de l'interface choisie dans la configuration.
pub fn apply_language(lang: panic_core::Lang) {
    panic_core::i18n::set_english(lang.is_english(windows_is_french()));
}

/// Numero de build de Windows (`CurrentBuildNumber`), 0 si illisible.
/// 14393 = Windows 10 1607 (LTSB 2016), 16299 = 1709, 22000 = Windows 11.
pub fn windows_build() -> u32 {
    current_version_string("CurrentBuildNumber")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// Windows en clair : « Windows 11 24H2 · build 26100 », « Windows 10 1607 ·
/// build 14393 ». (`ProductName` dit encore « Windows 10 » sur Windows 11 :
/// on se fie au numero de build.)
pub fn windows_label() -> String {
    let build = windows_build();
    let name = if build >= 22000 {
        "Windows 11"
    } else {
        "Windows 10"
    };
    let version = current_version_string("DisplayVersion")
        .or_else(|| current_version_string("ReleaseId"))
        .unwrap_or_default();
    match (build, version.is_empty()) {
        (0, _) => t("Windows (version inconnue)", "Windows (unknown version)").into(),
        (b, true) => format!("{name} · build {b}"),
        (b, false) => format!("{name} {version} · build {b}"),
    }
}

/// Ecrit une liste de valeurs DWORD. Renvoie `false` si la cle n'a pas pu
/// etre ouverte en ecriture.
pub fn write_dwords(root: HKEY, path: &str, values: &[(&str, i32)]) -> bool {
    let Some(k) = create(root, path) else {
        return false;
    };
    let mut ok = true;
    for (name, value) in values {
        let n = wide(name);
        let bytes = value.to_le_bytes();
        let r = unsafe { RegSetValueExW(k.0, n.as_ptr(), 0, REG_DWORD, bytes.as_ptr(), 4) };
        ok &= r == ERROR_SUCCESS;
    }
    ok
}

/// Efface tous les reglages de l'utilisateur (`--reset`).
pub fn delete_user_settings() {
    let p = wide(config::REG_USER_KEY);
    unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, p.as_ptr()) };
}

/// Chemin complet de l'executable en cours.
pub fn exe_path() -> String {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "PANIC.exe".into())
}

/// Inscrit ou retire PANIC du lancement automatique de la session
/// (`HKCU\...\Run`, valeur `PANIC`). Aucun droit administrateur requis.
pub fn set_autostart(on: bool) -> bool {
    if on {
        let Some(k) = create(HKEY_CURRENT_USER, config::REG_RUN_KEY) else {
            return false;
        };
        let n = wide(config::REG_RUN_VALUE);
        let data = wide(&format!("\"{}\"", exe_path()));
        let r = unsafe {
            RegSetValueExW(
                k.0,
                n.as_ptr(),
                0,
                REG_SZ,
                data.as_ptr() as *const u8,
                (data.len() * 2) as u32,
            )
        };
        r == ERROR_SUCCESS
    } else {
        let Some(k) = open(HKEY_CURRENT_USER, config::REG_RUN_KEY, KEY_WRITE) else {
            return true;
        };
        let n = wide(config::REG_RUN_VALUE);
        unsafe { RegDeleteValueW(k.0, n.as_ptr()) };
        true
    }
}

/// Lecture des trois couches : reglages de l'utilisateur, puis strategies.
pub struct Layers {
    pub user: Vec<(String, i32)>,
    pub policy_user: Vec<(String, i32)>,
    pub policy_machine: Vec<(String, i32)>,
}

pub fn read_layers() -> Layers {
    Layers {
        user: read_dwords(HKEY_CURRENT_USER, config::REG_USER_KEY),
        policy_user: read_dwords(HKEY_CURRENT_USER, config::REG_POLICY_KEY_HKCU),
        policy_machine: read_dwords(HKEY_LOCAL_MACHINE, config::REG_POLICY_KEY_HKLM),
    }
}

/// Valeur de la strategie systeme requise par SendSAS (bouton vert).
pub fn software_sas_generation() -> u32 {
    read_dword(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System",
        "SoftwareSASGeneration",
    )
    .unwrap_or(0)
}

/// Des mises a jour Windows attendent-elles un redemarrage pour s'appliquer ?
///
/// Renvoie les signaux trouves (vide : rien en attente). Lecture seule, sans
/// droit administrateur :
/// * `...\WindowsUpdate\Auto Update\RebootRequired` — Windows Update (et
///   WSUS) a installe des mises a jour qui attendent le redemarrage ;
/// * `...\Component Based Servicing\RebootPending` — la maintenance des
///   composants Windows attend le redemarrage (`PackagesPending` n'est
///   qu'indicatif : il reste souvent pose apres le redemarrage) ;
/// * `SOFTWARE\Microsoft\Updates`, valeur `UpdateExeVolatile` non nulle —
///   une installation de mise a jour est en cours de finalisation.
///
/// `PendingFileRenameOperations` n'est volontairement pas lu : beaucoup de
/// logiciels (antivirus, pilotes) le remplissent, ce qui donnerait de fausses
/// alertes en permanence.
///
/// Pour essai : la variable d'environnement `PANIC_SIMULER_MAJ=1` simule des
/// mises a jour en attente.
pub fn pending_updates() -> Vec<&'static str> {
    update_signals()
        .into_iter()
        .filter(|(what, on)| *on && !what.ends_with(INDICATIVE))
        .map(|(what, _)| what)
        .collect()
}

/// Signal affiche au diagnostic mais qui ne declenche rien : `PackagesPending`
/// reste souvent pose bien apres le redemarrage, d'ou une pastille qui ne
/// s'efface jamais.
const INDICATIVE: &str = "(indicatif)";

/// Etat de chacun des signaux du registre (pour le diagnostic).
pub fn update_signals() -> Vec<(&'static str, bool)> {
    const CV: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion";
    let key = |sub: &str| open(HKEY_LOCAL_MACHINE, &format!("{CV}{sub}"), KEY_READ).is_some();
    vec![
        (
            "simulation (PANIC_SIMULER_MAJ=1)",
            std::env::var("PANIC_SIMULER_MAJ").is_ok_and(|v| v == "1"),
        ),
        (
            "WindowsUpdate\\Auto Update\\RebootRequired",
            key(r"\WindowsUpdate\Auto Update\RebootRequired"),
        ),
        (
            "Component Based Servicing\\RebootPending",
            key(r"\Component Based Servicing\RebootPending"),
        ),
        (
            "Component Based Servicing\\PackagesPending (indicatif)",
            key(r"\Component Based Servicing\PackagesPending"),
        ),
        (
            "Updates\\UpdateExeVolatile",
            read_dword(
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\Microsoft\Updates",
                "UpdateExeVolatile",
            )
            .is_some_and(|v| v != 0),
        ),
    ]
}
