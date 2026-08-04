@echo off
setlocal
call "D:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvarsall.bat" x64
if errorlevel 1 (
  echo [build_native_otc] vcvarsall failed
  exit /b 1
)
set PATH=D:\cargo\bin;%PATH%
echo [build_native_otc] cargo = %PATH%
where cargo
echo [build_native_otc] building otc-ffi (native-jgrpp) + openttd.exe ...
cmake --build G:\GitHub\Openttd-Cluster\target\jgrpp-otc-msvc-20260722193538-build --config RelWithDebInfo
if errorlevel 1 (
  echo [build_native_otc] BUILD FAILED
  exit /b 1
)
echo [build_native_otc] BUILD OK
endlocal
