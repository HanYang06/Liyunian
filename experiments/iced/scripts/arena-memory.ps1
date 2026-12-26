# Arena 内存探针：启动真实 iced arena 窗口（idle / heavy），读取进程内存并写 analysis/memory.json。
# 运行：pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/arena-memory.ps1

$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$exe = (Resolve-Path 'target\debug\arena.exe').Path
$results = @()

foreach ($scenario in @('idle', 'heavy')) {
    $out = Join-Path (Get-Location) "evidence\arena\logs\memory-$scenario.stdout.txt"
    $err = Join-Path (Get-Location) "evidence\arena\logs\memory-$scenario.stderr.txt"
    Remove-Item $out, $err -ErrorAction SilentlyContinue
    $process = Start-Process -FilePath $exe -ArgumentList @('--mode', 'stay', '--scenario', $scenario, '--seconds', '40') -PassThru -RedirectStandardOutput $out -RedirectStandardError $err

    $deadline = (Get-Date).AddSeconds(30)
    $ready = $false
    while ((Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 300
        if (Test-Path $out) {
            $content = Get-Content $out -Raw -ErrorAction SilentlyContinue
            if ($content -match 'ARENA_READY') { $ready = $true; break }
        }
        if ($process.HasExited) { break }
    }
    Start-Sleep -Seconds 3
    $proc = Get-Process -Id $process.Id -ErrorAction SilentlyContinue
    if ($proc) {
        $results += [pscustomobject]@{
            scenario = $scenario
            ready = $ready
            pid = $process.Id
            working_set_mb = [math]::Round($proc.WorkingSet64 / 1MB, 1)
            private_mb = [math]::Round($proc.PrivateMemorySize64 / 1MB, 1)
            paged_mb = [math]::Round($proc.PagedMemorySize64 / 1MB, 1)
            cpu_seconds = [math]::Round($proc.CPU, 2)
        }
        $proc.Kill()
    } else {
        $results += [pscustomobject]@{ scenario = $scenario; ready = $ready; pid = $process.Id; error = 'process exited before measurement' }
    }
    Start-Sleep -Milliseconds 600
    Write-Output "--- $scenario stdout ---"
    Get-Content $out -ErrorAction SilentlyContinue | Select-Object -First 6
    Write-Output "--- $scenario stderr ---"
    Get-Content $err -ErrorAction SilentlyContinue | Select-Object -First 6
}

$report = [pscustomobject]@{
    mode = 'memory'
    note = '真实窗口（iced 0.14 wgpu 窗口 + tiny-skia 编译；系统 DPI 1.0 的窗口 1200x800）；idle = 主工作区顶部；heavy = 收件箱跳到第 9000 项附近。只测进程工作集/私有内存，不含 GPU 专用显存。'
    scenarios = $results
}
$json = $report | ConvertTo-Json -Depth 5
$json | Set-Content -Path 'evidence\arena\analysis\memory.json' -Encoding UTF8
Write-Output $json
