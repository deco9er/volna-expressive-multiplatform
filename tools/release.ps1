# Run from the repository root in PowerShell 7. A normal run builds only.
param([switch]$Publish, [string]$LinuxArchive)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/..").Path
Set-Location $root
if (git status --porcelain) { throw 'Commit your changes before building a release.' }
$old = $env:CARGO_TARGET_DIR
$pc = if ($env:VOLNA_WINDOWS_TARGET) { $env:VOLNA_WINDOWS_TARGET } else { "$root/windows/target" }
$android = if ($env:VOLNA_ANDROID_TARGET) { $env:VOLNA_ANDROID_TARGET } else { "$env:LOCALAPPDATA/VolnaBuild/arm64" }
$out = "$root/release-output"
New-Item -ItemType Directory -Force $out | Out-Null
try {
    $env:CARGO_TARGET_DIR = $pc
    cargo build --locked --manifest-path windows/Cargo.toml --profile fast --bin Volna
    if ($LASTEXITCODE) {throw 'Windows build failed'}
    $env:CARGO_TARGET_DIR = $android
    $stage=Join-Path $android ("apk-" + [guid]::NewGuid().ToString("N"))
    & "$root/android/build.ps1" -Abi arm64-v8a -Fast -OutputDirectory $stage
    if ($LASTEXITCODE) {throw 'Android build failed'}
    $argsRelease = @("$root/tools/release.py","$pc/fast/Volna.exe","$stage/yamusic-rs-arm64-v8a.apk",$out)
    if ($LinuxArchive) { $argsRelease += @('--linux', (Resolve-Path $LinuxArchive).Path) }
    if ($Publish) { $argsRelease += '--publish' }
    python @argsRelease
    if ($LASTEXITCODE) {throw 'Release failed'}
} finally { $env:CARGO_TARGET_DIR = $old }
