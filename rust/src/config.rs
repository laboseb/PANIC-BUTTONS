//! Configuration de PANIC : types, valeurs par defaut, table des reglages.
//!
//! **Tout ce module est cale sur la specification reelle**, relevee dans
//! `PANIC.exe` (SHA-256 `830a7f05…b5bd`) : noms de valeurs du registre, noms
//! de valeurs de stratégie, cles et alias de la ligne de commande, listes de
//! valeurs enumerees, et jusqu'au format exact de `--show-config`. Rien n'est
//! devine.
//!
//! Une seule table ([`SETTINGS`]) decrit chaque reglage. Elle sert a la ligne
//! de commande, aux stratégies de groupe, au registre, a `--show-config`, a la
//! boite de parametres et a l'aide : une cle ne peut pas exister quelque part
//! et manquer ailleurs, et les tests le verifient reglage par reglage.
//!
//! Trois subtilites de la version C++ sont conservees telles quelles :
//!
//! * le reglage `guard` (aucune | capot | glace) est stocke sur **deux**
//!   valeurs de registre, `SafetyCover` (0/1) et `GuardType` (0/1/2) ; la cle
//!   de compatibilite `cover=0|1` ecrit la meme chose ;
//! * `guardgreen` s'appelle `GuardGreen2` dans les reglages de l'utilisateur
//!   mais `GuardGreen` dans les stratégies ;
//! * `sound` s'appelle `Voice` au registre, et la voix elle-meme `VoiceSex`.

use std::fmt;

use crate::i18n::t;

// ===========================================================================
//  Enumerations
// ===========================================================================

/// Mode d'affichage — registre `UiMode`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UiMode {
    /// Fenetre classique.
    Window = 0,
    /// Boutons flottants, deplacables, ancrables en lisere en haut d'ecran.
    Overlay = 1,
    /// Aucune interface : action immediate puis sortie.
    Direct = 2,
}

/// Taille des boutons — registre `BtnSize5`.
///
/// Une vraie echelle, de 25 % a 250 % de la taille normale (100 % : embase
/// de 80 px de diametre a 96 ppp). Sous 100 %, des pas de 25 points pour les
/// portables et les petits ecrans ; au-dessus, chaque cran agrandit le
/// bouton d'environ un quart.
/// Les indices de registre sont ceux de la version C++ : un poste deja
/// regle garde exactement la meme taille a l'ecran, seul son nom change
/// (l'ancien « minuscule » est la taille normale, 100 %).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BtnSize {
    P100 = 0,
    P125 = 1,
    P160 = 2,
    P200 = 3,
    P250 = 4,
    /// Tailles reduites, pour les portables et les petits ecrans. Placees
    /// a la suite des indices existants, pour que les valeurs deja
    /// enregistrees ne changent pas de sens.
    P25 = 5,
    P50 = 6,
    P75 = 7,
}

/// Action du bouton VERT — registre `GreenAction`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GreenAction {
    /// Petit menu de securite reprenant les entrees de l'ecran Windows.
    Menu = 0,
    /// Ctrl + Alt + Suppr reel (`SendSAS`).
    Sas = 1,
    /// Verrouiller la session.
    Lock = 2,
    /// Gestionnaire des taches.
    TaskMgr = 3,
    /// Changer d'utilisateur.
    Switch = 4,
    /// Fermer la session.
    Logoff = 5,
    /// Console des services Windows (services.msc).
    Services = 6,
    /// Mise en veille (nouveau en 1.6.1).
    Sleep = 7,
    /// Mise en veille prolongee, hibernation (nouveau en 1.6.1).
    Hibernate = 8,
}

/// Presentation de la fenetre « Verifier les mises a jour Windows » —
/// registre `DiagView` (nouveau en 1.6.0).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DiagView {
    /// Vue simplifiee : verdict et quelques lignes colorees.
    Simple = 0,
    /// Vue expert : cartes, details techniques, reglages.
    Expert = 1,
}

/// Langue de l'interface — registre `Language` (nouveau en 1.6.0B).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    /// Celle de Windows : francais si Windows est en francais, sinon anglais.
    Auto = 0,
    /// Francais.
    Fr = 1,
    /// Anglais.
    En = 2,
}

/// Animation du lisere replie — registre `StripAnim` (nouveau en 1.5.5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StripAnim {
    /// Couleur fixe.
    Off = 0,
    /// Degrade qui glisse d'une couleur a l'autre, de gauche a droite.
    LeftToRight = 1,
    /// Idem, de droite a gauche.
    RightToLeft = 2,
}

/// Type de protection devant les boutons — registre `GuardType`,
/// double de `SafetyCover`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Guard {
    /// Aucune protection : le bouton part au premier clic.
    None = 0,
    /// Capot articule a soulever.
    Cover = 1,
    /// Glace de securite a briser.
    Glass = 2,
}

/// Voix des annonces — registre `VoiceSex`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VoiceSex {
    Woman = 0,
    Man = 1,
}

/// Signalement des mises a jour Windows en attente de redemarrage —
/// registre `UpdatePrompt`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UpdateMode {
    /// Ne rien signaler.
    Off = 0,
    /// Pastille sur le bouton bleu, ligne d'etat, info-bulles.
    Badge = 1,
    /// Pastille, et guidage pas a pas (installer, puis redemarrer) avec rappels.
    Prompt = 2,
}

/// Erreur d'analyse d'une valeur de configuration.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CfgError {
    /// La cle n'existe pas.
    UnknownKey(String),
    /// La valeur n'est pas acceptable pour cette cle.
    BadValue {
        key: String,
        value: String,
        expected: &'static str,
    },
}

impl fmt::Display for CfgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CfgError::UnknownKey(k) => {
                if crate::i18n::en() {
                    write!(f, "unknown setting: \"{k}\" (see --help)")
                } else {
                    write!(f, "réglage inconnu : \"{k}\" (voir --aide)")
                }
            },
            CfgError::BadValue {
                key,
                value,
                expected,
            } => {
                if crate::i18n::en() {
                    write!(f, "value \"{value}\" rejected for \"{key}\"; expected: {expected}")
                } else {
                    write!(f, "valeur \"{value}\" refusée pour \"{key}\" ; attendu : {expected}")
                }
            }
        }
    }
}

impl std::error::Error for CfgError {}

// ===========================================================================
//  Analyse des valeurs
// ===========================================================================

/// Normalise une cle ou une valeur : minuscules, accents retires, tirets,
/// blancs, points et soulignes retires.
///
/// Permet d'ecrire indifferemment `taille`, `Taille`, `TAILLE`, et d'accepter
/// `securite` comme `sécurité` ou `tres-petit` comme `trespetit`.
pub fn normalize_key(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for ch in key.chars() {
        let c = match ch {
            'à' | 'â' | 'ä' | 'À' | 'Â' | 'Ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'î' | 'ï' | 'Î' | 'Ï' => 'i',
            'ô' | 'ö' | 'Ô' | 'Ö' => 'o',
            'ù' | 'û' | 'ü' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            '-' | '_' | ' ' | '.' => continue,
            other => other,
        };
        out.extend(c.to_lowercase());
    }
    out
}

fn parse_bool(key: &str, value: &str) -> Result<bool, CfgError> {
    match normalize_key(value).as_str() {
        "1" | "oui" | "o" | "yes" | "y" | "vrai" | "true" | "on" | "actif" => Ok(true),
        "0" | "non" | "n" | "no" | "faux" | "false" | "off" | "inactif" => Ok(false),
        _ => Err(CfgError::BadValue {
            key: key.to_string(),
            value: value.to_string(),
            expected: "0 ou 1 (aussi on/off, oui/non, true/false)",
        }),
    }
}

fn parse_i32(key: &str, value: &str) -> Result<i32, CfgError> {
    value.trim().parse::<i32>().map_err(|_| CfgError::BadValue {
        key: key.to_string(),
        value: value.to_string(),
        expected: "un nombre entier",
    })
}

/// Analyse une valeur enumeree : accepte l'indice numerique ou l'un des noms.
fn parse_enum(
    key: &str,
    value: &str,
    names: &[&[&str]],
    expected: &'static str,
) -> Result<usize, CfgError> {
    let v = normalize_key(value);
    if let Ok(n) = v.parse::<usize>() {
        if n < names.len() {
            return Ok(n);
        }
    }
    for (i, aliases) in names.iter().enumerate() {
        if aliases.iter().any(|a| normalize_key(a) == v) {
            return Ok(i);
        }
    }
    Err(CfgError::BadValue {
        key: key.to_string(),
        value: value.to_string(),
        expected,
    })
}

