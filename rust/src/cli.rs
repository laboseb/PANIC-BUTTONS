//! Analyse de la ligne de commande.
//!
//! Releve a l'identique sur `PANIC.exe`. Deux familles d'arguments :
//!
//! **Les reglages**, tous introduits par `--config` :
//!
//! ```text
//!   PANIC.exe --config mode=overlay --config size=petit
//!   PANIC.exe --config=son=0
//!   PANIC.exe --config mode=overlay,size=2,son=0        (groupes)
//!   PANIC.exe --config dock=1 shutdown=0 voice=homme    (a la suite)
//! ```
//!
//! La commande ecrit les reglages puis rend la main immediatement, sans
//! afficher d'interface. Elle renvoie 0 si tout est accepte, 2 si une cle ou
//! une valeur est inconnue. `--run` enchaine sur le lancement normal.
//!
//! **Les actions et les options** :
//!
//! ```text
//!   PANIC.exe --now           arret immediat, sans interface ni annonce
//!   PANIC.exe --reboot        redemarrage immediat
//!   PANIC.exe --settings      ouvre l'interface et les parametres
//!   PANIC.exe --overlay       force le mode overlay pour ce lancement
//!   PANIC.exe --window        force le mode fenetre pour ce lancement
//!   PANIC.exe --show-config   affiche la configuration effective
//!   PANIC.exe --reset         efface tous les reglages de l'utilisateur
//!   PANIC.exe --help          ouvre l'aide
//!   PANIC.exe --log           journal dans %TEMP%\PANIC.log
//! ```
//!
//! Les prefixes `--`, `-` et `/` sont equivalents, pour que les memes lignes
//! fonctionnent depuis `cmd`, depuis PowerShell et depuis une GPO.
//!
//! Les reglages sont appliques dans l'ordre d'apparition : le dernier gagne.

use crate::config::{CfgError, Config, UiMode};

/// Ce que la ligne de commande demande de faire.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Action {
    /// Lancement normal selon les reglages enregistres.
    #[default]
    Normal,
    /// `--now` : arret immediat, sans interface ni annonce.
    ShutdownNow,
    /// `--reboot` : redemarrage immediat.
    RebootNow,
    /// `--settings` : interface plus boite de parametres.
    Settings,
    /// `--show-config` : configuration effective sur la sortie.
    ShowConfig,
    /// `--help` : aide.
    Help,
    /// `--version`.
    Version,
}

/// Resultat de l'analyse.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Cli {
    /// Couples `cle=valeur` a appliquer, dans l'ordre d'apparition.
    pub sets: Vec<(String, String)>,
    /// Action demandee.
    pub action: Action,
    /// `--overlay` ou `--window` : mode force pour ce seul lancement, sans
    /// toucher aux reglages enregistres.
    pub force_mode: Option<UiMode>,
    /// `--log` : journal de diagnostic.
    pub log: bool,
    /// `--debug` : journal verbeux.
    pub debug: bool,
    /// `--reset` : efface les reglages de l'utilisateur.
    pub reset: bool,
    /// `--run` : apres avoir ecrit les reglages, lancer normalement.
    pub run: bool,
    /// Arguments refuses, a signaler sans empecher le demarrage.
    pub errors: Vec<String>,
}

/// Retire le prefixe d'option (`--`, `/`, `-`) s'il y en a un.
fn strip_prefix(arg: &str) -> Option<&str> {
    for p in ["--", "/", "-"] {
        if let Some(rest) = arg.strip_prefix(p) {
            if !rest.is_empty() {
                return Some(rest);
            }
        }
    }
    None
}

/// Decoupe une charge utile `cle=valeur` ou `cle=valeur,cle=valeur`.
fn push_pairs(payload: &str, cli: &mut Cli) {
    for item in payload.split(',') {
        let item = item.trim();
        if item.is_empty() {
            continue;
        }
        match item.split_once('=') {
            Some((k, v)) if !k.trim().is_empty() => {
                cli.sets.push((k.trim().to_string(), v.trim().to_string()));
            }
            _ => cli.errors.push(crate::tf!(
                "\"{item}\" n'est pas de la forme clé=valeur (exemple : --config son=0)",
                "\"{item}\" is not of the form key=value (example: --config sound=0)"
            )),
        }
    }
}

