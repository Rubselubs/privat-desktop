# Jarvis-tema for Steam (Privat Desktop)
# 1) Installerer Millennium (gratis tillegg som lar Steam bruke temaer), hvis det mangler
# 2) Henter SpaceTheme (grunnlaget) og legger Jarvis-laget oppå
# 3) Setter Jarvis som aktivt tema
# Kjør:  powershell -ExecutionPolicy Bypass -File Installer-Steam-Jarvis.ps1
# Uoffisielt: en Steam-oppdatering kan av og til ødelegge utseendet til Millennium er oppdatert.
# Rører ikke spill, så ingen fare for VAC-ban.
param(
    [switch]$IkkeSporr   # brukes av installasjonsskriptet: ikke vent på Enter til slutt
)

$ErrorActionPreference = "Stop"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$ProgressPreference = "SilentlyContinue"
$utf8 = New-Object System.Text.UTF8Encoding $false

function Skriv($t, $farge = "Gray") { Write-Host $t -ForegroundColor $farge }

function Finn-Steam {
    foreach ($k in "HKCU:\Software\Valve\Steam", "HKLM:\SOFTWARE\WOW6432Node\Valve\Steam") {
        try {
            $p = (Get-ItemProperty $k -ErrorAction Stop)
            $v = if ($p.SteamPath) { $p.SteamPath } else { $p.InstallPath }
            if ($v -and (Test-Path (Join-Path $v "steam.exe"))) { return ($v -replace "/", "\") }
        } catch {}
    }
    $std = "${env:ProgramFiles(x86)}\Steam"
    if (Test-Path "$std\steam.exe") { return $std }
    return $null
}

function Stopp-Steam($steam) {
    if (-not (Get-Process steam -ErrorAction SilentlyContinue)) { return }
    Skriv "Lukker Steam..."
    Start-Process (Join-Path $steam "steam.exe") -ArgumentList "-shutdown" | Out-Null
    for ($i = 0; $i -lt 40 -and (Get-Process steam -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 500 }
    Get-Process steam, steamwebhelper -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 1
}

# Jarvis-fargen -> CSS-variabler (samme regel som Privat Desktop bruker)
function HslTilRgb([double]$h, [double]$s, [double]$l) {
    $h = ((($h % 360) + 360) % 360) / 360
    if ($s -le 0) { $v = [math]::Round($l * 255); return "$v, $v, $v" }
    $q = if ($l -lt 0.5) { $l * (1 + $s) } else { $l + $s - $l * $s }
    $p = 2 * $l - $q
    $f = {
        param($t)
        $t = ($t + 1) % 1
        if ($t -lt 1 / 6) { return $p + ($q - $p) * 6 * $t }
        if ($t -lt 1 / 2) { return $q }
        if ($t -lt 2 / 3) { return $p + ($q - $p) * (2 / 3 - $t) * 6 }
        return $p
    }
    $r = [math]::Round((& $f ($h + 1 / 3)) * 255)
    $g = [math]::Round((& $f $h) * 255)
    $b = [math]::Round((& $f ($h - 1 / 3)) * 255)
    return "$r, $g, $b"
}

function Lag-AccentCss([string]$hex) {
    if ($hex -notmatch '^#[0-9a-fA-F]{6}$') { $hex = "#ff3347" }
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
    # navn, metning (0-1, ganges med js), lyshet (0-1)
    $tabell = @(
        @("--st-accent-1", 1.00, 0.60), @("--st-accent-2", 1.00, 0.70),
        @("--st-background", 0.45, 0.035),
        @("--st-color-1", 0.40, 0.055), @("--st-color-2", 0.35, 0.09),
        @("--st-color-3", 0.40, 0.065), @("--st-color-4", 0.38, 0.075),
        @("--st-color-5", 0.30, 0.13), @("--st-color-6", 0.30, 0.12),
        @("--st-green", 1.00, 0.50), @("--st-green-hover", 1.00, 0.58),
        @("--st-blue", 0.70, 0.38), @("--st-blue-hover", 0.70, 0.45)
    )
    $linjer = foreach ($t in $tabell) { "  $($t[0]): $(HslTilRgb $h ($t[1] * $js) $t[2]) !important;" }
    return @"
/* Skrevet av Privat Desktop. Jarvis-farge: $($hex.ToLower()) */
:root {
  --jh: $($h.ToString("0.0", $ci))deg !important;
  --js: $($js.ToString("0.00", $ci)) !important;
$($linjer -join "`n")
}
"@
}

function Hent-Fil($url, $maal) {
    Invoke-WebRequest -Uri $url -OutFile $maal -UseBasicParsing
}

# ---------------------------------------------------------------------------
Skriv "`n=== Jarvis-tema for Steam ===" Cyan
$steam = Finn-Steam
if (-not $steam) {
    Skriv "Fant ikke Steam. Installer Steam først, og kjør dette på nytt." Red
    if (-not $IkkeSporr) { Read-Host "Trykk Enter for å lukke" }
    exit 1
}
Skriv "Steam: $steam"
$steamVarApen = [bool](Get-Process steam -ErrorAction SilentlyContinue)
$mill = Join-Path $steam "millennium"

# 1) Millennium
$harMillennium = (Test-Path (Join-Path $mill "bin")) -or (Test-Path (Join-Path $mill "config"))
if ($harMillennium) {
    Skriv "Millennium er allerede installert." Green
} else {
    Stopp-Steam $steam
    Skriv "Laster ned Millennium..."
    $exe = Join-Path $env:TEMP "MillenniumInstaller-Windows.exe"
    Hent-Fil "https://github.com/SteamClientHomebrew/Installer/releases/latest/download/MillenniumInstaller-Windows.exe" $exe
    Skriv "Et vindu fra Millennium åpnes nå. Trykk deg gjennom det (Install), og lukk det når det er ferdig." Yellow
    Start-Process $exe -Wait
    Remove-Item $exe -ErrorAction SilentlyContinue
}

# 2) Temaet
Stopp-Steam $steam
$tema = Join-Path $mill "themes\Jarvis"
$tmp = Join-Path $env:TEMP ("jarvis-steam-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force $tmp | Out-Null
try {
    Skriv "Henter SpaceTheme (grunnlaget for Jarvis-temaet)..."
    $zip = Join-Path $tmp "spacetheme.zip"
    Hent-Fil "https://codeload.github.com/SpaceTheme/Steam/zip/refs/heads/main" $zip
    Expand-Archive $zip -DestinationPath (Join-Path $tmp "x") -Force
    $kilde = Get-ChildItem (Join-Path $tmp "x") -Directory | Select-Object -First 1
    if (-not (Test-Path (Join-Path $kilde.FullName "skin.json"))) { throw "SpaceTheme-pakken mangler skin.json" }

    if (Test-Path $tema) { Remove-Item $tema -Recurse -Force }
    New-Item -ItemType Directory -Force $tema | Out-Null
    Copy-Item (Join-Path $kilde.FullName "*") $tema -Recurse -Force

    # Jarvis-laget: fra mappen ved siden av skriptet, ellers fra GitHub
    $jarvis = Join-Path $tema "jarvis"
    New-Item -ItemType Directory -Force $jarvis | Out-Null
    $lokal = if ($PSScriptRoot) { Join-Path $PSScriptRoot "jarvis" } else { "" }
    foreach ($f in "jarvis.css", "hud.css", "jarvis.js", "webkit.css") {
        if ($lokal -and (Test-Path (Join-Path $lokal $f))) {
            Copy-Item (Join-Path $lokal $f) (Join-Path $jarvis $f) -Force
        } else {
            Hent-Fil "https://raw.githubusercontent.com/Rubselubs/privat-desktop/main/steam-theme/jarvis/$f" (Join-Path $jarvis $f)
        }
    }

    # Jarvis-fargen fra Privat Desktop (rød hvis appen ikke er satt opp ennå)
    $farge = "#ff3347"
    $innst = Join-Path $env:APPDATA "com.privatdesktop.app\settings.json"
    if (Test-Path $innst) {
        try { $a = (Get-Content $innst -Raw | ConvertFrom-Json).accent; if ($a) { $farge = $a } } catch {}
    }
    [IO.File]::WriteAllText((Join-Path $jarvis "accent.css"), (Lag-AccentCss $farge), $utf8)

    # skin.json: nytt navn + Jarvis-filene
    $skinFil = Join-Path $tema "skin.json"
    $skin = Get-Content $skinFil -Raw -Encoding UTF8 | ConvertFrom-Json
    $skin.name = "Jarvis (Privat Desktop)"
    $skin.description = "Rød Jarvis-HUD for Steam som følger Jarvis-fargen i Privat Desktop. Bygget på SpaceTheme av SpaceEnergy (MIT)."
    $skin.author = "Privat Desktop + SpaceEnergy"
    $skin.github = [pscustomobject]@{ owner = "Rubselubs"; repo_name = "privat-desktop" }
    $skin.'Steam-WebKit' = "./jarvis/webkit.css"
    $skin.Patches = @($skin.Patches) + @(
        [pscustomobject]@{ MatchRegexString = ".*"; TargetCss = "jarvis/accent.css"; TargetJs = "jarvis/jarvis.js" },
        [pscustomobject]@{ MatchRegexString = ".*"; TargetCss = "jarvis/jarvis.css" },
        [pscustomobject]@{ MatchRegexString = "^Steam$"; TargetCss = "jarvis/hud.css" }
    )
    [IO.File]::WriteAllText($skinFil, ($skin | ConvertTo-Json -Depth 100), $utf8)
    Skriv "Jarvis-temaet er lagt inn i $tema" Green
}
finally {
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}

# 3) Velg Jarvis i Millennium
$cfgMappe = Join-Path $mill "config"
$cfgFil = Join-Path $cfgMappe "config.json"
New-Item -ItemType Directory -Force $cfgMappe | Out-Null
$cfg = $null
if (Test-Path $cfgFil) { try { $cfg = Get-Content $cfgFil -Raw -Encoding UTF8 | ConvertFrom-Json } catch {} }
if (-not $cfg) { $cfg = [pscustomobject]@{} }
if (-not $cfg.PSObject.Properties["themes"]) { $cfg | Add-Member themes ([pscustomobject]@{}) }
if ($cfg.themes.PSObject.Properties["activeTheme"]) { $cfg.themes.activeTheme = "Jarvis" }
else { $cfg.themes | Add-Member activeTheme "Jarvis" }
[IO.File]::WriteAllText($cfgFil, ($cfg | ConvertTo-Json -Depth 100), $utf8)

if ($steamVarApen) {
    Skriv "Starter Steam igjen (nedlastinger fortsetter)..."
    Start-Process (Join-Path $steam "steam.exe")
    Skriv "`nFerdig! Steam er nå i Jarvis-stil." Green
} else {
    Skriv "`nFerdig! Start Steam, så er den i Jarvis-stil." Green
}
Skriv "Bytter du Jarvis-farge i Privat Desktop, følger Steam etter av seg selv."
Skriv "Vil du tilbake til vanlig Steam: Steam -> Millennium -> Themes -> velg Default."
if (-not $IkkeSporr) { Read-Host "`nTrykk Enter for å lukke" }
