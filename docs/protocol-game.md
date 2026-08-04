# Game Protocol

The game protocol is the TCP stream a JGRPP/OpenTTD client uses to join and play.
OTC keeps the wire format and packet order compatible with upstream so an
unmodified client can connect.

## Wire format

Every packet on the game TCP connection uses the same envelope:

```
+--------+--------+------------------------+
| size   | type   | payload ...            |
| u16 LE | u8     | (little-endian fields) |
+--------+--------+------------------------+
```

- `size` — `u16` little-endian, **includes its own 2 bytes**. A packet with a
  1-byte type and no payload therefore has `size = 3`.
- `type` — `u8` packet discriminator (see the table below).
- `payload` — type-specific fields; all integers are little-endian.
- Header overhead = `PACKET_SIZE_BYTES (2) + PACKET_TYPE_BYTES (1) = 3` bytes.
- Strings are nul-terminated (`bytes` followed by a single `0x00`).
- Bounds: `3 <= size <= TCP_MTU (32767)`. Normal packets are built with a
  `COMPAT_MTU (1460)` soft limit; map-data chunks may use the full `TCP_MTU`.
- Constants live in `otc-constants`; the codec is `otc-proto-game`.

## Packet types

Direction: **C→S** = client→server, **S→C** = server→client.

| Type                       | Value | Dir  | Purpose / payload                                        |
|----------------------------|-------|------|----------------------------------------------------------|
| ServerFull                 | 0     | S→C  | server is full (no payload)                             |
| ServerBanned               | 1     | S→C  | client banned                                           |
| ClientJoin                 | 2     | C→S  | `revision: str`, `newgrf_version: u32`                  |
| ServerError                | 3     | S→C  | `error_code: u8`                                         |
| ClientUnused               | 4     | C→S  | reserved                                                 |
| ServerUnused               | 5     | S→C  | reserved                                                 |
| ServerGameInfo             | 6     | S→C  | `NetworkServerGameInfo` (name, dedicated, map size, landscape, companies, clients, calendar date, NewGRFs…) |
| ClientGameInfo             | 7     | C→S  | client-side info echo                                    |
| ServerNewGame              | 8     | S→C  | server starting a new game                              |
| ServerShutdown             | 9     | S→C  | server going down                                        |
| ServerAuthenticationRequest| 10    | S→C  | `method: u8`, `server_pubkey: 32`, `kex_nonce: 24`      |
| ClientAuthenticationResponse| 11   | C→S  | `client_pubkey: 32`, `mac: 16`, `msg: 8` (encrypted proof) |
| ServerEnableEncryption     | 12    | S→C  | `encryption_nonce: 24` — later packets AEAD-sealed     |
| ClientIdentify             | 13    | C→S  | `client_name: str`, …                                   |
| ServerCheckNewGrfs         | 14    | S→C  | `grf_count: u8`, then `grf_id` list                     |
| ClientNewGrfsChecked       | 15    | C→S  | ack (no payload)                                         |
| ServerWelcome              | 16    | S→C  | `client_id: u32`                                         |
| ServerClientInfo           | 17    | S→C  | a client's public info                                  |
| ClientGetMap               | 18    | C→S  | request map                                             |
| ServerWaitForMap           | 19    | S→C  | server busy, wait                                        |
| ServerMapBegin             | 20    | S→C  | map transfer start                                      |
| ServerMapSize              | 21    | S→C  | `size: u32` total map bytes                             |
| ServerMapData              | 22    | S→C  | `chunk: bytes` (up to TCP_MTU)                          |
| ServerMapDone              | 23    | S→C  | map transfer end                                        |
| ClientMapOk                | 24    | C→S  | map accepted                                            |
| ServerClientJoined         | 25    | S→C  | this client is now joined                              |
| ServerFrame                | 26    | S→C  | `frame: u32`, `frame_max: u32`                          |
| ClientAck                  | 27    | C→S  | `frame: u32` acknowledged                               |
| ServerSync                 | 28    | S→C  | periodic full-state sync                                |
| ClientCommand              | 29    | C→S  | a player command                                        |
| ServerCommand              | 30    | S→C  | command replay (sync / observers)                       |
| ClientChat                 | 31    | C→S  | chat message                                            |
| ServerChat                 | 32    | S→C  | broadcast chat                                          |
| ServerExternalChat         | 33    | S→C  | chat from an external source                            |
| ClientRemoteConsoleCommand | 34    | C→S  | RCON from client                                        |
| ServerRemoteConsoleCommand | 35    | S→C  | RCON output                                             |
| ClientMove                 | 36    | C→S  | move client / company                                   |
| ServerMove                 | 37    | S→C  | move result                                             |
| ClientSetName              | 38    | C→S  | rename                                                  |
| ServerConfigurationUpdate  | 39    | S→C  | config changed                                          |
| ClientQuit                 | 40    | C→S  | leave                                                   |
| ServerQuit                 | 41    | S→C  | another client left                                     |
| ClientError                | 42    | C→S  | client error report                                     |
| ServerErrorQuit            | 43    | S→C  | client dropped on error                                 |

## Join / auth flow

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

After `ServerClientJoined` the connection is live. The standalone MVP may run a
relaxed path where the auth/encryption packets carry placeholder (empty)
payloads for `--smoke` and local testing; the production crypto path is
implemented in `otc-crypto` and described in [crypto.md](./crypto.md).

## Live flow

```
S->C  ServerFrame(frame, frame_max)
C->S  ClientAck(frame)
...   ClientCommand / ServerCommand pairs advance the simulation
S->C  ServerSync (periodic)
```

Frames advance on a fixed tick. Clients ack the highest contiguous frame they
have applied; the server uses `frame_max` to bound how far ahead a client may be.

## References

- Crates: `otc-proto-game` (codec), `otc-crypto` (auth/encryption),
  `otc-constants` (sizes / revision), `otc-game-info` (`NetworkServerGameInfo`).
- Upstream: `refs/OpenTTD/src/network/core/packet.cpp` and `tcp_game.h`.
