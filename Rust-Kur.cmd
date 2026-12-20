@echo off
cd /d "%~dp0"
rustup-init.exe
if errorlevel 1 pause
