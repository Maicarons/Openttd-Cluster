# 游戏协议

游戏协议是 JGRPP/OpenTTD 客户端用来加入并游玩的 TCP 流。
OTC 保持线缆格式和包顺序与上游兼容，这样未修改的客户端也能连上来。

## 线缆格式

游戏 TCP 连接上的每一个包都使用同一种信封结构：

```
+--------+--------+------------------------+
| size   | type   | payload ...            |
| u16 LE | u8     | (小端字段)             |
+--------+--------+------------------------+
```

- `size` —— `u16` 小端，**包含自身这 2 个字节**。所以一个只有 1 字节类型、没有负载的包，`size = 3`。
- `type` —— `u8` 包类型标识符（见下表）。
- `payload` —— 类型相关字段，所有整数均为小端。
- 头部开销 = `PACKET_SIZE_BYTES (2) + PACKET_TYPE_BYTES (1) = 3` 字节。
- 字符串以 `\0` 结尾（`字节` 后跟一个 `0x00`）。
- 边界：`3 <= size <= TCP_MTU (32767)`。普通包使用 `COMPAT_MTU (1460)` 作为软上限；地图数据分片可以用满 `TCP_MTU`。
- 常量在 `otc-constants`，编解码器在 `otc-proto-game`。

## 包类型

方向：**C→S** = 客户端→服务器，**S→C** = 服务器→客户端。

| 类型                       | 值    | 方向  | 用途 / 负载                                            |
|----------------------------|-------|------|--------------------------------------------------------|
| ServerFull                 | 0     | S→C  | 服务器已满（无负载）                                  |
| ServerBanned               | 1     | S→C  | 客户端被封禁                                          |
| ClientJoin                 | 2     | C→S  | `revision: str`, `newgrf_version: u32`                |
| ServerError                | 3     | S→C  | `error_code: u8`                                       |
| ClientUnused               | 4     | C→S  | 保留                                                   |
| ServerUnused               | 5     | S→C  | 保留                                                   |
| ServerGameInfo             | 6     | S→C  | `NetworkServerGameInfo`（名称、是否专用、地图尺寸、地形、公司数、玩家数、日历日期、NewGRF…） |
| ClientGameInfo             | 7     | C→S  | 客户端侧信息回显                                      |
| ServerNewGame              | 8     | S→C  | 服务器开始新游戏                                      |
| ServerShutdown             | 9     | S→C  | 服务器关闭                                            |
| ServerAuthenticationRequest| 10    | S→C  | `method: u8`, `server_pubkey: 32`, `kex_nonce: 24`    |
| ClientAuthenticationResponse| 11   | C→S  | `client_pubkey: 32`, `mac: 16`, `msg: 8`（加密证明）  |
| ServerEnableEncryption     | 12    | S→C  | `encryption_nonce: 24` —— 之后的包走 AEAD 加密        |
| ClientIdentify             | 13    | C→S  | `client_name: str`, …                                 |
| ServerCheckNewGrfs         | 14    | S→C  | `grf_count: u8`，随后是 `grf_id` 列表                 |
| ClientNewGrfsChecked       | 15    | C→S  | 确认（无负载）                                        |
| ServerWelcome              | 16    | S→C  | `client_id: u32`                                       |
| ServerClientInfo           | 17    | S→C  | 某个客户端的公开信息                                  |
| ClientGetMap               | 18    | C→S  | 请求地图                                              |
| ServerWaitForMap           | 19    | S→C  | 服务器忙，请等待                                      |
| ServerMapBegin             | 20    | S→C  | 地图传输开始                                          |
| ServerMapSize              | 21    | S→C  | `size: u32` 地图总字节数                              |
| ServerMapData              | 22    | S→C  | `chunk: bytes`（最多 TCP_MTU）                        |
| ServerMapDone              | 23    | S→C  | 地图传输结束                                          |
| ClientMapOk                | 24    | C→S  | 地图已接收                                            |
| ServerClientJoined         | 25    | S→C  | 本客户端已加入                                        |
| ServerFrame                | 26    | S→C  | `frame: u32`, `frame_max: u32`                        |
| ClientAck                  | 27    | C→S  | `frame: u32` 确认                                      |
| ServerSync                 | 28    | S→C  | 周期性全量状态同步                                    |
| ClientCommand              | 29    | C→S  | 一条玩家命令                                          |
| ServerCommand              | 30    | S→C  | 命令回放（同步 / 旁观）                               |
| ClientChat                 | 31    | C→S  | 聊天消息                                              |
| ServerChat                 | 32    | S→C  | 广播聊天                                              |
| ServerExternalChat         | 33    | S→C  | 来自外部源的聊天                                      |
| ClientRemoteConsoleCommand | 34    | C→S  | 客户端发来的 RCON                                     |
| ServerRemoteConsoleCommand | 35    | S→C  | RCON 输出                                             |
| ClientMove                 | 36    | C→S  | 移动客户端 / 公司                                     |
| ServerMove                 | 37    | S→C  | 移动结果                                              |
| ClientSetName              | 38    | C→S  | 改名                                                  |
| ServerConfigurationUpdate  | 39    | S→C  | 配置变更                                              |
| ClientQuit                 | 40    | C→S  | 离开                                                  |
| ServerQuit                 | 41    | S→C  | 其他客户端离开                                        |
| ClientError                | 42    | C→S  | 客户端错误上报                                        |
| ServerErrorQuit            | 43    | S→C  | 客户端因错误掉线                                      |

## 加入 / 认证流程

```
C->S  ClientJoin
S->C  ServerGameInfo
S->C  ServerAuthenticationRequest   (method, server_pub, kex_nonce)
C->S  ClientAuthenticationResponse  (client_pub, mac, msg)
S->C  ServerEnableEncryption        (encryption_nonce)
C->S  ClientIdentify
S->C  ServerCheckNewGrfs
C->S  ClientNewGrfsChecked
S->C  ServerWelcome                 (client_id)
C->S  ClientGetMap
S->C  ServerMapBegin / ServerMapSize / ServerMapData* / ServerMapDone
C->S  ClientMapOk
S->C  ServerClientJoined
```

`ServerClientJoined` 之后连接进入实时状态。独立 MVP 在 `otc-link-smoke --protocol` 和本地测试时可能走简化路径，认证/加密包携带占位（空）负载；生产加密路径由 `otc-crypto` 实现，详见 [crypto.md](./crypto.md)。

## 实时流程

```
S->C  ServerFrame(frame, frame_max)
C->S  ClientAck(frame)
...   ClientCommand / ServerCommand 成对推进模拟
S->C  ServerSync (周期性)
```

帧以固定节拍推进。客户端确认自己已应用的最高连续帧；服务器用 `frame_max` 限制客户端可以超前多少。

## 参考

- Crate：`otc-proto-game`（编解码）、`otc-crypto`（认证/加密）、`otc-constants`（尺寸 / 版本）、`otc-game-info`（`NetworkServerGameInfo`）。
- 上游：`refs/OpenTTD/src/network/core/packet.cpp` 与 `tcp_game.h`。
