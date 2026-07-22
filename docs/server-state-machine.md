# Server State Machine

This page explains the path from "not ready" to "players can join."

## The join states

The server moves through a fixed sequence:

```text
Inactive -> AuthGame -> Identify -> NewGrfsCheck -> Authorized
        -> MapWait -> Map -> DoneMap -> PreActive -> Active
```

Meaning:

- `Inactive`: nothing is connected.
- `AuthGame`: the client started joining.
- `Identify`: the server learns who the client is.
- `NewGrfsCheck`: the server checks game-data compatibility.
- `Authorized`: the client passed the access checks.
- `MapWait`: the server is preparing map data.
- `Map`: the map is being sent.
- `DoneMap`: the client finished receiving the map.
- `PreActive`: the server is almost ready.
- `Active`: the client is fully in the game.

## What users actually care about

Most users only need three milestones:

1. join request accepted;
2. map received;
3. live play started.

If the client never reaches `Active`, the failure is usually in auth, revision matching, or map transfer.

## Why the state machine exists

The state machine keeps the server honest:

- it stops a client from playing before the map is ready;
- it gives the server a place to reject the wrong revision or bad credentials;
- it keeps startup work separate from the live game loop.

## Standalone versus integrated host

The standalone server can use a simpler mock path for protocol tests.
The integrated JGRPP host uses the real game-side data path so the client sees normal game behavior.

For packet timing, see [Game Protocol](./protocol-game).
