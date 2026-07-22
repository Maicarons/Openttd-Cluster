# 游戏协议说明

## 帧格式

- `u16` 小端总长度，包含长度字段本身
- `u8` `PacketGameType`
- 负载数据，整数均为小端，字符串以 `NUL` 结尾

## 稳定的前 10 个包类型

0 `ServerFull`
1 `ServerBanned`
2 `ClientJoin`
3 `ServerError`
4 `ClientUnused`
5 `ServerUnused`
6 `ServerGameInfo`
7 `ClientGameInfo`
8 `ServerNewGame`
9 `ServerShutdown`

实现对应在 `crates/otc-proto-game`，历史对照在 `refs/OpenTTD/src/network/core/tcp_game.h`。
