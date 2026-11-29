@echo off
setlocal enableextensions
title PANIC - construction du programme d'installation
cd /d "%~dp0"

rem Appele depuis ..\CONSTRUIRE.cmd avec /auto : pas de pause, c'est
rem le script principal qui attend a la fin.
set "PAUSEFIN=1"
if /i "%~1"=="/auto" set "PAUSEFIN="

echo ============================================================
echo   PANIC - construction du programme d'installation
echo ============================================================
echo.

rem ---------- 1. la charge utile ---------------------------------
if not exist "SOURCE\PANIC.exe" (
  echo [ERREUR] SOURCE\PANIC.exe est introuvable.
  echo          Lancez d'abord ..\CONSTRUIRE.cmd, qui compile PANIC.exe
  echo          et le copie ici.
  echo.
  if defined PAUSEFIN pause
  exit /b 1
)

rem ---------- 2. le compilateur Inno Setup ------------------------
set "ISCC="

rem 2a. deja dans le PATH ?
for /f "delims=" %%I in ('where iscc.exe 2^>nul') do if not defined ISCC set "ISCC=%%I"

rem 2b. chemin enregistre par l'installation d'Inno Setup (machine puis utilisateur)
if not defined ISCC call :depuis_registre "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup 7_is1"
if not defined ISCC call :depuis_registre "HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup 7_is1"
if not defined ISCC call :depuis_registre "HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup 7_is1"
if not defined ISCC call :depuis_registre "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup 6_is1"
if not defined ISCC call :depuis_registre "HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup 6_is1"
if not defined ISCC call :depuis_registre "HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup 6_is1"

rem 2c. emplacements habituels
if not defined ISCC if exist "%ProgramFiles%\Inno Setup 7\ISCC.exe" set "ISCC=%ProgramFiles%\Inno Setup 7\ISCC.exe"
if not defined ISCC if exist "%ProgramFiles(x86)%\Inno Setup 7\ISCC.exe" set "ISCC=%ProgramFiles(x86)%\Inno Setup 7\ISCC.exe"
if not defined ISCC if exist "%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
if not defined ISCC if exist "%ProgramFiles%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles%\Inno Setup 6\ISCC.exe"
if not defined ISCC if exist "%LocalAppData%\Programs\Inno Setup 7\ISCC.exe" set "ISCC=%LocalAppData%\Programs\Inno Setup 7\ISCC.exe"
if not defined ISCC if exist "%LocalAppData%\Programs\Inno Setup 6\ISCC.exe" set "ISCC=%LocalAppData%\Programs\Inno Setup 6\ISCC.exe"

if not defined ISCC (
  echo [ERREUR] Inno Setup est introuvable sur ce PC.
  echo.
  echo          Installez-le, puis relancez ce script :
  echo            - https://jrsoftware.org/isdl.php
  echo            - ou, en invite de commandes :
  echo                winget install JRSoftware.InnoSetup
  echo.
  echo          PANIC.exe est deja pret dans SOURCE\ : il fonctionne
  echo          aussi sans installation, copie tel quel sur un poste.
  echo.
  if defined PAUSEFIN pause
  exit /b 2
)

echo Compilateur : "%ISCC%"
echo.

rem ---------- 3. compilation --------------------------------------
if not exist "Sortie" md "Sortie"
"%ISCC%" /Q "PANIC.iss"
set "RC=%ERRORLEVEL%"

echo.
if not "%RC%"=="0" (
  echo [ECHEC] Inno Setup a renvoye le code %RC%.
  echo         Le message ci-dessus indique la ligne en cause.
  echo.
  if defined PAUSEFIN pause
  exit /b %RC%
)

echo [OK] Programme d'installation produit :
for %%F in (Sortie\PANIC-*-setup.exe) do echo        "%%~fF"
echo.
if defined PAUSEFIN pause
exit /b 0

rem ---------------------------------------------------------------
:depuis_registre
for /f "tokens=2,*" %%A in ('reg query "%~1" /v InstallLocation 2^>nul ^| find "InstallLocation"') do (
  if exist "%%~B\ISCC.exe" set "ISCC=%%~B\ISCC.exe"
  if exist "%%~BISCC.exe" set "ISCC=%%~BISCC.exe"
)
exit /b 0
