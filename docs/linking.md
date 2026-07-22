# Linking the Patched Host

This page explains how to build the JGRPP host that links the Rust runtime into the executable. For normal releases this should target the current maintained JGRPP baseline, not an arbitrary old tag. When moving baselines, use [Track JGRPP Upstream](./jgrpp-upstream) first.

## What the build does

Rust builds a static library. The patched JGRPP executable links that library at build time.

On Windows, use MSVC. The host build in this repository targets `x86_64-pc-windows-msvc`.

## Build steps

```powershell
powershell -ExecutionPolicy Bypass -File scripts/prepare_jgrpp_otc_client.ps1 -Source refs/jgrpp -Destination target/jgrpp-otc-client
cmake -S target/jgrpp-otc-client -B target/jgrpp-otc-client-build -G "Visual Studio 17 2022" -A x64 -DOPTION_DEDICATED=ON -DOTC_SERVER=ON -DOTC_ROOT=G:\GitHub\Openttd-Cluster
cmake --build target/jgrpp-otc-client-build --target openttd --config RelWithDebInfo
```

## Where to run it from

Start the built `openttd.exe` from the CMake build root:

```powershell
$env:OTC_GAME_PORT = "13979"
$env:OTC_ADMIN_PORT = "13977"
Start-Process target\jgrpp-otc-client-build\RelWithDebInfo\openttd.exe -ArgumentList @("-D","127.0.0.1:13980","-g") -WorkingDirectory target\jgrpp-otc-client-build
```

If you start it directly from the `RelWithDebInfo` folder, JGRPP may not find the generated data it expects.

## What this build proves

- the Rust static library links into the host;
- the C++ bridge can call into Rust;
- the host can expose the native JGRPP port and the OTC ports in one process.

## How to verify the link

```powershell
cargo run -p otc-standalone -- --smoke-existing --strict-auth --game-port 13979 --admin-port 13977
```

Expected output:

```text
smoke existing ok game=13979 admin=13977
```

## If the link fails

- use the MSVC generator, not MinGW;
- make sure `OTC_SERVER=ON`;
- make sure `OTC_ROOT` points at this repository;
- make sure `refs/jgrpp` or another valid JGRPP source tree was prepared first.
