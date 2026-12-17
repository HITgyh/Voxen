# Run with pwsh on Windows x64. No Python interpreter or local PoC tree required.
param([string]$SourceDir = "")
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$root = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $root "src-tauri/resources/translation"
$work = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ("voxen-build-" + [guid]::NewGuid()))
function Assert-Digest($Path, $Expected) {
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $Expected) {
        throw "SHA256 mismatch for $Path"
    }
}
function Get-InputArchive($Url, $Name, $Digest) {
    if ($SourceDir) {
        Copy-Item -LiteralPath (Join-Path $SourceDir $Name) -Destination $Name
    } else {
        Invoke-WebRequest -Uri $Url -OutFile $Name -MaximumRetryCount 3
    }
    Assert-Digest $Name $Digest
}
Push-Location $work.FullName
try {
    Get-InputArchive 'https://codeload.github.com/OpenNMT/CTranslate2/tar.gz/refs/tags/v4.9.3' 'ct2-4.9.3.tar.gz' '617a47c0879cad3ead9f937644c2bf968faf7b1cd9b26868cfeb0abb5c39153a'
    Get-InputArchive 'https://codeload.github.com/google/sentencepiece/tar.gz/refs/tags/v0.1.99' 'sentencepiece-0.1.99.tar.gz' '63617eaf56c7a3857597dcd8780461f57dd21381b56a27716ef7d7e02e14ced4'
    Get-InputArchive 'https://files.pythonhosted.org/packages/59/2c/2079a18c96ab6dd3302da35255dfe396c2c9edd3f944fb313e3e79e773ac/ctranslate2-4.9.3-cp312-cp312-win_amd64.whl' 'ctranslate2-4.9.3-cp312-cp312-win_amd64.whl' '0178e9b98744e2ee9e4cfe470b91dc28a83720e9f52fdb7c26bc5356cd341316'
    foreach ($archive in 'ct2-4.9.3.tar.gz','sentencepiece-0.1.99.tar.gz') {
        [string[]]$paths = if ($archive.StartsWith('ct2')) { 'CTranslate2-4.9.3/include' } else { 'sentencepiece-0.1.99/src','sentencepiece-0.1.99/third_party' }
        tar.exe -xf $archive @paths
        if ($LASTEXITCODE) { throw "Extraction failed: $archive" }
    }
    tar.exe -xf ctranslate2-4.9.3-cp312-cp312-win_amd64.whl ctranslate2/ctranslate2.dll ctranslate2/libiomp5md.dll
    if ($LASTEXITCODE) { throw "Wheel extraction failed" }
    Assert-Digest 'ctranslate2/ctranslate2.dll' '14b6670714bd7969e6d2f310ee46a2b3901b77e317e1d75d62870401a00823df'
    Assert-Digest 'ctranslate2/libiomp5md.dll' '982233366b0afcda1e0f55a0b134097e35b779613f54ddb69e685e6cd06b755f'

    $vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (!$vs) { throw "MSVC x64 tools required" }
    Copy-Item "$root/src-tauri/native/translation/voxen_translation_bridge.*" .
    $vcvars = Join-Path $vs 'VC/Auxiliary/Build/vcvars64.bat'
    & cmd.exe /d /c "call `"$vcvars`" >nul && set" | ForEach-Object {
        if ($_ -match '^([^=]+)=(.*)$') { [Environment]::SetEnvironmentVariable($Matches[1],$Matches[2],'Process') }
    }
    if ($LASTEXITCODE) { throw "MSVC initialization failed" }
    $exports = dumpbin.exe /nologo /exports ctranslate2/ctranslate2.dll | ForEach-Object {
        if ($_ -match '^\s*\d+\s+[0-9A-F]+\s+[0-9A-F]+\s+(\S+)') { $Matches[1] }
    }
    if (!$exports) { throw "Missing CTranslate2 exports" }
    @('LIBRARY ctranslate2.dll','EXPORTS') + $exports | Set-Content ctranslate2.def -Encoding ascii
    lib.exe /nologo /def:ctranslate2.def /machine:x64 /out:ctranslate2.lib
    if ($LASTEXITCODE) { throw "Import library creation failed" }
    @('#pragma once','#define VERSION "0.1.99"','#define PACKAGE "sentencepiece"','#define PACKAGE_STRING "sentencepiece"','#define INSTALL_DATADIR "."') | Set-Content config.h -Encoding ascii
    $sp = 'sentencepiece-0.1.99'
    $sources = 'bpe_model','char_model','error','filesystem','model_factory','model_interface','normalizer','sentencepiece_processor','unigram_model','util','word_model','builtin_pb/sentencepiece.pb','builtin_pb/sentencepiece_model.pb' | ForEach-Object { "$sp/src/$_.cc" }
    $sources += "$sp/third_party/absl/flags/flag.cc"
    $sources += Get-ChildItem "$sp/third_party/protobuf-lite/*.cc" | ForEach-Object { "$sp/third_party/protobuf-lite/$($_.Name)" }
    cl.exe /nologo /MP /c /O2 /MD /EHsc /std:c++17 /utf-8 /DHAVE_PTHREAD /D_USE_INTERNAL_STRING_VIEW /D_CRT_SECURE_NO_WARNINGS /wd4267 /wd4244 /wd4305 /wd4018 /I. /ICTranslate2-4.9.3/include "/I$sp" "/I$sp/src" "/I$sp/src/builtin_pb" "/I$sp/third_party/protobuf-lite" @sources voxen_translation_bridge.cpp
    if ($LASTEXITCODE) { throw "Translation bridge compilation failed" }
    link.exe /nologo /dll /machine:x64 /Brepro /out:ctranslate2/voxen_translation_bridge.dll *.obj ctranslate2.lib
    if ($LASTEXITCODE) { throw "Translation bridge link failed" }
    $bridge = (Get-FileHash ctranslate2/voxen_translation_bridge.dll).Hash
    Write-Host "Compiled x64 bridge SHA-256 $bridge"
    foreach ($component in 'protobuf-lite','absl','darts_clone') {
        $original = (Get-Content -Raw "$sp/third_party/$component/LICENSE") -replace '\s+', ' '
        $notice = (Get-Content -Raw "$dest/$($component)_LICENSE.txt") -replace '\s+', ' '
        if ($original.Trim() -cne $notice.Trim()) { throw "License mismatch for $component" }
    }
    Copy-Item ctranslate2/*.dll $dest -Force
    $record = Join-Path $root 'src-tauri/target/translation-bridge.sha256'
    New-Item -ItemType Directory -Force (Split-Path $record) | Out-Null
    Set-Content $record $bridge -Encoding ascii
} finally {
    Pop-Location
    if ($work.Parent.FullName -eq [IO.Path]::GetTempPath().TrimEnd('\') -and $work.Name -match '^voxen-build-[a-f0-9-]{36}$') {
        Remove-Item -LiteralPath $work.FullName -Recurse -Force
    }
}
