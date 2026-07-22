# OpenTTD Cluster

OpenTTD Cluster is a Rust server project for OpenTTD, built around JGRPP multiplayer support.
The current maintained JGRPP baseline is documented in the guide pages, and the project is intended
to keep supporting later JGRPP releases. The game simulation still runs in C++, while
Rust handles the network server, admin port, metrics, storage, and cluster-facing services.

If you want the practical path, start here:

- [Downloads](docs/download.md)
- [Start Guide](docs/getting-started.md)
- [JGRPP Client Guide](docs/jgrpp-otc-client.md)
- [Runtime Web UI](docs/runtime-web-ui.md)
- [Track JGRPP Upstream](docs/jgrpp-upstream.md)
- [Architecture](docs/architecture.md)
- [How the server works](docs/server-state-machine.md)

## What this project is for

- Run an OpenTTD/JGRPP dedicated server with a Rust runtime around it.
- Keep the simulation side in the original game code.
- Make the server easier to observe, automate, and later distribute across nodes.
- Keep the project aligned with newer JGRPP releases instead of stopping at one baseline.

## What already works

- Standalone OTC server for local protocol testing.
- Integrated MSVC build that links the Rust runtime into a patched JGRPP host.
- Native JGRPP server, OTC game port, and OTC admin port can run in one process.
- Automated smoke tests for the standalone server and the integrated host-link path.

## Quick commands

```powershell
cargo test --workspace
cargo run -p otc-standalone -- --smoke --bind 127.0.0.1 --game-port 13979 --admin-port 13977
cargo run -p otc-standalone -- --smoke-existing --strict-auth --game-port 13979 --admin-port 13977
```

For the patched JGRPP host, use the MSVC build described in
[docs/linking.md](docs/linking.md).

## Repository layout

- `crates/` Rust runtime, protocol, admin, storage, cluster, and tools
- `cpp-bridge/` C++ host bridge used by the patched JGRPP executable
- `docs/` technical reference and usage guides
- `patches/` JGRPP patch series
- `refs/` upstream OpenTTD and JGRPP reference sources
- `scripts/` helper scripts for preparing patched sources and running checks

## When to read what

- New user or operator: [docs/getting-started.md](docs/getting-started.md)
- Need to build the patched client: [docs/linking.md](docs/linking.md)
- Need to understand the design: [docs/architecture.md](docs/architecture.md)
- Need to understand packets or auth: [docs/protocol-game.md](docs/protocol-game.md) and [docs/crypto.md](docs/crypto.md)
