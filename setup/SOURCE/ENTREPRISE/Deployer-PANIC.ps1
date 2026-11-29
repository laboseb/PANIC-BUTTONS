<#
    Deployer-PANIC.ps1 — autorise PANIC.exe aupres de Microsoft Defender
    sur CE poste.

    NE LANCEZ PAS CE FICHIER DIRECTEMENT : double-cliquez sur
    « Deployer-PANIC.cmd », qui demande l'elevation et garde la fenetre
    ouverte.

    Ajouter une exclusion antivirus est une decision de securite : elle
    doit etre validee par la personne responsable du parc. Le script ne
    fait rien sans confirmation, et n'exclut QUE le fichier indique.
#>
param(
    [string]$Exe = "",
    [string]$EmpreinteAttendue = "",
    [switch]$NoPause
)

$ErrorActionPreference = 'Stop'
function Pause-Fin {
    if (-not $NoPause) { Write-Host ""; Read-Host "Appuyez sur Entree pour fermer cette fenetre" }
}

try {
    Write-Host ""
    Write-Host "  PANIC - autorisation antivirus" -ForegroundColor White
    Write-Host "  ------------------------------------------------------"

    if ($Exe -eq "") {
        $ici = Join-Path $PSScriptRoot "PANIC.exe"
        if (Test-Path $ici) { $Exe = $ici }
        else {
            Add-Type -AssemblyName System.Windows.Forms
            $dlg = New-Object System.Windows.Forms.OpenFileDialog
            $dlg.Filter = "PANIC.exe|PANIC.exe|Executables (*.exe)|*.exe"
            $dlg.Title  = "Ou se trouve PANIC.exe ?"
            if ($dlg.ShowDialog() -ne [System.Windows.Forms.DialogResult]::OK) {
                Write-Host "  Annule." -ForegroundColor Yellow; Pause-Fin; exit 1
            }
            $Exe = $dlg.FileName
        }
    }
    if (-not (Test-Path $Exe)) { throw "Fichier introuvable : $Exe" }
    $Exe = (Resolve-Path $Exe).Path

    $h = (Get-FileHash -Algorithm SHA256 -Path $Exe).Hash
    Write-Host "  Fichier   : $Exe"
    Write-Host "  SHA-256   : $h"
    if ($EmpreinteAttendue -ne "") {
        if ($h -ieq $EmpreinteAttendue.Trim()) {
            Write-Host "  Empreinte : conforme a la reference." -ForegroundColor Green
        } else {
            Write-Host "  Empreinte : NE CORRESPOND PAS. Abandon." -ForegroundColor Red
            Pause-Fin; exit 2
        }
    }
    Write-Host "  Signature : $((Get-AuthenticodeSignature $Exe).Status)"

    $admin = ([Security.Principal.WindowsPrincipal] `
              [Security.Principal.WindowsIdentity]::GetCurrent()
             ).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    if (-not $admin) {
        Write-Host ""
        Write-Host "  Droits administrateur requis." -ForegroundColor Yellow
        Write-Host "  Fermez cette fenetre et double-cliquez Deployer-PANIC.cmd."
        Pause-Fin; exit 3
    }

    Write-Host ""
    Write-Host "  Deux portees possibles :"
    Write-Host "    1  ce fichier uniquement  (a refaire a chaque nouvelle version)"
    Write-Host "    2  son dossier            (couvre les versions suivantes ;"
    Write-Host "                               a reserver a un dossier dont seuls"
    Write-Host "                               les administrateurs ont l'ecriture,"
    Write-Host "                               par exemple C:\Program Files\PANIC)"
    Write-Host "    0  ne rien faire"
    $rep = Read-Host "  Votre choix"

    switch ($rep) {
        "1" { Add-MpPreference -ExclusionPath $Exe
              Write-Host "  Exclusion ajoutee pour le fichier." -ForegroundColor Green
              Write-Host "  Pour la retirer : Remove-MpPreference -ExclusionPath `"$Exe`"" }
        "2" { $d = Split-Path $Exe -Parent
              Add-MpPreference -ExclusionPath $d
              Write-Host "  Exclusion ajoutee pour le dossier $d" -ForegroundColor Green
              Write-Host "  Pour la retirer : Remove-MpPreference -ExclusionPath `"$d`"" }
        default { Write-Host "  Rien n'a ete modifie." }
    }
    Pause-Fin
}
catch {
    Write-Host ""
    Write-Host "  ERREUR : $($_.Exception.Message)" -ForegroundColor Red
    Write-Host "  Defender est peut-etre pilote par une strategie de groupe :"
    Write-Host "  dans ce cas l'exclusion doit etre posee par la GPO."
    Pause-Fin
    exit 4
}
