param(
    [Parameter(Mandatory = $true)]
    [string]$Destination,
    [string]$Source
)

$ErrorActionPreference = "Stop"

$JgrppNetworkRevision = "jgrpp-0.73.0"
$OtcNetworkRevision = "openttd-jgrpp-0.73.0-otc-0.3.0"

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

function ConvertTo-BashPath {
    param([Parameter(Mandatory = $true)][string]$Path)

    $fullPath = [System.IO.Path]::GetFullPath($Path)
    $drive = $fullPath.Substring(0, 1).ToLowerInvariant()
    $rest = $fullPath.Substring(2).Replace("\", "/")
    $candidates = @("/mnt/$drive$rest", "/$drive$rest")

    foreach ($candidate in $candidates) {
        & bash -lc "cd '$candidate' && pwd" 2>$null | Out-Null
        if ($LASTEXITCODE -eq 0) {
            return $candidate
        }
    }

    throw "Unable to convert path for bash: $fullPath"
}

function Update-OtcVersionMetadata {
    param([Parameter(Mandatory = $true)][string]$Path)

    $bashPath = ConvertTo-BashPath -Path $Path
    $sourceHash = (& bash -lc "cd '$bashPath' && tr -d '\r' < version_utils.sh | bash -s -- -s").Trim()
    if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($sourceHash)) {
        throw "Failed to compute patched JGRPP source hash for .ottdrev-vc."
    }

    $revFile = Join-Path $Path ".ottdrev-vc"
    $revisionHash = "6f5dd736d1b871b750e04dc5cbbf00c6775c9082"
    $content = "$OtcNetworkRevision`t20260717`t0`t$revisionHash`t1`t0`n$sourceHash`n"
    [System.IO.File]::WriteAllText($revFile, $content, [System.Text.Encoding]::ASCII)
}

function Disable-GitVersionDetection {
    param([Parameter(Mandatory = $true)][string]$Path)

    $gitPath = Join-Path $Path ".git"
    if (Test-Path -LiteralPath $gitPath) {
        Remove-Item -LiteralPath $gitPath -Force -Recurse
    }
}

$root = (Resolve-Path -LiteralPath $Source).Path
$sourceIsGit = $false
$tagObject = & git -C $root rev-parse --verify --quiet "refs/tags/$JgrppNetworkRevision^{commit}" 2>$null
if ($LASTEXITCODE -eq 0 -and -not [string]::IsNullOrWhiteSpace($tagObject)) {
    $sourceIsGit = $true
} else {
    $revFile = Join-Path $root ".ottdrev-vc"
    if (-not (Test-Path -LiteralPath $revFile -PathType Leaf)) {
        throw "Source does not contain the required $JgrppNetworkRevision tag or .ottdrev-vc marker."
    }
    $revLine = Get-Content -LiteralPath $revFile -TotalCount 1
    if (-not $revLine.StartsWith("$JgrppNetworkRevision`t")) {
        throw "Source .ottdrev-vc is not ${JgrppNetworkRevision}: $revLine"
    }
}

$destinationPath = [System.IO.Path]::GetFullPath($Destination)
$patchDirectory = Join-Path $PSScriptRoot "..\patches\jgrpp-0.73.0"
$patches = @(
    "0001-otc-revision-handshake.patch",
    "0002-otc-sim-snapshot-bridge.patch",
    "0003-otc-raw-command-bridge.patch",
    "0004-otc-ffi-host-integration.patch",
    "0005-otc-version-metadata.patch"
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
        Invoke-Git -C $root worktree add --detach $destinationPath $JgrppNetworkRevision
        $worktreeCreated = $true
    } else {
        New-Item -ItemType Directory -Path $destinationPath | Out-Null
        Get-ChildItem -LiteralPath $root -Force |
            Where-Object { $_.Name -ne ".git" -and $_.Name -ne "target" } |
            Copy-Item -Destination $destinationPath -Recurse -Force
        Invoke-Git -C $destinationPath init -q
        Invoke-Git -C $destinationPath add .
        Invoke-Git -C $destinationPath -c user.email=otc@example.invalid -c user.name=OTC commit -qm "$JgrppNetworkRevision source"
    }
    foreach ($patch in $patches) {
        Invoke-Git -C $destinationPath apply --check $patch
        Invoke-Git -C $destinationPath apply $patch
    }
    Update-OtcVersionMetadata -Path $destinationPath
    Disable-GitVersionDetection -Path $destinationPath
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