/// Analyse une liste d'arguments, nom du programme exclu.
pub fn parse<I, S>(args: I) -> Cli
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut cli = Cli::default();
    let mut it = args.into_iter().peekable();
    // Apres un `--config`, les arguments `cle=valeur` qui suivent sans prefixe
    // sont encore des reglages : c'est la forme donnee en exemple par l'aide
    // du binaire, `--config mode=overlay dock=1 size=petit`.
    let mut in_config = false;

    while let Some(raw) = it.next() {
        let raw = raw.as_ref();

        let Some(opt) = strip_prefix(raw) else {
            if in_config && raw.contains('=') {
                push_pairs(raw, &mut cli);
            } else {
                cli.errors.push(crate::tf!("argument inattendu : \"{raw}\"", "unexpected argument: \"{raw}\""));
            }
            continue;
        };

        // Forme accolee : --config=cle=valeur
        let (name, attached) = match opt.split_once('=') {
            Some((n, v)) => (n, Some(v)),
            None => (opt, None),
        };
        let norm = crate::config::normalize_key(name);

        // Une option a valeur accolee dont le nom est un reglage connu est
        // traitee comme un reglage : `--son=0` equivaut a `--config son=0`.
        if let Some(v) = attached {
            if crate::config::find_setting(&norm).is_some() {
                push_pairs(&format!("{name}={v}"), &mut cli);
                continue;
            }
        }

        in_config = false;
        match norm.as_str() {
            "config" | "set" | "reglage" => {
                in_config = true;
                match attached {
                    Some(v) => push_pairs(v, &mut cli),
                    // On consomme l'argument suivant des qu'il n'est pas une
                    // autre option : s'il est mal forme, push_pairs le signale
                    // une fois, au lieu de se plaindre deux fois du meme mot.
                    None => match it.peek() {
                        Some(next) if strip_prefix(next.as_ref()).is_none() => {
                            let v = it.next().expect("peek a confirme la presence");
                            push_pairs(v.as_ref(), &mut cli);
                        }
                        _ => cli
                            .errors
                            .push(crate::i18n::t("\"--config\" attend clé=valeur juste après", "\"--config\" expects key=value right after").to_string()),
                    },
                }
            }
            "now" => cli.action = Action::ShutdownNow,
            "reboot" | "restart" => cli.action = Action::RebootNow,
            "settings" | "parametres" => cli.action = Action::Settings,
            "showconfig" | "status" | "etat" => cli.action = Action::ShowConfig,
            "help" | "aide" | "h" | "?" => cli.action = Action::Help,
            "version" | "v" => cli.action = Action::Version,
            "overlay" => cli.force_mode = Some(UiMode::Overlay),
            "window" | "fenetre" => cli.force_mode = Some(UiMode::Window),
            "log" | "journal" => cli.log = true,
            "debug" => {
                cli.debug = true;
                cli.log = true;
            }
            "reset" | "defaut" => cli.reset = true,
            "run" | "lancer" => cli.run = true,
            _ => cli
                .errors
                .push(crate::tf!("option inconnue : \"{raw}\" (voir --aide)", "unknown option: \"{raw}\" (see --help)")),
        }
    }
    cli
}

impl Cli {
    /// Applique les reglages demandes a une configuration.
    ///
    /// Renvoie la liste des refus ; un refus n'empeche jamais l'application
    /// des autres, pour qu'une GPO mal saisie ne laisse pas un poste sans
    /// bouton d'arret.
    pub fn apply_to(&self, cfg: &mut Config) -> Vec<CfgError> {
        if self.reset {
            *cfg = Config::default();
        }
        let mut errs = Vec::new();
        for (k, v) in &self.sets {
            if let Err(e) = cfg.apply(k, v) {
                errs.push(e);
            }
        }
        if let Some(m) = self.force_mode {
            cfg.mode = m;
        }
        cfg.sanitize();
        errs
    }

    /// La ligne de commande demande-t-elle d'ecrire les reglages puis de
    /// rendre la main, sans afficher d'interface ?
    pub fn is_write_only(&self) -> bool {
        (!self.sets.is_empty() || self.reset) && !self.run && self.action == Action::Normal
    }

