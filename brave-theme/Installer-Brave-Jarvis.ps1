# Jarvis-tema for Brave, YouTube Music og Google Docs (Privat Desktop)
# 1) "Tema": farger på faner, adressefelt og verktøylinje i Brave (et vanlig nettlesertema).
# 2) "Stil": en liten utvidelse som gir YouTube Music og rammen rundt Google Docs Jarvis-utseende
#    (gjelder også app-vinduene for YT Music og Docs). Dokumentsiden i Docs er som før.
# Begge følger Jarvis-fargen fra Privat Desktop. Bare utseende, ingen automatisering.
# Kjør:  powershell -ExecutionPolicy Bypass -File Installer-Brave-Jarvis.ps1
param(
    [switch]$IkkeSporr   # brukes av installasjonsskriptet: ikke vent på Enter til slutt
)

$ErrorActionPreference = "Stop"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$ProgressPreference = "SilentlyContinue"
$utf8 = New-Object System.Text.UTF8Encoding $false
$ci = [Globalization.CultureInfo]::InvariantCulture

function Skriv($t, $farge = "Gray") { Write-Host $t -ForegroundColor $farge }
function Slutt($kode) { if (-not $IkkeSporr) { Read-Host "`nTrykk Enter for å lukke" }; exit $kode }

$mal = Join-Path $env:LOCALAPPDATA "PrivatDesktop\Brave-Jarvis"
$temaMappe = Join-Path $mal "Tema"
$stilMappe = Join-Path $mal "Stil"
$stilFiler = "manifest.json", "bakgrunn.js", "jarvis.js", "ytmusic-base.css", "ytmusic.css", "docs.css", "LICENSE-catppuccin.txt"
$github = "https://raw.githubusercontent.com/Rubselubs/privat-desktop/main/brave-theme/stil"

$braveExe = @($env:LOCALAPPDATA, $env:ProgramFiles, ${env:ProgramFiles(x86)}) | Where-Object { $_ } |
    ForEach-Object { Join-Path $_ "BraveSoftware\Brave-Browser\Application\brave.exe" } |
    Where-Object { Test-Path $_ } | Select-Object -First 1
$braveData = Join-Path $env:LOCALAPPDATA "BraveSoftware\Brave-Browser\User Data"

# Jarvis-fargen (#rrggbb) -> fargetone h og metning js, samme regel som Privat Desktop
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
    return @{ hex = $hex.ToLower(); h = [math]::Round($h, 1); js = [math]::Round($js, 2) }
}

function Hsl-Rgb($h, $s, $l) {
    $h = (($h % 360) + 360) % 360 / 360
    if ($s -le 0) { $v = [int][math]::Round($l * 255); return "[$v, $v, $v]" }
    $q = if ($l -lt 0.5) { $l * (1 + $s) } else { $l + $s - $l * $s }
    $p = 2 * $l - $q
    $f = {
        param($t)
        $t = ($t + 1) % 1
        if ($t -lt 1 / 6) { $p + ($q - $p) * 6 * $t }
        elseif ($t -lt 0.5) { $q }
        elseif ($t -lt 2 / 3) { $p + ($q - $p) * (2 / 3 - $t) * 6 }
        else { $p }
    }
    $c = { param($x) [int][math]::Round($x * 255) }
    return "[$(& $c (& $f ($h + 1/3))), $(& $c (& $f $h)), $(& $c (& $f ($h - 1/3)))]"
}

# Samme tabell som Privat Desktop (borders/brave.rs): navn, metning (x js), lyshet
$temaFarger = @(
    @("frame", 0.45, 0.06), @("frame_inactive", 0.30, 0.045),
    @("frame_incognito", 0.20, 0.05), @("frame_incognito_inactive", 0.15, 0.04),
    @("background_tab", 0.40, 0.075), @("background_tab_inactive", 0.30, 0.06),
    @("toolbar", 0.42, 0.10), @("toolbar_text", 1.00, 0.92), @("toolbar_button_icon", 1.00, 0.66),
    @("tab_text", 1.00, 0.95), @("tab_background_text", 0.35, 0.70), @("tab_background_text_inactive", 0.25, 0.55),
    @("bookmark_text", 0.50, 0.86), @("omnibox_background", 0.45, 0.05), @("omnibox_text", 1.00, 0.94),
    @("ntp_background", 0.45, 0.05), @("ntp_text", 1.00, 0.94), @("ntp_link", 1.00, 0.65)
)
function Lag-TemaManifest($f) {
    $linjer = foreach ($t in $temaFarger) { "      `"$($t[0])`": $(Hsl-Rgb $f.h ($t[1] * $f.js) $t[2])" }
    return @"
{
  "manifest_version": 3,
  "name": "Jarvis (Privat Desktop)",
  "version": "1.0.0",
  "description": "Jarvis-farger fra Privat Desktop. Farge: $($f.hex)",
  "theme": {
    "images": { "theme_ntp_background": "images/ntp.jpg" },
    "properties": { "ntp_background_alignment": "center", "ntp_background_repeat": "no-repeat" },
    "colors": {
$($linjer -join ",`n")
    }
  }
}
"@
}

# Vinduet skal aldri bare forsvinne: vis feilen og vent på Enter
trap {
    Skriv "`nNoe gikk galt: $($_.Exception.Message)" Red
    Skriv "(linje $($_.InvocationInfo.ScriptLineNumber))" DarkGray
    Slutt 1
}

# ---------------------------------------------------------------------------
Skriv "`n=== Jarvis-tema for Brave, YouTube Music og Google Docs ===" Cyan
if (-not $braveExe) {
    Skriv "Fant ikke Brave. Installer Brave først, og kjør dette på nytt." Red
    Slutt 1
}

