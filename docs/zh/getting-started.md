---
title: 入门指南
description: 从一个干净的仓库副本跑起 OTC 的实际步骤。
---

# 入门指南

如果你只是想使用已经发布好的版本，先看[下载](/zh/download)。这条路径不需要你自己编译。

如果你是在从源码构建或测试项目，这一页会给你最短的起步路径。

## 你需要什么

- Windows 和 PowerShell
- Rust 工具链
- 给打过补丁的 JGRPP 主程序用的 MSVC Build Tools
- 一个与你要测试的 OTC 补丁基线匹配的 JGRPP 源码树

OTC 的目标是跟随当前 JGRPP。现有补丁目录是已验证基线；维护者在升级到新的上游标签或提交时，应先看 [跟进 JGRPP 上游](./jgrpp-upstream)。

## 先选路径

项目有两种运行方式：

1. 独立的 OTC 服务器。
2. 把 OTC 链接进可执行文件的打过补丁的 JGRPP 主程序。

如果你是新手，先从独立服务器开始。如果你想测试真正的游戏程序，就用打过补丁的主程序。

## 独立 OTC 服务器

把服务器跑在本地端口上：

```powershell
cargo run -p otc-standalone -- --bind 127.0.0.1 --game-port 3979 --admin-port 3977 --strict-auth
```

这样会得到：

- `3979` 游戏端口
- `3977` 管理端口
- 一个不依赖 JGRPP 的协议和管理测试环境

如果要快速自检后退出：

```powershell
cargo run -p otc-standalone -- --smoke --bind 127.0.0.1 --game-port 13979 --admin-port 13977
```

## 打过补丁的 JGRPP 主程序

用 MSVC 和当前文档基线对应的 OTC 补丁系列构建主程序：

```powershell
powershell -ExecutionPolicy Bypass -File scripts/prepare_jgrpp_otc_client.ps1 -Source refs/jgrpp -Destination target/jgrpp-otc-client
cmake -S target/jgrpp-otc-client -B target/jgrpp-otc-client-build -G "Visual Studio 17 2022" -A x64 -DOPTION_DEDICATED=ON -DOTC_SERVER=ON -DOTC_ROOT=G:\GitHub\Openttd-Cluster
cmake --build target/jgrpp-otc-client-build --target openttd --config RelWithDebInfo
```

从构建根目录启动，不要直接从 `RelWithDebInfo` 子目录里启动：

```powershell
$env:OTC_GAME_PORT = "13979"
$env:OTC_ADMIN_PORT = "13977"
Start-Process target\jgrpp-otc-client-build\RelWithDebInfo\openttd.exe -ArgumentList @("-D","127.0.0.1:13980","-g") -WorkingDirectory target\jgrpp-otc-client-build
```

你应该看到：

- `127.0.0.1:13980` 是原生 JGRPP 游戏端口
- `13979` 是 OTC 游戏端口
- `13977` 是 OTC 管理端口

## 怎么验证真的跑起来了

对已经运行着的主程序执行自检：

```powershell
cargo run -p otc-standalone -- --smoke-existing --strict-auth --game-port 13979 --admin-port 13977
```

预期输出：

```text
smoke existing ok game=13979 admin=13977
```

## 如果看起来不对

- 如果主程序弹出错误窗口，先确认你是在构建根目录里启动的。
- 如果没有端口监听，确认你启动时带了 `-g` 或存档路径。
- 如果自检失败，先跑 `cargo test --workspace` 再重新构建主程序。
