@echo off
cd /d "%~dp0"
set "PATH=%CD%\.tools\bin;%PATH%"
rustc --version
cargo --version
cmd.exe /k
