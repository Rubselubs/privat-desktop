# CPU-temperatur til Privat Desktop via HWiNFO (gratis, signert driver som anti-cheat godtar).
# - Installerer HWiNFO64 med winget
# - Setter HWiNFO til "bare sensorer", start minimert, delt minne på, ingen egen autostart/oppdatering
# - Lager en oppgave UTEN utløser (PrivatDesktop\HWiNFO) som kjører som admin uten UAC-spørsmål.
#   Privat Desktop starter den selv når systemmåleren åpnes. Ingenting legges i oppstart.
$ErrorActionPreference = 'Stop'
if (-not ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Start-Process powershell -Verb RunAs -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`""
    exit
}
function Ok($t)   { Write-Host "  OK  $t" -ForegroundColor Green }
function Feil($t) { Write-Host "  !!  $t" -ForegroundColor Yellow }
Write-Host "=== CPU-temperatur (HWiNFO) ===" -ForegroundColor Cyan

$exe = @("$env:ProgramFiles\HWiNFO64\HWiNFO64.exe", "${env:ProgramFiles(x86)}\HWiNFO64\HWiNFO64.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $exe) {
    winget install --id REALiX.HWiNFO -e --silent --accept-package-agreements --accept-source-agreements | Out-Host
    $exe = @("$env:ProgramFiles\HWiNFO64\HWiNFO64.exe", "${env:ProgramFiles(x86)}\HWiNFO64\HWiNFO64.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $exe) { Feil "Fant ikke HWiNFO64.exe etter installasjon. Installer fra hwinfo.com og kjør meg igjen."; Read-Host "Enter"; exit 1 }
Ok "HWiNFO: $exe"

Get-Process HWiNFO64 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$innst = [ordered]@{ SensorsOnly = 1; SensorsSM = 1; ShowWelcomeAndProgress = 0; MinimalizeSensors = 1; MinimalizeMainWnd = 1; AutoStart = 0; AutoUpdate = 0 }
$reg = 'HKCU:\Software\HWiNFO64\Settings'
New-Item -Path $reg -Force | Out-Null
foreach ($k in $innst.Keys) { New-ItemProperty -Path $reg -Name $k -Value $innst[$k] -PropertyType DWord -Force | Out-Null }
# HWiNFO bruker INI-filen hvis den finnes ved siden av exe-en
$ini = Join-Path (Split-Path $exe) 'HWiNFO64.INI'
try {
    $linjer = @('[Settings]') + ($innst.Keys | ForEach-Object { "$_=$($innst[$_])" })
    if (Test-Path $ini) {
        $gammel = Get-Content $ini | Where-Object { $l = $_; -not ($innst.Keys | Where-Object { $l -like "$_=*" }) -and $l -ne '[Settings]' }
        $linjer = $linjer + $gammel
    }
    Set-Content -Path $ini -Value $linjer -Encoding ASCII
} catch { Feil "Kunne ikke skrive $ini (registeret er satt likevel)" }
Ok "Innstillinger: bare sensorer, minimert, delt minne på, ingen autostart"

# Fjern HWiNFO sin egen autostart-oppgave hvis den finnes
Get-ScheduledTask -TaskName 'HWiNFO*' -ErrorAction SilentlyContinue | Where-Object { $_.TaskPath -eq '\' } | Unregister-ScheduledTask -Confirm:$false -ErrorAction SilentlyContinue

$bruker = [Security.Principal.WindowsIdentity]::GetCurrent().Name
$a = New-ScheduledTaskAction -Execute $exe
$p = New-ScheduledTaskPrincipal -UserId $bruker -LogonType Interactive -RunLevel Highest
$s = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew
Register-ScheduledTask -TaskPath '\PrivatDesktop\' -TaskName 'HWiNFO' -Action $a -Principal $p -Settings $s -Force | Out-Null
Ok "Oppgave PrivatDesktop\HWiNFO (ingen utløser, starter bare når Privat Desktop ber om det)"

Start-ScheduledTask -TaskPath '\PrivatDesktop\' -TaskName 'HWiNFO'
Ok "HWiNFO startet. Første gang kan HWiNFO vise et velkomstvindu: trykk Start."
Write-Host ""
Write-Host "Gratisversjonen av HWiNFO slår av delt minne etter 12 timer. Vil du ha temp lenger:" -ForegroundColor Cyan
Write-Host "  i HWiNFO sitt sensorvindu, høyreklikk CPU (Tctl/Tdie) eller CPU Package > Show in Gadget (huk av)."
Write-Host "  Privat Desktop leser den også, uten tidsgrense."
Read-Host "Trykk Enter for å avslutte"
