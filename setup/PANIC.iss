; =====================================================================
;  PANIC — bouton d'arrêt d'urgence Windows 10/11 — version Rust
;  Script d'installation Inno Setup (6.3 ou plus récent, 7.x compris)
;
;  (c) S. BAILLEUL + AI Claude Opus 5
;
;  Ce fichier est encodé en UTF-8 AVEC BOM : c'est indispensable dès
;  qu'un script contient des caractères accentués. Gardez cet encodage
;  si vous le modifiez.
;
;  COMPILATION :
;     - tout en un : double-cliquez sur ..\CONSTRUIRE.cmd
;       (tests, compilation Rust, puis ce programme d'installation)
;     - setup seul : double-cliquez sur Construire-SETUP.cmd
;       ou lancez :  iscc PANIC.iss
;
;  Le programme d'installation propose À L'EXÉCUTION le choix entre :
;     - installation pour TOUS LES UTILISATEURS  (C:\Program Files\PANIC)
;     - installation pour MOI UNIQUEMENT         (%LocalAppData%\Programs\PANIC)
;  grâce à PrivilegesRequired=lowest + PrivilegesRequiredOverridesAllowed.
; =====================================================================

#define MyAppName        "PANIC"
#define MyAppVersion     "1.6.0B"
#define MyAppPublisher   "S. BAILLEUL"
#define MyAppExeName     "PANIC.exe"

; Chemin relatif utilisé dans les sections (Inno le résout depuis le dossier du script)
#define SrcDir           "SOURCE"
; Chemin absolu utilisé par les tests à la compilation
#define SrcPath          AddBackslash(SourcePath) + SrcDir

; --- garde-fou : on refuse de compiler sans le binaire -----------------
#if !FileExists(SrcPath + "\" + MyAppExeName)
  #error SOURCE\PANIC.exe est introuvable. Lancez d'abord ..\CONSTRUIRE.cmd
#endif

[Setup]
; Ne JAMAIS changer AppId : c'est lui qui permet la mise à jour en place.
AppId={{86FC0703-E035-44EB-A0A9-66BB23742942}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppCopyright=(c) S. BAILLEUL 2026 - usage libre
VersionInfoVersion=1.6.0.2
VersionInfoCompany={#MyAppPublisher}
VersionInfoProductName={#MyAppName}
VersionInfoDescription=PANIC setup - emergency shutdown / restart buttons (FR/EN)
VersionInfoCopyright=(c) S. BAILLEUL 2026 - GNU GPL v3 or later

; --- emplacement ------------------------------------------------------
; {autopf} = C:\Program Files                 en mode administrateur
;          = %LocalAppData%\Programs          en mode utilisateur
DefaultDirName={autopf}\PANIC
DefaultGroupName=PANIC
DisableProgramGroupPage=yes
DisableWelcomePage=no
AllowNoIcons=yes
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName} — bouton d'arrêt d'urgence

; --- choix du mode d'installation par l'utilisateur -------------------
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline dialog

; --- plate-forme ------------------------------------------------------
; PANIC.exe est un binaire 64 bits ; Windows 10 1607 (LTSB 2016) minimum.
MinVersion=10.0.14393
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

; --- fabrication ------------------------------------------------------
OutputDir=Sortie
OutputBaseFilename=PANIC-{#MyAppVersion}-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
SetupMutex=PANIC-Setup-Mutex,Global\PANIC-Setup-Mutex

; --- fermeture propre de l'application avant remplacement -------------
CloseApplications=yes
CloseApplicationsFilter=*.exe
RestartApplications=no

#if FileExists(SrcPath + "\panic.ico")
SetupIconFile={#SrcDir}\panic.ico
#endif

; --- logo de PANIC dans l'assistant ------------------------------------
; Grande image (pages Bienvenue et Fin) et petit logo (en haut a droite des
; autres pages), en 7 tailles : Inno Setup choisit celle qui correspond a la
; mise a l'echelle de l'ecran (100 % a 250 %).
#if FileExists(AddBackslash(SourcePath) + "IMAGES\assistant-164x314.bmp")
WizardImageFile=IMAGES\assistant-164x314.bmp,IMAGES\assistant-192x386.bmp,IMAGES\assistant-246x459.bmp,IMAGES\assistant-273x556.bmp,IMAGES\assistant-328x604.bmp,IMAGES\assistant-355x700.bmp,IMAGES\assistant-410x797.bmp
WizardSmallImageFile=IMAGES\logo-55x55.bmp,IMAGES\logo-64x68.bmp,IMAGES\logo-83x80.bmp,IMAGES\logo-92x97.bmp,IMAGES\logo-110x106.bmp,IMAGES\logo-119x123.bmp,IMAGES\logo-138x140.bmp
#endif

#if FileExists(SrcPath + "\ENTREPRISE\LIRE-DABORD-antivirus.txt")
InfoBeforeFile={#SrcDir}\ENTREPRISE\LIRE-DABORD-antivirus.txt
#endif

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
fr.OptGroup=Options supplémentaires :
fr.OptAutostart=Lancer PANIC au démarrage de Windows
fr.OptSas=Activer la stratégie système requise par le bouton VERT (Ctrl+Alt+Suppr réel)
fr.DelSettings=Voulez-vous également supprimer les paramètres de PANIC enregistrés pour votre compte Windows ?%n%n(Répondez Non si vous comptez réinstaller PANIC.)
fr.KitLink=Kit de déploiement en entreprise
fr.ReadmeLink=Documentation PANIC
fr.GuideLink=Mode d'emploi illustré (PDF)
fr.SettingsLink=Paramètres de PANIC
fr.LicenseLink=Licence GNU GPL v3
en.OptGroup=Additional options:
en.OptAutostart=Start PANIC when Windows starts
en.OptSas=Enable the system policy required by the GREEN button (real Ctrl+Alt+Del)
en.DelSettings=Do you also want to remove the PANIC settings stored for your Windows account?%n%n(Answer No if you intend to reinstall PANIC.)
en.KitLink=Enterprise deployment kit
en.ReadmeLink=PANIC documentation
en.GuideLink=Illustrated user guide (PDF)
en.SettingsLink=PANIC settings
en.LicenseLink=GNU GPL v3 licence

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "autostart";   Description: "{cm:OptAutostart}"; GroupDescription: "{cm:OptGroup}"
Name: "sasgen";      Description: "{cm:OptSas}"; GroupDescription: "{cm:OptGroup}"; Check: IsAdminInstallMode; Flags: unchecked

[Files]
Source: "{#SrcDir}\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SrcDir}\LISEZ-MOI.txt";   DestDir: "{app}"; Flags: ignoreversion isreadme skipifsourcedoesntexist; Languages: fr
Source: "{#SrcDir}\LISEZ-MOI.txt";   DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist; Languages: en
Source: "{#SrcDir}\README.txt";      DestDir: "{app}"; Flags: ignoreversion isreadme skipifsourcedoesntexist; Languages: en
Source: "{#SrcDir}\README.txt";      DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist; Languages: fr
Source: "{#SrcDir}\PANIC-Mode-d-emploi.pdf"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "{#SrcDir}\PANIC-User-Guide.pdf"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "{#SrcDir}\LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "{#SrcDir}\ENTREPRISE\*";    DestDir: "{app}\ENTREPRISE"; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\{cm:SettingsLink}"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--settings"
#if FileExists(SrcPath + "\LISEZ-MOI.txt")
Name: "{group}\{cm:ReadmeLink}"; Filename: "{app}\LISEZ-MOI.txt"; Languages: fr
#endif
#if FileExists(SrcPath + "\README.txt")
Name: "{group}\{cm:ReadmeLink}"; Filename: "{app}\README.txt"; Languages: en
#endif
#if FileExists(SrcPath + "\PANIC-Mode-d-emploi.pdf")
Name: "{group}\{cm:GuideLink}"; Filename: "{app}\PANIC-Mode-d-emploi.pdf"; Languages: fr
#endif
#if FileExists(SrcPath + "\PANIC-User-Guide.pdf")
Name: "{group}\{cm:GuideLink}"; Filename: "{app}\PANIC-User-Guide.pdf"; Languages: en
#endif
#if FileExists(SrcPath + "\LICENSE.txt")
Name: "{group}\{cm:LicenseLink}"; Filename: "{app}\LICENSE.txt"
#endif
#if FileExists(SrcPath + "\ENTREPRISE\LIRE-DABORD-antivirus.txt")
Name: "{group}\{cm:KitLink}"; Filename: "{app}\ENTREPRISE"
#endif
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Registry]
; Démarrage automatique, installation « tous les utilisateurs » uniquement.
; En installation « moi uniquement » c'est PANIC lui-même qui écrit sa valeur
; sous HKCU, via --config autostart=1 (section [Run]) : les deux ne doivent
; surtout pas écrire la même valeur, sinon l'un défait le réglage de l'autre.
Root: HKLM; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; \
    ValueType: string; ValueName: "PANIC"; ValueData: """{app}\{#MyAppExeName}"""; \
    Flags: uninsdeletevalue; Tasks: autostart; Check: IsAdminInstallMode

; Stratégie requise par SendSAS (bouton VERT). Réservée au mode administrateur.
Root: HKLM; Subkey: "SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System"; \
    ValueType: dword; ValueName: "SoftwareSASGeneration"; ValueData: 3; \
    Flags: uninsdeletevalue; Tasks: sasgen

[Run]
; Installation « moi uniquement » : on laisse PANIC gérer son propre réglage,
; il écrit AutoStart sous HKCU\Software\PanicButton et la valeur Run associée.
Filename: "{app}\{#MyAppExeName}"; Parameters: "--config autostart=1"; \
    Flags: runhidden; Tasks: autostart; Check: ModeUtilisateur
; Lancement en fin d'installation, toujours sous le compte de l'utilisateur
; (jamais avec les droits élevés de l'installation).
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#MyAppName}}"; \
    Flags: nowait postinstall skipifsilent runasoriginaluser

[UninstallRun]
; Les entrées s'exécutent dans cet ordre, avant la suppression des fichiers.
; 1. retirer le lancement automatique propre à l'utilisateur
Filename: "{app}\{#MyAppExeName}"; Parameters: "--config autostart=0"; \
    Flags: runhidden skipifdoesntexist; RunOnceId: "DesactiverAutoStart"
; 2. fermer l'application
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM {#MyAppExeName}"; \
    Flags: runhidden; RunOnceId: "ArreterPANIC"

[UninstallDelete]
Type: dirifempty; Name: "{app}"

[Code]

{ --- « moi uniquement » ? ---------------------------------------------- }
function ModeUtilisateur: Boolean;
begin
  Result := not IsAdminInstallMode;
end;

{ --- Fermeture de PANIC.exe avant l'installation ---------------------- }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  CodeRetour: Integer;
begin
  Result := '';
  NeedsRestart := False;
  { Un échec est normal : il signifie que PANIC n'était pas lancé. }
  if not Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM {#MyAppExeName}',
              '', SW_HIDE, ewWaitUntilTerminated, CodeRetour) then
    Log('taskkill non exécuté.');
end;

{ --- Nettoyage optionnel des paramètres à la désinstallation ---------- }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
  begin
    if RegKeyExists(HKEY_CURRENT_USER, 'Software\PanicButton') then
    begin
      if UninstallSilent or
         (MsgBox(ExpandConstant('{cm:DelSettings}'), mbConfirmation, MB_YESNO) = IDNO) then
        Exit;
      RegDeleteKeyIncludingSubkeys(HKEY_CURRENT_USER, 'Software\PanicButton');
    end;
  end;
end;
