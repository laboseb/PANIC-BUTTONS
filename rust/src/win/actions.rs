//! Les actions elles-memes : arret, redemarrage, et les entrees du bouton vert.

use panic_core::i18n::t;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, LUID};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES,
    TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Shutdown::{
    ExitWindowsEx, InitiateShutdownW, LockWorkStation, EWX_FORCE, EWX_FORCEIFHUNG, EWX_LOGOFF,
    EWX_POWEROFF, EWX_REBOOT, EWX_SHUTDOWN, SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_OTHER,
    SHTDN_REASON_MINOR_OTHER, SHUTDOWN_FORCE_OTHERS, SHUTDOWN_FORCE_SELF, SHUTDOWN_GRACE_OVERRIDE,
    SHUTDOWN_INSTALL_UPDATES, SHUTDOWN_RESTART,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, GetCurrentProcess, OpenProcessToken, CREATE_NO_WINDOW, PROCESS_INFORMATION,
    STARTUPINFOW,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::util::{log, wide};

/// Active `SeShutdownPrivilege` sur le jeton du processus. Ce privilege
/// appartient par defaut a tout utilisateur interactif ; il faut seulement
/// l'activer avant d'appeler `ExitWindowsEx`.
fn enable_shutdown_privilege() -> bool {
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        ) == 0
        {
            return false;
        }
        let name = wide("SeShutdownPrivilege");
        let mut luid = LUID {
            LowPart: 0,
            HighPart: 0,
        };
        let mut ok = LookupPrivilegeValueW(null(), name.as_ptr(), &mut luid) != 0;
        if ok {
            let mut tp: TOKEN_PRIVILEGES = std::mem::zeroed();
            tp.PrivilegeCount = 1;
            tp.Privileges[0].Luid = luid;
            tp.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
            AdjustTokenPrivileges(token, 0, &tp, 0, null_mut(), null_mut());
            // AdjustTokenPrivileges reussit meme si le privilege manque :
            // c'est GetLastError qui le dit (ERROR_NOT_ALL_ASSIGNED = 1300).
            ok = GetLastError() == 0;
        }
        CloseHandle(token);
        ok
    }
}

/// Lance un programme du systeme, sans fenetre, sans attendre.
fn spawn(cmdline: &str) -> bool {
    let mut cmd = wide(cmdline);
    unsafe {
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let ok = CreateProcessW(
            null(),
            cmd.as_mut_ptr(),
            null(),
            null(),
            0,
            CREATE_NO_WINDOW,
            null(),
            null(),
            &si,
            &mut pi,
        ) != 0;
        if ok {
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
        }
        ok
    }
}

fn system_dir() -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    format!(r"{root}\System32")
}

/// Arret (`reboot = false`) ou redemarrage force immediat.
///
/// Redemarrage : `InitiateShutdownW` (installe les mises a jour en attente),
/// sinon `ExitWindowsEx` ; arret : `ExitWindowsEx`. En cas de refus, repli sur
/// `%SystemRoot%\System32\shutdown.exe /s|/r /f /t 0`.
pub fn power(reboot: bool) -> Result<(), String> {
    let priv_ok = enable_shutdown_privilege();
    log(&format!(
        "action : {} (privilege {})",
        if reboot { "redemarrage" } else { "arret" },
        if priv_ok { "actif" } else { "refuse" }
    ));
    let flags = if reboot {
        EWX_REBOOT
    } else {
        EWX_SHUTDOWN | EWX_POWEROFF
    } | EWX_FORCE
        | EWX_FORCEIFHUNG;
    let reason = SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_MINOR_OTHER | SHTDN_REASON_FLAG_PLANNED;
    // Redemarrage : InitiateShutdownW avec SHUTDOWN_INSTALL_UPDATES, comme
    // « Mettre a jour et redemarrer » du menu Demarrer — les mises a jour
    // en attente d'installation s'installent pendant le redemarrage. S'il
    // n'y en a aucune, c'est un redemarrage normal. L'arret d'urgence (rouge)
    // reste immediat : il n'installe rien.
    if reboot {
        let f = SHUTDOWN_RESTART
            | SHUTDOWN_INSTALL_UPDATES
            | SHUTDOWN_FORCE_OTHERS
            | SHUTDOWN_FORCE_SELF
            | SHUTDOWN_GRACE_OVERRIDE;
        let rc = unsafe { InitiateShutdownW(null(), null(), 0, f, reason) };
        if rc == 0 {
            log("InitiateShutdownW : redemarrage avec installation des mises a jour");
            return Ok(());
        }
        log(&format!(
            "InitiateShutdownW refuse (erreur {rc}), repli sur ExitWindowsEx"
        ));
    }
    if unsafe { ExitWindowsEx(flags, reason) } != 0 {
        return Ok(());
    }
    let err = unsafe { GetLastError() };
    log(&format!(
        "ExitWindowsEx refuse (erreur {err}), repli sur shutdown.exe"
    ));
    let cmd = format!(
        "\"{}\\shutdown.exe\" {}",
        system_dir(),
        if reboot { "/r /f /t 0" } else { "/s /f /t 0" }
    );
    if spawn(&cmd) {
        return Ok(());
    }
    Err(t("L'opération n'a pas pu être déclenchée.\n\n\
         Le privilège d'arrêt du système a probablement été refusé par une \
         stratégie de groupe ou par l'administrateur de ce poste.",
         "The operation could not be started.\n\n\
         The system shutdown privilege was probably denied by a \
         group policy or by this PC's administrator.")
        .into())
}

