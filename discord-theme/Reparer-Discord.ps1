# Reparer Discord (Privat Desktop)
# For når Discord henger på «Starter...» / bare spinner. Kan kjøres på nytt så mange ganger du vil.
#  1) Lett reparasjon: lukker Discord, tar ut Vencord, tømmer Discord-cache, starter Discord.
#  2) Starter den fortsatt ikke (eller du kjører skriptet igjen innen 30 min):
#     avinstallerer Discord helt, sletter Discord-mappene og installerer Discord på nytt.
#  3) Når Discord virker: legger inn Vencord + Jarvis-temaet igjen. Henger Discord da,
#     tas Vencord ut igjen, så du i det minste har vanlig Discord.
# Du blir IKKE logget ut av kontoen din på Discord-serverne; du må bare logge inn på nytt hvis det blir full reinstallering.
param(
    [switch]$Full,       # hopp rett til full reinstallering
    [switch]$UtenTema    # ikke legg inn Vencord/Jarvis-temaet igjen
)

$ErrorActionPreference = "Continue"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$ProgressPreference = "SilentlyContinue"

function Skriv($t, $farge = "Gray") { Write-Host $t -ForegroundColor $farge }
function Tittel($t) { Write-Host ""; Write-Host "=== $t ===" -ForegroundColor Cyan }

$lokal = Join-Path $env:LOCALAPPDATA "Discord"
$roaming = Join-Path $env:APPDATA "discord"
$vencord = Join-Path $env:APPDATA "Vencord"
$updateExe = Join-Path $lokal "Update.exe"
$merke = Join-Path $env:TEMP "privatdesktop-reparer-discord.txt"

function Discord-App { Get-ChildItem $lokal -Directory -Filter "app-*" -ErrorAction SilentlyContinue | Sort-Object Name | Select-Object -Last 1 }
function Discord-Kjerne {
    $app = Discord-App
    if (-not $app) { return $false }
    return [bool](Get-ChildItem (Join-Path $app.FullName "modules") -Recurse -Filter "core.asar" -ErrorAction SilentlyContinue | Select-Object -First 1)
}
function Discord-Hovedvindu {
    return [bool](Get-Process Discord -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -and $_.MainWindowTitle -notmatch "Updater" })
}
function Stopp-Discord {
    Get-Process Discord, Update -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -eq "Discord" -or ($_.Path -and $_.Path -like "$lokal*") } |
        Stop-Process -Force -ErrorAction SilentlyContinue
    for ($i = 0; $i -lt 20 -and (Get-Process Discord -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 500 }
    Start-Sleep -Seconds 1
}
function Start-Discord {
    if (Test-Path $updateExe) { Start-Process $updateExe -ArgumentList "--processStart", "Discord.exe" }
}
# Venter til Discord har hovedvinduet oppe (ikke bare «Starter...»). Gir $true/$false.
function Vent-PaDiscord($sekunder) {
    Skriv "Venter på at Discord åpner seg (opptil $([math]::Round($sekunder / 60)) min)..."
    for ($i = 0; $i -lt $sekunder; $i++) {
        if ((Discord-Kjerne) -and (Discord-Hovedvindu)) {
            Start-Sleep -Seconds 5
            if (Discord-Hovedvindu) { return $true }
        }
        Start-Sleep -Seconds 1
    }
    return $false
}
# Tar ut Vencord: Vencord legger Discord sin egen app.asar til side som _app.asar.
function Fjern-Vencord {
    foreach ($app in Get-ChildItem $lokal -Directory -Filter "app-*" -ErrorAction SilentlyContinue) {
        $res = Join-Path $app.FullName "resources"
        $orig = Join-Path $res "_app.asar"
        if (Test-Path $orig) {
            Remove-Item (Join-Path $res "app.asar") -Recurse -Force -ErrorAction SilentlyContinue
            Rename-Item $orig "app.asar" -ErrorAction SilentlyContinue
            Skriv "  Vencord tatt ut av $($app.Name)"
        }
    }
}

Tittel "Reparer Discord"
$forrige = $null
if (Test-Path $merke) { try { $forrige = [datetime]::Parse((Get-Content $merke -Raw).Trim(), [Globalization.CultureInfo]::InvariantCulture) } catch {} }
if (-not $Full -and $forrige -and ((Get-Date) - $forrige).TotalMinutes -lt 30) {
    Skriv "Du kjørte reparasjonen for under 30 min siden, så nå tar jeg full reinstallering." Yellow
    $Full = $true
}
Set-Content $merke ((Get-Date).ToString("o", [Globalization.CultureInfo]::InvariantCulture))

