//! Fenetre « PANIC — Aide » : un mode d'emploi illustre.
//!
//! Le document est dessine en GDI+, comme les boutons : titres, paragraphes,
//! listes, encadres de commandes, et surtout des illustrations tracees par le
//! meme code que l'interface (`draw.rs`) — les boutons de l'aide sont donc
//! exactement ceux de l'application. L'illustration d'ouverture est animee.
//!
//! Molette, barre de defilement, fleches, Page precedente/suivante,
//! Debut/Fin ; Echap ferme.

use panic_core::i18n::t as tr;
use panic_core::tf;
use std::cell::RefCell;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, EndPaint, InvalidateRect, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::SetScrollInfo;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_NEXT, VK_PRIOR, VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use panic_core::arm::Phase;
use panic_core::config::{BtnSize, GreenAction, Guard};
use panic_core::geom::ButtonKind;
use panic_core::uptime::{self, Level};

use super::app::{self, HELP_HWND};
use super::draw::{self, ButtonView, WindowView};
use super::gdip::{argb, fade, Brush, Canvas, Font, Path, Pen, FONT_BOLD, FONT_REGULAR};
use super::util::{self, wide};

const CLASS: &str = "PanicHelpWnd";
const TIMER_ANIM: usize = 1;

// Couleurs du document.
const BG: u32 = argb(255, 244, 245, 247);
const INK: u32 = argb(255, 40, 44, 52);
const SOFT: u32 = argb(255, 105, 112, 124);
const ACCENT: u32 = argb(255, 190, 30, 26);
const PANEL_TOP: u32 = argb(255, 44, 48, 57);
const PANEL_BOTTOM: u32 = argb(255, 26, 28, 34);
const ON_DARK: u32 = argb(255, 232, 234, 238);
const ON_DARK_SOFT: u32 = argb(255, 160, 168, 180);

// ---------------------------------------------------------------------------
//  Le document
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fig {
    Hero,
    Trio,
    Uptime,
    Cover,
    Glass,
    Countdown,
    Green,
    Window,
    Overlay,
    Dock,
    Tray,
    Menu,
    Sizes,
    Keys,
    Vignettes,
    Updates,
    Maintenance,
}

impl Fig {
    /// Hauteur de l'illustration a 96 ppp.
    fn height(self) -> f32 {
        match self {
            Fig::Hero => 190.0,
            Fig::Trio => 185.0,
            Fig::Uptime => 112.0,
            Fig::Cover | Fig::Glass => 205.0,
            Fig::Countdown => 175.0,
            Fig::Green => 270.0,
            Fig::Window => 330.0,
            Fig::Overlay => 280.0,
            Fig::Dock => 200.0,
            Fig::Tray => 150.0,
            Fig::Menu => 230.0,
            Fig::Sizes => 300.0,
            Fig::Keys => 120.0,
            Fig::Vignettes => 190.0,
            Fig::Updates => 215.0,
            Fig::Maintenance => 225.0,
        }
    }
}

