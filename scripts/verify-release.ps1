# Verifies a Voxen Windows release build, copies the NSIS installer to a clean
# release-assets directory and writes SHA256SUMS.txt.
#
# Fails (non-zero exit) if:
#   - release tag or manifest versions are invalid/mismatched
#   - required runtime resources (NeMo-Speech.cpp, CUDA DLLs, Silero VAD,
#     ONNX Runtime) or license/notice files are missing
#   - model weights were accidentally staged for bundling
#   - voxen.exe is not x64 or its version metadata does not match the release
#   - the NSIS installer is missing, misnamed or does not bundle runtime files
#   - SHA-256 generation or verification fails
#
# Usage:
#   pwsh -NoProfile -File scripts/verify-release.ps1 -Tag v0.1.0
param(
    [Parameter(Mandatory = $true)]
    [string]$Tag,
    [string]$RepoRoot = "",
    [string]$OutputDir = "",
    [switch]$OnlineOpenMP,
    [switch]$Lite
)

$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($RepoRoot)) {
    $RepoRoot = Split-Path -Parent $PSScriptRoot
}
$RepoRoot = (Resolve-Path -LiteralPath $RepoRoot).Path
if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    $OutputDir = Join-Path $RepoRoot "release-assets"
}

$runtimeDirName = "nemo-speech-0.3.1-windows-x86_64-cuda"
$requiredNemoDlls = @(
    "nemo_speech_asr_c.dll", "nemo_speech_asr.dll", "nemo_speech_speechlm.dll",
    "ggml.dll", "ggml-base.dll", "ggml-cpu.dll", "ggml-cuda.dll",
    "llama.dll", "llama-common.dll",
    "cublas64_13.dll", "cublasLt64_13.dll",
    "vcomp140.dll", "concrt140.dll",
    "msvcp140.dll", "msvcp140_1.dll", "msvcp140_2.dll",
    "msvcp140_atomic_wait.dll", "msvcp140_codecvt_ids.dll",
    "vcruntime140.dll", "vcruntime140_1.dll"
)
$requiredNemoLicenses = @(
    "LICENSE", "NOTICE", "THIRD_PARTY_NOTICES.md", "nvidia\cuda-runtime\EULA.txt"
)

function Assert-FileExists {
    param([string]$Path, [string]$Description)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "Missing required $Description`: $Path"
    }
    if ((Get-Item -LiteralPath $Path).Length -le 0) {
        throw "Required $Description is empty: $Path"
    }
}

function Get-PeMachine {
    param([string]$Path)
    $bytes = [System.IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $Path).Path)
    if ($bytes.Length -lt 64) { throw "File is too small to be a PE executable: $Path" }
    $peOffset = [BitConverter]::ToInt32($bytes, 0x3C)
    if ($peOffset -lt 0 -or ($peOffset + 6) -ge $bytes.Length) {
        throw "Invalid PE header offset in $Path"
    }
    return [BitConverter]::ToUInt16($bytes, $peOffset + 4)
}

function Assert-NoModelWeights {
    param([string]$Root)
    if (-not (Test-Path -LiteralPath $Root)) { return }
    $forbiddenExtensions = @(".gguf", ".ggml", ".safetensors", ".pt", ".pth", ".ckpt", ".bin")
    $files = Get-ChildItem -LiteralPath $Root -Recurse -File
    foreach ($file in $files) {
        $ext = $file.Extension.ToLowerInvariant()
        if ($forbiddenExtensions -contains $ext) {
            throw "Model weight/binary file must not be bundled: $($file.FullName)"
        }
        if ($ext -eq ".onnx" -and $file.Name -ne "silero_vad.onnx") {
            throw "Unexpected ONNX model in bundle resources: $($file.FullName)"
        }
    }
}

Write-Host "==> Validating release tag and version manifests ($Tag)" -ForegroundColor Cyan
& node (Join-Path $RepoRoot "scripts\version-sync.mjs") check $Tag
if ($LASTEXITCODE -ne 0) {
    throw "Release tag or version validation failed for $Tag."
}
$version = $Tag.Trim().Substring(1)
$baseVersion = ($version -split "-")[0]

