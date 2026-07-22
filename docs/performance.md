# Performance comparison

## Local OTC microbench (this repo)

```powershell
cargo run -p otc-bench --release -- --clients 32 --rounds 2 --frames 200000
cargo run -p otc-bench --release -- --crypto --clients 16 --rounds 2
powershell -File scripts/perf_compare.ps1 -Clients 32 -Crypto
```

### Sample (2026-07-21, Windows)

| Mode | Clients×rounds | joins/sec (approx) |
|------|----------------|--------------------|
| mock join | 16×2 | ~8500 |
| crypto join | 8×1 | ~5200 |
| frame on_frame | 50k | ~3–4e7 /s |

Crypto path includes X25519 + two AEAD ops + map send; still thousands of joins/sec on a single localhost process.

## Vs upstream dedicated

Upstream comparison **cannot** be fully automated here without:

- Compiling `refs/OpenTTD` dedicated with baseset
- Same map NewGRF revision
- Multi-client bot harness

Checklist is encoded in `scripts/perf_compare.ps1` report stub under `target/perf/`.

Interpretation: OTC owns the **network plane**; when linked, sim cost remains C++. Fair comparison is network-bound join/map/admin latency, not pure sim tick.
