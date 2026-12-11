@echo off
rem Dobbeltklikk denne filen for aa ta bort Jarvis-skjermspareren og få tilbake det du hadde før.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0Angre-Jarvis-skjermsparer.ps1"
