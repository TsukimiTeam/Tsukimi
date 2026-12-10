# Reproducible internal candidate preparation. Does not sign, install, publish or run a VM.
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$InstallerTools,
    [Parameter(Mandatory=$true)][string]$SqliteVersion,
    [Parameter(Mandatory=$true)][string]$MsvcVersion,
    [switch]$Offline,
    [string]$NodeExecutable,
    [string]$ExistingBuild,
    [string]$FrontendIndex
)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$repo=(Resolve-Path (Join-Path $PSScriptRoot '../../..')).Path
$output=Join-Path $repo ('target/r5/build-'+[Guid]::NewGuid().ToString('N'))
$null=New-Item -ItemType Directory -Path $output
$tools=(Resolve-Path -LiteralPath $InstallerTools).Path
if ([bool]$ExistingBuild -ne [bool]$FrontendIndex) { throw 'ExistingBuild requires the matching FrontendIndex' }
foreach($version in @($SqliteVersion,$MsvcVersion)) {
    if($version -notmatch '^\d+(\.\d+){2,3}$') { throw 'Supply observed native component versions' }
}
$previousWebIndex=$env:TSUKIMI_RELEASE_WEB_INDEX
$previousToolchain=$env:RUSTUP_TOOLCHAIN
Push-Location $repo
try {
    if (!$ExistingBuild) {
    $dist=Join-Path $repo 'apps/frontend/dist'
    if (Test-Path -LiteralPath $dist) {
        if ((Get-Item -LiteralPath $dist).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Unexpected dist reparse point' }
        $preserved=Join-Path $output 'previous-dist'
        if (!$dist.StartsWith($repo+'\') -or !$preserved.StartsWith($repo+'\target\')) { throw 'Unexpected build path' }
        Move-Item -LiteralPath $dist -Destination $preserved
    }
    $env:TSUKIMI_RELEASE_WEB_INDEX=Join-Path $output 'frontend-index.json'
    pnpm build *> (Join-Path $output 'frontend-build.log')
    if ($LASTEXITCODE -ne 0) { throw 'Frontend build failed; inspect the saved log' }
    $build=Join-Path $output 'cargo'
    & (Join-Path $repo 'scripts/build_windows_release.ps1') -Offline:$Offline -TargetDirectory $build -FrontendIndex $env:TSUKIMI_RELEASE_WEB_INDEX *> (Join-Path $output 'rust-build.log')
    $builtImages=Join-Path $build 'x86_64-pc-windows-msvc/release'
    $webIndex=$env:TSUKIMI_RELEASE_WEB_INDEX
    } else {
        $builtImages=(Resolve-Path -LiteralPath $ExistingBuild).Path
        $webIndex=(Resolve-Path -LiteralPath $FrontendIndex).Path
        python -B -X utf8 scripts/windows_release_inventory.py verify-frontend --web-index $webIndex *> (Join-Path $output 'frontend-verification.log')
        if($LASTEXITCODE -ne 0) { throw 'Existing frontend receipt differs from current dist' }
    }
    # Cargo may hard-link its outputs; create independent inputs without weakening package guards.
    $images=Join-Path $output 'images'
    $null=New-Item -ItemType Directory -Path $images
    foreach($name in @('tsukimi-desktop.exe','tsukimi-daemon.exe','tsukimi-server.exe','tsukimi.exe')) {
        $source=Join-Path $builtImages $name
        $copy=Join-Path $images $name
        [IO.File]::Copy($source,$copy,$false)
        if((Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $copy).Hash) { throw 'Copied candidate differs' }
    }
    # Verify pinned tooling even when it was downloaded in an earlier run.
    $staging=Join-Path $repo ('apps/desktop/target/r5-nsis-'+[Guid]::NewGuid().ToString('N'))
    $node=if($NodeExecutable) { (Resolve-Path -LiteralPath $NodeExecutable).Path } else { (Get-Command node.exe -CommandType Application | Select-Object -First 1).Source }
    $metadata=Join-Path $output 'license'
    python -B -X utf8 scripts/windows_release_inventory.py collect --images $images --web-index $webIndex --tools $tools --output $metadata --sqlite-version $SqliteVersion --msvc-version $MsvcVersion *> (Join-Path $output 'inventory-collect.log')
    if($LASTEXITCODE -ne 0) { throw 'Inventory collection failed' }
    $version=(Get-Content -LiteralPath (Join-Path $metadata 'components.json') -Raw | ConvertFrom-Json).version
    $portable=Join-Path $output "tsukimi-$version-windows-x64-portable-test.zip"
    python -B -X utf8 apps/desktop/scripts/package_windows.py --desktop "$images/tsukimi-desktop.exe" --daemon "$images/tsukimi-daemon.exe" --output $portable --notices-dir $metadata > (Join-Path $output 'portable.json')
    if($LASTEXITCODE -ne 0) { throw 'Portable packaging failed' }
    $env:RUSTUP_TOOLCHAIN='stable'
    python -B -X utf8 apps/desktop/scripts/stage_windows_nsis.py --downloads $tools --desktop "$images/tsukimi-desktop.exe" --daemon "$images/tsukimi-daemon.exe" --output $staging --bundle-with-node $node --notices-dir $metadata 1> (Join-Path $output 'nsis.json') 2> (Join-Path $output 'nsis-build.log')
    if($LASTEXITCODE -ne 0) { throw 'NSIS packaging failed' }
    $nsis=Get-Content -LiteralPath (Join-Path $output 'nsis.json') -Raw | ConvertFrom-Json
    $installer=Join-Path $output "tsukimi-$version-windows-x64-setup-test.exe"
    [IO.File]::Copy($nsis.installer.path,$installer,$false)
    $expanded=Join-Path $output 'nsis-expanded'
    $null=New-Item -ItemType Directory -Path $expanded
    $sevenZip=(Get-Command 7z.exe -CommandType Application | Select-Object -First 1).Source
    & $sevenZip e $installer '-sccUTF-8' "-o$expanded" tsukimi-desktop.exe tsukimi-daemon.exe NOTICE.txt THIRD-PARTY-LICENSES.txt *> (Join-Path $output 'nsis-extract.log')
    if($LASTEXITCODE -ne 0) { throw 'NSIS payload extraction failed' }
    $sbom=Join-Path $output 'SBOM.windows-x64.cdx.json'
    python -B -X utf8 scripts/windows_release_inventory.py finish --evidence $metadata --portable $portable --installer $installer --expanded $expanded --output $sbom *> (Join-Path $output 'inventory-finish.log')
    if($LASTEXITCODE -ne 0) { throw 'Archive/SBOM verification failed' }
    $peFiles=@(Get-ChildItem -LiteralPath $images -Filter '*.exe' | Select-Object -ExpandProperty FullName)
    $extracted=@(Get-ChildItem -LiteralPath $expanded -File | Select-Object -ExpandProperty FullName)
    python -B -X utf8 scripts/release_scan.py --root $repo --output (Join-Path $output 'release-scan.json') @peFiles @extracted $portable $installer $sbom
    if($LASTEXITCODE -ne 0) { throw 'Release payload scan requires review' }
    $artifacts=@($portable,$installer,$sbom)+$peFiles | ForEach-Object {
        @{path=$_;bytes=(Get-Item -LiteralPath $_).Length;sha256=(Get-FileHash -LiteralPath $_).Hash.ToLowerInvariant()}
    }
    @{format='tsukimi.r5.build.v1';createdAt=[DateTime]::UtcNow.ToString('o');images=$images;webIndex=$webIndex;tools=$tools;licenseOutput=$metadata;nsisStage=$staging;artifacts=@($artifacts);status='INTERNAL_UNSIGNED_CANDIDATE';cleanGuestTested=$false;releaseReady=$false} |
        ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $output 'build.json') -Encoding utf8
    Write-Host "Internal unsigned candidate: $output"
} finally {
    $env:TSUKIMI_RELEASE_WEB_INDEX=$previousWebIndex
    $env:RUSTUP_TOOLCHAIN=$previousToolchain
    Pop-Location
}
