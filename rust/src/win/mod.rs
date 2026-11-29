//! La coquille Win32 de PANIC : tout ce qui parle a Windows.
//!
//! Ordre de priorite des reglages, du plus faible au plus fort :
//! valeurs par defaut, `HKCU\Software\PanicButton`, strategie HKCU, strategie
//! HKLM, ligne de commande.

mod actions;
mod app;
mod diagwin;
mod draw;
mod gdip;
mod help;
mod reg;
mod settings;
mod sound;
mod updwin;
mod util;
mod wua;

use panic_core::i18n::t;
use panic_core::tf;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::Console::{
    AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Controls::{
    InitCommonControlsEx, ICC_STANDARD_CLASSES, ICC_WIN95_CLASSES, INITCOMMONCONTROLSEX,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, FindWindowW, GetMessageW, IsDialogMessageW, PostMessageW, TranslateMessage,
    MSG,
};

use panic_core::cli::{self, Action};
use panic_core::config::{self, UiMode};

use util::{log, wide, Icon};

/// Code de sortie quand une cle ou une valeur est refusee — comportement de la
/// version C++, sur lequel comptent les scripts de deploiement.
const EXIT_BAD_ARGS: i32 = 2;

/// Ecrit sur la console de l'appelant, s'il y en a une (invite de commandes,
/// script, redirection). Renvoie `false` si PANIC a ete lance sans console.
fn console_out(text: &str) -> bool {
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        if h.is_null() || h == INVALID_HANDLE_VALUE {
            return false;
        }
    }
    use std::io::Write;
    let mut out = std::io::stdout();
    let text = text.replace("\r\n", "\n").replace('\n', "\r\n");
    out.write_all(text.as_bytes()).is_ok() && out.flush().is_ok()
}

fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("PLANTAGE : {info}");
        log(&msg);
        util::message(
            null_mut(),
            t("PANIC — erreur interne", "PANIC — internal error"),
            &tf!(
                "PANIC a rencontré une erreur interne et doit se fermer.\n\n{info}\n\n\
                 Relancez avec  PANIC.exe --log  pour un journal complet dans %TEMP%\\PANIC.log",
                "PANIC hit an internal error and must close.\n\n{info}\n\n\
                 Run  PANIC.exe --log  again for a full log in %TEMP%\\PANIC.log"
            ),
            Icon::Error,
        );
    }));
}

/// Previent une instance deja ouverte (message enregistre `kind`).
fn notify_running(pick: impl Fn(&app::Msgs) -> u32) -> bool {
    let m = app::msgs();
    let msg = pick(&m);
    for class in [app::CLASS_MAIN, app::CLASS_OVERLAY] {
        let c = wide(class);
        let h = unsafe { FindWindowW(c.as_ptr(), null()) };
        if !h.is_null() {
            unsafe { PostMessageW(h, msg, 0, 0) };
            return true;
        }
    }
    false
}

fn message_loop() -> i32 {
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    loop {
        let r = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if r <= 0 {
            break;
        }
        // Navigation au clavier (Tab, Echap...) dans la fenetre Parametres.
        // L'aide gere elle-meme son clavier (defilement, Echap).
        let settings = app::SETTINGS_HWND.with(|c| c.get());
        if !settings.is_null() && unsafe { IsDialogMessageW(settings, &msg) } != 0 {
            continue;
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    msg.wParam as i32
}

fn init_ui() -> Option<gdip::Gdiplus> {
    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES | ICC_WIN95_CLASSES,
        };
        InitCommonControlsEx(&icc);
    }
    let g = gdip::Gdiplus::start();
    app::register_classes();
    settings::register();
    help::register();
    g
}