    /// Y a-t-il eu un argument refuse ? Le binaire renvoie alors 2.
    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }
}

/// Texte d'aide, construit depuis la table unique des reglages : il ne peut
/// pas devenir faux.
pub fn usage() -> String {
    if crate::i18n::en() {
        return usage_en();
    }
    use crate::config::{Kind, SETTINGS};
    let mut s = String::from(
        "PANIC - boutons d'arret et de redemarrage d'urgence, Windows 10 et 11\n\
         (c) S. BAILLEUL + AI Claude Opus 5\n\n\
         Actions :\n\
         \x20 PANIC.exe                  lance selon les reglages enregistres\n\
         \x20 PANIC.exe --now            arret immediat, sans interface ni annonce\n\
         \x20 PANIC.exe --reboot         redemarrage immediat\n\
         \x20 PANIC.exe --settings       ouvre l'interface et les parametres\n\
         \x20 PANIC.exe --overlay        force le mode overlay pour ce lancement\n\
         \x20 PANIC.exe --window         force le mode fenetre pour ce lancement\n\
         \x20 PANIC.exe --show-config    affiche la configuration effective\n\
         \x20 PANIC.exe --reset          efface tous les reglages de l'utilisateur\n\
         \x20 PANIC.exe --log            journal dans %TEMP%\\PANIC.log\n\
         \x20 PANIC.exe --help           ouvre l'aide\n\n\
         Reglages :\n\
         \x20 PANIC.exe --config cle=valeur [cle=valeur ...]\n\n\
         Ecrit les reglages puis rend la main immediatement, sans interface.\n\
         Renvoie 0 si tout est accepte, 2 si une cle ou une valeur est inconnue.\n\
         Ajoutez --run pour enchainer sur le lancement normal.\n\
         Les prefixes --, - et / sont equivalents.\n\n",
    );
    for st in SETTINGS {
        let values = match st.kind {
            Kind::Bool => "0 | 1".to_string(),
            Kind::Int => "<entier>".to_string(),
            Kind::Enum(names) => names.iter().map(|a| a[0]).collect::<Vec<_>>().join(" | "),
        };
        s.push_str(&format!(
            "  {:<11} = {:<48} {}\n",
            st.keys[0], values, st.help
        ));
        if st.keys.len() > 1 {
            s.push_str(&format!(
                "  {:<11}   alias : {}\n",
                "",
                st.keys[1..].join(", ")
            ));
        }
    }
    s.push_str(
        "\nLes booleens acceptent aussi on/off, oui/non, true/false.\n\n\
         Reglages imposes par strategie de groupe :\n\
         \x20 HKLM\\SOFTWARE\\Policies\\PanicButton     (machine, prioritaire)\n\
         \x20 HKCU\\SOFTWARE\\Policies\\PanicButton     (utilisateur)\n\
         Valeurs REG_DWORD : UiMode, BtnSize5, ShowOff, ShowReboot, ShowSas,\n\
         GreenAction, SafetyCover, GuardType, GuardGreen, ProtectQuit, LockPos,\n\
         DockTop, DockDelay, TopMost, Voice, VoiceSex, AutoStart, UpdatePrompt,\n\
         RestartAfterHours, StripColor, StripColor2, StripAnim, DiagView, Language.\n\
         Un reglage present dans ces cles est applique a chaque demarrage et\n\
         grise dans la fenetre Parametres.\n\n\
         Les reglages libres sont conserves dans HKCU\\Software\\PanicButton.\n",
    );
    s
}

