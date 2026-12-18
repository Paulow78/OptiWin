@echo off
:: Compile OptiTech en Rust (requiert Rust / Cargo : https://rustup.rs)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0build.ps1"
pause