$resourcesRoot = Join-Path $RepoRoot "src-tauri\resources"
Write-Host "==> Verifying required bundled runtime resources" -ForegroundColor Cyan
Assert-FileExists (Join-Path $resourcesRoot "vad\silero_vad.onnx") "Silero VAD ONNX model"
Assert-FileExists (Join-Path $resourcesRoot "vad\SILERO_VAD_LICENSE.txt") "Silero VAD license"
Assert-FileExists (Join-Path $resourcesRoot "onnxruntime\onnxruntime.dll") "ONNX Runtime DLL"
Assert-FileExists (Join-Path $resourcesRoot "onnxruntime\ONNXRUNTIME_LICENSE.txt") "ONNX Runtime license"

$translationRuntimeDir = Join-Path $resourcesRoot "translation"
foreach ($file in @(
    "voxen_translation_bridge.dll",
    "ctranslate2.dll",
    $(if ($OnlineOpenMP) { "Install-OpenMP.ps1" } else { "libiomp5md.dll" }),
    "CTRANSLATE2_LICENSE.txt",
    "SENTENCEPIECE_LICENSE.txt",
    "INTEL_OPENMP_NOTICE.txt",
    "THIRD_PARTY_NOTICES.md"
)) {
    Assert-FileExists (Join-Path $translationRuntimeDir $file) "native translation runtime ($file)"
}
$translationDlls = Get-ChildItem -LiteralPath $translationRuntimeDir -File -Filter "*.dll"
$forbiddenTranslationDlls = @("nvcuda.dll", "cudart64_12.dll", "cublas64_12.dll", "cublasLt64_12.dll", "cudnn64_9.dll")
foreach ($dll in $translationDlls) {
    if ($forbiddenTranslationDlls -contains $dll.Name.ToLowerInvariant()) {
        throw "CUDA runtime DLL must not be bundled with the CPU translation backend: $($dll.FullName)"
    }
}
$expectedTranslationHashes = @{
    "voxen_translation_bridge.dll" = (Get-Content -Raw (Join-Path $RepoRoot "src-tauri/target/translation-bridge.sha256")).Trim()
    "ctranslate2.dll" = "14b6670714bd7969e6d2f310ee46a2b3901b77e317e1d75d62870401a00823df"
    "libiomp5md.dll" = "982233366b0afcda1e0f55a0b134097e35b779613f54ddb69e685e6cd06b755f"
}
if ($OnlineOpenMP) {
    $expectedTranslationHashes.Remove("libiomp5md.dll")
    $expectedTranslationHashes["Install-OpenMP.ps1"] = (Get-FileHash "$PSScriptRoot/windows-installer/Install-OpenMP.ps1").Hash
    if (Get-ChildItem $resourcesRoot -Recurse -File -Filter libiomp5md.dll) { throw "Unexpected Intel DLL" }
}
foreach ($name in $expectedTranslationHashes.Keys) {
    $actualHash = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $translationRuntimeDir $name)).Hash.ToLowerInvariant()
    if ($actualHash -ne $expectedTranslationHashes[$name]) {
        throw "Translation runtime hash mismatch for $name`: expected $($expectedTranslationHashes[$name]), got $actualHash"
    }
}

$nemoRoot = Join-Path $resourcesRoot "nemo-speech"
$nemoBin = Join-Path $nemoRoot "bin"
foreach ($dll in $requiredNemoDlls) {
    Assert-FileExists (Join-Path $nemoBin $dll) "NeMo-Speech.cpp runtime DLL ($dll)"
}
$nemoLicenses = Join-Path $nemoRoot "share\licenses\nemo-speech"
foreach ($license in $requiredNemoLicenses) {
    Assert-FileExists (Join-Path $nemoLicenses $license) "NeMo-Speech.cpp license/notice ($license)"
}
Assert-FileExists (Join-Path $nemoRoot "runtime-info.json") "staged runtime manifest"
$runtimeInfo = Get-Content -LiteralPath (Join-Path $nemoRoot "runtime-info.json") -Raw | ConvertFrom-Json
$expectedArchiveSha = "bb10ec6dc4bbc0b385a3a8c104ec85e64453a66b55ed1b7634fb978ea3844279"
if ($runtimeInfo.archiveSha256 -ne $expectedArchiveSha) {
    throw "Staged NeMo runtime archive SHA-256 mismatch in runtime-info.json: $($runtimeInfo.archiveSha256)"
}
Assert-NoModelWeights -Root $resourcesRoot

