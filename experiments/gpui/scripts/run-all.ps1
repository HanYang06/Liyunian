#requires -Version 7.0
# 一键重跑 GPUI 0.3.0 预检：程序化探针、真实窗口截图、确定性比较与 UIA 冒烟。
# 用法：pwsh -NoProfile -File scripts/run-all.ps1 [-SkipBuild] [-SkipUia]
# 注意：visual / live_app 会短暂弹出真实窗口（每个约 1-25 秒），属于预检预期行为。
param([switch]$SkipBuild, [switch]$SkipUia)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$env:CARGO_TERM_COLOR = 'never'
if (Test-Path (Join-Path $root '.cargo-home')) { $env:CARGO_HOME = Join-Path $root '.cargo-home' }
$logDir = Join-Path $root 'evidence/logs'
$analysisDir = Join-Path $root 'evidence/analysis'
$shotDir = Join-Path $root 'evidence/screenshots'
foreach ($d in @($logDir, $analysisDir, $shotDir)) { New-Item -ItemType Directory -Force -Path $d | Out-Null }

function Invoke-Cargo([string]$name, [string[]]$rest) {
    Write-Host ">>> $name"
    $log = Join-Path $logDir "run-$name.log"
    & cargo @rest 2>&1 | Tee-Object -FilePath $log | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "$name 失败 (exit $LASTEXITCODE)，见 $log" }
}
function Read-Json([string]$relative) {
    return Get-Content (Join-Path $root $relative) -Raw | ConvertFrom-Json
}

$results = [ordered]@{}
function Record([string]$name, [bool]$pass, [string]$note = '') {
    $results[$name] = @{ pass = $pass; note = $note }
    $tag = if ($pass) { 'PASS' } else { 'FAIL' }
    Write-Host ("[{0}] {1} {2}" -f $tag, $name, $note)
}

# 字体指纹
$fontHash = (Get-FileHash 'C:/Windows/Fonts/NotoSansSC-VF.ttf' -Algorithm SHA256).Hash.ToLower()
Set-Content -Encoding utf8 (Join-Path $analysisDir 'font-sha256.txt') "NotoSansSC-VF.ttf sha256=$fontHash"

if (-not $SkipBuild) { Invoke-Cargo 'build-all' @('build', '--bins', '--offline') }

# ---- 探针（确定性逻辑） ----
Invoke-Cargo 'probe-text-run1' @('run', '-q', '--bin', 'probe', '--offline', '--', 'text')
Copy-Item (Join-Path $analysisDir 'text-probe.json') (Join-Path $analysisDir 'text-probe.run1.json') -Force
Invoke-Cargo 'probe-text-run2' @('run', '-q', '--bin', 'probe', '--offline', '--', 'text')
Copy-Item (Join-Path $analysisDir 'text-probe.json') (Join-Path $analysisDir 'text-probe.run2.json') -Force
Invoke-Cargo 'probe-anim' @('run', '-q', '--bin', 'probe', '--offline', '--', 'anim')
Invoke-Cargo 'probe-layout' @('run', '-q', '--bin', 'probe', '--offline', '--', 'layout')
Invoke-Cargo 'probe-overlay' @('run', '-q', '--bin', 'probe', '--offline', '--', 'overlay')
Invoke-Cargo 'probe-list' @('run', '-q', '--bin', 'probe', '--offline', '--', 'list')
Invoke-Cargo 'input-probe' @('run', '-q', '--bin', 'input_probe', '--offline')

# ---- 截图（真实 Windows 窗口 + D3D11 render_to_image） ----
Invoke-Cargo 'visual-text-run1' @('run', '-q', '--bin', 'visual', '--offline', '--', 'text')
Copy-Item (Join-Path $shotDir 'text.png') (Join-Path $shotDir 'text.run1.png') -Force
Invoke-Cargo 'visual-text-run2' @('run', '-q', '--bin', 'visual', '--offline', '--', 'text')
Invoke-Cargo 'visual-shadow-run1' @('run', '-q', '--bin', 'visual', '--offline', '--', 'shadow')
Copy-Item (Join-Path $shotDir 'shadow.png') (Join-Path $shotDir 'shadow.run1.png') -Force
Invoke-Cargo 'visual-shadow-run2' @('run', '-q', '--bin', 'visual', '--offline', '--', 'shadow')
Invoke-Cargo 'visual-overlay' @('run', '-q', '--bin', 'visual', '--offline', '--', 'overlay')
Invoke-Cargo 'visual-list' @('run', '-q', '--bin', 'visual', '--offline', '--', 'list')
Invoke-Cargo 'visual-dpi' @('run', '-q', '--bin', 'visual', '--offline', '--', 'dpi')

