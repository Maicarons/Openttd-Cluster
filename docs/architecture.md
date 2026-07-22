# Architecture

This page explains the runtime split.

## What OTC is

OTC is a Rust server runtime around the JGRPP game simulation.

- Rust owns the server-facing work: network, admin port, metrics, storage, and cluster services.
- C++ keeps the authoritative simulation: map state, commands, save/load, and game rules.
- A small bridge moves data between the two sides inside one process.

## Why the split matters

The simulation is stable and tightly coupled to the game rules. Rewriting it first would be a bad trade.

Keeping the split gives the project three practical benefits:

- the server layer can change without changing game rules;
- the network and operations code can be tested on its own;
- later multi-node or cluster features can be added without moving the whole game.

## What users see

The integrated host can expose three ports:

- the native JGRPP game port;
- the OTC game port;
- the OTC admin port.

That means one executable can still behave like a normal JGRPP server on one port and an OTC server on another.

## Data flow

1. A client connects to the OTC game port.
2. Rust handles the handshake and session state.
3. When the server needs authoritative game data, Rust asks the C++ side.
4. C++ executes the simulation work on the main game thread.
5. Rust sends the result back to the client.

## What this is not

- not a full rewrite of the game engine;
- not a proxy sitting in front of a separate game server;
- not a cluster system that moves simulation work out of C++ yet.

For the low-level boundary details, read [FFI](./ffi) and [Server State Machine](./server-state-machine).
