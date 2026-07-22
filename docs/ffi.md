# FFI Boundary

FFI means "foreign function interface". In this project, it is the small C-style bridge that lets the C++ game executable call into Rust, and lets Rust ask the C++ game code to do work on the main simulation thread.

## Why there is a bridge at all

The game logic already exists in C++ and is deeply tied to the original OpenTTD/JGRPP code.
Rust is better suited for the network server, admin port, metrics, and later cluster control.

The bridge lets both sides work together without merging them into one giant file.

## Simple rule

- C++ keeps the game truth.
- Rust keeps the server truth.
- The bridge moves data between them.

## Thread model

This is the part that matters most:

- C++ simulation stays on one main game thread.
- Rust networking may use multiple Tokio worker threads.
- Rust must not call gameplay functions directly from a worker thread.
- If Rust wants something from the game, it hands it to the C++ main thread first.

That rule keeps the game state from being corrupted by concurrent access.

## What the bridge exposes

The bridge provides simple functions for:

- starting and stopping the Rust runtime;
- advancing the runtime once per game tick;
- asking for the number of active clients;
- reading metrics;
- starting the native JGRPP-linked OTC host path.

## Native JGRPP mode

When the patched JGRPP host is built with `native-jgrpp`, the Rust runtime uses the real game-side bridge for:

- map snapshots;
- raw client command delivery;
- main-thread command execution.

This is what makes the integrated host behave like a real game server instead of a mock.

## What to remember

If you only remember one thing, remember this:

The bridge is there to keep Rust and C++ in one process while still respecting the game's single-thread simulation model.

For the exported symbols and build flags, see [Linking](./linking) and `cpp-bridge/otc_ffi.h`.

