function Invoke-Nsis([string]$Image, [string]$Arguments) {
    $definition=[Diagnostics.ProcessStartInfo]::new($Image)
    $definition.UseShellExecute=$false; $definition.CreateNoWindow=$true; $definition.Arguments=$Arguments
    $process=[Diagnostics.Process]::Start($definition)
    try {
        if (!$process.WaitForExit(180000)) { throw 'NSIS_TIMEOUT_RETAIN_VM' }
        if ($process.ExitCode -ne 0) { throw "NSIS_EXIT_$($process.ExitCode)" }
    } finally { $process.Dispose() }
}

function Test-Installer([string]$Image, [string]$Trial, [string]$Version) {
    $data=Join-Path $env:LOCALAPPDATA 'TsukimiData'
    if ((Test-Path -LiteralPath $data) -or (Test-Path -LiteralPath (Join-Path $env:LOCALAPPDATA 'Tsukimi'))) {
        throw 'PREEXISTING_USER_DATA_OR_INSTALLATION'
    }
    foreach ($key in @('HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall','HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall','HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall')) {
        foreach ($entry in @(Get-ChildItem -LiteralPath $key -ErrorAction SilentlyContinue)) {
            $record=Get-ItemProperty -LiteralPath $entry.PSPath
            if ($record.PSObject.Properties['DisplayName'] -and $record.DisplayName -like 'Tsukimi*') { throw 'PREEXISTING_INSTALLATION' }
        }
    }
    $directory=Join-Path $Trial 'Installed Application'
    Invoke-Nsis $Image "/S /D=$directory"
    foreach ($name in @('tsukimi-desktop.exe','tsukimi-daemon.exe','NOTICE.txt','THIRD-PARTY-LICENSES.txt')) { $null=Assert-NormalPath (Join-Path $directory $name) }
    $first=Test-Owner $directory $data $Version $true -UseDefaultRoot
    $markers=@()
    foreach ($name in @('instances','databases','backups','runtimes')) {
        $folder=Join-Path $data ($name+'\r5-retention-fixture')
        $null=New-Item -ItemType Directory -Path $folder
        $file=Join-Path $folder 'retained.txt'
        [IO.File]::WriteAllText($file,'R5 disposable data only')
        $markers+=@{path=$file;sha256=(Get-FileHash -LiteralPath $file).Hash}
    }
    Add-Result 'D-nsis-install' 'PASS' 'Standard-user silent install in custom location and production daemon IPC' $first
    $uninstaller=Assert-NormalPath (Join-Path $directory 'uninstall.exe')
    Invoke-Nsis $uninstaller '/S'
    $deadline=[DateTime]::UtcNow.AddSeconds(45)
    while ((Test-Path -LiteralPath (Join-Path $directory 'tsukimi-desktop.exe')) -and [DateTime]::UtcNow -lt $deadline) { Start-Sleep -Milliseconds 250 }
    if (Test-Path -LiteralPath (Join-Path $directory 'tsukimi-desktop.exe')) { throw 'UNINSTALL_FILES_REMAIN' }
    foreach ($marker in $markers) { if ((Get-FileHash -LiteralPath $marker.path).Hash -ne $marker.sha256) { throw 'UNINSTALL_DATA_CHANGED' } }
    Invoke-Nsis $Image "/S /D=$directory"
    $second=Test-Owner $directory $data $Version $false -UseDefaultRoot
    Add-Result 'I-nsis-retention' 'PASS' 'Uninstall/reinstall retains SQLite preferences and fixture files' $second
    Add-Result 'I-real-instance-retention' 'NOT_TESTED' 'Running framework/Redis/plugin data survives uninstall' 'Markers are not real framework instances'
    Add-Result 'I-upgrade' 'NOT_TESTED' 'Two distinct real versions, signed desktop update and rollback' 'Same-version reinstall is not an upgrade'
    Add-Result 'D-nsis-gui' 'BLOCKED_MANUAL' 'Interactive install/cancel, default/custom path, shortcuts, SmartScreen and UAC' 'Silent installation covers none of these visual checks'
}
