# Execute only the directory guard in disposable fixtures. No installer, registry or live application is touched.
param([Parameter(Mandatory)][string]$MakeNsis)
$ErrorActionPreference = "Stop"
$hook = (Resolve-Path "$PSScriptRoot/optional-openmp.nsh").Path
$dir = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ("voxen-guard-" + [guid]::NewGuid()))
$editions = @("voxen", "voxen-lite", "voxen-beta", "voxen-lite-beta")
try {
    foreach ($existing in $editions) {
        $fixture = New-Item -ItemType Directory -Path "$dir/$existing"
        Set-Content -LiteralPath "$fixture/$existing.exe" -Value "fixture"
    }
    foreach ($binary in $editions) {
        $probe = "$dir/probe-$binary.exe"
        @"
Unicode true
RequestExecutionLevel user
SilentInstall silent
OutFile "$probe"
!include "$hook"
!define MAINBINARYNAME "$binary"
Section
  SetErrorLevel 9
  !insertmacro NSIS_HOOK_PREINSTALL
  SetErrorLevel 0
SectionEnd
"@ | Set-Content "$dir/test.nsi" -Encoding utf8BOM
        & $MakeNsis /V2 "$dir/test.nsi"
        if ($LASTEXITCODE) { throw "Cannot compile guard for $binary" }
        foreach ($existing in $editions) {
            $p = Start-Process -FilePath $probe -ArgumentList "/S /D=$dir\$existing" -WindowStyle Hidden -PassThru -Wait
            if (($p.ExitCode -eq 0) -ne ($existing -eq $binary)) {
                throw "Unexpected guard result $binary over $existing ($($p.ExitCode))"
            }
        }
    }
    Write-Host "Passed all 16 installation directory combinations"
} finally {
    if ($dir.Parent.FullName -eq [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetTempPath()) -and $dir.Name -like 'voxen-guard-*') {
        Remove-Item -LiteralPath $dir.FullName -Recurse -Force
    }
}
