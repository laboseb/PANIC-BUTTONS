# PANIC — emergency stop button for Windows 10 & 11

🇬🇧 **English** · 🇫🇷 [Français](#français)

**Version 1.6.0** · written in Rust · © S. BAILLEUL

PANIC puts three big, simple and safe buttons on screen to **shut down**,
**restart** or run a **quick action** (green button: lock, Task Manager,
Windows Services…) without going through the Start menu. Safety cover and
glass against accidental clicks, cancellable countdown, discreet strip folded
at the top of the screen, Windows Update monitoring and maintenance-restart advice.
The user interface is in French (English installer available).

## Download

Ready-to-use files are in **[Releases](../../releases/latest)**:

| File | Purpose |
|---|---|
| `PANIC-1.6.0-setup.exe` | Installer (recommended) |
| `PANIC.exe` | Standalone portable executable |
| `PANIC-Mode-d-emploi-1.6.0.pdf` | Illustrated user guide (French) |
| `SHA256SUMS.txt` | Checksums to verify the files |

## What's new in 1.6.0

- New "Windows Update status" window with a **simple view** (end users) and an
  **expert view** (technical details), selectable in Settings.
- "Copy diagnostic" button for support.

## Build from source

Requires [Rust](https://rustup.rs) 1.85+, Visual Studio ("Desktop development
with C++" workload) and [Inno Setup](https://jrsoftware.org/isdl.php) 6.3+.
Run `CONSTRUIRE.cmd` (tests, release build, installer).

## License

Released under the **GNU GPL v3 or later** — see [LICENSE](LICENSE).

---

## Français

# PANIC — bouton d'arrêt d'urgence pour Windows 10 et 11

**Version 1.6.0** · écrit en Rust · © S. BAILLEUL

PANIC place à l'écran trois gros boutons, simples et sûrs, pour **arrêter**,
**redémarrer** ou lancer une **action rapide** (bouton vert : verrouillage,
Gestionnaire des tâches, Services Windows…) sans passer par le menu Démarrer.
Capot et glace de sécurité contre les clics accidentels, décompte annulable,
liseré discret replié en haut de l'écran, suivi de Windows Update et conseil de
redémarrage d'entretien.

## Télécharger

Les fichiers prêts à l'emploi sont dans **[Releases](../../releases/latest)** :

| Fichier | Usage |
|---|---|
| `PANIC-1.6.0-setup.exe` | Programme d'installation (recommandé) |
| `PANIC.exe` | Exécutable seul, autonome (portable) |
| `PANIC-Mode-d-emploi-1.6.0.pdf` | Mode d'emploi illustré |
| `SHA256SUMS.txt` | Empreintes pour vérifier les fichiers |

Vérification sous PowerShell :

```powershell
Get-FileHash .\PANIC-1.6.0-setup.exe -Algorithm SHA256
```

## Nouveautés 1.6.0

- Nouvelle fenêtre « État de Windows Update » avec **vue simplifiée** (utilisateur)
  et **vue expert** (détails techniques), au choix dans les Paramètres.
- Bouton « Copier le diagnostic » pour le support.

Version 1.5.5 : action « Services Windows » sur le bouton vert, couleur et
animation du liseré, Paramètres réorganisés en deux colonnes.

## Construire depuis les sources

Prérequis : [Rust](https://rustup.rs) 1.85+, Visual Studio (charge
« Développement Desktop en C++ »), [Inno Setup](https://jrsoftware.org/isdl.php) 6.3+.

```bat
CONSTRUIRE.cmd
```

Enchaîne les tests (`cargo test`), la compilation (`cargo build --release`) puis
le programme d'installation. Détails : `COMMENCER-ICI.txt`.

| Dossier | Contenu |
|---|---|
| `rust/` | Code source Rust (cœur testable + interface Windows) |
| `setup/` | Script Inno Setup, images, documentation, scripts entreprise |

Déploiement en parc (GPO, signature, antivirus) : `setup/SOURCE/ENTREPRISE/`.

## Licence

Distribué sous licence **GNU GPL v3 ou ultérieure** — voir [LICENSE](LICENSE).
