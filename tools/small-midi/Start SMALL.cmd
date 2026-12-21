@echo off
setlocal
cd /d "%~dp0"
if not exist "rackforge.exe" exit /b 1
if not exist "rackforge-small-midi.exe" exit /b 1
echo Select SMALL and Link KeyLab in Desktop. Keep this console open.
start "RackForge Desktop" "%~dp0rackforge.exe"
"%~dp0rackforge-small-midi.exe" bridge
if errorlevel 1 pause
