# Windows PowerShell 5.1 compatible. Never log IPC tokens or request bodies.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Assert-NormalPath([string]$Path, [switch]$MayNotExist) {
    $full = [IO.Path]::GetFullPath($Path)
    if ($full -notmatch '^[A-Za-z]:\\' -or $full -match '["\r\n]') { throw 'UNSAFE_PATH' }
    $cursor = $full
    while ($cursor) {
        if (Test-Path -LiteralPath $cursor) {
            $entry = Get-Item -LiteralPath $cursor -Force
            if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'REPARSE_PATH' }
        }
        if ($cursor.Length -le 3) { break }
        $cursor = Split-Path -Parent $cursor
    }
    if (!$MayNotExist -and !(Test-Path -LiteralPath $full)) { throw 'PATH_MISSING' }
    return $full
}

function Write-Json([string]$Path, $Value) {
    $path = Assert-NormalPath $Path -MayNotExist
    if (Test-Path -LiteralPath $path) { throw 'EVIDENCE_ALREADY_EXISTS' }
    [IO.File]::WriteAllText($path, ($Value | ConvertTo-Json -Depth 16), [Text.UTF8Encoding]::new($false))
}

function Add-Result([string]$Id, [string]$Status, [string]$Expected, $Actual) {
    $script:Results.Add([ordered]@{id=$Id;status=$Status;time=[DateTime]::UtcNow.ToString('o');expected=$Expected;actual=$Actual})
    Write-Host "$Id $Status"
}

function Read-PipeBytes($Pipe, [int]$Length) {
    $bytes = New-Object byte[] $Length
    $offset = 0
    $limit = [DateTime]::UtcNow.AddSeconds(12)
    while ($offset -lt $Length) {
        $pending = $Pipe.BeginRead($bytes, $offset, $Length-$offset, $null, $null)
        try {
            $remaining = [Math]::Max(1, [int]($limit-[DateTime]::UtcNow).TotalMilliseconds)
            if (!$pending.AsyncWaitHandle.WaitOne($remaining)) { throw 'IPC_READ_TIMEOUT' }
            $read = $Pipe.EndRead($pending)
            if ($read -le 0) { throw 'IPC_CLOSED' }
            $offset += $read
        } finally { $pending.AsyncWaitHandle.Close() }
    }
    return ,$bytes
}

function Send-Owner([string]$Root, [int]$ProcessId, [string]$Method, [string]$Route, $Body) {
    $path = Assert-NormalPath (Join-Path $Root 'discovery.json')
    if ((Get-Item -LiteralPath $path).Length -gt 4096) { throw 'IPC_DISCOVERY_SIZE' }
    $record = Get-Content -LiteralPath $path -Raw -Encoding UTF8 | ConvertFrom-Json
    $endpoint = [regex]::Match([string]$record.endpoint, '^\\\\\.\\pipe\\(tsukimi-[a-f0-9]{32})$')
    if ($record.serverPid -ne $ProcessId -or !$endpoint.Success -or $record.token -notmatch '^[a-f0-9]{64}$') { throw 'IPC_IDENTITY' }
    $request = @{method=$Method;path="/api/v1/$Route"}
    if ($Method -ne 'GET') { $request.body=$Body; $request.idempotencyKey=[Guid]::NewGuid().ToString('N') }
    $payload = [Text.Encoding]::UTF8.GetBytes((@{version=1;token=$record.token;request=$request} | ConvertTo-Json -Depth 14 -Compress))
    $header = [BitConverter]::GetBytes([uint32]$payload.Length)
    [Array]::Reverse($header)
    $pipe = [IO.Pipes.NamedPipeClientStream]::new('.', $endpoint.Groups[1].Value, [IO.Pipes.PipeDirection]::InOut, [IO.Pipes.PipeOptions]::Asynchronous)
    try {
        $pipe.Connect(4000)
        $pipe.Write($header,0,4); $pipe.Write($payload,0,$payload.Length)
        $header = Read-PipeBytes $pipe 4
        [Array]::Reverse($header)
        $length = [BitConverter]::ToUInt32($header,0)
        if ($length -lt 1 -or $length -gt 1MB) { throw 'IPC_FRAME_SIZE' }
        $bytes = Read-PipeBytes $pipe $length
        $response = [Text.Encoding]::UTF8.GetString($bytes) | ConvertFrom-Json
        if ($response.status -ne 200) { throw "IPC_STATUS_$($response.status)" }
        return $response.body
    } finally { $pipe.Dispose() }
}

