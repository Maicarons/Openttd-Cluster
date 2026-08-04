# otc-client — 独立 OpenTTD/OTC 游戏客户端（Rust）

OpenTTD Cluster 项目的**独立游戏客户端**：以 Rust 实现 OpenTTD/JGRPP 客户端网络协议，
连接 OTC 服务器、完成 X25519 握手、下载地图、跑帧循环 —— 也就是一个加入服的玩家客户端
走到 `Active` 状态所经历的全部步骤。

复用项目自有的 `otc-crypto`（客户端握手）与 `otc-proto-game`（编解码），因此与：

- `otc-standalone`（纯 Rust 服务器，lenient / strict-auth 两种模式都支持）
- 原生 `opc-ffi` 链入的 JGRPP 构建中由 **Rust OTC 引擎**负责的那部分游戏端口

协议互通。

## 构建

```bash
cargo build -p otc-client          # 仅本 crate
cargo build --workspace            # 整个 workspace（client 是成员）
```

产物：`target/debug/otc-client.exe`（或 `target/release/`）。

## 运行

```bash
# 连本地 Rust standalone（lenient 明文模式，默认 --game-port 3979）
./target/debug/otc-client.exe --host 127.0.0.1 --port 4379

# 指定玩家名、运行 30 秒后自动退出
./target/debug/otc-client.exe --port 4379 --name MyBot --run-secs 30

# 进入 Active 后发一条全局聊天再继续
./target/debug/otc-client.exe --port 4379 --chat "hello from rust client"
```

客户端会**自动识别服务器模式**：

- 收到 `ServerAuthenticationRequest` → 走 X25519 加密握手（`otc-crypto::ClientAuthState`），
  之后所有包加密收发（strict-auth 模式）。
- 否则按 lenient 明文模式处理 `ServerWelcome` / `ServerCheckNewGrfs` / 地图 / 帧。

## 它做了什么

1. `ClientJoin`（明文，带 `OTC_NETWORK_REVISION`）
2. 可选 X25519 握手 → `ClientAuthenticationResponse` → `ServerEnableEncryption` → 建立会话密钥
3. `ClientIdentify`
4. 处理 `ServerWelcome` / `ServerCheckNewGrfs`（回 `ClientNewGrfsChecked`）/ 地图下载
   （`ServerMapBegin`/`ServerMapSize`/`ServerMapData`/`ServerMapDone` → `ClientMapOk`）
5. 帧循环：收 `ServerFrame`，回 `ClientAck`；打印聊天 / 玩家加入
6. 退出时发 `ClientQuit`

## 快速自测

```bash
# 终端 A：起一个 Rust standalone（lenient）
./target/debug/otc-standalone.exe --game-port 4379 --web-port 9181

# 终端 B：客户端连它
./target/debug/otc-client.exe --port 4379
```

## 与「原生 JGRPP 游戏端口」的兼容性说明（已知差异）

目前本项目仓库里**直接运行**的 `openttd.exe`（专用服）其 3979 端口是由 **JGRPP 原生 C++ 服务器**
监听的（按构建的 git 哈希精确匹配 revision 字符串、并使用 OpenTTD 原生鉴权线格式——含方法计数前缀）。
本客户端针对的是 **Rust OTC 引擎**的协议方言（`openttd-jgrpp-0.73.0-otc-0.3.0` 版本号、`otc-crypto` 的
单方法握手线格式），因此：

- ✅ 可直连 `otc-standalone` 和 Rust OTC 引擎暴露的游戏端口；
- ⚠️ 尚不能直接加入原生 JGRPP 游戏端口（需补齐：发送 JGRPP 的 git-hash revision 字符串、
  以及 OpenTTD 原生「方法计数前缀」鉴权线格式）。

要打通「官方 JGRPP 客户端 ↔ Rust OTC 服务器」的双向兼容，是后续的一个明确待办项，不是本客户端的 bug。