# Tauri copies bundle resources to target/release/<target> during bundling.
$target = Join-Path $RepoRoot "src-tauri/target"
if ($Lite) {
    $target = if ($env:VOXEN_LITE_TARGET_DIR) { $env:VOXEN_LITE_TARGET_DIR } else { Join-Path $target "lite" }
}
$bundledResourcesRoot = Join-Path $target "release"
$preview = $version -ne $baseVersion
$product = if ($Lite) { "Voxen Lite" } else { "Voxen" }
$identifier = if ($Lite) { "com.voxen.lite" } else { "com.voxen.desktop" }
if ($preview) { $product += " Beta"; $identifier += ".beta" }
$binary = $product.ToLowerInvariant().Replace(" ", "-") + ".exe"
foreach ($relative in @(
    "vad\silero_vad.onnx",
    "onnxruntime\onnxruntime.dll",
    "translation\voxen_translation_bridge.dll",
    "translation\ctranslate2.dll",
    $(if ($OnlineOpenMP) { "translation\Install-OpenMP.ps1" } else { "translation\libiomp5md.dll" }),
    "translation\CTRANSLATE2_LICENSE.txt",
    "translation\SENTENCEPIECE_LICENSE.txt",
    "translation\INTEL_OPENMP_NOTICE.txt",
    "translation\THIRD_PARTY_NOTICES.md",
    "nemo-speech\bin\nemo_speech_asr_c.dll",
    "nemo-speech\bin\ggml-cuda.dll",
    "nemo-speech\bin\cublas64_13.dll",
    "nemo-speech\bin\cublasLt64_13.dll",
    "nemo-speech\share\licenses\nemo-speech\LICENSE",
    "nemo-speech\share\licenses\nemo-speech\nvidia\cuda-runtime\EULA.txt"
)) {
    Assert-FileExists (Join-Path $bundledResourcesRoot $relative) "bundled release resource ($relative)"
}
Assert-NoModelWeights -Root (Join-Path $bundledResourcesRoot "nemo-speech")
Assert-NoModelWeights -Root (Join-Path $bundledResourcesRoot "translation")
foreach ($name in $expectedTranslationHashes.Keys) {
    if ((Get-FileHash (Join-Path $bundledResourcesRoot "translation/$name")).Hash -ne $expectedTranslationHashes[$name]) {
        throw "Bundled translation DLL differs from staged build: $name"
    }
}

Write-Host "==> Verifying application executable" -ForegroundColor Cyan
$appExe = Join-Path $bundledResourcesRoot $binary
Assert-FileExists $appExe "release executable $binary"
$appMachine = Get-PeMachine -Path $appExe
if ($appMachine -ne 0x8664) {
    throw ("Release executable is not x64 (PE machine 0x{0:X4}, expected 0x8664)." -f $appMachine)
}
$appVersion = (Get-Item -LiteralPath $appExe).VersionInfo
$appProductVersion = $appVersion.ProductVersion
$appFileVersion = $appVersion.FileVersion
$validAppVersions = @($version, $baseVersion, "$baseVersion.0")
if (($validAppVersions -notcontains $appProductVersion) -and ($validAppVersions -notcontains $appFileVersion)) {
    throw "$binary version metadata mismatch: FileVersion=$appFileVersion ProductVersion=$appProductVersion expected $version (base $baseVersion)."
}

