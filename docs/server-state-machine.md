# Server client state machine

From network_server.h ClientStatus:

Inactive -> AuthGame -> Identify -> NewGrfsCheck -> Authorized
 -> MapWait -> Map -> DoneMap -> PreActive -> Active

Mock join path (tests/standalone): ClientJoin -> Authorized + map transfer -> Active

FFI: host calls otc_server_on_frame each game tick.
