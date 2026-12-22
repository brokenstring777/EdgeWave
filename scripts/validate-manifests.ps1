#requires -Version 5.1
[CmdletBinding()]
param(
    [string]$Version,
    [string]$SumsFile,
    [string]$ZipSha256,
    [string]$ZipPath,
    [string]$ReleaseDate,
    [string]$OutDir,
    [string]$Repo = "brokenstring777/EdgeWave",
    [string]$Arch = "windows-x64",
    [switch]$RunWingetValidate
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = (Resolve-Path (Join-Path $scriptDir "..")).Path
$utf8NoBom = [Text.UTF8Encoding]::new($false)
$tempRoot = $null

function Fail {
    param([string]$Message)
    throw "Manifest validation FAILED: $Message"
}

function Parse-SumsFile {
    param(
        [Parameter(Mandatory = $true)][string]$PathValue,
        [Parameter(Mandatory = $true)][string]$ExpectedZipName,
        [Parameter(Mandatory = $true)][string]$ExpectedExeEntry
    )
    if (-not (Test-Path -LiteralPath $PathValue)) {
        Fail "SumsFile not found: $PathValue"
    }
    $lines = Get-Content -LiteralPath $PathValue -Encoding UTF8 | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }
    $zipHash = $null
    $exeHash = $null
    foreach ($line in $lines) {
        if ($line -match '^\s*([0-9a-fA-F]{64})\s+\*?(.+?)\s*$') {
            $hash = $Matches[1].ToLowerInvariant()
            $file = $Matches[2].Replace('\', '/')
            if ($file -ceq $ExpectedZipName) {
                $zipHash = $hash
            } elseif ($file -ceq $ExpectedExeEntry) {
                $exeHash = $hash
            }
        } else {
            Fail "Unrecognized line in SumsFile '$PathValue': $line"
        }
    }
    if ([string]::IsNullOrWhiteSpace($zipHash)) {
        Fail "SumsFile '$PathValue' is missing entry for '$ExpectedZipName'."
    }
    return @{
        ZipSha256 = $zipHash
        ExeSha256 = $exeHash
        RawLines  = @($lines)
    }
}

try {
    # 1. Resolve version (explicit -Version, or single source Cargo.toml).
    if ([string]::IsNullOrWhiteSpace($Version)) {
        $metaJson = & cargo metadata --locked --no-deps --format-version 1
        if ($LASTEXITCODE -ne 0) {
            Fail "cargo metadata --locked --no-deps failed with exit code $LASTEXITCODE"
        }
        $meta = $metaJson | ConvertFrom-Json
        $pkg = @($meta.packages) | Where-Object { $_.name -eq "edgewave" } | Select-Object -First 1
        if (($null -eq $pkg) -or [string]::IsNullOrWhiteSpace([string]$pkg.version)) {
            Fail "Unable to read package edgewave version from cargo metadata."
        }
        $Version = [string]$pkg.version
    }
    if ($Version -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$') {
        Fail "Invalid SemVer version '$Version'."
    }

    if ([string]::IsNullOrWhiteSpace($ReleaseDate)) {
        $ReleaseDate = (Get-Date).ToUniversalTime().ToString("yyyy-MM-dd")
    }
    if ($ReleaseDate -notmatch '^\d{4}-\d{2}-\d{2}$') {
        Fail "Invalid ReleaseDate '$ReleaseDate' (expected YYYY-MM-DD)."
    }

    if ($Repo -notmatch '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$') {
        Fail "Invalid Repo '$Repo' (expected owner/repo)."
    }

    $packageName = "EdgeWave-v$Version-$Arch"
    $zipName = "$packageName.zip"
    $exeEntry = "$packageName/EdgeWave.exe"
    $zipUrl = "https://github.com/$Repo/releases/download/v$Version/$zipName"
    $notesUrl = "https://github.com/$Repo/releases/tag/v$Version"

    # 2. Require an authoritative SHA-256 input source.
    if ([string]::IsNullOrWhiteSpace($SumsFile) -and [string]::IsNullOrWhiteSpace($ZipSha256) -and [string]::IsNullOrWhiteSpace($ZipPath)) {
        Fail "Provide -SumsFile <SHA256SUMS.txt>, -ZipSha256 <64-hex>, or -ZipPath <EdgeWave-zip> so manifests bind strictly to an authoritative MSVC CI checksum."
    }

    $sumsInfo = $null
    $resolvedHash = $null
    if (-not [string]::IsNullOrWhiteSpace($SumsFile)) {
        $sumsInfo = Parse-SumsFile -PathValue $SumsFile -ExpectedZipName $zipName -ExpectedExeEntry $exeEntry
        $resolvedHash = $sumsInfo.ZipSha256
    }

    if (-not [string]::IsNullOrWhiteSpace($ZipSha256)) {
        if ($ZipSha256 -notmatch '^[0-9a-fA-F]{64}$') {
            Fail "Invalid -ZipSha256 '$ZipSha256' (expected 64 hex characters)."
        }
        $norm = $ZipSha256.ToLowerInvariant()
        if ($null -ne $resolvedHash -and $resolvedHash -cne $norm) {
            Fail "Checksum mismatch: SumsFile ZIP hash '$resolvedHash' != -ZipSha256 '$norm'."
        }
        $resolvedHash = $norm
    }

    if (-not [string]::IsNullOrWhiteSpace($ZipPath)) {
        if (-not (Test-Path -LiteralPath $ZipPath)) {
            Fail "ZipPath not found: $ZipPath"
        }
        $actualZipHash = (Get-FileHash -LiteralPath $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($null -ne $resolvedHash -and $resolvedHash -cne $actualZipHash) {
            Fail "Checksum mismatch: expected ZIP hash '$resolvedHash', actual ZipPath hash '$actualZipHash'."
        }
        $resolvedHash = $actualZipHash

        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $archive = [System.IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $ZipPath).Path)
        try {
            $exeZipEntry = $archive.Entries | Where-Object { $_.FullName.Replace('\', '/') -ceq $exeEntry } | Select-Object -First 1
            if ($null -eq $exeZipEntry) {
                Fail "Archive '$ZipPath' does not contain expected entry '$exeEntry'."
            }
            if ($null -ne $sumsInfo -and -not [string]::IsNullOrWhiteSpace($sumsInfo.ExeSha256)) {
                $shaAlg = [System.Security.Cryptography.SHA256]::Create()
                $stream = $exeZipEntry.Open()
                try {
                    $exeBytesHash = ([BitConverter]::ToString($shaAlg.ComputeHash($stream)) -replace '-', '').ToLowerInvariant()
                }
                finally {
                    $stream.Dispose()
                    $shaAlg.Dispose()
                }
                if ($exeBytesHash -cne $sumsInfo.ExeSha256) {
                    Fail "Inner EXE checksum mismatch: SumsFile '$($sumsInfo.ExeSha256)' != ZIP entry '$exeBytesHash'."
                }
                Write-Host "==> Verified ZIP inner EXE SHA-256: $exeBytesHash"
            }
        }
        finally {
            $archive.Dispose()
        }
    }

    $zipShaLower = $resolvedHash.ToLowerInvariant()
    $zipShaUpper = $resolvedHash.ToUpperInvariant()

    # 3. Prepare output directory (temp by default; caller-supplied -OutDir to keep files).
    $keepOutput = -not [string]::IsNullOrWhiteSpace($OutDir)
    if ($keepOutput) {
        $renderRoot = $OutDir
    } else {
        $tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("edgewave-manifests-" + [Guid]::NewGuid().ToString("N").Substring(0, 8))
        $renderRoot = $tempRoot
    }
    $scoopOutDir = Join-Path $renderRoot "scoop"
    $wingetOutDir = Join-Path $renderRoot "winget"
    New-Item -ItemType Directory -Force -Path $scoopOutDir, $wingetOutDir | Out-Null

    $replacements = [ordered]@{
        "{{VERSION}}"          = $Version
        "{{ZIP_URL}}"          = $zipUrl
        "{{ZIP_SHA256_LOWER}}" = $zipShaLower
        "{{ZIP_SHA256_UPPER}}" = $zipShaUpper
        "{{RELEASE_DATE}}"     = $ReleaseDate
        "{{RELEASE_NOTES_URL}}" = $notesUrl
    }

    function Render-Template {
        param(
            [Parameter(Mandatory = $true)][string]$SrcRel,
            [Parameter(Mandatory = $true)][string]$DstPath
        )
        $srcPath = Join-Path $repoRoot $SrcRel
        if (-not (Test-Path -LiteralPath $srcPath)) {
            Fail "Template missing: $SrcRel"
        }
        $content = [System.IO.File]::ReadAllText($srcPath, [System.Text.Encoding]::UTF8)
        foreach ($key in $replacements.Keys) {
            $content = $content.Replace($key, $replacements[$key])
        }
        $content = $content.Replace("`r`n", "`n")
        if ($content -match '\{\{[^}]+\}\}') {
            Fail "Unresolved placeholder '$($Matches[0])' in rendered '$DstPath'."
        }
        if ($content -match '(?i)[a-z]:[/\\]+Users[/\\]+') {
            Fail "Local user path literal detected in rendered '$DstPath'."
        }
        [System.IO.File]::WriteAllText($DstPath, $content, $utf8NoBom)
        return $content
    }

    $scoopPath = Join-Path $scoopOutDir "edgewave.json"
    $scoopText = Render-Template -SrcRel "packaging/scoop/edgewave.json.template" -DstPath $scoopPath

    $wgVersionText = Render-Template -SrcRel "packaging/winget/brokenstring777.EdgeWave.yaml.template" -DstPath (Join-Path $wingetOutDir "brokenstring777.EdgeWave.yaml")
    $wgInstallerText = Render-Template -SrcRel "packaging/winget/brokenstring777.EdgeWave.installer.yaml.template" -DstPath (Join-Path $wingetOutDir "brokenstring777.EdgeWave.installer.yaml")
    $wgEnText = Render-Template -SrcRel "packaging/winget/brokenstring777.EdgeWave.locale.en-US.yaml.template" -DstPath (Join-Path $wingetOutDir "brokenstring777.EdgeWave.locale.en-US.yaml")
    $wgZhText = Render-Template -SrcRel "packaging/winget/brokenstring777.EdgeWave.locale.zh-CN.yaml.template" -DstPath (Join-Path $wingetOutDir "brokenstring777.EdgeWave.locale.zh-CN.yaml")

    # 4. Validate Scoop JSON semantics.
    $scoop = $scoopText | ConvertFrom-Json
    if ($scoop.version -cne $Version) { Fail "Scoop version mismatch." }
    if ($scoop.license -cne "MIT") { Fail "Scoop license must be MIT." }
    if ($scoop.homepage -cne "https://github.com/$Repo") { Fail "Scoop homepage mismatch." }
    if ($scoop.bin -cne "EdgeWave.exe") { Fail "Scoop bin must be EdgeWave.exe." }
    $arch64 = $scoop.architecture."64bit"
    if ($null -eq $arch64) { Fail "Scoop architecture.64bit missing." }
    if ($arch64.url -cne $zipUrl) { Fail "Scoop URL mismatch: $($arch64.url)" }
    if ($arch64.hash -cne $zipShaLower) { Fail "Scoop hash mismatch (expected lowercase SHA-256)." }
    if ($arch64.extract_dir -cne $packageName) { Fail "Scoop extract_dir mismatch." }
    if ($scoop.autoupdate.hash.url -cne '$baseurl/SHA256SUMS.txt') {
        Fail "Scoop autoupdate.hash.url must point to `$baseurl/SHA256SUMS.txt."
    }
    $scoopRegexPattern = ([string]$scoop.autoupdate.hash.regex).Replace('$sha256', '(?<sha>[0-9a-fA-F]{64})').Replace('$version', [regex]::Escape($Version))
    $syntheticSumLine = "$zipShaLower  $zipName"
    if ($syntheticSumLine -notmatch $scoopRegexPattern) {
        Fail "Scoop autoupdate.hash.regex did not match SHA256SUMS line '$syntheticSumLine'."
    }
    if ($null -ne $sumsInfo) {
        $matchedLine = @($sumsInfo.RawLines | Where-Object { $_ -match $scoopRegexPattern })
        if ($matchedLine.Count -ne 1) {
            Fail "Scoop autoupdate.hash.regex matched $($matchedLine.Count) lines in SumsFile (expected 1)."
        }
    }

    # 5. Validate WinGet YAML invariants (tabs, identity, hashes, URLs, schema version).
    $wgChecks = @(
        @{ Name = "version"; Text = $wgVersionText; Type = "version" },
        @{ Name = "installer"; Text = $wgInstallerText; Type = "installer" },
        @{ Name = "locale.en-US"; Text = $wgEnText; Type = "defaultLocale" },
        @{ Name = "locale.zh-CN"; Text = $wgZhText; Type = "locale" }
    )
    foreach ($entry in $wgChecks) {
        $txt = $entry.Text
        if ($txt -match "`t") { Fail "WinGet $($entry.Name) contains tab indentation." }
        if ($txt -notmatch "(?m)^PackageIdentifier:\s+brokenstring777\.EdgeWave$") { Fail "WinGet $($entry.Name) missing PackageIdentifier." }
        if ($txt -notmatch "(?m)^PackageVersion:\s+$([regex]::Escape($Version))$") { Fail "WinGet $($entry.Name) PackageVersion mismatch." }
        if ($txt -notmatch "(?m)^ManifestType:\s+$($entry.Type)$") { Fail "WinGet $($entry.Name) ManifestType mismatch." }
        if ($txt -notmatch "(?m)^ManifestVersion:\s+1\.9\.0$") { Fail "WinGet $($entry.Name) ManifestVersion mismatch." }
    }
    if ($wgInstallerText -notmatch "(?m)^\s*InstallerType:\s+zip$") { Fail "WinGet installer must use zip." }
    if ($wgInstallerText -notmatch "(?m)^\s*NestedInstallerType:\s+portable$") { Fail "WinGet installer must use nested portable." }
    if ($wgInstallerText -notmatch "(?m)^\s*-\s+RelativeFilePath:\s+$([regex]::Escape("$packageName\EdgeWave.exe"))$") { Fail "WinGet RelativeFilePath mismatch." }
    if ($wgInstallerText -notmatch "(?m)^\s*InstallerUrl:\s+$([regex]::Escape($zipUrl))$") { Fail "WinGet InstallerUrl mismatch." }
    if ($wgInstallerText -notmatch "(?m)^\s*InstallerSha256:\s+$zipShaUpper$") { Fail "WinGet InstallerSha256 mismatch (expected uppercase SHA-256)." }
    if ($wgInstallerText -notmatch "(?m)^\s*ReleaseDate:\s+$([regex]::Escape($ReleaseDate))$") { Fail "WinGet ReleaseDate mismatch." }
    if ($wgEnText -notmatch "(?m)^ReleaseNotesUrl:\s+$([regex]::Escape($notesUrl))$") { Fail "WinGet en-US ReleaseNotesUrl mismatch." }
    if ($wgZhText -notmatch "(?m)^ReleaseNotesUrl:\s+$([regex]::Escape($notesUrl))$") { Fail "WinGet zh-CN ReleaseNotesUrl mismatch." }

    # 6. Optional official `winget validate` pass.
    $wingetStatus = "skipped (pass -RunWingetValidate)"
    if ($RunWingetValidate) {
        $wingetCmd = Get-Command winget -ErrorAction SilentlyContinue
        if ($null -eq $wingetCmd) {
            Fail "-RunWingetValidate requested, but 'winget' CLI was not found on PATH."
        }
        Write-Host "==> Running winget validate --manifest ..."
        & $wingetCmd.Source validate --manifest $wingetOutDir
        if ($LASTEXITCODE -ne 0) {
            Fail "winget validate exited with code $LASTEXITCODE."
        }
        $wingetStatus = "passed"
    }

    Write-Host ""
    Write-Host "=== EdgeWave Manifest Validation Summary ==="
    Write-Host "Version         : $Version"
    Write-Host "ReleaseDate     : $ReleaseDate"
    Write-Host "Package URL     : $zipUrl"
    Write-Host "ZIP SHA-256     : $zipShaLower"
    Write-Host "Scoop JSON      : OK (schema fields + autoupdate regex matched)"
    Write-Host "WinGet YAML (4) : OK (brokenstring777.EdgeWave @ 1.9.0)"
    Write-Host "winget validate : $wingetStatus"
    Write-Host "Path literal    : 0 hits"
    if ($keepOutput) {
        Write-Host "Output Dir      : $renderRoot"
    } else {
        Write-Host "Output Dir      : temp (cleaned up)"
    }
}
finally {
    if ($null -ne $tempRoot -and [System.IO.Directory]::Exists($tempRoot)) {
        try {
            [System.IO.Directory]::Delete($tempRoot, $true)
        } catch {
            Write-Warning "Could not remove temp directory '$tempRoot': $($_.Exception.Message)"
        }
    }
}