enum Block {
    Title(&'static str, String),
    H(&'static str),
    P(String),
    List(&'static [&'static str]),
    Code(&'static str),
    Note(&'static str),
    Fig(Fig),
}

fn p(s: &str) -> Block {
    Block::P(s.to_string())
}

fn document() -> Vec<Block> {
    if panic_core::i18n::en() {
        document_en()
    } else {
        document_fr()
    }
}

fn document_fr() -> Vec<Block> {
    use Block::*;
    vec![
        Title("PANIC", format!("Arrêt et redémarrage d'urgence · Windows 10 et 11 · sans droit administrateur · version {}", panic_core::VERSION)),
        Fig(self::Fig::Hero),
        //
        H("Ce que fait PANIC"),
        p("PANIC place à l'écran trois gros boutons coup-de-poing, simples et sûrs, pour éteindre, redémarrer ou sécuriser le poste instantanément — sans passer par le menu Démarrer, et sans attendre qu'une application bloquée veuille bien se fermer. Capot et glace de sécurité contre les clics accidentels, décompte annulable, liseré discret replié en haut de l'écran. PANIC surveille aussi depuis quand le PC n'a pas vraiment redémarré, guide l'installation des mises à jour Windows jusqu'au redémarrage qui les finalise et, au-delà de 5 jours sans redémarrage, conseille un redémarrage d'entretien."),
        p("Pourquoi c'est important : beaucoup d'utilisateurs ne surveillent pas leurs mises à jour et ne les appliquent pas. Des correctifs de sécurité restent alors en attente pendant des semaines, et c'est tout le système — personnel ou professionnel — qui reste exposé à des failles pourtant déjà corrigées. PANIC rend ces mises à jour visibles et accompagne l'utilisateur, pas à pas, jusqu'au redémarrage."),
        Fig(self::Fig::Trio),
        List(&[
            "ARRÊT (rouge, socle jaune) — extinction forcée immédiate : toutes les applications sont fermées d'office.",
            "REDÉMARRER LE PC (bleu, socle acier) — redémarrage complet. Il finalise les mises à jour Windows déjà installées qui n'attendent plus que lui ; il ne télécharge ni n'installe de nouvelles mises à jour.",
            "SÉCURITÉ (vert) — l'équivalent de Ctrl+Alt+Suppr : verrouiller la session, gestionnaire des tâches, changer d'utilisateur, fermer la session — et aussi services Windows, mise en veille, veille prolongée.",
        ]),
        Note("Le rouge et le bleu ferment les applications d'office : ce qui n'est pas enregistré est perdu. C'est le principe même d'un bouton d'urgence — d'où les protections décrites plus bas."),
        //
        H("Le compteur « PC redémarré depuis »"),
        p("Avec le démarrage rapide de Windows, éteindre puis rallumer le PC ne redémarre pas vraiment le système : la session est restaurée depuis un fichier d'hibernation. Les mises à jour installées restent en attente de finalisation et le poste accumule des jours de fonctionnement sans s'en rendre compte. Le compteur affiche le temps écoulé depuis le dernier vrai démarrage ; seul un redémarrage le remet à zéro."),
        Fig(self::Fig::Uptime),
        p("Il apparaît sous les boutons en mode fenêtre, dans l'info-bulle de chaque bouton et sur l'icône de la zone de notification. Ses couleurs suivent le seuil du redémarrage d'entretien (5 jours par défaut) : vert sous la moitié du seuil, orange à partir de la moitié, rouge quand il est atteint. C'est le même temps que le « Temps d'activité » du Gestionnaire des tâches : la mise en veille est comptée."),
        //
        H("Mises à jour Windows"),
        p("Quand Windows a des mises à jour pour le PC, PANIC guide l'utilisateur en deux étapes, dans l'ordre où elles se font. Dans les deux cas, le bouton bleu porte une pastille orange, la ligne d'état dit quelle étape est en cours, et une notification apparaît une fois près de l'horloge. Un clic sur la pastille orange ouvre aussitôt la fenêtre qui explique quoi faire, avec le dernier relevé ; PANIC interroge Windows Update en même temps et l'actualise en direct (le pied de fenêtre indique « Vérification… »). S'il n'y a plus rien à faire, elle se ferme et confirme que le PC est à jour."),
        List(&[
            "ÉTAPE 1 — INSTALLER. Des mises à jour sont disponibles mais pas encore installées (par exemple des correctifs de sécurité .NET). Un redémarrage ne les installe pas. PANIC propose « Ouvrir Windows Update » : la page s'ouvre et lance la recherche ; il reste à cliquer « Télécharger et installer » (ou « Installer tout »). On peut continuer à travailler pendant ce temps. La fenêtre numérote les mises à jour : en gras et en grand celles du système Windows, avec leur nature (cumulative, sécurité), leur taille et si elles sont déjà téléchargées ; puis, sous un double trait, les pilotes.",
            "ÉTAPE 2 — REDÉMARRER. Les mises à jour sont installées et n'attendent plus qu'un redémarrage. Dès que l'installation est terminée, PANIC le voit (il vérifie toutes les deux minutes pendant l'heure qui suit l'ouverture de Windows Update) et propose « Redémarrer maintenant » : c'est le bouton bleu qui finalise les mises à jour. La fenêtre liste, numérotées, celles qui ont été installées depuis le dernier démarrage.",
        ]),
        Fig(self::Fig::Updates),
        p("Chaque proposition arrive deux minutes après la détection, jamais pendant qu'une protection est ouverte. « Me le rappeler » la reporte d'une heure ou de quatre heures. Les définitions antivirus, que Windows installe seul, et les aperçus sont ignorés ; les pilotes facultatifs sont listés pour information mais, à eux seuls, ne déclenchent ni pastille ni rappel. Tant que la pastille est affichée, PANIC revérifie toutes les deux minutes : elle s'efface d'elle-même dès que Windows a terminé. Une mise à jour que l'historique de Windows Update montre déjà installée n'est plus comptée, même si le cache de Windows ne l'a pas encore rayée."),
        List(&[
            "Agent Windows Update : indicateur officiel « redémarrage requis », et liste des mises à jour disponibles non installées (recherche dans le cache local, sans accès au réseau ni au serveur WSUS).",
            "Registre : RebootRequired (Windows Update), RebootPending (maintenance des composants), UpdateExeVolatile ; PackagesPending est affiché au diagnostic à titre indicatif seulement, car il reste souvent posé après le redémarrage.",
            "Vérification toutes les dix minutes, à chaque sortie de veille, et à la demande : menu « Vérifier les mises à jour Windows ». Le menu « Ouvrir Windows Update » ouvre directement la page.",
        ]),
        p("La fenêtre « État de Windows Update » (menu « Vérifier les mises à jour Windows ») s'ouvre aussitôt avec le dernier relevé, puis se met à jour d'elle-même quand Windows Update a répondu (« Vérification… » en tête). Elle commence toujours par le verdict, en grand et en couleur : vert « Votre PC est à jour », orange pour l'étape 1 (installer) ou 2 (redémarrer), bleu clair pour le redémarrage d'entretien, gris si Windows Update n'a pas pu être interrogé. Deux présentations, au choix dans les Paramètres (rubrique « Mises à jour et entretien », liste « Vérification ») :"),
        List(&[
            "VUE SIMPLIFIÉE (par défaut) — quatre lignes à pastille de couleur : mises à jour à installer, redémarrage requis, temps de fonctionnement rapporté au seuil d'entretien, version de Windows ; puis une phrase : « Tous les signaux sont au vert », ou le signal actif. Pensée pour l'utilisateur.",
            "VUE EXPERT — trois cartes (mises à jour, redémarrage, entretien avec sa jauge), puis le tableau des détails techniques : version de Windows, indicateurs de l'Agent Windows Update, titres des mises à jour à installer, pilotes facultatifs, installations depuis le démarrage, signaux du registre un par un ; enfin les réglages en vigueur. Pensée pour le support.",
            "Dans les deux vues : « Ouvrir Windows Update » (en tête dès qu'il y a quelque chose à faire) et « Copier le diagnostic », qui met le texte complet dans le presse-papiers, prêt à coller dans un ticket ou un courriel. Échap ou « Fermer » referme.",
        ]),
        p("Le réglage « Mises à jour Windows » des Paramètres permet de ne rien signaler, de se contenter de la pastille, ou de guider pas à pas (par défaut). Aucun droit administrateur n'est nécessaire."),
        //
        H("Redémarrage d'entretien"),
        p("Pour le bien-être technique du PC, PANIC conseille un redémarrage quand le poste fonctionne depuis trop longtemps sans en avoir eu, même sans aucune mise à jour en attente. Microsoft recommande de redémarrer un PC Windows au moins une fois par semaine ; le seuil par défaut de PANIC est de 5 jours."),
        List(&[
            "Un redémarrage libère la mémoire et « relance Windows à neuf » — c'est une image : vos documents, fichiers et réglages sont conservés.",
            "Il redémarre les applications, services et pilotes qui se dégradent avec le temps (fuites de mémoire, connexions figées, périphériques qui ne répondent plus).",
            "Il termine les installations qui attendent un redémarrage.",
        ]),
        Fig(self::Fig::Maintenance),
        p("Quand le seuil est atteint, le bouton bleu prend une pastille bleu clair à flèche circulaire, la ligne d'état l'indique et une notification apparaît une fois. Deux minutes plus tard, la fenêtre « Redémarrage d'entretien » propose « Redémarrer maintenant », « Me le rappeler dans 1 heure » ou « dans 4 heures ». Le contour orange du clavier est sur « 1 heure » : Entrée ou Échap ne redémarrent jamais le PC par erreur. Un clic sur la pastille rouvre la fenêtre à tout moment."),
        List(&[
            "Les mises à jour passent en premier : tant qu'une étape de mise à jour est affichée, l'entretien attend — le redémarrage de l'étape 2 le règle du même coup, et sa fenêtre le mentionne.",
            "Jamais pendant qu'une protection est ouverte. Tout s'efface au redémarrage, puisque le compteur repart de zéro.",
            "Éteindre puis rallumer ne compte pas : avec le démarrage rapide, ce n'est pas un vrai redémarrage.",
        ]),
        p("Réglage : Paramètres, rubrique « Mises à jour et entretien » > « Conseiller un redémarrage après », en heures (4 à 72) ou en jours (1 à 60) ; case décochée, aucune incitation. Par stratégie : valeur RestartAfterHours (en heures, 0 = désactivé). En ligne de commande : restartafter=5j, restartafter=36h ou restartafter=0."),
        //
        H("Le capot de sécurité"),
        p("Un capot translucide recouvre chaque bouton. Premier clic : il se soulève et l'annonce vocale est jouée. Second clic sur le champignon : l'action part."),
        Fig(self::Fig::Cover),
        Note("Un double-clic ne peut pas déclencher l'action : le second clic doit suivre l'ouverture d'au moins quatre dixièmes de seconde."),
        //
        H("La glace de sécurité"),
        p("Une vitre sérigraphiée dans son cadre à quatre vis. Le clic la fait voler en treize éclats depuis le point exact où vous avez appuyé ; elle se reforme d'elle-même à la fin du décompte."),
        Fig(self::Fig::Glass),
        //
        H("Le décompte"),
        p("Sans second clic, la protection se remet en place au bout de 6 secondes — ou de la durée de l'annonce plus deux secondes si elle est plus longue. Un anneau rouge le montre en mode overlay, une barre en mode fenêtre."),
        Fig(self::Fig::Countdown),
        //
        H("Le bouton vert"),
        p("Il porte la même protection que les deux autres mais ne joue aucune annonce : son action n'a rien de destructeur. La case « Protéger aussi le bouton vert » permet de le laisser libre, accessible d'un seul clic. Par défaut il ouvre le menu de sécurité :"),
        Fig(self::Fig::Green),
        p("Le menu propose aussi « Services Windows », qui ouvre la console des services (services.msc) : consulter l'état d'un service est possible avec un compte standard ; le démarrer, l'arrêter ou le modifier demande les droits d'administrateur, que Windows réclame lui-même."),
        p("Sous un second trait, « Mettre en veille » et « Mise en veille prolongée ». La veille coupe presque tout et le PC se réveille en quelques secondes ; la veille prolongée enregistre la session sur le disque puis éteint le PC, qui la retrouve intacte au rallumage. Aucun droit administrateur n'est nécessaire. Si Windows ne permet pas l'une ou l'autre sur ce PC, l'entrée est grisée avec la raison : la veille prolongée est souvent désactivée sur les postes gérés (un administrateur la réactive avec powercfg /hibernate on). Sur les PC à veille moderne, la mise en veille passe par l'extinction de l'écran, comme le bouton d'alimentation."),
        Note("Ni la veille ni la veille prolongée ne sont des redémarrages : elles ne finalisent pas les mises à jour installées et le compteur « PC redémarré depuis » continue de tourner. Quand une étape 2 est en cours, le menu le rappelle. Pour finaliser, c'est le bouton bleu."),
        p("La liste « Bouton vert » des Paramètres peut aussi lui affecter directement une seule action ; l'inscription du champignon suit le choix (VERROU, TÂCHES, UTILISATEUR, SESSION, SERVICES, VEILLE, HIBERNER)."),
        p("Le vrai Ctrl+Alt+Suppr — celui qui bascule sur le bureau sécurisé — est réservé par Windows aux programmes dûment autorisés : PANIC compilé avec uiAccess=\"true\" dans son manifeste, signé (Authenticode), installé dans C:\\Program Files, et stratégie « Disable or enable software Secure Attention Sequence » activée. Si une condition manque, PANIC le signale une fois puis affiche le menu de sécurité."),
        Code("HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System\n    SoftwareSASGeneration = 2   (applications)  ou 3 (services + applications)"),
        //
        H("Mode fenêtre complète"),
        p("Une fenêtre classique : les boutons, leur légende, l'état et le compteur. La roue dentée, en haut à droite, ouvre les Paramètres."),
        Fig(self::Fig::Window),
        Fig(self::Fig::Keys),
        //
        H("Mode overlay : les boutons flottants"),
        p("Seulement les boutons, sans cadre, par-dessus toutes les applications. Les zones vides sont réellement transparentes : les clics à côté passent à la fenêtre du dessous. Glissez pour déplacer (la position est mémorisée), clic droit pour le menu."),
        Fig(self::Fig::Overlay),
        //
        H("Le liseré en haut de l'écran"),
        p("Amenez les boutons contre le bord haut : ils se replient en un fin liseré coloré qui ne mange rien de l'espace de travail. Gardez la souris sur le liseré et les boutons redescendent ; ils se replient seuls une seconde après le départ de la souris, et restent sortis tant qu'une protection est ouverte. À chaque lancement, ils s'affichent trois secondes en entier pour qu'on les repère."),
        Fig(self::Fig::Dock),
        Note("Délai de survol : les boutons ne sortent que si la souris reste sur le liseré pendant ce délai (400 ms par défaut, réglable de 0 à 10 000 ms dans les Paramètres). Un passage rapide en haut de l'écran — vers un onglet, une barre de titre — ne les fait donc pas surgir. Un clic sur le liseré les sort immédiatement."),
        p("Couleur et animation : le liseré est rouge par défaut. Dans les Paramètres (rubrique « Liseré en haut de l'écran »), un clic sur la pastille « Couleur » ouvre le sélecteur de couleurs de Windows ; la « seconde couleur » sert à l'animation. Trois choix : couleur fixe, dégradé animé de gauche à droite, ou de droite à gauche — une vague douce de la seconde couleur traverse alors le liseré, environ toutes les deux secondes et demie. L'aperçu des Paramètres montre le résultat avant validation."),
        //
        H("La zone de notification et le menu"),
        p("En mode overlay, une icône PANIC apparaît près de l'horloge. Son info-bulle donne le compteur ; un double-clic ramène les boutons au centre du haut de l'écran principal ; un clic droit ouvre le même menu qu'un clic droit sur les boutons."),
        Fig(self::Fig::Tray),
        Fig(self::Fig::Menu),
        p("« Quitter » est grisé tant que la case « Protéger Quitter » est cochée : impossible de fermer l'outil d'un clic droit malheureux. Relancer PANIC.exe alors qu'il tourne déjà ramène lui aussi les boutons au centre."),
        //
        H("La taille des boutons"),
        p("Une échelle de 25 % à 250 %. 100 % est la taille normale : embase de 80 pixels de diamètre sur un écran à 100 %. Sous 100 %, des pas de 25 points pour les portables et les petits écrans : à 50 %, les trois boutons tiennent dans 130 pixels de large ; à 25 %, ce ne sont plus que trois pastilles discrètes. Au-dessus, chaque cran agrandit les boutons d'environ un quart, jusqu'aux grands écrans et à l'usage tactile. La mise à l'échelle de Windows s'applique en plus, écran par écran."),
        Fig(self::Fig::Sizes),
        Note("Aux tailles 25 et 50 %, les inscriptions des protections disparaissent et les cibles deviennent petites : réservez-les aux souris précises. En mode fenêtre, les boutons ne descendent pas sous une taille lisible."),
        //
        H("Paramètres"),
        p("La fenêtre Paramètres s'ouvre par la roue dentée, par le menu, ou par PANIC.exe --settings. Elle tient en deux colonnes ; chaque rubrique est annoncée par un bandeau bleu pâle. Chaque bouton y a sa vignette : un clic sur la vignette coche ou décoche « Afficher »."),
        Fig(self::Fig::Vignettes),
        List(&[
            "AFFICHAGE — fenêtre complète, overlay, ou direct (lancer PANIC.exe éteint le PC ; maintenez Maj au lancement pour revenir aux réglages) ; taille de 25 % à 250 % ; verrouiller la position des boutons flottants ; fenêtre toujours au premier plan.",
            "LISERÉ EN HAUT DE L'ÉCRAN — replier les boutons en liseré, délai de survol en millisecondes, couleur, seconde couleur, animation (fixe, de gauche à droite, de droite à gauche) et aperçu.",
            "BOUTONS AFFICHÉS — une vignette et une case par bouton ; au moins un reste affiché.",
            "PROTECTION ET BOUTON VERT — aucune protection, capot ou glace ; protéger aussi le bouton vert ; action du bouton vert (menu, Ctrl+Alt+Suppr, verrouiller, tâches, changer d'utilisateur, fermer la session, services Windows, mise en veille, veille prolongée).",
            "VOIX ET DÉMARRAGE — annonce vocale, voix Femme ou Homme avec bouton « Écouter » ; protéger « Quitter » ; lancer PANIC au démarrage de Windows.",
            "MISES À JOUR ET ENTRETIEN — mises à jour Windows (rien, pastille, ou guide pas à pas) ; redémarrage d'entretien conseillé après un temps réglable, en heures ou en jours (5 jours par défaut) ; présentation de la fenêtre de vérification : vue simplifiée ou vue expert.",
            "LANGUE / LANGUAGE — sous les rubriques, deux drapeaux : Français ou English. Un clic suffit, la fenêtre change aussitôt de langue ; OK l'applique à tout PANIC (boutons, menus, fenêtres, aide). Tant qu'aucun drapeau n'a été choisi, PANIC suit la langue de Windows : français si Windows est en français, anglais sinon.",
        ]),
        p("Un réglage imposé par une stratégie de groupe est grisé, et un bandeau jaune le signale."),
        //
        H("Déploiement en entreprise"),
        p("Installation : le programme d'installation propose « pour tous les utilisateurs » (C:\\Program Files\\PANIC, élévation requise) ou « pour moi uniquement » (sans élévation). En silencieux, pour une GPO de déploiement logiciel, SCCM ou Intune :"),
        Code("PANIC-setup.exe /ALLUSERS    /VERYSILENT /NORESTART\nPANIC-setup.exe /CURRENTUSER /VERYSILENT /NORESTART\nPANIC-setup.exe /ALLUSERS    /VERYSILENT /TASKS=\"autostart\""),
        p("Réglages imposés par stratégie : déposez des valeurs REG_DWORD sous l'une de ces clés, par exemple avec les préférences de stratégie de groupe (Registre). La clé machine l'emporte sur la clé utilisateur ; un réglage présent est appliqué à chaque démarrage et grisé dans les Paramètres."),
        Code("HKLM\\SOFTWARE\\Policies\\PanicButton     (machine, prioritaire)\nHKCU\\SOFTWARE\\Policies\\PanicButton     (utilisateur)\n\nUiMode        0 fenêtre, 1 overlay, 2 direct\nBtnSize5      0 = 100 %, 1 = 125 %, 2 = 160 %, 3 = 200 %, 4 = 250 %,\n              5 = 25 %, 6 = 50 %, 7 = 75 %\nShowOff       1 = bouton rouge ARRÊT affiché\nShowReboot    1 = bouton bleu REDÉMARRER affiché\nShowSas       1 = bouton vert SÉCURITÉ affiché\nGreenAction   0 menu, 1 Ctrl+Alt+Suppr, 2 verrouiller, 3 tâches,\n              4 changer d'utilisateur, 5 fermer la session, 6 services,\n              7 mise en veille, 8 veille prolongée\nSafetyCover   0 = aucune protection, 1 = protection posée\nGuardType     0 aucune, 1 capot, 2 glace\nGuardGreen    1 = protéger aussi le bouton vert\nProtectQuit   1 = « Quitter » grisé\nLockPos       1 = position verrouillée\nDockTop       1 = repli en liseré en haut de l'écran\nDockDelay     délai de survol du liseré, en ms (0 à 10000)\nTopMost       1 = fenêtre au premier plan\nVoice         1 = annonce vocale\nVoiceSex      0 femme, 1 homme\nAutoStart     1 = lancement à l'ouverture de session\nUpdatePrompt  0 rien, 1 pastille, 2 pastille et proposition\nRestartAfterHours  redémarrage d'entretien conseillé après N heures\n              (120 = 5 jours, par défaut ; 0 = désactivé ; 4 à 1440)\nStripColor    couleur du liseré, 0xRRGGBB (défaut 0xE02820, rouge)\nStripColor2   seconde couleur de l'animation (défaut 0xFFA020)\nStripAnim     0 fixe, 1 de gauche à droite, 2 de droite à gauche\nDiagView      fenêtre de vérification : 0 vue simplifiée, 1 vue expert\nLanguage      langue : 0 celle de Windows, 1 français, 2 anglais"),
        p("Ligne de commande : les mêmes réglages, pour un script d'ouverture de session. La commande écrit les réglages de l'utilisateur et rend la main sans interface ; code de retour 0, ou 2 si une clé ou une valeur est inconnue. Si PANIC est déjà ouvert, il relit aussitôt ses réglages."),
        Code("PANIC.exe --config mode=overlay dock=1 dockdelay=600 size=50% ^\n                   voice=homme protect=1 lock=1 autostart=1"),
        Code("mode        window | overlay | direct\nsize        25% | 50% | 75% | 100% | 125% | 160% | 200% | 250%\nshutdown    0 | 1     bouton rouge ARRÊT\nreboot      0 | 1     bouton bleu REDÉMARRER\nsecurity    0 | 1     bouton vert SÉCURITÉ\ngreen       menu | sas | lock | taskmgr | switch | logoff | services |\n            sleep | hibernate  (alias veille, veilleprolongee)\nguard       none | cover | glass\nguardgreen  0 | 1     protéger aussi le bouton vert\nprotect     0 | 1     « Quitter » grisé\nlock        0 | 1     position verrouillée\ndock        0 | 1     repli en liseré\ndockdelay   0 à 10000 délai de survol du liseré, en ms\ntopmost     0 | 1     fenêtre au premier plan\nsound       0 | 1     annonce vocale\nvoice       femme | homme\nautostart   0 | 1     lancement à l'ouverture de session\nupdates     off | badge | prompt   mises à jour en attente\nrestartafter 5j | 36h | 0   redémarrage d'entretien (0 = jamais)\nstripcolor  #RRGGBB | rouge | bleu | vert…   couleur du liseré\nstripcolor2 #RRGGBB | …   seconde couleur de l'animation\nstripanim   off | ltr | rtl   animation du liseré\ndiagview    simple | expert   fenêtre de vérification des mises à jour\nlang        auto | fr | en   langue de l'interface\nx, y        position de l'overlay, en pixels"),
        p("Les booléens acceptent aussi on/off, oui/non, true/false, et chaque clé a un alias français (taille, arret, redemarrer, capot, protection, verrou, ancrage, delailisere, premierplan, son, voix, demarrage, misesajour, entretien, couleurlisere, animationlisere, vueverification, langue)."),
        //
        H("Ligne de commande"),
        Code("PANIC.exe                lance selon les réglages enregistrés\nPANIC.exe --now          arrêt immédiat, sans interface ni annonce\nPANIC.exe --reboot       redémarrage immédiat (finalise les mises à jour installées)\nPANIC.exe --settings     ouvre l'interface et les paramètres\nPANIC.exe --overlay      force le mode overlay pour ce lancement\nPANIC.exe --window       force le mode fenêtre pour ce lancement\nPANIC.exe --show-config  affiche la configuration effective\nPANIC.exe --reset        efface les réglages de l'utilisateur\nPANIC.exe --log          journal dans %TEMP%\\PANIC.log\nPANIC.exe --help         ouvre cette aide"),
        p("Raccourci clavier global : clic droit sur un raccourci vers PANIC.exe, Propriétés, champ « Touche de raccourci » (par exemple Ctrl+Alt+Maj+P). Ajoutez --now ou --reboot à la cible pour déclencher sans interface."),
        //
        H("Bon à savoir"),
        List(&[
            "Les réglages de l'utilisateur sont enregistrés dans HKEY_CURRENT_USER\\Software\\PanicButton ; aucun fichier n'est créé à côté de l'exécutable.",
            "Le privilège d'arrêt appartient par défaut à tout utilisateur interactif. Si une stratégie le refuse, PANIC essaie shutdown.exe, puis affiche un message explicite.",
            "PANIC ne communique avec aucun serveur : toutes les vérifications sont locales.",
            "Gardien des boutons flottants : si Windows déplace, masque ou fait passer sous une autre fenêtre les boutons ou le liseré (écran mis en veille, débranché ou rebranché, bureau à distance, changement de résolution, autre application « toujours au premier plan »), PANIC les remet en place dans les deux secondes — sauf devant une application en plein écran (vidéo, présentation). Chaque correction est notée au journal (--log).",
            "Les quatre annonces vocales sont intégrées à l'exécutable ; tout le dessin est vectoriel, net sur écran haute définition.",
            "Au premier lancement d'un exécutable non signé, SmartScreen peut avertir : « Informations complémentaires » puis « Exécuter quand même ». Le kit ENTREPRISE installé avec PANIC explique comment le signer et l'autoriser sur le parc.",
            "En cas de souci, PANIC.exe --log écrit un journal détaillé dans %TEMP%\\PANIC.log.",
        ]),
        P(format!(
            "PC redémarré depuis : {}   ·   Exécutable : {}\n© S.BAILLEUL + AI Claude Opus 5 — PANIC {} — licence GNU GPL v3 ou ultérieure",
            uptime::format(util::uptime_secs()),
            super::reg::exe_path(),
            panic_core::VERSION
        )),
    ]
}


fn document_en() -> Vec<Block> {
    use Block::*;
    vec![
        Title("PANIC", format!("Emergency shutdown and restart · Windows 10 and 11 · no administrator rights · version {}", panic_core::VERSION)),
        Fig(self::Fig::Hero),
        //
        H("What PANIC does"),
        p("PANIC puts three big punch buttons on screen, simple and safe, to shut down, restart or secure the PC instantly — without going through the Start menu, and without waiting for a frozen application to agree to close. Safety cover and glass against accidental clicks, cancellable countdown, discreet strip folded at the top of the screen. PANIC also tracks how long the PC has gone without a real restart, guides the installation of Windows updates through to the restart that finishes them and, after 5 days without a restart, recommends a maintenance restart."),
        p("Why it matters: many people do not keep an eye on their updates and do not apply them. Security fixes then wait for weeks, and the whole system — personal or professional — stays exposed to vulnerabilities that have already been fixed. PANIC makes these updates visible and walks the user, step by step, through to the restart."),
        Fig(self::Fig::Trio),
        List(&[
            "SHUTDOWN (red, yellow base) — immediate forced power-off: all applications are closed by force.",
            "RESTART THE PC (blue, steel base) — full restart. It finishes Windows updates that are already installed and only waiting for it; it does not download or install new updates.",
            "SECURITY (green) — the equivalent of Ctrl+Alt+Del: lock the session, Task Manager, switch user, sign out — plus Windows services, sleep and hibernate.",
        ]),
        Note("Red and blue close applications by force: anything unsaved is lost. That is the very principle of an emergency button — hence the protections described below."),
        //
        H("The \"PC restarted\" counter"),
        p("With Windows fast startup, shutting the PC down and switching it on again does not really restart the system: the session is restored from a hibernation file. Installed updates stay waiting to be finished, and the PC piles up days of running time without anyone noticing. The counter shows the time elapsed since the last real startup; only a restart resets it."),
        Fig(self::Fig::Uptime),
        p("It appears under the buttons in window mode, in the tooltip of each button and on the notification-area icon. Its colours follow the maintenance-restart threshold (5 days by default): green under half the threshold, orange from half, red once it is reached. It is the same time as the \"Up time\" of Task Manager: sleep is counted."),
        //
        H("Windows updates"),
        p("When Windows has updates for the PC, PANIC guides the user in two steps, in the order they happen. In both cases the blue button carries an orange badge, the status line says which step is in progress, and a notification appears once near the clock. A click on the orange badge immediately opens the window that explains what to do, with the latest reading; PANIC queries Windows Update at the same time and refreshes it live (the window footer shows \"Checking…\"). If nothing is left to do, it closes and confirms the PC is up to date."),
        List(&[
            "STEP 1 — INSTALL. Updates are available but not installed yet (for example .NET security fixes). A restart does not install them. PANIC offers \"Open Windows Update\": the page opens and starts the search; all that is left is to click \"Download & install\" (or \"Install all\"). You can keep working meanwhile. The window numbers the updates: Windows system updates in large bold type, with their nature (cumulative, security), their size and whether they are already downloaded; then, below a double line, the drivers.",
            "STEP 2 — RESTART. The updates are installed and only waiting for a restart. As soon as the installation is over, PANIC sees it (it checks every two minutes during the hour after Windows Update was opened) and offers \"Restart now\": the blue button finishes the updates. The window lists, numbered, those installed since the last startup.",
        ]),
        Fig(self::Fig::Updates),
        p("Each prompt comes two minutes after detection, never while a protection is open. \"Remind me\" postpones it by one or four hours. Antivirus definitions, which Windows installs on its own, and previews are ignored; optional drivers are listed for information but, on their own, trigger neither badge nor reminder. While the badge is shown, PANIC checks again every two minutes: it clears itself as soon as Windows is done. An update that the Windows Update history shows as already installed is no longer counted, even if the Windows cache has not crossed it off yet."),
        List(&[
            "Windows Update Agent: official \"restart required\" flag, and list of available updates not installed (search in the local cache, without network access or WSUS server).",
            "Registry: RebootRequired (Windows Update), RebootPending (component servicing), UpdateExeVolatile; PackagesPending is shown in the diagnostic for information only, as it often stays set after the restart.",
            "Check every ten minutes, on every wake from sleep, and on demand: \"Check Windows updates\" menu. The \"Open Windows Update\" menu opens the page directly.",
        ]),
        p("The \"Windows Update status\" window (\"Check Windows updates\" menu) opens immediately with the latest reading, then updates itself once Windows Update has answered (\"Checking…\" at the top). It always starts with the verdict, large and in colour: green \"Your PC is up to date\", orange for step 1 (install) or 2 (restart), light blue for the maintenance restart, grey if Windows Update could not be queried. Two layouts, to choose in Settings (\"Updates and maintenance\" section, \"Check window\" list):"),
        List(&[
            "SIMPLE VIEW (default) — four lines with a coloured dot: updates to install, restart required, running time against the maintenance threshold, Windows version; then one sentence: \"All signals are green\", or the active signal. Designed for end users.",
            "EXPERT VIEW — three cards (updates, restart, maintenance with its gauge), then the table of technical details: Windows version, Windows Update Agent flags, titles of the updates to install, optional drivers, installations since startup, registry signals one by one; finally the settings in force. Designed for support.",
            "In both views: \"Open Windows Update\" (first as soon as something needs doing) and \"Copy diagnostic\", which puts the full text on the clipboard, ready to paste into a ticket or an email. Esc or \"Close\" closes it.",
        ]),
        p("The \"Updates\" setting lets you report nothing, show the badge only, or guide step by step (default). No administrator rights are needed."),
        //
        H("Maintenance restart"),
        p("For the PC's technical well-being, PANIC recommends a restart when the computer has been running too long without one, even with no update waiting. Microsoft recommends restarting a Windows PC at least once a week; PANIC's default threshold is 5 days."),
        List(&[
            "A restart frees the memory and \"starts Windows afresh\" — a figure of speech: your documents, files and settings are kept.",
            "It restarts the applications, services and drivers that degrade over time (memory leaks, stuck connections, devices that stop answering).",
            "It finishes installations waiting for a restart.",
        ]),
        Fig(self::Fig::Maintenance),
        p("When the threshold is reached, the blue button gets a light-blue badge with a circular arrow, the status line says so and a notification appears once. Two minutes later, the \"Maintenance restart\" window offers \"Restart now\", \"Remind me in 1 hour\" or \"in 4 hours\". The orange keyboard outline is on \"1 hour\": Enter or Esc never restart the PC by mistake. A click on the badge reopens the window at any time."),
        List(&[
            "Updates come first: while an update step is shown, maintenance waits — the step-2 restart settles it at the same time, and its window says so.",
            "Never while a protection is open. Everything clears on restart, since the counter starts again from zero.",
            "Shutting down and switching on again does not count: with fast startup, it is not a real restart.",
        ]),
        p("Setting: Settings, \"Updates and maintenance\" section > \"Recommend a restart after\", in hours (4 to 72) or days (1 to 60); box unticked, no prompting. By policy: RestartAfterHours value (in hours, 0 = off). On the command line: restartafter=5d, restartafter=36h or restartafter=0."),
        //
        H("The safety cover"),
        p("A translucent cover sits over each button. First click: it lifts and the voice announcement plays. Second click on the mushroom: the action fires."),
        Fig(self::Fig::Cover),
        Note("A double-click cannot fire the action: the second click must come at least four tenths of a second after the opening."),
        //
        H("The safety glass"),
        p("A screen-printed pane in its four-screw frame. The click makes it fly into thirteen shards from the exact point you pressed; it re-forms by itself at the end of the countdown."),
        Fig(self::Fig::Glass),
        //
        H("The countdown"),
        p("Without a second click, the protection closes again after 6 seconds — or the length of the announcement plus two seconds if longer. A red ring shows it in overlay mode, a bar in window mode."),
        Fig(self::Fig::Countdown),
        //
        H("The green button"),
        p("It carries the same protection as the other two but plays no announcement: its action is not destructive. The \"Protect the green button too\" box lets you leave it free, reachable in a single click. By default it opens the security menu:"),
        Fig(self::Fig::Green),
        p("The menu also offers \"Windows Services\", which opens the services console (services.msc): viewing the state of a service works with a standard account; starting, stopping or changing one needs administrator rights, which Windows asks for itself."),
        p("Below a second line, \"Sleep\" and \"Hibernate\". Sleep switches almost everything off and the PC wakes up in a few seconds; hibernation saves the session to disk then switches the PC off, and the session comes back intact at power-on. No administrator rights are needed. If Windows does not allow one of them on this PC, the entry is greyed out with the reason: hibernation is often disabled on managed PCs (an administrator turns it back on with powercfg /hibernate on). On modern-standby PCs, sleep goes through switching the screen off, like the power button."),
        Note("Neither sleep nor hibernation is a restart: they do not finish installed updates and the \"PC restarted\" counter keeps running. When step 2 is in progress, the menu says so. To finish the updates, use the blue button."),
        p("The \"Green button\" list in Settings can also give it a single action directly; the label on the mushroom follows the choice (LOCK, TASKS, SWITCH, SIGN OUT, SERVICES, SLEEP, HIBERNATE)."),
        p("The real Ctrl+Alt+Del — the one that switches to the secure desktop — is reserved by Windows for duly authorised programs: PANIC built with uiAccess=\"true\" in its manifest, signed (Authenticode), installed in C:\\Program Files, and the \"Disable or enable software Secure Attention Sequence\" policy enabled. If a condition is missing, PANIC says so once, then shows the security menu."),
        Code("HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System\n    SoftwareSASGeneration = 2   (applications)  or 3 (services + applications)"),
        //
        H("Full window mode"),
        p("A classic window: the buttons, their caption, the status and the counter. The gear at the top right opens Settings."),
        Fig(self::Fig::Window),
        Fig(self::Fig::Keys),
        //
        H("Overlay mode: the floating buttons"),
        p("Just the buttons, frameless, above all applications. Empty areas are truly transparent: clicks beside them go through to the window underneath. Drag to move (the position is remembered), right-click for the menu."),
        Fig(self::Fig::Overlay),
        //
        H("The strip at the top of the screen"),
        p("Bring the buttons against the top edge: they fold into a thin coloured strip that takes none of the work space. Keep the mouse on the strip and the buttons come back down; they fold away by themselves one second after the mouse leaves, and stay out while a protection is open. At every start, they show fully for three seconds so they can be spotted."),
        Fig(self::Fig::Dock),
        Note("Hover delay: the buttons only come out if the mouse stays on the strip for this delay (400 ms by default, adjustable from 0 to 10,000 ms in Settings). A quick pass at the top of the screen — towards a tab, a title bar — does not make them pop out. A click on the strip brings them out at once."),
        p("Colour and animation: the strip is red by default. In Settings (\"Strip at the top of the screen\" section), a click on the \"Colour\" swatch opens the Windows colour picker; the \"second colour\" is used by the animation. Three choices: solid colour, animated gradient left to right, or right to left — a gentle wave of the second colour then runs across the strip, about every two and a half seconds. The Settings preview shows the result before you confirm."),
        //
        H("The notification area and the menu"),
        p("In overlay mode, a PANIC icon appears near the clock. Its tooltip gives the counter; a double-click brings the buttons back to the top centre of the main screen; a right-click opens the same menu as a right-click on the buttons."),
        Fig(self::Fig::Tray),
        Fig(self::Fig::Menu),
        p("\"Exit\" is greyed out while the \"Protect Exit\" box is ticked: impossible to close the tool with an unlucky right-click. Starting PANIC.exe again while it is running also brings the buttons back to the centre."),
        //
        H("Button size"),
        p("A scale from 25 % to 250 %. 100 % is the normal size: an 80-pixel base on a 100 % screen. Below 100 %, steps of 25 points for laptops and small screens: at 50 %, the three buttons fit in 130 pixels; at 25 %, they are just three discreet dots. Above, each step enlarges the buttons by about a quarter, up to large screens and touch use. Windows scaling applies on top, screen by screen."),
        Fig(self::Fig::Sizes),
        Note("At 25 and 50 %, the protection labels disappear and the targets become small: keep them for precise mice. In window mode, the buttons do not go below a readable size."),
        //
        H("Settings"),
        p("The Settings window opens from the gear, from the menu, or with PANIC.exe --settings. It has two columns; each section is introduced by a pale-blue band. Each button has its thumbnail: a click on the thumbnail ticks or unticks \"Show\"."),
        Fig(self::Fig::Vignettes),
        List(&[
            "DISPLAY — full window, overlay, or direct (starting PANIC.exe shuts the PC down; hold Shift at startup to get back to the settings); size from 25 % to 250 %; lock the position of the floating buttons; window always on top.",
            "STRIP AT THE TOP OF THE SCREEN — fold the buttons into a strip, hover delay in milliseconds, colour, second colour, animation (solid, left to right, right to left) and preview.",
            "BUTTONS SHOWN — a thumbnail and a box per button; at least one stays visible.",
            "PROTECTION AND GREEN BUTTON — no protection, cover or glass; protect the green button too; green-button action (menu, Ctrl+Alt+Del, lock, tasks, switch user, sign out, Windows services, sleep, hibernate).",
            "VOICE AND STARTUP — voice announcement, Woman or Man voice with a \"Listen\" button (the announcements are recorded in French); protect \"Exit\"; start PANIC with Windows.",
            "UPDATES AND MAINTENANCE — Windows updates (nothing, badge, or step-by-step guide); maintenance restart recommended after an adjustable time, in hours or days (5 days by default); layout of the check window: simple view or expert view.",
            "LANGUAGE / LANGUE — below the sections, two flags: Français or English. One click is enough, the window switches language at once; OK applies it to the whole of PANIC (buttons, menus, windows, help). Until a flag is chosen, PANIC follows the Windows language: French if Windows is in French, English otherwise.",
        ]),
        p("A setting enforced by a group policy is greyed out, and a yellow band says so."),
        //
        H("Enterprise deployment"),
        p("Installation: the installer offers \"for all users\" (C:\\Program Files\\PANIC, elevation required) or \"for me only\" (no elevation). Silently, for a software-deployment GPO, SCCM or Intune:"),
        Code("PANIC-setup.exe /ALLUSERS    /VERYSILENT /NORESTART\nPANIC-setup.exe /CURRENTUSER /VERYSILENT /NORESTART\nPANIC-setup.exe /ALLUSERS    /VERYSILENT /TASKS=\"autostart\""),
        p("Settings enforced by policy: put REG_DWORD values under one of these keys, for example with Group Policy Preferences (Registry). The machine key wins over the user key; a value that is present is applied at every startup and greyed out in Settings."),
        Code("HKLM\\SOFTWARE\\Policies\\PanicButton     (machine, takes precedence)\nHKCU\\SOFTWARE\\Policies\\PanicButton     (user)\n\nUiMode        0 window, 1 overlay, 2 direct\nBtnSize5      0 = 100 %, 1 = 125 %, 2 = 160 %, 3 = 200 %, 4 = 250 %,\n              5 = 25 %, 6 = 50 %, 7 = 75 %\nShowOff       1 = red SHUTDOWN button shown\nShowReboot    1 = blue RESTART button shown\nShowSas       1 = green SECURITY button shown\nGreenAction   0 menu, 1 Ctrl+Alt+Del, 2 lock, 3 tasks,\n              4 switch user, 5 sign out, 6 services,\n              7 sleep, 8 hibernate\nSafetyCover   0 = no protection, 1 = protection fitted\nGuardType     0 none, 1 cover, 2 glass\nGuardGreen    1 = protect the green button too\nProtectQuit   1 = \"Exit\" greyed out\nLockPos       1 = position locked\nDockTop       1 = fold into a strip at the top of the screen\nDockDelay     strip hover delay, in ms (0 to 10000)\nTopMost       1 = window on top\nVoice         1 = voice announcement\nVoiceSex      0 woman, 1 man\nAutoStart     1 = start at sign-in\nUpdatePrompt  0 nothing, 1 badge, 2 badge and prompt\nRestartAfterHours  maintenance restart recommended after N hours\n              (120 = 5 days, default; 0 = off; 4 to 1440)\nStripColor    strip colour, 0xRRGGBB (default 0xE02820, red)\nStripColor2   second animation colour (default 0xFFA020)\nStripAnim     0 solid, 1 left to right, 2 right to left\nDiagView      check window: 0 simple view, 1 expert view\nLanguage      language: 0 Windows language, 1 French, 2 English"),
        p("Command line: the same settings, for a sign-in script. The command writes the user's settings and returns without any interface; exit code 0, or 2 if a key or value is unknown. If PANIC is already open, it rereads its settings at once."),
        Code("PANIC.exe --config mode=overlay dock=1 dockdelay=600 size=50% ^\n                   voice=man protect=1 lock=1 autostart=1 lang=en"),
        Code("mode        window | overlay | direct\nsize        25% | 50% | 75% | 100% | 125% | 160% | 200% | 250%\nshutdown    0 | 1     red SHUTDOWN button\nreboot      0 | 1     blue RESTART button\nsecurity    0 | 1     green SECURITY button\ngreen       menu | sas | lock | taskmgr | switch | logoff | services |\n            sleep | hibernate\nguard       none | cover | glass\nguardgreen  0 | 1     protect the green button too\nprotect     0 | 1     \"Exit\" greyed out\nlock        0 | 1     position locked\ndock        0 | 1     fold into a strip\ndockdelay   0 to 10000  strip hover delay, in ms\ntopmost     0 | 1     window on top\nsound       0 | 1     voice announcement\nvoice       woman | man\nautostart   0 | 1     start at sign-in\nupdates     off | badge | prompt   pending updates\nrestartafter 5d | 36h | 0   maintenance restart (0 = never)\nstripcolor  #RRGGBB | red | blue | green…   strip colour\nstripcolor2 #RRGGBB | …   second animation colour\nstripanim   off | ltr | rtl   strip animation\ndiagview    simple | expert   update check window\nlang        auto | fr | en   interface language\nx, y        overlay position, in pixels"),
        p("Booleans also accept on/off, yes/no, true/false, and each key has a French alias (taille, arret, redemarrer, capot, protection, verrou, ancrage, delailisere, premierplan, son, voix, demarrage, misesajour, entretien, couleurlisere, animationlisere, vueverification, langue)."),
        //
        H("Command line"),
        Code("PANIC.exe                starts according to the saved settings\nPANIC.exe --now          immediate shutdown, no interface or announcement\nPANIC.exe --reboot       immediate restart (finishes installed updates)\nPANIC.exe --settings     opens the interface and the settings\nPANIC.exe --overlay      forces overlay mode for this run\nPANIC.exe --window       forces window mode for this run\nPANIC.exe --show-config  shows the effective configuration\nPANIC.exe --reset        clears the user's settings\nPANIC.exe --log          log in %TEMP%\\PANIC.log\nPANIC.exe --help         opens this help"),
        p("Global keyboard shortcut: right-click a shortcut to PANIC.exe, Properties, \"Shortcut key\" field (for example Ctrl+Alt+Shift+P). Add --now or --reboot to the target to fire without any interface."),
        //
        H("Good to know"),
        List(&[
            "The user's settings are saved in HKEY_CURRENT_USER\\Software\\PanicButton; no file is created next to the executable.",
            "The shutdown privilege belongs by default to every interactive user. If a policy denies it, PANIC tries shutdown.exe, then shows a clear message.",
            "PANIC talks to no server: all checks are local.",
            "Floating-button guard: if Windows moves, hides or pushes the buttons or the strip under another window (screen asleep, unplugged or plugged back, remote desktop, resolution change, another \"always on top\" application), PANIC puts them back within two seconds — except in front of a full-screen application (video, presentation). Each correction is written to the log (--log).",
            "The four voice announcements (in French) are built into the executable; all drawing is vector-based, sharp on high-definition screens.",
            "The first time an unsigned executable runs, SmartScreen may warn: \"More info\" then \"Run anyway\". The ENTREPRISE kit installed with PANIC explains how to sign it and allow it across the fleet.",
            "If something goes wrong, PANIC.exe --log writes a detailed log to %TEMP%\\PANIC.log.",
        ]),
        P(format!(
            "PC restarted: {} ago   ·   Executable: {}\n© S.BAILLEUL + AI Claude Opus 5 — PANIC {} — GNU GPL v3 or later licence",
            uptime::format(util::uptime_secs()),
            super::reg::exe_path(),
            panic_core::VERSION
        )),
    ]
}

// ---------------------------------------------------------------------------
//  Etat de la fenetre
// ---------------------------------------------------------------------------

struct State {
    blocks: Vec<Block>,
    /// Position et hauteur de chaque bloc, pour la largeur `laid_w`.
    pos: Vec<(f32, f32)>,
    laid_w: i32,
    laid_s: f32,
    total: f32,
    scroll: f32,
    t0: u64,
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

/// Ouvre l'aide, ou la ramene au premier plan.
pub fn open() -> HWND {
    let existing = HELP_HWND.with(|c| c.get());
    if !existing.is_null() {
        unsafe {
            ShowWindow(existing, SW_RESTORE);
            SetForegroundWindow(existing);
        }
        return existing;
    }
    let mon = util::primary_monitor();
    let (_, work) = util::monitor_rects(mon);
    let s = util::monitor_scale(mon);
    let w = ((860.0 * s) as i32).min(work.right - work.left);
    let h = ((900.0 * s) as i32).min((work.bottom - work.top) * 92 / 100);
    ST.with(|c| {
        *c.borrow_mut() = Some(State {
            blocks: document(),
            pos: Vec::new(),
            laid_w: 0,
            laid_s: 0.0,
            total: 0.0,
            scroll: 0.0,
            t0: util::now_ms(),
        })
    });
    let cls = wide(CLASS);
    let title = wide(&tf!("PANIC {} — Aide", "PANIC {} — Help", panic_core::VERSION));
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST,
            cls.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VSCROLL,
            (work.left + work.right - w) / 2,
            (work.top + work.bottom - h) / 2,
            w,
            h,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        )
    };
    if hwnd.is_null() {
        ST.with(|c| *c.borrow_mut() = None);
        return hwnd;
    }
    HELP_HWND.with(|c| c.set(hwnd));
    unsafe {
        SetTimer(hwnd, TIMER_ANIM, 33, None);
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(hwnd);
    }
    hwnd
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

// ---------------------------------------------------------------------------
//  Mise en page
// ---------------------------------------------------------------------------

struct Metrics {
    s: f32,
    x: f32,
    w: f32,
}

fn metrics(client_w: i32, s: f32) -> Metrics {
    let margin = 28.0 * s;
    let max_w = 820.0 * s;
    let w = (client_w as f32 - 2.0 * margin).clamp(200.0, max_w);
    Metrics {
        s,
        x: (client_w as f32 - w) / 2.0,
        w,
    }
}

struct Fonts {
    title: Font,
    subtitle: Font,
    h: Font,
    body: Font,
    small: Font,
    small_bold: Font,
    mono: Font,
}

impl Fonts {
    fn new(s: f32) -> Fonts {
        Fonts {
            title: Font::new(40.0 * s, FONT_BOLD),
            subtitle: Font::new(15.0 * s, FONT_REGULAR),
            h: Font::new(21.0 * s, FONT_BOLD),
            body: Font::new(15.0 * s, FONT_REGULAR),
            small: Font::new(12.5 * s, FONT_REGULAR),
            small_bold: Font::new(12.5 * s, FONT_BOLD),
            mono: Font::mono(13.0 * s),
        }
    }
}

/// Hauteur d'un bloc, marges comprises.
fn block_height(c: &Canvas, b: &Block, m: &Metrics, f: &Fonts) -> f32 {
    let s = m.s;
    match b {
        Block::Title(_, sub) => 70.0 * s + c.measure_block(sub, &f.subtitle, m.w) + 14.0 * s,
        Block::H(t) => 34.0 * s + c.measure_block(t, &f.h, m.w) + 12.0 * s,
        Block::P(t) => c.measure_block(t, &f.body, m.w) + 12.0 * s,
        Block::List(items) => {
            items
                .iter()
                .map(|t| c.measure_block(t, &f.body, m.w - 26.0 * s) + 7.0 * s)
                .sum::<f32>()
                + 8.0 * s
        }
        Block::Code(t) => c.measure_block(t, &f.mono, m.w - 32.0 * s) + 28.0 * s + 12.0 * s,
        Block::Note(t) => c.measure_block(t, &f.body, m.w - 52.0 * s) + 26.0 * s + 12.0 * s,
        Block::Fig(fig) => fig_height(*fig, m) + 16.0 * s,
    }
}

fn fig_height(fig: Fig, m: &Metrics) -> f32 {
    match fig {
        // La miniature de la fenetre suit la largeur disponible.
        Fig::Window => {
            let (w, h) = window_mock_size();
            let k = ((m.w - 40.0 * m.s) / w).min(0.9 * m.s);
            h * k + 46.0 * m.s
        }
        _ => fig.height() * m.s,
    }
}

fn layout(st: &mut State, c: &Canvas, client_w: i32, s: f32) {
    if st.laid_w == client_w && (st.laid_s - s).abs() < 0.001 && !st.pos.is_empty() {
        return;
    }
    let m = metrics(client_w, s);
    let f = Fonts::new(s);
    let mut y = 0.0;
    st.pos.clear();
    for b in &st.blocks {
        let h = block_height(c, b, &m, &f);
        st.pos.push((y, h));
        y += h;
    }
    st.total = y + 30.0 * s;
    st.laid_w = client_w;
    st.laid_s = s;
}

// ---------------------------------------------------------------------------
//  Dessin du document
// ---------------------------------------------------------------------------

fn paint(hwnd: HWND, hdc: windows_sys::Win32::Graphics::Gdi::HDC) {
    let (cw, ch) = client(hwnd);
    let s = scale_of(hwnd);
    let Some(mut c) = Canvas::new(cw, ch, false) else {
        return;
    };
    let now = util::now_ms();
    let scroll_info = with_st(|st| {
        layout(st, &c, cw, s);
        let max = (st.total - ch as f32).max(0.0);
        st.scroll = st.scroll.clamp(0.0, max);
        c.clear(BG);
        let m = metrics(cw, s);
        let f = Fonts::new(s);
        let t = now.saturating_sub(st.t0);
        for (b, &(y, h)) in st.blocks.iter().zip(&st.pos) {
            let top = y - st.scroll;
            if top > ch as f32 || top + h < 0.0 {
                continue;
            }
            draw_block(&c, b, &m, &f, top, t);
        }
        (st.total, st.scroll)
    });
    c.flush();
    unsafe { BitBlt(hdc, 0, 0, cw, ch, c.dc, 0, 0, SRCCOPY) };
    if let Some((total, scroll)) = scroll_info {
        update_scrollbar(hwnd, total, scroll, ch);
    }
}

fn update_scrollbar(hwnd: HWND, total: f32, scroll: f32, page: i32) {
    let si = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMin: 0,
        nMax: total.ceil() as i32,
        nPage: page.max(0) as u32,
        nPos: scroll.round() as i32,
        nTrackPos: 0,
    };
    unsafe { SetScrollInfo(hwnd, SB_VERT, &si, 1) };
}

fn draw_block(c: &Canvas, b: &Block, m: &Metrics, f: &Fonts, top: f32, t: u64) {
    let s = m.s;
    let x = m.x;
    match b {
        Block::Title(title, sub) => {
            let y = top + 22.0 * s;
            // Petit bouton rouge en guise de logo.
            draw::button(
                c,
                &plain(ButtonKind::Off, x + 22.0 * s, y + 24.0 * s, 22.0 * s),
            );
            c.text(
                title,
                &f.title,
                INK,
                x + 56.0 * s,
                y - 4.0 * s,
                m.w,
                56.0 * s,
                false,
            );
            c.paragraph(sub, &f.subtitle, SOFT, x, top + 82.0 * s, m.w, false);
        }
        Block::H(text) => {
            let y = top + 26.0 * s;
            c.fill_rect(&Brush::solid(ACCENT), x, y + 3.0 * s, 5.0 * s, 24.0 * s);
            c.paragraph(text, &f.h, INK, x + 16.0 * s, y, m.w - 16.0 * s, false);
            c.fill_rect(
                &Brush::solid(argb(255, 218, 221, 226)),
                x,
                y + 36.0 * s,
                m.w,
                (1.0 * s).max(1.0),
            );
        }
        Block::P(text) => {
            c.paragraph(text, &f.body, INK, x, top, m.w, false);
        }
        Block::List(items) => {
            let mut y = top;
            for it in items.iter() {
                c.fill_circle(&Brush::solid(ACCENT), x + 8.0 * s, y + 11.0 * s, 3.2 * s);
                let h = c.paragraph(it, &f.body, INK, x + 26.0 * s, y, m.w - 26.0 * s, false);
                y += h + 7.0 * s;
            }
        }
        Block::Code(text) => {
            let h = c.measure_block(text, &f.mono, m.w - 32.0 * s) + 28.0 * s;
            let box_ = Path::new();
            box_.round_rect(x, top, m.w, h, 8.0 * s);
            c.fill_path(&Brush::solid(argb(255, 30, 33, 39)), &box_);
            c.paragraph(
                text,
                &f.mono,
                argb(255, 225, 228, 232),
                x + 16.0 * s,
                top + 14.0 * s,
                m.w - 32.0 * s,
                false,
            );
        }
        Block::Note(text) => {
            let h = c.measure_block(text, &f.body, m.w - 52.0 * s) + 26.0 * s;
            let box_ = Path::new();
            box_.round_rect(x, top, m.w, h, 8.0 * s);
            c.fill_path(&Brush::solid(argb(255, 255, 244, 214)), &box_);
            c.draw_path(
                &Pen::new(argb(255, 240, 192, 64), (1.2 * s).max(1.0)),
                &box_,
            );
            // Pictogramme « attention ».
            let (ix, iy) = (x + 20.0 * s, top + 22.0 * s);
            c.fill_polygon(
                &Brush::solid(argb(255, 230, 160, 20)),
                &[
                    (ix, iy - 9.0 * s),
                    (ix + 10.0 * s, iy + 8.0 * s),
                    (ix - 10.0 * s, iy + 8.0 * s),
                ],
            );
            c.text(
                "!",
                &f.small_bold,
                argb(255, 255, 255, 255),
                ix - 6.0 * s,
                iy - 5.0 * s,
                12.0 * s,
                14.0 * s,
                true,
            );
            c.paragraph(
                text,
                &f.body,
                argb(255, 90, 66, 10),
                x + 40.0 * s,
                top + 13.0 * s,
                m.w - 52.0 * s,
                false,
            );
        }
        Block::Fig(fig) => {
            let h = fig_height(*fig, m);
            let panel = Path::new();
            panel.round_rect(x, top, m.w, h, 12.0 * s);
            c.fill_path(
                &Brush::linear(x, top, m.w, h, PANEL_TOP, PANEL_BOTTOM, true),
                &panel,
            );
            draw_fig(c, *fig, x, top, m.w, h, s, f, t);
        }
    }
}

// ---------------------------------------------------------------------------
//  Illustrations
// ---------------------------------------------------------------------------

/// Un bouton au repos, sans protection.
fn plain(kind: ButtonKind, cx: f32, cy: f32, r: f32) -> ButtonView {
    ButtonView {
        kind,
        cx,
        cy,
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
        badge: draw::Badge::None,
    }
}

fn guarded(kind: ButtonKind, cx: f32, cy: f32, r: f32, guard: Guard) -> ButtonView {
    ButtonView {
        guard,
        protected: true,
        ring: true,
        ..plain(kind, cx, cy, r)
    }
}

/// Legende centree sous une illustration.
fn caption(c: &Canvas, f: &Fonts, text: &str, cx: f32, y: f32, w: f32, bold: bool, color: u32) {
    let font = if bold { &f.small_bold } else { &f.small };
    c.paragraph(text, font, color, cx - w / 2.0, y, w, true);
}

/// Pastille numerotee.
fn step(c: &Canvas, f: &Fonts, n: u32, cx: f32, cy: f32, s: f32) {
    c.fill_circle(&Brush::solid(draw::RED_ALERT), cx, cy, 10.0 * s);
    c.text(
        &n.to_string(),
        &f.small_bold,
        argb(255, 255, 255, 255),
        cx - 10.0 * s,
        cy - 10.0 * s,
        20.0 * s,
        20.0 * s,
        true,
    );
}

/// Fleche horizontale entre deux etapes.
fn arrow(c: &Canvas, x1: f32, x2: f32, y: f32, s: f32) {
    let pen = Pen::round(fade(ON_DARK_SOFT, 0.8), 2.5 * s);
    c.line(&pen, x1, y, x2 - 8.0 * s, y);
    c.fill_polygon(
        &Brush::solid(fade(ON_DARK_SOFT, 0.8)),
        &[
            (x2, y),
            (x2 - 10.0 * s, y - 6.0 * s),
            (x2 - 10.0 * s, y + 6.0 * s),
        ],
    );
}

/// Pointeur de souris.
fn cursor(c: &Canvas, x: f32, y: f32, s: f32) {
    let k = 1.1 * s;
    let pts = [
        (x, y),
        (x, y + 17.0 * k),
        (x + 4.5 * k, y + 13.0 * k),
        (x + 7.5 * k, y + 20.0 * k),
        (x + 10.0 * k, y + 19.0 * k),
        (x + 7.0 * k, y + 12.0 * k),
        (x + 12.5 * k, y + 12.0 * k),
    ];
    c.fill_polygon(&Brush::solid(argb(255, 255, 255, 255)), &pts);
    let p = Path::new();
    p.polygon(&pts);
    c.draw_path(&Pen::new(argb(255, 0, 0, 0), 1.0 * s), &p);
}

/// Bulle d'info-bulle.
fn bubble(c: &Canvas, f: &Fonts, lines: &[&str], x: f32, y: f32, s: f32) -> (f32, f32) {
    let w = lines
        .iter()
        .map(|l| c.measure(l, &f.small))
        .fold(0.0, f32::max)
        + 16.0 * s;
    let lh = 17.0 * s;
    let h = lh * lines.len() as f32 + 10.0 * s;
    let p = Path::new();
    p.round_rect(x, y, w, h, 4.0 * s);
    c.fill_path(&Brush::solid(argb(255, 250, 250, 250)), &p);
    c.draw_path(&Pen::new(argb(255, 120, 120, 120), 1.0 * s), &p);
    for (i, l) in lines.iter().enumerate() {
        c.text(
            l,
            &f.small,
            argb(255, 30, 30, 30),
            x + 8.0 * s,
            y + 5.0 * s + lh * i as f32,
            w,
            lh,
            false,
        );
    }
    (w, h)
}

/// Menu contextuel dessine.
fn menu(
    c: &Canvas,
    f: &Fonts,
    items: &[(&str, bool, bool)],
    x: f32,
    y: f32,
    w: f32,
    s: f32,
) -> f32 {
    let lh = 26.0 * s;
    let seps = items.iter().filter(|i| i.0.is_empty()).count() as f32;
    let h = lh * (items.len() as f32 - seps) + 9.0 * s * seps + 8.0 * s;
    c.fill_rect(
        &Brush::solid(argb(90, 0, 0, 0)),
        x + 4.0 * s,
        y + 4.0 * s,
        w,
        h,
    );
    c.fill_rect(&Brush::solid(argb(255, 249, 249, 249)), x, y, w, h);
    c.fill_rect(&Brush::solid(argb(255, 200, 200, 200)), x, y, w, 1.0 * s);
    let mut yy = y + 4.0 * s;
    for (text, checked, grey) in items {
        if text.is_empty() {
            c.fill_rect(
                &Brush::solid(argb(255, 215, 215, 215)),
                x + 8.0 * s,
                yy + 4.0 * s,
                w - 16.0 * s,
                1.0 * s,
            );
            yy += 9.0 * s;
            continue;
        }
        let col = if *grey {
            argb(255, 160, 160, 160)
        } else {
            argb(255, 25, 25, 25)
        };
        if *checked {
            let pen = Pen::round(col, 1.8 * s);
            let (kx, ky) = (x + 10.0 * s, yy + lh / 2.0);
            c.line(&pen, kx, ky, kx + 4.0 * s, ky + 4.0 * s);
            c.line(
                &pen,
                kx + 4.0 * s,
                ky + 4.0 * s,
                kx + 11.0 * s,
                ky - 5.0 * s,
            );
        }
        c.text(
            text,
            &f.small,
            col,
            x + 30.0 * s,
            yy,
            w - 36.0 * s,
            lh,
            false,
        );
        yy += lh;
    }
    h
}

/// Fond d'ecran factice, avec deux fenetres d'application.
fn desktop(c: &Canvas, x: f32, y: f32, w: f32, h: f32, s: f32, windows: bool) {
    c.fill_rect(
        &Brush::linear(
            x,
            y,
            w,
            h,
            argb(255, 40, 110, 170),
            argb(255, 20, 50, 95),
            true,
        ),
        x,
        y,
        w,
        h,
    );
    if windows {
        for (fx, fy, fw, fh) in [(0.06, 0.22, 0.46, 0.62), (0.42, 0.36, 0.5, 0.56)] {
            let (wx, wy, ww, wh) = (x + w * fx, y + h * fy, w * fw, h * fh);
            c.fill_rect(&Brush::solid(argb(255, 248, 249, 251)), wx, wy, ww, wh);
            c.fill_rect(
                &Brush::solid(argb(255, 222, 226, 232)),
                wx,
                wy,
                ww,
                18.0 * s,
            );
            for k in 0..4 {
                let ly = wy + 30.0 * s + k as f32 * 14.0 * s;
                if ly + 6.0 * s < wy + wh {
                    c.fill_rect(
                        &Brush::solid(argb(255, 210, 214, 220)),
                        wx + 12.0 * s,
                        ly,
                        ww * (0.7 - 0.12 * (k % 2) as f32),
                        6.0 * s,
                    );
                }
            }
        }
    }
}

fn window_mock_size() -> (f32, f32) {
    // Meme mise en page que la vraie fenetre, taille 100 %, a 96 ppp.
    let r = BtnSize::P100.plate_radius() * 1.4;
    let col_w = (2.3 * r).max(270.0);
    let w = 3.0 * col_w + 32.0;
    let titles_y = 9.0 + 70.0;
    let cy = titles_y + 24.0 + 1.1 * r;
    let caption_y = cy + 1.12 * r + 16.0;
    let h = caption_y + 60.0 + 56.0 + 34.0 + 9.0;
    (w, h)
}

#[allow(clippy::too_many_arguments)]
/// Exporte chaque illustration en BMP (documentation PDF) : meme dessin que
/// dans l'aide, a l'echelle `s`, sur le fond du document.
pub fn export_figures(dir: &std::path::Path, s: f32) -> usize {
    let figs = [
        ("hero", Fig::Hero),
        ("trio", Fig::Trio),
        ("uptime", Fig::Uptime),
        ("cover", Fig::Cover),
        ("glass", Fig::Glass),
        ("countdown", Fig::Countdown),
        ("green", Fig::Green),
        ("window", Fig::Window),
        ("overlay", Fig::Overlay),
        ("dock", Fig::Dock),
        ("tray", Fig::Tray),
        ("menu", Fig::Menu),
        ("sizes", Fig::Sizes),
        ("keys", Fig::Keys),
        ("vignettes", Fig::Vignettes),
        ("updates", Fig::Updates),
        ("maintenance", Fig::Maintenance),
    ];
    let _ = std::fs::create_dir_all(dir);
    let cw = (820.0 * s) as i32;
    let m = Metrics {
        s,
        x: 0.0,
        w: cw as f32,
    };
    let f = Fonts::new(s);
    let mut n = 0;
    for (name, fig) in figs {
        let h = fig_height(fig, &m);
        let Some(mut c) = Canvas::new(cw, h.ceil() as i32, false) else {
            continue;
        };
        c.clear(BG);
        let panel = Path::new();
        panel.round_rect(0.0, 0.0, m.w, h, 12.0 * s);
        c.fill_path(
            &Brush::linear(0.0, 0.0, m.w, h, PANEL_TOP, PANEL_BOTTOM, true),
            &panel,
        );
        // Animations figees a un instant parlant.
        draw_fig(&c, fig, 0.0, 0.0, m.w, h, s, &f, 2600);
        c.flush();
        if c.save_bmp(&dir.join(format!("fig-{name}.bmp"))) {
            n += 1;
        }
    }
    n
}

fn draw_fig(c: &Canvas, fig: Fig, x: f32, y: f32, w: f32, h: f32, s: f32, f: &Fonts, t: u64) {
    let cx = x + w / 2.0;
    match fig {
        Fig::Hero => {
            // Animation en boucle : le capot rouge se leve, le decompte
            // tourne, puis le capot se rabat.
            let period = 6000.0;
            let tt = (t as f32) % period;
            let (open, remaining) = if tt < 900.0 {
                (0.0, 0.0)
            } else if tt < 1200.0 {
                ((tt - 900.0) / 300.0, 1.0)
            } else if tt < 5300.0 {
                (1.0, 1.0 - (tt - 1200.0) / 4100.0)
            } else if tt < 5650.0 {
                (1.0 - (tt - 5300.0) / 350.0, 0.0)
            } else {
                (0.0, 0.0)
            };
            let r = 46.0 * s;
            let gap = 2.5 * r;
            let cy = y + 82.0 * s;
            for (i, kind) in [ButtonKind::Off, ButtonKind::Reboot, ButtonKind::Sas]
                .iter()
                .enumerate()
            {
                let bx = cx + (i as f32 - 1.0) * gap;
                let mut v = guarded(*kind, bx, cy, r, Guard::Cover);
                if i == 0 && open > 0.0 {
                    v.open = open;
                    v.remaining = remaining;
                    v.phase = if remaining > 0.0 {
                        Phase::Open
                    } else {
                        Phase::Closing
                    };
                }
                draw::button(c, &v);
            }
            if (900.0..1300.0).contains(&tt) {
                cursor(c, cx - gap + r * 0.2, cy + r * 0.1, s);
            }
            let msg = if tt < 900.0 {
                tr("Verrouillé : un capot protège chaque bouton.", "Locked: a cover protects each button.")
            } else if tt < 5300.0 {
                tr("1er clic : le capot se lève et l'annonce est jouée — 2e clic sur le champignon : l'action part.", "1st click: the cover lifts and the announcement plays — 2nd click on the mushroom: the action fires.")
            } else {
                tr("Sans second clic, la protection se remet en place toute seule.", "Without a second click, the protection closes again by itself.")
            };
            caption(
                c,
                f,
                msg,
                cx,
                y + h - 42.0 * s,
                w - 40.0 * s,
                false,
                ON_DARK,
            );
        }
        Fig::Trio => {
            let r = 44.0 * s;
            let col = (w / 3.0).min(250.0 * s);
            let items = [
                (ButtonKind::Off, tr("ARRÊT", "SHUTDOWN"), tr("Extinction forcée immédiate", "Immediate forced power-off")),
                (
                    ButtonKind::Reboot,
                    tr("REDÉMARRER LE PC", "RESTART THE PC"),
                    tr("Cycle complet du système", "Full system cycle"),
                ),
                (ButtonKind::Sas, tr("SÉCURITÉ", "SECURITY"), tr("Verrouiller, tâches, session…", "Lock, tasks, session…")),
            ];
            for (i, (kind, t1, t2)) in items.iter().enumerate() {
                let bx = cx + (i as f32 - 1.0) * col;
                draw::button(c, &plain(*kind, bx, y + 22.0 * s + r, r));
                caption(
                    c,
                    f,
                    t1,
                    bx,
                    y + 34.0 * s + 2.0 * r,
                    col - 10.0 * s,
                    true,
                    ON_DARK,
                );
                caption(
                    c,
                    f,
                    t2,
                    bx,
                    y + 54.0 * s + 2.0 * r,
                    col - 10.0 * s,
                    false,
                    ON_DARK_SOFT,
                );
            }
        }
        Fig::Uptime => {
            let items = [
                (tr("1 jour 5 h 12", "1 day 5 h 12"), tr("moins de la moitié du seuil", "under half the threshold"), Level::Fresh),
                (tr("3 jours 4 h 00", "3 days 4 h 00"), tr("à partir de la moitié", "from half the threshold"), Level::Aging),
                (tr("9 jours 2 h 40", "9 days 2 h 40"), tr("seuil atteint : redémarrez", "threshold reached: restart"), Level::Stale),
            ];
            let col = w / 3.0;
            caption(
                c,
                f,
                tr("PC redémarré depuis :", "PC restarted:"),
                cx,
                y + 12.0 * s,
                w - 40.0 * s,
                false,
                ON_DARK_SOFT,
            );
            for (i, (val, legend, lvl)) in items.iter().enumerate() {
                let bx = x + col * (i as f32 + 0.5);
                let col_c = draw::level_color(*lvl);
                let pw = (c.measure(val, &f.small_bold) + 30.0 * s).min(col - 12.0 * s);
                let pill = Path::new();
                pill.round_rect(bx - pw / 2.0, y + 36.0 * s, pw, 30.0 * s, 15.0 * s);
                c.fill_path(&Brush::solid(fade(col_c, 0.2)), &pill);
                c.draw_path(&Pen::new(col_c, 1.5 * s), &pill);
                c.text(
                    val,
                    &f.small_bold,
                    col_c,
                    bx - pw / 2.0,
                    y + 36.0 * s,
                    pw,
                    30.0 * s,
                    true,
                );
                caption(
                    c,
                    f,
                    legend,
                    bx,
                    y + 74.0 * s,
                    col - 10.0 * s,
                    false,
                    ON_DARK_SOFT,
                );
            }
        }
        Fig::Cover | Fig::Glass => {
            let glass = fig == Fig::Glass;
            let kind = if glass {
                ButtonKind::Reboot
            } else {
                ButtonKind::Off
            };
            let guard = if glass { Guard::Glass } else { Guard::Cover };
            let r = 46.0 * s;
            let col = (w / 3.0).min(240.0 * s);
            let cy = y + 30.0 * s + r;
            let texts: [(&str, &str); 3] = if glass {
                [
                    (tr("Verrouillé", "Locked"), tr("La glace « BRISER LA GLACE »", "The \"BREAK THE GLASS\" pane")),
                    (
                        tr("1er clic : la glace éclate", "1st click: the glass shatters"),
                        tr("13 éclats depuis le point d'impact", "13 shards from the point of impact"),
                    ),
                    (tr("Armé", "Armed"), tr("2e clic sur le champignon : l'action part", "2nd click on the mushroom: the action fires")),
                ]
            } else {
                [
                    (tr("Verrouillé", "Locked"), tr("Le capot recouvre le bouton", "The cover hides the button")),
                    (tr("1er clic : le capot se lève", "1st click: the cover lifts"), tr("Annonce vocale, décompte", "Voice announcement, countdown")),
                    (tr("2e clic : l'action part", "2nd click: the action fires"), tr("« ARRÊT EN COURS… »", "\"SHUTTING DOWN…\"")),
                ]
            };
            for i in 0..3 {
                let bx = cx + (i as f32 - 1.0) * col;
                let mut v = guarded(kind, bx, cy, r, guard);
                match i {
                    1 => {
                        v.phase = Phase::Open;
                        v.open = 1.0;
                        v.remaining = 0.8;
                        v.since_armed = Some(if glass { 160 } else { 1000 });
                        v.hit = (0.36, 0.38);
                    }
                    2 => {
                        v.phase = if glass { Phase::Open } else { Phase::Firing };
                        v.open = 1.0;
                        v.remaining = 0.55;
                        v.since_armed = Some(5000);
                        v.ring = glass;
                    }
                    _ => {}
                }
                draw::button(c, &v);
                if i == 1 {
                    cursor(c, bx - r * 0.25, cy - r * 0.22, s);
                }
                if i == 2 && !glass {
                    cursor(c, bx + r * 0.05, cy + r * 0.05, s);
                }
                step(c, f, i as u32 + 1, bx - r - 6.0 * s, y + 22.0 * s, s);
                caption(
                    c,
                    f,
                    texts[i].0,
                    bx,
                    cy + r + 16.0 * s,
                    col - 8.0 * s,
                    true,
                    ON_DARK,
                );
                caption(
                    c,
                    f,
                    texts[i].1,
                    bx,
                    cy + r + 36.0 * s,
                    col - 8.0 * s,
                    false,
                    ON_DARK_SOFT,
                );
                if i < 2 {
                    arrow(c, bx + r + 12.0 * s, bx + col - r - 12.0 * s, cy, s);
                }
            }
        }
        Fig::Countdown => {
            let r = 44.0 * s;
            let cy = y + 30.0 * s + r;
            // Overlay : anneau.
            let bx1 = cx - w / 4.0;
            let mut v = guarded(ButtonKind::Off, bx1, cy, r, Guard::Cover);
            let k = 1.0 - ((t as f32 / 4000.0) % 1.0);
            v.phase = Phase::Open;
            v.open = 1.0;
            v.remaining = k;
            draw::button(c, &v);
            caption(
                c,
                f,
                tr("Overlay : l'anneau rouge se vide", "Overlay: the red ring empties"),
                bx1,
                cy + r + 16.0 * s,
                w / 2.0 - 20.0 * s,
                true,
                ON_DARK,
            );
            // Fenetre : barre sous le bouton.
            let bx2 = cx + w / 4.0;
            let mut v2 = guarded(ButtonKind::Reboot, bx2, cy, r, Guard::Cover);
            v2.phase = Phase::Open;
            v2.open = 1.0;
            v2.ring = false;
            draw::button(c, &v2);
            let bw = 2.0 * r;
            let by = cy + r * 1.12;
            c.fill_rect(
                &Brush::solid(argb(255, 60, 66, 78)),
                bx2 - r,
                by,
                bw,
                6.0 * s,
            );
            c.fill_rect(&Brush::solid(draw::RED_ALERT), bx2 - r, by, bw * k, 6.0 * s);
            caption(
                c,
                f,
                tr("Fenêtre : la barre raccourcit", "Window: the bar shrinks"),
                bx2,
                cy + r + 16.0 * s,
                w / 2.0 - 20.0 * s,
                true,
                ON_DARK,
            );
            caption(
                c,
                f,
                tr("6 secondes, ou durée de l'annonce + 2 secondes", "6 seconds, or announcement length + 2 seconds"),
                cx,
                y + h - 30.0 * s,
                w - 40.0 * s,
                false,
                ON_DARK_SOFT,
            );
        }
        Fig::Green => {
            let r = 50.0 * s;
            let bx = x + w * 0.28;
            let cy = y + h / 2.0 - 8.0 * s;
            let mut v = plain(ButtonKind::Sas, bx, cy, r);
            v.phase = Phase::Firing;
            draw::button(c, &v);
            caption(
                c,
                f,
                tr("Bouton vert", "Green button"),
                bx,
                cy + r + 14.0 * s,
                200.0 * s,
                true,
                ON_DARK,
            );
            let mx = x + w * 0.5;
            arrow(c, bx + r + 14.0 * s, mx - 12.0 * s, cy, s);
            menu(
                c,
                f,
                &[
                    (tr("Verrouiller la session", "Lock the session"), false, false),
                    (tr("Gestionnaire des tâches", "Task Manager"), false, false),
                    (tr("Changer d'utilisateur", "Switch user"), false, false),
                    (tr("Fermer la session", "Sign out"), false, false),
                    ("", false, false),
                    (tr("Services Windows", "Windows Services"), false, false),
                    ("", false, false),
                    (tr("Mettre en veille", "Sleep"), false, false),
                    (tr("Mise en veille prolongée", "Hibernate"), false, false),
                ],
                mx,
                cy - 117.0 * s,
                (w * 0.42).min(250.0 * s),
                s,
            );
        }
        Fig::Window => {
            let (mw, mh) = window_mock_size();
            let k = ((w - 40.0 * s) / mw).min(0.9 * s);
            let ox = cx - mw * k / 2.0;
            let oy = y + 16.0 * s;
            // Barre de titre factice.
            c.fill_rect(
                &Brush::solid(argb(255, 240, 240, 240)),
                ox,
                oy,
                mw * k,
                22.0 * s,
            );
            c.text(
                tr("PANIC — Arrêt / Redémarrage d'urgence", "PANIC — Emergency shutdown / restart"),
                &f.small,
                argb(255, 30, 30, 30),
                ox + 8.0 * s,
                oy,
                mw * k,
                22.0 * s,
                false,
            );
            let xpen = Pen::new(argb(255, 60, 60, 60), 1.2 * s);
            let (qx, qy) = (ox + mw * k - 16.0 * s, oy + 11.0 * s);
            c.line(
                &xpen,
                qx - 4.0 * s,
                qy - 4.0 * s,
                qx + 4.0 * s,
                qy + 4.0 * s,
            );
            c.line(
                &xpen,
                qx - 4.0 * s,
                qy + 4.0 * s,
                qx + 4.0 * s,
                qy - 4.0 * s,
            );
            let body_y = oy + 22.0 * s;
            c.set_origin(ox, body_y, k);
            let r = BtnSize::P100.plate_radius() * 1.4;
            let col_w = (2.3 * r).max(270.0);
            let cyy = 79.0 + 24.0 + 1.1 * r;
            let views: Vec<ButtonView> = [ButtonKind::Off, ButtonKind::Reboot, ButtonKind::Sas]
                .iter()
                .enumerate()
                .map(|(i, kind)| {
                    let mut v =
                        guarded(*kind, 16.0 + col_w * (i as f32 + 0.5), cyy, r, Guard::Cover);
                    v.ring = false;
                    v
                })
                .collect();
            draw::window(
                c,
                &WindowView {
                    width: mw,
                    height: mh,
                    scale: 1.0,
                    buttons: &views,
                    titles_y: 79.0,
                    caption_y: cyy + 1.12 * r + 16.0,
                    col_w,
                    status: tr("VERROUILLÉ  —  cliquez sur un capot", "LOCKED  —  click a cover"),
                    status_color: argb(255, 120, 210, 140),
                    uptime: tr("PC redémarré depuis : 5 h 12", "PC restarted: 5 h 12 ago"),
                    uptime_color: draw::level_color(Level::Fresh),
                    footer: tr("Quitter protégé (voir Paramètres)   ·   roue dentée : paramètres", "Exit protected (see Settings)   ·   gear: settings"),
                    gear: (mw - 30.0, 37.0, 12.0),
                    gear_hot: true,
                },
            );
            c.set_origin(0.0, 0.0, 1.0);
            // Repere sur la roue dentee.
            let gx = ox + (mw - 30.0) * k;
            let gy = body_y + 37.0 * k;
            c.draw_circle(
                &Pen::new(argb(255, 255, 200, 40), 2.5 * s),
                gx,
                gy,
                20.0 * k.max(0.6),
            );
            caption(
                c,
                f,
                tr("Paramètres", "Settings"),
                gx - 40.0 * s,
                gy + 22.0 * k.max(0.6),
                110.0 * s,
                true,
                argb(255, 255, 200, 40),
            );
        }
        Fig::Keys => {
            let keys: [(&[&str], &str); 3] = [
                (&["<", ">", "Tab"], tr("choisir le bouton (flèches ou Tab)", "choose the button (arrows or Tab)")),
                (&[tr("Espace", "Space"), tr("Entrée", "Enter")], tr("ouvrir, puis déclencher", "open, then fire")),
                (&[tr("Échap", "Esc")], tr("quitter (si non protégé)", "exit (if not protected)")),
            ];
            let col = w / 3.0;
            for (i, (caps, what)) in keys.iter().enumerate() {
                let bx = x + col * (i as f32 + 0.5);
                let widths: Vec<f32> = caps
                    .iter()
                    .map(|k| c.measure(k, &f.small_bold) + 22.0 * s)
                    .collect();
                let total: f32 = widths.iter().sum::<f32>() + 8.0 * s * (caps.len() as f32 - 1.0);
                let mut kx = bx - total / 2.0;
                for (k, kw) in caps.iter().zip(&widths) {
                    let p = Path::new();
                    p.round_rect(kx, y + 26.0 * s, *kw, 32.0 * s, 6.0 * s);
                    c.fill_path(
                        &Brush::linear(
                            kx,
                            y + 26.0 * s,
                            *kw,
                            32.0 * s,
                            argb(255, 250, 250, 252),
                            argb(255, 205, 208, 214),
                            true,
                        ),
                        &p,
                    );
                    c.draw_path(&Pen::new(argb(255, 120, 124, 132), 1.0 * s), &p);
                    if *k == "<" || *k == ">" {
                        // Fleches dessinees : independantes de la police.
                        let (ax, ay) = (kx + kw / 2.0, y + 42.0 * s);
                        let d = if *k == "<" { -1.0 } else { 1.0 };
                        let ink = argb(255, 30, 32, 38);
                        c.line(
                            &Pen::round(ink, 2.0 * s),
                            ax - 6.0 * s * d,
                            ay,
                            ax + 5.0 * s * d,
                            ay,
                        );
                        c.fill_polygon(
                            &Brush::solid(ink),
                            &[
                                (ax + 7.0 * s * d, ay),
                                (ax + 1.0 * s * d, ay - 5.0 * s),
                                (ax + 1.0 * s * d, ay + 5.0 * s),
                            ],
                        );
                    } else {
                        c.text(
                            k,
                            &f.small_bold,
                            argb(255, 30, 32, 38),
                            kx,
                            y + 26.0 * s,
                            *kw,
                            30.0 * s,
                            true,
                        );
                    }
                    kx += kw + 8.0 * s;
                }
                caption(c, f, what, bx, y + 70.0 * s, col - 10.0 * s, false, ON_DARK);
            }
        }
        Fig::Overlay => {
            let (dx, dy, dw, dh) = (x + 16.0 * s, y + 16.0 * s, w - 32.0 * s, h - 56.0 * s);
            c.clip_rect(dx, dy, dw, dh);
            desktop(c, dx, dy, dw, dh, s, true);
            let r = 30.0 * s;
            let by = dy + 50.0 * s;
            let bx0 = dx + dw * 0.62;
            for (i, kind) in [ButtonKind::Off, ButtonKind::Reboot, ButtonKind::Sas]
                .iter()
                .enumerate()
            {
                draw::button(
                    c,
                    &guarded(*kind, bx0 + i as f32 * 2.2 * r, by, r, Guard::Cover),
                );
            }
            cursor(c, bx0 + 2.2 * r + r * 0.2, by + r * 0.2, s);
            bubble(
                c,
                f,
                &[
                    tr("REDÉMARRER LE PC — cycle complet", "RESTART THE PC — full cycle"),
                    tr("PC redémarré depuis : 5 h 12", "PC restarted: 5 h 12 ago"),
                    tr("Glissez pour déplacer, clic droit pour le menu.", "Drag to move, right-click for the menu."),
                ],
                bx0 - 30.0 * s,
                by + r + 28.0 * s,
                s,
            );
            c.reset_clip();
            caption(c, f, tr("Les boutons flottent au-dessus des applications ; le reste de l'écran reste cliquable.", "The buttons float above the applications; the rest of the screen stays clickable."), cx, dy + dh + 10.0 * s, dw - 20.0 * s, true, ON_DARK);
        }
        Fig::Dock => {
            let half = (w - 48.0 * s) / 2.0;
            let sh = h - 60.0 * s;
            for i in 0..2 {
                let sx = x + 16.0 * s + i as f32 * (half + 16.0 * s);
                let sy = y + 16.0 * s;
                c.clip_rect(sx, sy, half, sh);
                desktop(c, sx, sy, half, sh, s, true);
                let r = 22.0 * s;
                let ow = 3.0 * 2.2 * r;
                let ox = sx + half / 2.0 - ow / 2.0;
                if i == 0 {
                    c.set_origin(ox, sy, 1.0);
                    draw::strip(c, ow, 6.0 * s, s, &draw::StripStyle::default());
                    c.set_origin(0.0, 0.0, 1.0);
                } else {
                    for (j, kind) in [ButtonKind::Off, ButtonKind::Reboot, ButtonKind::Sas]
                        .iter()
                        .enumerate()
                    {
                        draw::button(
                            c,
                            &guarded(
                                *kind,
                                ox + 1.1 * r + j as f32 * 2.2 * r,
                                sy + 1.1 * r,
                                r,
                                Guard::Cover,
                            ),
                        );
                    }
                    cursor(c, ox + ow * 0.55, sy + 1.2 * r, s);
                }
                c.reset_clip();
                let t1 = if i == 0 {
                    tr("Replié : un liseré de 6 pixels", "Folded: a 6-pixel strip")
                } else {
                    tr("Survolé : les boutons redescendent", "Hovered: the buttons come back down")
                };
                caption(
                    c,
                    f,
                    t1,
                    sx + half / 2.0,
                    sy + sh + 10.0 * s,
                    half,
                    true,
                    ON_DARK,
                );
            }
        }
        Fig::Tray => {
            let bar_h = 40.0 * s;
            let by = y + h - 24.0 * s - bar_h;
            let (bx, bw) = (x + 16.0 * s, w - 32.0 * s);
            c.fill_rect(&Brush::solid(argb(255, 32, 34, 40)), bx, by, bw, bar_h);
            // Quelques icones factices.
            for k in 0..5 {
                c.fill_rect(
                    &Brush::solid(argb(255, 80 + 20 * k as u8, 90, 110)),
                    bx + 14.0 * s + k as f32 * 34.0 * s,
                    by + 10.0 * s,
                    20.0 * s,
                    20.0 * s,
                );
            }
            let clock_x = bx + bw - 90.0 * s;
            c.text(
                "14:32",
                &f.small,
                ON_DARK,
                clock_x,
                by + 2.0 * s,
                84.0 * s,
                bar_h / 2.0,
                true,
            );
            c.text(
                "25/10/2026",
                &f.small,
                ON_DARK_SOFT,
                clock_x,
                by + bar_h / 2.0 - 2.0 * s,
                84.0 * s,
                bar_h / 2.0,
                true,
            );
            let ix = clock_x - 30.0 * s;
            let iy = by + bar_h / 2.0;
            c.fill_rect(
                &Brush::solid(argb(60, 255, 255, 255)),
                ix - 14.0 * s,
                by + 4.0 * s,
                28.0 * s,
                bar_h - 8.0 * s,
            );
            draw::button(c, &plain(ButtonKind::Off, ix, iy, 9.0 * s));
            cursor(c, ix + 2.0 * s, iy + 2.0 * s, s);
            let (tw, _) = bubble(
                c,
                f,
                &[tr("PANIC — PC redémarré depuis : 5 h 12", "PANIC — PC restarted: 5 h 12 ago")],
                0.0,
                -1000.0,
                s,
            );
            bubble(
                c,
                f,
                &[tr("PANIC — PC redémarré depuis : 5 h 12", "PANIC — PC restarted: 5 h 12 ago")],
                (ix - tw + 20.0 * s).max(bx),
                by - 40.0 * s,
                s,
            );
            caption(
                c,
                f,
                tr("Double-clic : boutons au centre · clic droit : menu", "Double-click: buttons to the centre · right-click: menu"),
                bx + bw * 0.3,
                y + 16.0 * s,
                bw * 0.6,
                true,
                ON_DARK,
            );
        }
        Fig::Menu => {
            let r = 30.0 * s;
            let bx0 = x + w * 0.2;
            let cy = y + 40.0 * s + r;
            for (i, kind) in [ButtonKind::Off, ButtonKind::Reboot, ButtonKind::Sas]
                .iter()
                .enumerate()
            {
                draw::button(
                    c,
                    &guarded(*kind, bx0 + (i as f32 - 1.0) * 2.2 * r, cy, r, Guard::Cover),
                );
            }
            cursor(c, bx0 + 4.0 * s, cy + 4.0 * s, s);
            caption(
                c,
                f,
                tr("Clic droit sur les boutons", "Right-click on the buttons"),
                bx0,
                cy + r + 16.0 * s,
                220.0 * s,
                true,
                ON_DARK,
            );
            menu(
                c,
                f,
                &[
                    (tr("Paramètres…", "Settings…"), false, false),
                    (tr("Verrouiller la position", "Lock position"), true, false),
                    (tr("Replacer les boutons au centre", "Move the buttons back to the centre"), false, false),
                    (tr("Basculer en mode fenêtre", "Switch to window mode"), false, false),
                    (tr("Aide…", "Help…"), false, false),
                    ("", false, false),
                    (tr("Quitter  (protégé — voir Paramètres)", "Exit  (protected — see Settings)"), false, true),
                ],
                bx0 + 2.0 * r + 30.0 * s,
                y + 20.0 * s,
                (w * 0.5).min(320.0 * s),
                s,
            );
        }
        Fig::Vignettes => {
            let r = 32.0 * s;
            let col = (w - 40.0 * s) / 3.0;
            let names = [
                tr("Afficher  ARRÊT", "Show  SHUTDOWN"),
                tr("Afficher  REDÉMARRER", "Show  RESTART"),
                tr("Afficher  SÉCURITÉ", "Show  SECURITY"),
            ];
            let kinds = [ButtonKind::Off, ButtonKind::Reboot, ButtonKind::Sas];
            let shown = [true, true, false];
            // Fond clair, comme la vraie fenetre.
            let (px, py, pw, ph) = (x + 16.0 * s, y + 16.0 * s, w - 32.0 * s, 120.0 * s);
            c.fill_rect(&Brush::solid(argb(255, 240, 240, 240)), px, py, pw, ph);
            for i in 0..3 {
                let bx = x + 20.0 * s + col * (i as f32 + 0.5);
                let cy = py + 12.0 * s + r;
                draw::button(c, &plain(kinds[i], bx, cy, r));
                if !shown[i] {
                    c.fill_rect(
                        &Brush::solid(argb(185, 240, 240, 240)),
                        bx - r - 4.0 * s,
                        cy - r - 4.0 * s,
                        2.0 * r + 8.0 * s,
                        2.0 * r + 8.0 * s,
                    );
                }
                let tw = c.measure(names[i], &f.small) + 22.0 * s;
                let (kx, ky) = (bx - tw / 2.0, cy + r + 14.0 * s);
                c.fill_rect(
                    &Brush::solid(argb(255, 255, 255, 255)),
                    kx,
                    ky,
                    13.0 * s,
                    13.0 * s,
                );
                let border = Pen::new(argb(255, 110, 110, 110), 1.0 * s);
                let bp = Path::new();
                bp.round_rect(kx, ky, 13.0 * s, 13.0 * s, 1.5 * s);
                c.draw_path(&border, &bp);
                if shown[i] {
                    let pen = Pen::round(argb(255, 20, 20, 20), 1.8 * s);
                    c.line(&pen, kx + 3.0 * s, ky + 7.0 * s, kx + 5.5 * s, ky + 9.5 * s);
                    c.line(
                        &pen,
                        kx + 5.5 * s,
                        ky + 9.5 * s,
                        kx + 10.0 * s,
                        ky + 3.5 * s,
                    );
                }
                c.text(
                    names[i],
                    &f.small,
                    argb(255, 20, 20, 20),
                    kx + 19.0 * s,
                    ky - 3.0 * s,
                    tw,
                    18.0 * s,
                    false,
                );
            }
            // Bandeau GPO.
            let gy = py + ph + 12.0 * s;
            c.fill_rect(
                &Brush::solid(argb(255, 255, 236, 160)),
                px,
                gy,
                pw,
                26.0 * s,
            );
            c.text(
                tr("Certains réglages sont imposés par la stratégie de l'entreprise (GPO).", "Some settings are enforced by your organisation's policy (GPO)."),
                &f.small_bold,
                argb(255, 90, 60, 0),
                px,
                gy,
                pw,
                26.0 * s,
                true,
            );
        }
        Fig::Updates => {
            // Le bouton bleu avec sa pastille, et la boite de proposition.
            let r = 52.0 * s;
            let bx = x + w * 0.2;
            let cy = y + 28.0 * s + r;
            let mut v = plain(ButtonKind::Reboot, bx, cy, r);
            v.badge = draw::Badge::Update;
            draw::button(c, &v);
            caption(
                c,
                f,
                tr("Pastille sur le bouton bleu", "Badge on the blue button"),
                bx,
                cy + r + 14.0 * s,
                200.0 * s,
                true,
                ON_DARK,
            );
            caption(
                c,
                f,
                tr("ÉTAPE 1/2  ·  ÉTAPE 2/2", "STEP 1/2  ·  STEP 2/2"),
                bx,
                cy + r + 34.0 * s,
                220.0 * s,
                false,
                argb(255, 255, 170, 40),
            );
            // La fenetre de proposition, en miniature.
            let (dx, dy) = (x + w * 0.4, y + 14.0 * s);
            let (dw, dh) = (w * 0.6 - 18.0 * s, h - 28.0 * s);
            let white = argb(255, 255, 255, 255);
            let blue = argb(255, 27, 78, 155);
            let grey = argb(255, 138, 146, 158);
            let orange = argb(255, 255, 154, 26);
            let ink = argb(255, 20, 20, 20);
            c.fill_rect(
                &Brush::solid(argb(90, 0, 0, 0)),
                dx + 4.0 * s,
                dy + 4.0 * s,
                dw,
                dh,
            );
            c.fill_rect(&Brush::solid(white), dx, dy, dw, dh);
            {
                let bh = 4.0 * s;
                c.fill_rect(&Brush::solid(argb(255, 245, 196, 0)), dx, dy, dw, bh);
                c.clip_rect(dx, dy, dw, bh);
                let black = Brush::solid(argb(255, 25, 25, 25));
                let mut hx = dx - bh;
                while hx < dx + dw + bh {
                    c.fill_polygon(
                        &black,
                        &[
                            (hx, dy + bh),
                            (hx + 6.0 * s, dy + bh),
                            (hx + 6.0 * s + bh, dy),
                            (hx + bh, dy),
                        ],
                    );
                    hx += 12.0 * s;
                }
                c.reset_clip();
            }
            let hh = 40.0 * s;
            c.fill_rect(
                &Brush::linear(dx, dy + 4.0 * s, dw, hh, PANEL_TOP, PANEL_BOTTOM, true),
                dx,
                dy + 4.0 * s,
                dw,
                hh,
            );
            let mut v = plain(
                ButtonKind::Reboot,
                dx + 22.0 * s,
                dy + 4.0 * s + hh / 2.0,
                12.0 * s,
            );
            v.badge = draw::Badge::Update;
            draw::button(c, &v);
            c.text(
                tr("ÉTAPE 1 SUR 2", "STEP 1 OF 2"),
                &f.small_bold,
                argb(255, 255, 176, 40),
                dx + 44.0 * s,
                dy + 7.0 * s,
                dw,
                16.0 * s,
                false,
            );
            c.text(
                tr("Des mises à jour sont à installer", "Updates are waiting to be installed"),
                &f.small_bold,
                white,
                dx + 44.0 * s,
                dy + 23.0 * s,
                dw,
                18.0 * s,
                false,
            );
            let mut ly = dy + 4.0 * s + hh + 8.0 * s;
            let row = |c: &Canvas, n: &str, t: &str, y: f32, col: u32, bold: bool| {
                c.fill_circle(&Brush::solid(col), dx + 18.0 * s, y + 8.0 * s, 8.0 * s);
                c.text(
                    n,
                    &f.small_bold,
                    white,
                    dx + 10.0 * s,
                    y,
                    16.0 * s,
                    16.0 * s,
                    true,
                );
                c.text(
                    t,
                    if bold { &f.small_bold } else { &f.small },
                    if bold { ink } else { argb(255, 70, 70, 70) },
                    dx + 32.0 * s,
                    y,
                    dw - 40.0 * s,
                    16.0 * s,
                    false,
                );
            };
            row(
                c,
                "1",
                tr("Mise à jour cumulative pour Windows", "Cumulative Update for Windows"),
                ly,
                orange,
                true,
            );
            ly += 21.0 * s;
            row(c, "2", tr("Sécurité pour Microsoft .NET", "Security for Microsoft .NET"), ly, orange, true);
            ly += 23.0 * s;
            let pen = Pen::new(grey, s.max(1.0));
            c.line(&pen, dx + 10.0 * s, ly, dx + dw - 10.0 * s, ly);
            c.line(
                &pen,
                dx + 10.0 * s,
                ly + 3.0 * s,
                dx + dw - 10.0 * s,
                ly + 3.0 * s,
            );
            ly += 8.0 * s;
            row(c, "3", tr("Pilote (facultatif)", "Driver (optional)"), ly, grey, false);
            ly += 24.0 * s;
            let p = Path::new();
            p.round_rect(dx + 10.0 * s, ly, dw - 20.0 * s, 24.0 * s, 4.0 * s);
            c.fill_path(&Brush::solid(blue), &p);
            c.text(
                tr("Ouvrir Windows Update", "Open Windows Update"),
                &f.small_bold,
                white,
                dx + 10.0 * s,
                ly,
                dw - 20.0 * s,
                24.0 * s,
                true,
            );
            ly += 29.0 * s;
            let bw = (dw - 25.0 * s) / 2.0;
            for (i, t) in [tr("Dans 1 heure", "In 1 hour"), tr("Dans 4 heures", "In 4 hours")].iter().enumerate() {
                let bx = dx + 10.0 * s + i as f32 * (bw + 5.0 * s);
                let p = Path::new();
                p.round_rect(bx, ly, bw, 20.0 * s, 4.0 * s);
                c.draw_path(&Pen::new(argb(255, 185, 192, 202), s), &p);
                c.text(t, &f.small, blue, bx, ly, bw, 20.0 * s, true);
            }
        }
        Fig::Maintenance => {
            // Le bouton bleu a pastille d'entretien, et la fenetre en miniature.
            let r = 52.0 * s;
            let bx = x + w * 0.2;
            let cy = y + 28.0 * s + r;
            let mut v = plain(ButtonKind::Reboot, bx, cy, r);
            v.badge = draw::Badge::Maintenance;
            draw::button(c, &v);
            caption(
                c,
                f,
                tr("Pastille d'entretien", "Maintenance badge"),
                bx,
                cy + r + 14.0 * s,
                200.0 * s,
                true,
                ON_DARK,
            );
            caption(
                c,
                f,
                tr("seuil atteint (5 jours par défaut)", "threshold reached (5 days by default)"),
                bx,
                cy + r + 34.0 * s,
                240.0 * s,
                false,
                argb(255, 127, 196, 255),
            );
            let (dx, dy) = (x + w * 0.4, y + 14.0 * s);
            let (dw, dh) = (w * 0.6 - 18.0 * s, h - 28.0 * s);
            let white = argb(255, 255, 255, 255);
            let blue = argb(255, 27, 78, 155);
            let num = argb(255, 47, 127, 209);
            let ink = argb(255, 20, 20, 20);
            c.fill_rect(
                &Brush::solid(argb(90, 0, 0, 0)),
                dx + 4.0 * s,
                dy + 4.0 * s,
                dw,
                dh,
            );
            c.fill_rect(&Brush::solid(white), dx, dy, dw, dh);
            let hh = 40.0 * s;
            c.fill_rect(
                &Brush::linear(dx, dy, dw, hh, PANEL_TOP, PANEL_BOTTOM, true),
                dx,
                dy,
                dw,
                hh,
            );
            let mut v = plain(ButtonKind::Reboot, dx + 22.0 * s, dy + hh / 2.0, 12.0 * s);
            v.badge = draw::Badge::Maintenance;
            draw::button(c, &v);
            c.text(
                tr("ENTRETIEN DU PC", "PC MAINTENANCE"),
                &f.small_bold,
                argb(255, 127, 196, 255),
                dx + 44.0 * s,
                dy + 3.0 * s,
                dw,
                16.0 * s,
                false,
            );
            c.text(
                tr("Un redémarrage est conseillé", "A restart is recommended"),
                &f.small_bold,
                white,
                dx + 44.0 * s,
                dy + 19.0 * s,
                dw,
                18.0 * s,
                false,
            );
            let mut ly = dy + hh + 8.0 * s;
            let p = Path::new();
            p.round_rect(dx + 10.0 * s, ly, dw - 20.0 * s, 24.0 * s, 4.0 * s);
            c.fill_path(&Brush::solid(argb(255, 255, 244, 242)), &p);
            c.text(
                tr("PC allumé depuis", "PC running for"),
                &f.small,
                argb(255, 60, 60, 60),
                dx + 18.0 * s,
                ly,
                dw,
                24.0 * s,
                false,
            );
            let t = tr("9 jours 4 h", "9 days 4 h");
            let tw = c.measure(t, &f.small_bold);
            c.text(
                t,
                &f.small_bold,
                argb(255, 198, 40, 40),
                dx + dw - 18.0 * s - tw,
                ly,
                tw + 6.0 * s,
                24.0 * s,
                false,
            );
            ly += 30.0 * s;
            for (n, t) in [
                ("1", tr("« relance Windows à neuf »", "\"starts Windows afresh\"")),
                ("2", tr("applications et pilotes relancés", "applications and drivers restarted")),
                ("3", tr("installations terminées", "installations finished")),
            ] {
                c.fill_circle(&Brush::solid(num), dx + 18.0 * s, ly + 8.0 * s, 8.0 * s);
                c.text(
                    n,
                    &f.small_bold,
                    white,
                    dx + 10.0 * s,
                    ly,
                    16.0 * s,
                    16.0 * s,
                    true,
                );
                c.text(
                    t,
                    &f.small_bold,
                    ink,
                    dx + 32.0 * s,
                    ly,
                    dw - 40.0 * s,
                    16.0 * s,
                    false,
                );
                ly += 20.0 * s;
            }
            ly += 6.0 * s;
            let p = Path::new();
            p.round_rect(dx + 10.0 * s, ly, dw - 20.0 * s, 24.0 * s, 4.0 * s);
            c.fill_path(&Brush::solid(blue), &p);
            c.text(
                tr("Redémarrer maintenant", "Restart now"),
                &f.small_bold,
                white,
                dx + 10.0 * s,
                ly,
                dw - 20.0 * s,
                24.0 * s,
                true,
            );
            ly += 29.0 * s;
            let bw = (dw - 25.0 * s) / 2.0;
            for (i, t) in [tr("Dans 1 heure", "In 1 hour"), tr("Dans 4 heures", "In 4 hours")].iter().enumerate() {
                let bx = dx + 10.0 * s + i as f32 * (bw + 5.0 * s);
                let p = Path::new();
                p.round_rect(bx, ly, bw, 20.0 * s, 4.0 * s);
                c.draw_path(
                    &Pen::new(
                        if i == 0 {
                            argb(255, 255, 154, 26)
                        } else {
                            argb(255, 185, 192, 202)
                        },
                        if i == 0 { 2.0 * s } else { s },
                    ),
                    &p,
                );
                c.text(t, &f.small, blue, bx, ly, bw, 20.0 * s, true);
            }
        }
        Fig::Sizes => {
            // Les huit tailles, de 25 a 250 %, en proportions exactes. Chaque
            // creneau garde une largeur minimale pour que les petites
            // tailles aient leur legende lisible.
            let gap = 10.0 * s;
            let min_slot = 46.0 * s;
            let slot = |r: f32| (2.0 * r).max(min_slot);
            let natural: f32 = BtnSize::ASCENDING
                .iter()
                .map(|b| slot(b.plate_radius() * s))
                .sum::<f32>()
                + gap * 7.0;
            let k = ((w - 30.0 * s) / natural).min(1.0);
            let base = y + h - 62.0 * s;
            let mut bx = cx - natural * k / 2.0;
            for b in BtnSize::ASCENDING {
                let r = b.plate_radius() * s * k;
                let sw = slot(b.plate_radius() * s) * k;
                let mid = bx + sw / 2.0;
                draw::button(c, &plain(ButtonKind::Off, mid, base - r, r));
                caption(
                    c,
                    f,
                    &format!("{} %", b.percent()),
                    mid,
                    base + 10.0 * s,
                    sw + gap,
                    true,
                    ON_DARK,
                );
                let note = match b {
                    BtnSize::P50 => tr("portable", "laptop"),
                    BtnSize::P100 => tr("normale", "normal"),
                    _ => "",
                };
                if !note.is_empty() {
                    caption(
                        c,
                        f,
                        note,
                        mid,
                        base + 28.0 * s,
                        sw + gap + 30.0 * s,
                        false,
                        ON_DARK_SOFT,
                    );
                }
                bx += sw + gap * k;
            }
            caption(
                c,
                f,
                tr("De 25 à 250 % : petits écrans à gauche, grands écrans à droite", "From 25 to 250 %: small screens on the left, large screens on the right"),
                cx,
                y + 14.0 * s,
                w - 40.0 * s,
                false,
                ON_DARK_SOFT,
            );
        }
    }
}

// ---------------------------------------------------------------------------
//  Procedure de fenetre
// ---------------------------------------------------------------------------

fn scroll_by(hwnd: HWND, dy: f32) {
    let (_, ch) = client(hwnd);
    let changed = with_st(|st| {
        let max = (st.total - ch as f32).max(0.0);
        let old = st.scroll;
        st.scroll = (st.scroll + dy).clamp(0.0, max);
        (st.scroll - old).abs() > 0.1
    });
    if changed == Some(true) {
        unsafe { InvalidateRect(hwnd, null(), 0) };
    }
}

fn scroll_to(hwnd: HWND, pos: f32) {
    let cur = with_st(|st| st.scroll).unwrap_or(0.0);
    scroll_by(hwnd, pos - cur);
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
        WM_SIZE => {
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        WM_TIMER => {
            // Seules les illustrations animees se redessinent, et seulement
            // quand elles sont a l'ecran.
            let (_, ch) = client(hwnd);
            let visible = with_st(|st| {
                st.blocks.iter().zip(&st.pos).any(|(b, &(y, h))| {
                    matches!(b, Block::Fig(Fig::Hero) | Block::Fig(Fig::Countdown))
                        && y - st.scroll < ch as f32
                        && y + h - st.scroll > 0.0
                })
            });
            if visible == Some(true) && IsIconic(hwnd) == 0 {
                InvalidateRect(hwnd, null(), 0);
            }
            return 0;
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) & 0xFFFF) as u16 as i16 as f32;
            scroll_by(hwnd, -delta / 120.0 * 80.0 * scale_of(hwnd));
            return 0;
        }
        WM_VSCROLL => {
            let (_, ch) = client(hwnd);
            let s = scale_of(hwnd);
            match (wp & 0xFFFF) as i32 {
                x if x == SB_LINEUP => scroll_by(hwnd, -40.0 * s),
                x if x == SB_LINEDOWN => scroll_by(hwnd, 40.0 * s),
                x if x == SB_PAGEUP => scroll_by(hwnd, -(ch as f32) * 0.9),
                x if x == SB_PAGEDOWN => scroll_by(hwnd, ch as f32 * 0.9),
                x if x == SB_TOP => scroll_to(hwnd, 0.0),
                x if x == SB_BOTTOM => scroll_to(hwnd, f32::MAX / 4.0),
                x if x == SB_THUMBTRACK || x == SB_THUMBPOSITION => {
                    let mut si: SCROLLINFO = std::mem::zeroed();
                    si.cbSize = std::mem::size_of::<SCROLLINFO>() as u32;
                    si.fMask = SIF_TRACKPOS;
                    GetScrollInfo(hwnd, SB_VERT, &mut si);
                    scroll_to(hwnd, si.nTrackPos as f32);
                }
                _ => {}
            }
            return 0;
        }
        WM_KEYDOWN => {
            let (_, ch) = client(hwnd);
            let s = scale_of(hwnd);
            match wp as u16 {
                VK_ESCAPE => {
                    DestroyWindow(hwnd);
                }
                VK_UP => scroll_by(hwnd, -40.0 * s),
                VK_DOWN => scroll_by(hwnd, 40.0 * s),
                VK_PRIOR => scroll_by(hwnd, -(ch as f32) * 0.9),
                VK_NEXT | VK_SPACE => scroll_by(hwnd, ch as f32 * 0.9),
                VK_HOME => scroll_to(hwnd, 0.0),
                VK_END => scroll_to(hwnd, f32::MAX / 4.0),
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
            DestroyWindow(hwnd);
            return 0;
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_ANIM);
            HELP_HWND.with(|c| c.set(null_mut()));
            ST.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    *g = None;
                }
            });
            // Aide ouverte seule (PANIC.exe --help) : sa fermeture termine.
            if app::with_app(|a| a.main_hwnd().is_null()).unwrap_or(true) {
                PostQuitMessage(0);
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}
