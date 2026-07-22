---
title: Getting Started
description: Practical steps for running OTC from a clean checkout.
---

# Getting Started

If you only want to use a published build, start with [Downloads](./download). You do not need to compile anything for that path.

If you are building or testing the project from source, this page shows the shortest path to a running server.

## What you need

- Windows with PowerShell
- Rust toolchain
- MSVC Build Tools for the patched JGRPP host
- A JGRPP source tree that matches the OTC patch baseline you want to test

OTC is intended to track current JGRPP. The existing patch directory is a verified baseline, and maintainers should use [Track JGRPP Upstream](./jgrpp-upstream) when moving to a newer upstream tag or commit.

## Choose your path

There are two ways to run the project:

1. Standalone OTC server.
2. Patched JGRPP host with OTC linked into the executable.

If you are new, start with the standalone server. If you want to test the real game executable, use the patched host.

## Standalone OTC server

Run the server on local ports:

```powershell
cargo run -p otc-standalone -- --bind 127.0.0.1 --game-port 3979 --admin-port 3977 --strict-auth
```

What this gives you:

- a game port on `3979`
- an admin port on `3977`
- a good place to test protocol and admin behaviour without building JGRPP

To smoke-test it and exit:

```powershell
cargo run -p otc-standalone -- --smoke --bind 127.0.0.1 --game-port 13979 --admin-port 13977
```

## Patched JGRPP host

Build the host with MSVC and the OTC patch series for the currently documented baseline:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/prepare_jgrpp_otc_client.ps1 -Source refs/jgrpp -Destination target/jgrpp-otc-client
cmake -S target/jgrpp-otc-client -B target/jgrpp-otc-client-build -G "Visual Studio 17 2022" -A x64 -DOPTION_DEDICATED=ON -DOTC_SERVER=ON -DOTC_ROOT=G:\GitHub\Openttd-Cluster
cmake --build target/jgrpp-otc-client-build --target openttd --config RelWithDebInfo
```

Start it from the build root, not from the `RelWithDebInfo` subfolder:

```powershell
$env:OTC_GAME_PORT = "13979"
$env:OTC_ADMIN_PORT = "13977"
Start-Process target\jgrpp-otc-client-build\RelWithDebInfo\openttd.exe -ArgumentList @("-D","127.0.0.1:13980","-g") -WorkingDirectory target\jgrpp-otc-client-build
```

What to expect:

- `127.0.0.1:13980` is the native JGRPP game port
- `13979` is the OTC game port
- `13977` is the OTC admin port

## How to verify it worked

Run this against the already running host:

```powershell
cargo run -p otc-standalone -- --smoke-existing --strict-auth --game-port 13979 --admin-port 13977
```

Expected output:

```text
smoke existing ok game=13979 admin=13977
```

## If something looks wrong

- If the host opens an error window, make sure you ran it from the build root.
- If no ports listen, make sure you started with `-g` or a savegame path.
- If the smoke check fails, run `cargo test --workspace` and rebuild the host.
