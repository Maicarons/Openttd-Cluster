# prepare_otc_fork.ps1
#
# Produce the patched JGRPP source tree that IS the "otc" fork, by applying
# patches/jgrpp-0.73.0/*.patch onto a copy of refs/jgrpp. This is the canonical,
# reproducible source-prep step that previously lived only as an opaque manual
# copy. The resulting tree is what CMake configures and compiles via
# scripts/build_native_otc.bat (OTC_SERVER=ON links otc-engine).
#
# It does NOT touch the existing, already-configured build dir
# (target/jgrpp-otc-msvc-20260722193538), so running it is safe.

param(
    [string] $Refs     = "refs/jgrpp",
    [string] $PatchDir = "patches/jgrpp-0.73.0",
    [string] $Out      = "target/jgrpp-otc-src"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    # 1) copy pristine upstream JGRPP into the build source location
    if (Test-Path $Out) { Remove-Item $Out -Recurse -Force }
    Write-Host "copying $Refs -> $Out"
    robocopy $Refs $Out /E /NFL /NDL /NJH /NJS | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "robocopy failed with exit code $LASTEXITCODE" }

    # 2) apply the OTC fork patches in filename order
    $patches = Get-ChildItem $PatchDir -Filter *.patch | Sort-Object Name
    if ($patches.Count -eq 0) { throw "no patches found in $PatchDir" }
    foreach ($p in $patches) {
        Write-Host "applying $($p.Name)"
        Push-Location $Out
        try {
            git apply -p1 --whitespace=nowarn $p.FullName
        } finally {
            Pop-Location
        }
        if ($LASTEXITCODE -ne 0) { throw "git apply failed on $($p.Name) (exit $LASTEXITCODE)" }
    }

    Write-Host ""
    Write-Host "otc fork source ready at: $Out"
    Write-Host "next: configure + build with MSVC, e.g."
    Write-Host "  cmake -S $Out -B target/jgrpp-otc-build -DOTC_SERVER=ON -DCMAKE_BUILD_TYPE=RelWithDebInfo"
    Write-Host "  cmake --build target/jgrpp-otc-build --config RelWithDebInfo"
} finally {
    Pop-Location
}
