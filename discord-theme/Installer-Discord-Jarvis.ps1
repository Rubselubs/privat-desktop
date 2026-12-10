# Jarvis-tema for Discord (Privat Desktop)
# 1) Installerer Vencord (gratis tillegg som lar Discord bruke temaer), hvis det mangler.
#    Har du BetterDiscord fra før, brukes det i stedet (du kan bare ha ett av dem).
# 2) Legger inn Jarvis-temaet (midnight som grunnlag + rød HUD) og skrur det på.
# Kjør:  powershell -ExecutionPolicy Bypass -File Installer-Discord-Jarvis.ps1
# Uoffisielt: Discord sine vilkår tillater ikke endrede klienter. Temaet er bare utseende
# (ingen automatisering), og utestengelse for tema er svært sjelden, men risikoen finnes.
param(
    [switch]$IkkeSporr,      # brukes av installasjonsskriptet: ikke vent på Enter til slutt
    [switch]$BetterDiscord   # bruk BetterDiscord selv om det ikke er installert (du installerer det selv)
)

$ErrorActionPreference = "Stop"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$ProgressPreference = "SilentlyContinue"
$utf8 = New-Object System.Text.UTF8Encoding $false
$temaNavn = "Jarvis.theme.css"

function Skriv($t, $farge = "Gray") { Write-Host $t -ForegroundColor $farge }
function Slutt($kode) { if (-not $IkkeSporr) { Read-Host "`nTrykk Enter for å lukke" }; exit $kode }

$discordMappe = Join-Path $env:LOCALAPPDATA "Discord"
$discordExe = Join-Path $discordMappe "Update.exe"
function Discord-App { Get-ChildItem $discordMappe -Directory -Filter "app-*" -ErrorAction SilentlyContinue | Sort-Object Name | Select-Object -Last 1 }
# Discord er ferdig oppdatert når kjernemodulen finnes. Dreper man Discord før det
# (mens den viser «Starter...»/laster ned moduler), kan den bli hengende for alltid.
function Discord-Kjerne {
    $app = Discord-App
    if (-not $app) { return $false }
    return [bool](Get-ChildItem (Join-Path $app.FullName "modules") -Recurse -Filter "core.asar" -ErrorAction SilentlyContinue | Select-Object -First 1)
}
function Discord-Hovedvindu {
    return [bool](Get-Process Discord -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -and $_.MainWindowTitle -notmatch "Updater" })
}

