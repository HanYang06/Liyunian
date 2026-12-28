#requires -Version 7.0
# 重跑 gelv/ui 的 release 性能基线（3 遍取 min/avg/max，写 gelv/ui/perf/baseline.json，含冻结预算与历史）
# 或按已冻结预算做回归检查（-Check：不写文件，超预算/退化超阈值/硬约束失败时退出非零）。
# 场景与口径见脚本内 Invoke-Suite / Get-FlatMetrics、docs/notes/2026-12-27/2026-12-27-perf-budget.md 与 gelv/ui/README.md 性能段。
# 用法：pwsh -NoProfile -File gelv/ui/scripts/perf-baseline.ps1 [-SkipBuild] [-Check] [-Passes 3] [-HoldSeconds 8] [-ModeTimeoutSec 120]
# 窗口始终离屏静默（不抢焦点、无任务栏）；每个 perf_baseline 子进程都有超时，脚本结束/失败/超时都会终止
# 本 worktree 的 perf_baseline 进程树，绝不留后台进程或可见窗口。
param(
    [switch]$SkipBuild,
    [switch]$Check,
    [int]$Passes = 3,
    [int]$HoldSeconds = 8,
    [int]$ModeTimeoutSec = 120
)
$ErrorActionPreference = 'Stop'
$uiRoot = Split-Path -Parent $PSScriptRoot
$repoRoot = Split-Path -Parent (Split-Path -Parent $uiRoot)
Set-Location $repoRoot
$env:CARGO_TERM_COLOR = 'never'
# 性能基线窗口必须始终静默离屏：不继承外部 `GELV_VISIBLE_WINDOWS=1`（该变量只用于调试可见测试窗口）。
$env:GELV_VISIBLE_WINDOWS = '0'
$script:perfPids = [System.Collections.Generic.List[int]]::new()
$script:modeTimeoutSec = $ModeTimeoutSec

# 终止一个由本脚本启动的 perf_baseline 进程树（只处理可执行路径等于本 worktree release 示例的进程，
# 避免误杀其它 lane / 其它 worktree 的构建或测试）；先 taskkill /T 连子进程一起终止，再兜底 Stop-Process。
function Stop-PerfProcessTree([int]$ProcessId) {
    if ($ProcessId -le 0) { return }
    $p = Get-Process -Id $ProcessId -ErrorAction SilentlyContinue
    if (-not $p) { return }
    $path = $null
    try { $path = $p.Path } catch {}
    if ($path -and ($path -ne $exe)) { return }
    try { & taskkill.exe /PID $ProcessId /T /F 2>$null | Out-Null } catch {}
    try { Stop-Process -Id $ProcessId -Force -ErrorAction SilentlyContinue } catch {}
}

# 兜底清理：本次启动记录过的 PID + 本 worktree 的 release 示例残留（例如上一次脚本被外部中断后遗留）。
function Stop-AllPerfProcesses {
    foreach ($id in $script:perfPids) { Stop-PerfProcessTree $id }
    Get-Process -Name 'perf_baseline' -ErrorAction SilentlyContinue | ForEach-Object {
        $path = $null
        try { $path = $_.Path } catch {}
        if ($path -and ($path -eq $exe)) { Stop-PerfProcessTree $_.Id }
    }
}