New-Item -ItemType Directory -Force $temaMappe, $stilMappe | Out-Null

# Stil-utvidelsen: ta filene ved siden av skriptet, ellers fra GitHub
$lokal = if ($PSScriptRoot) { Join-Path $PSScriptRoot "stil" } else { "" }
foreach ($fil in $stilFiler) {
    $mal2 = Join-Path $stilMappe $fil
    if ($lokal -and (Test-Path (Join-Path $lokal $fil))) { Copy-Item (Join-Path $lokal $fil) $mal2 -Force }
    else {
        if ($fil -eq $stilFiler[0]) { Skriv "Henter filene fra GitHub..." }
        Invoke-WebRequest "$github/$fil" -OutFile $mal2 -UseBasicParsing
    }
}

# Bakgrunnsbildet på ny fane (fokus-bildet fra Privat Desktop)
$bilde = if ($PSScriptRoot) { Join-Path $PSScriptRoot "ntp.jpg" } else { "" }
New-Item -ItemType Directory -Force (Join-Path $temaMappe "images") | Out-Null
if ($bilde -and (Test-Path $bilde)) { Copy-Item $bilde (Join-Path $temaMappe "images\ntp.jpg") -Force }
else { Invoke-WebRequest "https://raw.githubusercontent.com/Rubselubs/privat-desktop/main/brave-theme/ntp.jpg" -OutFile (Join-Path $temaMappe "images\ntp.jpg") -UseBasicParsing }

$f = Jarvis-Farge
Skriv "Jarvis-farge: $($f.hex)"
$accent = '{"hex": "' + $f.hex + '", "jh": ' + $f.h.ToString("0.0", $ci) + ', "js": ' + $f.js.ToString("0.00", $ci) + '}'
[IO.File]::WriteAllText((Join-Path $stilMappe "accent.json"), $accent, $utf8)

# Fanene i Brave er alltid Jarvis-røde; bare YT Music/Docs følger fargen
$manifest = Lag-TemaManifest @{ hex = "#ff3347"; h = 354.1; js = 1.0 }
$temaFil = Join-Path $temaMappe "manifest.json"
$gammel = if (Test-Path $temaFil) { [IO.File]::ReadAllText($temaFil) } else { "" }
if ($gammel -ne $manifest) {
    [IO.File]::WriteAllText($temaFil, $manifest, $utf8)
    # Brave lagrer temaet ferdig bygget her; slettes, så nye farger brukes ved neste start
    Remove-Item (Join-Path $temaMappe "Cached Theme.pak") -Force -ErrorAction SilentlyContinue
}
foreach ($m in $temaMappe, $stilMappe) {
    if (-not (Test-Path (Join-Path $m "manifest.json"))) { throw "Mappa $m ble ikke laget riktig. Kjør skriptet på nytt." }
}
Skriv "Filene ligger i $mal (mappene Tema og Stil)" Green

# Er de lastet inn i Brave fra før?
$innlest = ""
foreach ($p in Get-ChildItem $braveData -Directory -ErrorAction SilentlyContinue | Where-Object { $_.Name -eq "Default" -or $_.Name -like "Profile *" }) {
    foreach ($navn in "Secure Preferences", "Preferences") {
        $pf = Join-Path $p.FullName $navn
        if (Test-Path $pf) { try { $innlest += [IO.File]::ReadAllText($pf) } catch {} }
    }
}
$harTema = $innlest.Contains('Brave-Jarvis\\Tema')
$harStil = $innlest.Contains('Brave-Jarvis\\Stil')

if ($harTema -and $harStil) {
    Skriv "`nFerdig! Begge er allerede lastet inn i Brave, og er nå oppdatert." Green
    if ($gammel -ne $manifest -and (Get-Process brave -ErrorAction SilentlyContinue)) {
        Skriv "Start Brave på nytt for å få røde faner." Yellow
    }
    Slutt 0
}

# Brave lar ikke skript legge inn utvidelser selv. Det tar under ett minutt for hånd:
Set-Clipboard -Value $mal
Start-Process $braveExe -ArgumentList "brave://extensions"
Start-Process explorer.exe $mal
Skriv "`nNå gjør du dette i Brave (siden brave://extensions er åpnet for deg):" Yellow
Skriv "  1. Skru på 'Utviklermodus' / 'Developer mode' oppe til høyre."
Skriv "  2. Klikk 'Last inn upakket' / 'Load unpacked'."
Skriv "     Lim inn stien med Ctrl+V i adressefeltet øverst i vinduet (den er kopiert), trykk Enter."
$steg = 3
if (-not $harTema) { Skriv "  $steg. Velg mappa 'Tema' og klikk 'Velg mappe'. Fanene blir Jarvis-farget med en gang."; $steg++ }
if (-not $harStil) {
    if (-not $harTema) { Skriv "  $steg. Klikk 'Last inn upakket' en gang til, og velg mappa 'Stil'." } else { Skriv "  $steg. Velg mappa 'Stil' og klikk 'Velg mappe'." }
    $steg++
    Skriv "  $steg. Last inn YouTube Music og Google Docs på nytt (F5)."
}
Skriv "`nMappa ligger her: $mal"
Skriv "Ikke flytt eller slett den: Brave leser temaet derfra hver gang."
Skriv "Bytter du Jarvis-farge i Privat Desktop, følger YT Music og Docs etter av seg selv."
Skriv "Tilbake til vanlig: brave://extensions -> fjern 'Jarvis', og Innstillinger -> Utseende -> Tilbakestill tema."
Slutt 0