/// Noms acceptes pour chaque valeur. Le **premier** de chaque ligne est celui
/// qu'affiche `--show-config`, exactement comme la version C++.
const MODE_NAMES: &[&[&str]] = &[&["window", "fenetre"], &["overlay"], &["direct"]];
const SIZE_NAMES: &[&[&str]] = &[
    // Nom affiche, puis alias : pourcentage nu, et anciens noms de la
    // version C++ (toujours acceptes, pour ne casser aucun script).
    &["100%", "100", "normale", "normal", "minuscule", "tiny"],
    &["125%", "125", "tres-petit", "xsmall"],
    &["160%", "160", "petit", "small"],
    &["200%", "200", "moyen", "medium"],
    &["250%", "250", "grand", "large"],
    &["25%", "25"],
    &["50%", "50"],
    &["75%", "75"],
];
const GREEN_NAMES: &[&[&str]] = &[
    &["menu"],
    &["sas", "ctrlaltsuppr"],
    &["lock", "verrou"],
    &["taskmgr", "taches"],
    &["switch", "utilisateur"],
    &["logoff", "deconnexion"],
    &["services", "svc"],
    &["sleep", "veille", "suspend"],
    &["hibernate", "veilleprolongee", "hibernation", "hiberner"],
];
const LANG_NAMES: &[&[&str]] = &[
    &["auto", "systeme", "system", "windows"],
    &["fr", "francais", "french"],
    &["en", "anglais", "english", "us", "uk"],
];
const DIAG_VIEW_NAMES: &[&[&str]] = &[
    &["simple", "simplifiee", "utilisateur"],
    &["expert", "technicien", "detaillee"],
];
const STRIP_ANIM_NAMES: &[&[&str]] = &[
    &["off", "fixe", "aucune", "non"],
    &["ltr", "gauchedroite", "gauche"],
    &["rtl", "droitegauche", "droite"],
];

/// Couleur du lisere par defaut (rouge PANIC) et seconde couleur de
/// l'animation (orange), en 0xRRGGBB.
pub const STRIP_COLOR_DEFAULT: u32 = 0xE0_28_20;
pub const STRIP_COLOR2_DEFAULT: u32 = 0xFF_A0_20;

/// Couleurs nommees acceptees en ligne de commande.
const COLOR_NAMES: &[(&str, u32)] = &[
    ("rouge", 0xE0_28_20),
    ("red", 0xE0_28_20),
    ("orange", 0xFF_A0_20),
    ("jaune", 0xF5_C4_00),
    ("yellow", 0xF5_C4_00),
    ("vert", 0x2E_9E_4A),
    ("green", 0x2E_9E_4A),
    ("bleu", 0x1F_6F_D6),
    ("blue", 0x1F_6F_D6),
    ("cyan", 0x1E_B8_D8),
    ("violet", 0x8A_3F_D1),
    ("rose", 0xE8_4A_9A),
    ("gris", 0x80_88_94),
    ("noir", 0x20_22_26),
    ("blanc", 0xF4_F5_F7),
    ("purple", 0x8A_3F_D1),
    ("pink", 0xE8_4A_9A),
    ("grey", 0x80_88_94),
    ("gray", 0x80_88_94),
    ("black", 0x20_22_26),
    ("white", 0xF4_F5_F7),
];

/// Lit une couleur : « #RRGGBB », « 0xRRGGBB », un nom (rouge, bleu...) ou
/// un entier decimal (valeur de registre).
pub fn parse_color(value: &str) -> Option<u32> {
    let v = value.trim().to_lowercase();
    if let Some((_, c)) = COLOR_NAMES.iter().find(|(n, _)| *n == v) {
        return Some(*c);
    }
    let hex = v.strip_prefix('#').or_else(|| v.strip_prefix("0x"));
    let n = match hex {
        Some(h) if h.len() == 6 => u32::from_str_radix(h, 16).ok()?,
        Some(_) => return None,
        None => v.parse::<u32>().ok()?,
    };
    (n <= 0xFF_FF_FF).then_some(n)
}

/// Couleur lisible : « #RRGGBB ».
pub fn color_text(c: u32) -> String {
    format!("#{:06X}", c & 0xFF_FF_FF)
}
const GUARD_NAMES: &[&[&str]] = &[
    &["none", "aucune"],
    &["cover", "capot"],
    &["glass", "glace"],
];
const VOICE_NAMES: &[&[&str]] = &[&["femme", "woman"], &["homme", "man"]];
const UPDATE_NAMES: &[&[&str]] = &[
    &["off", "aucun", "non"],
    &["badge", "signaler", "pastille"],
    &["prompt", "proposer", "rappeler"],
];

macro_rules! simple_enum {
    ($t:ty, $($i:literal => $v:expr),+ $(,)?) => {
        impl $t {
            /// Construit la valeur depuis son indice de registre.
            pub fn from_index(i: usize) -> Option<Self> {
                match i { $($i => Some($v),)+ _ => None }
            }
            /// Indice tel qu'il est stocke au registre.
            pub fn index(self) -> usize { self as usize }
        }
    };
}

simple_enum!(UiMode, 0 => UiMode::Window, 1 => UiMode::Overlay, 2 => UiMode::Direct);
simple_enum!(BtnSize,
    0 => BtnSize::P100, 1 => BtnSize::P125, 2 => BtnSize::P160,
    3 => BtnSize::P200, 4 => BtnSize::P250,
    5 => BtnSize::P25, 6 => BtnSize::P50, 7 => BtnSize::P75);
simple_enum!(GreenAction,
    0 => GreenAction::Menu, 1 => GreenAction::Sas, 2 => GreenAction::Lock,
    3 => GreenAction::TaskMgr, 4 => GreenAction::Switch, 5 => GreenAction::Logoff,
    6 => GreenAction::Services, 7 => GreenAction::Sleep, 8 => GreenAction::Hibernate);
simple_enum!(DiagView, 0 => DiagView::Simple, 1 => DiagView::Expert);
simple_enum!(Lang, 0 => Lang::Auto, 1 => Lang::Fr, 2 => Lang::En);
simple_enum!(StripAnim,
    0 => StripAnim::Off, 1 => StripAnim::LeftToRight, 2 => StripAnim::RightToLeft);
simple_enum!(Guard, 0 => Guard::None, 1 => Guard::Cover, 2 => Guard::Glass);
simple_enum!(VoiceSex, 0 => VoiceSex::Woman, 1 => VoiceSex::Man);
simple_enum!(UpdateMode, 0 => UpdateMode::Off, 1 => UpdateMode::Badge, 2 => UpdateMode::Prompt);

