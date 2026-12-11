# Jarvis-skjermsparer: settes som Windows sin egen skjermsparer.
# Når Privat Desktop kjører, holder den seg usynlig (appen viser sin animerte skjermsparer).
# Når appen er lukket, viser den et mørkt Jarvis-bilde med klokke.
# Kjør:  dobbeltklikk Installer-Jarvis-skjermsparer.bat   (trenger ikke administrator)

$ErrorActionPreference = "Stop"
$utf8 = New-Object System.Text.UTF8Encoding $false
function Skriv($t, $farge = "Gray") { Write-Host $t -ForegroundColor $farge }

Skriv "`n=== Jarvis-skjermsparer ===" Cyan
try {
    $her = Split-Path -Parent $MyInvocation.MyCommand.Path
    $kilde = Join-Path $her "JarvisSkjermsparer.scr"
    if (-not (Test-Path $kilde)) { throw "Fant ikke JarvisSkjermsparer.scr ved siden av skriptet. Pakk ut hele zip-fila først." }

    $mappe = Join-Path $env:LOCALAPPDATA "PrivatDesktop\Skjermsparer"
    New-Item -ItemType Directory -Force -Path $mappe | Out-Null
    $scr = Join-Path $mappe "JarvisSkjermsparer.scr"
    Copy-Item $kilde $scr -Force
    Unblock-File $scr -ErrorAction SilentlyContinue

    # Windows liker ikke mellomrom i skjermsparer-stien: bruk kort sti (8.3) om det trengs.
    $sti = $scr
    if ($sti -match ' ') {
        try { $sti = (New-Object -ComObject Scripting.FileSystemObject).GetFile($scr).ShortPath } catch { }
    }

    $reg = "HKCU:\Control Panel\Desktop"
    $backup = Join-Path $mappe "for-jarvis.json"
    if (-not (Test-Path $backup)) {
        $p = Get-ItemProperty $reg
        $gammel = [ordered]@{
            "SCRNSAVE.EXE"      = $p."SCRNSAVE.EXE"
            "ScreenSaveActive"  = $p.ScreenSaveActive
            "ScreenSaveTimeOut" = $p.ScreenSaveTimeOut
        }
        [IO.File]::WriteAllText($backup, ($gammel | ConvertTo-Json), $utf8)
        Skriv "Tok vare på de gamle innstillingene (for Angre)."
    }

    $minutter = 5
    Set-ItemProperty $reg -Name "SCRNSAVE.EXE" -Value $sti
    Set-ItemProperty $reg -Name "ScreenSaveActive" -Value "1"
    Set-ItemProperty $reg -Name "ScreenSaveTimeOut" -Value ([string]($minutter * 60))

    # Si fra til Windows med en gang (ellers gjelder det først etter neste pålogging).
    Add-Type -Namespace PD -Name Spi -MemberDefinition @'
[DllImport("user32.dll", SetLastError = true)]
public static extern bool SystemParametersInfo(uint a, uint b, System.IntPtr c, uint d);
'@
    [void][PD.Spi]::SystemParametersInfo(15, [uint32]($minutter * 60), [IntPtr]::Zero, 3)   # SPI_SETSCREENSAVETIMEOUT
    [void][PD.Spi]::SystemParametersInfo(17, 1, [IntPtr]::Zero, 3)                          # SPI_SETSCREENSAVEACTIVE

    Skriv "`nFerdig! Jarvis-skjermspareren starter etter $minutter minutter uten bruk." Green
    Skriv " - Når Privat Desktop kjører, viser appen sin egen skjermsparer som før."
    Skriv " - Når appen er lukket, viser Windows Jarvis-bildet med klokke."
    Skriv " - Privat Desktop 0.14.15 eller nyere lar den stå på. (Eldre versjoner slår den av når appen starter.)"
    Skriv " - Endre ventetid: Innstillinger > Personalisering > Låseskjerm > Skjermsparer."

    # Valgfritt: samme bilde som Windows-bakgrunn, så det vises når appen er lukket.
    $bilde = Join-Path $her "Jarvis-bakgrunn-4K.jpg"
    if (Test-Path $bilde) {
        $svar = Read-Host "`nVil du også ha Jarvis-bildet som Windows-bakgrunn (vises når appen er lukket)? (J/N)"
        if ($svar -match '^[jJyY]') {
            $bgBackup = Join-Path $mappe "for-jarvis-bakgrunn.json"
            if (-not (Test-Path $bgBackup)) {
                $p = Get-ItemProperty $reg
                $gammel = [ordered]@{ Wallpaper = $p.Wallpaper; WallpaperStyle = $p.WallpaperStyle; TileWallpaper = $p.TileWallpaper }
                [IO.File]::WriteAllText($bgBackup, ($gammel | ConvertTo-Json), $utf8)
            }
            $mal = Join-Path $mappe "Jarvis-bakgrunn-4K.jpg"
            Copy-Item $bilde $mal -Force
            Set-ItemProperty $reg -Name WallpaperStyle -Value "10"   # Fyll
            Set-ItemProperty $reg -Name TileWallpaper -Value "0"
            Add-Type -Namespace PD -Name Bg -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
public static extern bool SystemParametersInfo(uint a, uint b, string c, uint d);
'@
            [void][PD.Bg]::SystemParametersInfo(20, 0, $mal, 3)   # SPI_SETDESKWALLPAPER
            Skriv "Windows-bakgrunnen er nå Jarvis-bildet." Green
        }
    }

    $svar = Read-Host "`nVil du se skjermspareren nå? (J/N)"
    if ($svar -match '^[jJyY]') {
        Skriv "Ikke rør musa et par sekunder... (rør musa eller trykk en tast for å lukke)"
        Start-Sleep -Seconds 1
        Start-Process $scr -ArgumentList "/s", "/vis"
    }
} catch {
    Skriv "`nNoe gikk galt: $($_.Exception.Message)" Red
}
Read-Host "`nTrykk Enter for å lukke"
