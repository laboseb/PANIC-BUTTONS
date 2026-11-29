# PANIC — version Rust

(c) S. BAILLEUL + AI Claude Opus 5 — version 1.6.0, 29 novembre 2026

**1.6.0** : fenêtre « État de Windows Update » (`src/win/diagwin.rs`) en deux présentations, `diagview` / valeur `DiagView` (`config::DiagView`) : vue simplifiée (verdict, lignes à pastille) et vue expert (cartes, tableau des signaux, réglages) ; ouverture immédiate puis actualisation en direct (`Fx::DiagOpen`, `Fx::DiagRefresh`) ; « Copier le diagnostic » (presse-papiers `CF_UNICODETEXT`) ; version de Windows en clair (`reg::windows_label`).

**1.5.5** : bouton vert « Services Windows » (`GreenAction::Services`, indice 6, `actions::services`) ; liseré coloré et animé (`stripcolor`, `stripcolor2`, `stripanim` ; `draw::StripStyle`, `draw::strip_color_at` : vague de la seconde couleur, 2,4 s par passage, minuterie à 40 ms seulement quand le liseré replié est animé) ; Paramètres en deux colonnes à rubriques sur bandeau bleu pâle, sélecteur `ChooseColorW`, aperçu animé ; fiabilité : icône chargée avec `LR_SHARED` (fuite d'objets GDI corrigée), relevé des ressources du processus au journal (`GetGuiResources`, `GetProcessHandleCount`), passe clippy sur la cible Windows ; version dans les titres des fenêtres et en tête de l'aide.

**1.5.1** : gardien de l'overlay (`App::watchdog`, toutes les 2 s) — position (`GetWindowRect` comparée à la position voulue), visibilité, attribut `WS_EX_TOPMOST`, recouvrement par une autre fenêtre « au premier plan » (`WindowFromPoint` sur un pixel opaque ; pas de reprise devant une application plein écran, `SHQueryUserNotificationState`) ; vérification immédiate après `WM_DISPLAYCHANGE`, sortie de veille et `WM_SETTINGCHANGE`/`SPI_SETWORKAREA` ; corrections notées au journal.

**1.5.0** : redémarrage d'entretien (`restartafter`, valeur `RestartAfterHours`, 120 h par défaut ; logique dans `uptime.rs` : `maintenance_due`, `level_for` ; rappels par un second `updates::Reminder`), pastille `draw::Badge::Maintenance`, fenêtre `updwin::Kind::Maintenance` ; ouverture instantanée de la fenêtre au clic sur la pastille et actualisation en direct (`Fx::PromptRefresh`, `updwin::replace`) ; page Windows Update choisie selon le build (`reg::windows_build`) ; `--export-figures` (outil de documentation, non documenté) ; essai : `PANIC_SIMULER_ALLUMAGE=<heures>`.

**1.4.0** : fenêtre de proposition dessinée en GDI+ (`src/win/updwin.rs`, modale) — mises à jour numérotées, système en gras (nature, état, taille, d'après l'Agent : `Type`, `BrowseOnly`, `MsrcSeverity`, catégories, `MaxDownloadSize`), pilotes sous un double trait (facultatifs listés sans alerter), installées depuis le démarrage à l'étape 2 (historique) ; repli sur la boîte standard si la fenêtre ne peut pas s'ouvrir. Logique testée dans `updates.rs` (`Item`, `arrange`, `required`, `size_label`).

**1.3.3** : la pastille ne reste plus collée — relevé toutes les 2 minutes tant qu'elle est affichée, rapprochement avec l'historique de Windows Update (identifiant ou numéro KB installé avec succès : écartée), relevé bloqué ignoré au-delà de 10 minutes, `PackagesPending` seulement indicatif ; un clic sur la pastille relance un relevé avant de proposer (ou de confirmer « à jour »).

**1.3.2** : mises à jour guidées en deux étapes (`updates::Stage` : `Install` puis `Restart`) — pastille et proposition pour chacune, clic sur la pastille pour rouvrir la proposition, ouverture de `ms-settings:windowsupdate-action` puis relevés toutes les 2 minutes pendant une heure ; définitions antivirus et mises à jour facultatives (`BrowseOnly`) ignorées ; mentions sous le logo de l'assistant d'installation.

**1.3.1** : distinction honnête entre « redémarrage requis » (mises à jour installées, finalisées par le bouton bleu : pastille et proposition) et « mises à jour disponibles » (non installées, qu'un redémarrage n'installe pas : simple signalement, notification qui ouvre `ms-settings:windowsupdate`, menu « Ouvrir Windows Update »). Textes de l'aide et des info-bulles corrigés en conséquence.

**1.3.0** : délai de survol du liseré (`dockdelay`, valeur `DockDelay`, 400 ms par défaut) ; détection des mises à jour par l'Agent Windows Update (COM, `src/win/wua.rs`) en plus du registre ; redémarrage par `InitiateShutdownW` avec `SHUTDOWN_INSTALL_UPDATES` ; menu « Vérifier les mises à jour Windows » (diagnostic) ; aide réécrite.

**1.2.0** : mises à jour Windows en attente (détection, pastille, proposition de redémarrage avec rappels ; réglage `updates`, valeur `UpdatePrompt`), tailles 25 %, 50 % et 75 % (indices de registre 5, 6, 7, à la suite des existants).

**1.1.0** : échelle de tailles réelle (100 %, 125 %, 160 %, 200 %, 250 % ; même registre `BtnSize5` 0–4, anciens noms acceptés), aide illustrée, logo dans l'assistant d'installation.

La spécification appliquée est dans [SPECIFICATION.md](SPECIFICATION.md),
relevée sur le `PANIC.exe` C++ validé (`panic.cpp` n'existant plus).

## État : complet

| Module | Contenu |
|---|---|
| `src/config.rs` | `Config`, énumérations, table unique `SETTINGS`, noms de registre et de stratégie exacts, `--show-config` |
| `src/cli.rs` | les actions, `--config clé=valeur` sous ses 4 formes, préfixes `--`/`-`/`/`, code de sortie 2 |
| `src/policy.rs` | superposition HKCU puis HKLM, verrous qui grisent l'interface |
| `src/geom.rs` | géométrie proportionnelle, rangée de boutons, protection par bouton |
| `src/arm.rs` | machine à états des protections : armement, décompte, re-armement, anti double-clic |
| `src/uptime.rs` | compteur « PC redémarré depuis », seuils de couleur |
| `src/updates.rs` | mises à jour en attente : quand signaler, quand proposer, reports |
| `src/win/reg.rs` | registre : réglages, stratégies, `Run`, `SoftwareSASGeneration` |
| `src/win/actions.rs` | `ExitWindowsEx` + `SeShutdownPrivilege`, repli `shutdown.exe`, verrouillage, gestionnaire des tâches, changement d'utilisateur, fermeture de session, `SendSAS` |
| `src/win/sound.rs` | annonces vocales jouées depuis les ressources (RCDATA 201–204) |
| `src/win/gdip.rs` | enveloppe sûre de GDI+ (objets libérés automatiquement) |
| `src/win/draw.rs` | dessin : bouton, capot, glace et ses 13 éclats, anneau, liseré, fenêtre complète |
| `src/win/app.rs` | état, fenêtre complète, overlay transparent, ancrage en haut d'écran, zone de notification, menus, info-bulles, DPI par écran |
| `src/win/settings.rs` | fenêtre Paramètres, vignettes, verrous GPO grisés |
| `src/win/diagwin.rs` | fenêtre « État de Windows Update » : verdict, vue simplifiée ou expert, copie du diagnostic |
| `src/win/updwin.rs` | fenêtre « Mises à jour Windows » : étape 1 ou 2, liste numérotée (système en gras, pilotes sous un double trait), boutons, clavier |
| `src/win/wua.rs` | Agent Windows Update (COM, fil d'exécution séparé) : redémarrage requis, mises à jour disponibles non installées |
| `src/win/help.rs` | aide illustrée : document dessiné en GDI+, illustrations tracées par `draw.rs` (boutons, capot, glace, décompte, menus, overlay, liseré, zone de notification, échelle des tailles), animation d'ouverture, défilement molette et clavier |
| `src/win/mod.rs` | démarrage : ligne de commande, mode direct, instance unique, boucle de messages |

**98 tests** couvrent le cœur (`cargo test`), dont les scénarios qui avaient
fait planter la version C++ sur le troisième bouton.

## Vérifications faites avant livraison

* `cargo test` : 98 tests passés.
* `cargo clippy` et `cargo fmt --check` sur le cœur : propres.
* Compilation complète pour `x86_64-pc-windows-gnu` (MinGW) : **aucune erreur,
  aucun avertissement**. Vérification de types complète pour
  `x86_64-pc-windows-msvc` (la chaîne Visual Studio) : aucune erreur.
* Exécution sous Wine avec écran virtuel et clics simulés : fenêtre complète,
  overlay, repli en liseré et réouverture au survol, déplacement et
  mémorisation de la position, capot et glace (ouverture, éclats, décompte),
  menu du bouton vert, menu contextuel, Paramètres (application et
  reconstruction de l'interface), Aide, `--config`, `--show-config`, code de
  sortie 2, instance unique (`--settings` réveille l'instance ouverte).
* Programme d'installation compilé avec Inno Setup 6.7.3, installé et
  désinstallé en silencieux.

Ce qui ne peut pas se vérifier hors d'un vrai Windows : l'arrêt et le
redémarrage eux-mêmes, le son, et le rendu exact des polices (Wine n'a pas
Segoe UI).

## Trois décisions d'architecture

**1. Un cœur sans Windows.** Toute la logique — valeurs par défaut, priorité
des GPO, verrous, armement, décompte — vit dans `panic_core` et se teste par
`cargo test` sur n'importe quelle machine.

**2. Le rang d'un bouton n'est plus son indice.** C'est la correction de fond
du `0xC0000005` de la version C++ (`g_b[1 - i]` donnait `g_b[-1]` sur le
troisième bouton). Un créneau porte sa nature et son rang séparément, dans un
`Vec` : aucun calcul d'indice ne peut en sortir.

**3. Aucune réentrance non maîtrisée.** L'état vit dans un `RefCell`. Les
appels Win32 qui rappellent la procédure de fenêtre (menus, boîtes de message,
`SetWindowPos`, `UpdateLayeredWindow`, création et destruction de fenêtres)
sont exécutés **après** relâchement de l'emprunt, sous forme d'« effets ». Un
message qui arriverait malgré tout pendant un emprunt part à `DefWindowProcW`
au lieu de planter.

## Compiler

Depuis Windows avec Visual Studio (charge de travail « Développement Desktop
en C++ ») et Rust ≥ 1.85 :

```
cargo test
cargo build --release
```

Le binaire est `target\release\PANIC.exe`, lié en statique (aucun
redistribuable Visual C++ à déployer). Le script `CONSTRUIRE.cmd` à la racine
de l'archive enchaîne tests, compilation et programme d'installation.

Depuis Linux : `croiser-depuis-linux.sh`.

## Le vrai Ctrl+Alt+Suppr

`SendSAS` exige que le processus ait l'attribut **UIAccess**, donc un
manifeste `uiAccess="true"`, un exécutable signé et installé sous Program
Files, plus la stratégie `SoftwareSASGeneration`. PANIC le vérifie avant
d'appeler `SendSAS` et retombe sinon sur le menu de sécurité. Pour l'activer :
passer `uiAccess="true"` dans `res/app.manifest`, recompiler, signer
(`Signer-PANIC.cmd`), installer en mode « tous les utilisateurs ». Attention :
un exécutable `uiAccess="true"` non signé ou hors Program Files **refuse de
démarrer** ; c'est pourquoi la valeur livrée est `false`.


## Essai de la détection des mises à jour

La variable d'environnement `PANIC_SIMULER_MAJ=1` simule l'étape 2 (redémarrage requis), `PANIC_SIMULER_MAJ=installer` l'étape 1, `PANIC_SIMULER_MAJ=pilotes` des pilotes facultatifs seuls (aucune alerte attendue) ; `PANIC_SIMULER_ALLUMAGE=130` ajoute 130 heures au temps de fonctionnement (redémarrage d'entretien).

```
set PANIC_SIMULER_MAJ=1
PANIC.exe --log
```