/// Nom canonique d'une valeur enumeree, tel que l'affiche `--show-config`.
fn canon_name(names: &'static [&'static [&'static str]], index: usize) -> &'static str {
    names[index][0]
}

impl UiMode {
    pub fn name(self) -> &'static str {
        canon_name(MODE_NAMES, self.index())
    }
}
impl BtnSize {
    pub fn name(self) -> &'static str {
        canon_name(SIZE_NAMES, self.index())
    }
    /// Facteur d'agrandissement, en pourcentage de la taille normale.
    pub fn percent(self) -> u32 {
        match self {
            BtnSize::P100 => 100,
            BtnSize::P125 => 125,
            BtnSize::P160 => 160,
            BtnSize::P200 => 200,
            BtnSize::P250 => 250,
            BtnSize::P25 => 25,
            BtnSize::P50 => 50,
            BtnSize::P75 => 75,
        }
    }
    /// Libelle de la boite Parametres.
    pub fn label(self) -> &'static str {
        match self {
            BtnSize::P100 => t("100 %  —  taille normale", "100 %  —  normal size"),
            BtnSize::P125 => "125 %",
            BtnSize::P160 => "160 %",
            BtnSize::P200 => "200 %",
            BtnSize::P250 => t("250 %  —  la plus grande", "250 %  —  largest"),
            BtnSize::P25 => t("25 %  —  la plus discrète", "25 %  —  most discreet"),
            BtnSize::P50 => t("50 %  —  portable, petit écran", "50 %  —  laptop, small screen"),
            BtnSize::P75 => "75 %",
        }
    }
    /// Toutes les tailles, de la plus petite a la plus grande (ordre de la
    /// boite Parametres et de l'aide ; l'ordre des indices de registre est
    /// different, voir l'enumeration).
    pub const ASCENDING: [BtnSize; 8] = [
        BtnSize::P25,
        BtnSize::P50,
        BtnSize::P75,
        BtnSize::P100,
        BtnSize::P125,
        BtnSize::P160,
        BtnSize::P200,
        BtnSize::P250,
    ];
    /// Rayon de l'embase en pixels, a 96 ppp (avant mise a l'echelle DPI).
    pub fn plate_radius(self) -> f32 {
        crate::geom::REF_PLATE_RADIUS * self.percent() as f32 / 100.0
    }
}
impl GreenAction {
    pub fn name(self) -> &'static str {
        canon_name(GREEN_NAMES, self.index())
    }
    /// Libelle francais du menu de securite, repris de la version C++.
    pub fn label(self) -> &'static str {
        match self {
            GreenAction::Menu => t("Menu de sécurité", "Security menu"),
            GreenAction::Sas => t("Ctrl + Alt + Suppr", "Ctrl + Alt + Del"),
            GreenAction::Lock => t("Verrouiller la session", "Lock the session"),
            GreenAction::TaskMgr => t("Gestionnaire des tâches", "Task Manager"),
            GreenAction::Switch => t("Changer d'utilisateur", "Switch user"),
            GreenAction::Logoff => t("Fermer la session", "Sign out"),
            GreenAction::Services => t("Services Windows", "Windows Services"),
            GreenAction::Sleep => t("Mettre en veille", "Sleep"),
            GreenAction::Hibernate => t("Mise en veille prolongée", "Hibernate"),
        }
    }
}
impl Lang {
    pub fn name(self) -> &'static str {
        canon_name(LANG_NAMES, self.index())
    }
    /// Langue effective : `Auto` suit la langue de Windows (`windows_fr`).
    pub fn is_english(self, windows_fr: bool) -> bool {
        match self {
            Lang::Auto => !windows_fr,
            Lang::Fr => false,
            Lang::En => true,
        }
    }
}
impl DiagView {
    pub fn name(self) -> &'static str {
        canon_name(DIAG_VIEW_NAMES, self.index())
    }
    /// Libelle de la boite Parametres.
    pub fn label(self) -> &'static str {
        match self {
            DiagView::Simple => t("Vue simplifiée", "Simple view"),
            DiagView::Expert => t("Vue expert (détails techniques)", "Expert view (technical details)"),
        }
    }
}
impl StripAnim {
    pub fn name(self) -> &'static str {
        canon_name(STRIP_ANIM_NAMES, self.index())
    }
    /// Libelle de la boite Parametres.
    pub fn label(self) -> &'static str {
        match self {
            StripAnim::Off => t("Couleur fixe", "Solid colour"),
            StripAnim::LeftToRight => t("Dégradé animé, de gauche à droite", "Animated gradient, left to right"),
            StripAnim::RightToLeft => t("Dégradé animé, de droite à gauche", "Animated gradient, right to left"),
        }
    }
}
impl Guard {
    pub fn name(self) -> &'static str {
        canon_name(GUARD_NAMES, self.index())
    }
    /// Y a-t-il une protection a ouvrir avant que le bouton agisse ?
    pub fn is_protected(self) -> bool {
        self != Guard::None
    }
}
impl VoiceSex {
    pub fn name(self) -> &'static str {
        canon_name(VOICE_NAMES, self.index())
    }
}
impl UpdateMode {
    pub fn name(self) -> &'static str {
        canon_name(UPDATE_NAMES, self.index())
    }
    /// Libelle de la boite Parametres.
    pub fn label(self) -> &'static str {
        match self {
            UpdateMode::Off => t("Ne rien signaler", "Do not report"),
            UpdateMode::Badge => t("Signaler sur le bouton bleu", "Badge on the blue button"),
            UpdateMode::Prompt => t("Signaler et guider pas à pas", "Badge and step-by-step guide"),
        }
    }
}

// ===========================================================================
//  Configuration
// ===========================================================================

/// Delai par defaut avant la sortie des boutons au survol du lisere (ms).
pub const DOCK_DELAY_DEFAULT: i32 = 400;
/// Delai maximal accepte (ms).
pub const DOCK_DELAY_MAX: i32 = 10_000;

/// Redemarrage d'entretien conseille par defaut : 5 jours, en heures.
/// (Microsoft conseille de redemarrer au moins une fois par semaine ; le
/// seuil retenu pour PANIC est un peu plus court.)
pub const RESTART_AFTER_DEFAULT: u32 = 5 * 24;
/// Bornes du seuil, en heures (0 = desactive).
pub const RESTART_AFTER_MIN: u32 = 4;
pub const RESTART_AFTER_MAX: u32 = 60 * 24;

/// Seuil lisible : « 5j » si c'est un nombre entier de jours, sinon « 36h »,
/// « 0 » si desactive.
pub fn restart_after_text(hours: u32) -> String {
    if hours == 0 {
        "0".into()
    } else if hours % 24 == 0 {
        format!("{}j", hours / 24)
    } else {
        format!("{hours}h")
    }
}

/// Lit un seuil : « 5j », « 5 jours », « 5d », « 36h », « 36 heures »,
/// « 36 » (heures), « 0 » ou « off » (desactive). Renvoie des heures.
pub fn parse_restart_after(value: &str) -> Option<u32> {
    let v = value.trim().to_lowercase();
    if matches!(v.as_str(), "0" | "off" | "non" | "no" | "false" | "aucun") {
        return Some(0);
    }
    let digits: String = v.chars().take_while(|c| c.is_ascii_digit()).collect();
    let unit = v[digits.len()..].trim();
    let n: u32 = digits.parse().ok()?;
    let hours = match unit {
        "" | "h" | "heure" | "heures" | "hour" | "hours" => n,
        "j" | "jour" | "jours" | "d" | "day" | "days" => n.checked_mul(24)?,
        _ => return None,
    };
    if hours == 0 {
        return Some(0);
    }
    (RESTART_AFTER_MIN..=RESTART_AFTER_MAX)
        .contains(&hours)
        .then_some(hours)
}

/// Position d'overlay non encore definie : les boutons seront centres.
pub const POS_AUTO: i32 = i32::MIN;

/// Cle des reglages de l'utilisateur.
pub const REG_USER_KEY: &str = r"Software\PanicButton";
/// Cle de stratégie, cote machine (prioritaire).
pub const REG_POLICY_KEY_HKLM: &str = r"SOFTWARE\Policies\PanicButton";
/// Cle de stratégie, cote utilisateur.
pub const REG_POLICY_KEY_HKCU: &str = r"SOFTWARE\Policies\PanicButton";
/// Cle de lancement a l'ouverture de session, et nom de la valeur.
pub const REG_RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const REG_RUN_VALUE: &str = "PANIC";
/// Mutex d'instance unique, utile a un programme d'installation.
pub const SINGLE_INSTANCE_MUTEX: &str = r"Local\PanicButtonSingleInstance";

/// L'ensemble des reglages de PANIC.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Config {
    /// `mode` — registre `UiMode`.
    pub mode: UiMode,
    /// `size` — registre `BtnSize5`.
    pub size: BtnSize,
    /// `shutdown` — bouton ROUGE visible. Registre `ShowOff`.
    pub shutdown: bool,
    /// `reboot` — bouton BLEU visible. Registre `ShowReboot`.
    pub reboot: bool,
    /// `security` — bouton VERT visible. Registre `ShowSas`.
    pub security: bool,
    /// `green` — ce que fait le bouton VERT. Registre `GreenAction`.
    pub green: GreenAction,
    /// `guard` — type de protection. Registre `SafetyCover` + `GuardType`.
    pub guard: Guard,
    /// `guardgreen` — proteger aussi le bouton VERT.
    /// Registre `GuardGreen2`, stratégie `GuardGreen`.
    pub guardgreen: bool,
    /// `protect` — « Quitter » grise dans le menu. Registre `ProtectQuit`.
    pub protect: bool,
    /// `lock` — position verrouillee. Registre `LockPos`.
    pub lock: bool,
    /// `dock` — repli en lisere sur le bord haut. Registre `DockTop`.
    pub dock: bool,
    /// `topmost` — toujours au premier plan. Registre `TopMost`.
    pub topmost: bool,
    /// `sound` — annonce vocale. Registre `Voice`.
    pub sound: bool,
    /// `voice` — voix de l'annonce. Registre `VoiceSex`.
    pub voice: VoiceSex,
    /// `autostart` — lancement a l'ouverture de session. Registre `AutoStart`.
    pub autostart: bool,
    /// `updates` — mises a jour Windows en attente. Registre `UpdatePrompt`.
    pub updates: UpdateMode,
    /// `dockdelay` — delai, en millisecondes, pendant lequel la souris doit
    /// rester sur le lisere replie avant que les boutons ne redescendent.
    /// Registre `DockDelay`.
    pub dock_delay: i32,
    /// `restartafter` — redemarrage d'entretien conseille apres ce nombre
    /// d'heures de fonctionnement (0 : jamais). Registre `RestartAfterHours`.
    pub restart_after: u32,
    /// `stripcolor` — couleur du lisere replie, 0xRRGGBB. Registre `StripColor`.
    pub strip_color: u32,
    /// `stripcolor2` — seconde couleur de l'animation. Registre `StripColor2`.
    pub strip_color2: u32,
    /// `stripanim` — animation du lisere. Registre `StripAnim`.
    pub strip_anim: StripAnim,
    /// `diagview` — vue de la fenetre de verification. Registre `DiagView`.
    pub diag_view: DiagView,
    /// `lang` — langue de l'interface. Registre `Language`.
    pub lang: Lang,
    /// `x` — abscisse de l'overlay. Registre `OverlayX`.
    pub x: i32,
    /// `y` — ordonnee de l'overlay. Registre `OverlayY`.
    pub y: i32,
}

