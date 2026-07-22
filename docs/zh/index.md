---
layout: home
title: OpenTTD Cluster
hero:
  name: OpenTTD Cluster
  text: 面向 OTC / JGRPP 的 Rust 服务运行时重写
  tagline: 将网络、管理、存储、指标与集群控制收敛到同一个 workspace。
  actions:
    - theme: brand
      text: 先看架构
      link: /zh/architecture
    - theme: alt
      text: English Home
      link: /
features:
  - title: 清晰的模块边界
    details: 协议、游戏服务端、管理端、集群、存储和引擎都拆在独立 crate 中。
  - title: VitePress 文档
    details: 同一套 docs 目录同时提供英文和简体中文文档。
  - title: 实用的集成路径
    details: 默认入口是 standalone 运行时，C++ 桥接仍然是实验性方案。
---

## 快速入口

- [仓库 README](https://github.com/Maicarons/Openttd-Cluster)
- [架构](./architecture)
- [协议说明](./protocol-game)
- [服务端状态机](./server-state-machine)
- [FFI](./ffi)
- [加密](./crypto)
- [链接](./linking)
- [性能](./performance)
- [任务列表](./tasks)

## 目录

仓库按 Rust workspace 组织：

- `crates/` 放当前运行时 crate。
- `cpp-bridge/` 放实验性的 C++ 宿主桥接。
- `config/`、`deploy/`、`scripts/`、`tests/` 放运行与交付资产。
- `refs/` 保存 OpenTTD 和 JGRPP 的上游参考源码。
