@echo off
setlocal EnableExtensions
cd /d "%~dp0"

set "TARGET=%~1"
if "%TARGET%"=="" set "TARGET=all"

if /I "%TARGET%"=="-h" goto :usage_ok
if /I "%TARGET%"=="--help" goto :usage_ok
if /I "%TARGET%"=="/?" goto :usage_ok
if /I "%TARGET%"=="cli" goto :build_cli
if /I "%TARGET%"=="gui" goto :build_gui
if /I "%TARGET%"=="all" goto :build_all

echo [ERROR] Unknown argument: %TARGET%
goto :usage_fail

:usage_ok
call :print_usage
exit /b 0

:usage_fail
call :print_usage
exit /b 1

:print_usage
echo Usage: build.bat [cli^|gui^|all]
echo   cli  build CLI only (--no-default-features)
echo   gui  build GUI only
echo   all  build GUI and CLI (default)
exit /b 0

:build_cli
call :check_cargo
if errorlevel 1 exit /b 1
echo [BUILD] CLI (release)
cargo build --release --no-default-features --bin fujian-zfcg-cli
if errorlevel 1 goto :failed
echo [OK] target\release\fujian-zfcg-cli.exe
set "SELECT=cli"
goto :package

:build_gui
call :check_cargo
if errorlevel 1 exit /b 1
echo [BUILD] GUI (release)
cargo build --release --bin fujian-zfcg-gui
if errorlevel 1 goto :failed
echo [OK] target\release\fujian-zfcg-gui.exe
set "SELECT=gui"
goto :package

:build_all
call :check_cargo
if errorlevel 1 exit /b 1
echo [BUILD] GUI and CLI (release)
cargo build --release --bins
if errorlevel 1 goto :failed
echo [OK] target\release\fujian-zfcg-gui.exe
echo [OK] target\release\fujian-zfcg-cli.exe
set "SELECT=all"
goto :package

:check_cargo
where cargo >nul 2>nul
if errorlevel 1 (
    echo [ERROR] cargo not found. Install the Rust toolchain x86_64-pc-windows-msvc first.
    exit /b 1
)
exit /b 0

:copy_package_file
copy /Y "target\release\%~1" "target\release\package\fujian-zfcg\" >nul
if errorlevel 1 (
    echo [ERROR] Failed to copy %~1
    exit /b 1
)
exit /b 0

:package
if exist "target\release\package" rmdir /S /Q "target\release\package"
mkdir "target\release\package\fujian-zfcg\models\ocr"
if errorlevel 1 goto :failed

if /I "%SELECT%"=="gui" call :copy_package_file "fujian-zfcg-gui.exe"
if errorlevel 1 goto :failed
if /I "%SELECT%"=="cli" call :copy_package_file "fujian-zfcg-cli.exe"
if errorlevel 1 goto :failed
if /I "%SELECT%"=="all" call :copy_package_file "fujian-zfcg-gui.exe"
if errorlevel 1 goto :failed
if /I "%SELECT%"=="all" call :copy_package_file "fujian-zfcg-cli.exe"
if errorlevel 1 goto :failed

if not exist "target\release\DirectML.dll" echo [WARN] target\release\DirectML.dll not found; zip will not include it.
if exist "target\release\DirectML.dll" copy /Y "target\release\DirectML.dll" "target\release\package\fujian-zfcg\" >nul

copy /Y "assets\ocr\det.onnx" "target\release\package\fujian-zfcg\models\ocr\" >nul
if errorlevel 1 goto :failed
copy /Y "assets\ocr\rec.onnx" "target\release\package\fujian-zfcg\models\ocr\" >nul
if errorlevel 1 goto :failed
copy /Y "assets\ocr\keys.txt" "target\release\package\fujian-zfcg\models\ocr\" >nul
if errorlevel 1 goto :failed

set "ZIP_NAME=fujian-zfcg-%SELECT%.zip"
if exist "%ZIP_NAME%" del /Q "%ZIP_NAME%"
powershell -NoProfile -ExecutionPolicy Bypass -Command "Compress-Archive -Path 'target\release\package\fujian-zfcg' -DestinationPath '%ZIP_NAME%' -Force"
if errorlevel 1 goto :failed
if not exist "%ZIP_NAME%" goto :failed
echo [OK] Package: %CD%\%ZIP_NAME%
exit /b 0

:failed
echo [ERROR] Build failed. See output above.
exit /b 1
