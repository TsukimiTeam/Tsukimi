param([long]$Window, [ValidateSet('create','retry')] [string]$Action, [string]$Project)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$root = [Windows.Automation.AutomationElement]::FromHandle([IntPtr]$Window)
$descendants = [Windows.Automation.TreeScope]::Descendants
$nameProperty = [Windows.Automation.AutomationElement]::NameProperty
$idProperty = [Windows.Automation.AutomationElement]::AutomationIdProperty
$catalog = @('en','zh-CN') | ForEach-Object {
    Get-Content -Encoding UTF8 -Raw (Join-Path $PSScriptRoot "../../apps/frontend/src/i18n/$_.ts")
}
function Labels([string]$Key) {
    foreach ($language in $catalog) {
        $match = [regex]::Match($language, ('(?m)^\s*' + [regex]::Escape($Key) + ': "([^"]+)"'))
        if ($match.Success) { $match.Groups[1].Value }
    }
}
function Find-Control($Property, [string[]]$Values, [int]$Seconds = 25, [string[]]$Types = @()) {
    $until = [DateTime]::UtcNow.AddSeconds($Seconds)
    do {
        foreach ($value in $Values) {
            $condition = New-Object Windows.Automation.PropertyCondition($Property, $value)
            foreach ($element in $root.FindAll($descendants, $condition)) {
                if ($element.Current.IsEnabled -and (!$Types.Count -or $Types -contains $element.Current.ControlType.ProgrammaticName)) { return $element }
            }
        }
        Start-Sleep -Milliseconds 200
    } while ([DateTime]::UtcNow -lt $until)
    throw "No enabled control: $($Values -join ' / ')"
}
function By-Id([string]$Id) { Find-Control $idProperty @($Id) }
function Activate($Element) {
    $Element.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Press([string]$Key, [int]$Seconds = 25) {
    Activate (Find-Control $nameProperty (Labels $Key) $Seconds @('ControlType.Button','ControlType.Hyperlink'))
}
if ($Action -eq 'retry') {
    Press 'downloads'
    Press 'retry'
    Write-Output 'native_task_retry_clicked'
    return
}
try { Press 'skipToMain' 2 } catch { }
Press 'quickNewInstance'
(By-Id 'create-name').GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue('R1 Miao')
(By-Id 'create-path').GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($Project)
$framework = By-Id 'create-fw'
$framework.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
$option = Find-Control $nameProperty @('Miao-Yunzai') 8 @('ControlType.ListItem')
$option.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
foreach ($id in @('create-managed-launch','create-bridge','create-permission')) {
    $toggle = (By-Id $id).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
    if ($toggle.Current.ToggleState -ne [Windows.Automation.ToggleState]::On) { $toggle.Toggle() }
}
Press 'generatePlan'
Press 'confirmPreparation' 90
Write-Output 'native_reviewed_install_clicked'
