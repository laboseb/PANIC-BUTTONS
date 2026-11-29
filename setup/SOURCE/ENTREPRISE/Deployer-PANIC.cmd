@echo off
rem  Double-cliquez CE fichier : autorise PANIC.exe aupres de Defender
rem  sur ce poste. L'elevation est demandee automatiquement.
setlocal
cd /d "%~dp0"
net session >nul 2>&1
if %errorlevel% equ 0 goto :run
echo.
echo  Une demande d'autorisation administrateur va s'afficher.
echo.
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "Start-Process powershell -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File','%~dp0Deployer-PANIC.ps1' -Verb RunAs"
exit /b
:run
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0Deployer-PANIC.ps1"
