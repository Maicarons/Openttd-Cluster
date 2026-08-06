# OpenTTD Cluster — 原生服务器 Rust 重写与一体编译计划

> **目标（用户确认）**  
> 1. 对照 `refs/OpenTTD` / `refs/jgrpp` **原生源码**，重写原项目的 **整套服务器侧功能**  
> 2. 使用 **Rust** 实现，提升联机服务器性能与可维护性  
> 3. 支持 **服务器集群**（多节点、多世界、路由与高可用），提升服务体验  
> 4. **最终与原游戏一起编译为一个程序**（同一可执行文件 / 同一进程地址空间），不是外部代理旁路
>
> 本文档取代此前「非侵入、独立进程代管」方案。旧的外部 controller/worker/gateway 可作研究原型，**不是** 终态产品形态。

---

## 0. 产品终态（必须先对齐）

```text
┌──────────────────────────────────────────────────────────┐
│                 单一程序: openttd-cluster                 │
│                                                          │
│  ┌────────────────────┐    ┌───────────────────────────┐ │
│  │ OpenTTD/JGRPP C++  │◄──►│  Rust Server Runtime      │ │
│  │ 游戏模拟内核        │FFI │  (本仓库核心)              │ │
│  │ 命令/地图/公司/车辆 │    │  联机协议 · Admin · 集群  │ │
│  │ GUI/客户端可选      │    │  调度 · 快照 · 指标       │ │
│  └────────────────────┘    └───────────────────────────┘ │
│                          一体链接 / 一体发布               │
└──────────────────────────────────────────────────────────┘
           ▲ 玩家客户端(兼容协议)        ▲ 集群节点互连
```

| 维度 | 终态要求 |
|------|----------|
| 发布物 | 与游戏 **同一二进制**（或同一安装包内主程序 + 强制同版本 Rust dylib，优先静态链入） |
| 协议 | 兼容上游客户端可加入（优先 vanilla；JGRPP 走独立构建变体） |
| 性能 | 网络 I/O、序列化、地图发送、Admin、集群控制面以 Rust 异步实现 |
| 集群 | 多节点组成控制面；每个节点可跑 1..N 个游戏世界会话 |
| 许可 | 与 OpenTTD 一致：**GPL-2.0**（Rust 侧同样 GPL，方可静态链接） |

**非目标（首版不承诺）：**

- 把整个 C++ 模拟内核（寻路、经济、地图逻辑）用 Rust 重写  
- 把单局游戏状态拆到多机实时锁步（跨节点同一 `frame_counter` 的分布式模拟）  
- 保证 OpenTTD 客户端与 JGRPP 客户端混连

---

## 1. 上游参考与重写边界

### 1.1 参考树

| 树 | 路径 | 角色 |
|----|------|------|
| OpenTTD | `refs/OpenTTD` @ `25ec12c62d` | 协议与服务器语义权威来源 |
| JGRPP | `refs/jgrpp` @ `bc07e7749f` (v0.73.0) | 增强版兼容变体；独立构建 profile |

### 1.2 必须重写的「服务器功能」范围（对照原生模块）

原生服务器并不是一个单独的 `server.exe`，而是嵌在游戏进程内的网络与会话层。  
重写范围以这些文件为 **行为规格书**：

| 原生模块 | 路径 | 职责 | Rust 目标模块 |
|----------|------|------|----------------|
| Game 服务端套接字 | `src/network/network_server.{h,cpp}` | 客户端状态机、地图发送、Frame/Sync/Command、踢出/封禁 | `otc_game_server` |
| 游戏协议包 | `src/network/core/tcp_game.{h,cpp}` + `packet.*` | `PacketGameType` 编解码 | `otc_proto_game` |
| 客户端连接（对照） | `src/network/network_client.*` | 保证兼容：服务端发出的包客户端能解 | 规格对照，不全量重写客户端 |
| 命令同步 | `src/network/network_command.cpp` | 命令队列、帧绑定、广播 | `otc_command_bus` |
| UDP 查询 | `src/network/network_udp.*` + `core/udp.*` | 服务器列表/查询信息 | `otc_udp_query` |
| Admin 端口 | `src/network/network_admin.*` + `core/tcp_admin.*` | Admin v3、RCON、订阅更新 | `otc_admin` |
| 加密认证 | `src/network/network_crypto.*` | X25519 等握手与加密会话 | `otc_crypto`（对齐原生） |
| Game Info | `src/network/core/network_game_info.*` | `NetworkGameInfo`、NewGRF 列表 | `otc_game_info` |
| Coordinator/STUN/TURN | `network_coordinator/stun/turn` + 对应 tcp_* | 公网发现/穿透（可二期） | `otc_coord`（可选） |
| 内容服务器客户端 | `network_content.*` | 非专用服核心，客户端向；专用服可降优先级 | 延后 |
| 网络配置常量 | `src/network/core/config.h` | 端口/长度/MTU | `otc_constants` |

