@echo off
setlocal
cd /d "%~dp0"
set "PATH=%CD%\.tools\bin;%PATH%"
rustc --sysroot .tools --crate-name json --edition 2018 --crate-type rlib -O -Awarnings vendor/json-0.12.4/src/lib.rs -o .tools/libjson.rlib || exit /b 1
rustc --sysroot .tools -Awarnings --crate-name qrcodegen --crate-type rlib -O vendor/qrcodegen-1.8.0/src/lib.rs -o .tools/libqrcodegen.rlib || exit /b 1
set "FLAGS=--extern json=.tools/libjson.rlib --extern qrcodegen=.tools/libqrcodegen.rlib --edition 2021 --sysroot .tools -L .tools -l static=raylib -l winmm -l gdi32 -l opengl32 -l shell32"
rustc %FLAGS% --test src/main.rs -o .tools/test.exe || exit /b 1
.tools\test.exe || exit /b 1
rustc %FLAGS% -O src/main.rs -o crownsoid.exe || exit /b 1


