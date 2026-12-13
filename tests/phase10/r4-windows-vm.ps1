[CmdletBinding()]
param(
    [ValidateSet('Inventory','Portable','Installer')][string]$Mode = 'Inventory',
    [string]$Portable, [string]$PortableSha256,
    [string]$Installer, [string]$InstallerSha256,
    [string]$UpgradeInstaller, [string]$UpgradeSha256, [version]$UpgradeVersion,
    [version]$BaselineVersion = '0.1.0',
    [string]$LabParent = [IO.Path]::GetTempPath(),
    [switch]$ConfirmDisposableVm
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (!$IsWindows -or [Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne 'X64') { throw 'Windows x64 required' }

function Assert-NormalPath([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force
    if ($item.FullName -notmatch '^[A-Za-z]:\\' -or $item.FullName -match '["\r\n]') { throw 'Expected a normal local path' }
    for ($cursor = $item; $cursor; $cursor = $cursor.PSParentPath ? (Get-Item -LiteralPath (Split-Path -Parent $cursor.FullName) -Force -ErrorAction SilentlyContinue) : $null) {
        if ($cursor.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'A path uses a reparse point' }
        if ($cursor.FullName.Length -le 3) { break }
    }
    $item
}

function Confirm-Artifact([string]$Path, [string]$Expected, [string]$Extension) {
    if ($Expected -notmatch '^[0-9a-fA-F]{64}$') { throw 'Provide an independently recorded SHA-256 digest' }
    $artifact = Assert-NormalPath $Path
    if ($artifact.PSIsContainer -or $artifact.Extension -ne $Extension -or $artifact.Length -gt 150MB) { throw 'Unexpected candidate artifact' }
    if ((Get-FileHash -LiteralPath $artifact.FullName -Algorithm SHA256).Hash -ne $Expected) { throw 'Candidate digest mismatch' }
    $artifact
}

function Send-Owner([string]$Root, [int]$ProcessId, [string]$Method, [string]$Route, $Body) {
    $discoveryPath = Join-Path $Root 'discovery.json'
    $entry = Assert-NormalPath $discoveryPath
    if ($entry.Length -gt 4096) { throw 'Invalid private owner discovery' }
    $record = Get-Content -LiteralPath $entry.FullName -Raw -Encoding utf8 | ConvertFrom-Json -AsHashtable
    $endpoint = [regex]::Match([string]$record.endpoint, '^\\\\\.\\pipe\\(tsukimi-[a-f0-9]{32})$')
    if ($record.serverPid -ne $ProcessId -or !$endpoint.Success -or $record.token -notmatch '^[a-f0-9]{64}$') {
        throw 'Unexpected current-user owner identity'
    }
    $pipeName = $endpoint.Groups[1].Value
    $request = @{method=$Method; path="/api/v1/$Route"}
    if ($Method -ne 'GET') { $request.body = $Body; $request.idempotencyKey = [Guid]::NewGuid().ToString('N') }
    $envelope = @{version=1; token=$record.token; request=$request} | ConvertTo-Json -Depth 12 -Compress
    $payload = [Text.Encoding]::UTF8.GetBytes($envelope)
    $header = [BitConverter]::GetBytes([uint32]$payload.Length)
    [Array]::Reverse($header)
    $pipe = [IO.Pipes.NamedPipeClientStream]::new('.', $pipeName, [IO.Pipes.PipeDirection]::InOut, [IO.Pipes.PipeOptions]::Asynchronous)
    $deadline = [Threading.CancellationTokenSource]::new(6000)
    try {
        $pipe.Connect(3000)
        $pipe.Write($header, 0, $header.Length)
        $pipe.Write($payload, 0, $payload.Length)
        $receive = [byte[]]::new(4)
        $pipe.ReadExactlyAsync($receive, 0, 4, $deadline.Token).GetAwaiter().GetResult()
        [Array]::Reverse($receive)
        $length = [BitConverter]::ToUInt32($receive, 0)
        if (!$length -or $length -gt 1MB) { throw 'Invalid owner frame size' }
        $response = [byte[]]::new($length)
        $pipe.ReadExactlyAsync($response, 0, $length, $deadline.Token).GetAwaiter().GetResult()
        $value = [Text.Encoding]::UTF8.GetString($response) | ConvertFrom-Json -AsHashtable
        if ($value.status -ne 200) { throw "Owner request declined ($($value.status))" }
        $value.body
    } finally {
        $deadline.Dispose()
        $pipe.Dispose()
    }
}

function Test-Owner([string]$ProgramDirectory, [string]$DataRoot, [version]$Version, [bool]$Seed) {
    $image = Assert-NormalPath (Join-Path $ProgramDirectory 'tsukimi-daemon.exe')
    if (Test-Path -LiteralPath (Join-Path $DataRoot 'discovery.json')) { throw 'Test requires an offline, exclusively owned root' }
    $owner = Start-Process -FilePath $image.FullName -WorkingDirectory $ProgramDirectory -WindowStyle Hidden -PassThru
    $opened = $false
    try {
        $limit = [DateTime]::UtcNow.AddSeconds(45)
        $health = $null
        while (!$health) {
            if ($owner.HasExited -or [DateTime]::UtcNow -ge $limit) { throw 'Daemon did not start; inspect local prerequisites' }
            if (Test-Path -LiteralPath (Join-Path $DataRoot 'discovery.json')) {
                try { $health = Send-Owner $DataRoot $owner.Id GET 'health' $null }
                catch [IO.IOException] { }
                catch [TimeoutException] { }
            }
            Start-Sleep -Milliseconds 150
        }
        $opened = $true
        if ($health.status -ne 'ok' -or $health.protocolVersion -ne 1 -or [version]$health.version -ne $Version) { throw 'Unexpected daemon version or protocol' }
        $settings = Send-Owner $DataRoot $owner.Id GET 'settings' $null
        if ($Seed) {
            $settings = Send-Owner $DataRoot $owner.Id PUT 'settings' @{revision=$settings.revision;onboardingComplete=$true;locale='en'}
            foreach ($directory in 'instances','databases','backups') {
                $fixture = Join-Path $DataRoot "$directory/r4-vm-fixture"
                $null = New-Item -ItemType Directory -Path $fixture
                [IO.File]::WriteAllText((Join-Path $fixture 'retained.txt'),'r4-vm-only')
            }
        }
        if (!$settings.onboardingComplete -or $settings.locale -ne 'en') { throw 'Managed SQLite settings did not persist' }
    } finally {
        if ($opened -and !$owner.HasExited) {
            $ack = Send-Owner $DataRoot $owner.Id POST 'owner/shutdown' @{confirmed=$true;onlyIfIdle=$true}
            if (!$ack.stopping -or !$owner.WaitForExit(45000) -or $owner.ExitCode -ne 0) { throw 'Test owner did not stop cleanly' }
            $receipt = Get-Content -LiteralPath (Join-Path $DataRoot 'owner.shutdown.result.json') -Raw | ConvertFrom-Json
            if ($receipt.status -ne 'succeeded' -or $receipt.serverPid -ne $owner.Id) { throw 'Shutdown receipt does not match the owned process' }
        }
        $owner.Dispose()
    }
}

function Run-Nsis([string]$Image, [string]$Arguments) {
    $definition = [Diagnostics.ProcessStartInfo]::new($Image)
    $definition.UseShellExecute = $false
    $definition.CreateNoWindow = $true
    $definition.Arguments = $Arguments
    $process = [Diagnostics.Process]::Start($definition)
    try {
        if (!$process.WaitForExit(180000) -or $process.ExitCode -ne 0) { throw 'NSIS operation failed; retain VM state for inspection' }
    } finally { $process.Dispose() }
}

$portableFile = if ($Portable) { Confirm-Artifact $Portable $PortableSha256 '.zip' }
$installFile = if ($Installer) { Confirm-Artifact $Installer $InstallerSha256 '.exe' }
$upgradeFile = if ($UpgradeInstaller) {
    if (!$UpgradeVersion -or $UpgradeVersion -le $BaselineVersion) { throw 'Provide a genuinely newer upgrade test build' }
    $item = Confirm-Artifact $UpgradeInstaller $UpgradeSha256 '.exe'
    if ($UpgradeSha256 -eq $InstallerSha256) { throw 'Reinstalling the same artifact does not verify upgrade' }
    $item
}
$webviewCandidates = @(
    Get-ChildItem -Path "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe" -File -ErrorAction SilentlyContinue
    Get-ChildItem -Path "$env:LOCALAPPDATA\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe" -File -ErrorAction SilentlyContinue
)
[ordered]@{ mode=$Mode; windowsVersion=[Environment]::OSVersion.Version.ToString();
    webView2FileVersions=@($webviewCandidates | ForEach-Object { $_.VersionInfo.FileVersion });
    vcRuntime140Present=(Test-Path -LiteralPath (Join-Path $env:SystemRoot 'System32/vcruntime140.dll'));
    preexistingNode=[bool](Get-Command node.exe -ErrorAction SilentlyContinue);
    preexistingGit=[bool](Get-Command git.exe -ErrorAction SilentlyContinue) } | ConvertTo-Json -Compress
if ($Mode -eq 'Inventory') { return }
if (!$ConfirmDisposableVm) { throw 'Mutating acceptance runs require explicit disposable VM authorization' }
$principal = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use a non-elevated Windows test account' }
$lab = (Assert-NormalPath $LabParent).FullName
$trial = (New-Item -ItemType Directory -Path (Join-Path $lab ('Tsukimi R4 中文 ' + [Guid]::NewGuid().ToString('N')))).FullName
if ($Mode -eq 'Portable') {
    if (!$portableFile) { throw 'Provide the reviewed portable candidate and digest' }
    $archive = [IO.Compression.ZipFile]::OpenRead($portableFile.FullName)
    try {
        $expected = @('tsukimi-desktop.exe','tsukimi-daemon.exe','tsukimi.portable','README.txt','NOTICE.txt','THIRD-PARTY-LICENSES.txt','manifest.json')
        if ($archive.Entries.Count -ne $expected.Count -or ($archive.Entries | Measure-Object Length -Sum).Sum -gt 150MB) { throw 'Unexpected portable entries' }
        foreach ($name in $expected) {
            $members = @($archive.Entries | Where-Object { $_.FullName -ceq $name })
            if ($members.Count -ne 1) { throw "Absent or ambiguous ZIP member: $name" }
            [IO.Compression.ZipFileExtensions]::ExtractToFile($members[0], (Join-Path $trial $name), $false)
        }
    } finally { $archive.Dispose() }
    $manifest = Get-Content -LiteralPath (Join-Path $trial 'manifest.json') -Raw | ConvertFrom-Json -AsHashtable
    if (!$manifest.testOnly -or [version]$manifest.version -ne $BaselineVersion) { throw 'Unexpected portable manifest' }
    foreach ($name in ($expected | Where-Object { $_ -ne 'manifest.json' })) {
        $member = Get-Item -LiteralPath (Join-Path $trial $name)
        if ($member.Length -ne $manifest.files[$name].bytes -or (Get-FileHash -LiteralPath $member.FullName).Hash -ne $manifest.files[$name].sha256) { throw 'Portable member differs' }
    }
    Test-Owner $trial (Join-Path $trial 'data') $BaselineVersion $true
    Test-Owner $trial (Join-Path $trial 'data') $BaselineVersion $false
    [ordered]@{ portableDaemon='passed'; gui='manual-required'; testDirectory=$trial } | ConvertTo-Json -Compress
    return
}

if (!$installFile) { throw 'Provide the reviewed NSIS candidate and digest' }
$data = Join-Path $env:LOCALAPPDATA 'TsukimiData'
if ((Test-Path -LiteralPath $data) -or (Test-Path -LiteralPath (Join-Path $env:LOCALAPPDATA 'Tsukimi'))) {
    throw 'Existing Tsukimi installation or data forbids an installer acceptance run'
}
foreach ($registry in @('HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall','HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall','HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall')) {
    if (Get-ChildItem -LiteralPath $registry -ErrorAction SilentlyContinue | Where-Object { (Get-ItemProperty -LiteralPath $_.PSPath -Name DisplayName -ErrorAction SilentlyContinue | Select-Object -ExpandProperty DisplayName -ErrorAction SilentlyContinue) -like 'Tsukimi*' }) {
        throw 'An existing Tsukimi installation forbids this trial'
    }
}
$directory = Join-Path $trial '安装 目录'
Run-Nsis $installFile.FullName "/S /D=$directory"
foreach ($name in 'tsukimi-desktop.exe','tsukimi-daemon.exe','NOTICE.txt','THIRD-PARTY-LICENSES.txt') { $null = Assert-NormalPath (Join-Path $directory $name) }
Test-Owner $directory $data $BaselineVersion $true
$effective = $BaselineVersion
if ($upgradeFile) {
    Run-Nsis $upgradeFile.FullName "/S /D=$directory"
    Test-Owner $directory $data $UpgradeVersion $false
    $effective = $UpgradeVersion
}
$uninstaller = Assert-NormalPath (Join-Path $directory 'uninstall.exe')
Run-Nsis $uninstaller.FullName '/S'
if (Test-Path -LiteralPath (Join-Path $directory 'tsukimi-desktop.exe')) { throw 'Application files survived uninstall' }
foreach ($name in 'instances','databases','backups') {
    if ((Get-Content -LiteralPath (Join-Path $data "$name/r4-vm-fixture/retained.txt") -Raw) -ne 'r4-vm-only') { throw 'Uninstall changed the retained marker' }
}
$reinstall = if ($upgradeFile) { $upgradeFile } else { $installFile }
Run-Nsis $reinstall.FullName "/S /D=$directory"
Test-Owner $directory $data $effective $false
[ordered]@{ installerLifecycle='passed'; upgrade=$(if ($upgradeFile) {'passed'} else {'not-run'});
    sqliteSettingsRetained=$true; fixtureMarkersRetained=$true; gui='manual-required'; testDirectory=$trial } | ConvertTo-Json -Compress
