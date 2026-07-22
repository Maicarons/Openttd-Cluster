# JGRPP OTC Snapshot Bridge

`0002-otc-sim-snapshot-bridge.patch` adds an OTC-owned, read-only snapshot
bridge to the patched JGRPP 0.73.0 executable. It deliberately does not modify
JGRPP's native network server classes, packet handlers, or client behaviour.

## Threading contract

The Rust runtime may call the C ABI request and read functions from worker
threads. It must never call JGRPP simulation APIs. A snapshot request increments
an atomic generation counter. The single `OTCJgrppSnapshotBridgeGameLoop()` call
in JGRPP's `GameLoop()` services that request after `ExecuteCommandQueue()`.

The bridge serializes the game on the JGRPP main thread with
`SaveWithFilter(writer, false, SMF_NET_SERVER)`. The writer retains the complete
network-save byte stream, including its normal save header and compression,
within a 64 MiB limit. A failed or over-limit save leaves the last published
snapshot intact; a later game-loop pass retries the outstanding request.

Published bytes are protected by a mutex. Their request generation and main-loop
frame are atomics, so consumers can use a retry-safe three-step read:

1. Call `otc_jgrpp_request_snapshot()` when a fresh map snapshot is needed.
2. Poll `otc_jgrpp_snapshot_generation()` until it advances, then call
   `otc_jgrpp_snapshot_size()`.
3. Allocate that many bytes and call `otc_jgrpp_copy_snapshot(buffer, size,
   generation)`. A zero result means the generation changed or the buffer was
   too small; read the generation and size again before retrying.

`otc_jgrpp_snapshot_frame()` identifies the JGRPP main-loop frame which
published the requested generation. The bridge holds no raw game pointers after
the save call returns.

## Rust reader contract

`otc-jgrpp-bridge` owns the Rust-side read boundary. Its
`JgrppSnapshotReader::request_and_read(attempts)` records the current
generation, requests a snapshot, and polls at most `attempts` times for a newer
non-zero generation. It returns `Ok(None)` when no fresh non-empty snapshot is
published in that interval.

`read_current(attempts)` reads an already published snapshot without making a
request. On a stable read it returns `JgrppSnapshot`, containing `bytes::Bytes`,
the published generation, and the source main-loop frame. A zero generation or
zero length is `Ok(None)`. The reader retries when the C ABI returns zero from
copy or the generation changes after copying; after exhausting its attempts it
returns `SnapshotChanged`. Any non-zero copy length which does not match the
queried size is reported as `InconsistentCopy`.

`SnapshotBridge` is public so an embedding host can supply a test or alternate
bridge to `JgrppSnapshotReader::from_bridge`; ordinary production code uses
`JgrppSnapshotReader::native()`. Native symbols are still not declared in
normal builds. Consumers must opt into the `native-jgrpp` feature and link the
patched JGRPP executable or library before calling `native()`.

The OTC engine's `JgrppSimBackend` requests a new snapshot for every map demand
then reads only stable, already published bridge bytes. It does not retain or
fall back to `MockSim`. If the bridge has not published a non-empty snapshot,
the game server replies with `ServerError(General)` and the client must retry
after a JGRPP game-loop pass.

## Build

The preparation script applies both ordered patches to a new detached JGRPP
worktree:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/prepare_jgrpp_otc_client.ps1 -Destination target/jgrpp-otc-client
cmake -S target/jgrpp-otc-client -B target/jgrpp-otc-build -G Ninja -DOPTION_DEDICATED=OFF -DCMAKE_BUILD_TYPE=RelWithDebInfo
cmake --build target/jgrpp-otc-build --target openttd
```

This bridge only makes immutable map snapshots available to OTC. It does not yet
make a JGRPP game executable over the OTC protocol, nor does it queue or execute
Rust-originated commands. Those additions require a separately reviewed,
main-thread-only command bridge.
