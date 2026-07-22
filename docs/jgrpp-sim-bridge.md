# JGRPP Simulation Bridge

This page explains the part that connects the Rust server runtime to the real JGRPP game simulation.

## What this bridge does

The bridge lets Rust ask the game for two things:

- a real network-save snapshot of the current map;
- execution of raw client commands on the JGRPP main thread.

That is enough for the OTC runtime to keep network logic in Rust while still relying on the original game code for the actual simulation.

## Why it is read-only

Rust does not directly change the game world.
It asks JGRPP to produce authoritative data, then sends that data to the client.

This keeps the simulation rules in one place and avoids race conditions.

## How snapshots work

When Rust needs a map, it asks the bridge for one.
The bridge then:

1. waits for the JGRPP game loop to reach a safe point;
2. saves the current game as a network-safe snapshot;
3. publishes the bytes to Rust;
4. lets Rust copy those bytes into the game server response.

If no fresh snapshot is ready yet, Rust will tell the client to retry later.

## How commands work

Client commands arrive as raw packet payloads.
Rust keeps the bytes, but it does not interpret the game meaning of those bytes.
The bridge passes them back to JGRPP, which deserializes and executes them on the main thread.

That means:

- Rust controls the queue and the timing;
- JGRPP controls the actual game rule execution.

## What this means for users

You do not need to understand the bridge to play.
What matters is that the integrated host can now:

- answer with real map data;
- execute real game commands;
- keep the simulation in the original game code.

## When this is not enough

This bridge does not by itself prove that the whole client journey is complete.
To prove that, you still need the manual GUI test:

1. connect the patched client;
2. load the map;
3. execute a command;
4. disconnect;
5. reconnect.

If you want the lower-level details, read [FFI](./ffi) and [JGRPP Client Guide](./jgrpp-otc-client).

