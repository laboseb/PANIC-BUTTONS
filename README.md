# PANIC — emergency shutdown & restart buttons for Windows 10 / 11

🇬🇧 🇺🇸 **English** · 🇫🇷 [Français](#-français)

**Version 1.6.1** · written in Rust · bilingual English / French · © S. BAILLEUL · GNU GPL v3

![PANIC on a Windows desktop: the three buttons, the Windows Update status window and the language choice](docs/panic-screenshot-en.png)

**PANIC puts three big, simple and safe buttons on screen** to **shut down**, **restart** or run a **quick action** (green button: lock the session, Task Manager, Windows Services, sleep, hibernate…) — without going through the Start menu, and without waiting for a frozen application to agree to close.

- 🛡️ **No accidental clicks** — a safety cover to lift or a safety glass to break, then a second click; a cancellable countdown closes the protection again.
- 🎯 **Out of the way** — floating buttons or a full window; they can fold into a discreet coloured strip at the top of the screen.
- 🔄 **Windows Update made visible** — orange badge, step-by-step guide (1. install, 2. restart), "PC restarted … ago" counter and a maintenance-restart reminder after 5 days.
- 🌍 **English or French** — one click on a flag in Settings (default: the Windows language).
- 🏢 **Enterprise-ready** — silent install, group policies (GPO), command line, no administrator rights needed to run it, no network access.

### Why it matters

Many people never keep an eye on their Windows updates and never apply them. Security fixes then wait for weeks, and the **whole system — personal or professional — stays exposed to vulnerabilities that are already fixed**. With fast startup, "shutting down" every evening does not even finish the installed updates. PANIC shows how long the PC has really been running, tells the user what is waiting, and walks them, step by step, to the restart that completes the job.

<img src="docs/update-guide-en.png" alt="PANIC update guide: step 1 of 2, updates to install" width="420">

## Download

Ready-to-use files are in **[Releases](../../releases/latest)**:

| File | Purpose |
|---|---|
| `PANIC-1.6.1-setup.exe` | Installer, English or French (recommended) |
| `PANIC.exe` | Standalone portable executable |
| `PANIC-User-Guide-1.6.1.pdf` | Illustrated user guide (English) |
| `PANIC-Mode-d-emploi-1.6.1.pdf` | Illustrated user guide (French) |
| `SHA256SUMS.txt` | Checksums to verify the files |

Check a download in PowerShell: `Get-FileHash .\PANIC-1.6.1-setup.exe -Algorithm SHA256`

## What's new in 1.6.1

- **Sleep and Hibernate** on the green button: in its menu and as a single action (`green=sleep|hibernate`, policy `GreenAction` 7 / 8). No administrator rights needed; greyed out with the reason when Windows does not allow it on the PC (hibernation disabled: `powercfg /hibernate on`). Modern-standby PCs are supported. A reminder shows that sleep does not finish pending updates — the blue button does.

## What's new in 1.6.0B

- **Bilingual interface**: every button, menu, tooltip, notification, window and the built-in help exist in English and French. Choose with a flag in Settings; by default PANIC follows the Windows language. Policy `Language`, command line `lang=auto|fr|en`.
- Illustrated user guide in both languages; English `README.txt` installed next to the French one; GPL v3 licence installed with PANIC.
- From 1.6.0: "Windows Update status" window with a simple view and an expert view, "Copy diagnostic" button.

The voice announcements are recorded in French.

## Build from source

Requires [Rust](https://rustup.rs) 1.85+, Visual Studio ("Desktop development with C++" workload) and [Inno Setup](https://jrsoftware.org/isdl.php) 6.3+. Run `CONSTRUIRE.cmd` (101 tests, release build, installer). Details (French): `COMMENCER-ICI.txt`.

| Folder | Content |
|---|---|
| `rust/` | Rust source code (testable core + Windows interface) |
| `setup/` | Inno Setup script, images, documentation, enterprise scripts |
| `docs/` | Images of this page |

## Licence

Released under the **GNU GPL v3 or later** — see [LICENSE](LICENSE).

---

## 🇫🇷 Français

# PANIC — boutons d'arrêt et de redémarrage d'urgence pour Windows 10 / 11

**Version 1.6.1** · écrit en Rust · bilingue français / anglais · © S. BAILLEUL · GNU GPL v3

![PANIC sur un bureau Windows : les trois boutons, la fenêtre « État de Windows Update » et le choix de la langue](docs/panic-screenshot-fr.png)

**PANIC place à l'écran trois gros boutons, simples et sûrs,** pour **arrêter**, **redémarrer** ou lancer une **action rapide** (bouton vert : verrouillage, Gestionnaire des tâches, Services Windows, mise en veille, veille prolongée…) — sans passer par le menu Démarrer, et sans attendre qu'une application bloquée veuille bien se fermer.

- 🛡️ **Pas de clic accidentel** — capot à soulever ou glace à briser, puis second clic ; un décompte annulable remet la protection en place.
- 🎯 **Discret** — boutons flottants ou fenêtre complète, repliables en un fin liseré coloré en haut de l'écran.
- 🔄 **Windows Update rendu visible** — pastille orange, guidage pas à pas (1. installer, 2. redémarrer), compteur « PC redémarré depuis » et conseil de redémarrage d'entretien après 5 jours.
- 🌍 **Français ou anglais** — un clic sur un drapeau dans les Paramètres (par défaut : la langue de Windows).
- 🏢 **Prêt pour l'entreprise** — installation silencieuse, stratégies de groupe (GPO), ligne de commande, aucun droit administrateur pour l'utiliser, aucun accès réseau.

### Pourquoi c'est important

Beaucoup d'utilisateurs ne surveillent pas leurs mises à jour Windows et ne les appliquent pas. Des correctifs de sécurité restent alors en attente pendant des semaines, et c'est **tout le système — personnel ou professionnel — qui reste exposé à des failles pourtant déjà corrigées**. Avec le démarrage rapide, « éteindre » chaque soir ne finalise même pas les mises à jour installées. PANIC montre depuis quand le PC tourne vraiment, dit à l'utilisateur ce qui l'attend et l'accompagne, pas à pas, jusqu'au redémarrage qui termine le travail.

<img src="docs/update-guide-fr.png" alt="Guide des mises à jour de PANIC : étape 1 sur 2, mises à jour à installer" width="420">

## Télécharger

Les fichiers prêts à l'emploi sont dans **[Releases](../../releases/latest)** :

| Fichier | Usage |
|---|---|
| `PANIC-1.6.1-setup.exe` | Programme d'installation, français ou anglais (recommandé) |
| `PANIC.exe` | Exécutable seul, autonome (portable) |
| `PANIC-Mode-d-emploi-1.6.1.pdf` | Mode d'emploi illustré (français) |
| `PANIC-User-Guide-1.6.1.pdf` | Mode d'emploi illustré (anglais) |
| `SHA256SUMS.txt` | Empreintes pour vérifier les fichiers |

Vérification sous PowerShell : `Get-FileHash .\PANIC-1.6.1-setup.exe -Algorithm SHA256`

## Nouveautés 1.6.1

- **Mise en veille et veille prolongée** sur le bouton vert : dans son menu et comme action unique (`green=sleep|hibernate`, stratégie `GreenAction` 7 / 8). Aucun droit administrateur ; entrée grisée avec la raison si Windows ne le permet pas sur le PC (veille prolongée désactivée : `powercfg /hibernate on`). Les PC à veille moderne sont pris en charge. Un rappel indique que la veille ne finalise pas les mises à jour — le bouton bleu, si.

## Nouveautés 1.6.0B

- **Interface bilingue** : boutons, menus, info-bulles, notifications, fenêtres et aide intégrée existent en français et en anglais. Choix par drapeau dans les Paramètres ; par défaut, PANIC suit la langue de Windows. Stratégie `Language`, ligne de commande `lang=auto|fr|en`.
- Mode d'emploi illustré dans les deux langues ; `README.txt` anglais installé à côté du `LISEZ-MOI.txt` ; licence GPL v3 installée avec PANIC.
- Depuis la 1.6.0 : fenêtre « État de Windows Update » en vue simplifiée ou vue expert, bouton « Copier le diagnostic ».

Les annonces vocales restent en français.

## Construire depuis les sources

Prérequis : [Rust](https://rustup.rs) 1.85+, Visual Studio (charge « Développement Desktop en C++ »), [Inno Setup](https://jrsoftware.org/isdl.php) 6.3+. Lancez `CONSTRUIRE.cmd` (101 tests, compilation, programme d'installation). Détails : `COMMENCER-ICI.txt`.

| Dossier | Contenu |
|---|---|
| `rust/` | Code source Rust (cœur testable + interface Windows) |
| `setup/` | Script Inno Setup, images, documentation, scripts entreprise |
| `docs/` | Images de cette page |

Déploiement en parc (GPO, signature, antivirus) : `setup/SOURCE/ENTREPRISE/`.

## Licence

Distribué sous licence **GNU GPL v3 ou ultérieure** — voir [LICENSE](LICENSE).
