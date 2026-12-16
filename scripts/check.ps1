# Local Voxen quality gate (mirrors .github/workflows/ci-windows.yml).
$ErrorActionPreference = "Stop"

function Invoke-Step {
    param([string]$Name, [scriptblock]$Action)
    Write-Host "==> $Name" -ForegroundColor Cyan
    & $Action
    if ($LASTEXITCODE -ne 0) {
        throw "$Name failed with exit code $LASTEXITCODE"
    }
}

Invoke-Step "release script tests" { npm run test:scripts }
Invoke-Step "version manifest consistency" { npm run version:check }
Invoke-Step "frontend typecheck" { npm run typecheck }
Invoke-Step "frontend build" { npm run build }
Invoke-Step "rust fmt check" { cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check }
Invoke-Step "rust clippy" { cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings }
Invoke-Step "rust tests" { cargo test --manifest-path src-tauri/Cargo.toml }

Write-Host "All Voxen quality checks passed." -ForegroundColor Green