function Test-Owner([string]$ProgramDirectory, [string]$DataRoot, [string]$Version, [bool]$Seed, [switch]$Server, [switch]$UseDefaultRoot) {
    $leaf = 'tsukimi-daemon.exe'
    if ($Server) { $leaf = 'tsukimi-server.exe' }
    $image = Assert-NormalPath (Join-Path $ProgramDirectory $leaf)
    if (Test-Path -LiteralPath (Join-Path $DataRoot 'discovery.json')) { throw 'EXISTING_OWNER' }
    $arguments = @()
    if (!$UseDefaultRoot) { $arguments += @('--data-dir', ('"'+$DataRoot+'"')) }
    if ($Server) { $arguments += @('--host','127.0.0.1','--port','0') }
    $launch = @{FilePath=$image;WorkingDirectory=$ProgramDirectory;WindowStyle='Hidden';PassThru=$true}
    if ($arguments.Count) { $launch.ArgumentList=$arguments }
    $owner = Start-Process @launch
    $opened = $false
    $observation = $null
    try {
        $limit = [DateTime]::UtcNow.AddSeconds(60)
        $health = $null
        while (!$health) {
            $owner.Refresh()
            if ($owner.HasExited) { throw "OWNER_EXIT_$($owner.ExitCode)" }
            if ([DateTime]::UtcNow -gt $limit) { throw 'OWNER_START_TIMEOUT' }
            if (Test-Path -LiteralPath (Join-Path $DataRoot 'discovery.json')) {
                try { $health = Send-Owner $DataRoot $owner.Id GET 'health' $null }
                catch [IO.IOException] { }
                catch [TimeoutException] { }
            }
            if (!$health) { Start-Sleep -Milliseconds 200 }
        }
        $opened = $true
        if ($health.status -ne 'ok' -or $health.protocolVersion -ne 1 -or $health.version -ne $Version) { throw 'OWNER_HEALTH_VERSION' }
        $settings = Send-Owner $DataRoot $owner.Id GET 'settings' $null
        if ($Seed) {
            $settings = Send-Owner $DataRoot $owner.Id PUT 'settings' @{revision=$settings.revision;locale='en';onboardingComplete=$true}
        }
        if (!$settings.onboardingComplete -or $settings.locale -ne 'en') { throw 'SETTINGS_NOT_RETAINED' }
        $observation = @{pid=$owner.Id;image=$image;version=$health.version;protocol=$health.protocolVersion;settingsRetained=$true}
    } finally {
        if ($opened -and !$owner.HasExited) {
            $ack = Send-Owner $DataRoot $owner.Id POST 'owner/shutdown' @{confirmed=$true;onlyIfIdle=$true}
            if (!$ack.stopping -or !$owner.WaitForExit(45000) -or $owner.ExitCode -ne 0) { throw 'OWNER_SHUTDOWN_FAILED' }
            $receipt = Get-Content -LiteralPath (Join-Path $DataRoot 'owner.shutdown.result.json') -Raw -Encoding UTF8 | ConvertFrom-Json
            if ($receipt.status -ne 'succeeded' -or $receipt.serverPid -ne $owner.Id) { throw 'OWNER_SHUTDOWN_RECEIPT' }
        }
        # On ambiguous startup leave the exact process for inspection, never kill by name.
        $owner.Dispose()
    }
    return $observation
}

function Expand-Portable([string]$Archive, [string]$Destination) {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead((Assert-NormalPath $Archive))
    try {
        $names = @('tsukimi-desktop.exe','tsukimi-daemon.exe','tsukimi.portable','README.txt','NOTICE.txt','THIRD-PARTY-LICENSES.txt','manifest.json')
        if ($zip.Entries.Count -ne $names.Count -or ($zip.Entries | Measure-Object Length -Sum).Sum -gt 150MB) { throw 'PORTABLE_MEMBER_BUDGET' }
        foreach ($name in $names) {
            $entries = @($zip.Entries | Where-Object { $_.FullName -ceq $name })
            if ($entries.Count -ne 1) { throw 'PORTABLE_MEMBER_NAMES' }
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entries[0], (Join-Path $Destination $name), $false)
        }
    } finally { $zip.Dispose() }
    $manifest = Get-Content -LiteralPath (Join-Path $Destination 'manifest.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    if (!$manifest.testOnly -or $manifest.platform -ne 'windows-x64') { throw 'PORTABLE_MANIFEST' }
    foreach ($name in ($names | Where-Object { $_ -ne 'manifest.json' })) {
        $file = Get-Item -LiteralPath (Join-Path $Destination $name)
        if ($file.Length -ne $manifest.files.$name.bytes -or (Get-FileHash -LiteralPath $file.FullName).Hash -ne $manifest.files.$name.sha256) { throw 'PORTABLE_MEMBER_HASH' }
    }
    return $manifest
}
