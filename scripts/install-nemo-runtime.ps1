# Copies the NeMo-Speech.cpp v0.3.1 Windows CUDA runtime into Voxen's per-user runtime
# directory so the desktop app can locate it without setting environment variables.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File scripts/install-nemo-runtime.ps1
#   powershell -ExecutionPolicy Bypass -File scripts/install-nemo-runtime.ps1 -Source "D:\path\to\nemo-speech-0.3.1-windows-x86_64-cuda"
param(
    [string]$Source = "",
    [string]$Destination = ""
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot

if ([string]::IsNullOrWhiteSpace($Source)) {
    $Source = Join-Path $repoRoot "research\benchmark\tools\nemo-speech\nemo-speech-0.3.1-windows-x86_64-cuda"
}
if ([string]::IsNullOrWhiteSpace($Destination)) {
    $Destination = Join-Path $env:APPDATA "com.voxen.desktop\runtime\nemo-speech"
}

$sourceBin = Join-Path $Source "bin"
if (-not (Test-Path (Join-Path $sourceBin "nemo_speech_asr_c.dll"))) {
    throw "Source runtime not found at $Source (expected bin\nemo_speech_asr_c.dll). Download the NeMo-Speech.cpp v0.3.1 Windows x86_64 CUDA archive first."
}

$destBin = Join-Path $Destination "bin"
New-Item -ItemType Directory -Force -Path $destBin | Out-Null

# Copy only the runtime DLLs needed by the CUDA build (plus the CLI is not required).
$dlls = @(
    "nemo_speech_asr_c.dll", "nemo_speech_asr.dll", "nemo_speech_speechlm.dll",
    "ggml.dll", "ggml-base.dll", "ggml-cpu.dll", "ggml-cuda.dll",
    "llama.dll", "llama-common.dll",
    "cublas64_13.dll", "cublasLt64_13.dll",
    "vcomp140.dll", "concrt140.dll",
    "msvcp140.dll", "msvcp140_1.dll", "msvcp140_2.dll",
    "msvcp140_atomic_wait.dll", "msvcp140_codecvt_ids.dll",
    "vcruntime140.dll", "vcruntime140_1.dll"
)

foreach ($dll in $dlls) {
    $src = Join-Path $sourceBin $dll
    if (-not (Test-Path $src)) {
        Write-Warning "Missing source DLL: $dll"
        continue
    }
    Copy-Item -Force $src (Join-Path $destBin $dll)
}

$verify = Join-Path $destBin "nemo_speech_asr_c.dll"
if (-not (Test-Path $verify)) {
    throw "Runtime installation failed: $verify was not copied."
}

Write-Host "NeMo-Speech.cpp runtime installed to: $Destination" -ForegroundColor Green
Write-Host "Voxen will detect this runtime automatically. The model is downloaded separately from the Live Transcript page."
