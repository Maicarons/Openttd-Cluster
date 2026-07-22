---
layout: home
title: OpenTTD Cluster
hero:
  name: OpenTTD Cluster
  text: Rust server-runtime rewrite for OTC / JGRPP
  tagline: Network, admin, storage, metrics, and cluster control in a single workspace.
  actions:
    - theme: brand
      text: Start with Architecture
      link: /architecture
    - theme: alt
      text: 中文首页
      link: /zh/
features:
  - title: Clear module boundaries
    details: Protocol, game server, admin, cluster, storage, and engine code live in separate crates.
  - title: VitePress docs
    details: English and Simplified Chinese documentation are served from the same docs tree.
  - title: Practical integration path
    details: The standalone runtime is the default entry point; the C++ bridge remains experimental.
---

## Quick links

- [Repository README](https://github.com/Maicarons/Openttd-Cluster)
- [Architecture](./architecture)
- [Protocol notes](./protocol-game)
- [Server state machine](./server-state-machine)
- [FFI](./ffi)
- [Crypto](./crypto)
- [Linking](./linking)
- [Performance](./performance)
- [Task list](./tasks)

## Layout

The repository is organized around a Rust workspace:

- `crates/` contains the active runtime crates.
- `cpp-bridge/` contains the experimental C++ host bridge.
- `config/`, `deploy/`, `scripts/`, and `tests/` hold operational assets.
- `refs/` keeps upstream OpenTTD and JGRPP references for parity work.

See the Chinese version at [docs/zh/](./zh/).