/// Verrouiller la session.
pub fn lock_session() -> bool {
    unsafe { LockWorkStation() != 0 }
}

/// Gestionnaire des taches. Passe par le shell, qui gere l'elevation que
/// demande taskmgr.exe sur certains postes.
pub fn task_manager() -> bool {
    let verb = wide("open");
    let file = wide("taskmgr.exe");
    let r = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    r as usize > 32
}

/// Ouvre la page Windows Update des Parametres de Windows et y lance la
/// recherche de mises a jour : c'est la que les mises a jour disponibles se
/// telechargent et s'installent (un redemarrage ne le fait pas).
pub fn open_windows_update() -> bool {
    let verb = wide("open");
    // La page qui lance d'elle-meme la recherche n'existe qu'a partir de
    // Windows 10 1709 : sur 1607 (LTSB 2016), la page Windows Update simple.
    let uris: &[&str] = if super::reg::windows_build() >= 16299 {
        &[
            "ms-settings:windowsupdate-action",
            "ms-settings:windowsupdate",
        ]
    } else {
        &["ms-settings:windowsupdate"]
    };
    for &uri in uris {
        let file = wide(uri);
        let r = unsafe {
            ShellExecuteW(
                null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        if r as usize > 32 {
            return true;
        }
    }
    log("ouverture de Windows Update impossible");
    false
}

/// Changer d'utilisateur : deconnecte la session (elle reste ouverte) et
/// revient a l'ecran d'accueil. `tsdiscon.exe` est absent des editions
/// Famille : on verrouille alors la session, ce qui mene au meme ecran.
pub fn switch_user() -> bool {
    let exe = format!(r"{}\tsdiscon.exe", system_dir());
    if std::path::Path::new(&exe).exists() && spawn(&format!("\"{exe}\"")) {
        return true;
    }
    lock_session()
}

/// Console des services Windows (services.msc). Un compte standard la voit
/// en lecture ; demarrer ou arreter un service demande les droits
/// d'administrateur, que Windows reclame lui-meme (UAC).
pub fn services() -> bool {
    let verb = wide("open");
    let file = wide("services.msc");
    let r = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    let ok = r as usize > 32;
    if !ok {
        log("ouverture de la console des services impossible");
    }
    ok
}

/// Fermer la session (les applications sont invitees a se fermer).
pub fn logoff() -> bool {
    unsafe { ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_MAJOR_OTHER) != 0 }
}

/// Le vrai Ctrl+Alt+Suppr, par `SendSAS` de `sas.dll`.
///
/// Windows ne l'honore que si l'appelant tourne avec l'attribut UIAccess
/// (manifeste `uiAccess="true"`, ce qui impose un executable signe et
/// installe dans Program Files ou System32) et si la strategie
/// `SoftwareSASGeneration` est activee pour les applications. Sans ces
/// conditions, `SendSAS` ne fait rien et ne le dit pas : on les verifie donc
/// avant, et on renvoie `false` pour que l'appelant affiche l'explication puis
/// le menu de securite.
pub fn send_sas() -> bool {
    if !has_ui_access() {
        log("SendSAS : le processus n'a pas l'attribut UIAccess");
        return false;
    }
    let policy = super::reg::software_sas_generation();
    if policy != 2 && policy != 3 {
        log(&format!(
            "SendSAS : strategie SoftwareSASGeneration = {policy}"
        ));
        return false;
    }
    let exe = super::reg::exe_path().to_lowercase();
    let pf = std::env::var("ProgramFiles")
        .unwrap_or_else(|_| r"C:\Program Files".into())
        .to_lowercase();
    let sys = system_dir().to_lowercase();
    if !(exe.starts_with(&pf) || exe.starts_with(&sys)) {
        log("SendSAS : PANIC.exe n'est pas dans Program Files ni System32");
        return false;
    }
    unsafe {
        let dll = wide("sas.dll");
        let h = LoadLibraryW(dll.as_ptr());
        if h.is_null() {
            return false;
        }
        let Some(f) = GetProcAddress(h, c"SendSAS".as_ptr() as *const u8) else {
            return false;
        };
        let send: extern "system" fn(i32) = std::mem::transmute(f);
        send(0); // FALSE : appelant qui n'est pas un service
    }
    true
}

/// Le jeton du processus porte-t-il l'attribut UIAccess ?
fn has_ui_access() -> bool {
    use windows_sys::Win32::Security::{GetTokenInformation, TokenUIAccess};
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut value = 0u32;
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenUIAccess,
            &mut value as *mut u32 as *mut core::ffi::c_void,
            4,
            &mut len,
        ) != 0;
        CloseHandle(token);
        ok && value != 0
    }
}

