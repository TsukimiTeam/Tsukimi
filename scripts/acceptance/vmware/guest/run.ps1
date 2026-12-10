[CmdletBinding()]
param(
    [ValidateSet('Baseline','Portable','Server','Installer')][string]$Suite='Baseline',
    [string]$LabParent="$env:USERPROFILE\Tsukimi-Test",
    [switch]$ConfirmDisposableVm,
    [switch]$CaptureScreen
)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
# Validate target hardware and all bundle bytes BEFORE dot-sourcing helper code.
$inputFile=Join-Path $PSScriptRoot 'input.json'
$inputManifest=Get-Content -LiteralPath $inputFile -Raw -Encoding UTF8 | ConvertFrom-Json
if ($inputManifest.format -ne 'tsukimi.r5.input.v1' -or $inputManifest.runId -notmatch '^[a-f0-9]{32}$') { throw 'INVALID_INPUT' }
$hardware=Get-CimInstance Win32_ComputerSystem
$guestUuid=[string](Get-CimInstance Win32_ComputerSystemProduct).UUID
if ($hardware.Manufacturer -notmatch 'VMware' -or $guestUuid -ne $inputManifest.guestUuid) { throw 'WRONG_VM' }
foreach ($entry in $inputManifest.files) {
    if ($entry.path -notmatch '^[a-zA-Z0-9_-]+\.(ps1|exe|zip)$') { throw 'UNSAFE_INPUT' }
    $file=Get-Item -LiteralPath (Join-Path $PSScriptRoot $entry.path)
    if (($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $file.Length -ne $entry.bytes -or (Get-FileHash -LiteralPath $file.FullName).Hash -ne $entry.sha256) { throw 'INPUT_HASH_MISMATCH' }
}
. (Join-Path $PSScriptRoot 'common.ps1')
. (Join-Path $PSScriptRoot 'collect-environment.ps1')
$null=Assert-NormalPath $PSScriptRoot
$evidence=Join-Path (Split-Path -Parent $PSScriptRoot) ('evidence-'+$inputManifest.runId)
if (Test-Path -LiteralPath $evidence) { throw 'NEW_BUNDLE_REQUIRED_FOR_EACH_RUN' }
$null=Assert-NormalPath $evidence -MayNotExist
$null=New-Item -ItemType Directory -Path $evidence
$script:Results=New-Object 'System.Collections.Generic.List[object]'
$failed=$false
try {
    $baseline=Get-GuestEnvironment
    Write-Json (Join-Path $evidence 'environment.json') $baseline
    Add-Result 'C-inventory' 'PASS' 'Read-only guest environment collected' @{user=$baseline.user;standardUser=$baseline.standardUser;elevated=$baseline.elevated}
    $accountStatus='BLOCKED_ENVIRONMENT'
    if ($baseline.standardUser -and !$baseline.elevated -and $env:USERNAME -eq $inputManifest.guestUser) { $accountStatus='PASS' }
    Add-Result 'C-standard-user' $accountStatus 'Configured test user has no administrator group membership' @{user=$baseline.user;standardUser=$baseline.standardUser;elevated=$baseline.elevated}
    Add-Result 'B-upload-hash' 'PASS' 'All supplied input hashes match inside the guest' @{files=$inputManifest.files.Count;transport='manual'}
    if ($Suite -ne 'Baseline') {
        if (!$ConfirmDisposableVm -or !$baseline.standardUser -or $baseline.elevated -or
            $env:USERNAME -ne $inputManifest.guestUser) { throw 'STANDARD_TEST_USER_REQUIRED' }
        $parent=Assert-NormalPath $LabParent -MayNotExist
        $null=New-Item -ItemType Directory -Path $parent -Force
        $trial=Join-Path $parent ('Tsukimi R5 '+$inputManifest.runId)
        $null=New-Item -ItemType Directory -Path $trial
        $role=$Suite.ToLowerInvariant()
        $artifact=@($inputManifest.files | Where-Object { $_.role -eq $role })
        if ($artifact.Count -ne 1) { throw 'ARTIFACT_MISSING' }
        $artifactPath=Join-Path $PSScriptRoot $artifact[0].path
        if ($Suite -eq 'Portable') {
            $manifest=Expand-Portable $artifactPath $trial
            Add-Result 'D-portable-extract' 'PASS' 'ZIP has exact expected members and hashes' @{sha256=$artifact[0].sha256;destination=$trial}
            $data=Join-Path $trial 'data'
            $first=Test-Owner $trial $data $manifest.version $true
            $second=Test-Owner $trial $data $manifest.version $false
            Add-Result 'D-portable-daemon' 'PASS' 'Production daemon, IPC, SQLite retained across clean stop/restart' @($first,$second)
            Add-Result 'D-portable-gui' 'BLOCKED_MANUAL' 'Interactive Vue, tray, dialogs, notification, close/reopen' 'Run desktop on the logged-in test desktop and follow the checklist; daemon success is not GUI success'
        } elseif ($Suite -eq 'Server') {
            Copy-Item -LiteralPath $artifactPath -Destination (Join-Path $trial 'tsukimi-server.exe')
            $data=Join-Path $trial 'server-data'
            $first=Test-Owner $trial $data $inputManifest.version $true -Server
            $second=Test-Owner $trial $data $inputManifest.version $false -Server
            Add-Result 'K-server-process' 'PASS' 'Independent production PE, IPC, persistence and normal stop' @($first,$second)
            Add-Result 'K-server-web' 'NOT_TESTED' 'Embedded Vue, setup/login/logout, RBAC, CSRF, WS and TLS' 'Requires the separate production Web acceptance path'
        } elseif ($Suite -eq 'Installer') {
            . (Join-Path $PSScriptRoot 'test-installer.ps1')
            Test-Installer $artifactPath $trial $inputManifest.version
        }
    }
} catch {
    $failed=$true
    $code='UNEXPECTED_ERROR'
    if ($_.Exception.Message -match '^[A-Z][A-Z0-9_]{2,100}$') { $code=$_.Exception.Message }
    $status='FAIL'
    if ($code -eq 'STANDARD_TEST_USER_REQUIRED') { $status='BLOCKED_ENVIRONMENT' }
    if ($code -eq 'ARTIFACT_MISSING') { $status='NOT_TESTED' }
    Add-Result ($Suite+'-execution') $status 'Suite completed with real production inputs' @{code=$code;type=$_.Exception.GetType().FullName;line=$_.InvocationInfo.ScriptLineNumber}
} finally {
    if ($CaptureScreen) {
        try {
            if ((Get-Process -Id $PID).SessionId -eq 0) { throw 'NO_INTERACTIVE_DESKTOP' }
            Add-Type -AssemblyName System.Windows.Forms,System.Drawing
            $bounds=[Windows.Forms.SystemInformation]::VirtualScreen
            $bitmap=New-Object Drawing.Bitmap $bounds.Width,$bounds.Height
            $graphics=[Drawing.Graphics]::FromImage($bitmap)
            try { $graphics.CopyFromScreen($bounds.Location,[Drawing.Point]::Empty,$bounds.Size); $bitmap.Save((Join-Path $evidence 'desktop.png'),[Drawing.Imaging.ImageFormat]::Png) }
            finally { $graphics.Dispose(); $bitmap.Dispose() }
            Add-Result 'J-screenshot' 'PASS' 'Capture logged-in test desktop' 'desktop.png; visual functionality requires separate review'
        } catch { Add-Result 'J-screenshot' 'BLOCKED_MANUAL' 'Interactive screenshot' 'No accessible interactive desktop; use VMware capture' }
    }
    Write-Json (Join-Path $evidence 'processes.json') @(Get-Process | Where-Object { $_.ProcessName -match '^(tsukimi|node|redis|chrome)' } | Select-Object Id,ProcessName,Path,SessionId)
    Write-Json (Join-Path $evidence 'results.json') @{runId=$inputManifest.runId;suite=$Suite;time=[DateTime]::UtcNow.ToString('o');artifacts=@($inputManifest.files | Where-Object {$_.role -ne 'script'});tests=@($script:Results.ToArray())}
    $files=@(Get-ChildItem -LiteralPath $evidence -File | ForEach-Object { @{path=$_.Name;bytes=$_.Length;sha256=(Get-FileHash -LiteralPath $_.FullName).Hash.ToLowerInvariant()} })
    Write-Json (Join-Path $evidence 'evidence.json') @{format='tsukimi.r5.evidence.v1';runId=$inputManifest.runId;guestUuid=$guestUuid;inputSha256=(Get-FileHash -LiteralPath $inputFile).Hash.ToLowerInvariant();files=$files}
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive=$evidence+'.zip'
    [IO.Compression.ZipFile]::CreateFromDirectory($evidence,$archive)
    Write-Host "Evidence: $archive"
    Write-Host ('SHA256: '+(Get-FileHash -LiteralPath $archive).Hash)
    Write-Host 'Copy evidence to the host and verify it BEFORE any snapshot restore. Keep the guest test data.'
}
if ($failed) { exit 1 }