/// Aide de la configuration, en anglais.
fn help_en(key: &str) -> &'static str {
    match key {
        "mode" => "Display mode.",
        "size" => "Button size.",
        "shutdown" => "Show the red SHUTDOWN button.",
        "reboot" => "Show the blue RESTART button.",
        "security" => "Show the green button.",
        "green" => "Green-button action (menu, lock, ..., services, sleep, hibernate).",
        "guard" => "Protection fitted on the buttons.",
        "cover" => "Compatibility: 1 fits a cover, 0 removes any protection.",
        "guardgreen" => "Protect the green button too.",
        "protect" => "\"Exit\" greyed out in the menu.",
        "lock" => "Position locked.",
        "dock" => "Fold into a strip at the top edge of the screen.",
        "topmost" => "Window always on top.",
        "sound" => "Voice announcement when a protection opens.",
        "voice" => "Announcement voice.",
        "autostart" => "Start at sign-in.",
        "updates" => "Windows updates waiting for a restart.",
        "dockdelay" => "Delay (ms) before the folded strip brings the buttons out.",
        "restartafter" => "Maintenance restart recommended after this running time (5d, 36h, 0).",
        "stripcolor" => "Colour of the folded strip: #RRGGBB or red, blue, green...",
        "stripcolor2" => "Second colour of the strip animation.",
        "stripanim" => "Strip animation: off | ltr (left-right) | rtl (right-left).",
        "lang" => "Interface language: auto | fr | en.",
        "diagview" => "Update check window: simple | expert.",
        "x" => "Overlay X position, in pixels.",
        "y" => "Overlay Y position, in pixels.",
        _ => "",
    }
}

/// Texte d'aide en anglais (meme table des reglages).
fn usage_en() -> String {
    use crate::config::{Kind, SETTINGS};
    let mut s = String::from(
        "PANIC - emergency shutdown and restart buttons, Windows 10 and 11\n\
         (c) S. BAILLEUL + AI Claude Opus 5\n\n\
         Actions:\n\
         \x20 PANIC.exe                  starts according to the saved settings\n\
         \x20 PANIC.exe --now            immediate shutdown, no interface or announcement\n\
         \x20 PANIC.exe --reboot         immediate restart\n\
         \x20 PANIC.exe --settings       opens the interface and the settings\n\
         \x20 PANIC.exe --overlay        forces overlay mode for this run\n\
         \x20 PANIC.exe --window         forces window mode for this run\n\
         \x20 PANIC.exe --show-config    shows the effective configuration\n\
         \x20 PANIC.exe --reset          clears all the user's settings\n\
         \x20 PANIC.exe --log            log in %TEMP%\\PANIC.log\n\
         \x20 PANIC.exe --help           opens the help\n\n\
         Settings:\n\
         \x20 PANIC.exe --config key=value [key=value ...]\n\n\
         Writes the settings then returns immediately, without any interface.\n\
         Returns 0 if everything is accepted, 2 if a key or value is unknown.\n\
         Add --run to go on with the normal start.\n\
         The prefixes --, - and / are equivalent.\n\n",
    );
    for st in SETTINGS {
        let values = match st.kind {
            Kind::Bool => "0 | 1".to_string(),
            Kind::Int => "<integer>".to_string(),
            Kind::Enum(names) => names.iter().map(|a| a[0]).collect::<Vec<_>>().join(" | "),
        };
        s.push_str(&format!(
            "  {:<11} = {:<48} {}\n",
            st.keys[0],
            values,
            help_en(st.keys[0])
        ));
        if st.keys.len() > 1 {
            s.push_str(&format!("  {:<11}   alias: {}\n", "", st.keys[1..].join(", ")));
        }
    }
    s.push_str(
        "\nBooleans also accept on/off, yes/no, true/false.\n\n\
         Settings enforced by group policy:\n\
         \x20 HKLM\\SOFTWARE\\Policies\\PanicButton     (machine, takes precedence)\n\
         \x20 HKCU\\SOFTWARE\\Policies\\PanicButton     (user)\n\
         REG_DWORD values: UiMode, BtnSize5, ShowOff, ShowReboot, ShowSas,\n\
         GreenAction, SafetyCover, GuardType, GuardGreen, ProtectQuit, LockPos,\n\
         DockTop, DockDelay, TopMost, Voice, VoiceSex, AutoStart, UpdatePrompt,\n\
         RestartAfterHours, StripColor, StripColor2, StripAnim, DiagView, Language.\n\
         A setting present in these keys is applied at every start and greyed\n\
         out in the Settings window.\n\n\
         Free settings are kept in HKCU\\Software\\PanicButton.\n",
    );
    s
}