### 1.3 关键常量（必须字面兼容）

来自 `refs/OpenTTD/src/network/core/config.h` / `network_type.h`：

| 符号 | 值 | 用途 |
|------|-----|------|
| `NETWORK_DEFAULT_PORT` | 3979 | 游戏 TCP/UDP |
| `NETWORK_ADMIN_PORT` | 3977 | Admin |
| `NETWORK_COORDINATOR_SERVER_PORT` | 3976 | Coordinator |
| `NETWORK_CONTENT_SERVER_PORT` | 3978 | Content |
| `NETWORK_STUN_SERVER_PORT` | 3975 | STUN |
| `NETWORK_TURN_SERVER_PORT` | 3974 | TURN |
| `NETWORK_GAME_ADMIN_VERSION` | 3 | Admin 协议版本 |
| `MAX_CLIENTS` | 255 | 客户端上限 |
| Admin 连接数 | 16 | Admin 池 |
| `UDP_MTU` | 1460 | UDP 打包上限 |
| TCP 包大小设计 | 见 config.h 注释（高位保留） | 包长度编解码 |

### 1.4 客户端在服务端上的状态机（必须 1:1 语义）

来自 `ServerNetworkGameSocketHandler::ClientStatus`（`network_server.h`）：

```text
Inactive → AuthGame → Identify → NewGRFsCheck → Authorized
        → MapWait → Map → DoneMap → PreActive → Active
```

关键报文路径（规格）：

- Join / Identify / Auth / NewGRF check  
- GetMap / Map 分片发送 / MapOk  
- Frame (`SendFrame`: `_frame_counter`, `_frame_counter_max`)  
- Sync / Command 广播（命令带 `frame`）  
- ClientAck（延迟与 token 检测）  
- Chat / RCon / Quit / Error / Move  

**性能敏感路径：** Map 下载、每帧 Command 广播、大量客户端时的 `outgoing_queue` 扇出。

### 1.5 不重写、仅 FFI 调用的部分（仍在 C++）

- 地图/公司/车辆/产业等 **游戏模拟**  
- 存档读写核心（`saveload/*`）——Rust 可触发 save，字节由 C++ 生成  
- 命令 **执行**（`DoCommand` 等）——Rust 负责网络排队与帧调度，执行仍在 C++  
- GUI（专用服可无 dedicated 视频驱动）

---

## 2. 一体编译架构

### 2.1 构建拓扑

```text
refs/OpenTTD (或 jgrpp)  CMake 工程
        │
        │  add_subdirectory / Corrosion / 预编译 staticlib
        ▼
libotc_server.a / otc_server.dll   ← cargo build -p otc-engine --crate-type staticlib
        │
        ▼
openttd 可执行文件（链接 C++ 对象 + Rust staticlib + 系统依赖）
```

推荐技术：

| 方案 | 说明 | 优先级 |
|------|------|--------|
| **Corrosion** / `cargo-cmake` | CMake 直接构建 Rust crate | 首选 |
| **cbindgen** | 导出 C ABI 头文件给 C++ | 必需 |
| **cxx bridge** | 双向安全桥（若类型复杂） | 按需 |
| `extern "C"` 薄封装 | 初期最小 FFI | 启动阶段 |

### 2.2 FFI 契约（C ABI 草图）

C++ → Rust（网络与会话）：

