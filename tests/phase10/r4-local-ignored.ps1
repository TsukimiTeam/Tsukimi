param(
    [Parameter(Mandatory)][string]$RustTestLog,
    [Parameter(Mandatory)][string]$ArchiveCache,
    [Parameter(Mandatory)][string]$RuntimeTools,
    [Parameter(Mandatory)][string]$Git,
    [Parameter(Mandatory)][string]$Browser,
    [Parameter(Mandatory)][string]$NpmArchive,
    [Parameter(Mandatory)][string]$ServerFixture,
    [Parameter(Mandatory)][string]$Output,
    [switch]$ArchiveOnly
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).Path
$work = (Resolve-Path -LiteralPath $Output).Path
$boundary = (Join-Path $repo 'target') + [IO.Path]::DirectorySeparatorChar
if (!$work.StartsWith($boundary,[StringComparison]::OrdinalIgnoreCase)) { throw 'Use an isolated evidence directory below target' }
$tools = Get-Content -LiteralPath $RuntimeTools -Raw | ConvertFrom-Json
$temp = (New-Item -ItemType Directory -Path (Join-Path $work ('r4-temp-' + [Guid]::NewGuid().ToString('N')))).FullName
$cache = (Resolve-Path -LiteralPath $ArchiveCache).Path
$namedCache = (New-Item -ItemType Directory -Path (Join-Path $temp 'reviewed-archives')).FullName
$catalog = Get-Content -LiteralPath (Join-Path $repo 'manifests/runtimes/reviewed-manifests.json') -Raw | ConvertFrom-Json
foreach ($entry in $catalog.manifests) {
    $filename = ([uri]$entry.source).Segments[-1]
    if ($filename -notmatch '^[A-Za-z0-9_.-]+$' -or $entry.integrity.sha256 -notmatch '^[a-f0-9]{64}$') { throw 'Invalid archive coordinate' }
    $source = Join-Path $cache ($entry.integrity.sha256 + '.archive')
    if ((Get-FileHash -LiteralPath $source).Hash -ne $entry.integrity.sha256) { throw 'Reviewed archive digest mismatch' }
    $target = Join-Path $namedCache $filename
    if (Test-Path -LiteralPath $target) { throw 'Duplicate archive alias' }
    Copy-Item -LiteralPath $source -Destination $target
}
$reviewed = @{
    TSUKIMI_RUNTIME_ARCHIVES = $namedCache
    TSUKIMI_RUNTIME_BROWSER = (Resolve-Path -LiteralPath $Browser).Path
    TSUKIMI_RUNTIME_NODE = (Resolve-Path -LiteralPath $tools.node).Path
    TSUKIMI_FRAMEWORK_GIT = (Resolve-Path -LiteralPath $Git).Path
    TSUKIMI_PHASE05_NODE = (Resolve-Path -LiteralPath $tools.node).Path
    TSUKIMI_PHASE05_NODE_VERSION = '24.14.1'
    TSUKIMI_PHASE05_PNPM = (Resolve-Path -LiteralPath $tools.pnpm).Path
    TSUKIMI_PHASE05_NPM_TARBALL = (Resolve-Path -LiteralPath $NpmArchive).Path
    TSUKIMI_MANAGER_TEST_CANDIDATE = (Resolve-Path -LiteralPath $ServerFixture).Path
    TSUKIMI_FRAMEWORK_TRIAL_ROOT = (New-Item -ItemType Directory -Path (Join-Path $temp ('t3f-' + [Guid]::NewGuid().ToString('N').Substring(0,8)))).FullName
    TEMP = $temp
    TMP = $temp
}
$previous = @{}
foreach ($name in $reviewed.Keys) { $previous[$name] = [Environment]::GetEnvironmentVariable($name,'Process') }
$suite = [ordered]@{
    'native_tests::real_external_windows_browser_headless_health' = 'tsukimi_runtime'
    'native_tests::real_managed_windows_browser_install_and_recheck' = 'tsukimi_runtime'
    'native_tests::real_windows_archives_install_health_offline_and_rollback' = 'tsukimi_runtime'
    'instance_database::redis_admin::tests::real_windows_redis_admin_scan_types_ttl_and_rdb_restart' = 'tsukimi_core'
    'real_external_node_registration_permissions_and_non_destructive_removal' = 'runtime_native'
    'reads_real_git_without_running_filter_or_includes' = 'native'
    'dependencies::tests::real_windows_frozen_workspace_and_plugin' = 'tsukimi_framework'
    'native_runtime::prepare_reviewed_trial_runtimes' = 'tsukimi_framework'
    'applies_signed_server_and_preserves_active_on_failed_probe' = 'manager_update'
}
if ($ArchiveOnly) {
    foreach ($name in @($suite.Keys)) {
        if ($name -notmatch 'real_managed_windows_browser|real_windows_archives|real_windows_redis_admin|prepare_reviewed_trial') { $suite.Remove($name) }
    }
}
$binaries = [regex]::Matches((Get-Content -LiteralPath $RustTestLog -Raw), 'Running [^\r\n]+\(([^\r\n]+\.exe)\)') | ForEach-Object { $_.Groups[1].Value }
Push-Location -LiteralPath $repo
try {
    foreach ($name in $reviewed.Keys) { [Environment]::SetEnvironmentVariable($name, $reviewed[$name], 'Process') }
    $results = foreach ($name in $suite.Keys) {
        $stem = $suite[$name]
        $paths = @($binaries | Where-Object { [IO.Path]::GetFileName($_) -match ('^' + $stem + '-[a-f0-9]+\.exe$') })
        if ($stem -eq 'native') { $paths = @($paths | Where-Object { $_ -match '[\\/]tsukimi-framework[\\/]' }) }
        if ($paths.Count -ne 1) { throw "Expected one recorded test binary: $stem" }
        $binary = (Resolve-Path -LiteralPath $paths[0]).Path
        if (!$binary.StartsWith($boundary,[StringComparison]::OrdinalIgnoreCase)) { throw 'Test executable outside the workspace target' }
        $leaf = $name.Split(':')[-1]
        $log = Join-Path $work ($leaf+'.log')
        & $binary $name --ignored --exact --nocapture *> $log
        $exit = $LASTEXITCODE
        $passed = $exit -eq 0 -and [bool](Select-String -LiteralPath $log -Pattern '^test result: ok\. 1 passed; 0 failed' -Quiet)
        $result = [ordered]@{ name=$name; executed=$true; exit=$exit; passed=$passed; logfile=(Split-Path -Leaf $log) }
        Write-Host ($result | ConvertTo-Json -Compress)
        $result
    }
    $results | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8 -LiteralPath (Join-Path $work 'ignored-results.json')
    if (@($results | Where-Object { !$_.passed }).Count) { exit 1 }
} finally {
    Pop-Location
    foreach ($name in $reviewed.Keys) { [Environment]::SetEnvironmentVariable($name, $previous[$name], 'Process') }
}
