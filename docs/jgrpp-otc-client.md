# Patched JGRPP OTC Client

This milestone adds an OTC revision handshake to a JGRPP 0.73.0 client. It
does not replace JGRPP's native protocol or make the client OTC-only.

## Dual-mode contract

The Rust OTC server advertises the network revision `otc-0.3.0`. When the
patched JGRPP 0.73.0 client selects a server-list entry advertising a supported
OTC revision, it treats that entry as compatible and sends `otc-0.3.0` as its
join identity.

For every other server, including native JGRPP servers, the client keeps its
original JGRPP compatibility check and sends its original JGRPP revision. The
OTC flag is selected only from the chosen server-list entry; command-line and
console connection paths retain their native JGRPP behavior.

## Build the patched client

Run the commands from the repository root. The preparation command requires a
clean destination and creates a detached `jgrpp-0.73.0` worktree with both
ordered OTC patches applied.

```powershell
powershell -ExecutionPolicy Bypass -File scripts/prepare_jgrpp_otc_client.ps1 -Destination target/jgrpp-otc-client
cmake -S target/jgrpp-otc-client -B target/jgrpp-otc-build -G Ninja -DOPTION_DEDICATED=OFF -DCMAKE_BUILD_TYPE=RelWithDebInfo
cmake --build target/jgrpp-otc-build --target openttd
```

The local validation used CMake 4.2.3, Ninja 1.12.1, and the MinGW GCC 14.2.0
toolchain discovered automatically by CMake. Configure completed successfully.
It warned that PNG, ZLIB, LibLZMA, and ZSTD were not found, but those missing
optional dependencies did not prevent this graphical client build.

The `openttd` target built successfully. Its executable is:

```text
G:\GitHub\Openttd-Cluster\target\jgrpp-otc-build\openttd.exe
```

## Start the local OTC server

Use a separate PowerShell window so the server remains running while the GUI
client is open. GUI handshake testing must use strict authentication:

```powershell
cargo run -p otc-standalone -- --name "OTC local" --bind 127.0.0.1 --game-port 3979 --admin-port 3977 --strict-auth
```

Without `--strict-auth`, the standalone server uses `mock_join`. That path
sends `ServerCheckNewGRFs` immediately after `ClientJoin`, before a JGRPP GUI
client has reached its required encrypted state. It is suitable only for OTC
synthetic smoke tests, not for testing the GUI handshake. Strict authentication
uses the authentication path, making a GUI handshake attempt structurally
appropriate; it does not establish map transfer or gameplay interoperability.

## Manual verification

1. Launch `target\jgrpp-otc-build\openttd.exe`.
2. Open multiplayer, add `127.0.0.1:3979`, and refresh/select the server.
   The list should present the `otc-0.3.0` revision as compatible. Connect to
   verify that this server-list path sends the OTC join identity.
3. Add a normal native JGRPP server and connect to it. Confirm it follows the
   ordinary JGRPP compatibility and join behavior, using the original JGRPP
   revision rather than the OTC identity.

These GUI checks have not been performed by the automated validation and must
be completed manually before claiming client interoperability. Even with
`--strict-auth`, the handshake result alone does not prove real map, command,
or gameplay compatibility.

## Validation recorded for this milestone

The standalone Rust smoke test completed successfully with the requested ports:

```powershell
cargo run -p otc-standalone -- --smoke --bind 127.0.0.1 --game-port 13979 --admin-port 13977
```

Its success output was:

```text
smoke ok game=13979 admin=13977 clients=0 frame=2
```

The preparation script created `target/jgrpp-otc-client`; `git diff --check`
reported no whitespace errors and its diff covered only the seven intended
JGRPP network files. The source reference at `refs/jgrpp` remained clean.

This handshake milestone establishes only revision advertisement, selection,
and server-side identity validation. Real map transfer, command execution, and
full gameplay interoperability between the Rust OTC server and a JGRPP client
are not established by these smoke tests. Do not treat a successful build or
handshake smoke test as proof of full gameplay compatibility.
