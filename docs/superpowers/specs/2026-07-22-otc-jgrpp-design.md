# OTC JGRPP Server Design

## Scope

OTC is an independent, Rust-rewritten multiplayer server for the JGRPP 0.73.0
game family. It advertises an `otc-x.y.z` network revision and is not required
to accept unmodified JGRPP clients.

The shipped JGRPP 0.73.0 client receives a minimal, version-gated OTC patch.
It supports both modes:

- Native JGRPP server: retain unmodified JGRPP network behavior.
- OTC server: recognize an `otc-x.y.z` server revision, select the OTC wire
  profile, and identify itself as an OTC client during join.

This replaces the previous multi-upstream-version objective. There is no
OpenTTD 15.3 target or version-selection launcher in this scope.

## Architecture

The C++ JGRPP simulation remains the authority for maps, savegames, game
commands, and frame execution. Rust owns the server-side transport, connection
state machines, authentication, packet scheduling, admin protocol, metrics,
and cluster control plane.

All calls that read or mutate simulation state cross a bounded main-thread
command queue. Rust worker threads never call JGRPP simulation code directly.
This allows concurrent network I/O and map transfer without compromising
deterministic simulation execution.

The OTC server version is configured once at build time and exposed as
`otc-x.y.z`. The matching client patch validates that prefix and protocol major
version before joining. Native JGRPP revision comparison remains unchanged for
non-OTC servers.

## Client Patch

The JGRPP 0.73.0 client patch is limited to network revision handling and the
OTC feature gate:

1. Detect `otc-<major>.<minor>.<patch>` in server game information.
2. Mark only supported OTC major versions compatible.
3. Select the OTC packet behavior only after that detection.
4. Send the OTC client revision during the join handshake.
5. Preserve the existing revision and protocol paths for every other server.

The server rejects a client that does not identify as a supported OTC client.
This avoids accidentally accepting a stock JGRPP client whose state-machine
semantics do not match OTC.

## Cluster Model

Clustering schedules independent game worlds across nodes. A world is owned by
one process at a time. Failover restores an autosave or snapshot on another
node, then clients reconnect. This release does not split one running game
simulation across machines.

## First Deliverable

The initial implementation milestone is one OTC dedicated server and one
patched JGRPP 0.73.0 client that can discover, join, load a real map, exchange
frames and commands, disconnect, and still connect to an unmodified JGRPP
server. It includes protocol golden tests plus a manual local-client smoke
test. Performance and multi-node failover are added after this end-to-end path
is proven.

## Non-Goals

- OpenTTD 15.3 support.
- Compatibility with stock OpenTTD or stock JGRPP clients.
- Distributed simulation of one world across nodes.
- Calling JGRPP simulation code from Rust worker threads.
