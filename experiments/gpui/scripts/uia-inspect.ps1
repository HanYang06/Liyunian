# 用 Windows UI Automation 读取 GPUI 活体窗口的语义树并触发动作。
# 用法：pwsh -File scripts/uia-inspect.ps1  （需先启动 target/debug/live_app.exe）
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$outDir = Join-Path $PSScriptRoot '../evidence/logs'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$root = [System.Windows.Automation.AutomationElement]::RootElement
$window = $null
for ($i = 0; $i -lt 40 -and -not $window; $i++) {
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, 'GPUI UIA Probe')
    $window = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
    if (-not $window) { Start-Sleep -Milliseconds 500 }
}
if (-not $window) { throw '找不到标题为 GPUI UIA Probe 的窗口' }
Write-Output ('window: name=' + $window.Current.Name + ' pid=' + $window.Current.ProcessId + ' controlType=' + $window.Current.ControlType.ProgrammaticName + ' rect=' + $window.Current.BoundingRectangle)
$walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
function Dump-Tree($el, $indent, $lines) {
    $lines.Add(('{0}{1} | name={2} | enabled={3} | rect={4}' -f $indent, $el.Current.ControlType.ProgrammaticName, $el.Current.Name, $el.Current.IsEnabled, $el.Current.BoundingRectangle))
    try {
        $toggle = $el.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
        if ($toggle) { $lines.Add(('{0}  ToggleState={1}' -f $indent, $toggle.Current.ToggleState)) }
    } catch {}
    try {
        $value = $el.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
        if ($value) { $lines.Add(('{0}  Value={1}' -f $indent, $value.Current.Value)) }
    } catch {}
    try {
        $children = $el.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)
        foreach ($child in $children) { Dump-Tree $child ($indent + '  ') $lines }
    } catch {}
}
$before = New-Object System.Collections.Generic.List[string]
Dump-Tree $window '' $before
$before | Set-Content -Encoding utf8 (Join-Path $outDir 'uia-tree-before.txt')
Write-Output '--- tree before ---'
$before | ForEach-Object { Write-Output $_ }
function Find-ByNamePrefix($prefix) {
    $all = $window.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $all) { if ($el.Current.Name -like ($prefix + '*')) { return $el } }
    return $null
}
$counter = Find-ByNamePrefix 'Counter: '
if (-not $counter) { throw '找不到 Counter 按钮' }
Write-Output ('counter before: ' + $counter.Current.Name + ' / patterns=' + (($counter.GetSupportedPatterns() | ForEach-Object { $_.ProgrammaticName }) -join ','))
$invoke = $counter.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
$invoke.Invoke()
Start-Sleep -Milliseconds 600
$counterAfter = Find-ByNamePrefix 'Counter: '
Write-Output ('counter after invoke: ' + $counterAfter.Current.Name)
$toggleEl = Find-ByNamePrefix 'Enable feature'
if ($toggleEl) {
    $tp = $toggleEl.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    Write-Output ('toggle before: ' + $tp.Current.ToggleState)
    $tp.Toggle()
    Start-Sleep -Milliseconds 600
    $toggleEl2 = Find-ByNamePrefix 'Enable feature'
    $tp2 = $toggleEl2.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    Write-Output ('toggle after: ' + $tp2.Current.ToggleState)
}
Start-Sleep -Milliseconds 300
$after = New-Object System.Collections.Generic.List[string]
Dump-Tree $window '' $after
$after | Set-Content -Encoding utf8 (Join-Path $outDir 'uia-tree-after.txt')
Write-Output '--- tree after ---'
$after | ForEach-Object { Write-Output $_ }
Write-Output ('counter_after_name=' + $counterAfter.Current.Name)
