# OTC JGRPP Handshake Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let OTC advertise `otc-0.3.0`, accept only the matching patched JGRPP 0.73.0 client identity, while the patched client continues to use normal JGRPP identity for native servers.

**Architecture:** The Rust server owns the OTC revision contract and rejects a `ClientJoin` revision that is not an OTC revision with the supported major version. The JGRPP patch is distributed as a patch file and applied to a clean worktree at the `jgrpp-0.73.0` tag; it selects the join identity from the selected server's advertised revision without changing native-server behavior.

**Tech Stack:** Rust 2021, Tokio, existing OTC game packet codec, JGRPP 0.73.0 C++20 source patch, PowerShell, CMake.

---

## File Structure

- Modify: `crates/otc-constants/src/lib.rs` - canonical OTC revision parser and supported major version.
- Modify: `crates/otc-game-info/src/lib.rs` - advertise the canonical revision in game information.
- Modify: `crates/otc-game-server/src/lib.rs` - validate `ClientJoin` revisions before authentication or mock map transfer.
- Modify: `crates/otc-engine/tests/integration.rs` - prove that a matching client joins and an unpatched identity is rejected.
- Create: `patches/jgrpp-0.73.0/0001-otc-revision-handshake.patch` - narrowly scoped JGRPP client changes across the network-info, join, and server-list call paths.
- Create: `scripts/prepare_jgrpp_otc_client.ps1` - create a clean JGRPP 0.73.0 worktree and apply the patch.
- Create: `docs/jgrpp-otc-client.md` - build and manual smoke instructions for the patched client.

### Task 1: Define the OTC revision contract

**Files:**
- Modify: `crates/otc-constants/src/lib.rs`

- [ ] **Step 1: Add failing parser tests**

Add this test module before implementing the parser:

```rust
#[test]
fn accepts_supported_otc_revision() {
    assert!(is_supported_otc_revision("otc-0.3.0"));
}

#[test]
fn rejects_non_otc_or_different_major_revision() {
    assert!(!is_supported_otc_revision("jgrpp-0.73.0"));
    assert!(!is_supported_otc_revision("otc-1.0.0"));
    assert!(!is_supported_otc_revision("otc-0.bad.0"));
}
```

- [ ] **Step 2: Run the new tests and verify they fail**

Run: `cargo test -p otc-constants`

Expected: compilation failure because `is_supported_otc_revision` is undefined.

- [ ] **Step 3: Implement the contract**

Add the following public constants and function below the existing network constants:

```rust
pub const OTC_PROTOCOL_MAJOR: u16 = 0;
pub const OTC_NETWORK_REVISION: &str = "otc-0.3.0";

pub fn is_supported_otc_revision(revision: &str) -> bool {
    let Some(version) = revision.strip_prefix("otc-") else {
        return false;
    };
    let mut parts = version.split('.');
    let Some(major) = parts.next().and_then(|part| part.parse::<u16>().ok()) else {
        return false;
    };
    let valid_tail = parts.clone().count() == 2
        && parts.all(|part| !part.is_empty() && part.parse::<u16>().is_ok());
    major == OTC_PROTOCOL_MAJOR && valid_tail
}
```

- [ ] **Step 4: Run the constants tests**

Run: `cargo test -p otc-constants`

Expected: all tests pass.

- [ ] **Step 5: Commit the contract**

```powershell
git add crates/otc-constants/src/lib.rs
git commit -m "feat: define OTC network revision contract"
```

### Task 2: Advertise and enforce the contract in the Rust server

**Files:**
- Modify: `crates/otc-game-info/src/lib.rs`
- Modify: `crates/otc-game-server/src/lib.rs`
- Modify: `crates/otc-engine/tests/integration.rs`

- [ ] **Step 1: Write a failing integration test for a rejected native identity**

In `engine_smoke_join_admin_metrics_udp`, replace the join revision with
`otc-0.3.0`. Add a second connection after the successful join:

```rust
let mut native = TcpStream::connect(("127.0.0.1", game)).await.unwrap();
let mut join = PacketBuilder::new(PacketGameType::ClientJoin);
join.send_string("jgrpp-0.73.0").unwrap();
join.send_u32(0).unwrap();
native.write_all(&join.finish().unwrap()).await.unwrap();
let mut rejected = [0_u8; 32];
let n = tokio::time::timeout(Duration::from_secs(2), native.read(&mut rejected))
    .await
    .unwrap()
    .unwrap();
let (packet, _) = PacketView::try_parse(&rejected[..n]).unwrap().unwrap();
assert_eq!(packet.packet_type(), PacketGameType::ServerError);
```

