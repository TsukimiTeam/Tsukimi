# Run ONLY in an independent local interactive terminal, without a transcript.
[CmdletBinding()]
param(
    [ValidateSet('Tools','Snapshots','Network','Start','Stop','Snapshot','Screenshot')][string]$Action='Tools',
    [string]$Config=(Join-Path $PSScriptRoot 'config.local.json'),
    [string]$SnapshotName,
    [switch]$ConfirmLatestEvidenceExported
)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
if ([Console]::IsInputRedirected) { throw 'Use a local interactive terminal; never supply passwords through an automation call.' }
$cfg=Get-Content -LiteralPath $Config -Raw -Encoding UTF8 | ConvertFrom-Json
$expected=@('vmrun','vmx','vmName','guestUuid','snapshot','guestUser','guestRoot','evidenceRoot','transport','timeoutSeconds')
if (@(Compare-Object @($cfg.PSObject.Properties.Name | Sort-Object) @($expected | Sort-Object)).Count) { throw 'Unknown or missing configuration fields' }
# Reuse the identity/config guard; this performs no VMware mutations and no credential access.
& python -B -X utf8 (Join-Path $PSScriptRoot 'validate-config.py') $Config
if ($LASTEXITCODE -ne 0) { throw 'Configuration validation failed' }
$arguments=@('-T','ws')
switch ($Action) {
    'Tools' { $arguments+=@('checkToolsState',$cfg.vmx) }
    'Snapshots' { $arguments+=@('listSnapshots',$cfg.vmx,'showTree') }
    'Network' { $arguments+=@('getGuestIPAddress',$cfg.vmx) }
    'Start' { $arguments+=@('start',$cfg.vmx,'gui') }
    'Stop' {
        if (!$ConfirmLatestEvidenceExported) { throw 'Export current test evidence first' }
        $arguments+=@('stop',$cfg.vmx,'soft')
    }
    'Snapshot' {
        if (!$ConfirmLatestEvidenceExported -or $SnapshotName -notmatch '^[A-Za-z0-9][A-Za-z0-9 -]{0,63}$') { throw 'Provide a reviewed new snapshot name and export evidence first' }
        $running=& $cfg.vmrun -T ws list
        if ($LASTEXITCODE -ne 0 -or $running -contains $cfg.vmx) { throw 'Normally shut down the selected guest before taking the baseline snapshot' }
        # Listing may prompt using VMware's own console input; no -vp/-gp argument is ever constructed.
        $snapshots=& $cfg.vmrun -T ws listSnapshots $cfg.vmx
        if ($LASTEXITCODE -ne 0 -or $snapshots -contains $SnapshotName) { throw 'Cannot confirm a fresh snapshot name; use VMware Snapshot Manager' }
        $arguments+=@('snapshot',$cfg.vmx,$SnapshotName)
    }
    'Screenshot' {
        $repo=(Resolve-Path (Join-Path $PSScriptRoot '../../..')).Path
        $root=Join-Path $repo $cfg.evidenceRoot
        $null=New-Item -ItemType Directory -Force -Path $root
        $arguments+=@('captureScreen',$cfg.vmx,(Join-Path $root ('vmware-screen-'+[Guid]::NewGuid().ToString('N')+'.png')))
    }
}
Write-Host 'If VMware prompts for the encryption password, type it only in that prompt. If it fails without a prompt, stop and use the VMware UI.'
# Inherit console; do not tee/transcribe input, read stored credentials, or capture a SecureString.
& $cfg.vmrun @arguments
$code=$LASTEXITCODE
Write-Host "VMware operation exit=$code. This alone does not verify guest GUI functionality."
exit $code
