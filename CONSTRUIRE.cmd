@echo off
setlocal enableextensions
title PANIC - construction complete (Rust + Inno Setup)
cd /d "%~dp0"

echo ===============================================================
echo    PANIC - bouton d'arret d'urgence Windows 10 et 11
echo    Construction complete : tests, PANIC.exe, programme d'installation
echo    (c) S. BAILLEUL + AI Claude Opus 5
echo ===============================================================
echo.

if not exist "rust\Cargo.toml" goto :arborescence
if not exist "setup\PANIC.iss" goto :arborescence

rem ---------- 0. Rust est-il la ? -----------------------------------
where cargo.exe >nul 2>&1
if errorlevel 1 if exist "%USERPROFILE%\.cargo\bin\cargo.exe" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where cargo.exe >nul 2>&1
if errorlevel 1 (
  echo [ERREUR] cargo est introuvable : Rust n'est pas installe, ou son
  echo          dossier n'est pas dans le PATH.
  echo          Installation : https://rustup.rs  puis rouvrez cette fenetre.
  goto :echec
)

set "RUSTV="
for /f "tokens=2" %%V in ('rustc --version 2^>nul') do set "RUSTV=%%V"
echo Rust      : %RUSTV%
for /f "tokens=2 delims=:" %%H in ('rustc -vV 2^>nul ^| findstr /b "host:"') do echo Cible     :%%H
for /f "tokens=1,2 delims=." %%A in ("%RUSTV%") do (
  if %%A EQU 1 if %%B LSS 85 (
    echo.
    echo [ERREUR] Rust %RUSTV% est trop ancien : il faut 1.85 au minimum.
    echo          Mettez-le a jour en tapant :   rustup update stable
    goto :echec
  )
)
echo.

rem ---------- 1. tests -----------------------------------------------
echo ---------------------------------------------------------------
echo  1/3  Tests du coeur
echo ---------------------------------------------------------------
rem cargo est lance depuis rust\ : c'est la que se trouve .cargo\config.toml
rem (execution C liee en statique).
cd /d "%~dp0rust"
cargo test
if errorlevel 1 (
  cd /d "%~dp0"
  echo.
  echo [ECHEC] La compilation des tests ou un test a echoue.
  call :conseils
  goto :echec
)
echo.

rem ---------- 2. PANIC.exe -------------------------------------------
echo ---------------------------------------------------------------
echo  2/3  Compilation de PANIC.exe (release)
echo ---------------------------------------------------------------
cargo build --release
set "RCB=%ERRORLEVEL%"
cd /d "%~dp0"
if not "%RCB%"=="0" (
  echo.
  echo [ECHEC] La compilation de PANIC.exe s'est arretee.
  call :conseils
  goto :echec
)
if not exist "rust\target\release\PANIC.exe" (
  echo [ECHEC] rust\target\release\PANIC.exe est introuvable.
  goto :echec
)

copy /y "rust\target\release\PANIC.exe" "setup\SOURCE\PANIC.exe" >nul
if errorlevel 1 (
  echo [ECHEC] Impossible de copier PANIC.exe dans setup\SOURCE\
  echo         Un PANIC.exe y est-il ouvert ? Fermez-le et relancez.
  goto :echec
)

rem Empreinte SHA-256, pour le kit antivirus et les verifications.
set "HASH="
for /f "skip=1 delims=" %%H in ('certutil -hashfile "setup\SOURCE\PANIC.exe" SHA256 ^| findstr /v /c:"CertUtil"') do if not defined HASH set "HASH=%%H"
if defined HASH (
  set "HASH=%HASH: =%"
  call :ecrire_hash
)
for %%F in ("setup\SOURCE\PANIC.exe") do echo [OK] PANIC.exe : %%~zF octets, copie dans setup\SOURCE\
if defined HASH echo      SHA-256 : %HASH%
echo.

rem ---------- 3. programme d'installation -----------------------------
echo ---------------------------------------------------------------
echo  3/3  Programme d'installation (Inno Setup)
echo ---------------------------------------------------------------
call "setup\Construire-SETUP.cmd" /auto
if errorlevel 1 (
  echo.
  echo [INFO] PANIC.exe est compile et utilisable seul :
  echo        "%~dp0setup\SOURCE\PANIC.exe"
  echo        Seul le programme d'installation manque ; voir ci-dessus.
  goto :echec
)

echo.
echo ===============================================================
echo   TERMINE - tout est construit.
echo.
echo   Programme d'installation :
for %%F in (setup\Sortie\PANIC-*-setup.exe) do echo      "%%~fF"
echo   Executable seul (sans installation) :
echo      "%~dp0setup\SOURCE\PANIC.exe"
echo ===============================================================
echo.
pause
exit /b 0

rem -------------------------------------------------------------------
:ecrire_hash
> "setup\SOURCE\ENTREPRISE\SHA256.txt" echo %HASH%  PANIC.exe
exit /b 0

:conseils
echo.
echo         Causes les plus courantes, dans l'ordre :
echo          - "link.exe not found" ou "rc.exe" introuvable : dans le
echo            Visual Studio Installer, ajoutez la charge de travail
echo            "Developpement Desktop en C++" (avec le SDK Windows).
echo          - erreur de telechargement d'une dependance : la premiere
echo            compilation a besoin d'Internet (crates.io).
echo          - "requires rustc 1.85" : tapez  rustup update stable
exit /b 0

:arborescence
echo [ERREUR] Les dossiers rust\ et setup\ sont introuvables a cote de
echo          ce script. L'archive a-t-elle ete decompressee en entier,
echo          en conservant son arborescence ?
goto :echec

:echec
echo.
pause
exit /b 1