Import `PacketView` with the existing `otc_proto_game` imports.

- [ ] **Step 2: Run the integration test and verify it fails**

Run: `cargo test -p otc-engine --test integration engine_smoke_join_admin_metrics_udp`

Expected: failure because the server currently accepts `jgrpp-0.73.0`.

- [ ] **Step 3: Use the revision constant for GameInfo**

In `crates/otc-game-info/src/lib.rs`, import `OTC_NETWORK_REVISION` and set the
`NetworkServerGameInfo::default().server_revision` field to
`OTC_NETWORK_REVISION.into()`.

- [ ] **Step 4: Reject a non-OTC join before state changes**

In the `PacketGameType::ClientJoin` branch of `GameServer::dispatch`, insert
this block directly after `parse_client_join` and before setting
`session.status`:

```rust
if !otc_constants::is_supported_otc_revision(&rev) {
    self.send_plain(sock, &otc_proto_game::build_server_error(8)?).await?;
    return Err(anyhow!("unsupported client revision: {rev}"));
}
```

Code `8` is `WrongRevision` in the JGRPP 0.73.0 game network error enum. The
return closes the rejected connection and ensures it never reaches the auth or
mock-map paths.

- [ ] **Step 5: Update existing test identities**

Replace test and benchmark `ClientJoin` revisions intended to represent OTC
clients with `otc-0.3.0` in these files:

```text
crates/otc-game-server/src/lib.rs
crates/otc-engine/tests/integration.rs
crates/otc-bench/src/main.rs
crates/otc-standalone/src/main.rs
```

Do not change wire tests that only test packet serialization.

- [ ] **Step 6: Run focused and workspace tests**

Run: `cargo test -p otc-game-server`

Expected: all game-server tests pass.

Run: `cargo test -p otc-engine --test integration`

Expected: the OTC identity reaches map/frame and the native identity receives
`ServerError`.

Run: `cargo test --workspace`

Expected: all workspace tests pass.

- [ ] **Step 7: Commit the server behavior**

```powershell
git add crates/otc-constants/src/lib.rs crates/otc-game-info/src/lib.rs crates/otc-game-server/src/lib.rs crates/otc-engine/tests/integration.rs crates/otc-bench/src/main.rs crates/otc-standalone/src/main.rs
git commit -m "feat: require OTC client revisions"
```

### Task 3: Patch the JGRPP client without changing native mode

**Files:**
- Create: `patches/jgrpp-0.73.0/0001-otc-revision-handshake.patch`
- Create: `scripts/prepare_jgrpp_otc_client.ps1`

- [ ] **Step 1: Add the source-version guard**

Create `scripts/prepare_jgrpp_otc_client.ps1` with a parameterized target path
and make it stop if the source is not exactly JGRPP 0.73.0:

```powershell
param(
  [Parameter(Mandatory = $true)] [string]$Destination,
  [string]$Source = (Join-Path $PSScriptRoot "..\refs\jgrpp")
)

$tag = git -C $Source describe --tags --exact-match jgrpp-0.73.0 2>$null
if ($tag -ne "jgrpp-0.73.0") {
  throw "Source does not contain the required jgrpp-0.73.0 tag."
}
```

Run: `powershell -ExecutionPolicy Bypass -File scripts/prepare_jgrpp_otc_client.ps1 -Destination target/jgrpp-otc-client`

Expected: no error from the JGRPP `jgrpp-0.73.0` tag guard; the destination is
not created until Step 3 adds the worktree commands.

- [ ] **Step 2: Add the minimal source patch**

The patch must modify only these JGRPP source files from tag `jgrpp-0.73.0`:

```text
src/network/core/network_game_info.cpp
src/network/core/network_game_info.h
src/network/network.cpp
src/network/network_client.cpp
src/network/network_client.h
src/network/network_func.h
src/network/network_gui.cpp
```