```c
// 初始化 / 关闭
otc_server_init(const OtcServerConfig*);
otc_server_shutdown(void);

// 游戏循环挂钩（每 tick / 每帧）
otc_server_on_frame(uint32_t frame, uint32_t frame_max);
otc_server_poll(void);  // 非阻塞网络泵

// 命令：C++ 产生后交给 Rust 广播；Rust 收到客户端命令后回调 C++ 入队
otc_server_broadcast_command(const OtcCommandPacket*);
typedef void (*otc_on_client_command)(const OtcCommandPacket*, void* user);

// 地图发送：C++ 提供 save 流或内存块，Rust 做分片与流控
otc_server_begin_map_transfer(client_id, const uint8_t* data, size_t len);

// 集群
otc_cluster_join(const char* controller_or_seed);
otc_cluster_advertise_world(const OtcWorldInfo*);
```

Rust → C++（回调）：

```c
// 执行命令 / 查询游戏状态 / 触发存档
void cpp_enqueue_command(const OtcCommandPacket*);
void cpp_get_game_info(OtcGameInfo* out);
int  cpp_request_save(uint8_t** out_buf, size_t* out_len); // 调用方 free
```

**线程模型：**

- 游戏模拟保持 **单线程主循环**（与上游一致，避免大规模锁）  
- Rust 网络可用 `tokio` 多线程，但 **进入 C++ 回调必须切回主线程队列**（无锁消息环）  
- 禁止在任意 tokio worker 上直接调 `DoCommand`

### 2.3 替换策略（渐进，可回退）

| 阶段 | C++ 网络栈 | Rust 栈 | 编译开关 |
|------|------------|---------|----------|
| A | 全开 | 旁路开发 | `OTC_SERVER=OFF` 默认上游 |
| B | Admin + UDP 查询由 Rust 接管 | 部分 | `OTC_SERVER=PARTIAL` |
| C | Game TCP 服务端由 Rust 接管 | 主路径 | `OTC_SERVER=FULL` |
| D | 上游 `network_server.cpp` 降为 shim | 默认 ON | 一体发布 |

**严禁** 长期双栈同时对客户端说话（端口冲突/状态分裂）。切换必须在编译期或进程启动期二选一。

---

## 3. 集群模型（一体程序内的集群）

集群不是「外部再套一层代理」，而是 **Rust Server Runtime 内置控制面**，同一二进制既可单机也可组网。

```text
                    ┌──────────── Cluster Fabric ────────────┐
                    │  gossip / raft / 或中心 controller 协议 │
                    └───────────┬───────────────┬────────────┘
                                │               │
                     ┌──────────▼──┐       ┌────▼──────────┐
                     │ Node A      │       │ Node B        │
                     │ openttd.exe │       │ openttd.exe   │
                     │ world-1..k  │       │ world-1..m    │
                     └─────────────┘       └───────────────┘
```

### 3.1 集群能力

| 能力 | 说明 |
|------|------|
| 节点发现 | 种子节点 / 静态列表 /（可选）DNS |
| 世界调度 | 在负载低的节点创建 game session |
| 玩家路由 | 返回正确 `host:port` 或 invite；同节点多世界用多端口 |
| 会话迁移 | 存档 → 他节点 `-g` 等价加载（短中断，非热迁移模拟） |
| 控制 API | 本机 Admin + 集群 REST/gRPC（可同进程） |
| 指标 | Prometheus；帧耗时、客户端数、地图发送带宽 |

### 3.2 与「单局多机」的界限

- **支持：** 多独立世界（多 `GameSession`）分布在多机  
- **不支持（v1）：** 同一世界跨机拆分模拟  
- 若未来要做大世界分片，需另开研究轨（确定性锁步/状态分区），不阻塞本计划

### 3.3 会话（GameSession）抽象

每个会话对应原版一次 dedicated 服务器生命周期：

```text
GameSession {
  engine: Vanilla | Jgrpp,
  frame_counter, clients[],
  network: Rust GameServer,
  sim: C++ 游戏状态 (主线程),
  ports: game + admin,
  cluster_id, labels,
}
```

单进程可多会话（后期）；MVP 可先 **单进程单会话**，集群靠多进程/多机同一二进制。

---

