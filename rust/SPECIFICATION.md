# PANIC — spécification relevée sur le binaire

`panic.cpp` a disparu avec le conteneur de la session précédente, et l'archive
`PANIC_2.zip` contient le binaire, pas les sources. Ce document est la
spécification reconstituée à partir de `PANIC.exe` lui-même — condensat
SHA-256 `830a7f054d7877b9a44c38657b4e9e7b278aa5d2ebbce36cd7dfbf0d31c5b5bd`,
celui de la version que vous avez validée.

Rien ici n'est deviné : tout vient de la table de chaînes UTF-16 du binaire, de
son aide intégrée, de son format `--show-config` et de ses ressources PE. C'est
cette spécification que le code Rust applique, et les 63 tests la vérifient.

## Ressources récupérées

| Ressource | Type / id | État |
|---|---|---|
| Icône | `ICON 101`, groupe de 9 images | `res/panic.ico` — 16, 20, 24, 32, 40, 48, 64, 128, 256 px, 32 bits |
| Manifeste | `RT_MANIFEST 1` | `res/app.manifest` — `asInvoker`, `uiAccess="false"`, Common-Controls 6.0 |
| Annonce rouge, voix femme | `RCDATA 201` | `res/snd/voix-rouge-femme.wav` — 4636 ms |
| Annonce rouge, voix homme | `RCDATA 202` | `res/snd/voix-rouge-homme.wav` — 4321 ms |
| Annonce bleu, voix femme | `RCDATA 203` | `res/snd/voix-bleu-femme.wav` — 6188 ms |
| Annonce bleu, voix homme | `RCDATA 204` | `res/snd/voix-bleu-homme.wav` — 5089 ms |
| Version | `VERSIONINFO 1` | réécrite dans `panic.rc`, chaîne par chaîne |

