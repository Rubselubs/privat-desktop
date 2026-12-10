@echo off
rem Dobbeltklikk denne filen. Den gir deg vanlig Filutforsker tilbake (og kan fjerne Files).
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0Angre-Files-Jarvis.ps1"
