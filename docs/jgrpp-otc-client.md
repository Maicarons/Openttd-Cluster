---
title: JGRPP Client Guide
description: Practical notes for using the patched JGRPP client with OTC.
---

# JGRPP Client Guide

This page explains how to use the patched JGRPP client with the OTC server runtime.

If you are only trying to join a server, start from [Downloads](./download) and the connection steps below. You do not need to compile anything for normal use.

If you maintain the build or want to patch the client yourself, the build section at the end is for you.

## What this client is

The current verified patch set is documented in the guide pages. OTC is expected to track newer JGRPP releases as the project evolves; maintainers should follow [Track JGRPP Upstream](./jgrpp-upstream) before publishing a new client baseline.

It is still a JGRPP game client. The patch only changes how it talks to the OTC server runtime.

## What it can do

- connect to the OTC game port;
- keep the native JGRPP server available in the same build;
- work with the integrated host build described in [Linking](./linking).

## How to join manually

1. Start the OTC server or the integrated host.
2. Open multiplayer in the patched JGRPP client.
3. Add the OTC server address, for example `127.0.0.1:13979`.
4. Connect and wait for the map to load.
5. Confirm that you can enter the game world, not just the lobby.

Then do one more sanity check:

1. Disconnect.
2. Reconnect.
3. Make one real in-game change, such as a road tile, station, or command that affects the world.

That is the minimum manual proof that the client and the integrated server are really talking to each other.

## How to check the server is alive

Run the smoke checker against the already running host:

```powershell
cargo run -p otc-standalone -- --smoke-existing --strict-auth --game-port 13979 --admin-port 13977
```

Expected result:

```text
smoke existing ok game=13979 admin=13977
```

## Build notes for maintainers

Use the patched source tree prepared by the script:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/prepare_jgrpp_otc_client.ps1 -Source refs/jgrpp -Destination target/jgrpp-otc-client
cmake -S target/jgrpp-otc-client -B target/jgrpp-otc-client-build -G "Visual Studio 17 2022" -A x64 -DOPTION_DEDICATED=ON -DOTC_SERVER=ON -DOTC_ROOT=G:\GitHub\Openttd-Cluster
cmake --build target/jgrpp-otc-client-build --target openttd --config RelWithDebInfo
```

If you only want the GUI client and not the host integration, the source prep step still matters because it applies the OTC compatibility patches.

## What to do if it fails

- If the client shows a version mismatch, check that it is using the OTC-compatible server-list path.
- If the host opens an error window, make sure you started it from the build root and passed `-g`.
- If the map never arrives, look at the server state machine and protocol pages before changing code.