$exe = Join-Path $repoRoot 'target/release/examples/perf_baseline.exe'
try {
if (-not $SkipBuild) {
    Write-Host '>>> cargo build --release -p gelv-ui --example perf_baseline --locked'
    cargo build --release -p gelv-ui --example perf_baseline --locked 2>&1 | Select-Object -Last 4
    if ($LASTEXITCODE -ne 0) { throw 'release 构建失败' }
}
if (-not (Test-Path $exe)) { throw "找不到 $exe（先去掉 -SkipBuild 构建）" }
$outPath = Join-Path $uiRoot 'perf/baseline.json'
$tmp = Join-Path $env:TEMP 'gelv-ui-perf'
New-Item -ItemType Directory -Force -Path $tmp | Out-Null

# 以独立子进程运行一个 mode：带超时（默认 ModeTimeoutSec 秒）、重定向 stdout/stderr、失败/超时/结束都
# 终止进程树；返回最后一行 JSON。性能窗口由示例自身离屏创建，脚本不依赖可见窗口。
function Invoke-Mode([string[]]$arguments, [int]$timeoutSec = 0) {
    if ($timeoutSec -le 0) { $timeoutSec = $script:modeTimeoutSec }
    $id = [guid]::NewGuid().ToString('N')
    $stdoutPath = Join-Path $tmp ("mode-$id.out")
    $stderrPath = Join-Path $tmp ("mode-$id.err")
    $proc = Start-Process -FilePath $exe -ArgumentList $arguments -PassThru -WindowStyle Hidden -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath
    $script:perfPids.Add($proc.Id)
    try {
        if (-not $proc.WaitForExit($timeoutSec * 1000)) {
            Stop-PerfProcessTree $proc.Id
            throw ('perf_baseline 超时（' + $timeoutSec + 's，已终止进程树）: ' + ($arguments -join ' '))
        }
        $proc.Refresh()
        if ($proc.ExitCode -ne 0) {
            $err = Get-Content $stderrPath -Raw -ErrorAction SilentlyContinue
            throw ('perf_baseline 失败（exit ' + $proc.ExitCode + '）: ' + ($arguments -join ' ') + $(if ($err) { ' — ' + $err.Trim() } else { '' }))
        }
        $raw = Get-Content $stdoutPath -Raw -ErrorAction SilentlyContinue
        $out = $raw | Select-Object -Last 1
        if (-not $out) { throw ('perf_baseline 没有输出 JSON: ' + ($arguments -join ' ')) }
        return ($out | ConvertFrom-Json)
    }
    finally {
        if (-not $proc.HasExited) { Stop-PerfProcessTree $proc.Id }
    }
}

# hold 场景：外部每 2s 采样内存，进程超时 = 请求秒数 + 30s 兜底；超时/失败/结束都终止进程树。
function Measure-Hold([string]$scenario, [int]$seconds, [string]$tag) {
    $jsonPath = Join-Path $tmp "hold-$scenario-$tag.json"
    $errPath = Join-Path $tmp "hold-$scenario-$tag.err"
    $timeoutSec = $seconds + 30
    $proc = Start-Process -FilePath $exe -ArgumentList @('--mode','hold','--scenario',$scenario,'--seconds',"$seconds") -PassThru -WindowStyle Hidden -RedirectStandardOutput $jsonPath -RedirectStandardError $errPath
    $script:perfPids.Add($proc.Id)
    try {
        $samples = @()
        foreach ($at in @(2, 4, 6, 8)) {
            Start-Sleep -Seconds 2
            $p = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
            if (-not $p) { break }
            $samples += [ordered]@{
                t_s = $at
                working_set_mb = [math]::Round($p.WorkingSet64 / 1MB, 1)
                private_mb = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
                cpu_s = [math]::Round($p.CPU, 2)
            }
        }
        if (-not $proc.WaitForExit($timeoutSec * 1000)) {
            Stop-PerfProcessTree $proc.Id
            throw ("hold 场景 $scenario 超时（" + $timeoutSec + "s，已终止进程树）")
        }
        $proc.Refresh()
        if ($proc.ExitCode -ne 0) {
            $err = Get-Content $errPath -Raw -ErrorAction SilentlyContinue
            throw ("hold 场景 $scenario 失败（exit " + $proc.ExitCode + "）" + $(if ($err) { ' — ' + $err.Trim() } else { '' }))
        }
        $rawHold = Get-Content $jsonPath -Raw -ErrorAction SilentlyContinue
        if (-not $rawHold) { throw "hold 场景 $scenario 没有输出 JSON" }
        $holdOut = $rawHold | ConvertFrom-Json
        $last = if ($samples.Count -gt 0) { $samples[-1] } else { [ordered]@{ working_set_mb = 0; private_mb = 0 } }
        return [ordered]@{
            scenario = $scenario
            seconds = $seconds
            samples = $samples
            working_set_mb = $last.working_set_mb
            private_mb = $last.private_mb
            frames = $holdOut.frames
            first_frame_ms = $holdOut.first_frame_ms
            idle_frames = if ($holdOut.PSObject.Properties.Name -contains 'idle_frames') { $holdOut.idle_frames } else { $null }
            idle_warmup_frames = if ($holdOut.PSObject.Properties.Name -contains 'idle_warmup_frames') { $holdOut.idle_warmup_frames } else { $null }
            items = $holdOut.items
            body_chars = $holdOut.body_chars
            boxes = if ($holdOut.PSObject.Properties.Name -contains 'boxes') { $holdOut.boxes } else { $null }
        }
    }
    finally {
        if (-not $proc.HasExited) { Stop-PerfProcessTree $proc.Id }
    }
}

# 跑一遍完整场景集（所有 mode 各一个独立进程；startup/startup_view 各 3 次独立进程；内存场景外部采样）。
function Measure-Pass([int]$pass) {
    Write-Host ("--- 第 " + $pass + " 遍")
    Write-Host '>>> startup x3（渲染探针首帧）'
    $startup = @()
    foreach ($i in 1..3) { $startup += (Invoke-Mode @('--mode','startup')) }
    Write-Host '>>> startup_view x3（真实视图首帧稳定）'
    $startupView = @()
    foreach ($i in 1..3) { $startupView += (Invoke-Mode @('--mode','startup_view')) }
    Write-Host '>>> switch / input / typing'
    $switch = Invoke-Mode @('--mode','switch')
    $inputMode = Invoke-Mode @('--mode','input')
    $typing = Invoke-Mode @('--mode','typing')
    Write-Host '>>> typing_view（真实视图 TextInput：空输入/长文档）'
    $typingViewEmpty = Invoke-Mode @('--mode','typing_view','--doc','empty')
    $typingViewLong = Invoke-Mode @('--mode','typing_view','--doc','long')
    Write-Host '>>> scroll / pages / overlay / reflow'
    $scroll = Invoke-Mode @('--mode','scroll')
    $pages = Invoke-Mode @('--mode','pages')
    $overlay = Invoke-Mode @('--mode','overlay')
    $reflow = Invoke-Mode @('--mode','reflow')
    Write-Host '>>> hold idle/heavy/list10k/body（外部采样内存）'
    $holds = [ordered]@{}
    foreach ($scenario in @('idle','heavy','list10k','body')) {
        $holds[$scenario] = Measure-Hold $scenario $HoldSeconds ("p$pass")
    }
    return [ordered]@{ startup = $startup; startup_view = $startupView; switch = $switch; input = $inputMode; typing = $typing; typing_view = [ordered]@{ empty = $typingViewEmpty; long = $typingViewLong }; scroll = $scroll; pages = $pages; overlay = $overlay; reflow = $reflow; holds = $holds }
}

# 把一遍测量压平成指标表（预算/检查/聚合共用同一组名字）。
function Get-FlatMetrics($pass) {
    $m = [ordered]@{}
    $startRuns = @($pass.startup | ForEach-Object { [double]$_.process_to_first_frame_ms })
    $m.startup_avg_ms = ($startRuns | Measure-Object -Average).Average
    $m.startup_max_ms = ($startRuns | Measure-Object -Maximum).Maximum
    $viewRuns = @($pass.startup_view | ForEach-Object { [double]$_.process_to_ready_ms })
    $m.startup_view_avg_ms = ($viewRuns | Measure-Object -Average).Average
    $m.startup_view_max_ms = ($viewRuns | Measure-Object -Maximum).Maximum
    $m.switch_worst_ms = ($pass.switch.cases | ForEach-Object { [double]$_.switch_ms } | Measure-Object -Maximum).Maximum
    $m.input_latency_avg_ms = [double]$pass.input.latency_ms.avg
    $m.input_latency_p95_ms = [double]$pass.input.latency_ms.p95
    $m.input_frame_avg_ms = [double]$pass.input.frame_intervals_ms.avg
    $m.typing_key_avg_ms = [double]$pass.typing.key_latency_ms.avg
    $m.typing_key_p95_ms = [double]$pass.typing.key_latency_ms.p95
    $m.typing_ime_avg_ms = [double]$pass.typing.ime_latency_ms.avg
    $m.typing_replace_avg_ms = [double]$pass.typing.replace_doc_ms.avg
    $m.typing_frame_avg_ms = [double]$pass.typing.frame_intervals_ms.avg
    $m.typing_view_empty_click_ms = [double]$pass.typing_view.empty.click_focus_ms
    $m.typing_view_empty_key_avg_ms = [double]$pass.typing_view.empty.key_latency_ms.avg
    $m.typing_view_empty_key_p95_ms = [double]$pass.typing_view.empty.key_latency_ms.p95
    $m.typing_view_empty_handled_keys = [double]$pass.typing_view.empty.handled_keys
    $m.typing_view_empty_frame_avg_ms = [double]$pass.typing_view.empty.frame_intervals_ms.avg
    $m.typing_view_empty_idle_steady_frames = [double]$pass.typing_view.empty.idle_steady_frames
    $m.typing_view_long_click_ms = [double]$pass.typing_view.long.click_focus_ms
    $m.typing_view_long_key_avg_ms = [double]$pass.typing_view.long.key_latency_ms.avg
    $m.typing_view_long_key_p95_ms = [double]$pass.typing_view.long.key_latency_ms.p95
    $m.typing_view_long_handled_keys = [double]$pass.typing_view.long.handled_keys
    $m.typing_view_long_frame_avg_ms = [double]$pass.typing_view.long.frame_intervals_ms.avg
    $m.typing_view_long_idle_steady_frames = [double]$pass.typing_view.long.idle_steady_frames
    $m.scroll_latency_avg_ms = [double]$pass.scroll.scroll_latency_ms.avg
    $m.scroll_latency_p95_ms = [double]$pass.scroll.scroll_latency_ms.p95
    $m.scroll_frame_avg_ms = [double]$pass.scroll.frame_intervals_ms.avg
    $m.scroll_frame_p95_ms = [double]$pass.scroll.frame_intervals_ms.p95
    $m.scroll_idle_warmup_frames = [double]$pass.scroll.idle_warmup_frames
    $m.scroll_idle_steady_frames = [double]$pass.scroll.idle_steady_frames
    $m.scroll_animation_active_steps_with_frames = [double]$pass.scroll.animation.active_steps_with_frames
    $m.scroll_animation_active_frames = [double]$pass.scroll.animation.active_frames
    $m.scroll_animation_after_done_frames = [double]$pass.scroll.animation.after_done_frames
    $m.scroll_vlist_realized = [double]$pass.scroll.virtual_list_model.realized
    $m.scroll_vlist_bounded = if ($pass.scroll.virtual_list_model.bounded_independent_of_total) { 1.0 } else { 0.0 }
    $m.pages_to_compose_avg_ms = [double]$pass.pages.switch_latency_ms.to_compose.avg
    $m.pages_to_compose_p95_ms = [double]$pass.pages.switch_latency_ms.to_compose.p95
    $m.pages_to_inbox_avg_ms = [double]$pass.pages.switch_latency_ms.to_inbox.avg
    $m.pages_to_inbox_p95_ms = [double]$pass.pages.switch_latency_ms.to_inbox.p95
    $m.pages_frame_inbox_avg_ms = [double]$pass.pages.frame_time_ms.inbox_10k
    $m.pages_frame_compose_avg_ms = [double]$pass.pages.frame_time_ms.compose
    $m.pages_idle_steady_frames = [double]$pass.pages.idle_steady_frames
    $m.overlay_open_avg_ms = [double]$pass.overlay.open_ms.avg
    $m.overlay_open_p95_ms = [double]$pass.overlay.open_ms.p95
    $m.overlay_close_avg_ms = [double]$pass.overlay.close_ms.avg
    $m.overlay_close_p95_ms = [double]$pass.overlay.close_ms.p95
    $m.overlay_idle_steady_frames = [double]$pass.overlay.idle_steady_frames
    $m.reflow_avg_ms = [double]$pass.reflow.layout_ms.avg
    $m.reflow_max_ms = [double]$pass.reflow.layout_ms.max
    $m.memory_idle_ws_mb = [double]$pass.holds.idle.working_set_mb
    $m.memory_heavy_ws_mb = [double]$pass.holds.heavy.working_set_mb
    $m.memory_list10k_ws_mb = [double]$pass.holds.list10k.working_set_mb
    $m.memory_body_ws_mb = [double]$pass.holds.body.working_set_mb
    $m.memory_idle_private_mb = [double]$pass.holds.idle.private_mb
    $m.memory_list10k_private_mb = [double]$pass.holds.list10k.private_mb
    $m.memory_body_private_mb = [double]$pass.holds.body.private_mb
    $m.hold_idle_warmup_frames = if ($null -ne $pass.holds.idle.idle_warmup_frames) { [double]$pass.holds.idle.idle_warmup_frames } else { 0 }
    $m.hold_idle_frames = if ($null -ne $pass.holds.idle.idle_frames) { [double]$pass.holds.idle.idle_frames } else { 0 }
    $m.hold_list10k_idle_frames = if ($null -ne $pass.holds.list10k.idle_frames) { [double]$pass.holds.list10k.idle_frames } else { 0 }
    $m.hold_body_idle_frames = if ($null -ne $pass.holds.body.idle_frames) { [double]$pass.holds.body.idle_frames } else { 0 }
    return $m
}

# 预算冻结表：指标 → [余量因子, 单位, 说明]。max = ceil(3 遍平均基线 × 余量)；退化阈值默认 20%。
$budgetSpec = [ordered]@{
    startup_avg_ms = @(2.0, 'ms', 100, '冷启动探针：进程入口到首次 on_next_frame 的平均（3 遍 × 3 次独立进程）')
    startup_max_ms = @(2.0, 'ms', 100, '冷启动探针单次最坏（3 遍 × 3 次）')
    startup_view_avg_ms = @(2.0, 'ms', 100, '真实视图冷启动到首帧稳定（首个可交互帧，ViewSession 创建墙钟；3 遍 × 3 次）')
    startup_view_max_ms = @(2.0, 'ms', 100, '真实视图冷启动到首帧稳定单次最坏')
    switch_worst_ms = @(2.0, 'ms', 100, '主题/缩放切换最坏用例（7 个 profile×scale 用例的 switch_ms 最大值）')
    input_latency_avg_ms = @(2.0, 'ms', 100, '输入探针派发→下一帧回调延迟平均（20 步：按键/点击/滚轮）')
    input_latency_p95_ms = @(2.0, 'ms', 100, '输入探针延迟 p95')
    input_frame_avg_ms = @(2.0, 'ms', 100, '连续刷新 48 帧的相邻帧回调间隔平均（空场景帧节拍/软件刷新上限约 16.7ms）')
    typing_key_avg_ms = @(2.0, 'ms', 100, '文本输入：按键 a 派发→下一帧平均')
    typing_key_p95_ms = @(2.0, 'ms', 100, '文本输入：按键延迟 p95')
    typing_ime_avg_ms = @(2.0, 'ms', 100, '文本输入：IME 提交步骤派发→下一帧平均（当前运行时 IME 为显式 no-op，仅测输入派发/帧延迟）')
    typing_replace_avg_ms = @(2.0, 'ms', 100, '长中文文档（24,000 字）TextInputState 全量替换 8 次平均')
    typing_frame_avg_ms = @(2.0, 'ms', 100, '文本输入会话连续刷新帧间隔平均')
    typing_view_empty_key_avg_ms = @(2.0, 'ms', 100, '真实视图 TextInput（空输入，click 聚焦后 25 键：a×20+b×5）按键派发→下一帧平均（真实 GPUI 文本输入路径 → on_change → 重建帧）')
    typing_view_empty_key_p95_ms = @(2.0, 'ms', 100, '真实视图 TextInput 空输入按键延迟 p95')
    typing_view_long_key_avg_ms = @(2.5, 'ms', 150, '真实视图 TextInput（2,000 字中文正文起始，29 键含 4 次 backspace）按键派发→下一帧平均（长文档每键重排全文，对并发负载极敏感，余量 2.5×/阈值 150%）')
    typing_view_long_key_p95_ms = @(5.0, 'ms', 400, '真实视图 TextInput 长文档按键延迟 p95（每遍 29 键的尾部分布在并发负载下可到中位基线 4–5×，余量 5×/阈值 400%；固定 runner 后收紧）')
    typing_view_empty_frame_avg_ms = @(2.0, 'ms', 100, '真实视图 TextInput 空输入连续刷新 20 帧帧间隔平均')
    typing_view_long_frame_avg_ms = @(2.0, 'ms', 100, '真实视图 TextInput 长文档连续刷新 20 帧帧间隔平均')
    scroll_latency_avg_ms = @(2.0, 'ms', 100, '10,000 项 VirtualList（固定行高 28dp、overscan 4）滚轮 12 次派发→下一帧平均')
    scroll_latency_p95_ms = @(2.0, 'ms', 100, '10,000 项滚轮延迟 p95')
    scroll_frame_avg_ms = @(2.0, 'ms', 100, '10,000 项 VirtualList 连续刷新 30 帧的相邻帧回调间隔平均（只实现可见±overscan 行，非全量 10k 布局）')
    scroll_frame_p95_ms = @(2.0, 'ms', 100, '10,000 项列表帧间隔 p95')
    pages_to_compose_avg_ms = @(2.0, 'ms', 100, '收件箱 10,000 项 → 撰写页：5 次点击到下一帧的平均（每遍）')
    pages_to_compose_p95_ms = @(2.0, 'ms', 100, '收件箱 10,000 项 → 撰写页：5 次点击延迟 p95（每遍）')
    pages_to_inbox_avg_ms = @(2.0, 'ms', 100, '撰写页 → 收件箱 10,000 项：5 次点击到下一帧的平均（每遍）')
    pages_to_inbox_p95_ms = @(2.0, 'ms', 100, '撰写页 → 收件箱 10,000 项：5 次点击延迟 p95（每遍）')
    pages_frame_inbox_avg_ms = @(2.0, 'ms', 100, '收件箱 10,000 项页连续刷新帧间隔平均')
    pages_frame_compose_avg_ms = @(2.0, 'ms', 100, '撰写页连续刷新帧间隔平均')
    overlay_open_avg_ms = @(2.0, 'ms', 100, 'Popup 触发器点击打开到下一帧（含重建与浮层挂载）：4 轮平均（每遍）')
    overlay_open_p95_ms = @(2.0, 'ms', 100, 'Popup 打开延迟 p95（每遍 4 次样本）')
    overlay_close_avg_ms = @(2.0, 'ms', 100, 'Popup 外部点击关闭到下一帧：4 轮平均（每遍）')
    overlay_close_p95_ms = @(2.0, 'ms', 100, 'Popup 关闭延迟 p95（每遍 4 次样本）')
    reflow_avg_ms = @(2.0, 'ms', 100, '300 个可变高度中文 Text 行在 4 个目标视口的完整重排耗时平均（含文本预排版/布局/场景重建）')
    reflow_max_ms = @(2.0, 'ms', 100, '同上单视口最坏')
    memory_idle_ws_mb = @(1.25, 'MB', 20, '空闲（启动页 200 行，不刷新）驻留 8s 的 WorkingSet64 末次采样')
    memory_heavy_ws_mb = @(1.25, 'MB', 20, '重负载 512 Box 持续每帧重绘 8s 的 WorkingSet64 末次采样')
    memory_list10k_ws_mb = @(1.25, 'MB', 20, '10,000 项 VirtualList 驻留 8s 的 WorkingSet64 末次采样')
    memory_body_ws_mb = @(1.25, 'MB', 20, '24,000 字长中文正文 Text 驻留 8s 的 WorkingSet64 末次采样')
    memory_idle_private_mb = @(1.25, 'MB', 20, '空闲驻留的 PrivateMemorySize64 末次采样')
    memory_list10k_private_mb = @(1.25, 'MB', 20, '10,000 项列表驻留的 PrivateMemorySize64 末次采样')
    memory_body_private_mb = @(1.25, 'MB', 20, '长正文驻留的 PrivateMemorySize64 末次采样')
}

# 硬约束（不设数值预算，必须精确成立）：空闲不持续渲染、活动动画才请求帧、虚拟列表 realized 不随总项数增长。
$hardConstraints = @(
    [ordered]@{ name = 'scroll.idle_steady_frames'; metric = 'scroll_idle_steady_frames'; op = 'le'; value = 3; note = '动画结束并推进 2×2000ms 后的 800ms 空闲窗口渲染帧数 ≤ 3（单次收尾/延迟定时帧可带来 1–2 帧；持续渲染约 10–50 帧/800ms）' }
    [ordered]@{ name = 'pages.idle_steady_frames'; metric = 'pages_idle_steady_frames'; op = 'le'; value = 3; note = '页面切换后 800ms 空闲窗口渲染帧数 ≤ 3（同上）' }
    [ordered]@{ name = 'overlay.idle_steady_frames'; metric = 'overlay_idle_steady_frames'; op = 'le'; value = 3; note = '浮层关闭后 800ms 空闲窗口渲染帧数 ≤ 3（同上）' }
    [ordered]@{ name = 'hold.idle_frames'; metric = 'hold_idle_frames'; op = 'le'; value = 16; note = '空闲驻留 8s 稳态窗口渲染帧数 ≤ 16（≤2 帧/秒；其它 lane 真实窗口测试抢焦点会让本窗口失活/激活产生一次性帧，持续渲染约 60 帧/秒）' }
    [ordered]@{ name = 'hold.list10k_idle_frames'; metric = 'hold_list10k_idle_frames'; op = 'le'; value = 16; note = '10,000 项列表驻留 8s 稳态窗口渲染帧数 ≤ 16（同上）' }
    [ordered]@{ name = 'hold.body_idle_frames'; metric = 'hold_body_idle_frames'; op = 'le'; value = 16; note = '长正文驻留 8s 稳态窗口渲染帧数 ≤ 16（同上）' }
    [ordered]@{ name = 'scroll.animation_active_steps_with_frames'; metric = 'scroll_animation_active_steps_with_frames'; equals = 8; note = '程序化滚动动画活动期 8 个 advance_clock(16ms) 步骤每步都应请求帧（8 步全有帧）' }
    [ordered]@{ name = 'scroll.animation_after_done_frames'; metric = 'scroll_animation_after_done_frames'; op = 'le'; value = 2; note = '动画结束后的 4 个 advance_clock(16ms) 步骤期间渲染帧数 ≤ 2（不请求帧；外部激活最多带来 1–2 帧）' }
    [ordered]@{ name = 'scroll.vlist_bounded_independent_of_total'; metric = 'scroll_vlist_bounded'; equals = 1; note = 'VirtualListState 同视口(1280×600、固定行高 28dp、overscan 4)下 total=10,000 与 total=200 的 realized 数量相同（不随总项数增长）；10k 列表场景本身由 VirtualList 渲染（只实现可见±overscan 行）' }
    [ordered]@{ name = 'typing_view.empty_handled_keys'; metric = 'typing_view_empty_handled_keys'; equals = 25; note = '真实视图 TextInput 空输入：25 个按键步骤都应由真实文本输入路径处理' }
    [ordered]@{ name = 'typing_view.long_handled_keys'; metric = 'typing_view_long_handled_keys'; equals = 29; note = '真实视图 TextInput 长文档：29 个按键步骤（含 4 次 backspace）都应由真实文本输入路径处理' }
    [ordered]@{ name = 'typing_view.empty_idle_steady_frames'; metric = 'typing_view_empty_idle_steady_frames'; op = 'le'; value = 3; note = '空输入键入后 800ms 空闲窗口渲染帧数 ≤ 3' }
    [ordered]@{ name = 'typing_view.long_idle_steady_frames'; metric = 'typing_view_long_idle_steady_frames'; op = 'le'; value = 3; note = '长文档键入后 800ms 空闲窗口渲染帧数 ≤ 3' }
)

$rustVersion = (& rustc --version | Out-String).Trim()
$commit = (& git rev-parse --short HEAD | Out-String).Trim()
$cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name)
$machine = [ordered]@{
    os = [System.Environment]::OSVersion.VersionString
    cpu = $cpu
    logical_cores = [Environment]::ProcessorCount
    display_scale_note = '真实显示 125%（窗口 scale_factor=1.25）；有效 UiScale=1.0 通过应用缩放 0.8 得到，窗口逻辑视口 1280×800 = 1600×1000dp'
}
$integrate = (& git merge-base HEAD integrate 2>$null | Out-String).Trim()
if (-not $integrate) { $integrate = 'unknown' }
$integrate = $integrate.Substring(0, [Math]::Min(7, $integrate.Length))
$integrateTip = (& git rev-parse --short integrate 2>$null | Out-String).Trim()
$snapshotNote = ("integrate " + $integrate + " 快照（已合入：m4-runtime-interaction / m4-scroll-wiring / m4-overlays-wiring-b / m4-overlays-content / m4-image-leaf / m4-runtime-uia / m5-icon-wiring / m5-image-component / m5-batch1..3 / m5-batch4 / m5-batch3b VirtualList 组件壳与运行时惰性实现·回收 / m4-text-wiring-view2 文本输入运行时挂载与 IME 接线 / m4-dev-infra 静默测试窗口与开发治理脚本等）；10,000 项列表用 VirtualList（固定行高 28dp、overscan 4、只实现可见±overscan 行），可变高度重排用 300 个中文 Text 行；真实中文输入法/组字仍为人工门禁（InputStep::Ime* 为显式 no-op）")