/// Ce que Windows permet sur ce PC : mise en veille, veille prolongee.
#[derive(Clone, Copy, Debug, Default)]
pub struct PowerCaps {
    /// Veille classique (S1 a S3).
    pub sleep: bool,
    /// Veille moderne (S0 basse consommation) : pas de S3, l'extinction de
    /// l'ecran fait entrer le PC en veille.
    pub modern_standby: bool,
    /// Veille prolongee : S4 disponible et fichier hiberfil.sys present.
    pub hibernate: bool,
}

impl PowerCaps {
    /// La mise en veille est-elle possible d'une facon ou d'une autre ?
    pub fn can_sleep(self) -> bool {
        self.sleep || self.modern_standby
    }
}

/// Interroge Windows (lecture seule, sans droit particulier).
pub fn power_caps() -> PowerCaps {
    use windows_sys::Win32::System::Power::{
        GetPwrCapabilities, IsPwrHibernateAllowed, IsPwrSuspendAllowed,
        SYSTEM_POWER_CAPABILITIES,
    };
    unsafe {
        let mut caps: SYSTEM_POWER_CAPABILITIES = std::mem::zeroed();
        let have = GetPwrCapabilities(&mut caps);
        PowerCaps {
            sleep: IsPwrSuspendAllowed(),
            modern_standby: have && caps.AoAc,
            hibernate: IsPwrHibernateAllowed() && (!have || caps.HiberFilePresent),
        }
    }
}

/// Mise en veille (`hibernate = false`) ou en veille prolongee.
///
/// `SetSuspendState` demande seulement `SeShutdownPrivilege`, que possede
/// tout utilisateur interactif. Sur un PC a veille moderne (sans S3), la
/// mise en veille passe par l'extinction de l'ecran, comme le bouton
/// d'alimentation.
pub fn suspend(hibernate: bool) -> Result<(), String> {
    use windows_sys::Win32::System::Power::SetSuspendState;
    let caps = power_caps();
    log(&format!(
        "action : {} (veille={} veille moderne={} veille prolongee={})",
        if hibernate { "veille prolongee" } else { "mise en veille" },
        caps.sleep,
        caps.modern_standby,
        caps.hibernate
    ));
    if hibernate && !caps.hibernate {
        return Err(t(
            "La mise en veille prolongée n'est pas activée sur ce PC.\n\n\
             Un administrateur peut l'activer avec la commande  powercfg /hibernate on\n\
             (invite de commandes en tant qu'administrateur).",
            "Hibernation is not enabled on this PC.\n\n\
             An administrator can enable it with the command  powercfg /hibernate on\n\
             (command prompt run as administrator).",
        )
        .into());
    }
    if !hibernate && !caps.sleep && caps.modern_standby {
        // Veille moderne : extinction de l'ecran (SC_MONITORPOWER, 2).
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SendMessageTimeoutW, HWND_BROADCAST, SC_MONITORPOWER, SMTO_ABORTIFHUNG,
            WM_SYSCOMMAND,
        };
        let mut r = 0usize;
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SYSCOMMAND,
                SC_MONITORPOWER as usize,
                2,
                SMTO_ABORTIFHUNG,
                2000,
                &mut r,
            );
        }
        return Ok(());
    }
    if !hibernate && !caps.sleep {
        return Err(t(
            "La mise en veille n'est pas disponible sur ce PC \
             (désactivée par le matériel, le pilote graphique ou une stratégie).",
            "Sleep is not available on this PC \
             (disabled by the hardware, the graphics driver or a policy).",
        )
        .into());
    }
    let _ = enable_shutdown_privilege();
    if unsafe { SetSuspendState(hibernate, false, false) } {
        Ok(())
    } else {
        let err = unsafe { GetLastError() };
        log(&format!("SetSuspendState refuse (erreur {err})"));
        Err(t(
            "Windows a refusé la mise en veille. Une stratégie de groupe ou un \
             programme (lecture vidéo, sauvegarde, présentation) l'empêche peut-être.",
            "Windows refused to go to sleep. A group policy or a program \
             (video playback, backup, presentation) may be preventing it.",
        )
        .into())
    }
}
