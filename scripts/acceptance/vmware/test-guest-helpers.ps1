# Host-only harness validation against a real isolated owner. Not clean-VM evidence.
param([Parameter(Mandatory=$true)][string]$OwnerDirectory,[Parameter(Mandatory=$true)][string]$ScratchParent,[string]$PortableArchive)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'guest/common.ps1')
. (Join-Path $PSScriptRoot 'guest/collect-environment.ps1')
$parent=Assert-NormalPath $ScratchParent
$trial=Join-Path $parent ('guest-helper-check-'+[Guid]::NewGuid().ToString('N'))
$null=New-Item -ItemType Directory -Path $trial
if($PortableArchive) {
    $OwnerDirectory=Join-Path $trial 'portable'
    $null=New-Item -ItemType Directory -Path $OwnerDirectory
    $null=Expand-Portable (Assert-NormalPath $PortableArchive) $OwnerDirectory
}
$inventory=Get-GuestEnvironment
Write-Json (Join-Path $trial 'host-inventory-not-a-guest-baseline.json') @{scope='host-only';environment=$inventory}
$data=Join-Path $trial 'data'
$first=Test-Owner $OwnerDirectory $data '0.1.0' $true
$second=Test-Owner $OwnerDirectory $data '0.1.0' $false
@{scope='host-harness-only';powershell=$PSVersionTable.PSVersion.ToString();first=$first;second=$second} | ConvertTo-Json -Depth 5
