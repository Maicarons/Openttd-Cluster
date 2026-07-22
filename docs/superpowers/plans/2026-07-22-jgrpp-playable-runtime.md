# JGRPP Playable Runtime Plan

**Goal:** Replace the OTC mock simulation path with JGRPP 0.73.0 main-thread map and command bridges so the patched client can load a real game and participate in frames.

## Required Sequence

1. Add `0002-otc-sim-bridge.patch` for JGRPP 0.73.0. The patch exports C ABI functions that are called only from `GameLoop`: publish a `SaveWithFilter(..., SMF_NET_SERVER)` snapshot to a bounded byte buffer, expose frame state, and drain raw OTC command records into JGRPP's native command queue.
2. Add `otc-jgrpp-bridge-sys` and `otc-jgrpp-bridge` crates. Rust reads immutable published snapshots, submits raw command records to the C++ queue, and never calls simulation APIs from Tokio workers.
3. Replace `MockSim` in the FFI engine path with `JgrppSimBackend`; retain MockSim only for unit tests and explicit protocol fixtures.
4. Preserve full `ClientCommand` payloads in `otc-game-server` instead of the current placeholder `u32` fields. The C++ bridge deserializes them with JGRPP's existing command serializer and schedules them through its native frame queue.
5. Build a patched dedicated JGRPP+OTC binary, test a real patched GUI client through map load, command, disconnect/reconnect, then measure server CPU and map transfer.
6. Only after a single world is playable, attach cluster scheduling and snapshot recovery for independent worlds. A single game world remains process-owned.

## Gates

- No map-data implementation is accepted unless it originates from JGRPP `SaveWithFilter` with `SMF_NET_SERVER`.
- No command implementation is accepted unless its deserialization and execution occur on the JGRPP game thread.
- No release claim is made before patched GUI-client map load and one game command are observed manually.