impl Default for Config {
    /// Valeurs par defaut de la version C++ stable, telles que son journal les
    /// imprime : `mode=1 taille=0 rouge=1 bleu=1 vert=1 garde=1/1 ancre=1
    /// verrou=1 son=1`.
    fn default() -> Self {
        Config {
            mode: UiMode::Overlay,
            size: BtnSize::P100,
            shutdown: true,
            reboot: true,
            security: true,
            green: GreenAction::Menu,
            guard: Guard::Cover,
            guardgreen: true,
            protect: true,
            lock: true,
            dock: true,
            topmost: true,
            sound: true,
            voice: VoiceSex::Woman,
            autostart: false,
            updates: UpdateMode::Prompt,
            dock_delay: DOCK_DELAY_DEFAULT,
            restart_after: RESTART_AFTER_DEFAULT,
            strip_color: STRIP_COLOR_DEFAULT,
            strip_color2: STRIP_COLOR2_DEFAULT,
            strip_anim: StripAnim::Off,
            diag_view: DiagView::Simple,
            lang: Lang::Auto,
            x: POS_AUTO,
            y: POS_AUTO,
        }
    }
}

/// Type d'un reglage, pour l'aide et pour la boite de parametres.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Bool,
    Int,
    Enum(&'static [&'static [&'static str]]),
}

/// Description d'un reglage.
#[derive(Clone, Copy)]
pub struct Setting {
    /// Cles acceptees. La premiere est la forme canonique, celle qu'affichent
    /// l'aide et `--show-config`.
    pub keys: &'static [&'static str],
    /// Nom de la valeur sous `HKCU\Software\PanicButton`.
    /// Vide quand le reglage s'ecrit sur plusieurs valeurs (`guard`).
    pub reg: &'static str,
    /// Nom de la valeur sous `...\Policies\PanicButton`, quand il differe.
    pub policy: &'static str,
    pub kind: Kind,
    pub help: &'static str,
}

/// Table unique de tous les reglages, dans l'ordre de `--show-config`.
pub const SETTINGS: &[Setting] = &[
    Setting {
        keys: &["mode"],
        reg: "UiMode",
        policy: "UiMode",
        kind: Kind::Enum(MODE_NAMES),
        help: "Mode d'affichage.",
    },
    Setting {
        keys: &["size", "taille"],
        reg: "BtnSize5",
        policy: "BtnSize5",
        kind: Kind::Enum(SIZE_NAMES),
        help: "Taille des boutons.",
    },
    Setting {
        keys: &["shutdown", "arret"],
        reg: "ShowOff",
        policy: "ShowOff",
        kind: Kind::Bool,
        help: "Afficher le bouton rouge ARRET.",
    },
    Setting {
        keys: &["reboot", "redemarrer"],
        reg: "ShowReboot",
        policy: "ShowReboot",
        kind: Kind::Bool,
        help: "Afficher le bouton bleu REDEMARRER.",
    },
    Setting {
        keys: &["security", "securite", "vert"],
        reg: "ShowSas",
        policy: "ShowSas",
        kind: Kind::Bool,
        help: "Afficher le bouton vert.",
    },
    Setting {
        keys: &["green", "actionverte"],
        reg: "GreenAction",
        policy: "GreenAction",
        kind: Kind::Enum(GREEN_NAMES),
        help: "Action du bouton vert.",
    },
    Setting {
        keys: &["guard", "protectiontype"],
        reg: "", // SafetyCover + GuardType, voir to_registry()
        policy: "GuardType",
        kind: Kind::Enum(GUARD_NAMES),
        help: "Type de protection posee sur les boutons.",
    },
    Setting {
        keys: &["cover", "capot"],
        reg: "SafetyCover",
        policy: "SafetyCover",
        kind: Kind::Bool,
        help: "Compatibilite : 1 pose un capot, 0 retire toute protection.",
    },
    Setting {
        keys: &["guardgreen", "protegervert"],
        reg: "GuardGreen2",
        policy: "GuardGreen",
        kind: Kind::Bool,
        help: "Proteger aussi le bouton vert.",
    },
    Setting {
        keys: &["protect", "protection"],
        reg: "ProtectQuit",
        policy: "ProtectQuit",
        kind: Kind::Bool,
        help: "\"Quitter\" grise dans le menu.",
    },
    Setting {
        keys: &["lock", "verrou"],
        reg: "LockPos",
        policy: "LockPos",
        kind: Kind::Bool,
        help: "Position verrouillee.",
    },
    Setting {
        keys: &["dock", "ancrage"],
        reg: "DockTop",
        policy: "DockTop",
        kind: Kind::Bool,
        help: "Repli en lisere sur le bord haut de l'ecran.",
    },
    Setting {
        keys: &["topmost", "premierplan"],
        reg: "TopMost",
        policy: "TopMost",
        kind: Kind::Bool,
        help: "Fenetre toujours au premier plan.",
    },
    Setting {
        keys: &["sound", "son"],
        reg: "Voice",
        policy: "Voice",
        kind: Kind::Bool,
        help: "Annonce vocale a l'ouverture d'une protection.",
    },
    Setting {
        keys: &["voice", "voix"],
        reg: "VoiceSex",
        policy: "VoiceSex",
        kind: Kind::Enum(VOICE_NAMES),
        help: "Voix de l'annonce.",
    },
    Setting {
        keys: &["autostart", "demarrage"],
        reg: "AutoStart",
        policy: "AutoStart",
        kind: Kind::Bool,
        help: "Lancement a l'ouverture de session.",
    },
    Setting {
        keys: &["updates", "misesajour", "majwindows"],
        reg: "UpdatePrompt",
        policy: "UpdatePrompt",
        kind: Kind::Enum(UPDATE_NAMES),
        help: "Mises a jour Windows en attente de redemarrage.",
    },
    Setting {
        keys: &["dockdelay", "delailisere"],
        reg: "DockDelay",
        policy: "DockDelay",
        kind: Kind::Int,
        help: "Delai (ms) avant que le lisere replie ne deplie les boutons.",
    },
    Setting {
        keys: &["restartafter", "entretien", "redemarrageentretien"],
        reg: "RestartAfterHours",
        policy: "RestartAfterHours",
        kind: Kind::Int,
        help: "Redemarrage d'entretien conseille apres ce temps de fonctionnement (5j, 36h, 0).",
    },
    Setting {
        keys: &["stripcolor", "couleurlisere"],
        reg: "StripColor",
        policy: "StripColor",
        kind: Kind::Int,
        help: "Couleur du lisere replie : #RRGGBB ou rouge, bleu, vert...",
    },
    Setting {
        keys: &["stripcolor2", "couleurlisere2"],
        reg: "StripColor2",
        policy: "StripColor2",
        kind: Kind::Int,
        help: "Seconde couleur de l'animation du lisere.",
    },
    Setting {
        keys: &["stripanim", "animationlisere"],
        reg: "StripAnim",
        policy: "StripAnim",
        kind: Kind::Enum(STRIP_ANIM_NAMES),
        help: "Animation du lisere : off | ltr (gauche-droite) | rtl (droite-gauche).",
    },
    Setting {
        keys: &["lang", "langue", "language"],
        reg: "Language",
        policy: "Language",
        kind: Kind::Enum(LANG_NAMES),
        help: "Langue de l'interface : auto | fr | en.",
    },
    Setting {
        keys: &["diagview", "vueverification"],
        reg: "DiagView",
        policy: "DiagView",
        kind: Kind::Enum(DIAG_VIEW_NAMES),
        help: "Fenetre de verification des mises a jour : simple | expert.",
    },
    Setting {
        keys: &["x"],
        reg: "OverlayX",
        policy: "OverlayX",
        kind: Kind::Int,
        help: "Abscisse de l'overlay, en pixels.",
    },
    Setting {
        keys: &["y"],
        reg: "OverlayY",
        policy: "OverlayY",
        kind: Kind::Int,
        help: "Ordonnee de l'overlay, en pixels.",
    },
];