// ===========================================================================
//  Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{BtnSize, GreenAction, Guard, VoiceSex};

    fn cfg_from(args: &[&str]) -> (Config, Vec<CfgError>) {
        let cli = parse(args.iter().copied());
        let mut c = Config::default();
        let errs = cli.apply_to(&mut c);
        (c, errs)
    }

    #[test]
    fn separate_value_form() {
        let (c, e) = cfg_from(&["--config", "mode=window"]);
        assert!(e.is_empty());
        assert_eq!(c.mode, UiMode::Window);
    }

    #[test]
    fn attached_value_form() {
        let (c, e) = cfg_from(&["--config=size=grand"]);
        assert!(e.is_empty());
        assert_eq!(c.size, BtnSize::P250);
    }

    #[test]
    fn grouped_values() {
        let (c, e) = cfg_from(&["--config", "mode=direct,son=0,voix=homme"]);
        assert!(e.is_empty(), "{e:?}");
        assert_eq!(c.mode, UiMode::Direct);
        assert!(!c.sound);
        assert_eq!(c.voice, VoiceSex::Man);
    }

    /// La ligne exacte donnee en exemple par l'aide du binaire.
    #[test]
    fn the_example_line_from_the_embedded_help() {
        let (c, e) = cfg_from(&[
            "--config",
            "mode=overlay",
            "dock=1",
            "size=petit",
            "shutdown=0",
            "reboot=1",
            "voice=homme",
            "protect=1",
            "lock=1",
            "autostart=1",
        ]);
        assert!(e.is_empty(), "{e:?}");
        assert_eq!(c.mode, UiMode::Overlay);
        assert!(c.dock);
        assert_eq!(c.size, BtnSize::P160);
        assert!(!c.shutdown);
        assert!(c.reboot);
        assert_eq!(c.voice, VoiceSex::Man);
        assert!(c.protect && c.lock && c.autostart);
    }

    #[test]
    fn slash_and_single_dash_prefixes() {
        for arg in ["/config", "-config", "--config"] {
            let cli = parse([arg, "son=0"]);
            assert_eq!(cli.sets, vec![("son".into(), "0".into())], "prefixe {arg}");
            assert!(cli.errors.is_empty());
        }
    }

    #[test]
    fn a_setting_can_be_given_directly_with_an_equals_sign() {
        let (c, e) = cfg_from(&["--son=0", "/guard=glass"]);
        assert!(e.is_empty());
        assert!(!c.sound);
        assert_eq!(c.guard, Guard::Glass);
    }

    #[test]
    fn last_value_wins() {
        let (c, _) = cfg_from(&["--config", "size=0", "--config", "size=4"]);
        assert_eq!(c.size, BtnSize::P250);
    }

    #[test]
    fn repairs_the_green_button_regression() {
        // La ligne qui avait reaffiche le bouton VERT apres sa disparition.
        let (c, e) = cfg_from(&["--config", "security=1"]);
        assert!(e.is_empty(), "{e:?}");
        assert!(c.security);
    }

    #[test]
    fn actions_are_recognized() {
        for (arg, expect) in [
            ("--now", Action::ShutdownNow),
            ("--reboot", Action::RebootNow),
            ("--restart", Action::RebootNow),
            ("--settings", Action::Settings),
            ("--show-config", Action::ShowConfig),
            ("--showconfig", Action::ShowConfig),
            ("--status", Action::ShowConfig),
            ("--help", Action::Help),
            ("--aide", Action::Help),
            ("/?", Action::Help),
            ("--version", Action::Version),
        ] {
            let cli = parse([arg]);
            assert_eq!(cli.action, expect, "{arg}");
            assert!(cli.errors.is_empty(), "{arg} : {:?}", cli.errors);
        }
        assert_eq!(parse::<_, &str>([]).action, Action::Normal);
    }

    /// `--reboot` seul est une action ; `reboot=` est un reglage. Les deux
    /// sens coexistent dans le binaire et ne doivent pas se marcher dessus.
    #[test]
    fn reboot_is_an_action_alone_and_a_setting_with_a_value() {
        let cli = parse(["--reboot"]);
        assert_eq!(cli.action, Action::RebootNow);
        assert!(cli.sets.is_empty());

        let cli = parse(["--reboot=0"]);
        assert_eq!(cli.action, Action::Normal);
        assert_eq!(cli.sets, vec![("reboot".into(), "0".into())]);

        let cli = parse(["--config", "reboot=0"]);
        assert_eq!(cli.action, Action::Normal);
        assert_eq!(cli.sets, vec![("reboot".into(), "0".into())]);
    }

    #[test]
    fn forced_mode_does_not_look_like_a_setting() {
        let cli = parse(["--overlay"]);
        assert_eq!(cli.force_mode, Some(UiMode::Overlay));
        assert!(cli.sets.is_empty());

        let mut c = Config {
            mode: UiMode::Window,
            ..Default::default()
        };
        parse(["--overlay"]).apply_to(&mut c);
        assert_eq!(c.mode, UiMode::Overlay);

        let mut c = Config::default();
        parse(["--window"]).apply_to(&mut c);
        assert_eq!(c.mode, UiMode::Window);
    }

    #[test]
    fn forced_mode_wins_over_a_setting_on_the_same_line() {
        let (c, _) = cfg_from(&["--config", "mode=direct", "--window"]);
        assert_eq!(c.mode, UiMode::Window);
    }

    #[test]
    fn log_and_debug() {
        let cli = parse(["--debug"]);
        assert!(cli.debug && cli.log);
        assert!(parse(["--log"]).log);
        assert!(!parse(["--log"]).debug);
    }

    #[test]
    fn reset_then_set() {
        let cli = parse(["--reset", "--config", "mode=window"]);
        let mut c = Config {
            mode: UiMode::Direct,
            sound: false,
            ..Default::default()
        };
        cli.apply_to(&mut c);
        assert_eq!(c.mode, UiMode::Window);
        assert!(c.sound, "--reset doit avoir remis le son par defaut");
    }

    #[test]
    fn write_only_unless_run_is_given() {
        assert!(parse(["--config", "son=0"]).is_write_only());
        assert!(!parse(["--config", "son=0", "--run"]).is_write_only());
        assert!(!parse(["--now"]).is_write_only());
        assert!(!parse::<_, &str>([]).is_write_only());
        assert!(parse(["--reset"]).is_write_only());
    }

    #[test]
    fn malformed_arguments_are_reported_not_fatal() {
        let cli = parse(["--config", "sonzero", "--inconnu", "bazar"]);
        assert!(cli.has_errors());
        assert_eq!(cli.errors.len(), 3, "{:?}", cli.errors);
        let mut c = Config::default();
        assert!(cli.apply_to(&mut c).is_empty());
        assert_eq!(c, Config::default());
    }

    #[test]
    fn missing_value_after_config() {
        let cli = parse(["--config"]);
        assert_eq!(cli.errors.len(), 1);
        assert!(cli.sets.is_empty());
        // --config suivi d'une autre option, pas d'une valeur.
        let cli = parse(["--config", "--log"]);
        assert!(cli.log);
        assert_eq!(cli.errors.len(), 1);
    }

    #[test]
    fn an_unknown_key_is_reported_by_apply_not_by_parse() {
        let cli = parse(["--config", "couleur=rouge"]);
        assert!(!cli.has_errors());
        let mut c = Config::default();
        let errs = cli.apply_to(&mut c);
        assert_eq!(errs.len(), 1);
        assert!(matches!(errs[0], CfgError::UnknownKey(_)));
    }

    #[test]
    fn config_cannot_hide_every_button() {
        let (c, _) = cfg_from(&["--config", "shutdown=0,reboot=0,security=0"]);
        assert_eq!(c.visible_buttons(), 1, "sanitize doit rattraper le cas");
    }

    #[test]
    fn green_action_from_the_command_line() {
        let (c, e) = cfg_from(&["--config", "green=taskmgr"]);
        assert!(e.is_empty());
        assert_eq!(c.green, GreenAction::TaskMgr);
    }

    #[test]
    fn usage_lists_every_setting_and_every_action() {
        let u = usage();
        for st in crate::config::SETTINGS {
            assert!(u.contains(st.keys[0]), "aide muette sur {}", st.keys[0]);
        }
        for a in [
            "--now",
            "--reboot",
            "--settings",
            "--overlay",
            "--window",
            "--show-config",
            "--reset",
            "--log",
            "--help",
            "--run",
        ] {
            assert!(u.contains(a), "aide muette sur {a}");
        }
    }
}
