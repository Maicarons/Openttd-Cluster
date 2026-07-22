---
title: JGRPP 客户端指南
description: 如何把打过补丁的 JGRPP 客户端和 OTC 一起使用。
---

# JGRPP 客户端指南

这一页说明怎样把打过补丁的 JGRPP 客户端和 OTC 服务器运行时一起使用。

如果你只是想进入服务器，先看[下载](/zh/download)和下面的连接步骤。正常使用时不需要自己编译。

如果你是在维护构建，或者想自己给客户端打补丁，最后的构建部分才是给你的。

## 这个客户端是什么

当前已验证的补丁集会写在指南页里。OTC 的目标是随着后续 JGRPP 版本继续推进；维护者发布新的客户端基线前，应先按 [跟进 JGRPP 上游](./jgrpp-upstream) 验证。

它仍然是一个 JGRPP 游戏客户端，只是补丁改变了它和 OTC 服务器运行时通信的方式。

## 它能做什么

- 连接到 OTC 游戏端口；
- 保留同一构建里的原生 JGRPP 服务器能力；
- 与 [链接](./linking) 里描述的集成主程序配合工作。

## 怎么手动进入

1. 启动 OTC 服务器或者集成主程序。
2. 在打过补丁的 JGRPP 客户端里打开多人游戏。
3. 添加 OTC 服务器地址，例如 `127.0.0.1:13979`。
4. 连接并等待地图加载。
5. 确认你已经真正进入游戏世界，而不只是停在大厅里。

然后再做一次最小的人工校验：

1. 断开连接。
2. 重新连接。
3. 做一个真实的游戏操作，例如放一格道路、站点，或者执行一个会影响世界的命令。

这就是客户端和集成服务器真的在通信的最小人工证据。

## 怎么检查服务器还活着

对已经运行着的主程序执行自检：

```powershell
cargo run -p otc-standalone -- --smoke-existing --strict-auth --game-port 13979 --admin-port 13977
```

预期结果：

```text
smoke existing ok game=13979 admin=13977
```

## 给维护者看的构建说明

先用脚本准备打过补丁的源码树：

```powershell
powershell -ExecutionPolicy Bypass -File scripts/prepare_jgrpp_otc_client.ps1 -Source refs/jgrpp -Destination target/jgrpp-otc-client
cmake -S target/jgrpp-otc-client -B target/jgrpp-otc-client-build -G "Visual Studio 17 2022" -A x64 -DOPTION_DEDICATED=ON -DOTC_SERVER=ON -DOTC_ROOT=G:\GitHub\Openttd-Cluster
cmake --build target/jgrpp-otc-client-build --target openttd --config RelWithDebInfo
```

如果你只想要 GUI 客户端而不想要主程序集成，这一步仍然是必要的，因为它会应用 OTC 兼容性补丁。

## 如果失败了怎么办

- 如果客户端提示版本不匹配，先确认它走的是 OTC 兼容的服务器列表路径。
- 如果主程序弹出错误窗口，确认你是在构建根目录里启动，并且带了 `-g`。
- 如果地图一直没加载出来，先看服务器状态机和协议页，再改代码。
