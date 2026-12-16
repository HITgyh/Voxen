# Checks whether a GitHub Release (draft or published) already exists for an
# exact tag in a repository.
#
# Uses `gh release list --repo <repo> --limit 1000 --json tagName,isDraft`
# (GitHub Releases API, not Git tags). Missing release is a valid state (exit 0).
# A duplicate release (draft or published) fails clearly; API/auth failures fail
# with the actual command output instead of being treated as an absent release.
#
# Usage:
#   pwsh -NoProfile -File scripts/check-release-exists.ps1 -Repository owner/Voxen -Tag v0.1.0
#   powershell -NoProfile -File scripts/check-release-exists.ps1 -Repository owner/Voxen -Tag v0.1.0
#
# -GhCommand exists for automated tests (mock executable); production uses "gh".
param(
    [Parameter(Mandatory = $true)]
    [string]$Repository,
    [Parameter(Mandatory = $true)]
    [string]$Tag,
    [string]$GhCommand = "gh"
)

$ErrorActionPreference = "Stop"

function Fail-ReleaseCheck {
    param([string]$Message)
    [Console]::Error.WriteLine($Message)
    exit 1
}

if ([string]::IsNullOrWhiteSpace($Repository)) {
    Fail-ReleaseCheck "Repository is required (for example owner/Voxen)."
}
if ([string]::IsNullOrWhiteSpace($Tag)) {
    Fail-ReleaseCheck "Tag is required (for example v0.1.0)."
}
if ([string]::IsNullOrWhiteSpace($GhCommand)) {
    Fail-ReleaseCheck "GhCommand is required."
}

# Run the GitHub CLI as a child process and capture stdout, stderr and exit
# code separately. This avoids PowerShell 5.1/7 differences where native stderr
# redirection with ErrorActionPreference=Stop can become a terminating error
# before the exit code and diagnostic output are inspected.
$ghArgs = @(
    "release", "list",
    "--repo", $Repository,
    "--limit", "1000",
    "--json", "tagName,isDraft"
)

$stdoutText = ""
$stderrText = ""
$exitCode = $null

$resolvedCommand = $GhCommand
if (-not (Test-Path -LiteralPath $GhCommand)) {
    $commandInfo = Get-Command $GhCommand -ErrorAction SilentlyContinue
    if ($commandInfo -and $commandInfo.Source) {
        $resolvedCommand = $commandInfo.Source
    }
}

function ConvertTo-QuotedArgument {
    param([string]$argumentValue)
    if ($argumentValue -match '[\s"]') {
        return '"' + ($argumentValue -replace '"', '\"') + '"'
    }
    return $argumentValue
}

$processStartInfo = New-Object System.Diagnostics.ProcessStartInfo
$processStartInfo.UseShellExecute = $false
$processStartInfo.RedirectStandardOutput = $true
$processStartInfo.RedirectStandardError = $true
$processStartInfo.CreateNoWindow = $true

$isWindowsReleaseEnvironment = ($env:OS -eq "Windows_NT") -or ([System.IO.Path]::DirectorySeparatorChar -eq '\')
$isWindowsBatchShim = $isWindowsReleaseEnvironment -and ($resolvedCommand -match '\.(cmd|bat)$')
if ($isWindowsBatchShim) {
    # CreateProcess cannot execute .cmd/.bat directly; route through cmd.exe
    # with the standard /d /s /c quoting form.
    $commandProcessorPath = if ($env:ComSpec) { $env:ComSpec } else { "cmd.exe" }
    $processStartInfo.FileName = $commandProcessorPath
    $quotedArgs = ($ghArgs | ForEach-Object { ConvertTo-QuotedArgument $_ }) -join ' '
    $processStartInfo.Arguments = '/d /s /c ""' + $resolvedCommand + '" ' + $quotedArgs + '"'
} else {
    $processStartInfo.FileName = $resolvedCommand
    $processStartInfo.Arguments = ($ghArgs | ForEach-Object { ConvertTo-QuotedArgument $_ }) -join ' '
}

$ghProcess = New-Object System.Diagnostics.Process
$ghProcess.StartInfo = $processStartInfo
try {
    if (-not $ghProcess.Start()) {
        Fail-ReleaseCheck "process did not start"
    }
    $stdoutReadTask = $ghProcess.StandardOutput.ReadToEndAsync()
    $stderrReadTask = $ghProcess.StandardError.ReadToEndAsync()
    $ghProcess.WaitForExit()
    $stdoutText = $stdoutReadTask.GetAwaiter().GetResult()
    $stderrText = $stderrReadTask.GetAwaiter().GetResult()
    $exitCode = $ghProcess.ExitCode
} catch {
    $launchError = $_.Exception.Message
    Fail-ReleaseCheck "Failed to run GitHub CLI while checking releases for repository '$Repository' (command: $GhCommand release list). Actual error: $launchError"
} finally {
    $ghProcess.Dispose()
}

if ($null -eq $stdoutText) { $stdoutText = "" }
if ($null -eq $stderrText) { $stderrText = "" }
$stdoutTrimmed = $stdoutText.Trim()
$stderrTrimmed = $stderrText.Trim()

if ($null -eq $exitCode -or $exitCode -ne 0) {
    $details = @()
    if (-not [string]::IsNullOrWhiteSpace($stdoutTrimmed)) {
        $details += "stdout: $stdoutTrimmed"
    }
    if (-not [string]::IsNullOrWhiteSpace($stderrTrimmed)) {
        $details += "stderr: $stderrTrimmed"
    }
    $detailText = if ($details.Count -gt 0) { $details -join "`n" } else { "no command output" }
    Fail-ReleaseCheck "GitHub API request failed while checking releases for repository '$Repository' and tag '$Tag' (gh release list exit code $exitCode). Actual error: $detailText"
}

if (-not [string]::IsNullOrWhiteSpace($stderrTrimmed)) {
    Write-Host "gh release list diagnostics: $stderrTrimmed"
}

if ([string]::IsNullOrWhiteSpace($stdoutTrimmed)) {
    Fail-ReleaseCheck "GitHub API request returned empty output while checking releases for repository '$Repository' (gh release list exit code 0). Refusing to treat an empty response as an absent release."
}

try {
    $parsedReleaseJson = ConvertFrom-Json -InputObject $stdoutTrimmed -ErrorAction Stop
} catch {
    $parseError = $_.Exception.Message
    Fail-ReleaseCheck "Failed to parse GitHub Releases JSON for repository '$Repository' and tag '$Tag': $parseError. Actual output: $stdoutTrimmed"
}

# `gh ... --json` returns a JSON array; normalize single/empty results safely.
$existingReleases = @()
if ($null -ne $parsedReleaseJson) {
    $existingReleases = @($parsedReleaseJson)
}

$matchingRelease = $null
foreach ($release in $existingReleases) {
    if ($null -eq $release) { continue }
    $releaseTag = $release.tagName
    if ($releaseTag -is [string] -and [string]::Equals($releaseTag, $Tag, [System.StringComparison]::Ordinal)) {
        $matchingRelease = $release
        break
    }
}

if ($null -ne $matchingRelease) {
    $existingReleaseState = if ($matchingRelease.isDraft -eq $true) { "draft" } else { "published" }
    Fail-ReleaseCheck "A GitHub Release already exists for tag '$Tag' in repository '$Repository' (state: $existingReleaseState). Refusing to overwrite, modify, or upload duplicate assets; delete the existing release manually before retrying."
}

Write-Host "No existing GitHub Release found for tag '$Tag' in repository '$Repository' (checked $($existingReleases.Count) release(s)). Continuing."
exit 0
