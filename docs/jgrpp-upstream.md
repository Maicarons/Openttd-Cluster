---
title: Track JGRPP Upstream
description: How to rebase the OTC integration onto newer JGRPP upstream changes.
---

# Track JGRPP Upstream

OTC is meant to follow current JGRPP, not stay pinned forever to the first verified patch baseline. Treat `patches/jgrpp-0.73.0` as the historical bootstrap series and create a new patch directory whenever the maintained JGRPP baseline moves.

## Working model

- `refs/jgrpp` is the clean upstream JGRPP checkout.
- `target/jgrpp-otc-client` is a disposable patched worktree.
- `patches/jgrpp-<version>/` contains the OTC patch series for one verified JGRPP baseline.
- Rust remains the server runtime. JGRPP remains the authoritative game simulation.

Do not merge OTC changes directly into `refs/jgrpp`. Keep that checkout clean so upstream diffs stay understandable.

## 1. Refresh the upstream checkout

Clone it if the local reference tree is missing:

```powershell
git clone https://github.com/JGRennison/OpenTTD-patches.git refs/jgrpp
```

Then fetch the newest upstream state:

```powershell
git -C refs/jgrpp fetch --tags origin
git -C refs/jgrpp status --short
```

The status output should be empty. If it is not empty, commit or move those changes before continuing.

## 2. Choose the new baseline

Inspect the newest tags and record the commit you intend to support:

```powershell
git -C refs/jgrpp tag --sort=-version:refname | Select-Object -First 10
git -C refs/jgrpp rev-parse origin/master
```

Prefer a tagged JGRPP release for public packages. Use a branch commit only when you intentionally need a post-release upstream fix.

Create a disposable worktree for the selected baseline:

```powershell
$JgrppBase = "jgrpp-<new-version>"
$Worktree = "target/jgrpp-upstream-$JgrppBase"
git -C refs/jgrpp worktree add --detach $Worktree $JgrppBase
```

## 3. Replay the OTC patch series

Start from the latest verified OTC patch directory and copy it to the new baseline name:

```powershell
Copy-Item -Recurse patches\jgrpp-0.73.0 patches\jgrpp-<new-version>
```

Apply the copied patches one at a time so conflicts are easy to isolate:

```powershell
Get-ChildItem patches\jgrpp-<new-version>\*.patch | Sort-Object Name | ForEach-Object {
  git -C $Worktree apply --check $_.FullName
  git -C $Worktree apply $_.FullName
}
```

If `apply --check` fails, stop and inspect the affected upstream file before editing the patch. Most conflicts should fall into one of these areas:

- network revision and join identity handling;
- server-list compatibility logic;
- snapshot export from the main game thread;
- raw client command submission;
- CMake host-link integration.

## 4. Audit upstream behavior changes

Before fixing conflicts mechanically, compare the old and new JGRPP implementations around each patched area:

```powershell
git -C refs/jgrpp diff jgrpp-0.73.0..$JgrppBase -- src/network src/saveload src/CMakeLists.txt
```

Check for semantic changes, not just renamed symbols. The important questions are:

- Did JGRPP change multiplayer revision checks or advertised version strings?
- Did the save/load path change the network-save format used for map transfer?
- Did command serialization or execution move to a different queue or thread boundary?
- Did CMake source registration or dedicated-server options change?

When upstream behavior changed, update the OTC bridge code to follow upstream rather than forcing the old patch shape through.

## 5. Regenerate patches

After the worktree builds or at least applies cleanly, regenerate the patch files from the worktree diff:

```powershell
git -C $Worktree diff -- src CMakeLists.txt > patches\jgrpp-<new-version>\0000-refresh.patch
```

For a real release, split `0000-refresh.patch` back into the existing logical files:

- revision handshake;
- simulation snapshot bridge;
- raw command bridge;
- FFI host integration.

Keep the patch order stable. It makes future rebases easier to review.

## 6. Update the prep script

Once the new baseline is verified, update `scripts/prepare_jgrpp_otc_client.ps1` so it accepts the new JGRPP baseline and points at `patches/jgrpp-<new-version>`.

The script should still fail early when the source tree does not match the requested baseline. A silent best-effort patch against the wrong JGRPP version is worse than a hard failure.

## 7. Build and validate

Build the integrated host:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/prepare_jgrpp_otc_client.ps1 -Source refs/jgrpp -Destination target/jgrpp-otc-client
cmake -S target/jgrpp-otc-client -B target/jgrpp-otc-client-build -G "Visual Studio 17 2022" -A x64 -DOPTION_DEDICATED=ON -DOTC_SERVER=ON -DOTC_ROOT=G:\GitHub\Openttd-Cluster
cmake --build target/jgrpp-otc-client-build --target openttd --config RelWithDebInfo
```

Then verify both automated and manual paths:

```powershell
cargo test --workspace
cargo run -p otc-standalone -- --smoke-existing --strict-auth --game-port 13979 --admin-port 13977
```

Manual validation is required before calling a new JGRPP baseline supported:

- patched GUI client can join through the OTC port;
- map data loads into the game world;
- at least one real in-game command executes;
- disconnect and reconnect works;
- native JGRPP server behavior is still available on the native port.

## 8. Publish the new baseline

When validation passes, update the docs and release notes with:

- the JGRPP tag or commit;
- the OTC patch directory used;
- known unsupported client versions;
- the exact build command used for release assets.
- a new GitHub Release and tag for that supported JGRPP baseline.

Do not replace older public assets in place. Each supported JGRPP patch or minor-version move should publish a fresh GitHub Release so users can still download the older verified baseline when they need compatibility.

That record is what lets users understand whether a package tracks the latest JGRPP release or a specific post-release upstream commit.
