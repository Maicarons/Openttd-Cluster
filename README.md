# OpenTTD Cluster

OpenTTD Cluster is a Rust workspace for the OTC / JGRPP server-runtime rewrite.
The active runtime keeps simulation in C++ and moves networking, admin, storage,
metrics, and cluster control into Rust crates.

Documentation:

- [English docs](docs/index.md)
- [中文文档](docs/zh/index.md)
- [Task list](docs/tasks.md)

## Repository Layout

- `crates/` active Rust crates for the runtime, protocol, admin, cluster, and tools
- `cpp-bridge/` experimental C++ host bridge and link-smoke sample
- `config/` example runtime configuration
- `deploy/` Docker and Kubernetes deployment assets
- `docs/` VitePress documentation site and reference notes
- `patches/` JGRPP patch series used for the experimental integration path
- `proto/` canonical protocol schema files
- `refs/` upstream OpenTTD and JGRPP references used as parity sources
- `scripts/` local helper scripts
- `tests/` integration and protocol tests

## Workspace Overview

| Crate | Role |
|-------|------|
| `otc-constants` | Shared network constants and revision helpers |
| `otc-proto-game` | Game packet framing and codec |
| `otc-proto-admin` | Admin protocol framing |
| `otc-crypto` | Authentication and session crypto |
| `otc-game-info` | `NetworkGameInfo` serialization |
| `otc-command-bus` | Frame-bound command queue |
| `otc-udp-query` | UDP discovery response |
| `otc-admin-server` | Admin service runtime |
| `otc-game-server` | Client state machine and TCP game server |
| `otc-storage` | Snapshot persistence helpers |
| `otc-metrics` | In-memory counters and text/JSON export |
| `otc-cluster` | Cluster directory and heartbeat fabric |
| `otc-ffi` | C ABI for host integration |
| `otc-engine` | Runtime aggregator that wires the services together |
| `otc-standalone` | Standalone executable for local runs and tests |
| `otc-bench` | Local micro-benchmarks |
| `otc-link-smoke` | Host-link smoke test |
| `otc-jgrpp-bridge` | JGRPP snapshot bridge |

The legacy controller / worker / gateway prototype remains under
`crates/otc-legacy/` and is kept out of the active runtime path.

## Development

```bash
cargo test --workspace
cargo build -p otc-standalone --release
cargo run -p otc-standalone -- --smoke --bind 127.0.0.1 --game-port 13979 --admin-port 13977
```

Docs site:

```bash
cd docs
npm install
npm run dev
```

## Architecture Notes

- The current decoupling boundary is Rust runtime vs C++ simulation.
- `otc-engine` is the orchestration layer; the protocol and service crates stay
  independently testable.
- The C++ bridge is experimental and not the default deployment path.
- Mock join remains the local/test path; native JGRPP integration is staged.

## License

GPL-2.0-only, matching the JGRPP / OpenTTD licensing model used by the
upstream references in `refs/`.

## 中文概览

本仓库是面向 OTC / JGRPP 的 Rust 重写工作区。
当前边界是：

- C++ 继续承担游戏仿真
- Rust 负责网络、管理端、存储、指标与集群控制
- `otc-engine` 负责把各个服务组装成运行时

详细说明请看：

- [中文文档](docs/zh/index.md)
- [任务列表](docs/tasks.md)
