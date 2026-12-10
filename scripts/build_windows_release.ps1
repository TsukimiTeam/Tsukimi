param([switch]$Offline, [string]$TargetDirectory, [string]$FrontendIndex, [switch]$SystemVcRuntime)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$builderProfile = [Environment]::GetFolderPath('UserProfile')
if (!$IsWindows -or !$builderProfile -or $env:RUSTFLAGS -or $env:CARGO_ENCODED_RUSTFLAGS -or $env:CFLAGS_x86_64_pc_windows_msvc -or $env:STATIC_VCRUNTIME -or $env:TAURI_CONFIG) {
    throw 'Use Windows PowerShell 7 with a user profile and no ambient compiler overrides.'
}

$toolchain = Select-String -LiteralPath (Join-Path $repo 'rust-toolchain.toml') -Pattern '^channel\s*=\s*"([0-9.]+)"$'
$pinnedRust = $toolchain.Matches[0].Groups[1].Value
$observedRust = (& rustc --version)
if ($LASTEXITCODE -ne 0 -or $observedRust -notmatch ('^rustc ' + [regex]::Escape($pinnedRust) + ' \(')) {
    throw 'Use the pinned stable Rust version. Nightly is not a release input.'
}
if ($env:TSUKIMI_R3_TEST_FEED -or $env:TSUKIMI_R3_TEST_PUBLIC_KEY) {
    throw 'Desktop trial-channel environment must not be present in a release build.'
}

$runtimeFeature = if ($SystemVcRuntime) { '-crt-static' } else { '+crt-static' }
$rustFlags = @('-C', 'link-arg=/PDBALTPATH:%_PDB%', '-C', "target-feature=$runtimeFeature", '--cfg', 'curve25519_dalek_backend="serial"')
$nativeFlags = @()
foreach ($pair in @(@($repo, '/src/tsukimi'), @($builderProfile, '/build-user'))) {
    foreach ($source in @($pair[0], $pair[0].Replace('\', '/')) | Select-Object -Unique) {
        $rustFlags += '--remap-path-prefix', "$source=$($pair[1])"
    }
    $nativeFlags += '"/pathmap:' + $pair[0] + '=' + $pair[1] + '"'
}

$cargoFlags = @('--locked', '--release', '--target', 'x86_64-pc-windows-msvc')
if ($Offline) { $cargoFlags += '--offline' }
if ($TargetDirectory) {
    $destination = [IO.Path]::GetFullPath($TargetDirectory, $repo)
    $targetRoot = Join-Path $repo 'target'
    if (!$destination.StartsWith($targetRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Use a build directory below the workspace target directory.'
    }
    for ($current = $destination; $current.Length -ge $targetRoot.Length; $current = Split-Path -Parent $current) {
        $directory = Get-Item -LiteralPath $current -Force -ErrorAction SilentlyContinue
        if ($directory -and (!$directory.PSIsContainer -or ($directory.Attributes -band [IO.FileAttributes]::ReparsePoint))) { throw 'Build directory must use normal local directories.' }
    }
    $cargoFlags += '--target-dir', $destination
}
Push-Location -LiteralPath $repo
try {
    $env:CARGO_ENCODED_RUSTFLAGS = $rustFlags -join [char]31
    $env:CFLAGS_x86_64_pc_windows_msvc = $nativeFlags -join ' '
    if ($SystemVcRuntime) { $env:TAURI_CONFIG = '{"build":{"windows":{"staticVCRuntime":false}}}' }
    if ($FrontendIndex) {
        python -B -X utf8 scripts/windows_release_inventory.py verify-frontend --web-index $FrontendIndex
        if ($LASTEXITCODE -ne 0) { throw 'The frontend output does not match the current release build receipt.' }
    }
    cargo build @cargoFlags -p tsukimi-daemon -p tsukimi-server -p tsukimi-cli
    if ($LASTEXITCODE -ne 0) { throw 'Windows owner build failed.' }
    cargo build @cargoFlags --manifest-path apps/desktop/Cargo.toml
    if ($LASTEXITCODE -ne 0) { throw 'Windows Desktop build failed.' }
} finally {
    Pop-Location
    $env:CARGO_ENCODED_RUSTFLAGS = $null
    $env:CFLAGS_x86_64_pc_windows_msvc = $null
    if ($SystemVcRuntime) { $env:TAURI_CONFIG = $null }
}
