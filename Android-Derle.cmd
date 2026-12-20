@echo off
setlocal
cd /d "%~dp0"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0android\build.ps1"
set "rc=%errorlevel%"
if not "%rc%"=="0" echo Android derlemesi tamamlanamadi.
if not "%CROWNSOID_CI%"=="1" pause
exit /b %rc%
