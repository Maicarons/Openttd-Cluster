@echo off
REM ============================================================
REM  OTC Cluster - JGRPP 游戏客户端启动器
REM
REM  真正的客户端 = 带 OTC 补丁的 JGRPP 游戏 (openttd.exe)，
REM  由 refs/jgrpp 经 CMake + Rust FFI 一体编译而成。
REM  同一二进制：带 -D = 专用服；正常启动 = GUI 客户端。
REM
REM  用法:
REM    run-client.bat               启动 GUI，手动连服
REM    run-client.bat localhost:3979  直接连本机 JGRPP 专用服
REM ============================================================
setlocal

REM 本脚本所在目录的上一级 -> 仓库根；可运行布局在 target/jgrpp-otc-build
set "SCRIPT_DIR=%~dp0"
set "REPO_ROOT=%SCRIPT_DIR%.."
set "OTC_BUILD=%REPO_ROOT%\target\jgrpp-otc-build"

if not exist "%OTC_BUILD%\openttd.exe" (
  echo [OTC] 未找到 openttd.exe，请先构建客户端：
  echo        scripts\build_native_otc.bat
  exit /b 1
)

cd /d "%OTC_BUILD%"

if "%~1"=="" (
  echo [OTC] 启动 JGRPP 客户端 GUI（在主菜单手动连服）...
  openttd.exe
) else (
  echo [OTC] 以客户端模式连接 %1 ...
  openttd.exe -n %1
)
