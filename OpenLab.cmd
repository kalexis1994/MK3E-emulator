@echo off
setlocal
pushd "%~dp0"
set "LAB=%LOCALAPPDATA%\keylab61-lab\target\debug\keylab61-lab.exe"
if not exist "%LAB%" (
    pwsh -NoProfile -File "%~dp0build.ps1" build --locked
    if errorlevel 1 goto failed
)
if "%~1"=="" (
    "%LAB%" gui
) else (
    "%LAB%" gui --scene "%~f1"
)
if errorlevel 1 goto failed
popd
exit /b 0

:failed
popd
pause
exit /b 1
