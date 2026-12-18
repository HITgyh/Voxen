# Keep development DLLs available after packaging, even on build failure.
param([Parameter(Mandatory)][string]$Tag, [string]$OutputDir = "")
$ErrorActionPreference = "Stop"
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$dir = Join-Path $root 'src-tauri/resources/translation'
$backup = Join-Path $root "src-tauri/target/installer-$([guid]::NewGuid())"
$files = @('libiomp5md.dll','README.md','INTEL_OPENMP_NOTICE.txt')
if (Test-Path "$dir/Install-OpenMP.ps1") { throw 'Unexpected installer helper in development resources' }
New-Item -ItemType Directory $backup | Out-Null
Push-Location $root
try {
    foreach ($name in $files) {
        Move-Item -LiteralPath "$dir/$name" -Destination $backup
    }
    Copy-Item "$PSScriptRoot/Install-OpenMP.ps1" $dir
    Copy-Item "$PSScriptRoot/translation-readme.md" "$dir/README.md"
    Copy-Item "$PSScriptRoot/Intel-notice.txt" "$dir/INTEL_OPENMP_NOTICE.txt"
    & "$root/node_modules/.bin/tauri.cmd" build --bundles nsis --config "$PSScriptRoot/bundle.json"
    if ($LASTEXITCODE) { throw 'Installer build failed' }
    & "$root/scripts/verify-release.ps1" -Tag $Tag -OnlineOpenMP -OutputDir $OutputDir
    if ($LASTEXITCODE) { throw 'Release checks failed' }

    & node scripts/lite.mjs build
    if ($LASTEXITCODE) { throw 'Lite installer build failed' }
    & "$root/scripts/verify-release.ps1" -Tag $Tag -OnlineOpenMP -Lite -OutputDir $OutputDir
    if ($LASTEXITCODE) { throw 'Lite release checks failed' }
} finally {
    Pop-Location
    foreach ($name in $files) {
        if (Test-Path "$backup/$name") {
            Move-Item -LiteralPath "$backup/$name" -Destination "$dir/$name" -Force
        }
    }
    if (Test-Path "$dir/Install-OpenMP.ps1") { Remove-Item -LiteralPath "$dir/Install-OpenMP.ps1" }
    Remove-Item -LiteralPath $backup
}
