@echo off
rem Dobbeltklikk denne filen. Den setter Jarvis-skjermspareren som Windows-skjermsparer (trenger ikke administrator).
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0Installer-Jarvis-skjermsparer.ps1"
