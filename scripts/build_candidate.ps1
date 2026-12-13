# Produces distribution-layout candidates for the version's publication workflow.
[CmdletBinding()]
param([string]$InstallerTools, [string]$UpstreamLicenses, [switch]$Offline)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (!$IsWindows) { throw 'Use native Windows x64 and PowerShell 7.' }
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$output = Join-Path $repo 'target/release-candidate'
if (Test-Path -LiteralPath $output) { throw 'Candidate output already exists. Preserve it and use a fresh checkout for a new candidate.' }
function Run-Checked {
    param([string]$Executable, [string[]]$Arguments)
    & $Executable @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Executable failed with exit $LASTEXITCODE" }
}
function Assert-CleanSource {
    $changes = & git status --porcelain=v1 --untracked-files=normal
    if ($LASTEXITCODE -ne 0 -or $changes) { throw 'Candidate source must be committed and clean, including untracked build inputs. Build in a fresh checkout.' }
}
$previousWebIndex = $env:TSUKIMI_RELEASE_WEB_INDEX
Push-Location -LiteralPath $repo
try {
    $commit = & git rev-parse HEAD
    if ($LASTEXITCODE -ne 0 -or $commit -notmatch '^[a-f0-9]{40}$') { throw 'Commit the reviewed source before building a publishable candidate.' }
    Assert-CleanSource
    $version = & node scripts/release.mjs version
    if ($LASTEXITCODE -ne 0) { throw 'Versions do not match.' }
    $channel = & node scripts/release.mjs channel
    if ($LASTEXITCODE -ne 0) { throw 'Could not determine the release channel.' }
    $preview = $channel -eq 'preview'
    if ($preview -and ($env:TSUKIMI_DESKTOP_UPDATE_FEED -or $env:TSUKIMI_DESKTOP_UPDATE_PUBLIC_KEY)) {
        throw 'Tester previews must build without update trust configuration.'
    }
    $null = New-Item -ItemType Directory -Path $output
    $publish = Join-Path $output 'publish'
    $null = New-Item -ItemType Directory -Path $publish
    $tools = if ($InstallerTools) { (Resolve-Path -LiteralPath $InstallerTools).Path } else { Join-Path $output 'installer-tools' }
    if (!$InstallerTools) {
        if ($Offline) { throw 'Offline builds require InstallerTools.' }
        $null = New-Item -ItemType Directory -Path $tools
        $sources = [ordered]@{
            'cli-2.13.0.tgz' = 'https://registry.npmjs.org/@tauri-apps/cli/-/cli-2.13.0.tgz'
            'tauri-apps-cli-win32-x64-msvc-2.13.0.tgz' = 'https://registry.npmjs.org/@tauri-apps/cli-win32-x64-msvc/-/cli-win32-x64-msvc-2.13.0.tgz'
            'nsis-3.13.zip' = 'https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip'
            'nsis_tauri_utils.zip' = 'https://github.com/tauri-apps/nsis-tauri-utils/releases/download/nsis_tauri_utils-v0.6.1/nsis_tauri_utils.zip'
        }
        foreach ($source in $sources.GetEnumerator()) {
            Invoke-WebRequest -Uri $source.Value -OutFile (Join-Path $tools $source.Key) -TimeoutSec 120
        }
    }
    $upstream = if ($UpstreamLicenses) { (Resolve-Path -LiteralPath $UpstreamLicenses).Path } else { Join-Path $output 'upstream-licenses' }
    if (!$UpstreamLicenses) {
        if ($Offline) { throw 'Offline builds require UpstreamLicenses.' }
        $null = New-Item -ItemType Directory -Path $upstream
        $licenseSources = [ordered]@{
            'mpl-2.0.txt' = 'https://raw.githubusercontent.com/spdx/license-list-data/v3.28.0/text/MPL-2.0.txt'
            'wv-com.txt' = 'https://raw.githubusercontent.com/wravery/webview2-rs/edc2caf886175ccaebe86078c9cfe1ae2a187328/LICENSE'
            'wv-macros.txt' = 'https://raw.githubusercontent.com/wravery/webview2-rs/dffa41a8a46d3f5565eefbff2de57d38d399f158/LICENSE'
            'microsoft.web.webview2.1.0.3800.47.nupkg' = 'https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.3800.47/microsoft.web.webview2.1.0.3800.47.nupkg'
        }
        foreach ($source in $licenseSources.GetEnumerator()) {
            Invoke-WebRequest -Uri $source.Value -OutFile (Join-Path $upstream $source.Key) -TimeoutSec 60
        }
    }
    # Both inventory collection and NSIS staging verify TOOL_PINS before using these archives.
    $env:TSUKIMI_RELEASE_WEB_INDEX = Join-Path $output 'frontend-index.json'
    Run-Checked pnpm @('build')
    if (!$Offline) {
        Run-Checked cargo @('fetch', '--locked', '--target', 'x86_64-pc-windows-msvc')
        Run-Checked cargo @('fetch', '--locked', '--target', 'x86_64-pc-windows-msvc', '--manifest-path', 'apps/desktop/Cargo.toml')
    }
    $build = Join-Path $output 'cargo'
    & (Join-Path $PSScriptRoot 'build_windows_release.ps1') -Offline:$Offline -TargetDirectory $build -FrontendIndex $env:TSUKIMI_RELEASE_WEB_INDEX -SystemVcRuntime:$preview
    $images = Join-Path $output 'images'
    $null = New-Item -ItemType Directory -Path $images
    foreach ($name in @('tsukimi-desktop.exe', 'tsukimi-daemon.exe', 'tsukimi-server.exe', 'tsukimi.exe')) {
        # Independent regular files, not Cargo's hard-linked build outputs.
        [IO.File]::Copy((Join-Path $build "x86_64-pc-windows-msvc/release/$name"), (Join-Path $images $name), $false)
    }
    $metadata = & cargo metadata --locked --offline --filter-platform x86_64-pc-windows-msvc --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'Cannot read the selected native dependency source.' }
    $sqlitePackage = ($metadata | ConvertFrom-Json).packages | Where-Object name -eq 'libsqlite3-sys'
    if (@($sqlitePackage).Count -ne 1) { throw 'Expected one SQLite source package.' }
    $sqliteHeader = Join-Path (Split-Path -Parent $sqlitePackage.manifest_path) 'sqlite3/sqlite3.h'
    $sqliteVersion = (Select-String -LiteralPath $sqliteHeader -Pattern '^#define SQLITE_VERSION\s+"([0-9.]+)"').Matches[0].Groups[1].Value
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
    $vsRoot = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if ($LASTEXITCODE -ne 0 -or !$vsRoot) { throw 'Cannot locate the MSVC build tools.' }
    $msvcVersion = (Get-Content -LiteralPath (Join-Path $vsRoot 'VC/Auxiliary/Build/Microsoft.VCToolsVersion.default.txt') -Raw).Trim()
    $license = Join-Path $output 'license'
    $inventoryArgs = @('-B', '-X', 'utf8', 'scripts/windows_release_inventory.py', 'collect', '--images', $images, '--web-index', $env:TSUKIMI_RELEASE_WEB_INDEX, '--tools', $tools, '--output', $license, '--sqlite-version', $sqliteVersion, '--sqlite-header', $sqliteHeader, '--msvc-version', $msvcVersion, '--upstream-licenses', $upstream)
    if ($preview) { $inventoryArgs += '--system-vc-runtime' }
    Run-Checked python $inventoryArgs
    $portable = Join-Path $publish "tsukimi-$version-windows-x64-portable.zip"
    Run-Checked python @('-B', '-X', 'utf8', 'apps/desktop/scripts/package_windows.py', '--desktop', "$images/tsukimi-desktop.exe", '--daemon', "$images/tsukimi-daemon.exe", '--output', $portable, '--notices-dir', $license, '--release')
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $repo 'apps/desktop/target')
    $stage = Join-Path $repo ('apps/desktop/target/release-nsis-' + [Guid]::NewGuid().ToString('N'))
    $nodePath = (Get-Command node.exe -CommandType Application | Select-Object -First 1).Source
    $nsisJson = & python -B -X utf8 apps/desktop/scripts/stage_windows_nsis.py --downloads $tools --desktop "$images/tsukimi-desktop.exe" --daemon "$images/tsukimi-daemon.exe" --output $stage --bundle-with-node $nodePath --notices-dir $license --release
    if ($LASTEXITCODE -ne 0) { throw 'NSIS build failed.' }
    $nsis = $nsisJson | ConvertFrom-Json
    if ($nsis.testOnly) { throw 'Expected distribution layout.' }
    $installer = Join-Path $publish "tsukimi-$version-windows-x64-setup.exe"
    [IO.File]::Copy($nsis.installer.path, $installer, $false)
    $expanded = Join-Path $output 'expanded'
    $null = New-Item -ItemType Directory -Path $expanded
    Run-Checked 7z @('e', $installer, '-sccUTF-8', "-o$expanded", 'tsukimi-desktop.exe', 'tsukimi-daemon.exe', 'NOTICE.txt', 'THIRD-PARTY-LICENSES.txt', 'LICENSE')
    if ((Get-FileHash -LiteralPath (Join-Path $expanded 'LICENSE')).Hash -ne (Get-FileHash -LiteralPath 'LICENSE').Hash) {
        throw 'Installer GPL license does not match the project file.'
    }
    Run-Checked python @('-B', '-X', 'utf8', 'scripts/windows_release_inventory.py', 'finish', '--evidence', $license, '--portable', $portable, '--installer', $installer, '--expanded', $expanded, '--output', "$publish/SBOM.windows-x64.cdx.json")
    foreach ($name in @('NOTICE.txt', 'THIRD-PARTY-LICENSES.txt')) { [IO.File]::Copy((Join-Path $license $name), (Join-Path $publish $name), $false) }
    [IO.File]::Copy((Join-Path $repo 'LICENSE'), (Join-Path $publish 'LICENSE'), $false)
    [IO.File]::Copy((Join-Path $repo 'docs/BUILD.md'), (Join-Path $publish 'BUILDING.md'), $false)
    foreach ($name in @('tsukimi-desktop.exe', 'tsukimi-daemon.exe')) { [IO.File]::Copy((Join-Path $images $name), (Join-Path $publish $name), $false) }
    Run-Checked python @('-B', '-X', 'utf8', 'scripts/package_tools.py', '--images', $images, '--materials', $publish, '--output', "$publish/tsukimi-$version-windows-x64-tools.zip")
    Run-Checked git @('archive', '--format=tar.gz', "--prefix=tsukimi-$version/", "--output=$publish/tsukimi-$version-source.tar.gz", $commit)
    Run-Checked python (@('-B', '-X', 'utf8', 'scripts/release_scan.py', '--root', $repo, '--output', "$output/release-scan.json") + @(Get-ChildItem -LiteralPath $publish -File | Select-Object -ExpandProperty FullName))
    Assert-CleanSource
    Run-Checked node @('scripts/release.mjs', 'collect', $publish, $commit)
    Write-Host "Candidate (not yet accepted): $publish"
} finally {
    $env:TSUKIMI_RELEASE_WEB_INDEX = $previousWebIndex
    Pop-Location
}