$ok = $false
if (-not $Full -and (Test-Path $updateExe)) {
    # ---------- 1) Lett reparasjon ----------
    Tittel "1) Lett reparasjon"
    Skriv "Lukker Discord..."
    Stopp-Discord
    Fjern-Vencord
    Skriv "Tømmer Discord-cache..."
    foreach ($m in "Cache", "Code Cache", "GPUCache", "DawnCache", "DawnGraphiteCache", "DawnWebGPUCache") {
        Remove-Item (Join-Path $roaming $m) -Recurse -Force -ErrorAction SilentlyContinue
    }
    # Halvferdige moduler fra en avbrutt oppdatering
    $app = Discord-App
    if ($app) { Remove-Item (Join-Path $app.FullName "modules\pending") -Recurse -Force -ErrorAction SilentlyContinue }
    Start-Discord
    $ok = Vent-PaDiscord 120
    if ($ok) { Skriv "Discord virker uten Vencord." Green }
    else { Skriv "Discord henger fortsatt. Går videre til full reinstallering." Yellow }
}

if (-not $ok) {
    # ---------- 2) Full reinstallering ----------
    Tittel "2) Full reinstallering av Discord"
    Stopp-Discord
    if (Test-Path $updateExe) {
        Skriv "Avinstallerer Discord..."
        Start-Process $updateExe -ArgumentList "--uninstall", "-s" -Wait -ErrorAction SilentlyContinue
        Start-Sleep -Seconds 3
        Stopp-Discord
    }
    Skriv "Sletter Discord-mappene..."
    foreach ($m in $lokal, $roaming, (Join-Path $vencord "dist")) {
        for ($i = 0; $i -lt 5 -and (Test-Path $m); $i++) {
            Remove-Item $m -Recurse -Force -ErrorAction SilentlyContinue
            if (Test-Path $m) { Start-Sleep -Seconds 2; Stopp-Discord }
        }
        if (Test-Path $m) { Skriv "  Fikk ikke slettet $m (start PC-en på nytt og kjør igjen)" Red }
    }
    Skriv "Installerer Discord på nytt..."
    $installert = $false
    if (Get-Command winget -ErrorAction SilentlyContinue) {
        winget install --id Discord.Discord -e --silent --force --accept-package-agreements --accept-source-agreements --disable-interactivity
        $installert = Test-Path $updateExe
    }
    if (-not $installert) {
        $exe = Join-Path $env:TEMP "DiscordSetup.exe"
        Invoke-WebRequest "https://discord.com/api/downloads/distributions/app/installers/latest?channel=stable&platform=win&arch=x64" -OutFile $exe -UseBasicParsing
        Start-Process $exe -ArgumentList "-s" -Wait
        Remove-Item $exe -ErrorAction SilentlyContinue
    }
    if (-not (Test-Path $updateExe)) {
        Skriv "Klarte ikke å installere Discord. Last ned fra discord.com og kjør dette igjen." Red
        Read-Host "`nTrykk Enter for å lukke"; exit 1
    }
    if (-not (Get-Process Discord -ErrorAction SilentlyContinue)) { Start-Discord }
    Skriv "Discord laster ned resten av seg selv nå. IKKE lukk den." Yellow
    $ok = Vent-PaDiscord 300
    if (-not $ok) {
        Skriv "Discord kom ikke opp på 5 min. Sjekk internett/antivirus, start PC-en på nytt og kjør dette igjen." Red
        Read-Host "`nTrykk Enter for å lukke"; exit 1
    }
    Skriv "Discord er installert og virker. Logg inn igjen." Green
}

# ---------- 3) Vencord + Jarvis-temaet igjen ----------
if (-not $UtenTema) {
    $tema = Join-Path $PSScriptRoot "Installer-Discord-Jarvis.ps1"
    if (Test-Path $tema) {
        Tittel "3) Jarvis-temaet igjen"
        & powershell -NoProfile -ExecutionPolicy Bypass -File $tema -IkkeSporr
        if (Vent-PaDiscord 120) {
            Skriv "Discord virker med Jarvis-temaet." Green
        } else {
            Skriv "Discord hang med Vencord. Tar Vencord ut igjen, så du har vanlig Discord." Yellow
            Stopp-Discord
            Fjern-Vencord
            Start-Discord
            if (Vent-PaDiscord 120) { Skriv "Vanlig Discord virker. Vencord ser ut til å ikke virke med denne Discord-versjonen akkurat nå; prøv temaet igjen om noen dager." Yellow }
            else { Skriv "Discord henger fortsatt. Kjør dette skriptet én gang til (da blir det full reinstallering)." Red }
        }
    } else {
        Skriv "Fant ikke Installer-Discord-Jarvis.ps1 ved siden av, så temaet blir ikke lagt inn igjen." Yellow
    }
}

Remove-Item $merke -ErrorAction SilentlyContinue
Skriv "`nFerdig." Green
Read-Host "Trykk Enter for å lukke"
