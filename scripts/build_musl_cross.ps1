param([Parameter(Mandatory)][string]$Zig, [switch]$Offline, [switch]$UseRustLld)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$compiler = Get-Item -LiteralPath $Zig
if (!$IsWindows -or $compiler.PSIsContainer -or $compiler.Name -ne 'zig.exe' -or ($compiler.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'Select the reviewed local Zig 0.15.2 Windows compiler.'
}
$scratch = Join-Path $repo 'target/musl-cross'
foreach ($path in (Join-Path $repo 'target'), $scratch) {
    $entry = Get-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
    if ($entry -and (!$entry.PSIsContainer -or ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint))) { throw 'Unsafe cross-build root' }
    if (!$entry) { $null = New-Item -Path $path -ItemType Directory }
}
$wrapper = Join-Path $PSScriptRoot 'toolchain/zig_musl.rs'
$cc = Join-Path $scratch 'zig-musl-cc.exe'
$ar = Join-Path $scratch 'zig-musl-ar.exe'
rustc +stable --edition 2024 -C target-feature=+crt-static $wrapper -o $cc
if ($LASTEXITCODE -ne 0) { throw 'Zig command adapter build failed' }
Copy-Item -LiteralPath $cc -Destination $ar
$variables = [ordered]@{
    TSUKIMI_MUSL_ZIG = $compiler.FullName
    ZIG_GLOBAL_CACHE_DIR = Join-Path $repo 'target/musl-cross/zig-global'
    ZIG_LOCAL_CACHE_DIR = Join-Path $repo 'target/musl-cross/zig-local'
    CC_x86_64_unknown_linux_musl = $cc
    AR_x86_64_unknown_linux_musl = $ar
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER = $cc
    CARGO_ENCODED_RUSTFLAGS = @('--cfg', 'curve25519_dalek_backend="serial"') -join [char]31
}
$previous = @{}
foreach ($name in $variables.Keys) { $previous[$name] = [Environment]::GetEnvironmentVariable($name, 'Process') }
Push-Location -LiteralPath $repo
try {
    foreach ($name in $variables.Keys) { [Environment]::SetEnvironmentVariable($name, $variables[$name], 'Process') }
    $observed = & $compiler.FullName version
    if ($LASTEXITCODE -ne 0 -or $observed -ne '0.15.2') { throw 'Unexpected Zig output/version' }
    $subcommand = $UseRustLld ? 'rustc' : 'build'
    $arguments = @($subcommand,'--locked','--release','--target','x86_64-unknown-linux-musl','--target-dir','target/musl-cross/cargo','-p','tsukimi-server','--no-default-features','--features','headless')
    if ($Offline) { $arguments += '--offline' }
    if ($UseRustLld) {
        $sysroot = rustc +stable --print sysroot
        if ($LASTEXITCODE -ne 0) { throw 'Cannot locate the pinned Rust system linker' }
        $lld = Join-Path $sysroot 'lib/rustlib/x86_64-pc-windows-msvc/bin/rust-lld.exe'
        if (!(Test-Path -LiteralPath $lld -PathType Leaf)) { throw 'rust-lld was not found in the pinned toolchain' }
        $arguments += '--','-C',"linker=$lld",'-C','linker-flavor=ld.lld'
    }
    cargo +stable @arguments
    if ($LASTEXITCODE -ne 0) { throw 'x64 musl cross-build failed' }
} finally {
    Pop-Location
    foreach ($name in $variables.Keys) { [Environment]::SetEnvironmentVariable($name, $previous[$name], 'Process') }
}
