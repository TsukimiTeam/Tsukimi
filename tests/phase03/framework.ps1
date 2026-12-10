param(
    [Parameter(Mandatory = $true)][string]$GitExecutable,
    [Parameter(Mandatory = $true)][string]$NodeExecutable,
    [Parameter(Mandatory = $true)][string]$PnpmEntry,
    [switch]$CandidateLockTrial
)

$ErrorActionPreference = 'Stop'
$workspace = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../..'))
Set-Location -LiteralPath $workspace
$env:TSUKIMI_FRAMEWORK_GIT = [System.IO.Path]::GetFullPath($GitExecutable)
$env:TSUKIMI_FRAMEWORK_NODE = [System.IO.Path]::GetFullPath($NodeExecutable)
$env:TSUKIMI_FRAMEWORK_PNPM = [System.IO.Path]::GetFullPath($PnpmEntry)

cargo +stable test --locked --offline -p tsukimi-framework --test project_files
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
cargo +stable test --locked --offline -p tsukimi-framework --test native reads_real_git_without_running_filter_or_includes -- --ignored --nocapture
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
cargo +stable test --locked --offline -p tsukimi-framework --test native source_checkout -- --ignored --nocapture
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
if ($CandidateLockTrial) {
    cargo +stable test --locked --offline -p tsukimi-framework --test native candidate_lock_trial -- --ignored --nocapture
    exit $LASTEXITCODE
}