$existing = $null
if (Test-Path $outPath) { $existing = Get-Content $outPath -Raw | ConvertFrom-Json }

if ($Check) {
    if (-not $existing -or -not $existing.budget -or $existing.budget.status -ne 'frozen') { throw 'baseline.json 没有冻结预算（budget.status != frozen），先运行不带 -Check 的基线测量' }
    $budget = $existing.budget
    Write-Host ('>>> 回归检查（' + $Passes + ' 遍测量取中位数 vs 冻结预算；startup/startup_view 每遍各 3 次独立进程）')
    $checkPasses = @()
    for ($p = 1; $p -le $Passes; $p++) { $checkPasses += (Measure-Pass $p) }
    $flatPasses = @($checkPasses | ForEach-Object { Get-FlatMetrics $_ })
    $flatMedian = [ordered]@{}
    foreach ($name in $flatPasses[0].Keys) {
        $vals = @($flatPasses | ForEach-Object { [double]$_[ $name ] })
        $sorted = @($vals | Sort-Object)
        $mid = [math]::Floor(($sorted.Count - 1) / 2)
        $flatMedian[$name] = if ($sorted.Count % 2 -eq 1) { $sorted[[int]$mid] } else { ($sorted[[int]$mid] + $sorted[[int]$mid + 1]) / 2.0 }
    }
    $failures = @()
    $rows = @()
    foreach ($prop in $budget.metrics.PSObject.Properties) {
        $name = $prop.Name
        $spec = $prop.Value
        if (-not $flatMedian.Contains($name)) { continue }
        $current = [double]$flatMedian[$name]
        $baseline = [double]$spec.baseline
        $max = [double]$spec.max
        $threshold = [double]$spec.threshold_pct
        $regression = if ($baseline -gt 0) { (($current - $baseline) / $baseline * 100.0) } else { 0.0 }
        $status = 'ok'
        if ($current -gt $max) { $status = 'FAIL(>max)' }
        elseif ($baseline -gt 0 -and $current -gt $baseline * (1.0 + $threshold / 100.0)) { $status = ('FAIL(>baseline+' + $threshold + '%)') }
        if ($status -ne 'ok') { $failures += ($name + ': current(median)=' + [math]::Round($current, 2) + ' baseline=' + $baseline + ' max=' + $max + ' regression=' + [math]::Round($regression, 1) + '%') }
        $rows += [pscustomobject]@{ metric = $name; current = [math]::Round($current, 2); baseline = $baseline; max = $max; regression_pct = [math]::Round($regression, 1); status = $status }
    }
    foreach ($hc in $budget.hard_constraints) {
        foreach ($flat in $flatPasses) {
            $current = [double]$flat[$hc.metric]
            $hasOp = $hc.PSObject.Properties.Name -contains 'op'
            $op = if ($hasOp) { [string]$hc.op } else { 'eq' }
            $value = if ($hasOp) { [double]$hc.value } else { [double]$hc.equals }
            $ok = if ($op -eq 'le') { $current -le $value } else { $current -eq $value }
            if (-not $ok) { $failures += ('硬约束失败 ' + $hc.name + ': 期望 ' + $op + ' ' + $value + '，实际 ' + $current + '（' + $hc.note + '；任一遍不满足即失败）') }
        }
    }
    $rows | Format-Table -AutoSize | Out-String | Write-Host
    if ($failures.Count -gt 0) {
        Write-Host ('性能预算检查失败（' + $failures.Count + ' 项）:')
        $failures | ForEach-Object { Write-Host ('  - ' + $_) }
        exit 1
    }
    Write-Host ('性能预算检查通过：' + $rows.Count + ' 项指标（' + $Passes + ' 遍中位数）均在预算内且未超退化阈值，硬约束 ' + $budget.hard_constraints.Count + ' 项每遍成立（基线 ' + $budget.frozen_on + '，提交 ' + $budget.measured_commit + '）')
    exit 0
}

