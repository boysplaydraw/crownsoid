@echo off
cd /d "%~dp0"
if not exist crownsoid.exe call build-local.cmd
if exist crownsoid.exe start "" "%~dp0crownsoid.exe"
