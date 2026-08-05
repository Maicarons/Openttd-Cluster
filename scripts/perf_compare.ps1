# Performance comparison harness (OTC vs methodology for upstream dedicated)
# Run: cargo run -p otc-bench --release -- --clients 64 --rounds 3
#      cargo run -p otc-bench --release -- --crypto --clients 32 --rounds 2
# Upstream dedicated comparison (manual):
#   1. Build refs/OpenTTD dedicated with same map size
#   2. Use network load tools or multi-client bots
#   3. Record joins/sec, map transfer time, frame latency

param(
  [int]$Clients = 32,
  [int]$Rounds = 2,
  [int]$Frames = 200000,
  [switch]$Crypto
)

$ErrorActionPreference = "Stop"
$root = Resolve-Path (Join-Path $PSScriptRoot "..")
Set-Location $root

Write-Host "== OTC mock join bench =="
cargo run -p otc-bench --release -- --clients $Clients --rounds $Rounds --frames $Frames
if ($Crypto) {
  Write-Host "== OTC crypto join bench =="
  cargo run -p otc-bench --release -- --crypto --clients ([Math]::Max(8, [int]($Clients/2))) --rounds $Rounds --frames $Frames
}

$outDir = Join-Path $root "target\perf"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$stamp = Get-Date -Format "yyyyMMdd-HHmmss"
$report = Join-Path $outDir "perf-$stamp.md"
@"
# OTC Perf Snapshot $stamp

## Environment
- OS: $([System.Environment]::OSVersion.VersionString)
- CPU logical: $([Environment]::ProcessorCount)
- OTC version: 0.3.0 (monocypher network_crypto parity)

## Commands
``````
cargo run -p otc-bench --release -- --clients $Clients --rounds $Rounds --frames $Frames
"@ + $(if ($Crypto) { "cargo run -p otc-bench --release -- --crypto ..." } else { "" }) + @"
``````

## Upstream dedicated comparison checklist
1. Build OpenTTD dedicated from refs/OpenTTD (requires base graphics set)
2. Start: `openttd -D -c dedicated.cfg` on same host/ports
3. Use equal client bots / map size / NewGRF set
4. Record:
   - concurrent clients supported
   - map download wall time
   - server frame tick CPU
   - admin rcon latency
5. Compare with OTC `otc-link-smoke --protocol` + bench numbers above

## Notes
- OTC Rust path owns networking only; full sim still C++ when linked.
- Crypto path uses monocypher XChaCha20-Poly1305 identical to OpenTTD 16.
"@ | Set-Content -Path $report -Encoding UTF8

Write-Host "Report stub: $report"