/// Retrouve un reglage a partir de n'importe laquelle de ses cles.
pub fn find_setting(key: &str) -> Option<&'static Setting> {
    let k = normalize_key(key);
    SETTINGS
        .iter()
        .find(|s| s.keys.iter().any(|a| normalize_key(a) == k))
}

/// Retrouve un reglage a partir d'un nom de valeur du registre ou d'une
/// stratégie — y compris les noms herites `BtnSize` et `DirectMode`.
pub fn find_setting_by_reg(name: &str) -> Option<&'static Setting> {
    let n = normalize_key(name);
    let canon = match n.as_str() {
        "btnsize" => "size",
        "directmode" => "mode",
        _ => {
            return SETTINGS.iter().find(|s| {
                (!s.reg.is_empty() && normalize_key(s.reg) == n) || normalize_key(s.policy) == n
            })
        }
    };
    find_setting(canon)
}

impl Config {
    /// Applique un couple `cle=valeur` venu de la ligne de commande, d'une
    /// stratégie ou de la boite de parametres.
    pub fn apply(&mut self, key: &str, value: &str) -> Result<(), CfgError> {
        let setting = find_setting(key).ok_or_else(|| CfgError::UnknownKey(key.to_string()))?;
        let canon = setting.keys[0];
        match canon {
            "mode" => {
                let i = parse_enum(canon, value, MODE_NAMES, "window | overlay | direct")?;
                self.mode = UiMode::from_index(i).expect("indice borne par parse_enum");
            }
            "size" => {
                let i = parse_enum(
                    canon,
                    value,
                    SIZE_NAMES,
                    "25% | 50% | 75% | 100% | 125% | 160% | 200% | 250%",
                )?;
                self.size = BtnSize::from_index(i).expect("indice borne par parse_enum");
            }
            "shutdown" => self.shutdown = parse_bool(canon, value)?,
            "reboot" => self.reboot = parse_bool(canon, value)?,
            "security" => self.security = parse_bool(canon, value)?,
            "green" => {
                let i = parse_enum(
                    canon,
                    value,
                    GREEN_NAMES,
                    "menu | sas | lock | taskmgr | switch | logoff | services | sleep | hibernate",
                )?;
                self.green = GreenAction::from_index(i).expect("indice borne par parse_enum");
            }
            "guard" => {
                let i = parse_enum(canon, value, GUARD_NAMES, "none | cover | glass")?;
                self.guard = Guard::from_index(i).expect("indice borne par parse_enum");
            }
            // Cle de compatibilite : elle n'a pas de champ propre, elle pose ou
            // retire la protection decrite par `guard`.
            "cover" => {
                self.guard = if parse_bool(canon, value)? {
                    if self.guard == Guard::None {
                        Guard::Cover
                    } else {
                        self.guard
                    }
                } else {
                    Guard::None
                };
            }
            "guardgreen" => self.guardgreen = parse_bool(canon, value)?,
            "protect" => self.protect = parse_bool(canon, value)?,
            "lock" => self.lock = parse_bool(canon, value)?,
            "dock" => self.dock = parse_bool(canon, value)?,
            "topmost" => self.topmost = parse_bool(canon, value)?,
            "sound" => self.sound = parse_bool(canon, value)?,
            "voice" => {
                let i = parse_enum(canon, value, VOICE_NAMES, "femme | homme")?;
                self.voice = VoiceSex::from_index(i).expect("indice borne par parse_enum");
            }
            "autostart" => self.autostart = parse_bool(canon, value)?,
            "dockdelay" => {
                let v = parse_i32(canon, value.trim_end_matches("ms").trim())?;
                if !(0..=DOCK_DELAY_MAX).contains(&v) {
                    return Err(CfgError::BadValue {
                        key: canon.to_string(),
                        value: value.to_string(),
                        expected: "un delai en millisecondes, de 0 a 10000",
                    });
                }
                self.dock_delay = v;
            }
            "stripcolor" | "stripcolor2" => {
                let c = parse_color(value).ok_or_else(|| CfgError::BadValue {
                    key: canon.to_string(),
                    value: value.to_string(),
                    expected: "#RRGGBB, rouge/red, orange, jaune/yellow, vert/green, bleu/blue, cyan, violet/purple, rose/pink, gris/grey, noir/black, blanc/white",
                })?;
                if canon == "stripcolor" {
                    self.strip_color = c;
                } else {
                    self.strip_color2 = c;
                }
            }
            "lang" => {
                let i = parse_enum(canon, value, LANG_NAMES, "auto | fr | en")?;
                self.lang = Lang::from_index(i).expect("indice borne par parse_enum");
            }
            "diagview" => {
                let i = parse_enum(canon, value, DIAG_VIEW_NAMES, "simple | expert")?;
                self.diag_view = DiagView::from_index(i).expect("indice borne par parse_enum");
            }
            "stripanim" => {
                let i = parse_enum(canon, value, STRIP_ANIM_NAMES, "off | ltr | rtl")?;
                self.strip_anim = StripAnim::from_index(i).expect("indice borne par parse_enum");
            }
            "restartafter" => {
                self.restart_after =
                    parse_restart_after(value).ok_or_else(|| CfgError::BadValue {
                        key: canon.to_string(),
                        value: value.to_string(),
                        expected: "0, ou de 4h a 72h, ou de 1j a 60j (ex. 5j, 36h)",
                    })?;
            }
            "updates" => {
                let i = parse_enum(canon, value, UPDATE_NAMES, "off | badge | prompt")?;
                self.updates = UpdateMode::from_index(i).expect("indice borne par parse_enum");
            }
            "x" => self.x = parse_i32(canon, value)?,
            "y" => self.y = parse_i32(canon, value)?,
            other => return Err(CfgError::UnknownKey(other.to_string())),
        }
        Ok(())
    }

    /// Valeur courante d'un reglage, sous forme textuelle canonique — celle
    /// qu'affiche `--show-config`.
    pub fn text_of(&self, canon: &str) -> Option<String> {
        Some(match canon {
            "mode" => self.mode.name().to_string(),
            "size" => self.size.name().to_string(),
            "shutdown" => (self.shutdown as i32).to_string(),
            "reboot" => (self.reboot as i32).to_string(),
            "security" => (self.security as i32).to_string(),
            "green" => self.green.name().to_string(),
            "guard" => self.guard.name().to_string(),
            "cover" => (self.guard.is_protected() as i32).to_string(),
            "guardgreen" => (self.guardgreen as i32).to_string(),
            "protect" => (self.protect as i32).to_string(),
            "lock" => (self.lock as i32).to_string(),
            "dock" => (self.dock as i32).to_string(),
            "topmost" => (self.topmost as i32).to_string(),
            "sound" => (self.sound as i32).to_string(),
            "voice" => self.voice.name().to_string(),
            "autostart" => (self.autostart as i32).to_string(),
            "updates" => self.updates.name().to_string(),
            "dockdelay" => self.dock_delay.to_string(),
            "restartafter" => restart_after_text(self.restart_after),
            "stripcolor" => color_text(self.strip_color),
            "stripcolor2" => color_text(self.strip_color2),
            "stripanim" => self.strip_anim.name().to_string(),
            "diagview" => self.diag_view.name().to_string(),
            "lang" => self.lang.name().to_string(),
            "x" => self.x.to_string(),
            "y" => self.y.to_string(),
            _ => return None,
        })
    }

    // -----------------------------------------------------------------------
    //  Registre
    // -----------------------------------------------------------------------

