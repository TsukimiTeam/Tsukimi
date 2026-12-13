function Get-GuestEnvironment {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    $groupSids = @($identity.Groups | ForEach-Object { $_.Value })
    $system = Get-CimInstance Win32_ComputerSystem
    $os = Get-CimInstance Win32_OperatingSystem
    $tools = Get-Service VMTools -ErrorAction SilentlyContinue
    $software = @()
    foreach ($key in @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall',
                       'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall',
                       'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall')) {
        foreach ($entry in @(Get-ChildItem -LiteralPath $key -ErrorAction SilentlyContinue)) {
            $values = Get-ItemProperty -LiteralPath $entry.PSPath
            if ($values.PSObject.Properties['DisplayName']) {
                $version = $null; $publisher = $null
                if ($values.PSObject.Properties['DisplayVersion']) { $version=$values.DisplayVersion }
                if ($values.PSObject.Properties['Publisher']) { $publisher=$values.Publisher }
                $software += @{name=$values.DisplayName;version=$version;publisher=$publisher}
            }
        }
    }
    $commands = @()
    foreach ($name in @('node','git','npm','pnpm','redis-server','valkey-server','python','python3','rustc','cargo','cl','devenv','msbuild','chrome','msedge')) {
        $found = @(Get-Command $name -CommandType Application -ErrorAction SilentlyContinue)
        $commands += @{name=$name;paths=@($found | ForEach-Object { $_.Source })}
    }
    $webviews = @(Get-ChildItem -Path "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe","$env:LOCALAPPDATA\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe" -File -ErrorAction SilentlyContinue |
        ForEach-Object { @{path=$_.FullName;version=$_.VersionInfo.FileVersion} })
    $runtimes = @()
    foreach ($name in @('vcruntime140.dll','vcruntime140_1.dll','msvcp140.dll','ucrtbase.dll')) {
        $path = Join-Path $env:SystemRoot "System32\$name"
        if (Test-Path -LiteralPath $path) { $runtimes += @{name=$name;version=(Get-Item -LiteralPath $path).VersionInfo.FileVersion} }
    }
    $firewall = $null; $defender = $null; $securityErrors = @()
    try { $firewall = @(Get-NetFirewallProfile | Select-Object Name,Enabled) } catch { $securityErrors += 'FIREWALL_UNAVAILABLE' }
    try { $defender = Get-MpComputerStatus | Select-Object AMServiceEnabled,AntivirusEnabled,RealTimeProtectionEnabled,AntivirusSignatureVersion } catch { $securityErrors += 'DEFENDER_UNAVAILABLE' }
    $proxy = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
    # Proxy addresses/PAC may contain embedded credentials. Collect presence only.
    $proxyInfo = @{enabled=$false;serverConfigured=$false;pacConfigured=$false}
    if ($proxy.PSObject.Properties['ProxyEnable']) { $proxyInfo.enabled=($proxy.ProxyEnable -eq 1) }
    if ($proxy.PSObject.Properties['ProxyServer']) { $proxyInfo.serverConfigured=![string]::IsNullOrEmpty($proxy.ProxyServer) }
    if ($proxy.PSObject.Properties['AutoConfigURL']) { $proxyInfo.pacConfigured=![string]::IsNullOrEmpty($proxy.AutoConfigURL) }
    $paths = @{}
    foreach ($scope in @('Machine','User')) {
        $value = [Environment]::GetEnvironmentVariable('PATH',$scope)
        $paths[$scope] = @($value -split ';' | ForEach-Object { if ($_ -match '://|(?i)password|token=') {'[REDACTED]'} else {$_} })
    }
    $toolsInfo = $null
    if ($tools) { $toolsInfo = @{status=[string]$tools.Status;software=@($software | Where-Object { $_.name -like '*VMware Tools*' })} }
    return [ordered]@{
        collectedAt=[DateTime]::UtcNow.ToString('o');guestUuid=[string](Get-CimInstance Win32_ComputerSystemProduct).UUID
        manufacturer=$system.Manufacturer;model=$system.Model;windows=$os.Caption;build=$os.BuildNumber;version=$os.Version
        architecture=$os.OSArchitecture;is64Bit=[Environment]::Is64BitOperatingSystem;user=$identity.Name;groupSids=$groupSids
        elevated=$principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
        standardUser=($groupSids -notcontains 'S-1-5-32-544');sessionId=(Get-Process -Id $PID).SessionId
        paths=$paths;commands=$commands;installedSoftware=$software;webView2=$webviews;systemRuntimeDlls=$runtimes;vmwareTools=$toolsInfo
        disks=@(Get-CimInstance Win32_LogicalDisk | Select-Object DeviceID,DriveType,FileSystem,Size,FreeSpace)
        network=@(Get-NetIPConfiguration | Select-Object InterfaceAlias,@{n='IPv4';e={@($_.IPv4Address.IPAddress)}},@{n='Gateway';e={@($_.IPv4DefaultGateway.NextHop)}})
        proxy=$proxyInfo;firewall=$firewall;defender=$defender;securityReadErrors=$securityErrors
        preexistingTsukimiData=((Test-Path -LiteralPath (Join-Path $env:LOCALAPPDATA 'TsukimiData')) -or
            (Test-Path -LiteralPath (Join-Path $env:LOCALAPPDATA 'Tsukimi\state')) -or
            (Test-Path -LiteralPath (Join-Path $env:LOCALAPPDATA 'Tsukimi\owner.lock')))
        cleanBaselineConfirmed=$false
        limitations=@('PATH and uninstall inventory cannot prove absence of arbitrary portable software; owner inspection required.',
          'VMware Tools may install VC runtime; inventory is not evidence of a pre-Tools pristine OS.')
    }
}
