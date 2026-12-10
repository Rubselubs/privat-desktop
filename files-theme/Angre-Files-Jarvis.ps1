# Angre Files med Jarvis-stil
# 1) Vanlig Filutforsker tilbake (fjerner bare Files sine egne "åpne mappe"-oppføringer i HKCU)
# 2) Files sine gamle innstillinger tilbake, og Privat Desktop slutter å endre Files
# 3) Spør om Files skal avinstalleres
# Kjør:  dobbeltklikk Angre-Files-Jarvis.bat   (trenger ikke administrator)

$ErrorActionPreference = "Continue"
$utf8 = New-Object System.Text.UTF8Encoding $false
function Skriv($t, $farge = "Gray") { Write-Host $t -ForegroundColor $farge }

Skriv "`n=== Angre Files med Jarvis-stil ===" Cyan

$pkg = Get-AppxPackage -ErrorAction SilentlyContinue |
    Where-Object { -not $_.IsFramework -and $_.InstallLocation -and
        ($_.Name -match '^(Files|FilesStable|FilesPreview|49306atecsolution\.FilesUWP)$' -or
         ($_.Name -like '*Files*' -and (Test-Path (Join-Path $_.InstallLocation 'Files.exe')))) } |
    Select-Object -First 1

$p = Get-Process -Name Files, Files.App.Server -ErrorAction SilentlyContinue
if ($p) { Skriv "Lukker Files..."; $p | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep -Seconds 2 }

# 1) Filutforsker som standard igjen.
# "Angi Files som standard" legger disse i HKCU med Files.App.Launcher.exe. Uten dem bruker Windows
# sine vanlige (Filutforsker). Bare nøkler som peker på Files fjernes.
$nokler = @(
    "HKCU:\Software\Classes\Folder\shell\open",
    "HKCU:\Software\Classes\Folder\shell\explore",
    "HKCU:\Software\Classes\Directory\shell\open",
    "HKCU:\Software\Classes\Drive\shell\open",
    "HKCU:\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}"
)
$fjernet = 0
foreach ($k in $nokler) {
    if (-not (Test-Path $k)) { continue }
    $pekerPaaFiles = $false
    Get-ChildItem $k -Recurse -ErrorAction SilentlyContinue | ForEach-Object {
        $v = (Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue).'(default)'
        if ($v -match 'Files\.App\.Launcher|\\Files\\Files') { $pekerPaaFiles = $true }
    }
    if ($pekerPaaFiles) { Remove-Item $k -Recurse -Force -ErrorAction SilentlyContinue; $fjernet++ }
}
if ($fjernet) { Skriv "Filutforsker er standard igjen." Green } else { Skriv "Files var ikke satt som standard. Filutforsker er standard." Green }

# 2) Innstillingene i Files tilbake
# Si fra til Privat Desktop at Files ikke skal få Jarvis-stil igjen (Installer-skriptet fjerner dette).
New-Item -ItemType Directory -Force (Join-Path $env:LOCALAPPDATA "PrivatDesktop") | Out-Null
[IO.File]::WriteAllText((Join-Path $env:LOCALAPPDATA "PrivatDesktop\Files-Jarvis.av"), "av", $utf8)
$mappe = Join-Path $env:LOCALAPPDATA "PrivatDesktop\Files-Jarvis"
if (Test-Path $mappe) {
    $innstFil = $null
    if (Test-Path (Join-Path $mappe "sti.txt")) { $innstFil = (Get-Content (Join-Path $mappe "sti.txt") -Raw).Trim() }
    if ($innstFil) {
        if (Test-Path (Join-Path $mappe "user_settings.original.json")) {
            Copy-Item (Join-Path $mappe "user_settings.original.json") $innstFil -Force
        } elseif (Test-Path (Join-Path $mappe "user_settings.fantes-ikke")) {
            Remove-Item $innstFil -Force -ErrorAction SilentlyContinue
        }
    }
    Remove-Item $mappe -Recurse -Force -ErrorAction SilentlyContinue
}
Skriv "Files har vanlige farger igjen, og Privat Desktop endrer ikke Files lenger." Green

# 3) Avinstallere?
if ($pkg) {
    $s = Read-Host "`nVil du avinstallere Files helt? (j/N)"
    if ($s -match '^[jJyY]') {
        try { Remove-AppxPackage $pkg.PackageFullName; Skriv "Files er avinstallert." Green }
        catch { Skriv "Klarte ikke: $($_.Exception.Message). Avinstaller fra Innstillinger > Apper." Yellow }
        $launcher = Join-Path $env:LOCALAPPDATA "Files"
        if (Test-Path (Join-Path $launcher "Files.App.Launcher.exe")) { Remove-Item $launcher -Recurse -Force -ErrorAction SilentlyContinue }
    }
}
Skriv "`nFerdig. Åpner en mappe seg fortsatt i Files: logg av og på igjen." Gray
Read-Host "`nTrykk Enter for å lukke" | Out-Null