# ---- 确定性哈希比较 ----
$det = @()
foreach ($pair in @(
    @('probe-text-json', 'evidence/analysis/text-probe.run1.json', 'evidence/analysis/text-probe.run2.json'),
    @('text-png', 'evidence/screenshots/text.run1.png', 'evidence/screenshots/text.png'),
    @('shadow-png', 'evidence/screenshots/shadow.run1.png', 'evidence/screenshots/shadow.png')
)) {
    $h1 = (Get-FileHash (Join-Path $root $pair[1]) -Algorithm SHA256).Hash.ToLower()
    $h2 = (Get-FileHash (Join-Path $root $pair[2]) -Algorithm SHA256).Hash.ToLower()
    $equal = $h1 -eq $h2
    $det += "$($pair[0]): run1=$h1 run2=$h2 equal=$equal"
    Record "determinism.$($pair[0])" $equal "$h1 == $h2"
}
$det | Set-Content -Encoding utf8 (Join-Path $analysisDir 'determinism.txt')

# ---- JSON 断言汇总 ----
$t = Read-Json 'evidence/analysis/text-probe.json'
Record 'text.repeat_shape_equal' ([bool]$t.repeat_shape_equal)
Record 'text.all_wrapped_lines_within_width' ([bool]$t.all_wrapped_lines_within_width)
Record 'text.explicit_fallback_uses_noto_sans_sc' ([bool](($t.cases | Where-Object { $_.name -eq 'explicit_fallback_segoe_ui' }).result.runs | Where-Object { $_.family -eq 'Noto Sans SC' }))
Record 'text.noto_primary_single_family' ([bool](($t.cases | Where-Object { $_.name -eq 'noto_primary_mixed' }).result.runs | Where-Object { $_.family -ne 'Noto Sans SC' } | Measure-Object).Count -eq 0)
$a = Read-Json 'evidence/analysis/anim-probe.json'
Record 'anim.timer_not_fired_before_deadline' (-not [bool]$a.clock.timer_fired_after_0ms -and -not [bool]$a.clock.timer_fired_after_300ms)
Record 'anim.timer_fired_after_deadline' ([bool]$a.clock.timer_fired_after_500ms)
Record 'anim.delta_0_25_at_250ms' ([math]::Abs([double]$a.animation_oneshot.delta_at_250ms - 0.25) -lt 0.001)
Record 'anim.delta_0_75_at_750ms' ([math]::Abs([double]$a.animation_oneshot.delta_at_750ms - 0.75) -lt 0.001)
Record 'anim.delta_1_0_at_1150ms' ([math]::Abs([double]$a.animation_oneshot.delta_at_1150ms - 1.0) -lt 0.001)
Record 'anim.reduce_motion_oneshot_end_state' ([double]$a.reduce_motion_oneshot.initial_deltas[0] -eq 1.0 -and [int]$a.reduce_motion_oneshot.frames_requested_after_simulate_next_frame -eq 0)
Record 'anim.reduce_motion_repeat_start_state' ([double]$a.reduce_motion_repeat.initial_deltas[0] -eq 0.0 -and [int]$a.reduce_motion_repeat.frames_requested_after_simulate_next_frame -eq 0)
$l = Read-Json 'evidence/analysis/layout-probe.json'
foreach ($c in $l.checks) { Record "layout.$($c.name)" ([bool]$c.pass) }
Record 'layout.scale_simulation_all' ([bool](($l.scale_simulation | Where-Object { -not ($_.scale_applied -and $_.logical_box_unchanged) } | Measure-Object).Count -eq 0))
$o = Read-Json 'evidence/analysis/overlay-probe.json'
foreach ($c in $o.checks) { Record "overlay.$($c.name)" ([bool]$c.pass) }
$lp = Read-Json 'evidence/analysis/list-probe.json'
foreach ($c in $lp.checks) { Record "list.$($c.name)" ([bool]$c.pass) }
$vl = Read-Json 'evidence/analysis/list.json'
foreach ($c in $vl.checks) { Record "visual-list.$($c.name)" ([bool]$c.pass) }
$vt = Read-Json 'evidence/analysis/text.json'
foreach ($c in $vt.analysis.checks) { Record "visual-text.$($c.name)" ([bool]$c.pass) }
$vo = Read-Json 'evidence/analysis/overlay.json'
foreach ($c in $vo.analysis.checks) { Record "visual-overlay.$($c.name)" ([bool]$c.pass) }
$vs = Read-Json 'evidence/analysis/shadow.json'
foreach ($c in $vs.analysis.checks) {
    if ($c.name -eq 'rounded_clip_cuts_child_corners') {
        # GPUI 0.3.0 的 clip mask 只有矩形（ContentMask { bounds }），圆角裁剪子内容不成立；这是预检要报告的缺口。
        Record 'visual-shadow.rounded_clip_cuts_child_corners' ([bool]$c.pass) '已知缺口：GPUI 0.3.0 不按圆角裁剪子内容（预期 pass=false）'
    } else {
        Record "visual-shadow.$($c.name)" ([bool]$c.pass)
    }
}
$vd = Read-Json 'evidence/analysis/dpi.json'
Record 'dpi.all_steps_pass' ([bool]$vd.all_steps_pass)

