param(
    [Parameter(Mandatory = $true)]
    [string]$Destination,
    [string]$Source
)

$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($Source)) {
    $Source = Join-Path $PSScriptRoot "..\refs\jgrpp"
}

function Invoke-Git {
    param([Parameter(ValueFromRemainingArguments = $true)][string[]]$Arguments)

    & git @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "git $($Arguments -join ' ') failed with exit code $LASTEXITCODE."
    }
}

$root = (Resolve-Path -LiteralPath $Source).Path
$tagObject = & git -C $root rev-parse --verify --quiet "refs/tags/jgrpp-0.73.0^{commit}" 2>$null
if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($tagObject)) {
    throw "Source does not contain the required jgrpp-0.73.0 tag."
}

$destinationPath = [System.IO.Path]::GetFullPath($Destination)
$patchDirectory = Join-Path $PSScriptRoot "..\patches\jgrpp-0.73.0"
$patches = @(
    "0001-otc-revision-handshake.patch",
    "0002-otc-sim-snapshot-bridge.patch"
) | ForEach-Object {
    $patch = Join-Path $patchDirectory $_
    if (-not (Test-Path -LiteralPath $patch -PathType Leaf)) {
        throw "Patch file not found: $patch"
    }
    (Resolve-Path -LiteralPath $patch).Path
}

if (Test-Path -LiteralPath $destinationPath) {
    throw "Destination already exists: $destinationPath"
}

$worktreeCreated = $false
try {
    Invoke-Git -C $root worktree add --detach $destinationPath jgrpp-0.73.0
    $worktreeCreated = $true
    foreach ($patch in $patches) {
        Invoke-Git -C $destinationPath apply --check $patch
        Invoke-Git -C $destinationPath apply $patch
    }
}
catch {
    if ($worktreeCreated) {
        & git -C $root worktree remove --force $destinationPath
        if ($LASTEXITCODE -ne 0) {
            Write-Warning "Failed to remove worktree after patch failure: $destinationPath"
        }
    }
    throw
}
