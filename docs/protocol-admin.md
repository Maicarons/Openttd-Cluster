# Admin Protocol

The admin protocol is the TCP stream a watchdog / monitoring / RCON tool uses to
observe and control a running server. It uses the **same framing** as the game
protocol (a `u16` little-endian size that includes itself, then a `u8` type,
then the payload) and speaks **`NETWORK_GAME_ADMIN_VERSION = 3`**.

The codec lives in `otc-proto-admin`. The OTC web admin UI
(`/ui/admin/`) and its REST API (`/api/admin/*`) are thin wrappers that open
this connection server-side and expose RCON / polling over HTTP.

## Packet types

Direction: **A→S** = admin→server, **S→A** = server→admin.

| Type                | Value | Dir  | Purpose / payload                              |
|---------------------|-------|------|------------------------------------------------|
| AdminJoin           | 0     | A→S  | `password: str`, `name: str`                  |
| AdminQuit           | 1     | A→S  | leave                                          |
| AdminUpdateFrequency| 2     | A→S  | set update cadence for a class                |
| AdminPoll           | 3     | A→S  | request a snapshot of a class                 |
| AdminChat           | 4     | A→S  | send chat as server/admin                     |
| AdminRcon           | 5     | A→S  | `command: str`                                 |
| AdminGamescript     | 6     | A→S  | gamescript message                             |
| AdminPing           | 7     | A→S  | keep-alive                                     |
| AdminExternalChat   | 8     | A→S  | external chat source                           |
| ServerFull          | 100   | S→A  | server is full                                 |
| ServerBanned        | 101   | S→A  | admin banned                                   |
| ServerError         | 102   | S→A  | error                                          |
| ServerProtocol      | 103   | S→A  | `version: u8` (= 3) greeting                   |
| ServerWelcome       | 104   | S→A  | `server_name: str`, `revision: str`            |
| ServerNewGame       | 105   | S→A  | new game started                               |
| ServerShutdown      | 106   | S→A  | server shutting down                           |
| ServerDate          | 107   | S→A  | current calendar date                          |
| ServerClientJoin    | 108   | S→A  | a client joined                                |
| ServerClientInfo    | 109   | S→A  | client public info                             |
| ServerClientUpdate  | 110   | S→A  | client info changed                            |
| ServerClientQuit    | 111   | S→A  | a client left                                  |
| ServerClientError   | 112   | S→A  | client error                                   |
| ServerCompanyNew    | 113   | S→A  | company created                                |
| ServerCompanyInfo   | 114   | S→A  | company info                                   |
| ServerCompanyUpdate | 115   | S→A  | company info changed                           |
| ServerCompanyRemove | 116   | S→A  | company removed                                |
| ServerCompanyEconomy| 117   | S→A  | company economy snapshot                       |
| ServerCompanyStats  | 118   | S→A  | company statistics                             |
| ServerChat          | 119   | S→A  | chat broadcast                                 |
| ServerRcon          | 120   | S→A  | `colour: u16`, `result: str` (streamed)        |
| ServerConsole       | 121   | S→A  | server console line                            |
| ServerCmdNames      | 122   | S→A  | command name table                             |
| ServerCmdLogging    | 123   | S→A  | command log                                    |
| ServerGamescript    | 124   | S→A  | gamescript message                             |
| ServerRconEnd       | 125   | S→A  | `command: str` end of RCON output              |
| ServerPong          | 126   | S→A  | reply to AdminPing                             |

## Connect / join flow

```
A->S  AdminJoin (password, name)
S->A  ServerProtocol (version = 3)
S->A  ServerWelcome (server_name, revision)
A->S  AdminUpdateFrequency / AdminPoll   (subscribe to classes)
...   Server* update packets stream in
```

If the password is wrong the server sends `ServerError` / `ServerBanned` and
closes the connection. The OTC engine enforces the same password via its HTTP
admin login (`/api/admin/login`) and issues a bearer token; the web RCON console
then acts on the admin's behalf.

## RCON

```
A->S  AdminRcon (command)
S->A  ServerRcon (colour, line)      # repeated for multi-line output
S->A  ServerRconEnd (command)
```

`otc-proto-admin` builds these with `build_rcon_result(colour, result)` and
`build_rcon_end(command)`; the server-side `ServerRcon` carries a `u16` colour
used by clients to tint the line.

## Keep-alive

`AdminPing` is answered by `ServerPong`; tools should ping periodically so the
server does not time the admin out.

## References

- Crate: `otc-proto-admin` (codec), `otc-constants` (`NETWORK_GAME_ADMIN_VERSION`).
- Web surface: `otc-engine` HTTP handlers `/api/admin/login`, `/api/admin/rcon`,
  `/api/admin/overview`, `/api/admin/events`, `/api/admin/save`.
