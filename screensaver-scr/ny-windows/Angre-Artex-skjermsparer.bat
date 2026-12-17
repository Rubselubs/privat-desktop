@echo off
rem Dobbeltklikk denne filen for aa ta bort Artex-skjermspareren og få tilbake det du hadde før.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0Angre-Artex-skjermsparer.ps1"
