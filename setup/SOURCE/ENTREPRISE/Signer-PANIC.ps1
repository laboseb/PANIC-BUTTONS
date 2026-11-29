<#
    Signer-PANIC.ps1 — signature interne de PANIC.exe.

    NE LANCEZ PAS CE FICHIER DIRECTEMENT : double-cliquez sur
    « Signer-PANIC.cmd », qui s'occupe de tout (élévation comprise).

    Ce que fait le script :
      1. crée un certificat de signature de code auto-signé (aucune PKI) ;
      2. signe PANIC.exe avec ce certificat ;
      3. l'installe sur CE poste comme éditeur approuvé, pour que la
         signature y soit immédiatement reconnue ;
      4. exporte le certificat (.cer) à déployer sur le parc par GPO.
#>
param(
    [string]$Exe = "",
    [string]$Sujet = "CN=PANIC - outil interne",
    [int]   $Annees = 5,
    [switch]$NoPause
)

$ErrorActionPreference = 'Stop'
function Pause-Fin {
    if (-not $NoPause) {
        Write-Host ""
        Read-Host "Appuyez sur Entree pour fermer cette fenetre"
    }
}
function Titre($t) {
    Write-Host ""
    Write-Host "=== $t" -ForegroundColor Cyan
}

try {
    Write-Host ""
    Write-Host "  PANIC - signature interne" -ForegroundColor White
    Write-Host "  ------------------------------------------------------"

    # --- 1. trouver PANIC.exe -----------------------------------------
    if ($Exe -eq "") {
        $ici = Join-Path $PSScriptRoot "PANIC.exe"
        if (Test-Path $ici) {
            $Exe = $ici
            Write-Host "  Fichier trouve a cote du script."
        } else {
            Write-Host "  PANIC.exe n'est pas dans ce dossier : selectionnez-le."
            Add-Type -AssemblyName System.Windows.Forms
            $dlg = New-Object System.Windows.Forms.OpenFileDialog
            $dlg.Filter = "PANIC.exe|PANIC.exe|Executables (*.exe)|*.exe"
            $dlg.Title  = "Ou se trouve PANIC.exe ?"
            if ($dlg.ShowDialog() -ne [System.Windows.Forms.DialogResult]::OK) {
                Write-Host "  Annule." -ForegroundColor Yellow
                Pause-Fin; exit 1
            }
            $Exe = $dlg.FileName
        }
    }
    if (-not (Test-Path $Exe)) { throw "Fichier introuvable : $Exe" }
    $Exe = (Resolve-Path $Exe).Path
    Write-Host "  Cible : $Exe"

    $admin = ([Security.Principal.WindowsPrincipal] `
              [Security.Principal.WindowsIdentity]::GetCurrent()
             ).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    Write-Host ("  Droits administrateur : " + $(if ($admin) { "oui" } else { "non" }))

    # --- 2. certificat --------------------------------------------------
    Titre "1/4  Creation du certificat de signature de code"
    $cert = New-SelfSignedCertificate `
                -Type CodeSigningCert `
                -Subject $Sujet `
                -KeyUsage DigitalSignature `
                -FriendlyName "PANIC - signature interne" `
                -CertStoreLocation "Cert:\CurrentUser\My" `
                -NotAfter (Get-Date).AddYears($Annees)
    Write-Host "     Sujet     : $($cert.Subject)"
    Write-Host "     Empreinte : $($cert.Thumbprint)"
    Write-Host "     Expire le : $($cert.NotAfter.ToString('dd/MM/yyyy'))"

    # --- 3. signature ---------------------------------------------------
    Titre "2/4  Signature de l'executable"
    $r = $null
    foreach ($ts in @("http://timestamp.digicert.com",
                      "http://timestamp.sectigo.com", $null)) {
        try {
            if ($ts) {
                Write-Host "     Horodatage via $ts ..."
                $r = Set-AuthenticodeSignature -FilePath $Exe -Certificate $cert `
                        -HashAlgorithm SHA256 -TimestampServer $ts -ErrorAction Stop
            } else {
                Write-Host "     Sans horodatage (pas d'acces Internet)."
                $r = Set-AuthenticodeSignature -FilePath $Exe -Certificate $cert `
                        -HashAlgorithm SHA256 -ErrorAction Stop
            }
            if ($r.Status -ne 'HashMismatch') { break }
        } catch {
            Write-Host "     echec : $($_.Exception.Message)" -ForegroundColor DarkYellow
        }
    }
    if (-not $r) { throw "La signature a echoue. Le fichier est-il en lecture seule, ou dans un dossier protege (relancez en administrateur) ?" }
    Write-Host "     Statut : $($r.Status)"

    # --- 4. approbation sur ce poste ------------------------------------
    Titre "3/4  Approbation du certificat sur ce poste"
    $cer = Join-Path (Split-Path $Exe -Parent) "PANIC-signature.cer"
    Export-Certificate -Cert $cert -FilePath $cer | Out-Null
    Write-Host "     Certificat exporte : $cer"

    if ($admin) {
        Import-Certificate -FilePath $cer -CertStoreLocation Cert:\LocalMachine\Root | Out-Null
        Import-Certificate -FilePath $cer -CertStoreLocation Cert:\LocalMachine\TrustedPublisher | Out-Null
        Write-Host "     Installe dans « Autorites racines de confiance » et" -ForegroundColor Green
        Write-Host "     « Editeurs approuves » de cet ordinateur." -ForegroundColor Green
    } else {
        Write-Host "     Non administrateur : le certificat n'a PAS ete approuve." -ForegroundColor Yellow
        Write-Host "     Relancez Signer-PANIC.cmd pour que ce soit fait automatiquement."
    }

    # --- 5. verification -------------------------------------------------
    Titre "4/4  Verification"
    $v = Get-AuthenticodeSignature $Exe
    Write-Host "     Statut de la signature : $($v.Status)"
    Write-Host "     Signataire             : $($v.SignerCertificate.Subject)"
    $h = (Get-FileHash -Algorithm SHA256 -Path $Exe).Hash
    Write-Host "     Nouveau SHA-256        : $h"

    Write-Host ""
    Write-Host "  OU LE VOIR : clic droit sur PANIC.exe -> Proprietes." -ForegroundColor White
    Write-Host "  Un onglet « Signatures numeriques » est apparu ; il contient"
    Write-Host "  le nom du signataire. C'est le seul signe visible : la"
    Write-Host "  signature ne change rien a l'apparence du programme."
    Write-Host ""
    Write-Host "  ATTENTION : signer modifie le fichier, donc son empreinte."
    Write-Host "  Si vous aviez autorise l'ancienne empreinte dans l'antivirus,"
    Write-Host "  il faut autoriser la nouvelle (voir LIRE-DABORD-antivirus.txt)."
    Write-Host ""
    Write-Host "  DEPLOIEMENT SUR LE PARC (strategie de groupe) :" -ForegroundColor White
    Write-Host "  Configuration ordinateur -> Parametres Windows -> Parametres de"
    Write-Host "  securite -> Strategies de cle publique : importez"
    Write-Host "  PANIC-signature.cer dans « Autorites de certification racines"
    Write-Host "  de confiance » ET dans « Editeurs approuves »."
    Pause-Fin
}
catch {
    Write-Host ""
    Write-Host "  ERREUR : $($_.Exception.Message)" -ForegroundColor Red
    Write-Host "  $($_.InvocationInfo.PositionMessage)" -ForegroundColor DarkGray
    Pause-Fin
    exit 2
}
