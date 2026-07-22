# 服务端状态机

来自 `network_server.h` 的 `ClientStatus`：

```text
Inactive -> AuthGame -> Identify -> NewGrfsCheck -> Authorized
 -> MapWait -> Map -> DoneMap -> PreActive -> Active
```

测试和 standalone 的 mock 路径会跳过完整加密握手，直接进入可玩状态。

`otc-game-server` 负责把这套状态机从 OpenTTD 的网络服务器语义中抽出来。
