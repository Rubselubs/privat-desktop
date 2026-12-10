@echo off
rem Reparer Discord (henger paa "Starter..."). Kan kjores paa nytt.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0Reparer-Discord.ps1" %*
pause
