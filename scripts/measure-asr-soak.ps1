# Run with PowerShell 7.4+ on Windows. Uses an existing local mono 16 kHz WAV.
# Reads process-specific WDDM counters. Missing GPU readings are left blank.
param(
    [Parameter(Mandatory)][string]$Wav,
    [Parameter(Mandatory)][string]$ModelsDir,
    [Parameter(Mandatory)][ValidateSet("cpu", "cuda")][string]$Backend,
    [ValidateRange(1, 100000)][int]$Rounds = 250
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path "$PSScriptRoot/..").Path
$source = (Get-Item -LiteralPath $Wav -ErrorAction Stop).FullName
$models = (Get-Item -LiteralPath $ModelsDir -ErrorAction Stop).FullName
$results = New-Item -ItemType Directory -Path "$root/src-tauri/target/soak-$Backend-$(New-Guid)"
$artifacts = cargo test --release --manifest-path "$root/src-tauri/Cargo.toml" --lib --no-run --message-format=json |
    ForEach-Object { $_ | ConvertFrom-Json } |
    Where-Object { $_.reason -eq "compiler-artifact" -and $_.profile.test -and $_.executable }
if ($LASTEXITCODE -ne 0 -or @($artifacts).Count -ne 1) { throw "Could not build the ASR test executable" }

$log = "$($results.FullName)/test.log"
$csv = "$($results.FullName)/resources.csv"
Write-Host "Results in $($results.FullName)"
$variables = @{
    VOXEN_SOAK_WAV = $source
    VOXEN_MODELS_DIR = $models
    VOXEN_SOAK_BACKEND = $Backend.ToLowerInvariant()
    VOXEN_SOAK_ROUNDS = [string]$Rounds
}
$process = Start-Process -FilePath $artifacts.executable -WindowStyle Hidden -PassThru `
    -ArgumentList "asr::worker::tests::sustained_model_reuse --exact --ignored --nocapture" `
    -Environment $variables -RedirectStandardOutput $log -RedirectStandardError "$($results.FullName)/stderr.log"
$timer = [Diagnostics.Stopwatch]::StartNew()
try {
    while (!$process.HasExited) {
        $gpu = @(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -ErrorAction SilentlyContinue |
            Where-Object { $_.Name.StartsWith("pid_$($process.Id)_") })
        $process.Refresh()
        if ($process.HasExited) { break }
        [pscustomobject]@{
            Seconds = [math]::Round($timer.Elapsed.TotalSeconds, 2)
            Pid = $process.Id
            WorkingSetMiB = [math]::Round($process.WorkingSet64 / 1MB, 2)
            PrivateMiB = [math]::Round($process.PrivateMemorySize64 / 1MB, 2)
            Handles = $process.HandleCount
            Threads = $process.Threads.Count
            DedicatedMiB = if ($gpu.Count) { [math]::Round(($gpu | Measure-Object DedicatedUsage -Sum).Sum / 1MB, 2) }
            SharedMiB = if ($gpu.Count) { [math]::Round(($gpu | Measure-Object SharedUsage -Sum).Sum / 1MB, 2) }
            Unloaded = [bool]((Get-Content $log -Tail 2) -match "^UNLOADED ")
        } | Export-Csv -Path $csv -Append
        if ($process.WaitForExit(3000)) { break }
    }
    $process.WaitForExit()
    if ($process.ExitCode -ne 0 -or !(Select-String -Path $log -Pattern "^UNLOADED $Rounds$" -Quiet)) {
        throw "ASR soak test failed. Check $log and stderr.log."
    }
    Write-Host "Completed $Rounds sessions. Resource samples saved to $csv"
} finally {
    if (!$process.HasExited) { $process.Kill() }
    $process.Dispose()
}
