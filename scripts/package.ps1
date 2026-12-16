# Makes the installer: dist\Rheo-Setup-<version>.exe. Nothing is installed.
# Usage: powershell -File scripts/package.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Set-Location $root
# Apart from target\release, where somebody may be running Rheo.
$target = "$root\target\package"
cargo build --release --locked --workspace --bins --target-dir $target
if ($LASTEXITCODE -ne 0) { exit 1 }
cargo build --release --locked -p rheo-setup --example pack --target-dir $target
if ($LASTEXITCODE -ne 0) { exit 1 }
$version = (& "$target\release\rheoctl.exe" --version) -replace '^rheoctl ', ''
New-Item -ItemType Directory -Force "$root\dist" | Out-Null
$installer = "$root\dist\Rheo-Setup-$version.exe"
& "$target\release\examples\pack.exe" "$target\release" "$root\assets\rheo.ico" $installer
if ($LASTEXITCODE -ne 0) { exit 1 }
$hash = (Get-FileHash $installer -Algorithm SHA256).Hash
Write-Host ('{0}  {1:n1} MB' -f $installer, ((Get-Item $installer).Length / 1MB))
Write-Host "SHA-256  $hash"