# ---- UIA 冒烟（真实窗口 + Windows UI Automation 客户端） ----
if (-not $SkipUia) {
    $exe = Join-Path $root 'target/debug/live_app.exe'
    if (-not (Test-Path $exe)) { Invoke-Cargo 'build-live-app' @('build', '--bin', 'live_app', '--offline') }
    $app = Start-Process -FilePath $exe -ArgumentList '18' -PassThru
    Start-Sleep -Seconds 3
    pwsh -NoProfile -File (Join-Path $PSScriptRoot 'uia-inspect.ps1') 2>&1 | Tee-Object -FilePath (Join-Path $logDir 'run-uia-inspect.log') | Out-Null
    $app.WaitForExit(30000) | Out-Null
    $events = if (Test-Path (Join-Path $logDir 'live-app-events.log')) { Get-Content (Join-Path $logDir 'live-app-events.log') -Raw } else { '' }
    $treeAfter = if (Test-Path (Join-Path $logDir 'uia-tree-after.txt')) { Get-Content (Join-Path $logDir 'uia-tree-after.txt') -Raw } else { '' }
    Record 'uia.window_exposed' ($treeAfter -match 'GPUI UIA Probe')
    Record 'uia.invoke_changed_name' ($treeAfter -match 'Counter: 1')
    Record 'uia.invoke_reached_gpui_handler' ($events -match 'click counter -> 1')
    Record 'uia.toggle_pattern_worked' ($treeAfter -match 'ToggleState=On' -and $events -match 'toggle enabled -> true')
    Record 'uia.list_and_heading_present' ($treeAfter -match 'ControlType.List \| name=Tasks' -and $treeAfter -match 'ControlType.Text \| name=格律 GPUI 预检')
}

# 汇总
$summary = @()
$unexpectedFailures = @()
foreach ($key in $results.Keys) {
    $r = $results[$key]
    $line = "{0}  {1}  {2}" -f ($(if ($r.pass) { 'PASS' } else { 'FAIL' })), $key, $r.note
    $summary += $line
    if (-not $r.pass -and $key -ne 'visual-shadow.rounded_clip_cuts_child_corners') { $unexpectedFailures += $key }
}
$summary | Set-Content -Encoding utf8 (Join-Path $analysisDir 'summary.txt')
Write-Host ''
Write-Host '========== SUMMARY =========='
$summary | ForEach-Object { Write-Host $_ }
if ($unexpectedFailures.Count -gt 0) {
    Write-Host ("未预期的失败项: " + ($unexpectedFailures -join ', '))
    exit 1
}
Write-Host '所有预期检查通过（其中 visual-shadow.rounded_clip_cuts_child_corners 为已记录的 GPUI 缺口，预期失败）。'
exit 0