    /// Valeurs REG_DWORD a ecrire sous `HKCU\Software\PanicButton`.
    ///
    /// `guard` se dedouble ici en `SafetyCover` et `GuardType`, exactement
    /// comme le fait la version C++.
    ///
    /// La position de l'overlay n'est ecrite que lorsqu'elle est connue : tant
    /// qu'elle vaut [`POS_AUTO`], les deux valeurs sont omises plutot que de
    /// figer un nombre sentinelle dans le registre de l'utilisateur.
    pub fn to_registry(&self) -> Vec<(&'static str, i32)> {
        let mut out = vec![
            ("UiMode", self.mode.index() as i32),
            ("BtnSize5", self.size.index() as i32),
            ("ShowOff", self.shutdown as i32),
            ("ShowReboot", self.reboot as i32),
            ("ShowSas", self.security as i32),
            ("GreenAction", self.green.index() as i32),
            ("SafetyCover", self.guard.is_protected() as i32),
            ("GuardType", self.guard.index() as i32),
            ("GuardGreen2", self.guardgreen as i32),
            ("ProtectQuit", self.protect as i32),
            ("LockPos", self.lock as i32),
            ("DockTop", self.dock as i32),
            ("TopMost", self.topmost as i32),
            ("Voice", self.sound as i32),
            ("VoiceSex", self.voice.index() as i32),
            ("AutoStart", self.autostart as i32),
            ("UpdatePrompt", self.updates.index() as i32),
            ("DockDelay", self.dock_delay),
            ("RestartAfterHours", self.restart_after as i32),
            ("StripColor", self.strip_color as i32),
            ("StripColor2", self.strip_color2 as i32),
            ("StripAnim", self.strip_anim.index() as i32),
            ("DiagView", self.diag_view.index() as i32),
            ("Language", self.lang.index() as i32),
        ];
        if self.x != POS_AUTO && self.y != POS_AUTO {
            out.push(("OverlayX", self.x));
            out.push(("OverlayY", self.y));
        }
        out
    }

    /// Applique une valeur REG_DWORD relue au registre, ou un nom de valeur de
    /// stratégie. Renvoie `false` si le nom est inconnu.
    ///
    /// Une valeur hors domaine est ignoree plutot que refusee : un registre
    /// abime ne doit pas priver le poste de son bouton d'arret.
    pub fn apply_registry(&mut self, name: &str, value: i32) -> bool {
        let n = normalize_key(name);
        let b = value != 0;
        let i = if value < 0 {
            usize::MAX
        } else {
            value as usize
        };
        match n.as_str() {
            "uimode" => {
                if let Some(v) = UiMode::from_index(i) {
                    self.mode = v;
                }
            }
            // BtnSize est l'ancien nom, conserve pour relire une installation
            // anterieure a l'echelle a cinq crans.
            "btnsize5" | "btnsize" => {
                if let Some(v) = BtnSize::from_index(i) {
                    self.size = v;
                }
            }
            "showoff" => self.shutdown = b,
            "showreboot" => self.reboot = b,
            "showsas" => self.security = b,
            "greenaction" => {
                if let Some(v) = GreenAction::from_index(i) {
                    self.green = v;
                }
            }
            "safetycover" => {
                self.guard = if b {
                    if self.guard == Guard::None {
                        Guard::Cover
                    } else {
                        self.guard
                    }
                } else {
                    Guard::None
                }
            }
            "guardtype" => {
                if let Some(v) = Guard::from_index(i) {
                    self.guard = v;
                }
            }
            "guardgreen2" | "guardgreen" => self.guardgreen = b,
            "protectquit" => self.protect = b,
            "lockpos" => self.lock = b,
            "docktop" => self.dock = b,
            "topmost" => self.topmost = b,
            "voice" => self.sound = b,
            "voicesex" => {
                if let Some(v) = VoiceSex::from_index(i) {
                    self.voice = v;
                }
            }
            "autostart" => self.autostart = b,
            "dockdelay" => self.dock_delay = value.clamp(0, DOCK_DELAY_MAX),
            "stripcolor" => {
                if (0..=0xFF_FF_FF).contains(&value) {
                    self.strip_color = value as u32;
                }
            }
            "stripcolor2" => {
                if (0..=0xFF_FF_FF).contains(&value) {
                    self.strip_color2 = value as u32;
                }
            }
            "diagview" => {
                if let Some(v) = DiagView::from_index(i) {
                    self.diag_view = v;
                }
            }
            "language" => {
                if let Some(v) = Lang::from_index(i) {
                    self.lang = v;
                }
            }
            "stripanim" => {
                if let Some(v) = StripAnim::from_index(i) {
                    self.strip_anim = v;
                }
            }
            "restartafterhours" | "restartafter" => {
                self.restart_after = if value <= 0 {
                    0
                } else {
                    (value as u32).clamp(RESTART_AFTER_MIN, RESTART_AFTER_MAX)
                }
            }
            "updateprompt" => {
                if let Some(v) = UpdateMode::from_index(i) {
                    self.updates = v;
                }
            }
            "overlayx" => self.x = value,
            "overlayy" => self.y = value,
            // DirectMode : valeur heritee, redondante avec UiMode=2.
            "directmode" => {
                if b {
                    self.mode = UiMode::Direct;
                }
            }
            _ => return false,
        }
        true
    }

    // -----------------------------------------------------------------------
    //  Coherence et affichage
    // -----------------------------------------------------------------------

    /// Nombre de boutons visibles.
    pub fn visible_buttons(&self) -> usize {
        self.shutdown as usize + self.reboot as usize + self.security as usize
    }

    /// Corrige une configuration incoherente.
    ///
    /// Un bouton au moins doit rester visible. C'est exactement le defaut qui
    /// avait fait disparaitre le bouton VERT dans la version C++ : une ecriture
    /// hors tableau avait mis `ShowSas` a zero, et la valeur fautive avait
    /// ensuite ete enregistree.
    pub fn sanitize(&mut self) {
        if self.visible_buttons() == 0 {
            self.shutdown = true;
        }
    }

    /// Reproduit mot pour mot la sortie de `PANIC.exe --show-config`.
    ///
    /// `locked` dit si un reglage est impose par une stratégie ; la version
    /// C++ ajoute alors `   (GPO)`. La ligne `guardgreen` n'a jamais porte ce
    /// suffixe, et la ligne `x, y` groupe les deux positions.
    pub fn show_config(&self, locked: &dyn Fn(&str) -> bool) -> String {
        let mut s = String::from("Configuration effective de PANIC\n");
        s.push_str("(GPO = impose par une strategie, non modifiable par l'utilisateur)\n");
        let gpo = |k: &str| if locked(k) { "   (GPO)" } else { "" };
        for canon in [
            "mode", "size", "shutdown", "reboot", "security", "green", "guard",
        ] {
            s.push_str(&format!(
                "  {:<11} = {}{}\n",
                canon,
                self.text_of(canon).expect("reglage connu"),
                gpo(canon)
            ));
        }
        s.push_str(&format!(
            "  {:<11} = {}\n",
            "guardgreen", self.guardgreen as i32
        ));
        for canon in [
            "protect",
            "lock",
            "dock",
            "topmost",
            "sound",
            "voice",
            "autostart",
            "updates",
            "dockdelay",
            "restartafter",
            "stripcolor",
            "stripcolor2",
            "stripanim",
            "diagview",
            "lang",
        ] {
            s.push_str(&format!(
                "  {:<11} = {}{}\n",
                canon,
                self.text_of(canon).expect("reglage connu"),
                gpo(canon)
            ));
        }
        s.push_str(&format!("  {:<11} = {}, {}\n", "x, y", self.x, self.y));
        s
    }

    /// Reproduit la ligne de journal de la version C++.
    pub fn log_line(&self) -> String {
        format!(
            "config : mode={} taille={} rouge={} bleu={} vert={} garde={}/{} ancre={} verrou={} son={}",
            self.mode.index(),
            self.size.index(),
            self.shutdown as i32,
            self.reboot as i32,
            self.security as i32,
            self.guard.index(),
            self.guardgreen as i32,
            self.dock as i32,
            self.lock as i32,
            self.sound as i32
        )
    }
}

