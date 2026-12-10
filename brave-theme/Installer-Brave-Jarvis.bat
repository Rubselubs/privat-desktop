@echo off
rem Dobbeltklikk denne filen. Den starter Installer-Brave-Jarvis.ps1 (trenger ikke administrator).
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0Installer-Brave-Jarvis.ps1"
if errorlevel 1 pause
