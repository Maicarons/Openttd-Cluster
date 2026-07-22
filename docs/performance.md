# Performance

This page explains what performance numbers mean in this project.

## What you are measuring

There are two different things here:

- the network/runtime side, which Rust owns;
- the simulation side, which still lives in C++.

That means some performance numbers are about joining, logging in, sending maps, or handling admin traffic. Other numbers are about actual game simulation speed.

## Local tests

The repository includes a few simple checks:

```powershell
cargo run -p otc-bench --release -- --clients 32 --rounds 2 --frames 200000
cargo run -p otc-bench --release -- --crypto --clients 16 --rounds 2
```

These are useful for answering questions like:

- how expensive is a login path;
- how expensive is encryption;
- how fast can the runtime advance frames.

## How to read the results

Use the numbers as relative guidance, not as a promise.

- Good join numbers on localhost do not mean remote WAN play will feel the same.
- A fast OTC smoke test does not prove the full GUI client experience.
- A build that links successfully does not prove the gameplay path is complete.

## What affects performance most

- packet count;
- map transfer size;
- encryption overhead;
- how many clients are connected;
- how much work the game simulation does per tick.

## What this project is trying to improve

The Rust side is meant to make the server easier to scale and observe.
The C++ simulation side remains the main cost for actual gameplay.
So the first wins usually show up in join handling, admin responsiveness, and server-side orchestration.

