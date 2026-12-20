#requires -Version 5.1
[CmdletBinding()]
param(
    [string]$Version,
    [string]$Arch = "windows-x64"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = (Resolve-Path (Join-Path $scriptDir "..")).Path
$distRoot = Join-Path $repoRoot "dist"
$sumsPath = Join-Path $distRoot "SHA256SUMS.txt"
$origRustFlags = $env:RUSTFLAGS
$packageName = $null
$stageDir = $null
$zipPath = $null
$succeeded = $false

function Remove-PathQuietly {
    param([string]$PathValue)
    if ([string]::IsNullOrWhiteSpace($PathValue)) { return }
    try {
        if ([System.IO.Directory]::Exists($PathValue)) {
            [System.IO.Directory]::Delete($PathValue, $true)
        } elseif ([System.IO.File]::Exists($PathValue)) {
            [System.IO.File]::Delete($PathValue)
        }
    } catch {
        Write-Warning "Could not remove stale artifact '$PathValue': $($_.Exception.Message)"
    }
}

function Convert-ToFileVersion {
    param([Parameter(Mandatory = $true)][string]$SemVer)
    $core = ($SemVer -split '\+', 2)[0]
    $core = ($core -split '-', 2)[0]
    $parts = $core.Split('.')
    if ($parts.Count -ne 3) {
        throw "Cargo version '$SemVer' must have a major.minor.patch numeric core."
    }
    $numbers = New-Object System.Collections.Generic.List[string]
    foreach ($part in $parts) {
        [UInt16]$value = 0
        if (($part -notmatch '^[0-9]+$') -or (-not [UInt16]::TryParse($part, [ref]$value))) {
            throw "Cargo version '$SemVer' has a non-numeric or out-of-range core component '$part'."
        }
        $numbers.Add([string]$value)
    }
    return "$($numbers[0]).$($numbers[1]).$($numbers[2]).0"
}

Push-Location $repoRoot
try {
    # Cargo.toml is the single version source. Both the package name and every
    # VersionInfo expectation below derive from this value (or fail before packaging).
    $metaJson = & cargo metadata --locked --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) {
        throw "cargo metadata --locked --no-deps failed with exit code $LASTEXITCODE"
    }
    $meta = $metaJson | ConvertFrom-Json
    $rootPackage = @($meta.packages) | Where-Object { $_.name -eq "edgewave" } | Select-Object -First 1
    if (($null -eq $rootPackage) -or [string]::IsNullOrWhiteSpace([string]$rootPackage.version)) {
        throw "Unable to read package edgewave version from cargo metadata."
    }
    $cargoVersion = [string]$rootPackage.version
    $packageName = "EdgeWave-v$cargoVersion-$Arch"
    $stageDir = Join-Path $distRoot $packageName
    $zipPath = Join-Path $distRoot "$packageName.zip"

    if ($PSBoundParameters.ContainsKey("Version") -and ([string]$Version -cne $cargoVersion)) {
        throw "Version mismatch: -Version '$Version' does not match Cargo.toml package.version '$cargoVersion'. Aborting before building or packaging."
    }
    $Version = $cargoVersion
    $expectedFileVersion = Convert-ToFileVersion -SemVer $cargoVersion
    Write-Host "==> Cargo package version: $Version (FileVersion $expectedFileVersion)"

    # Never leave a previous or partial archive/sums file around while this run is in flight.
    Remove-PathQuietly $stageDir
    Remove-PathQuietly $zipPath
    Remove-PathQuietly $sumsPath

    # Build --remap-path-prefix mappings dynamically from environment (no hardcoded paths/usernames).
    $remapEntries = New-Object System.Collections.Generic.List[object]
    function Add-RemapPath {
        param([string]$PathValue, [string]$Alias)
        if ([string]::IsNullOrWhiteSpace($PathValue)) { return }
        $trimmed = $PathValue.TrimEnd('\', '/')
        if ([string]::IsNullOrWhiteSpace($trimmed)) { return }
        $remapEntries.Add(@($trimmed, $Alias))
        $fwd = $trimmed -replace '\\', '/'
        if ($fwd -ne $trimmed) {
            $remapEntries.Add(@($fwd, $Alias))
        }
    }

    $userProfile = $env:USERPROFILE
    $folderProfile = [Environment]::GetFolderPath('UserProfile')
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } elseif ($userProfile) { Join-Path $userProfile ".cargo" } else { "" }
    $rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } elseif ($userProfile) { Join-Path $userProfile ".rustup" } else { "" }

    # Longer/more-specific paths first so rustc applies the tightest remap rule.
    Add-RemapPath $repoRoot "/edgewave"
    Add-RemapPath $cargoHome "/cargo"
    Add-RemapPath $rustupHome "/rustup"
    if ($env:CARGO_TARGET_DIR) { Add-RemapPath $env:CARGO_TARGET_DIR "/target" }
    Add-RemapPath $userProfile "/user"
    if ($folderProfile -and ($folderProfile -ne $userProfile)) {
        Add-RemapPath $folderProfile "/user"
    }

    $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    $remapFlags = New-Object System.Collections.Generic.List[string]
    foreach ($entry in $remapEntries) {
        $src = $entry[0]
        $dst = $entry[1]
        if ($seen.Add($src)) {
            $remapFlags.Add("--remap-path-prefix=$src=$dst")
        }
    }

    $rustFlagsParts = New-Object System.Collections.Generic.List[string]
    if (-not [string]::IsNullOrWhiteSpace($origRustFlags)) {
        $rustFlagsParts.Add($origRustFlags.Trim())
    }
    foreach ($flag in $remapFlags) {
        $rustFlagsParts.Add($flag)
    }
    $env:RUSTFLAGS = ($rustFlagsParts -join " ")

    Write-Host "==> Building release binary with path remapping..."
    & cargo build --release --locked
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release --locked failed with exit code $LASTEXITCODE"
    }

    $targetDir = [string]$meta.target_directory
    $builtExe = Join-Path $targetDir "release\edgewave.exe"
    if (-not (Test-Path -LiteralPath $builtExe)) {
        throw "Built binary not found: $builtExe"
    }

    Write-Host "==> Assembling release package at dist/$packageName ..."
    New-Item -ItemType Directory -Force -Path $stageDir | Out-Null

    $stagedExe = Join-Path $stageDir "EdgeWave.exe"
    Copy-Item -Path $builtExe -Destination $stagedExe -Force
    foreach ($doc in @("README.md", "LICENSE", "THIRD-PARTY-NOTICES.txt")) {
        $srcDoc = Join-Path $repoRoot $doc
        if (-not (Test-Path -LiteralPath $srcDoc)) {
            throw "Required release document missing: $doc"
        }
        Copy-Item -Path $srcDoc -Destination (Join-Path $stageDir $doc) -Force
    }

    # All gates below run against the staged executable BEFORE any archive or checksum file exists.
    Write-Host "==> Verifying PE VersionInfo..."
    $vi = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($stagedExe)
    $dash = [char]0x2014
    $expected = @{
        ProductName      = "EdgeWave"
        FileDescription  = "EdgeWave $dash Small-footprint Pure-Rust Native Edge Launcher for Windows 11"
        FileVersion      = $expectedFileVersion
        ProductVersion   = $Version
        OriginalFilename = "EdgeWave.exe"
        LegalCopyright   = "Copyright (c) 2026 EdgeWave Contributors (MIT)"
    }
    foreach ($key in $expected.Keys) {
        $actual = [string]($vi.$key)
        if ([string]::IsNullOrWhiteSpace($actual)) {
            throw "VersionInfo field '$key' is empty!"
        }
        if ($actual -ne $expected[$key]) {
            throw "VersionInfo field '$key' mismatch: expected '$($expected[$key])', got '$actual'"
        }
    }
    $expectedParts = $expectedFileVersion.Split('.')
    $actualParts = @($vi.FileMajorPart, $vi.FileMinorPart, $vi.FileBuildPart, $vi.FilePrivatePart)
    for ($i = 0; $i -lt 4; $i++) {
        if ([int]$actualParts[$i] -ne [int]$expectedParts[$i]) {
            throw "VersionInfo numeric FileVersion mismatch at part ${i}: expected '$expectedFileVersion', got '$($vi.FileVersion)'"
        }
    }

    Write-Host "==> Verifying embedded icon extraction..."
    Add-Type -AssemblyName System.Drawing
    $icon = [System.Drawing.Icon]::ExtractAssociatedIcon($stagedExe)
    if ($null -eq $icon) {
        throw "Failed to extract associated icon from EdgeWave.exe"
    }
    $iconSize = "$($icon.Width)x$($icon.Height)"
    $icon.Dispose()

    Write-Host "==> Scanning EdgeWave.exe bytes for known build-root user paths (ASCII/UTF-8 & UTF-16LE)..."
    $bytes = [IO.File]::ReadAllBytes($stagedExe)
    $asciiText = [Text.Encoding]::GetEncoding(28591).GetString($bytes)
    $utf16Text = [Text.Encoding]::Unicode.GetString($bytes)

    $probeRoots = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    foreach ($candidate in @($userProfile, $folderProfile, $repoRoot, $cargoHome, $rustupHome)) {
        if (-not [string]::IsNullOrWhiteSpace($candidate)) {
            $norm = $candidate.TrimEnd('\', '/')
            if ($norm -match '^[A-Za-z]:[\\/]+Users[\\/]+([^\\/]+)') {
                [void]$probeRoots.Add("C:\Users\$($Matches[1])")
                [void]$probeRoots.Add("C:/Users/$($Matches[1])")
                $drive = $norm.Substring(0, 1)
                [void]$probeRoots.Add("${drive}:\Users\$($Matches[1])")
                [void]$probeRoots.Add("${drive}:/Users/$($Matches[1])")
            }
            [void]$probeRoots.Add($norm)
            [void]$probeRoots.Add(($norm -replace '\\', '/'))
        }
    }
    $repoLeaf = Split-Path -Leaf $repoRoot
    if (-not [string]::IsNullOrWhiteSpace($repoLeaf) -and $repoLeaf -ne "edgewave") {
        [void]$probeRoots.Add($repoLeaf)
    }

    $leaks = New-Object System.Collections.Generic.List[string]
    foreach ($probe in $probeRoots) {
        if ($asciiText.IndexOf($probe, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
            $leaks.Add("ASCII/UTF-8 match: $probe")
        }
        if ($utf16Text.IndexOf($probe, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
            $leaks.Add("UTF-16LE match: $probe")
        }
        $utf8Bytes = [Text.Encoding]::UTF8.GetBytes($probe)
        if ($probe -match '[^\x00-\x7F]') {
            $rawUtf8Hex = [BitConverter]::ToString($bytes)
            $needleHex = [BitConverter]::ToString($utf8Bytes)
            if ($rawUtf8Hex.IndexOf($needleHex, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
                $leaks.Add("UTF-8 multibyte match: $probe")
            }
        }
    }

    $genericUsersPattern = '(?i)[a-z]:[/\\]+Users[/\\]+[^/\\\x00-\x1f"''<>|\s]+'
    foreach ($m in [regex]::Matches($asciiText, $genericUsersPattern)) {
        $leaks.Add("ASCII/UTF-8 generic user path: $($m.Value)")
    }
    foreach ($m in [regex]::Matches($utf16Text, $genericUsersPattern)) {
        $leaks.Add("UTF-16LE generic user path: $($m.Value)")
    }

    if ($leaks.Count -gt 0) {
        $leaks | ForEach-Object { Write-Error $_ }
        throw "Binary known build-root path scan FAILED ($($leaks.Count) hits)."
    }

    # Only after every staged-exe gate passes do we create delivery artifacts.
    Write-Host "==> Creating zip archive dist/$packageName.zip ..."
    Compress-Archive -Path $stageDir -DestinationPath $zipPath -CompressionLevel Optimal -Force

    $exeHash = (Get-FileHash -Path $stagedExe -Algorithm SHA256).Hash.ToLowerInvariant()
    $zipHash = (Get-FileHash -Path $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $sumsContent = "$zipHash  $packageName.zip`n$exeHash  $packageName/EdgeWave.exe`n"
    [IO.File]::WriteAllText($sumsPath, $sumsContent, [Text.UTF8Encoding]::new($false))

    $exeSize = (Get-Item -LiteralPath $stagedExe).Length
    $zipSize = (Get-Item -LiteralPath $zipPath).Length

    Write-Host ""
    Write-Host "=== EdgeWave Release Verification Summary ==="
    Write-Host "Package      : $packageName"
    Write-Host "EXE Size     : $exeSize bytes ($([math]::Round($exeSize / 1MB, 2)) MiB)"
    Write-Host "ZIP Size     : $zipSize bytes ($([math]::Round($zipSize / 1MB, 2)) MiB)"
    Write-Host "EXE SHA-256  : $exeHash"
    Write-Host "ZIP SHA-256  : $zipHash"
    Write-Host "Icon Check   : OK (extracted $iconSize)"
    Write-Host "ProductName  : $($vi.ProductName)"
    Write-Host "Description  : $($vi.FileDescription)"
    Write-Host "FileVersion  : $($vi.FileVersion)"
    Write-Host "ProdVersion  : $($vi.ProductVersion)"
    Write-Host "OrigFilename : $($vi.OriginalFilename)"
    Write-Host "Copyright    : $($vi.LegalCopyright)"
    Write-Host "Known-root scan : 0 hits"
    Write-Host "SHA256SUMS   : dist/SHA256SUMS.txt"
    $succeeded = $true
}
finally {
    if (-not $succeeded) {
        Remove-PathQuietly $zipPath
        Remove-PathQuietly $sumsPath
        Remove-PathQuietly $stageDir
    }
    $env:RUSTFLAGS = $origRustFlags
    Pop-Location
}