# ---- 基线测量：跑 $Passes 遍并聚合 ----
$passResults = @()
for ($p = 1; $p -le $Passes; $p++) { $passResults += (Measure-Pass $p) }
$flatList = @($passResults | ForEach-Object { Get-FlatMetrics $_ })
$metricNames = @($flatList[0].Keys)
$aggregate = [ordered]@{}
foreach ($name in $metricNames) {
    $values = @($flatList | ForEach-Object { [double]$_[ $name ] })
    $sorted = @($values | Sort-Object)
    $mid = [math]::Floor(($sorted.Count - 1) / 2)
    $median = if ($sorted.Count % 2 -eq 1) { $sorted[[int]$mid] } else { ($sorted[[int]$mid] + $sorted[[int]$mid + 1]) / 2.0 }
    $aggregate[$name] = [ordered]@{
        runs = @($values | ForEach-Object { [math]::Round($_, 2) })
        min = [math]::Round($sorted[0], 2)
        avg = [math]::Round(($values | Measure-Object -Average).Average, 2)
        median = [math]::Round($median, 2)
        max = [math]::Round($sorted[-1], 2)
    }
}
function Agg([string]$name) { return $aggregate[$name] }

# 汇总各场景（附静态信息与说明；单值指标用 Agg 的 min/avg/max）。
$startupRuns = @($passResults | ForEach-Object { $_.startup } | ForEach-Object { [math]::Round([double]$_.process_to_first_frame_ms, 1) })
$startupSorted = @($startupRuns | Sort-Object)
$startupHot = @($startupRuns | Select-Object -Skip 1)
$startupHotSorted = @($startupHot | Sort-Object)
$viewRuns = @($passResults | ForEach-Object { $_.startup_view } | ForEach-Object { [math]::Round([double]$_.process_to_ready_ms, 1) })
$viewSorted = @($viewRuns | Sort-Object)
$viewHot = @($viewRuns | Select-Object -Skip 1)
$viewHotSorted = @($viewHot | Sort-Object)
$caseNames = @($passResults[0].switch.cases | ForEach-Object { $_.name })
$switchCases = @()
foreach ($caseName in $caseNames) {
    $vals = @($passResults | ForEach-Object { $c = $_.switch.cases | Where-Object { $_.name -eq $caseName }; [math]::Round([double]$c.switch_ms, 2) })
    $switchCases += [ordered]@{ name = $caseName; runs = $vals; min = ($vals | Measure-Object -Minimum).Minimum; avg = [math]::Round(($vals | Measure-Object -Average).Average, 2); max = ($vals | Measure-Object -Maximum).Maximum }
}
$reflowRawCases = $passResults[0].reflow.cases
$reflowCases = @()
for ($i = 0; $i -lt $reflowRawCases.Count; $i++) {
    $vp = @($reflowRawCases[$i].viewport)
    $vals = @($passResults | ForEach-Object { [math]::Round([double]$_.reflow.cases[$i].layout_ms, 2) })
    $sortedVals = @($vals | Sort-Object)
    $midVals = [math]::Floor(($sortedVals.Count - 1) / 2)
    $medianVal = if ($sortedVals.Count % 2 -eq 1) { $sortedVals[[int]$midVals] } else { ($sortedVals[[int]$midVals] + $sortedVals[[int]$midVals + 1]) / 2.0 }
    $reflowCases += [ordered]@{ viewport = $vp; runs = $vals; min = ($vals | Measure-Object -Minimum).Minimum; avg = [math]::Round(($vals | Measure-Object -Average).Average, 2); median = [math]::Round($medianVal, 2); max = ($vals | Measure-Object -Maximum).Maximum }
}
$memory = [ordered]@{}
foreach ($scenario in @('idle','heavy','list10k','body')) {
    $ws = @($passResults | ForEach-Object { [double]$_.holds[$scenario].working_set_mb })
    $pv = @($passResults | ForEach-Object { [double]$_.holds[$scenario].private_mb })
    $wsSorted = @($ws | Sort-Object)
    $pvSorted = @($pv | Sort-Object)
    $lastHold = $passResults[-1].holds[$scenario]
    $memory[$scenario] = [ordered]@{
        working_set_mb = [ordered]@{ runs = $ws; min = $wsSorted[0]; avg = [math]::Round(($ws | Measure-Object -Average).Average, 1); max = $wsSorted[-1] }
        private_mb = [ordered]@{ runs = $pv; min = $pvSorted[0]; avg = [math]::Round(($pv | Measure-Object -Average).Average, 1); max = $pvSorted[-1] }
        samples_last_pass = $lastHold.samples
        frames_last_pass = $lastHold.frames
        idle_frames_last_pass = $lastHold.idle_frames
        first_frame_ms_last_pass = [math]::Round([double]$lastHold.first_frame_ms, 1)
    }
}

