# Fjerner oppgaven Privat Desktop bruker for å starte HWiNFO. HWiNFO selv avinstalleres i Innstillinger > Apper.
if (-not ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Start-Process powershell -Verb RunAs -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`""
    exit
}
Unregister-ScheduledTask -TaskPath '\PrivatDesktop\' -TaskName 'HWiNFO' -Confirm:$false -ErrorAction SilentlyContinue
Get-Process HWiNFO64 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Write-Host "Ferdig. CPU-temp viser n/a i Privat Desktop nå." -ForegroundColor Green
Read-Host "Trykk Enter"
