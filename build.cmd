@echo off
setlocal
cd /d "%~dp0"
set "triple=x86_64-pc-windows-gnu"
set "toolchain=+stable-%triple%"
for /f "delims=" %%i in ('rustc %toolchain% --print sysroot') do set "sysroot=%%i"
if not defined sysroot exit /b 1
set "bin=%sysroot%\lib\rustlib\%triple%\bin"
if not defined CARGO_TARGET_DIR set "CARGO_TARGET_DIR=%CD%\target"
set "tools=%CARGO_TARGET_DIR%\anvil-tools"
if not exist "%tools%" mkdir "%tools%"
set "PATH=%tools%;%bin%\self-contained;%bin%;%PATH%"
rustc %toolchain% --edition 2021 tools\dlltool.rs -o "%tools%\anvil-dlltool.exe"
if errorlevel 1 exit /b 1
set "RUSTFLAGS=-C dlltool=anvil-dlltool.exe -C linker=rust-lld -C linker-flavor=ld.lld -L "%sysroot%\lib\rustlib\%triple%\lib\self-contained""
if "%USERPROFILE: =%"=="%USERPROFILE%" set "RUSTFLAGS=%RUSTFLAGS% --remap-path-prefix=%USERPROFILE%=build"
if "%CD: =%"=="%CD%" set "RUSTFLAGS=%RUSTFLAGS% --remap-path-prefix=%CD%=anvil"
if not defined CARGO_PROFILE_DEV_DEBUG set "CARGO_PROFILE_DEV_DEBUG=0"
if "%~1"=="" (
    cargo %toolchain% build --locked
) else (
    cargo %toolchain% %*
)
exit /b %errorlevel%