# 冻结预算：指标表 + 硬约束 + 说明。
$budgetMetrics = [ordered]@{}
$baseDate = (Get-Date).ToString('yyyy-MM-dd')
foreach ($name in $budgetSpec.Keys) {
    $spec = $budgetSpec[$name]
    $headroom = [double]$spec[0]
    $unit = $spec[1]
    $threshold = [double]$spec[2]
    $note = $spec[3]
    $agg = $aggregate[$name]
    if (-not $agg) { continue }
    $max = [math]::Ceiling([double]$agg.median * $headroom * 100.0) / 100.0
    $budgetMetrics[$name] = [ordered]@{
        baseline = $agg.median
        max = $max
        threshold_pct = $threshold
        headroom_factor = $headroom
        unit = $unit
        note = $note
    }
}
$budget = [ordered]@{
    status = 'frozen'
    frozen_on = $baseDate
    measured_on = $baseDate
    measured_commit = $commit
    machine_cpu = $cpu
    profile = 'release'
    regression_threshold_pct = 50
    memory_regression_threshold_pct = 20
    rule = '预算 baseline = 基线 3 遍实测的中位数（抗单遍噪声）；max = ceil(中位基线 × 余量因子)（时间类 2.0、内存类 1.25）。每个 -Check 在同机 release 构建上重测（默认 3 遍取中位数；startup/startup_view 每遍各 3 次独立进程；-Passes 1 可快速检查但噪声大）：任一指标 current(median) > max 或 current > baseline × (1 + threshold_pct/100) 即失败（退出非零）；退化阈值：时间类指标 100%（相对基线 2×；对单遍噪声留足余量，固定 runner 后可收紧）、内存类指标 20%；硬约束项每一遍都必须满足：空闲/动画结束后稳态窗口渲染帧数 ≤ 3（800ms 窗口；hold 8s 窗口 ≤ 16，即 ≤2 帧/秒；延迟定时/收尾帧可带来 1–2 帧，持续渲染约 10–60 帧/秒）、动画活动期 8 步全部有帧、hold 稳态空闲 ≤2 帧/秒、VirtualList realized 不随总项数增长、typing_view 按键全部 handled。本机非固定 CI runner、并发构建/省电模式会带来噪声，故以中位数与余量定预算；改预算须重新测量并更新本配置与记录。'
    metrics = $budgetMetrics
    hard_constraints = $hardConstraints
    notes = '性能预算冻结（M5 前，task-71）：release 构建、真实窗口（1280×800 逻辑视口、系统缩放 125%、有效 UiScale=1.0 → 1600×1000dp）。本机非固定 CI runner（同机同省电模式对比才有意义）；debug 数据不用于定预算。度量口径：时间类预算指标多为「每遍的分布统计（avg/p95）」再取 3 遍中位数作 baseline；单样本指标（页面切换、浮层开关、switch 用例、reflow 视口）取 3 遍中位数；内存取外部采样末次（8s）的 3 遍中位数。typing_view（真实视图 TextInput，§21 文本接线已合入 integrate）：空输入 25 键 / 2,000 字中文正文 29 键逐键派发→下一帧延迟与帧时间；InputStep::Ime* 仍为显式 no-op，真实中文输入法/组字仍是人工门禁，typing 模式里 24,000 字 TextInputState 全量替换只是模型侧代价。hold 场景的 idle_frames 为 warmup 500ms 之后的 8s 稳态空闲窗口帧数（首帧后的窗口激活/一次性收尾帧单列 idle_warmup_frames）。10,000 项列表场景（scroll 的滚轮/帧时间/动画、pages 的收件箱页、hold list10k 的内存）用 VirtualList<u32, _>（固定行高 28dp、overscan 4、只实现可见±overscan 行）；VirtualListState 纯模型 realized 在 total=10,000 与 total=200 下相同作为硬约束，渲染层同受 scroll/pages 帧时间预算约束。'
}

