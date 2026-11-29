@echo off
rem  Double-cliquez CE fichier : il lance le script PowerShell de signature
rem  en demandant l'elevation si necessaire.
setlocal
cd /d "%~dp0"
net session >nul 2>&1
if %errorlevel% equ 0 goto :run
echo.
echo  Une demande d'autorisation administrateur va s'afficher.
echo  Elle sert a faire approuver le certificat par cet ordinateur.
echo.
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "Start-Process powershell -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File','%~dp0Signer-PANIC.ps1' -Verb RunAs"
exit /b
:run
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0Signer-PANIC.ps1"
