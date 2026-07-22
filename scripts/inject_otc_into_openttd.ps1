# Patch OpenTTD CMakeLists to optionally include OTC (idempotent).
# Usage: powershell -File scripts/inject_otc_into_openttd.ps1 [-OpenTtdRoot path]

param(
  [string]$OpenTtdRoot = (Join-Path $PSScriptRoot "..\refs\OpenTTD"),
  [string]$OtcRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
)

$cmake = Join-Path $OpenTtdRoot "CMakeLists.txt"
if (-not (Test-Path $cmake)) {
  Write-Error "OpenTTD CMakeLists not found: $cmake"
  exit 1
}

$marker = "OTC_SERVER integration (OpenTTD Cluster)"
$content = Get-Content $cmake -Raw
if ($content -match [regex]::Escape($marker)) {
  Write-Host "Already patched: $cmake"
  exit 0
}

$snippet = @"

# --- $marker ---
set(OTC_ROOT `"$OtcRoot`" CACHE PATH `"OpenTTD Cluster repo`")
list(APPEND CMAKE_MODULE_PATH `"`${OTC_ROOT}/cpp-bridge/cmake`")
include(OtcServer OPTIONAL)
if(OTC_SERVER AND TARGET openttd)
  target_sources(openttd PRIVATE `"`${OTC_ROOT}/cpp-bridge/otc_bridge.cpp`")
  target_link_libraries(openttd PRIVATE otc_server_rust)
  message(STATUS `"Linked otc_server_rust into openttd`")
endif()
# --- end OTC_SERVER ---
"@

Add-Content -Path $cmake -Value $snippet -Encoding UTF8
Write-Host "Patched $cmake"
Write-Host "Configure OpenTTD with: cmake -DOTC_SERVER=ON ..."
