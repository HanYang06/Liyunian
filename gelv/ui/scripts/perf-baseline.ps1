#requires -Version 7.0
# 重跑 gelv/ui 的 release 性能基线：启动到首帧（3 次独立进程）、主题/缩放切换、输入延迟与帧节拍、
# 空闲与重负载（512 个 Box 持续重绘）的内存。会短暂弹出真实窗口。
# 用法：pwsh -NoProfile -File gelv/ui/scripts/perf-baseline.ps1 [-SkipBuild]
param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
$uiRoot = Split-Path -Parent $PSScriptRoot
$repoRoot = Split-Path -Parent (Split-Path -Parent $uiRoot)
Set-Location $repoRoot
$env:CARGO_TERM_COLOR = 'never'
$exe = Join-Path $repoRoot 'target/release/examples/perf_baseline.exe'
if (-not $SkipBuild) {
    Write-Host '>>> cargo build --release -p gelv-ui --example perf_baseline'
    cargo build --release -p gelv-ui --example perf_baseline 2>&1 | Select-Object -Last 6
    if ($LASTEXITCODE -ne 0) { throw 'release 构建失败' }
}
if (-not (Test-Path $exe)) { throw "找不到 $exe（先去掉 -SkipBuild 构建）" }

function Invoke-Mode([string[]]$arguments) {
    $out = & $exe @arguments 2>$null | Select-Object -Last 1
    if ($LASTEXITCODE -ne 0) { throw ("perf_baseline 失败: " + ($arguments -join ' ')) }
    return ($out | ConvertFrom-Json)
}

Write-Host '>>> startup x3'
$startups = @()
foreach ($i in 1..3) { $startups += (Invoke-Mode @('--mode','startup')).process_to_first_frame_ms }
Write-Host '>>> switch'
$switch = Invoke-Mode @('--mode','switch')
Write-Host '>>> input'
$input = Invoke-Mode @('--mode','input')

$memory = @{}
foreach ($scenario in @('idle', 'heavy')) {
    Write-Host ">>> hold $scenario"
    $proc = Start-Process -FilePath $exe -ArgumentList @('--mode','hold','--scenario',$scenario,'--seconds','8') -PassThru -RedirectStandardOutput (Join-Path $env:TEMP "gelv-ui-hold-$scenario.json")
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
    $proc.WaitForExit(30000) | Out-Null
    $holdOut = Get-Content (Join-Path $env:TEMP "gelv-ui-hold-$scenario.json") -Raw -ErrorAction SilentlyContinue | ConvertFrom-Json
    $memory[$scenario] = [ordered]@{ samples = $samples; frames = $holdOut.frames; first_frame_ms = $holdOut.first_frame_ms }
}

$runs = @()
foreach ($value in $startups) {
    $runs += [math]::Round([double]$value, 1)
}
$sorted = @($runs | Sort-Object)
$baseline = [ordered]@{
    schema = 'gelv.ui.perf-baseline'
    schema_version = 1
    measured_on = '2026-12-26'
    profile = 'release'
    rust = (& rustc --version | Out-String).Trim()
    commit = (& git rev-parse --short HEAD | Out-String).Trim()
    machine = [ordered]@{
        os = [System.Environment]::OSVersion.VersionString
        cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name)
        logical_cores = [Environment]::ProcessorCount
        display_scale_note = '真实显示 125%（窗口 scale_factor=1.25）；有效 UiScale=1.0 通过应用缩放 0.8 得到'
    }
    startup_ms = [ordered]@{
        runs = $runs
        min = $sorted[0]
        avg = [math]::Round(($runs | Measure-Object -Average).Average, 1)
        max = $sorted[-1]
        note = '进程 main 入口（解析参数前）到首次 on_next_frame 回调；未清系统文件缓存；不含主题 prepare 之外的额外预热'
    }
    switch_ms = $switch
    input = $input
    memory_mb = $memory
    scene_notes = '本切片原语只有 Box：空闲=一张卡片；重负载=512 个 Box 叠加并持续每帧重绘 8 秒；内存由 PowerShell 外部采样 WorkingSet64/PrivateMemorySize64'
    budget = [ordered]@{ status = 'pending'; note = '按任务约定，正式预算配置待原语更完整后由 lead 按本基线实测冻结；M5 前冻结' }
}
$outPath = Join-Path $uiRoot 'perf/baseline.json'
New-Item -ItemType Directory -Force -Path (Split-Path -Parent $outPath) | Out-Null
$baseline | ConvertTo-Json -Depth 8 | Set-Content -Encoding utf8 $outPath
Write-Host ''
Write-Host ('已写入 ' + $outPath)
Write-Host ('启动到首帧 ms: ' + ($runs -join ' / ') + '  avg=' + $baseline.startup_ms.avg)
Write-Host ('输入延迟 avg=' + [math]::Round($input.latency_ms.avg, 2) + ' ms  p95=' + [math]::Round($input.latency_ms.p95, 2) + ' ms；帧节拍 avg=' + [math]::Round($input.frame_intervals_ms.avg, 2) + ' ms')
Write-Host ('内存 idle WS=' + $memory.idle.samples[-1].working_set_mb + ' MB / heavy WS=' + $memory.heavy.samples[-1].working_set_mb + ' MB；heavy frames=' + $memory.heavy.frames)