# 历史：保留已有 baseline 文档（含旧首轮）到 history，不删历史。
$history = @()
if ($existing) {
    if ($existing.PSObject.Properties.Name -contains 'history' -and $existing.history) { $history = @($existing.history) }
    $previous = $existing | Select-Object * -ExcludeProperty history
    $history += $previous
}

$baseline = [ordered]@{
    schema = 'gelv.ui.perf-baseline'
    schema_version = 2
    measured_on = $baseDate
    profile = 'release'
    rust = $rustVersion
    commit = $commit
    machine = $machine
    build = [ordered]@{ command = 'cargo build --release -p gelv-ui --example perf_baseline --locked'; profile = 'release'; features = @('test-support（经 dev-dependency 自引用启用，仅示例/测试）'); rustflags = if ($env:RUSTFLAGS) { $env:RUSTFLAGS } else { $null } }
    scale = [ordered]@{ ui_scale = 1.0; system_scale = 1.25; viewport_logical = @(1280, 800); viewport_dp = @(1600, 1000) }
    snapshot = [ordered]@{ integrate = $integrate; integrate_tip_at_measure = $integrateTip; note = $snapshotNote }
    dataset = [ordered]@{ seed = 0x5EED20261227; list_items = 10000; row_height_dp = 28; startup_items = 200; body_chars = 24000; reflow_items = 300; reflow_viewports = @(@(1600,1000), @(1024,768), @(800,600), @(1600,1000)) }
    passes = $Passes
    metrics = $aggregate
    startup_ms = [ordered]@{ runs = $startupRuns; min = $startupSorted[0]; avg = [math]::Round(($startupRuns | Measure-Object -Average).Average, 1); max = $startupSorted[-1]; first_run_ms = $startupRuns[0]; hot_runs = $startupHot; hot_min = $startupHotSorted[0]; hot_avg = [math]::Round(($startupHot | Measure-Object -Average).Average, 1); hot_max = $startupHotSorted[-1]; note = '冷启动：进程 main 入口（解析参数前）到首次 on_next_frame 回调；3 遍 × 3 次独立进程 = 9 次，未清系统文件缓存（首次运行含 OS 文件缓存冷读）。热启动单列：排除首个进程（first_run_ms）后其余 8 次运行 hot_runs/hot_min/hot_avg/hot_max' }
    startup_view_ms = [ordered]@{ runs = $viewRuns; min = $viewSorted[0]; avg = [math]::Round(($viewRuns | Measure-Object -Average).Average, 1); max = $viewSorted[-1]; first_run_ms = $viewRuns[0]; hot_runs = $viewHot; hot_min = $viewHotSorted[0]; hot_avg = [math]::Round(($viewHot | Measure-Object -Average).Average, 1); hot_max = $viewHotSorted[-1]; note = '真实视图冷启动：进程 main 入口到 ViewSession 首帧稳定（首个可交互帧：启动页含标题/2 按钮/200 行 ScrollArea）；3 遍 × 3 次独立进程 = 9 次。热启动单列：排除首个进程后其余 8 次 hot_runs/hot_avg（OS 文件缓存预热后）' }
    switch_ms = [ordered]@{ runs_per_case = $Passes; cases = $switchCases; worst_avg_ms = $aggregate['switch_worst_ms'].avg; note = '主题/缩放切换：render_cases 改根视图主题+UiScale 到下一帧（不含截图读回）；含 4 profile + 有效 UiScale 1.0/1.25/1.5/2.0' }
    input = [ordered]@{ steps = 25; latency_ms = [ordered]@{ avg = $aggregate['input_latency_avg_ms']; p95 = $aggregate['input_latency_p95_ms'] }; frame_intervals_ms = [ordered]@{ avg = $aggregate['input_frame_avg_ms'] }; note = '输入探针（UiRoot：10 按键 a + 5 点击 + 5 滚轮）：派发到下一帧回调延迟；帧节拍为连续刷新 48 帧的相邻帧间隔（空场景≈16.7ms 软件刷新节拍）' }
    typing = [ordered]@{ keys = 20; ime_steps = 4; doc_chars = 24000; key_latency_ms = [ordered]@{ avg = $aggregate['typing_key_avg_ms']; p95 = $aggregate['typing_key_p95_ms'] }; ime_latency_ms = [ordered]@{ avg = $aggregate['typing_ime_avg_ms'] }; replace_doc_ms = [ordered]@{ avg = $aggregate['typing_replace_avg_ms'] }; frame_intervals_ms = [ordered]@{ avg = $aggregate['typing_frame_avg_ms'] }; note = '输入探针 20 按键 + 4 IME 提交（IME 当前为显式 no-op，只测派发/帧延迟）+ TextInputState::replace_text_with_history 全量替换 24,000 字正文 8 次（非逐字键入；TextInput 运行时节点未接线，真实 IME 与逐字编辑延迟待接线后补测）' }
    scroll = [ordered]@{ widget = 'VirtualList<u32, _>'; items = 10000; row_height_dp = 28; content_height_dp = 280000; scroll_latency_ms = [ordered]@{ avg = $aggregate['scroll_latency_avg_ms']; p95 = $aggregate['scroll_latency_p95_ms'] }; frame_intervals_ms = [ordered]@{ avg = $aggregate['scroll_frame_avg_ms']; p95 = $aggregate['scroll_frame_p95_ms'] }; idle = [ordered]@{ warmup_frames = $aggregate['scroll_idle_warmup_frames']; steady_frames = $aggregate['scroll_idle_steady_frames'] }; animation = [ordered]@{ active_steps_with_frames = $aggregate['scroll_animation_active_steps_with_frames']; active_frames = $aggregate['scroll_animation_active_frames']; after_done_frames = $aggregate['scroll_animation_after_done_frames'] }; virtual_list_model = [ordered]@{ total_items = 10000; realized = $aggregate['scroll_vlist_realized']; small_total = 200; bounded_independent_of_total = ($aggregate['scroll_vlist_bounded'].avg -eq 1) }; note = '10,000 项 VirtualList<u32, _>（固定行高 28dp、overscan 4，只实现可见±overscan 行；键=索引）：12×滚轮 600dp 延迟 + 连续刷新 30 帧帧时间 + idle:300ms/warmup + idle:800ms/steady + 程序化滚动动画（send + 8×advance 16ms + 2×advance 2000ms + 4×advance 16ms）+ idle 300/800ms；VirtualListState 模型 realized 用同视口(1280×600, 固定行高 28dp, overscan 4) 对 total=10,000 与 total=200 对比' }
    pages = [ordered]@{ clicks_per_direction = 5; switch_latency_ms = [ordered]@{ to_compose = [ordered]@{ avg = $aggregate['pages_to_compose_avg_ms']; p95 = $aggregate['pages_to_compose_p95_ms'] }; to_inbox = [ordered]@{ avg = $aggregate['pages_to_inbox_avg_ms']; p95 = $aggregate['pages_to_inbox_p95_ms'] } }; frame_time_ms = [ordered]@{ inbox_10k = $aggregate['pages_frame_inbox_avg_ms']; compose = $aggregate['pages_frame_compose_avg_ms'] }; idle_steady_frames = $aggregate['pages_idle_steady_frames'].avg; note = '顶部 48dp 标签条（两个 96×48 按钮）+ 页 0 10,000 项 VirtualList / 页 1 撰写表单：4 轮 撰写@(164,24)↔收件箱@(60,24) 点击 + 末尾各一次 = 每方向 5 次样本（每遍），到下一帧；帧时间为收件箱/撰写页各连续刷新 20 帧平均；idle:300ms/800ms' }
    overlay = [ordered]@{ rounds = 4; open_ms = [ordered]@{ avg = $aggregate['overlay_open_avg_ms']; p95 = $aggregate['overlay_open_p95_ms'] }; close_ms = [ordered]@{ avg = $aggregate['overlay_close_avg_ms']; p95 = $aggregate['overlay_close_p95_ms'] }; idle_steady_frames = $aggregate['overlay_idle_steady_frames'].avg; note = 'Popup（触发者 64×32@(16,0)、内容 96×64、Bottom/Start）：4 轮 [click (32,16) 打开 → advance 16ms×2 + 500ms → click 外部 (800,500) 关闭 → advance 16ms×2 + 500ms]（每方向 4 次样本），每遍测 20 帧帧时间与 idle 300/800ms；该快照打开/关闭过渡的 advance 步不发帧（handled=false）' }
    reflow = [ordered]@{ items = 300; variable_height = $true; layout_ms = [ordered]@{ avg = $aggregate['reflow_avg_ms']; max = $aggregate['reflow_max_ms'] }; cases = $reflowCases; note = '300 个 2..14 词的可变长度中文 Text 行（行高随宽度折行变化）；每个目标视口做一次完整重排（求值/文本预排版/布局/场景重建，不绘制），随后刷新恢复真实窗口视口；视口为 dp' }
    typing_view = [ordered]@{ empty = [ordered]@{ initial_chars = 0; handled_keys = $aggregate['typing_view_empty_handled_keys'].avg; click_focus_ms = [ordered]@{ avg = $aggregate['typing_view_empty_click_ms'].avg }; key_latency_ms = [ordered]@{ avg = $aggregate['typing_view_empty_key_avg_ms']; p95 = $aggregate['typing_view_empty_key_p95_ms'] }; frame_intervals_ms = [ordered]@{ avg = $aggregate['typing_view_empty_frame_avg_ms'] }; idle_steady_frames = $aggregate['typing_view_empty_idle_steady_frames'].avg }; long = [ordered]@{ initial_chars = 2000; handled_keys = $aggregate['typing_view_long_handled_keys'].avg; click_focus_ms = [ordered]@{ avg = $aggregate['typing_view_long_click_ms'].avg }; key_latency_ms = [ordered]@{ avg = $aggregate['typing_view_long_key_avg_ms']; p95 = $aggregate['typing_view_long_key_p95_ms'] }; frame_intervals_ms = [ordered]@{ avg = $aggregate['typing_view_long_frame_avg_ms'] }; idle_steady_frames = $aggregate['typing_view_long_idle_steady_frames'].avg }; note = '真实视图 TextInput（§21 文本接线已合入 integrate）：click@(400,40) 聚焦 → 20×a + 5×b（长文档再加 4×backspace）逐键经真实 GPUI 文本输入路径（EntityInputHandler）→ on_change → 重建帧；每键测派发→下一帧；空输入 25 键 / 2,000 字中文正文 29 键；连续刷新 20 帧帧时间；idle 300/800ms。IME 组合输入/真实中文输入法仍是人工门禁（InputStep::Ime* 在运行时为显式 no-op）' }
    memory_mb = $memory
    budget = $budget
    history = $history
    notes = 'schema_version 2：新增 startup_view_ms（含热启动单列 first_run_ms/hot_*）/ typing / typing_view / scroll / pages / overlay / reflow 场景、metrics 聚合表（每指标 runs/min/avg/max）、dataset/scale/build/snapshot 元数据、budget（冻结预算+硬约束）与 history（旧 baseline 文档整体保留）。内存由 PowerShell 外部采样 WorkingSet64/PrivateMemorySize64/CPU（每 2s 一次到 8s，取末次）；first_frame_ms_last_pass 为 hold 进程内首帧稳定墙钟（仅参考，非正式预算指标）。原有 startup_ms/switch_ms/input/memory_mb 字段保留并扩到 3 遍聚合。'
}
New-Item -ItemType Directory -Force -Path (Split-Path -Parent $outPath) | Out-Null
$baseline | ConvertTo-Json -Depth 12 | Set-Content -Encoding utf8 $outPath
Write-Host ''
Write-Host ('已写入 ' + $outPath)
Write-Host ('启动到首帧 ms: ' + ($startupRuns -join ' / ') + '  avg=' + $baseline.startup_ms.avg + '；真实视图首帧稳定 avg=' + $baseline.startup_view_ms.avg)
Write-Host ('主题/缩放切换最坏 avg=' + $baseline.switch_ms.worst_avg_ms + ' ms；输入延迟 avg=' + $aggregate['input_latency_avg_ms'].avg + ' p95=' + $aggregate['input_latency_p95_ms'].avg + ' ms')
Write-Host ('10k 滚动延迟 avg=' + $aggregate['scroll_latency_avg_ms'].avg + ' ms；帧时间 avg=' + $aggregate['scroll_frame_avg_ms'].avg + ' ms；空闲稳态帧=' + $aggregate['scroll_idle_steady_frames'].avg + '；动画结束帧=' + $aggregate['scroll_animation_after_done_frames'].avg)
Write-Host ('页面切换 to_compose avg=' + $aggregate['pages_to_compose_avg_ms'].avg + ' / to_inbox avg=' + $aggregate['pages_to_inbox_avg_ms'].avg + ' ms；浮层 open avg=' + $aggregate['overlay_open_avg_ms'].avg + ' / close avg=' + $aggregate['overlay_close_avg_ms'].avg + ' ms')
Write-Host ('重排 avg=' + $aggregate['reflow_avg_ms'].avg + ' max=' + $aggregate['reflow_max_ms'].avg + ' ms；内存 idle WS=' + $aggregate['memory_idle_ws_mb'].avg + ' / heavy=' + $aggregate['memory_heavy_ws_mb'].avg + ' / list10k=' + $aggregate['memory_list10k_ws_mb'].avg + ' / body=' + $aggregate['memory_body_ws_mb'].avg + ' MB')
Write-Host ('预算已冻结：' + $budgetMetrics.Count + ' 项指标 + ' + $hardConstraints.Count + ' 项硬约束；检查：pwsh -NoProfile -File gelv/ui/scripts/perf-baseline.ps1 -SkipBuild -Check')
}
finally {
    Stop-AllPerfProcesses
}
