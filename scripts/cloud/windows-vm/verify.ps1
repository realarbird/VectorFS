# Runs the same checks as the Windows CI job on an unpacked source tree: cargo xtask verify, then
# the offscreen GPU smoke on whatever adapter the VM offers (software WARP, as on CI runners).
param([Parameter(Mandatory)] [string] $Source)
$ErrorActionPreference = 'Stop'
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
$env:CARGO_TARGET_DIR = Join-Path 'C:\vfs\target' (Split-Path -Leaf $Source)
$env:CARGO_BUILD_JOBS = '4'
# Disk in the VM is the limit: no incremental cache. Test behaviour does not depend on it.
$env:CARGO_INCREMENTAL = '0'
Set-Location $Source
cargo +1.99.1 xtask verify
if ($LASTEXITCODE) { Write-Host "verify failed with $LASTEXITCODE"; exit $LASTEXITCODE }
cargo +1.99.1 run --locked -p vfs-app -- --smoke
if ($LASTEXITCODE) { Write-Host "smoke failed with $LASTEXITCODE"; exit $LASTEXITCODE }
Write-Host 'Windows verify and smoke passed'
