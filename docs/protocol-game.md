# Game Protocol

This page explains the TCP protocol the client and server use to talk.

## What this page covers

The protocol defines:

- how a client starts a join;
- how the server accepts or rejects that join;
- how map data is transferred;
- how live game state and commands move back and forth.

## Packet shape

Most packets follow the same basic pattern:

1. length;
2. packet type;
3. payload.

You do not need the binary layout memorized to use the project. You do need the client and server to agree on field order and packet meaning.

## Join flow

The normal join path is simple:

1. the client asks to join;
2. the server checks revision and auth rules;
3. the server decides whether the client can continue;
4. if allowed, the server sends map data;
5. the client confirms the map and enters live play.

## Live flow

Once the game is active, the same loop repeats:

1. advance the frame;
2. send state changes;
3. accept player commands;
4. execute commands on the simulation side;
5. broadcast the result back.

## Project boundary

OTC does not invent a new game protocol.
It keeps the packet order and behavior close to what the JGRPP/OpenTTD client already expects, and Rust mainly decides when to send, retry, or reject.

For the field definitions, read the Rust crate `otc-proto-game` and the upstream reference in `refs/OpenTTD/src/network/core/tcp_game.h`.