function Stopp-Discord {
    if (-not (Get-Process Discord -ErrorAction SilentlyContinue)) { return $false }
    Skriv "Lukker Discord..."
    Get-Process Discord -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    for ($i = 0; $i -lt 20 -and (Get-Process Discord -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 500 }
    Start-Sleep -Seconds 1
    return $true
}
function Start-Discord { Start-Process $discordExe -ArgumentList "--processStart", "Discord.exe" }

# Jarvis-fargen (#rrggbb) -> --jh (fargetone) og --js (metning), samme regel som Privat Desktop
function Jarvis-Farge {
    $hex = "#ff3347"
    $innst = Join-Path $env:APPDATA "com.privatdesktop.app\settings.json"
    if (Test-Path $innst) {
        try { $a = (Get-Content $innst -Raw | ConvertFrom-Json).accent; if ($a -match '^#[0-9a-fA-F]{6}$') { $hex = $a } } catch {}
    }
    $r = [Convert]::ToInt32($hex.Substring(1, 2), 16) / 255
    $g = [Convert]::ToInt32($hex.Substring(3, 2), 16) / 255
    $b = [Convert]::ToInt32($hex.Substring(5, 2), 16) / 255
    $max = [math]::Max($r, [math]::Max($g, $b)); $min = [math]::Min($r, [math]::Min($g, $b))
    $l = ($max + $min) / 2; $h = 0; $s = 0
    if ($max -ne $min) {
        $d = $max - $min
        $s = if ($l -gt 0.5) { $d / (2 - $max - $min) } else { $d / ($max + $min) }
        if ($max -eq $r) { $h = ($g - $b) / $d + $(if ($g -lt $b) { 6 } else { 0 }) }
        elseif ($max -eq $g) { $h = ($b - $r) / $d + 2 }
        else { $h = ($r - $g) / $d + 4 }
        $h *= 60
    }
    $js = if ($s -lt 0.25) { $s } else { 1 }
    $ci = [Globalization.CultureInfo]::InvariantCulture
    return @{ hex = $hex.ToLower(); jh = $h.ToString("0.0", $ci) + "deg"; js = $js.ToString("0.00", $ci) }
}

function Lag-Tema {
    $lokal = if ($PSScriptRoot) { Join-Path $PSScriptRoot $temaNavn } else { "" }
    if ($lokal -and (Test-Path $lokal)) { $css = [IO.File]::ReadAllText($lokal) }
    else {
        Skriv "Henter temaet fra GitHub..."
        $css = (Invoke-WebRequest "https://raw.githubusercontent.com/Rubselubs/privat-desktop/main/discord-theme/$temaNavn" -UseBasicParsing).Content
    }
    $f = Jarvis-Farge
    $css = ([regex]'--jh:[^;]*;').Replace($css, "--jh: $($f.jh);", 1)
    $css = ([regex]'--js:[^;]*;').Replace($css, "--js: $($f.js);", 1)
    Skriv "Jarvis-farge: $($f.hex)"
    return $css
}

# ---------------------------------------------------------------------------
Skriv "`n=== Jarvis-tema for Discord ===" Cyan
if (-not (Test-Path $discordExe)) {
    Skriv "Fant ikke Discord. Installer Discord først, og kjør dette på nytt." Red
    Slutt 1
}

# Rett etter ny installasjon laster Discord ned resten av seg selv første gang den starter.
# Vent til den er HELT ferdig (hovedvinduet er oppe), ellers kan den bli ødelagt når vi lukker den.
$venterPaUpdater = (Get-Process Discord -ErrorAction SilentlyContinue) -and -not (Discord-Hovedvindu)
if (-not (Discord-Kjerne) -or $venterPaUpdater) {
    Skriv "Discord gjør seg ferdig. Venter til hovedvinduet er oppe (opptil 5 min, logg gjerne inn imens)..." Yellow
    if (-not (Get-Process Discord -ErrorAction SilentlyContinue)) { Start-Discord }
    for ($i = 0; $i -lt 300 -and -not ((Discord-Kjerne) -and (Discord-Hovedvindu)); $i++) { Start-Sleep -Seconds 1 }
    if (-not ((Discord-Kjerne) -and (Discord-Hovedvindu))) {
        Skriv "Discord ble ikke ferdig. Kjør Reparer-Discord.bat, eller start Discord selv og kjør dette på nytt når den er oppe." Red
        Slutt 1
    }
    Skriv "Discord er klar." Green
    Start-Sleep -Seconds 8
}

$bdMappe = Join-Path $env:APPDATA "BetterDiscord"
$brukBD = $BetterDiscord -or (Test-Path (Join-Path $bdMappe "data"))

if ($brukBD) {
    # ---------- BetterDiscord ----------
    Skriv "Bruker BetterDiscord (fant det på PC-en)." Green
    $varApen = Stopp-Discord
    $temaer = Join-Path $bdMappe "themes"
    New-Item -ItemType Directory -Force $temaer | Out-Null
    [IO.File]::WriteAllText((Join-Path $temaer $temaNavn), (Lag-Tema), $utf8)
    foreach ($kanal in "stable", "canary", "ptb") {
        $dataMappe = Join-Path $bdMappe "data\$kanal"
        if ($kanal -ne "stable" -and -not (Test-Path $dataMappe)) { continue }
        New-Item -ItemType Directory -Force $dataMappe | Out-Null
        $fil = Join-Path $dataMappe "themes.json"
        $p = $null
        if (Test-Path $fil) { try { $p = Get-Content $fil -Raw -Encoding UTF8 | ConvertFrom-Json } catch {} }
        if (-not $p) { $p = [pscustomobject]@{} }
        if ($p.PSObject.Properties["Jarvis"]) { $p.Jarvis = $true } else { $p | Add-Member Jarvis $true }
        [IO.File]::WriteAllText($fil, ($p | ConvertTo-Json -Depth 20), $utf8)
    }
    $tilbake = "Discord -> Innstillinger -> Themes (BetterDiscord) -> skru av Jarvis."
} else {
    # ---------- Vencord ----------
    $vcMappe = Join-Path $env:APPDATA "Vencord"
    $app = Discord-App
    $patchet = Test-Path (Join-Path $app.FullName "resources\_app.asar")
    if ($patchet) {
        Skriv "Vencord er allerede installert." Green
    } else {
        Skriv "Laster ned Vencord..."
        $exe = Join-Path $env:TEMP "VencordInstallerCli.exe"
        Invoke-WebRequest "https://github.com/Vencord/Installer/releases/latest/download/VencordInstallerCli.exe" -OutFile $exe -UseBasicParsing
        Stopp-Discord | Out-Null
        Skriv "Installerer Vencord i Discord..."
        $p = Start-Process $exe -ArgumentList "-install", "-branch", "auto" -Wait -PassThru -NoNewWindow
        Remove-Item $exe -ErrorAction SilentlyContinue
        if ($p.ExitCode -ne 0) { Skriv "Vencord-installasjonen feilet (kode $($p.ExitCode))." Red; Slutt 1 }
        Start-Sleep -Seconds 2
    }
    $varApen = Stopp-Discord
    $temaer = Join-Path $vcMappe "themes"
    $innstMappe = Join-Path $vcMappe "settings"
    New-Item -ItemType Directory -Force $temaer, $innstMappe | Out-Null
    [IO.File]::WriteAllText((Join-Path $temaer $temaNavn), (Lag-Tema), $utf8)

    # Skru på temaet i Vencord sine innstillinger
    $fil = Join-Path $innstMappe "settings.json"
    $v = $null
    if (Test-Path $fil) { try { $v = Get-Content $fil -Raw -Encoding UTF8 | ConvertFrom-Json } catch {} }
    if (-not $v) { $v = [pscustomobject]@{} }
    $liste = @()
    if ($v.PSObject.Properties["enabledThemes"]) { $liste = @($v.enabledThemes | Where-Object { $_ }) }
    if ($liste -notcontains $temaNavn) { $liste += $temaNavn }
    if ($v.PSObject.Properties["enabledThemes"]) { $v.enabledThemes = $liste } else { $v | Add-Member enabledThemes $liste }
    [IO.File]::WriteAllText($fil, (ConvertTo-Json $v -Depth 100), $utf8)
    $tilbake = "Discord -> Innstillinger -> Vencord -> Themes -> skru av Jarvis."
}

Skriv "Jarvis-temaet er lagt inn i $temaer" Green
Skriv "Starter Discord..."
Start-Discord
Skriv "`nFerdig! Discord er nå i Jarvis-stil." Green
Skriv "Bytter du Jarvis-farge i Privat Desktop, følger Discord etter av seg selv."
Skriv "Forsvinner temaet etter en Discord-oppdatering: kjør dette skriptet på nytt."
Skriv "Vil du tilbake til vanlig Discord: $tilbake"
Slutt 0
