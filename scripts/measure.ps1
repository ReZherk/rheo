# Measures the release engine in an isolated home. See docs/PERFORMANCE.md.
param([int]$Runs = 10, [int]$IdleSeconds = 60)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$bin = "$root\target\release"
cargo build --release --locked --quiet --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE -ne 0) { exit 1 }

$previousHome = $env:RHEO_HOME
$env:RHEO_HOME = Join-Path ([IO.Path]::GetTempPath()) "rheo-measure-$PID"
New-Item -ItemType Directory $env:RHEO_HOME | Out-Null

function Start-Engine {
    $process = Start-Process "$bin\rheo.exe" -PassThru -WindowStyle Hidden
    for ($i = 0; $i -lt 200; $i++) {
        $status = & "$bin\rheoctl.exe" status
        if ($LASTEXITCODE -eq 0) { return $process, ($status -join "`n") }
        Start-Sleep -Milliseconds 25
    }
    throw 'the engine did not start'
}

try {
    $startup = foreach ($run in 1..$Runs) {
        $process, $status = Start-Engine
        [int][regex]::Match($status, 'ready in (\d+) ms').Groups[1].Value
        & "$bin\rheoctl.exe" stop | Out-Null
        $process.WaitForExit()
    }
    $process, $status = Start-Engine
    Start-Sleep -Seconds 2
    $process.Refresh()
    $cpuBefore = $process.TotalProcessorTime
    Start-Sleep -Seconds $IdleSeconds
    $process.Refresh()
    $cpu = ($process.TotalProcessorTime - $cpuBefore).TotalMilliseconds
    $sorted = $startup | Sort-Object
    Write-Host $status
    [pscustomobject]@{
        'Startup median (ms)'   = $sorted[[int][math]::Floor($Runs / 2)]
        'Startup max (ms)'      = $sorted[-1]
        'Private memory (MB)'   = [math]::Round($process.PrivateMemorySize64 / 1MB, 2)
        'Working set (MB)'      = [math]::Round($process.WorkingSet64 / 1MB, 2)
        'CPU time (ms)'         = $cpu
        'CPU (% of one core)'   = [math]::Round($cpu / ($IdleSeconds * 10), 3)
        'Interval (s)'          = $IdleSeconds
        'Threads'               = $process.Threads.Count
        'Handles'               = $process.HandleCount
        'Engine file size (KB)' = [math]::Round((Get-Item "$bin\rheo.exe").Length / 1KB)
    } | Format-List
} finally {
    & "$bin\rheoctl.exe" stop 2>$null | Out-Null
    if ($process) { $process.WaitForExit(5000) | Out-Null }
    Remove-Item -Recurse -Force $env:RHEO_HOME
    $env:RHEO_HOME = $previousHome
}
