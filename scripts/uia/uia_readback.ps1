# 真实 Windows UIA 读回冒烟脚本（脚本自身不依赖仓库构建产物；只读/操作已存在的窗口）。
#
# 用法（Windows PowerShell 5.1 / powershell.exe；UIAutomationClient 在 .NET Framework GAC 中）：
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/uia/uia_readback.ps1 `
#     -ProcessId <pid> -OutputPath target/gelv-ui-gate/uia-report.json `
#     [-InvokeName 增加] [-ToggleName 启用] [-SetValueName 姓名 -SetValueText 张三] [-FocusName 启用]
#
# 约定：
# - GPUI 0.3.0 只在 window.is_a11y_active()（有 UIA 客户端连接）时构建 AccessKit 树；UIA 客户端连接后
#   窗口需要再刷新一帧才会把合成节点送进 AccessKit。脚本在超时内轮询顶层窗口与树（树节点数 > 1 视为就绪），
#   调用方（tests/uia_gate.rs）在脚本运行期间持续投递 Tick/捕获帧以驱动渲染。
# - 输出 JSON（写 -OutputPath 并打印到 stdout）：window_found、window、node_count、nodes（ControlType/Name/
#   AutomationId/IsEnabled/IsOffscreen/patterns/value/toggle_state/is_selected/rect…）、actions（结果）、
#   nodes_after（动作后的树）。
# - 找不到目标或目标不支持对应 pattern 时 actions.outcome 为 target_not_found / pattern_unavailable，不抛异常。
param(
    [Parameter(Mandatory = $true)][int]$ProcessId,
    [string]$OutputPath = "",
    [string]$InvokeName = "",
    [string]$ToggleName = "",
    [string]$SetValueName = "",
    [string]$SetValueText = "",
    [string]$FocusName = "",
    [int]$TimeoutSeconds = 20,
    [int]$MaxDepth = 14,
    [int]$AfterActionDelayMs = 700
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$AE = [System.Windows.Automation.AutomationElement]
$TreeScope = [System.Windows.Automation.TreeScope]
$ControlType = [System.Windows.Automation.ControlType]
$walker = [System.Windows.Automation.TreeWalker]::RawViewWalker
$script:Elements = New-Object System.Collections.ArrayList

function Get-NodeInfo($el, [int]$depth) {
    $info = [ordered]@{}
    $info['depth'] = $depth
    try {
        $info['control_type'] = $el.Current.ControlType.ProgrammaticName
        $info['name'] = [string]$el.Current.Name
        $info['automation_id'] = [string]$el.Current.AutomationId
        $info['class_name'] = [string]$el.Current.ClassName
        $info['framework_id'] = [string]$el.Current.FrameworkId
        $info['is_enabled'] = [bool]$el.Current.IsEnabled
        $info['is_offscreen'] = [bool]$el.Current.IsOffscreen
        $info['is_keyboard_focusable'] = [bool]$el.Current.IsKeyboardFocusable
        $info['has_keyboard_focus'] = [bool]$el.Current.HasKeyboardFocus
        $info['help_text'] = [string]$el.Current.HelpText
        $info['item_status'] = [string]$el.Current.ItemStatus
        $r = $el.Current.BoundingRectangle
        if (-not [double]::IsInfinity($r.Width) -and -not [double]::IsNaN($r.Width) -and $r.Width -gt 0 -and $r.Height -gt 0) {
            $info['rect'] = [ordered]@{
                x = [math]::Round($r.X, 2)
                y = [math]::Round($r.Y, 2)
                width = [math]::Round($r.Width, 2)
                height = [math]::Round($r.Height, 2)
            }
        }
    } catch { }
    $patterns = [ordered]@{}
    $probes = @(
        @{ name = 'invoke'; type = [System.Windows.Automation.InvokePattern] },
        @{ name = 'toggle'; type = [System.Windows.Automation.TogglePattern] },
        @{ name = 'value'; type = [System.Windows.Automation.ValuePattern] },
        @{ name = 'selection_item'; type = [System.Windows.Automation.SelectionItemPattern] },
        @{ name = 'selection'; type = [System.Windows.Automation.SelectionPattern] },
        @{ name = 'expand_collapse'; type = [System.Windows.Automation.ExpandCollapsePattern] },
        @{ name = 'range_value'; type = [System.Windows.Automation.RangeValuePattern] }
    )
    foreach ($probe in $probes) {
        try {
            $obj = $el.GetCurrentPattern($probe.type.Pattern)
            if ($null -ne $obj) {
                $patterns[$probe.name] = $true
                if ($probe.name -eq 'toggle') { $info['toggle_state'] = [string]$obj.Current.ToggleState }
                if ($probe.name -eq 'value') {
                    $info['value'] = [string]$obj.Current.Value
                    $info['is_read_only'] = [bool]$obj.Current.IsReadOnly
                }
                if ($probe.name -eq 'selection_item') { $info['is_selected'] = [bool]$obj.Current.IsSelected }
                if ($probe.name -eq 'expand_collapse') { $info['expand_state'] = [string]$obj.Current.ExpandCollapseState }
                if ($probe.name -eq 'range_value') {
                    $info['range'] = [ordered]@{
                        value = $obj.Current.Value
                        minimum = $obj.Current.Minimum
                        maximum = $obj.Current.Maximum
                        small_change = $obj.Current.SmallChange
                    }
                }
            }
        } catch { }
    }
    $info['patterns'] = $patterns
    return $info
}

function Read-Tree($root, [int]$maxDepth) {
    $script:Elements = New-Object System.Collections.ArrayList
    $infos = New-Object System.Collections.ArrayList
    $stack = New-Object System.Collections.Stack
    $stack.Push(@{ el = $root; depth = 0 })
    while ($stack.Count -gt 0) {
        $item = $stack.Pop()
        $info = Get-NodeInfo $item.el $item.depth
        [void]$infos.Add($info)
        [void]$script:Elements.Add(@{ element = $item.el; info = $info })
        if ($item.depth -lt $maxDepth) {
            $children = New-Object System.Collections.ArrayList
            try {
                $child = $walker.GetFirstChild($item.el)
                while ($null -ne $child) {
                    [void]$children.Add($child)
                    $child = $walker.GetNextSibling($child)
                }
            } catch { }
            for ($i = $children.Count - 1; $i -ge 0; $i--) {
                $stack.Push(@{ el = $children[$i]; depth = $item.depth + 1 })
            }
        }
    }
    return $infos
}

function Find-Element([string]$name, [string]$pattern = '') {
    foreach ($entry in $script:Elements) {
        if ([string]$entry.info['name'] -ne $name) { continue }
        if ($pattern -ne '') {
            if (-not $entry.info['patterns'].Contains($pattern)) { continue }
        }
        return $entry.element
    }
    return $null
}

$deadline = (Get-Date).AddSeconds($TimeoutSeconds)
$windows = New-Object System.Collections.ArrayList
while ((Get-Date) -lt $deadline -and $windows.Count -eq 0) {
    try {
        $condition = New-Object System.Windows.Automation.PropertyCondition($AE::ProcessIdProperty, $ProcessId)
        $found = $AE::RootElement.FindAll($TreeScope::Children, $condition)
        foreach ($candidate in $found) {
            try {
                if ($candidate.Current.ControlType -eq $ControlType::Window) { [void]$windows.Add($candidate) }
            } catch { }
        }
    } catch { }
    if ($windows.Count -eq 0) { Start-Sleep -Milliseconds 300 }
}

$report = [ordered]@{
    process_id = $ProcessId
    timestamp = (Get-Date).ToString('o')
    window_found = ($windows.Count -gt 0)
    node_count = 0
    actions = @()
}
if ($windows.Count -eq 0) {
    $report['error'] = 'window_not_found_for_process'
} else {
    $window = $windows[0]
    try {
        $wr = $window.Current.BoundingRectangle
        $report['window'] = [ordered]@{
            name = [string]$window.Current.Name
            control_type = $window.Current.ControlType.ProgrammaticName
            rect = [ordered]@{ x = [math]::Round($wr.X, 2); y = [math]::Round($wr.Y, 2); width = [math]::Round($wr.Width, 2); height = [math]::Round($wr.Height, 2) }
        }
    } catch { $report['window'] = @{ name = '' } }
    $nodes = @()
    while ((Get-Date) -lt $deadline) {
        $nodes = @(Read-Tree $window $MaxDepth)
        if ($nodes.Count -gt 1) { break }
        Start-Sleep -Milliseconds 300
    }
    $report['nodes'] = $nodes
    $report['node_count'] = $nodes.Count
    $actions = New-Object System.Collections.ArrayList
    function Add-Action([string]$action, [string]$target, [string]$outcome) {
        [void]$actions.Add([ordered]@{ action = $action; target = $target; outcome = $outcome })
    }
    if ($FocusName -ne '') {
        $el = Find-Element $FocusName
        if ($null -eq $el) { Add-Action 'focus' $FocusName 'target_not_found' }
        else {
            try { $el.SetFocus(); Add-Action 'focus' $FocusName 'ok' } catch { Add-Action 'focus' $FocusName ('error:' + $_.Exception.Message) }
        }
    }
    if ($InvokeName -ne '') {
        $el = Find-Element $InvokeName 'invoke'
        if ($null -eq $el) { Add-Action 'invoke' $InvokeName 'target_not_found' }
        else {
            try { $el.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke(); Add-Action 'invoke' $InvokeName 'ok' } catch { Add-Action 'invoke' $InvokeName ('error:' + $_.Exception.Message) }
        }
    }
    if ($ToggleName -ne '') {
        $el = Find-Element $ToggleName 'toggle'
        if ($null -eq $el) { Add-Action 'toggle' $ToggleName 'target_not_found' }
        else {
            try { $el.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle(); Add-Action 'toggle' $ToggleName 'ok' } catch { Add-Action 'toggle' $ToggleName ('error:' + $_.Exception.Message) }
        }
    }
    if ($SetValueName -ne '') {
        $el = Find-Element $SetValueName 'value'
        if ($null -eq $el) { Add-Action 'set_value' $SetValueName 'target_not_found' }
        else {
            try { $el.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($SetValueText); Add-Action 'set_value' $SetValueName 'ok' } catch { Add-Action 'set_value' $SetValueName ('error:' + $_.Exception.Message) }
        }
    }
    $report['actions'] = @($actions)
    if ($actions.Count -gt 0) { Start-Sleep -Milliseconds $AfterActionDelayMs }
    $report['nodes_after'] = @(Read-Tree $window $MaxDepth)
}

$json = $report | ConvertTo-Json -Depth 12
if ($OutputPath -ne '') {
    $dir = Split-Path -Parent $OutputPath
    if ($dir -ne '' -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
    [System.IO.File]::WriteAllText($OutputPath, $json, (New-Object System.Text.UTF8Encoding($false)))
}
Write-Output $json