pub fn run() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Outil de documentation (non documente) : illustrations de l'aide et
    // fenetres de proposition, en images, pour le mode d'emploi PDF.
    if args.first().map(String::as_str) == Some("--export-figures") {
        let dir = std::path::PathBuf::from(args.get(1).cloned().unwrap_or_else(|| ".".into()));
        let s = args
            .get(2)
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(2.0);
        // Langue des figures : 3e argument « en » ou « fr » (defaut fr).
        panic_core::i18n::set_english(args.get(3).is_some_and(|l| l == "en"));
        let _g = init_ui();
        let n = help::export_figures(&dir, s)
            + updwin::export_samples(&dir, s)
            + diagwin::export_samples(&dir, s);
        return if n > 0 { 0 } else { 1 };
    }
    // Langue de l'interface des le depart (messages de la ligne de
    // commande, aide) ; la configuration effective la confirmera.
    reg::apply_language(app::load_user().lang);
    let parsed = cli::parse(&args);
    if parsed.log {
        util::log_open(parsed.debug);
        log(&format!(
            "=== demarrage, ligne de commande : {}",
            args.join(" ")
        ));
    }
    install_panic_hook();

    // --- actions sans configuration ------------------------------------------
    match parsed.action {
        Action::Help => {
            // Depuis une invite de commandes, le texte suffit ; sinon,
            // la fenetre d'aide.
            if console_out(&cli::usage()) {
                return 0;
            }
            let _g = init_ui();
            help::open();
            return message_loop();
        }
        Action::Version => {
            let text = format!(
                "PANIC {}\n(c) S. BAILLEUL + AI Claude Opus 5\n",
                panic_core::VERSION
            );
            if !console_out(&text) {
                util::message(null_mut(), util::app_title(), &text, Icon::Info);
            }
            return 0;
        }
        _ => {}
    }

    // --- reglages de l'utilisateur, puis ligne de commande ------------------------
    let mut user = if parsed.reset {
        reg::delete_user_settings();
        reg::set_autostart(false);
        log("--reset : reglages de l'utilisateur effaces");
        config::Config::default()
    } else {
        app::load_user()
    };
    // Le mode force (--overlay, --window) ne vaut que pour ce lancement : il
    // n'est pas enregistre.
    let mut for_user = parsed.clone();
    for_user.force_mode = None;
    let refused = for_user.apply_to(&mut user);

    let mut errors: Vec<String> = parsed.errors.clone();
    errors.extend(refused.iter().map(|e| e.to_string()));
    for e in &errors {
        log(&format!("ligne de commande : {e}"));
    }

    if !parsed.sets.is_empty() {
        reg::write_dwords(reg::HKCU, config::REG_USER_KEY, &user.to_registry());
        let touches_autostart = parsed
            .sets
            .iter()
            .any(|(k, _)| config::find_setting(k).is_some_and(|s| s.keys[0] == "autostart"));
        if touches_autostart {
            reg::set_autostart(user.autostart);
        }
        log(&format!("reglages ecrits : {}", user.log_line()));
    }
    if (!parsed.sets.is_empty() || parsed.reset) && !parsed.run {
        // Une instance ouverte relit aussitot ses reglages.
        notify_running(|m| m.reload);
    }

    if parsed.is_write_only() {
        if !errors.is_empty() {
            console_out(&format!("PANIC : {}\n", errors.join("\nPANIC : ")));
            return EXIT_BAD_ARGS;
        }
        return 0;
    }

    // --- configuration effective ---------------------------------------------------
    let (cfg, locks) = app::load_config(&user, parsed.force_mode);
    if parsed.log {
        log(&cfg.log_line());
    }
    if locks.is_locked("autostart") {
        reg::set_autostart(cfg.autostart);
    }

    match parsed.action {
        Action::ShowConfig => {
            let mut text = cfg.show_config(&|k| locks.is_locked(k));
            text.push_str(&tf!(
                "\nPC redémarré depuis : {}\n\nRéglages : HKCU\\{}\nStratégie : HKLM\\{}\n",
                "\nPC restarted: {} ago\n\nSettings: HKCU\\{}\nPolicy: HKLM\\{}\n",
                panic_core::uptime::format(util::uptime_secs()),
                config::REG_USER_KEY,
                config::REG_POLICY_KEY_HKLM
            ));
            if !console_out(&text) {
                util::message(null_mut(), "PANIC — configuration", &text, Icon::Info);
            }
            return if errors.is_empty() { 0 } else { EXIT_BAD_ARGS };
        }
        Action::ShutdownNow | Action::RebootNow => {
            let reboot = parsed.action == Action::RebootNow;
            log(if reboot {
                "--reboot : redemarrage force immediat"
            } else {
                "--now : arret force immediat"
            });
            return match actions::power(reboot) {
                Ok(()) => 0,
                Err(e) => {
                    util::message(null_mut(), util::app_title(), &e, Icon::Error);
                    1
                }
            };
        }
        _ => {}
    }

    // --- mode direct : aucune interface -------------------------------------------
    let shift = app::shift_held();
    if cfg.mode == UiMode::Direct && parsed.action == Action::Normal && !shift {
        log("mode direct : arret immediat");
        return match actions::power(false) {
            Ok(()) => 0,
            Err(e) => {
                util::message(null_mut(), util::app_title(), &e, Icon::Error);
                1
            }
        };
    }

    // --- instance unique --------------------------------------------------------------
    let name = wide(config::SINGLE_INSTANCE_MUTEX);
    let mutex = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
    if !mutex.is_null() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        let settings = parsed.action == Action::Settings || shift;
        let found = notify_running(|m| if settings { m.settings } else { m.show });
        log(&format!(
            "instance deja ouverte (fenetre trouvee : {found})"
        ));
        unsafe { CloseHandle(mutex) };
        return 0;
    }

    // --- interface ------------------------------------------------------------------------
    let _gdiplus = init_ui();
    app::install(app::App::new(user, parsed.force_mode));
    app::create_view();
    if !errors.is_empty() {
        util::message(
            null_mut(),
            util::app_title(),
            &tf!("Ligne de commande :\n\n{}", "Command line:\n\n{}", errors.join("\n")),
            Icon::Warning,
        );
    }
    let open_settings = parsed.action == Action::Settings || (shift && cfg.mode == UiMode::Direct);
    if open_settings {
        settings::open();
    }
    let code = message_loop();
    log("=== sortie normale de la boucle de messages");
    if !mutex.is_null() {
        unsafe { CloseHandle(mutex) };
    }
    code
}
