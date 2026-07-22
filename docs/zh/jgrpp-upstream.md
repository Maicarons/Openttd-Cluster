---
title: 跟进 JGRPP 上游
description: 如何把 OTC 集成补丁重放到更新的 JGRPP 上游版本。
---

# 跟进 JGRPP 上游

OTC 的目标是跟随当前 JGRPP，而不是永远停在最早验证过的补丁基线。`patches/jgrpp-0.73.0` 应当视为历史启动补丁集；当维护基线升级时，应创建新的 `patches/jgrpp-<version>/` 目录。

## 工作模型

- `refs/jgrpp` 是干净的 JGRPP 上游源码树。
- `target/jgrpp-otc-client` 是可随时丢弃的打补丁工作树。
- `patches/jgrpp-<version>/` 保存某个已验证 JGRPP 基线对应的 OTC 补丁集。
- Rust 仍负责服务器运行时，JGRPP 仍负责权威游戏模拟。

不要把 OTC 改动直接合进 `refs/jgrpp`。保持这个目录干净，后续审查上游差异才会清楚。

## 1. 刷新上游源码

如果本地还没有参考源码，先克隆：

```powershell
git clone https://github.com/JGRennison/OpenTTD-patches.git refs/jgrpp
```

然后获取最新上游状态：

```powershell
git -C refs/jgrpp fetch --tags origin
git -C refs/jgrpp status --short
```

`status` 输出应为空。如果不是空的，先处理这些本地改动再继续。

## 2. 选择新的基线

查看最新标签，并记录你准备支持的提交：

```powershell
git -C refs/jgrpp tag --sort=-version:refname | Select-Object -First 10
git -C refs/jgrpp rev-parse origin/master
```

公开发布包优先使用 JGRPP 标签版本。只有在明确需要某个尚未发布的上游修复时，才使用分支提交。

为选定基线创建一次性工作树：

```powershell
$JgrppBase = "jgrpp-<new-version>"
$Worktree = "target/jgrpp-upstream-$JgrppBase"
git -C refs/jgrpp worktree add --detach $Worktree $JgrppBase
```

## 3. 重放 OTC 补丁集

从最新已验证的 OTC 补丁目录复制一份：

```powershell
Copy-Item -Recurse patches\jgrpp-0.73.0 patches\jgrpp-<new-version>
```

逐个应用补丁，便于定位冲突：

```powershell
Get-ChildItem patches\jgrpp-<new-version>\*.patch | Sort-Object Name | ForEach-Object {
  git -C $Worktree apply --check $_.FullName
  git -C $Worktree apply $_.FullName
}
```

如果 `apply --check` 失败，先停下来检查受影响的上游文件，再修改补丁。多数冲突会落在这些区域：

- network revision 和 join 身份判断；
- 服务器列表兼容逻辑；
- 从主游戏线程导出快照；
- 原始客户端命令提交；
- CMake 主程序链接集成。

## 4. 审计上游行为变化

不要只机械修补冲突。先对比新旧 JGRPP 在补丁区域附近的实现：

```powershell
git -C refs/jgrpp diff jgrpp-0.73.0..$JgrppBase -- src/network src/saveload src/CMakeLists.txt
```

重点看语义变化：

- JGRPP 是否改变了多人游戏 revision 检查或版本字符串？
- 保存/加载路径是否改变了联机地图传输使用的网络存档格式？
- 命令序列化或执行是否移动到了新的队列或线程边界？
- CMake 的源码注册或 dedicated server 选项是否变化？

如果上游语义变了，应让 OTC 桥接代码跟随新的上游行为，而不是强行套用旧补丁形状。

## 5. 重新生成补丁

工作树能构建，或至少能干净应用后，先导出总 diff：

```powershell
git -C $Worktree diff -- src CMakeLists.txt > patches\jgrpp-<new-version>\0000-refresh.patch
```

正式发布前，再把 `0000-refresh.patch` 拆回原来的逻辑补丁：

- revision 握手；
- 模拟快照桥；
- 原始命令桥；
- FFI 主程序集成。

保持补丁顺序稳定，后续 rebase 会更容易审查。

## 6. 更新准备脚本

新基线验证通过后，更新 `scripts/prepare_jgrpp_otc_client.ps1`，让它接受新的 JGRPP 基线，并指向 `patches/jgrpp-<new-version>`。

脚本仍应在源码版本不匹配时尽早失败。对错误 JGRPP 版本静默尝试打补丁，比直接失败更危险。

## 7. 构建并验证

构建集成主程序：

```powershell
powershell -ExecutionPolicy Bypass -File scripts/prepare_jgrpp_otc_client.ps1 -Source refs/jgrpp -Destination target/jgrpp-otc-client
cmake -S target/jgrpp-otc-client -B target/jgrpp-otc-client-build -G "Visual Studio 17 2022" -A x64 -DOPTION_DEDICATED=ON -DOTC_SERVER=ON -DOTC_ROOT=G:\GitHub\Openttd-Cluster
cmake --build target/jgrpp-otc-client-build --target openttd --config RelWithDebInfo
```

然后验证自动化和已有主程序自检路径：

```powershell
cargo test --workspace
cargo run -p otc-standalone -- --smoke-existing --strict-auth --game-port 13979 --admin-port 13977
```

在宣布支持新 JGRPP 基线前，还必须做手动验证：

- 打过补丁的 GUI 客户端能通过 OTC 端口加入；
- 地图数据能加载进游戏世界；
- 至少一个真实游戏内命令能执行；
- 断开后可以重新连接；
- 原生 JGRPP 端口仍保持可用。

## 8. 发布新的基线

验证通过后，在文档和发布说明里写清楚：

- JGRPP 标签或提交；
- 使用的 OTC 补丁目录；
- 已知不支持的客户端版本；
- 发布资产使用的准确构建命令；
- 该基线对应的新 GitHub Release 和 tag。

不要原地覆盖旧的公开资产。每次支持的 JGRPP 补丁版或小版本升级，都应发布一个新的 GitHub Release，这样用户在需要兼容性回退时还能下载旧的已验证基线。

这条记录能让用户判断某个包到底跟随最新 JGRPP 发布版，还是某个特定的上游提交。
