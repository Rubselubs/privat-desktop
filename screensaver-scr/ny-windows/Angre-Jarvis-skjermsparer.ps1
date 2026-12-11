# Angre Jarvis-skjermsparer: får tilbake Windows-skjermsparer-innstillingene du hadde før.
# Kjør:  dobbeltklikk Angre-Jarvis-skjermsparer.bat   (trenger ikke administrator)

$ErrorActionPreference = "Continue"
function Skriv($t, $farge = "Gray") { Write-Host $t -ForegroundColor $farge }

Skriv "`n=== Angre Jarvis-skjermsparer ===" Cyan
$mappe = Join-Path $env:LOCALAPPDATA "PrivatDesktop\Skjermsparer"
$backup = Join-Path $mappe "for-jarvis.json"
$reg = "HKCU:\Control Panel\Desktop"

Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "*JarvisSkjermsparer*" } | Stop-Process -Force -ErrorAction SilentlyContinue

$naa = (Get-ItemProperty $reg)."SCRNSAVE.EXE"
if ($naa -and $naa -notmatch '(?i)jarvis') {
    Skriv "Windows bruker en annen skjermsparer nå ($naa). Lar den være."
} elseif (Test-Path $backup) {
    $g = Get-Content $backup -Raw | ConvertFrom-Json
    foreach ($navn in "SCRNSAVE.EXE", "ScreenSaveActive", "ScreenSaveTimeOut") {
        $v = $g.$navn
        if ($null -eq $v -or $v -eq "") { Remove-ItemProperty $reg -Name $navn -ErrorAction SilentlyContinue }
        else { Set-ItemProperty $reg -Name $navn -Value ([string]$v) }
    }
    Skriv "Gamle innstillinger er tilbake." Green
} else {
    Remove-ItemProperty $reg -Name "SCRNSAVE.EXE" -ErrorAction SilentlyContinue
    Set-ItemProperty $reg -Name "ScreenSaveActive" -Value "0"
    Skriv "Fant ingen kopi av de gamle innstillingene; skrudde av Windows-skjermsparer." Yellow
}

Add-Type -Namespace PD -Name Spi -MemberDefinition @'
[DllImport("user32.dll", SetLastError = true)]
public static extern bool SystemParametersInfo(uint a, uint b, System.IntPtr c, uint d);
'@
$aktiv = [int]((Get-ItemProperty $reg).ScreenSaveActive -eq "1" -and (Get-ItemProperty $reg)."SCRNSAVE.EXE")
[void][PD.Spi]::SystemParametersInfo(17, [uint32]$aktiv, [IntPtr]::Zero, 3)

# Windows-bakgrunnen tilbake, hvis installasjonen byttet den
$bgBackup = Join-Path $mappe "for-jarvis-bakgrunn.json"
if (Test-Path $bgBackup) {
    $g = Get-Content $bgBackup -Raw | ConvertFrom-Json
    $naaBg = (Get-ItemProperty $reg).Wallpaper
    if ($naaBg -match '(?i)Jarvis-bakgrunn') {
        if ($null -ne $g.WallpaperStyle) { Set-ItemProperty $reg -Name WallpaperStyle -Value ([string]$g.WallpaperStyle) }
        if ($null -ne $g.TileWallpaper) { Set-ItemProperty $reg -Name TileWallpaper -Value ([string]$g.TileWallpaper) }
        Add-Type -Namespace PD -Name Bg -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
public static extern bool SystemParametersInfo(uint a, uint b, string c, uint d);
'@
        [void][PD.Bg]::SystemParametersInfo(20, 0, [string]$g.Wallpaper, 3)
        Skriv "Den gamle Windows-bakgrunnen er tilbake." Green
    }
}

Start-Sleep -Milliseconds 300
Remove-Item $mappe -Recurse -Force -ErrorAction SilentlyContinue
Skriv "Jarvis-skjermspareren er fjernet. Privat Desktop sin egen skjermsparer virker som før." Green
Read-Host "`nTrykk Enter for å lukke"
