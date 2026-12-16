# Stages the official NeMo-Speech.cpp v0.3.1 Windows x86_64 CUDA runtime for
# Tauri installer bundling (src-tauri/resources/nemo-speech/) or other targets.
#
# The upstream archive is verified against the published SHA-256 digest before
# extraction. Only the runtime DLLs required by Voxen's ASR C ABI and the
# upstream license/notice files are copied. Large ASR model weights are never
# downloaded or bundled by this script.
#
# Usage:
#   pwsh -NoProfile -File scripts/stage-nemo-runtime.ps1
#   pwsh -NoProfile -File scripts/stage-nemo-runtime.ps1 -ArchivePath D:\path\nemo-speech-win-cuda.zip
#   pwsh -NoProfile -File scripts/stage-nemo-runtime.ps1 -SourceDir D:\path\nemo-speech-0.3.1-windows-x86_64-cuda
param(
    [string]$Destination = "",
    [string]$ArchivePath = "",
    [string]$SourceDir = "",
    [switch]$Force
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$repoRoot = Split-Path -Parent $PSScriptRoot
$runtimeVersion = "0.3.1"
$runtimeDirName = "nemo-speech-$runtimeVersion-windows-x86_64-cuda"
$archiveName = "$runtimeDirName.zip"
$expectedSha256 = "bb10ec6dc4bbc0b385a3a8c104ec85e64453a66b55ed1b7634fb978ea3844279"
$downloadUrl = "https://github.com/NVIDIA/NeMo-Speech.cpp/releases/download/v$runtimeVersion/$archiveName"

if ([string]::IsNullOrWhiteSpace($Destination)) {
    $Destination = Join-Path $repoRoot "src-tauri\resources\nemo-speech"
}

# Keep in sync with src-tauri/src/asr/runtime.rs (CORE_DLLS + CUDA_DLLS) and
# scripts/install-nemo-runtime.ps1.
$requiredDlls = @(
    "nemo_speech_asr_c.dll", "nemo_speech_asr.dll", "nemo_speech_speechlm.dll",
    "ggml.dll", "ggml-base.dll", "ggml-cpu.dll", "ggml-cuda.dll",
    "llama.dll", "llama-common.dll",
    "cublas64_13.dll", "cublasLt64_13.dll",
    "vcomp140.dll", "concrt140.dll",
    "msvcp140.dll", "msvcp140_1.dll", "msvcp140_2.dll",
    "msvcp140_atomic_wait.dll", "msvcp140_codecvt_ids.dll",
    "vcruntime140.dll", "vcruntime140_1.dll"
)

function Get-Sha256Lower {
    param([string]$Path)
    return (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant()
}

function Test-RuntimeSourceDir {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath (Join-Path $Path "bin\nemo_speech_asr_c.dll"))) {
        throw "Runtime source not found at $Path (expected bin\nemo_speech_asr_c.dll)."
    }
    $licenses = Join-Path $Path "share\licenses\nemo-speech\LICENSE"
    if (-not (Test-Path -LiteralPath $licenses)) {
        throw "Runtime source license not found at $licenses."
    }
}

$tempExtractRoot = $null
$resolvedSourceDir = $null

