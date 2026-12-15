# Runs every validation that CI runs. Usage: powershell -File scripts/check.ps1
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

function Invoke-Step([string]$Name, [scriptblock]$Step) {
    Write-Host "== $Name" -ForegroundColor Cyan
    & $Step
    if ($LASTEXITCODE -ne 0) { Write-Host "FAILED: $Name" -ForegroundColor Red; exit 1 }
}

$env:RUSTDOCFLAGS = '-D warnings'
Invoke-Step 'format' { cargo fmt --all --check }
Invoke-Step 'clippy' { cargo clippy --workspace --all-targets --locked -- -D warnings }
Invoke-Step 'tests' { cargo test --workspace --locked --quiet }
Invoke-Step 'api docs' { cargo doc --workspace --no-deps --locked --quiet }
Invoke-Step 'project docs' { & "$PSScriptRoot\check-docs.ps1" }
if (Get-Command cargo-deny -ErrorAction SilentlyContinue) {
    Invoke-Step 'dependencies' { cargo-deny --log-level error check }
} else {
    Write-Host 'SKIPPED: dependencies (cargo install cargo-deny --locked)' -ForegroundColor Yellow
}
Write-Host 'All checks passed' -ForegroundColor Green