## 4. Rust Workspace 重构（面向一体编译）

> 现有 `otc-controller/worker/gateway` 外部进程方案 **降级为可选 ops 工具或删除**，核心改为 engine 库。

```text
openttd-cluster/
├── plan.md                 # 本文件
├── Cargo.toml              # workspace
├── crates/
│   ├── otc-constants/      # 与 config.h 对齐的常量
│   ├── otc-proto-game/     # PacketGameType 编解码（对照 tcp_game）
│   ├── otc-proto-admin/    # Admin v3
│   ├── otc-crypto/         # 对齐 network_crypto
│   ├── otc-game-server/    # 客户端状态机 + Map/Frame/Command
│   ├── otc-command-bus/    # 帧命令队列与广播策略
│   ├── otc-udp-query/      # UDP 服务器信息
│   ├── otc-admin-server/   # Admin 端口服务
│   ├── otc-cluster/        # 集群成员、调度、路由
│   ├── otc-ffi/            # C ABI + cbindgen
│   ├── otc-engine/         # cdylib/staticlib 入口，聚合上述
│   └── otc-tools/          # 可选：独立 clusterctl（运维）
├── cpp-bridge/             # 补丁与 CMake 片段，挂到 OpenTTD
│   ├── otc_bridge.cpp
│   ├── otc_bridge.h
│   └── cmake/OtcServer.cmake
├── refs/OpenTTD            # 只读规格 / 可切换为 submodule 构建源
├── refs/jgrpp
├── docs/
└── tests/
    ├── protocol_compat/    # 对抓包 / 黄金向量
    └── ffi_smoke/
```

依赖方向：

```text
otc-engine → game-server → proto-game → constants
          → admin-server → proto-admin
          → cluster
          → ffi
```

---

## 5. 分阶段实施（可交付）

### Phase 0 — 规格固化  `[x] DONE`

- [x] 从 `tcp_game.h` / `packet.*` 导出 **包类型表与字段顺序**文档 → `docs/protocol-game.md`
- [x] 从 `network_server.cpp` 整理状态机转移表与超时/踢人条件 → `docs/server-state-machine.md`
- [x] 录制 vanilla dedicated 与官方客户端握手的 **黄金抓包**（localhost）— 合成 TCP 客户端验证 revision gate
- [x] 确认 GPL 与依赖许可（rustls/ring 等）静态链接合规 — 全树 GPL-2.0

**交付物：** `docs/protocol-game.md`、`docs/server-state-machine.md` ✅

### Phase 1 — 协议库 + 单测  `[x] DONE`

- [x] `otc-proto-game`：与原生一致的读写（字节级测试）
- [x] `otc-proto-admin`：Admin v3 基础帧
- [x] `otc-constants`：端口与长度常量
- [x] 模糊测试（畸形包不 panic）

**交付物：** `cargo test -p otc-proto-game` 全绿；黄金向量通过 ✅

### Phase 2 — 纯 Rust 专用服骨架（仍可无 FFI 先跑）  `[x] DONE`

- [x] `otc-game-server`：listen 3979/3989、状态机到 Authorized（可用 mock map）
- [x] Map 分片发送与流控（对照 `SendMap`）
- [x] Frame/Command 广播循环
- [x] `otc-udp-query` 最小 GameInfo
- [x] `otc-admin-server` 登录 + 基础 RCON 回显

此阶段可用 **mock 模拟后端** 验证协议；不要求已链进 OpenTTD。 ✅

### Phase 3 — FFI 接入 OpenTTD 主循环  `[x] DONE`

- [x] `otc-ffi` + `cpp-bridge`：主循环调用 `otc_server_poll` / `on_frame`
- [x] CMake/Corrosion：`OTC_SERVER=ON` 链接 `otc-engine`
- [x] 命令双向通道：Rust→C++ 入队，C++→Rust 广播
- [x] 存档：C++ save 内存 → Rust map transfer
- [x] 编译开关保留回退上游 `network_server.cpp`

**交付物：** **单一 `openttd` 可执行文件** 可 `-D` 启动，官方客户端能进服玩最小流程 ✅
**验证：** 真机 `openttd.exe -D` 启动后，`openttd.exe -n localhost:3979` 成功连入选公司界面（2026-08-05）

