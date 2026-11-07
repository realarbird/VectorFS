# Installs what VectorFS's Windows build needs, once: the MSVC build tools and Windows SDK that
# Rust's x86_64-pc-windows-msvc target links with, and Rust 1.99.1. Safe to run again.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$tools = 'C:\vfs\tools'
New-Item -ItemType Directory -Force $tools | Out-Null

$msvc = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC'
if (-not (Test-Path $msvc)) {
    Write-Host 'Installing Visual Studio 2022 Build Tools (C++ workload); this takes a while'
    Invoke-WebRequest 'https://aka.ms/vs/17/release/vs_BuildTools.exe' -OutFile "$tools\vs_BuildTools.exe"
    $install = Start-Process -Wait -PassThru "$tools\vs_BuildTools.exe" -ArgumentList @(
        '--quiet', '--wait', '--norestart', '--nocache',
        '--add', 'Microsoft.VisualStudio.Workload.VCTools', '--includeRecommended')
    if ($install.ExitCode -notin 0, 3010) { throw "Build Tools install failed with $($install.ExitCode)" }
}

$rustup = "$env:USERPROFILE\.cargo\bin\rustup.exe"
if (-not (Test-Path $rustup)) {
    Write-Host 'Installing rustup'
    Invoke-WebRequest 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe' `
        -OutFile "$tools\rustup-init.exe"
    & "$tools\rustup-init.exe" -y --profile minimal --default-toolchain none
    if ($LASTEXITCODE) { throw "rustup-init failed with $LASTEXITCODE" }
}
& $rustup toolchain install 1.99.1 --profile minimal --component rustfmt,clippy
if ($LASTEXITCODE) { throw "Rust 1.99.1 install failed with $LASTEXITCODE" }
Write-Host 'Provisioned: MSVC build tools and Rust 1.99.1'