// ===========================================================================
//  Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_cpp_log_line() {
        let c = Config::default();
        assert_eq!(
            c.log_line(),
            "config : mode=1 taille=0 rouge=1 bleu=1 vert=1 garde=1/1 ancre=1 verrou=1 son=1"
        );
    }

    #[test]
    fn every_setting_has_unique_normalized_keys() {
        let mut seen = Vec::new();
        for s in SETTINGS {
            assert!(!s.keys.is_empty(), "reglage sans cle : {}", s.policy);
            for k in s.keys {
                let n = normalize_key(k);
                assert!(!seen.contains(&n), "cle en double : {n}");
                seen.push(n);
            }
        }
    }

    #[test]
    fn every_setting_is_reachable_readable_and_settable() {
        for s in SETTINGS {
            for k in s.keys {
                assert!(find_setting(k).is_some(), "cle introuvable : {k}");
            }
            let canon = s.keys[0];
            assert!(
                Config::default().text_of(canon).is_some(),
                "text_of ne connait pas {canon}"
            );
            let sample = match s.kind {
                Kind::Bool => "1",
                Kind::Int => "42",
                Kind::Enum(_) => "0",
            };
            let mut c = Config::default();
            assert_eq!(
                c.apply(canon, sample),
                Ok(()),
                "apply refuse {canon}={sample}"
            );
        }
    }

    /// Chaque nom de valeur ecrit au registre doit pouvoir etre relu, et chaque
    /// nom de stratégie annonce dans l'aide du binaire doit etre reconnu.
    #[test]
    fn registry_names_round_trip() {
        let c = Config {
            x: 0,
            y: 0,
            ..Default::default()
        };
        assert_eq!(c.to_registry().len(), 26, "26 valeurs attendues");
        for (name, _) in c.to_registry() {
            let mut d = Config::default();
            assert!(d.apply_registry(name, 0), "valeur non relue : {name}");
        }
        for name in [
            "UiMode",
            "BtnSize5",
            "ShowOff",
            "ShowReboot",
            "ShowSas",
            "GreenAction",
            "SafetyCover",
            "GuardType",
            "GuardGreen",
            "ProtectQuit",
            "LockPos",
            "DockTop",
            "TopMost",
            "Voice",
            "VoiceSex",
            "AutoStart",
            "UpdatePrompt",
            "DockDelay",
            "RestartAfterHours",
            "StripColor",
            "StripColor2",
            "StripAnim",
            "DiagView",
            "Language",
        ] {
            let mut d = Config::default();
            assert!(
                d.apply_registry(name, 1),
                "nom de strategie inconnu : {name}"
            );
        }
    }

    #[test]
    fn a_full_registry_round_trip_is_lossless() {
        let original = Config {
            mode: UiMode::Direct,
            size: BtnSize::P250,
            shutdown: false,
            reboot: true,
            security: true,
            green: GreenAction::Logoff,
            updates: UpdateMode::Badge,
            dock_delay: 750,
            restart_after: 36,
            strip_color: 0x12_34_56,
            strip_color2: 0xAB_CD_EF,
            strip_anim: StripAnim::RightToLeft,
            diag_view: DiagView::Expert,
            lang: Lang::En,
            guard: Guard::Glass,
            guardgreen: false,
            protect: false,
            lock: false,
            dock: false,
            topmost: false,
            sound: false,
            voice: VoiceSex::Man,
            autostart: true,
            x: 1234,
            y: -56,
        };
        let mut relu = Config::default();
        for (name, value) in original.to_registry() {
            assert!(relu.apply_registry(name, value), "{name}");
        }
        assert_eq!(relu, original);
    }

    #[test]
    fn an_unknown_overlay_position_is_not_written() {
        let c = Config::default();
        assert_eq!(c.x, POS_AUTO);
        let names: Vec<&str> = c.to_registry().iter().map(|(n, _)| *n).collect();
        assert!(!names.contains(&"OverlayX"), "{names:?}");
        assert!(!names.contains(&"OverlayY"));
        let c = Config {
            x: 10,
            y: 20,
            ..Default::default()
        };
        let r = c.to_registry();
        assert!(r.contains(&("OverlayX", 10)) && r.contains(&("OverlayY", 20)));
    }

    #[test]
    fn guard_is_stored_on_two_values() {
        let pairs = |g: Guard| {
            let c = Config {
                guard: g,
                ..Default::default()
            };
            let r = c.to_registry();
            let get = |k: &str| r.iter().find(|(n, _)| *n == k).unwrap().1;
            (get("SafetyCover"), get("GuardType"))
        };
        assert_eq!(pairs(Guard::None), (0, 0), "aucune protection");
        assert_eq!(pairs(Guard::Cover), (1, 1));
        assert_eq!(pairs(Guard::Glass), (1, 2));
    }

    #[test]
    fn the_cover_compatibility_key_preserves_the_guard_type() {
        let mut c = Config {
            guard: Guard::Glass,
            ..Default::default()
        };
        // cover=1 ne doit pas degrader une glace en capot.
        c.apply("cover", "1").unwrap();
        assert_eq!(c.guard, Guard::Glass);
        // cover=0 retire toute protection.
        c.apply("cover", "0").unwrap();
        assert_eq!(c.guard, Guard::None);
        // cover=1 repose un capot quand il n'y avait rien.
        c.apply("capot", "1").unwrap();
        assert_eq!(c.guard, Guard::Cover);
    }

    #[test]
    fn green_action_accepts_french_and_english_names() {
        for (txt, expect) in [
            ("menu", GreenAction::Menu),
            ("sas", GreenAction::Sas),
            ("ctrlaltsuppr", GreenAction::Sas),
            ("lock", GreenAction::Lock),
            ("verrou", GreenAction::Lock),
            ("taskmgr", GreenAction::TaskMgr),
            ("taches", GreenAction::TaskMgr),
            ("tâches", GreenAction::TaskMgr),
            ("switch", GreenAction::Switch),
            ("utilisateur", GreenAction::Switch),
            ("logoff", GreenAction::Logoff),
            ("deconnexion", GreenAction::Logoff),
            ("5", GreenAction::Logoff),
        ] {
            let mut c = Config::default();
            c.apply("green", txt)
                .unwrap_or_else(|e| panic!("green={txt} : {e}"));
            assert_eq!(c.green, expect, "green={txt}");
        }
    }

    #[test]
    fn size_accepts_both_naming_schemes() {
        for (txt, expect) in [
            ("100%", BtnSize::P100),
            ("100", BtnSize::P100),
            ("normale", BtnSize::P100),
            ("125", BtnSize::P125),
            ("160 %", BtnSize::P160),
            ("200%", BtnSize::P200),
            ("250", BtnSize::P250),
            ("minuscule", BtnSize::P100),
            ("tiny", BtnSize::P100),
            ("tres-petit", BtnSize::P125),
            ("trespetit", BtnSize::P125),
            ("xsmall", BtnSize::P125),
            ("petit", BtnSize::P160),
            ("moyen", BtnSize::P200),
            ("grand", BtnSize::P250),
            ("4", BtnSize::P250),
            ("25%", BtnSize::P25),
            ("50", BtnSize::P50),
            ("75 %", BtnSize::P75),
        ] {
            let mut c = Config::default();
            c.apply("taille", txt)
                .unwrap_or_else(|e| panic!("taille={txt} : {e}"));
            assert_eq!(c.size, expect, "taille={txt}");
        }
    }

    #[test]
    fn accent_and_case_insensitive_keys() {
        let mut c = Config::default();
        assert!(c.apply("SÉCURITÉ", "0").is_ok());
        assert!(!c.security);
        assert!(c.apply("Securite", "oui").is_ok());
        assert!(c.security);
    }

    #[test]
    fn booleans_accept_french_and_english() {
        for (txt, expect) in [
            ("1", true),
            ("0", false),
            ("oui", true),
            ("NON", false),
            ("true", true),
            ("Off", false),
            ("on", true),
        ] {
            let mut c = Config::default();
            c.apply("son", txt).unwrap();
            assert_eq!(c.sound, expect, "son={txt}");
        }
    }

    #[test]
    fn bad_values_are_refused_and_change_nothing() {
        let mut c = Config::default();
        assert!(matches!(
            c.apply("mode", "7"),
            Err(CfgError::BadValue { .. })
        ));
        assert!(matches!(
            c.apply("green", "eteindre"),
            Err(CfgError::BadValue { .. })
        ));
        assert!(matches!(
            c.apply("x", "gauche"),
            Err(CfgError::BadValue { .. })
        ));
        assert!(matches!(
            c.apply("couleur", "1"),
            Err(CfgError::UnknownKey(_))
        ));
        assert_eq!(c, Config::default());
    }

    #[test]
    fn an_out_of_range_registry_value_is_ignored_not_fatal() {
        let mut c = Config::default();
        assert!(c.apply_registry("UiMode", 99));
        assert_eq!(c.mode, UiMode::Overlay, "le mode valide doit survivre");
        assert!(c.apply_registry("GreenAction", -1));
        assert_eq!(c.green, GreenAction::Menu);
        assert!(!c.apply_registry("CleQuiNExistePas", 1));
    }

    #[test]
    fn legacy_registry_names_are_still_read() {
        let mut c = Config::default();
        assert!(c.apply_registry("BtnSize", 3));
        assert_eq!(c.size, BtnSize::P200);
        assert!(c.apply_registry("DirectMode", 1));
        assert_eq!(c.mode, UiMode::Direct);
    }

    #[test]
    fn sanitize_restores_a_visible_button() {
        let mut c = Config {
            shutdown: false,
            reboot: false,
            security: false,
            ..Default::default()
        };
        c.sanitize();
        assert_eq!(c.visible_buttons(), 1);
        assert!(c.shutdown);
    }

    #[test]
    fn show_config_matches_the_cpp_layout() {
        let c = Config::default();
        let out = c.show_config(&|k| k == "mode");
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "Configuration effective de PANIC");
        assert_eq!(lines[2], "  mode        = overlay   (GPO)");
        assert_eq!(lines[3], "  size        = 100%");
        assert_eq!(lines[8], "  guard       = cover");
        assert_eq!(lines[9], "  guardgreen  = 1");
        assert_eq!(lines[15], "  voice       = femme");
        assert_eq!(
            *lines.last().unwrap(),
            format!("  x, y        = {}, {}", POS_AUTO, POS_AUTO)
        );
    }

    #[test]
    fn plate_radius_increases_with_size() {
        let mut last = 0.0f32;
        for b in BtnSize::ASCENDING {
            let r = b.plate_radius();
            assert!(r > last, "{b:?} pas plus grande que la precedente");
            last = r;
        }
        // Chaque taille est atteignable par son indice de registre.
        for i in 0..8 {
            assert!(BtnSize::ASCENDING.contains(&BtnSize::from_index(i).unwrap()));
        }
        assert_eq!(BtnSize::P25.plate_radius(), 10.0);
        assert_eq!(BtnSize::P50.plate_radius(), 20.0);
        assert_eq!(BtnSize::P100.plate_radius(), 40.0);
        assert_eq!(BtnSize::P200.plate_radius(), 80.0);
        // Au-dessus de 100 % : chaque cran agrandit d'un facteur proche de 1,25.
        for i in 1..5 {
            let a = BtnSize::from_index(i - 1).unwrap().plate_radius();
            let b = BtnSize::from_index(i).unwrap().plate_radius();
            let k = b / a;
            assert!(
                (1.24..=1.29).contains(&k),
                "rapport {k} entre les crans {} et {i}",
                i - 1
            );
        }
    }

    #[test]
    fn dock_delay_is_in_milliseconds_and_bounded() {
        let mut c = Config::default();
        assert_eq!(c.dock_delay, DOCK_DELAY_DEFAULT);
        c.apply("dockdelay", "800").unwrap();
        assert_eq!(c.dock_delay, 800);
        c.apply("delailisere", "250ms").unwrap();
        assert_eq!(c.dock_delay, 250);
        c.apply("dockdelay", "0").unwrap();
        assert_eq!(c.dock_delay, 0);
        assert!(c.apply("dockdelay", "-5").is_err());
        assert!(c.apply("dockdelay", "60000").is_err());
        assert_eq!(c.dock_delay, 0, "une valeur refusee ne change rien");
        // Une valeur de registre hors bornes est ramenee dans les bornes.
        c.apply_registry("DockDelay", 999_999);
        assert_eq!(c.dock_delay, DOCK_DELAY_MAX);
    }

    #[test]
    fn registry_key_paths_match_the_binary() {
        assert_eq!(REG_USER_KEY, r"Software\PanicButton");
        assert_eq!(REG_POLICY_KEY_HKLM, r"SOFTWARE\Policies\PanicButton");
        assert_eq!(
            REG_RUN_KEY,
            r"Software\Microsoft\Windows\CurrentVersion\Run"
        );
        assert_eq!(REG_RUN_VALUE, "PANIC");
        assert_eq!(SINGLE_INSTANCE_MUTEX, r"Local\PanicButtonSingleInstance");
    }

    #[test]
    fn restart_after_reads_hours_and_days() {
        let mut c = Config::default();
        assert_eq!(c.restart_after, 120, "5 jours par defaut");
        assert_eq!(c.text_of("restartafter").unwrap(), "5j");
        c.apply("restartafter", "36h").unwrap();
        assert_eq!(c.restart_after, 36);
        assert_eq!(c.text_of("restartafter").unwrap(), "36h");
        c.apply("entretien", "7 jours").unwrap();
        assert_eq!(c.restart_after, 168);
        c.apply("restartafter", "2d").unwrap();
        assert_eq!(c.text_of("restartafter").unwrap(), "2j");
        c.apply("restartafter", "off").unwrap();
        assert_eq!(c.restart_after, 0);
        assert!(c.apply("restartafter", "2h").is_err(), "sous 4 heures");
        assert!(
            c.apply("restartafter", "61j").is_err(),
            "au-dela de 60 jours"
        );
        assert!(c.apply("restartafter", "5 semaines").is_err());
        c.apply_registry("RestartAfterHours", 99_999);
        assert_eq!(c.restart_after, RESTART_AFTER_MAX);
        c.apply_registry("RestartAfterHours", -3);
        assert_eq!(c.restart_after, 0);
    }

    #[test]
    fn strip_colors_and_animation() {
        let mut c = Config::default();
        assert_eq!(c.text_of("stripcolor").unwrap(), "#E02820");
        assert_eq!(c.strip_anim, StripAnim::Off);
        c.apply("stripcolor", "#1f6fd6").unwrap();
        assert_eq!(c.strip_color, 0x1F6FD6);
        c.apply("couleurlisere2", "vert").unwrap();
        assert_eq!(c.text_of("stripcolor2").unwrap(), "#2E9E4A");
        c.apply("stripanim", "droite").unwrap();
        assert_eq!(c.strip_anim, StripAnim::RightToLeft);
        c.apply("stripanim", "ltr").unwrap();
        assert_eq!(c.text_of("stripanim").unwrap(), "ltr");
        assert!(c.apply("stripcolor", "#12345").is_err());
        assert!(c.apply("stripcolor", "fuchsia").is_err());
        assert!(
            c.apply("stripcolor", "16777216").is_err(),
            "au-dela de 0xFFFFFF"
        );
        c.apply_registry("StripColor", 0x00FF00);
        assert_eq!(c.strip_color, 0x00FF00);
        c.apply_registry("StripColor", -1);
        assert_eq!(c.strip_color, 0x00FF00, "valeur hors domaine ignoree");
        c.apply_registry("StripAnim", 9);
        assert_eq!(
            c.strip_anim,
            StripAnim::LeftToRight,
            "indice inconnu ignore"
        );
    }

    #[test]
    fn green_button_can_open_services() {
        let mut c = Config::default();
        c.apply("green", "services").unwrap();
        assert_eq!(c.green, GreenAction::Services);
        assert_eq!(c.green.index(), 6, "indice ajoute a la suite des existants");
        c.apply_registry("GreenAction", 6);
        assert_eq!(c.green, GreenAction::Services);
    }

    #[test]
    fn green_button_can_sleep_or_hibernate() {
        let mut c = Config::default();
        c.apply("green", "veille").unwrap();
        assert_eq!(c.green, GreenAction::Sleep);
        assert_eq!(c.text_of("green").unwrap(), "sleep");
        c.apply("actionverte", "veille-prolongee").unwrap();
        assert_eq!(c.green, GreenAction::Hibernate);
        assert_eq!(c.green.index(), 8);
        c.apply_registry("GreenAction", 7);
        assert_eq!(c.green, GreenAction::Sleep);
        c.apply_registry("GreenAction", 9);
        assert_eq!(c.green, GreenAction::Sleep, "indice inconnu ignore");
        c.apply("green", "hibernate").unwrap();
        assert_eq!(c.green, GreenAction::Hibernate);
    }

    #[test]
    fn verification_view_simple_or_expert() {
        let mut c = Config::default();
        assert_eq!(c.diag_view, DiagView::Simple, "vue simplifiee par defaut");
        c.apply("diagview", "expert").unwrap();
        assert_eq!(c.diag_view, DiagView::Expert);
        assert_eq!(c.text_of("diagview").unwrap(), "expert");
        c.apply("vueverification", "simplifiee").unwrap();
        assert_eq!(c.diag_view, DiagView::Simple);
        assert!(c.apply("diagview", "geek").is_err());
        c.apply_registry("DiagView", 1);
        assert_eq!(c.diag_view, DiagView::Expert);
    }

    #[test]
    fn language_setting() {
        let mut c = Config::default();
        assert_eq!(c.lang, Lang::Auto, "langue de Windows par defaut");
        assert!(c.lang.is_english(false));
        assert!(!c.lang.is_english(true));
        c.apply("langue", "anglais").unwrap();
        assert_eq!(c.lang, Lang::En);
        assert_eq!(c.text_of("lang").unwrap(), "en");
        c.apply("lang", "FR").unwrap();
        assert!(!c.lang.is_english(false));
        assert!(c.apply("lang", "de").is_err());
        c.apply_registry("Language", 2);
        assert_eq!(c.lang, Lang::En);
        c.apply_registry("Language", 9);
        assert_eq!(c.lang, Lang::En, "valeur hors domaine ignoree");
    }

}