try {
    if (-not [string]::IsNullOrWhiteSpace($SourceDir)) {
        Test-RuntimeSourceDir -Path $SourceDir
        $resolvedSourceDir = (Resolve-Path -LiteralPath $SourceDir).Path
        Write-Host "Using extracted runtime directory: $resolvedSourceDir"
    } else {
        $archiveToUse = $ArchivePath
        if ([string]::IsNullOrWhiteSpace($archiveToUse)) {
            $localArchive = Join-Path $repoRoot "research\benchmark\tools\nemo-speech-win-cuda.zip"
            if (Test-Path -LiteralPath $localArchive) {
                $archiveToUse = $localArchive
                Write-Host "Using local runtime archive: $archiveToUse"
            } else {
                $cacheDir = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { $env:TEMP }
                $archiveToUse = Join-Path $cacheDir $archiveName
                if (Test-Path -LiteralPath $archiveToUse) {
                    $existingHash = Get-Sha256Lower -Path $archiveToUse
                    if ($existingHash -ne $expectedSha256) {
                        Write-Warning "Cached archive checksum mismatch; downloading again."
                        Remove-Item -LiteralPath $archiveToUse -Force
                    }
                }
                if (-not (Test-Path -LiteralPath $archiveToUse)) {
                    Write-Host "Downloading $archiveName from $downloadUrl"
                    Invoke-WebRequest -Uri $downloadUrl -OutFile $archiveToUse -UseBasicParsing
                }
            }
        }
        if (-not (Test-Path -LiteralPath $archiveToUse)) {
            throw "Runtime archive not found: $archiveToUse"
        }
        $actualHash = Get-Sha256Lower -Path $archiveToUse
        if ($actualHash -ne $expectedSha256) {
            throw "NeMo-Speech.cpp archive SHA-256 mismatch. Expected $expectedSha256, got $actualHash ($archiveToUse)."
        }
        Write-Host "Verified archive SHA-256: $actualHash"

        $tempExtractRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("voxen-nemo-stage-" + [Guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Force -Path $tempExtractRoot | Out-Null
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        [System.IO.Compression.ZipFile]::ExtractToDirectory($archiveToUse, $tempExtractRoot)

        $candidate = Join-Path $tempExtractRoot $runtimeDirName
        if (-not (Test-Path -LiteralPath $candidate)) {
            # Some archives may wrap the folder; locate bin\nemo_speech_asr_c.dll safely.
            $found = Get-ChildItem -LiteralPath $tempExtractRoot -Directory |
                Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName "bin\nemo_speech_asr_c.dll") } |
                Select-Object -First 1
            if (-not $found) {
                throw "Extracted archive does not contain $runtimeDirName/bin/nemo_speech_asr_c.dll."
            }
            $candidate = $found.FullName
        }
        Test-RuntimeSourceDir -Path $candidate
        $resolvedSourceDir = $candidate
    }

    $destBin = Join-Path $Destination "bin"
    $destLicenses = Join-Path $Destination "share\licenses\nemo-speech"
    $destDoc = Join-Path $Destination "share\doc\nemo-speech"

    if (-not $Force) {
        $already = Test-Path -LiteralPath (Join-Path $destBin "nemo_speech_asr_c.dll")
        if ($already) {
            Write-Host "Runtime already staged at $Destination (use -Force to refresh)."
            exit 0
        }
    }

    New-Item -ItemType Directory -Force -Path $destBin | Out-Null
    if (Test-Path -LiteralPath $destLicenses) {
        Remove-Item -LiteralPath $destLicenses -Recurse -Force
    }
    New-Item -ItemType Directory -Force -Path $destLicenses | Out-Null

    $sourceBin = Join-Path $resolvedSourceDir "bin"
    $copiedBytes = 0L
    foreach ($dll in $requiredDlls) {
        $src = Join-Path $sourceBin $dll
        if (-not (Test-Path -LiteralPath $src)) {
            throw "Required runtime DLL missing from source archive: $dll"
        }
        $dst = Join-Path $destBin $dll
        Copy-Item -LiteralPath $src -Destination $dst -Force
        if ((Get-Item -LiteralPath $dst).Length -le 0) {
            throw "Copied runtime DLL is empty: $dll"
        }
        $copiedBytes += (Get-Item -LiteralPath $dst).Length
    }

    $sourceLicenses = Join-Path $resolvedSourceDir "share\licenses\nemo-speech"
    Copy-Item -Path (Join-Path $sourceLicenses "*") -Destination $destLicenses -Recurse -Force
    foreach ($requiredLicense in @("LICENSE", "NOTICE", "THIRD_PARTY_NOTICES.md", "nvidia\cuda-runtime\EULA.txt")) {
        $licensePath = Join-Path $destLicenses $requiredLicense
        if (-not (Test-Path -LiteralPath $licensePath)) {
            throw "Required runtime license/notice file missing: $requiredLicense"
        }
    }

    $sourceDoc = Join-Path $resolvedSourceDir "share\doc\nemo-speech\README.md"
    if (Test-Path -LiteralPath $sourceDoc) {
        New-Item -ItemType Directory -Force -Path $destDoc | Out-Null
        Copy-Item -LiteralPath $sourceDoc -Destination (Join-Path $destDoc "README.md") -Force
    }

    $manifest = [ordered]@{
        runtime = "NeMo-Speech.cpp"
        version = "v$runtimeVersion"
        archive = $archiveName
        archiveSha256 = $expectedSha256
        sourceUrl = $downloadUrl
        requiredDlls = $requiredDlls
        architecture = "windows-x86_64"
    }
    $manifest | ConvertTo-Json -Depth 5 |
        Set-Content -LiteralPath (Join-Path $Destination "runtime-info.json") -Encoding UTF8

    $totalSize = (Get-ChildItem -LiteralPath $Destination -Recurse -File | Measure-Object -Property Length -Sum).Sum
    Write-Host ("Staged NeMo-Speech.cpp v$runtimeVersion runtime ({0} DLLs, {1:N1} MB) to {2}" -f $requiredDlls.Count, ($totalSize / 1MB), $Destination) -ForegroundColor Green
} finally {
    if ($tempExtractRoot -and (Test-Path -LiteralPath $tempExtractRoot)) {
        Remove-Item -LiteralPath $tempExtractRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}