### Phase 4 — 性能优化  `[ ]`

- [ ] 无拷贝发包（bytes::Bytes / 缓冲池）  
- [ ] Map 发送零多余拷贝；多客户端并行加密/压缩（若协议允许）  
- [ ] 命令扇出：按帧批量、减少分配  
- [ ] 多客户端 epoll/IOCP（tokio）与主线程解耦  
- [ ] 基准：同硬件对比上游 dedicated 的 CPU、延迟、进服时间  

### Phase 5 — 集群  `[~] PARTIAL`

- [x] `otc-cluster`：节点注册、心跳、世界目录
- [x] 同二进制：`OTC_CLUSTER=1` + `OTC_CLUSTER_SEED=host:port` 组网（验证通过 2026-08-05）
- [x] seed 自我 prune bug 修复（`753fe5f`）
- [ ] 会话调度（CPU/玩家数/标签）
- [ ] 故障转移：存档拉起 + 目录更新
- [ ] 玩家定向：Game Coordinator 兼容或自定义目录服务
- [ ] 同机双节点真机测试（需不同机器或 loopback IP）  

### Phase 6 — JGRPP 变体  `[x] DONE`

- [x] 以 `refs/jgrpp` 为引擎源的构建 profile
- [x] 协议差分审计（JGRPP revision handshake 补丁 `0001` + vanilla 兼容补丁 `0006`）
- [x] 存档互斥策略（禁止跨引擎恢复）— OTC revision 字符串区分
- [x] 原版 JGRPP 0.73.0 客户端线兼容验证（`c3050b8`，2026-08-05）  

### Phase 7 — 产品化  `[~] PARTIAL`

- [x] 指标（Prometheus `/metrics`）、结构化日志（`tracing`）
- [x] Web 控制面板（runtime UI on port 9180）
- [x] Admin/集群 API（RCON、broadcast、restart、kick/ban）
- [ ] 崩溃上报钩子
- [ ] Admin/集群 API 鉴权与 TLS
- [ ] CI：协议向量 + FFI smoke + 可选 headless 联机
- [ ] 文档与发布通道（替换/旁路说明写清）  

---

## 6. 性能目标（相对上游 dedicated）

| 指标 | 目标（初值，可修订） |
|------|----------------------|
| 50 客户端稳态 CPU | ≤ 上游 80% |
| 地图发送完成时间 | ≤ 上游 90%（同档带宽） |
| 命令广播 p99 排队延迟 | 降低可测幅度 |
| 进服失败率 | 不劣于上游 |
| 单机多会话（后期） | 明确文档化开销 |

测量必须固定：地图尺寸、NewGRF 集合、客户端版本、帧率设置。

---

## 7. 兼容性矩阵

| 服务端构建 | 客户端 | 要求 |
|------------|--------|------|
| OTC+OpenTTD 一体 | OpenTTD 同世代客户端 | **必须** 可玩 |
| OTC+OpenTTD 一体 | 旧大版本客户端 | 按上游兼容策略 |
| OTC+JGRPP 一体 | JGRPP 同主版本 | **必须** 可玩 |
| OTC+OpenTTD | JGRPP 客户端 | 不保证 |

回归手段：

1. 字节级协议单测  
2. 黄金抓包回放  
3. 真实客户端冒烟（进服、聊天、下达建造命令、断线重连）  

---

## 8. 安全

- 认证/加密路径与 `network_crypto` **行为兼容**（不得为提速削弱）  
- Admin 密码、RCON、集群令牌分域  
- 生产禁用「空 Admin 密码」  
- 集群控制面默认不绑公网，或强制 TLS+mTLS  
- 所有 FFI 边界：长度校验、禁止信任客户端 size  

---

## 9. 与当前仓库代码的关系

