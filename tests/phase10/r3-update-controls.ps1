param([long]$Window, [ValidateSet('open','check','apply','cancel','phase')] [string]$Action, [string]$Expected)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$root = [Windows.Automation.AutomationElement]::FromHandle([IntPtr]$Window)
$descendants = [Windows.Automation.TreeScope]::Descendants
$nameProperty = [Windows.Automation.AutomationElement]::NameProperty
$idProperty = [Windows.Automation.AutomationElement]::AutomationIdProperty
function Find-Control($Property, [string[]]$Values, [int]$Seconds, [string[]]$Types = @()) {
    $until = [DateTime]::UtcNow.AddSeconds($Seconds)
    do {
        foreach ($value in $Values) {
            $condition = New-Object Windows.Automation.PropertyCondition($Property, $value)
            foreach ($element in $root.FindAll($descendants, $condition)) {
                if ($element.Current.IsEnabled -and (!$Types.Count -or $Types -contains $element.Current.ControlType.ProgrammaticName)) { return $element }
            }
        }
        Start-Sleep -Milliseconds 160
    } while ([DateTime]::UtcNow -lt $until)
    throw "Missing update control: $($Values -join ' / ')"
}
function Press($Element) {
    $Element.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}
switch ($Action) {
    'open' {
        Press (Find-Control $nameProperty @('Updates','软件更新') 25 @('ControlType.Hyperlink','ControlType.Button'))
        $null = Find-Control $idProperty @('desktop-update-check') 15
    }
    'check' { Press (Find-Control $idProperty @('desktop-update-check') 20) }
    'apply' {
        $toggle = (Find-Control $idProperty @('desktop-update-confirm') 25).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
        if ($toggle.Current.ToggleState -ne [Windows.Automation.ToggleState]::On) { $toggle.Toggle() }
        Press (Find-Control $idProperty @('desktop-update-apply') 15)
    }
    'phase' { $null = Find-Control $nameProperty ($Expected -split '\|') 30 }
    'cancel' { Press (Find-Control $idProperty @('desktop-update-cancel') 18) }
}
