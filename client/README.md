# client/ — otc（JGRPP fork）客户端

> **真正的客户端就是带 OTC 补丁的 JGRPP 游戏本体（`openttd.exe`）。**
> 它不是本仓库用 Rust 重写的东西——本项目只重写**服务器侧**网络栈，
> 客户端直接复用上游 JGRPP（见 `plan.md` §0 / §1.2 / §7）。

## 它是什么

OpenTTD / JGRPP 是**单二进制**设计：

| 启动方式 | 角色 |
|----------|------|
| `openttd.exe` | 交互式 GUI **客户端**（玩家用来连服、建公司、开车） |
| `openttd.exe -D` | **专用服务器**（无 GUI，后台跑地图/帧循环） |

本仓库通过 `cpp-bridge/` 的 FFI，把 Rust 的 OTC 服务器运行时（`otc-engine`）
**编进同一个 `openttd.exe`**，形成「一体二进制」。所以你手上的这个 `openttd.exe`
既是客户端、也是（带 Rust 网络栈的）服务器。这就是 `plan.md` 里说的终态
「与游戏一起编译为一个程序」。

源码在 `refs/jgrpp/`（基于 JGRPP v0.73.0），构建由 CMake 驱动，
Rust 侧经 `crates/otc-ffi` 静态链入。

## 构建客户端（= 构建 openttd.exe）

```bat
scripts\build_native_otc.bat
```

该脚本在 MSVC x64 环境下执行 `cmake --build`，产出：

- `target\jgrpp-otc-msvc-*-build\RelWithDebInfo\openttd.exe`（编译产物）
- 并覆盖进可运行布局 `target\jgrpp-otc-build\openttd.exe`
  （该目录已带 `baseset/`、`lang/`、`media/`，可直接运行）

> 客户端与专用服共用同一份构建，无需单独编译「客户端变体」。

## 运行客户端

```bat
client\run-client.bat              # 启动 GUI，手动从界面连服
client\run-client.bat localhost:3979   # 直接连本机 JGRPP 专用服
```

`run-client.bat` 会 `cd` 到 `target\jgrpp-otc-build\` 并启动 `openttd.exe`：

- 不带参数 → 打开游戏 GUI，你在主菜单里手动「连接服务器」
- 带 `host:port` → 以客户端模式直接连服（`openttd.exe -n host:port`）

POSIX 等效命令（在已编译出 `openttd` 的系统上）：

```bash
cd target/jgrpp-otc-build && ./openttd            # GUI
cd target/jgrpp-otc-build && ./openttd -n host:port
```

## 兼容性

按 `plan.md` §7 兼容性矩阵：

| 服务端 | 本客户端（JGRPP 同主版本） |
|--------|----------------------------|
| OTC+JGRPP 一体（`-D` 专用服） | ✅ 必须可玩 |

> 注：本项目没有独立的 Rust 服务器进程。服务端就是上面这个 fork 二进制
> （`-D` 专用服）。端到端协议自测请用 `cargo run -p otc-link-smoke -- --protocol`。
> 拿客户端实测，请连 JGRPP 专用服（默认 3979）。

## 历史说明

本目录曾短暂放过一个 Rust 写的 `otc-client`（协议冒烟测试），
但那不是「客户端」——它只验证服务器握手。已按架构意图移除
（见 git 历史 `9d3292a`）。真正的客户端就是上面这个 JGRPP 游戏。
