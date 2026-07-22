---
layout: home
title: OpenTTD Cluster
description: 面向 OpenTTD/JGRPP 联机性能优化的服务器运行时。
hero:
  name: OpenTTD Cluster
  text: 面向 JGRPP 联机性能的服务器运行时
  tagline: 在保留 JGRPP 权威游戏模拟的前提下，把网络、管理、指标、存储和未来集群编排放进 Rust 运行时。
  image:
    src: /otc-mark.svg
    alt: OpenTTD Cluster 标识
  actions:
    - theme: brand
      text: 下载
      link: /zh/download
    - theme: alt
      text: 入门
      link: /zh/getting-started
    - theme: alt
      text: 跟进 JGRPP 上游
      link: /zh/jgrpp-upstream
features:
  - title: 跟随当前 JGRPP
    details: 项目目标是持续跟进 JGRPP 上游。0.73.0 补丁只是历史验证基线，不是版本上限。
  - title: Rust 负责服务器运行时
    details: 会话、管理端口、指标、存储和调度由 Rust 承担，JGRPP 继续负责真正的游戏规则和模拟。
  - title: 下载优先的文档站
    details: 发布资产、源码压缩包、启动指南和客户端指南都集中在清晰入口里。
  - title: 可重复的上游合并流程
    details: 维护者可以按教程把 OTC 补丁重放到最新 JGRPP，验证后再更新发布基线。
---

## 这个项目解决什么

OpenTTD Cluster 是围绕 OpenTTD/JGRPP 联机服务器性能和可运维性编写的项目。它不急着重写整套游戏规则，而是让 JGRPP 继续作为权威模拟层，把服务器侧运行时拆到 Rust 中演进。

文档站按三类读者组织：

- 只想运行的用户：从 [下载](/zh/download) 和 [入门指南](/zh/getting-started) 开始；
- 需要客户端或打包的用户：看 [JGRPP 客户端指南](/zh/jgrpp-otc-client)；
- 维护者：看 [架构](/zh/architecture)、[协议参考](/zh/protocol-game) 和 [跟进 JGRPP 上游](/zh/jgrpp-upstream)。
