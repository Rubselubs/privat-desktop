@echo off
rem Dobbeltklikk denne filen. Den installerer Files og gir den Jarvis-stil (trenger ikke administrator).
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0Installer-Files-Jarvis.ps1"