Write-Host "==> Verifying NSIS installer and bundled files" -ForegroundColor Cyan
$installerName = "$($product)_$($version)_x64-setup.exe"
$installerPath = Join-Path $bundledResourcesRoot "bundle/nsis/$installerName"
$installerName = $installerName.Replace(" ", "-")
Assert-FileExists $installerPath "NSIS installer ($installerName)"
$installerMachine = Get-PeMachine -Path $installerPath
# NSIS produces a 32-bit installer stub that installs the x64 application.
if ($installerMachine -ne 0x014C) {
    throw ("NSIS installer stub has unexpected PE machine 0x{0:X4} (expected 0x014C NSIS x86 stub; payload verified x64)." -f $installerMachine)
}
$nsiPath = Join-Path $bundledResourcesRoot "nsis/x64/installer.nsi"
Assert-FileExists $nsiPath "generated NSIS script"
$nsiContent = Get-Content -LiteralPath $nsiPath -Raw
foreach ($expected in @("PRODUCTNAME `"$product`"", "BUNDLEID `"$identifier`"", "MAINBINARYNAME `"$([IO.Path]::GetFileNameWithoutExtension($binary))`"")) {
    if (!$nsiContent.Contains("!define $expected")) { throw "Wrong installer identity: $expected" }
}
if ($OnlineOpenMP -and ($nsiContent -match '(?im)^\s*File\s+.*libiomp5md\.dll' -or $nsiContent -notmatch 'optional-openmp\.nsh')) {
    throw "Wrong NSIS runtime packaging"
}
foreach ($requiredNsiEntry in @(
    $binary,
    "vad\silero_vad.onnx",
    "onnxruntime\onnxruntime.dll",
    "translation\voxen_translation_bridge.dll",
    "translation\ctranslate2.dll",
    $(if ($OnlineOpenMP) { "translation\Install-OpenMP.ps1" } else { "translation\libiomp5md.dll" }),
    "translation\CTRANSLATE2_LICENSE.txt",
    "translation\SENTENCEPIECE_LICENSE.txt",
    "translation\INTEL_OPENMP_NOTICE.txt",
    "translation\THIRD_PARTY_NOTICES.md",
    "nemo-speech\bin\nemo_speech_asr_c.dll",
    "nemo-speech\bin\nemo_speech_asr.dll",
    "nemo-speech\bin\ggml-cuda.dll",
    "nemo-speech\bin\cublas64_13.dll",
    "nemo-speech\bin\cublasLt64_13.dll",
    "nemo-speech\share\licenses\nemo-speech\LICENSE",
    "nemo-speech\share\licenses\nemo-speech\NOTICE",
    "nemo-speech\share\licenses\nemo-speech\nvidia\cuda-runtime\EULA.txt"
)) {
    if ($nsiContent -notmatch [Regex]::Escape($requiredNsiEntry)) {
        throw "Generated NSIS installer script does not include required entry: $requiredNsiEntry"
    }
}
if ($nsiContent -match '\.gguf') {
    throw "Generated NSIS installer script unexpectedly references a GGUF model weight."
}

Write-Host "==> Generating SHA256SUMS.txt" -ForegroundColor Cyan

New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
$assetPath = Join-Path $OutputDir $installerName
Copy-Item -LiteralPath $installerPath -Destination $assetPath -Force
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $assetPath).Hash.ToLowerInvariant()
if ($hash.Length -ne 64) {
    throw "SHA-256 generation failed for $installerName"
}
$checksumLine = "$hash  $installerName"
$checksumPath = Join-Path $OutputDir "SHA256SUMS.txt"
$lines = @($checksumLine)
if ($Lite) {
    $standard = if ($preview) { "Voxen-Beta_$($version)_x64-setup.exe" } else { "Voxen_$($version)_x64-setup.exe" }
    $standardHash = (Get-FileHash -LiteralPath (Join-Path $OutputDir $standard)).Hash.ToLowerInvariant()
    $lines = @("$standardHash  $standard", $checksumLine)
}
Set-Content -LiteralPath $checksumPath -Value $lines -Encoding ASCII

$parsed = @(Get-Content -LiteralPath $checksumPath | Where-Object { $_.Trim() -ne "" })
if (($parsed -join '|') -cne ($lines -join '|')) {
    throw "SHA256SUMS.txt verification failed."
}
$listedName = ($checksumLine -split '\s+', 2)[1]
if ($listedName -ne $installerName -or -not (Test-Path -LiteralPath (Join-Path $OutputDir $listedName))) {
    throw "SHA256SUMS.txt references missing or unexpected asset: $listedName"
}
$recheck = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $OutputDir $listedName)).Hash.ToLowerInvariant()
if ($recheck -ne $hash) {
    throw "SHA-256 re-verification failed for $installerName."
}

$installerSizeMb = [Math]::Round((Get-Item -LiteralPath $assetPath).Length / 1MB, 2)
Write-Host "Release verification passed:" -ForegroundColor Green
Write-Host "  Tag:       $Tag (version $version)"
Write-Host "  Installer: $installerName ($installerSizeMb MB, x64 payload; NSIS x86 stub)"
Write-Host "  Output:    $OutputDir"
Write-Host "  SHA-256:   $hash"
