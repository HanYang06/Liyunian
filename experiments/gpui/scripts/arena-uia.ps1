# 用 Windows UI Automation 检查 Gelv Arena 活体窗口：语义树、命令面板、主题切换、模态、取消归还。
# 用法：pwsh -File scripts/arena-uia.ps1   （需先启动 target/debug/arena.exe --mode uia --profile light --seconds 22）
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$root = Split-Path -Parent $PSScriptRoot
$arenaDir = Join-Path $root 'evidence/arena'
$logDir = Join-Path $root 'evidence/logs'
New-Item -ItemType Directory -Force -Path $arenaDir, $logDir | Out-Null
$eventsPath = Join-Path $arenaDir 'events.log'
$rootEl = [System.Windows.Automation.AutomationElement]::RootElement
$window = $null
for ($i = 0; $i -lt 50 -and -not $window; $i++) {
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, 'Gelv Arena - GPUI')
    $window = $rootEl.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
    if (-not $window) { Start-Sleep -Milliseconds 400 }
}
if (-not $window) { throw '找不到标题为 Gelv Arena - GPUI 的窗口' }
Write-Output ('window: name=' + $window.Current.Name + ' pid=' + $window.Current.ProcessId + ' rect=' + $window.Current.BoundingRectangle)

function Dump-Tree($el, $indent, $lines) {
    $line = ('{0}{1} | name={2}' -f $indent, $el.Current.ControlType.ProgrammaticName, $el.Current.Name)
    try {
        $value = $el.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
        if ($value) { $line += (' | value=' + $value.Current.Value) }
    } catch {}
    try {
        $sel = $el.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern)
        if ($sel) { $line += (' | selected=' + $sel.Current.IsSelected) }
    } catch {}
    $lines.Add($line)
    try {
        $children = $el.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)
        foreach ($child in $children) { Dump-Tree $child ($indent + '  ') $lines }
    } catch {}
}
$results = New-Object System.Collections.Generic.List[string]
function Check([string]$name, [bool]$pass, [string]$note = '') {
    $tag = if ($pass) { 'PASS' } else { 'FAIL' }
    $results.Add("$tag  $name  $note")
    Write-Output "[$tag] $name $note"
}
function Snapshot([string]$file) {
    $lines = New-Object System.Collections.Generic.List[string]
    Dump-Tree $window '' $lines
    $path = Join-Path $arenaDir $file
    $lines | Set-Content -Encoding utf8 $path
    return ($lines -join "`n")
}
function Find-Element([string]$name) {
    $all = $window.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $all) { if ($el.Current.Name -eq $name) { return $el } }
    return $null
}
function Find-Prefix([string]$prefix) {
    $all = $window.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $all) { if ($el.Current.Name -like ($prefix + '*')) { return $el } }
    return $null
}
function Invoke-Element([string]$name) {
    $el = Find-Element $name
    if (-not $el) { throw "找不到 UIA 元素: $name" }
    $invoke = $el.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $invoke.Invoke()
    Start-Sleep -Milliseconds 800
}

$initial = Snapshot 'uia-tree.txt'
Check 'initial_application_label' ($initial -match '格律 M3 擂台：GPUI 模拟页面')
# GPUI 0.3.0 的无障碍树不暴露静态文本节点（收件箱标题“统一收件箱 · 10,000 封”等纯文本读不到）；
# 这里改为检查暴露出来的邮件正文分组，并单独记录“无静态文本节点”这一观察项。
Check 'initial_reader_group' ($initial -match 'ControlType\.Group \| name=邮件正文')
Check 'initial_no_static_text_nodes' (-not ($initial -match 'ControlType\.Text \|')) 'GPUI 0.3.0 仅暴露带 role/aria_label 的节点，观察项'
Check 'initial_first_item_selected' ($initial -match 'ListItem \| name=第 1 封[^\r\n]*\| selected=True')
Check 'initial_list_role' ($initial -match 'ControlType\.List \| name=收件箱邮件列表，共 10000 封')
Check 'initial_first_list_item' ($initial -match '第 1 封，发件人 林知远')
Check 'initial_palette_button' ($initial -match 'ControlType\.Button \| name=命令面板')
Check 'initial_delete_button' ($initial -match 'ControlType\.Button \| name=删除…')
Check 'initial_input_edit' ($initial -match 'ControlType\.Edit \| name=快速捕获输入')
Check 'initial_profile_tabs' ($initial -match 'ControlType\.Button \| name=亮色' -and $initial -match 'ControlType\.Button \| name=暗色' -and $initial -match 'ControlType\.Button \| name=亮高对比' -and $initial -match 'ControlType\.Button \| name=暗高对比')

Invoke-Element '命令面板'
$palette = Snapshot 'uia-tree-palette.txt'
$events = Get-Content $eventsPath -Raw -ErrorAction SilentlyContinue
Check 'palette_opened_event' ($events -match 'palette_opened')
Check 'palette_dialog_visible' ($palette -match '切换主题：暗色')
Check 'palette_is_separate_uia_window' ($palette -match 'ControlType\.Window \| name=命令面板') 'Role::Dialog 在 UIA 树里表现为顶层 Window'
Check 'palette_commands_present' ($palette -match '切换主题：暗色' -and $palette -match '界面缩放：150%' -and $palette -match '打开删除确认对话框' -and $palette -match '聚焦快速捕获输入')

Invoke-Element '切换主题：暗色'
Start-Sleep -Milliseconds 400
$dark = Snapshot 'uia-tree-dark.txt'
$events = Get-Content $eventsPath -Raw -ErrorAction SilentlyContinue
Check 'dark_profile_command_event' ($events -match 'command_executed:切换主题：暗色' -and $events -match 'profile_changed:dark scale:1')
Check 'palette_closed_after_command' (-not ($dark -match '切换主题：暗色'))

Invoke-Element '删除…'
$modal = Snapshot 'uia-tree-modal.txt'
$events = Get-Content $eventsPath -Raw -ErrorAction SilentlyContinue
Check 'modal_opened_event' ($events -match 'modal_opened')
Check 'modal_dialog_visible' ($modal -match '删除确认对话框' -and $modal -match 'ControlType\.Button \| name=确认删除' -and $modal -match 'ControlType\.Button \| name=取消')
Check 'modal_is_separate_uia_window' ($modal -match 'ControlType\.Window \| name=删除确认对话框')

Invoke-Element '取消'
$afterCancel = Snapshot 'uia-tree-after-cancel.txt'
$events = Get-Content $eventsPath -Raw -ErrorAction SilentlyContinue
Check 'modal_closed_event' ($events -match 'modal_closed')
Check 'modal_removed_after_cancel' (-not ($afterCancel -match '删除确认对话框'))

$failed = @($results | Where-Object { $_ -like 'FAIL*' })
$results | Set-Content -Encoding utf8 (Join-Path $arenaDir 'uia-summary.txt')
Write-Output ("UIA checks: " + $results.Count + " total, " + $failed.Count + " failed")
if ($failed.Count -gt 0) { exit 1 }
exit 0
