# Game TCP protocol notes (from refs/OpenTTD)

## Framing
- u16 LE total size (includes size field)
- u8 PacketGameType
- payload, integers LE, strings NUL-terminated

## PacketGameType first 10 (stable)
0 ServerFull, 1 ServerBanned, 2 ClientJoin, 3 ServerError,
4 ClientUnused, 5 ServerUnused, 6 ServerGameInfo, 7 ClientGameInfo,
8 ServerNewGame, 9 ServerShutdown

See crates/otc-proto-game and src/network/core/tcp_game.h
