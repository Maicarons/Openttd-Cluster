# FFI thread model

- C++ simulation: single main thread
- Rust network: tokio multi-thread runtime inside `OtcEngine`
- `otc_server_on_frame` / `otc_server_poll`: safe to call from main thread
- Nested runtimes: engine uses `block_on_safe` so tests under `#[tokio::test]` work
- Future command callbacks from Rust to C++ must enqueue to main thread

## ABI (`cpp-bridge/otc_ffi.h`)

| Symbol | Purpose |
|--------|---------|
| `otc_init_logging` | tracing filter |
| `otc_server_init` | start game+admin (mock join flag) |
| `otc_server_init_ex` | + metrics port, cluster, snapshot dir |
| `otc_server_on_frame` | advance frame / commit commands |
| `otc_server_poll` | reserved drain hook |
| `otc_server_active_clients` | concurrent clients |
| `otc_server_frame` | current frame counter |
| `otc_server_metrics_prometheus` | NUL-terminated text (valid until next call) |
| `otc_server_snapshot_now` | write snapshot if store configured |
| `otc_server_shutdown` | stop services |
| `otc_version` | `"otc-0.3.0"` |

Headers: `cpp-bridge/otc_ffi.h`  
CMake: `cpp-bridge/cmake/OtcServer.cmake` with `-DOTC_SERVER=ON`

## Native JGRPP mode

The normal Rust workspace and `otc-standalone` use `MockSim`. This keeps
development and protocol tests independent of a JGRPP executable.

When linking into the patched JGRPP 0.73.0 host, build `otc-ffi` with the
`native-jgrpp` feature:

```powershell
cargo build -p otc-ffi --release --features native-jgrpp
```

In that build, both `otc_server_init` and `otc_server_init_ex` select
`SimulationBackend::NativeJgrpp` unconditionally. The `mock_join` C argument
continues to control only whether crypto is skipped for development; it cannot
select `MockSim`. Every map request asks the patched JGRPP main-thread bridge
for a fresh network-save and sends only a previously published bridge snapshot.
Before the first stable snapshot exists, OTC sends the standard
`ServerError(General)` response and never sends mock map bytes. The client may
retry after JGRPP's next `GameLoop()` has serviced the request.

`cargo check -p otc-ffi --features native-jgrpp` verifies the feature boundary
without requiring the native JGRPP symbols. A final linked executable must
include the JGRPP patch described in `docs/jgrpp-sim-bridge.md`.
