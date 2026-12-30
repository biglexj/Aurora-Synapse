@echo off
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0install-synapse-display.ps1"
if errorlevel 1 pause