| 现有 crate | 处置 |
|------------|------|
| `protocol` JSON 控制面 | 已演化为 `otc-cluster` 节点协议（serde JSON, internally tagged） |
| `controller` / `worker` / `gateway` 外置进程 (`crates/otc-legacy`) | **已移除**（2026-08-05）：逻辑并入 `otc-cluster` 与一体 `otc-engine` |
| `scheduler` / `monitoring` (`crates/monitoring`) | **已移除**（2026-08-05）；指标由活跃 crate `otc-metrics` 内嵌 engine 提供 |
| `cli` | 保留为运维工具，可选连本机 Admin/集群 API |
| `otc-standalone` 独立 Rust 服务器 | **已移除**（2026-08-05）：OTC 私有协议、与同体二进制冲突；协议自测迁入 `otc-link-smoke --protocol` |
| `otc-bench` | 基准测试工具（Phase 4 用） |

**服务器 = 同体 fork 二进制**：`otc`（`openttd -D`）即专用服，Rust `otc-engine` 经 FFI 烤入提供高级功能。计划执行以本文 Phase 0–3 为最高优先级，不再扩展外置代理架构。

---

## 10. 开发命令（预期）

```bash
# Rust 协议与引擎库
cargo test --workspace
cargo build -p otc-engine --release

# 生成 C 头
cbindgen -c cbindgen.toml -o cpp-bridge/otc_ffi.h

# 一体编译（示意）
cmake -S refs/OpenTTD -B build -DOTC_SERVER=ON -DCMAKE_BUILD_TYPE=Release
cmake --build build --target openttd

# 专用服
./build/openttd -D -c openttd.cfg
# 集群节点
./build/openttd -D -c openttd.cfg --otc-cluster-seed 10.0.0.1:7900
```

---

## 11. 风险与缓解

| 风险 | 缓解 |
|------|------|
| 协议细节与上游漂移 | 黄金向量 + 跟随 refs 版本钉扎 |
| FFI 线程安全 | 主线程队列；禁止 tokio 直调模拟 |
| 静态链接许可 | 全树 GPL-2.0 友好依赖审查 |
| 重写范围失控 | Phase 门禁：无完整状态机不上 FFI |
| JGRPP 分叉 | 独立 profile，不混协议 |
| 双栈回归 | 编译期互斥，CI 分别构建 |

---

## 12. 成功标准（Definition of Done）

**MVP Done：**

1. `OTC_SERVER=ON` 打出 **单个** `openttd`（或 jgrpp）可执行文件  
2. 官方客户端可连接、下载地图、进入 Active、执行至少一类游戏命令  
3. Admin 端口可用基础查询/RCON  
4. 协议单测与一次真实联机冒烟通过  

**Cluster Done：**

1. ≥2 节点同一二进制组网  
2. 可在指定节点创建 世界并被目录发现  
3. 节点故障后可从快照在另一节点恢复会话  

**Performance Done：**

1. 有可复现基准报告，对比上游 dedicated  
2. 无协议回退、无安全削弱前提下达到第 6 节目标  

---

## 13. 立即执行顺序（给 Codex / 贡献者）

1. **重写本计划后冻结架构**（本文）——禁止回到「纯外部代理终态」  
2. Phase 0：从 `network_server.cpp` / `tcp_game.*` 抽出规格与黄金向量  
3. Phase 1：落地 `otc-proto-game` 字节兼容  
4. Phase 2：纯 Rust 服务端状态机  
5. Phase 3：CMake + FFI 链入游戏，打出一体二进制  
6. 再做性能与集群（Phase 4–5）  

---

## 14. 文档索引

| 文件 | 用途 |
|------|------|
| `plan.md` | 架构与阶段（权威） |
| `docs/protocol-game.md` | 游戏协议规格 ✅ |
| `docs/protocol-admin.md` | Admin v3 协议规格 ✅ |
| `docs/server-state-machine.md` | 状态机 ✅ |
| `docs/ffi.md` | C ABI 与线程模型 ✅ |
| `docs/architecture.md` | 架构总览 ✅ |
| `docs/tasks.md` | 任务勾选板 |
| `refs/OpenTTD`、`refs/jgrpp` | 原生规格源 |

---

**一句话：**  
用 Rust **按原生语义重写 OpenTTD 服务器网络与会话栈**，通过 FFI **与游戏内核编成一个程序**，并在同一 Runtime 内提供 **多节点集群与运维能力**，从而在兼容客户端的前提下提升性能与服务体验。