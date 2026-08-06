@echo off
setlocal

REM ============================================================
REM  configure_otc.bat — one-shot reproducible source prep + cmake configure
REM
REM  Steps:
REM    1. prepare_otc_fork.ps1  — copy refs/jgrpp + apply patches/
REM    2. cmake -S ... -B ...   — configure with OTC_SERVER=ON
REM
REM  After this succeeds, run build_native_otc.bat to compile.
REM ============================================================

set "REPO_ROOT=%~dp0.."
pushd "%REPO_ROOT%"

REM --- Step 1: prepare patched fork source ---
echo [configure_otc] Step 1: preparing fork source ...
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\prepare_otc_fork.ps1
if errorlevel 1 (
  echo [configure_otc] prepare_otc_fork.ps1 FAILED
  popd
  exit /b 1
)

REM --- Step 2: cmake configure ---
echo [configure_otc] Step 2: cmake configure ...

set "SRC_DIR=target\jgrpp-otc-msvc-20260722193538"
set "BUILD_DIR=target\jgrpp-otc-msvc-20260722193538-build"

REM Set up MSVC toolchain
call "D:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvarsall.bat" x64
if errorlevel 1 (
  echo [configure_otc] vcvarsall failed
  popd
  exit /b 1
)

REM Add cargo to PATH
set "PATH=D:\cargo\bin;%PATH%"

REM Configure
cmake -S "%SRC_DIR%" -B "%BUILD_DIR%" -DOTC_SERVER=ON -DCMAKE_BUILD_TYPE=RelWithDebInfo
if errorlevel 1 (
  echo [configure_otc] CMAKE CONFIGURE FAILED
  popd
  exit /b 1
)

echo [configure_otc] CONFIGURE OK
echo [configure_otc] next: scripts\build_native_otc.bat
popd
endlocal
