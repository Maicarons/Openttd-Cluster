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
$sourceIsGit = $false
$tagObject = & git -C $root rev-parse --verify --quiet "refs/tags/jgrpp-0.73.0^{commit}" 2>$null
if ($LASTEXITCODE -eq 0 -and -not [string]::IsNullOrWhiteSpace($tagObject)) {
    $sourceIsGit = $true
} else {
    $revFile = Join-Path $root ".ottdrev-vc"
    if (-not (Test-Path -LiteralPath $revFile -PathType Leaf)) {
        throw "Source does not contain the required jgrpp-0.73.0 tag or .ottdrev-vc marker."
    }
    $revLine = Get-Content -LiteralPath $revFile -TotalCount 1
    if (-not $revLine.StartsWith("jgrpp-0.73.0`t")) {
        throw "Source .ottdrev-vc is not jgrpp-0.73.0: $revLine"
    }
}

$destinationPath = [System.IO.Path]::GetFullPath($Destination)
$patchDirectory = Join-Path $PSScriptRoot "..\patches\jgrpp-0.73.0"
$patches = @(
    "0001-otc-revision-handshake.patch",
    "0002-otc-sim-snapshot-bridge.patch",
    "0003-otc-raw-command-bridge.patch",
    "0004-otc-ffi-host-integration.patch"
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
    if ($sourceIsGit) {
        Invoke-Git -C $root worktree add --detach $destinationPath jgrpp-0.73.0
        $worktreeCreated = $true
    } else {
        New-Item -ItemType Directory -Path $destinationPath | Out-Null
        Get-ChildItem -LiteralPath $root -Force |
            Where-Object { $_.Name -ne ".git" -and $_.Name -ne "target" } |
            Copy-Item -Destination $destinationPath -Recurse -Force
        Invoke-Git -C $destinationPath init -q
        Invoke-Git -C $destinationPath add .
        Invoke-Git -C $destinationPath -c user.email=otc@example.invalid -c user.name=OTC commit -qm "jgrpp-0.73.0 source"
    }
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