Add `bool use_otc_protocol = false;` to `NetworkJoinInfo` in
`network_client.h`. Declare `bool IsOtcNetworkRevision(std::string_view other);`
in `network_game_info.h`. Define it in `network_game_info.cpp` by accepting a
three-component numeric version with prefix `otc-` and major component `0`,
then call it first from `IsNetworkCompatibleVersion`. In `network_func.h` and
`network.cpp`, add a final optional `bool use_otc_protocol = false` parameter
to `NetworkClientConnectGame` and save it in `_network_join`. In
`network_gui.cpp`, pass `IsOtcNetworkRevision(this->server->info.server_revision)`
when the selected server is joined. Existing console and command-line callers
keep the default `false`. In `network_client.cpp`, replace:

```cpp
p->Send_string(GetNetworkRevisionString());
```

with:

```cpp
p->Send_string(_network_join.use_otc_protocol ? "otc-0.3.0" : GetNetworkRevisionString());
```

The patch must not alter packet IDs, native revision comparison, or native join
identity.

- [ ] **Step 3: Implement a clean worktree and patch application**

Complete `scripts/prepare_jgrpp_otc_client.ps1` with:

```powershell
$root = (Resolve-Path $Source).Path
$destinationPath = [System.IO.Path]::GetFullPath($Destination)
$patch = Join-Path $PSScriptRoot "..\patches\jgrpp-0.73.0\0001-otc-revision-handshake.patch"

if (Test-Path $destinationPath) { throw "Destination already exists: $destinationPath" }
git -C $root worktree add --detach $destinationPath jgrpp-0.73.0
git -C $destinationPath apply --check $patch
git -C $destinationPath apply $patch
```

- [ ] **Step 4: Verify patch idempotence and native preservation**

Run: `powershell -ExecutionPolicy Bypass -File scripts/prepare_jgrpp_otc_client.ps1 -Destination target/jgrpp-otc-client`

Expected: a detached `jgrpp-0.73.0` worktree with the patch applied.

Run: `git -C target/jgrpp-otc-client diff --check`

Expected: no whitespace errors.

Run: `git -C target/jgrpp-otc-client diff --stat`

Expected: only the seven network files listed above change.

- [ ] **Step 5: Commit the client patch tooling**

```powershell
git add patches/jgrpp-0.73.0/0001-otc-revision-handshake.patch scripts/prepare_jgrpp_otc_client.ps1
git commit -m "feat: add JGRPP OTC client handshake patch"
```

### Task 4: Document and manually validate the handshake

**Files:**
- Create: `docs/jgrpp-otc-client.md`

- [ ] **Step 1: Document reproducible build commands**

Write these commands in `docs/jgrpp-otc-client.md`:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/prepare_jgrpp_otc_client.ps1 -Destination target/jgrpp-otc-client
cmake -S target/jgrpp-otc-client -B target/jgrpp-otc-build -G Ninja -DOPTION_DEDICATED=OFF -DCMAKE_BUILD_TYPE=RelWithDebInfo
cmake --build target/jgrpp-otc-build --target openttd
cargo run -p otc-standalone -- --name "OTC local" --bind 127.0.0.1 --game-port 3979 --admin-port 3977
```

Document the two manual checks:

1. In the patched client, add `127.0.0.1:3979`; the server list marks
   `otc-0.3.0` compatible and the client sends the OTC join identity.
2. Add a native JGRPP server; the client preserves its original JGRPP revision
   and follows the unmodified join path.

- [ ] **Step 2: Run the Rust smoke test**

Run: `cargo run -p otc-standalone -- --smoke --bind 127.0.0.1 --game-port 13979 --admin-port 13977`

Expected: `smoke ok` with the requested ports.

- [ ] **Step 3: Record the native build result exactly**

Run the CMake configure command from Step 1. Record either the generated
`openttd` target path or the first missing Windows dependency in the document.
Do not claim client compatibility until the patched executable completes the
two manual checks.

- [ ] **Step 4: Commit documentation**

```powershell
git add docs/jgrpp-otc-client.md
git commit -m "docs: explain OTC JGRPP client workflow"
```

## Plan Self-Review

- Scope coverage: Tasks 1 and 2 implement the OTC revision contract and
  server-side gate; Task 3 preserves native JGRPP behavior while patching the
  client; Task 4 defines reproducible verification.
- Excluded on purpose: C++ simulation callbacks, real savegame transfer,
  command execution, performance optimizations, and clustering remain outside
  this handshake milestone.
- Consistency: every OTC participant uses major version `0`; native identities
  remain untouched; no packet type or wire framing changes are introduced.