Les quatre WAV sont du PCM 22050 Hz, mono, 16 bits. Leurs durées redonnent
exactement la table `VOICE_MS` de la version C++ (`{{4635, 4320}, {6188, 5089}}`,
au millième d'arrondi près), ce qui confirme la correspondance
`201 + 2 × nature + voix`.

`panic.rc` reconstruit l'ensemble et **compile** avec
`x86_64-w64-mingw32-windres` (1 002 106 octets de ressources COFF).

## Clés du registre

Réglages de l'utilisateur : `HKCU\Software\PanicButton`
Stratégies : `HKLM\SOFTWARE\Policies\PanicButton` (machine, prioritaire) puis
`HKCU\SOFTWARE\Policies\PanicButton`
Lancement : `Software\Microsoft\Windows\CurrentVersion\Run`, valeur `PANIC`
Instance unique : mutex `Local\PanicButtonSingleInstance`

| Clé ligne de commande | Valeur de registre | Valeur de stratégie | Domaine |
|---|---|---|---|
| `mode` | `UiMode` | `UiMode` | 0 window, 1 overlay, 2 direct |
| `size` / `taille` | `BtnSize5` | `BtnSize5` | 0 = 100 %, 1 = 125 %, 2 = 160 %, 3 = 200 %, 4 = 250 %, 5 = 25 %, 6 = 50 %, 7 = 75 % (anciens noms : minuscule, très-petit, petit, moyen, grand) |
| `shutdown` / `arret` | `ShowOff` | `ShowOff` | 0/1 |
| `reboot` / `redemarrer` | `ShowReboot` | `ShowReboot` | 0/1 |
| `security` / `securite` / `vert` | `ShowSas` | `ShowSas` | 0/1 |
| `green` / `actionverte` | `GreenAction` | `GreenAction` | 0 menu, 1 sas, 2 lock, 3 taskmgr, 4 switch, 5 logoff, 6 services (1.5.5), 7 sleep, 8 hibernate (1.6.1) |
| `guard` / `protectiontype` | `SafetyCover` **et** `GuardType` | `GuardType` | none, cover, glass |
| `cover` / `capot` | `SafetyCover` | `SafetyCover` | 0/1 |
| `guardgreen` / `protegervert` | `GuardGreen2` | **`GuardGreen`** | 0/1 |
| `protect` / `protection` | `ProtectQuit` | `ProtectQuit` | 0/1 |
| `lock` / `verrou` | `LockPos` | `LockPos` | 0/1 |
| `dock` / `ancrage` | `DockTop` | `DockTop` | 0/1 |
| `dockdelay` / `delailisere` | `DockDelay` | `DockDelay` | 0 à 10000 ms (défaut 400) — délai de survol du liseré |
| `topmost` / `premierplan` | `TopMost` | `TopMost` | 0/1 |
| `sound` / `son` | **`Voice`** | `Voice` | 0/1 |
| `voice` / `voix` | **`VoiceSex`** | `VoiceSex` | femme, homme |
| `autostart` / `demarrage` | `AutoStart` | `AutoStart` | 0/1 |
| `updates` / `misesajour` | `UpdatePrompt` | `UpdatePrompt` | 0 off, 1 badge, 2 prompt : guidage installer puis redémarrer (défaut) |
| `restartafter` / `entretien` | `RestartAfterHours` | `RestartAfterHours` | heures (120 = 5 jours, défaut ; 0 = désactivé ; 4 à 1440) ; en ligne de commande `5j`, `36h`, `0` — redémarrage d'entretien |
| `stripcolor` / `couleurlisere` | `StripColor` | `StripColor` | 0xRRGGBB (défaut 0xE02820) ; en ligne de commande `#RRGGBB` ou un nom (rouge, bleu…) — 1.5.5 |
| `stripcolor2` / `couleurlisere2` | `StripColor2` | `StripColor2` | seconde couleur de l'animation (défaut 0xFFA020) — 1.5.5 |
| `stripanim` / `animationlisere` | `StripAnim` | `StripAnim` | 0 off (fixe), 1 ltr (gauche → droite), 2 rtl (droite → gauche) — 1.5.5 |
| `diagview` / `vueverification` | `DiagView` | `DiagView` | 0 simple (vue simplifiée, défaut), 1 expert — fenêtre « État de Windows Update » — 1.6.0 |
| `lang` / `langue` / `language` | `Language` | `Language` | 0 auto (langue de Windows, défaut), 1 français, 2 anglais — 1.6.0B |
| `x`, `y` | `OverlayX`, `OverlayY` | — | pixels |

Trois pièges que le portage conserve tels quels :

- **`guard` tient sur deux valeurs.** `SafetyCover` dit s'il y a une protection,
  `GuardType` dit laquelle. `--config cover=1` repose un capot sans dégrader une
  glace existante ; `cover=0` retire tout. `--show-config` n'affiche que `guard`.
- **`guardgreen` change de nom selon l'endroit** : `GuardGreen2` dans les
  réglages de l'utilisateur, `GuardGreen` dans les stratégies.
- **`Voice` et `voice` ne désignent pas la même chose.** Au registre, `Voice` est
  l'interrupteur de l'annonce vocale (clé `sound`) et `VoiceSex` est la voix.
  En ligne de commande, `voice` est la voix. Les deux espaces de noms sont donc
  résolus séparément (`Locks::lock` pour l'interface, `Locks::lock_reg` pour une
  stratégie), sans quoi une GPO posant `Voice` grisait la mauvaise case.

Deux valeurs héritées sont relues sans être réécrites : `BtnSize` (ancienne
échelle) et `DirectMode` (redondant avec `UiMode=2`).

## Ligne de commande

```
PANIC.exe                  lance selon les réglages enregistrés
PANIC.exe --now            arrêt immédiat, sans interface ni annonce
PANIC.exe --reboot         redémarrage immédiat (finalise les mises à jour installées)
PANIC.exe --settings       ouvre l'interface et les paramètres
PANIC.exe --overlay        force le mode overlay pour ce lancement
PANIC.exe --window         force le mode fenêtre pour ce lancement
PANIC.exe --show-config    affiche la configuration effective
PANIC.exe --reset          efface tous les réglages de l'utilisateur
PANIC.exe --log            journal dans %TEMP%\PANIC.log
PANIC.exe --debug          journal verbeux
PANIC.exe --help           ouvre l'aide
PANIC.exe --config clé=valeur [clé=valeur ...]   écrit puis rend la main
PANIC.exe --config ... --run                     puis lance normalement
```

Alias d'actions présents dans le binaire : `--restart` pour `--reboot`,
`--showconfig` et `--status` pour `--show-config`, `--aide` pour `--help`.
Les préfixes `--`, `-` et `/` sont équivalents. Le code de sortie est 0 si tout
est accepté, **2** si une clé ou une valeur est inconnue — c'est ce code que
testent les scripts de déploiement.

`--reboot` seul est une action ; `--reboot=0` et `--config reboot=0` sont le
réglage. Les deux sens coexistent dans le binaire et le portage les distingue
sur la présence du signe `=`.

## Comportements documentés par l'aide intégrée

- Le bouton vert ne déclenche **aucune annonce vocale** : son action n'a rien de
  destructeur. Il porte en revanche la même protection que les deux autres,
  sauf si `guardgreen=0`.
- Le bouton bleu est le seul à remettre à zéro le compteur « PC redémarré
  depuis », parce que le démarrage rapide de Windows ne redémarre pas vraiment
  le noyau lors d'une extinction. Seuil vert sous 2 jours, orange de 2 à 7,
  rouge au-delà.
- En mode overlay, position et taille sont mémorisées entre deux lancements.
- Le privilège d'arrêt (`SeShutdownPrivilege`) appartient par défaut à tout
  utilisateur interactif ; le repli est `%SystemRoot%\shutdown.exe /s|/r /f /t 0`.
- Le menu vert reprend les entrées de l'écran Windows : verrouiller la session,
  gestionnaire des tâches (`taskmgr.exe`), changer d'utilisateur, fermer la
  session (`tsdiscon.exe` pour le verrouillage de session distante).

## Ce que le binaire ne pouvait pas rendre

Les constantes de dessin de la version C++ (palette, coefficients de `Geo`,
pas de `FillRadial`, éclats de `DrawGlass`, biseaux du liseré) étaient
compilées en instructions et n'ont pas pu être relevées. La version Rust
redessine donc entièrement l'interface, en GDI+ vectoriel, en suivant les
descriptions de la documentation d'origine : champignon rouge sur socle jaune,
bleu sur socle acier, vert sur socle vert-de-gris ; capot articulé ; glace
sérigraphiée dans son cadre à quatre vis, treize éclats ; liseré biseauté (rouge par défaut, couleur et animation réglables)
à poignée centrale. Le comportement est celui de la spécification ci-dessus ;
l'aspect est proche, pas identique au pixel.
