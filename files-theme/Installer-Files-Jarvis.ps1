# Files (files.community) med Jarvis-stil (Privat Desktop)
# 1) Installerer Files med winget (hopper over hvis den finnes)
# 2) Gir Files Jarvis-farger + et HUD-bakgrunnsbilde i Files sin egen innstillingsfil
#    (tar kopi av den gamle først, så Angre-Files-Jarvis kan sette alt tilbake)
# 3) Åpner Files, så du kan slå på "standard filbehandler" med ett klikk (Files sin egen bryter)
# Kjør:  dobbeltklikk Installer-Files-Jarvis.bat
# Trenger ikke administrator. Ingenting starter av seg selv når PC-en slås på.
param(
    [switch]$IkkeSporr   # brukes av installasjonsskriptet: ikke vent på Enter til slutt
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$utf8 = New-Object System.Text.UTF8Encoding $false
function Skriv($t, $farge = "Gray") { Write-Host $t -ForegroundColor $farge }
function Slutt($kode) {
    if (-not $IkkeSporr) { Read-Host "`nTrykk Enter for å lukke" | Out-Null }
    exit $kode
}

# Kjør et program og vent, men aldri lenger enn $sek sekunder.
function KjorOgVent($fil, $argumenter, $sek) {
    $p = Start-Process $fil -ArgumentList $argumenter -PassThru -NoNewWindow
    $null = $p.Handle
    if (-not $p.WaitForExit($sek * 1000)) {
        Skriv "  Tok for lang tid ($sek s), går videre." Yellow
        try { $p.Kill() } catch {}
        return -1
    }
    return $p.ExitCode
}

function Finn-Files {
    Get-AppxPackage -ErrorAction SilentlyContinue |
        Where-Object { -not $_.IsFramework -and $_.InstallLocation -and
            ($_.Name -match '^(Files|FilesStable|FilesPreview|49306atecsolution\.FilesUWP)$' -or
             ($_.Name -like '*Files*' -and (Test-Path (Join-Path $_.InstallLocation 'Files.exe')))) } |
        Sort-Object { if ($_.Name -match 'Preview') { 1 } else { 0 } } |
        Select-Object -First 1
}

function Stopp-Files {
    $p = Get-Process -Name Files, Files.App.Server -ErrorAction SilentlyContinue
    if ($p) {
        Skriv "Lukker Files..."
        $p | Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Seconds 2
    }
}

# ---- Jarvis-fargen -> Files-farger (samme tabell som Privat Desktop, borders/files.rs) ----
function HslTilRgb([double]$h, [double]$s, [double]$l) {
    $h = ((($h % 360) + 360) % 360) / 360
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
    $R = { param($x) [math]::Round($x * 255, [MidpointRounding]::AwayFromZero) }
    return @((& $R (& $f ($h + 1 / 3))), (& $R (& $f $h)), (& $R (& $f ($h - 1 / 3))))
}

function HueOgMetning([string]$hex) {
    $r = [Convert]::ToInt32($hex.Substring(1, 2), 16) / 255
    $g = [Convert]::ToInt32($hex.Substring(3, 2), 16) / 255
    $b = [Convert]::ToInt32($hex.Substring(5, 2), 16) / 255
    $max = [math]::Max($r, [math]::Max($g, $b)); $min = [math]::Min($r, [math]::Min($g, $b))
    if ($max -eq $min) { return @(0, 0) }
    $d = $max - $min; $l = ($max + $min) / 2
    $s = if ($l -gt 0.5) { $d / (2 - $max - $min) } else { $d / ($max + $min) }
    if ($max -eq $r) { $h = ($g - $b) / $d + $(if ($g -lt $b) { 6 } else { 0 }) }
    elseif ($max -eq $g) { $h = ($b - $r) / $d + 2 }
    else { $h = ($r - $g) / $d + 4 }
    return @(($h * 60), $(if ($s -lt 0.25) { $s } else { 1 }))
}

function Lag-Farger([string]$hex) {
    $hs = HueOgMetning $hex
    $tabell = @(
        @("AppThemeBackgroundColor", 0xff, 0.45, 0.035),
        @("AppThemeAddressBarBackgroundColor", 0xd9, 0.40, 0.075),
        @("AppThemeToolbarBackgroundColor", 0xb3, 0.40, 0.065),
        @("AppThemeSidebarBackgroundColor", 0xb3, 0.40, 0.055),
        @("AppThemeFileAreaBackgroundColor", 0x80, 0.35, 0.040),
        @("AppThemeInfoPaneBackgroundColor", 0xb3, 0.40, 0.055)
    )
    $ut = [ordered]@{}
    foreach ($t in $tabell) {
        $c = HslTilRgb $hs[0] ($t[2] * $hs[1]) $t[3]
        $ut[$t[0]] = "#{0:X2}{1:X2}{2:X2}{3:X2}" -f [int]$t[1], [int]$c[0], [int]$c[1], [int]$c[2]
    }
    return $ut
}

# ---- HUD-bakgrunnsbilde (gjennomsiktig PNG i Jarvis-fargen) ----
function Lag-Bilde([string]$hex, [string]$fil) {
    Add-Type -AssemblyName System.Drawing
    $r = [Convert]::ToInt32($hex.Substring(1, 2), 16)
    $g = [Convert]::ToInt32($hex.Substring(3, 2), 16)
    $b = [Convert]::ToInt32($hex.Substring(5, 2), 16)
    $F = { param($a) [System.Drawing.Color]::FromArgb([int]$a, $r, $g, $b) }
    $W = 1920; $H = 1080
    $bmp = New-Object System.Drawing.Bitmap $W, $H, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $gr = [System.Drawing.Graphics]::FromImage($bmp)
    $gr.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $gr.Clear([System.Drawing.Color]::Transparent)
    try {
        $pen = New-Object System.Drawing.Pen (& $F 13), 1
        for ($x = 0; $x -lt $W; $x += 48) { $gr.DrawLine($pen, $x, 0, $x, $H) }
        for ($y = 0; $y -lt $H; $y += 48) { $gr.DrawLine($pen, 0, $y, $W, $y) }
        # Glød oppe og nede
        $top = New-Object System.Drawing.Rectangle 0, 0, $W, 140
        $br = New-Object System.Drawing.Drawing2D.LinearGradientBrush $top, (& $F 55), (& $F 0), 90
        $gr.FillRectangle($br, $top)
        $bun = New-Object System.Drawing.Rectangle 0, ($H - 140), $W, 140
        $br2 = New-Object System.Drawing.Drawing2D.LinearGradientBrush $bun, (& $F 0), (& $F 33), 90
        $gr.FillRectangle($br2, $bun)
        $gr.DrawLine((New-Object System.Drawing.Pen (& $F 200), 2), 0, 0, $W, 0)
        $gr.DrawLine((New-Object System.Drawing.Pen (& $F 140), 1), 0, ($H - 1), $W, ($H - 1))
        # Hjørner
        $hp = New-Object System.Drawing.Pen (& $F 190), 3
        $m = 15; $l = 90
        foreach ($c in @(@($m, $m, 1, 1), @(($W - $m), $m, -1, 1), @($m, ($H - $m), 1, -1), @(($W - $m), ($H - $m), -1, -1))) {
            $gr.DrawLine($hp, $c[0], $c[1], ($c[0] + $c[2] * $l), $c[1])
            $gr.DrawLine($hp, $c[0], $c[1], $c[0], ($c[1] + $c[3] * $l))
        }
        # Sikte nede til høyre
        $ox = 1480; $oy = 700
        foreach ($s in @(@(300, 40, 2), @(240, 22, 1), @(170, 16, 1))) {
            $p = New-Object System.Drawing.Pen (& $F $s[1]), $s[2]
            $gr.DrawEllipse($p, ($ox - $s[0]), ($oy - $s[0]), (2 * $s[0]), (2 * $s[0]))
        }
        for ($i = 0; $i -lt 72; $i++) {
            $v = $i / 72 * 2 * [math]::PI
            $lang = if ($i % 6 -eq 0) { 26 } else { 10 }
            $p = New-Object System.Drawing.Pen (& $F $(if ($i % 6 -eq 0) { 60 } else { 30 })), 1
            $gr.DrawLine($p, ($ox + 306 * [math]::Cos($v)), ($oy + 306 * [math]::Sin($v)), ($ox + (306 + $lang) * [math]::Cos($v)), ($oy + (306 + $lang) * [math]::Sin($v)))
        }
        $bmp.Save($fil, [System.Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $gr.Dispose(); $bmp.Dispose()
    }
}

# ===========================================================================
Skriv "`n=== Files med Jarvis-stil ===" Cyan

# 1) Installer Files
$pkg = Finn-Files
if ($pkg) {
    Skriv "Files er allerede installert ($($pkg.Version))." Green
} else {
    if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
        Skriv "winget mangler. Installer 'App Installer' fra Microsoft Store og prøv igjen." Red
        Slutt 1
    }
    Skriv "Installerer Files (kan ta et par minutter)..."
    $null = KjorOgVent "winget" "install --id FilesCommunity.Files -e --source winget --silent --accept-package-agreements --accept-source-agreements" 600
    $pkg = Finn-Files
    if (-not $pkg) {
        Skriv "Prøver Microsoft Store-versjonen i stedet..."
        $null = KjorOgVent "winget" "install --id 9NGHP3DX8HDX -e --source msstore --silent --accept-package-agreements --accept-source-agreements" 600
        $pkg = Finn-Files
    }
    if (-not $pkg) {
        Skriv "Klarte ikke å installere Files. Hent den fra https://files.community og kjør dette på nytt." Red
        Slutt 1
    }
    Skriv "Files er installert." Green
}

# 2) Jarvis-stil i Files sin innstillingsfil
$mappe = Join-Path $env:LOCALAPPDATA "PrivatDesktop\Files-Jarvis"
Remove-Item (Join-Path $env:LOCALAPPDATA "PrivatDesktop\Files-Jarvis.av") -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $mappe | Out-Null
$innstMappe = Join-Path $env:LOCALAPPDATA "Packages\$($pkg.PackageFamilyName)\LocalState\settings"
$innstFil = Join-Path $innstMappe "user_settings.json"

Stopp-Files   # Files skriver over fila hvis den er åpen

# Kopi av den gamle fila (bare første gang, så Angre får det opprinnelige)
$kopi = Join-Path $mappe "user_settings.original.json"
$ingen = Join-Path $mappe "user_settings.fantes-ikke"
if (-not (Test-Path $kopi) -and -not (Test-Path $ingen)) {
    if (Test-Path $innstFil) { Copy-Item $innstFil $kopi -Force }
    else { [IO.File]::WriteAllText($ingen, "Files hadde ingen innstillingsfil før Jarvis-stilen.", $utf8) }
}

$farge = "#ff3347"
$appInnst = Join-Path $env:APPDATA "com.privatdesktop.app\settings.json"
if (Test-Path $appInnst) {
    try { $a = (Get-Content $appInnst -Raw | ConvertFrom-Json).accent; if ($a -match '^#[0-9a-fA-F]{6}$') { $farge = $a.ToLower() } } catch {}
}

$bilde = Join-Path $mappe ("bakgrunn-" + $farge.TrimStart('#') + ".png")
try {
    Get-ChildItem $mappe -Filter "bakgrunn-*.png" | Where-Object { $_.FullName -ne $bilde } | Remove-Item -Force -ErrorAction SilentlyContinue
    if (-not (Test-Path $bilde)) { Lag-Bilde $farge $bilde }
} catch {
    Skriv "  Fikk ikke laget HUD-bildet ($($_.Exception.Message)). Fargene settes likevel." Yellow
    $bilde = $null
}

$json = [ordered]@{}
if (Test-Path $innstFil) {
    try {
        $gammel = Get-Content $innstFil -Raw -Encoding UTF8 | ConvertFrom-Json
        foreach ($p in $gammel.PSObject.Properties) { $json[$p.Name] = $p.Value }
    } catch {
        Skriv "  Innstillingsfila til Files kunne ikke leses, lager en ny (kopien er tatt vare på)." Yellow
    }
}
foreach ($kv in (Lag-Farger $farge).GetEnumerator()) { $json[$kv.Key] = $kv.Value }
if ($bilde) { $json["AppThemeBackgroundImageSource"] = $bilde }
New-Item -ItemType Directory -Force $innstMappe | Out-Null
[IO.File]::WriteAllText($innstFil, (New-Object PSObject -Property $json | ConvertTo-Json -Depth 50), $utf8)
# Privat Desktop finner Files via denne fila og holder fargen oppdatert.
[IO.File]::WriteAllText((Join-Path $mappe "sti.txt"), $innstFil, $utf8)
Skriv "Jarvis-stil lagt inn (farge $farge)." Green

# 3) Åpne Files og vis hvordan den blir standard
$appId = "App"
try { $appId = (Get-AppxPackageManifest $pkg).Package.Applications.Application | Select-Object -First 1 -ExpandProperty Id } catch {}
try { Start-Process "shell:AppsFolder\$($pkg.PackageFamilyName)!$appId" } catch { Skriv "  Fant ikke Files i Start-menyen. Åpne den selv." Yellow }

Skriv "`nSiste steg (ett klikk i Files):" Cyan
Skriv "  Files åpnes nå. Trykk tannhjulet (Innstillinger) > Avansert >"
Skriv "  slå på 'Angi Files som standard filbehandler' (Set Files as the default file manager)."
Skriv "  Da åpner Win+E og mapper seg i Files."
Skriv "`nEr teksten mørk og vanskelig å lese: Innstillinger > Utseende > Tema > Mørk." Gray
Skriv "Bytter du Jarvis-farge i Privat Desktop, får Files den nye fargen når Files-vinduene er lukket."
Skriv "Angre alt: dobbeltklikk Angre-Files-Jarvis.bat." Gray
Slutt 0
