@echo off
cd /d "%~dp0"
cargo build --release || (pause & exit /b 1)
echo.
echo Built: target\release\halo-island.exe
pause
