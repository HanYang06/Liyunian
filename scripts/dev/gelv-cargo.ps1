# 格律 cargo 包装（Windows PowerShell 5.1 / PowerShell 7 兼容）：把 cargo 参数原样交给 gelv-dev 的受治理运行。
#
# 本脚本故意没有 param 块：所有参数原样进入 $args，避免 cargo 的 -p/--test/-j 等被 PowerShell 参数绑定吞掉。
# 以 -Gelv 开头的参数由包装器消费，其余全部原样传给 cargo：
#   -GelvLane <lane>          lane 标签（默认 GELV_LANE 或 local）
#   -GelvTask <task>          task 标签（默认 GELV_TASK 或 none）
#   -GelvLabel <label>        运行标签（默认 cargo）
#   -GelvJobs <n>             并发度（默认取 GELV_JOBS / CARGO_BUILD_JOBS / 4）
#   -GelvTimeoutSec <s>       超时秒数，超时杀进程树返回 124（默认 0 = 不限时）
#   -GelvLockTimeoutSec <s>   构建锁等待超时（默认 900）
#   -GelvStaleMinutes <n>     陈旧构建锁判定分钟数（默认 10）
#   -GelvSharedTarget         使用共享 target（.git/gelv-shared-target）
#   -GelvNormalPriority       子进程保持 Normal 优先级（默认 BelowNormal）
#   -GelvNoBuildLock          不取构建锁（只记日志/进程治理）
#   -GelvQuiet                不把子进程输出实时转发到控制台（仍完整落盘）
# 示例（工作目录必须是仓库或 worktree 根，或直接 cargo 的 --manifest-path）：
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-cargo.ps1 -GelvLane runtime-core -GelvTask task-76 test -p gelv-ui --test runtime_window --locked
# 退出码同 gelv-dev.ps1（子进程原样退出码；超时 124；锁等待超时 75）。
$ErrorActionPreference = 'Stop'
try { [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false) } catch { }
. (Join-Path $PSScriptRoot 'gelv-common.ps1')

$lane = if ($env:GELV_LANE) { $env:GELV_LANE } else { 'local' }
$task = if ($env:GELV_TASK) { $env:GELV_TASK } else { 'none' }
$label = 'cargo'
$jobs = 0
$timeoutSec = 0
$lockTimeoutSec = 0
$staleMinutes = 10
$shared = $false
$normal = $false
$noLock = $false
$quiet = $false
$cargoArgs = New-Object System.Collections.ArrayList
$i = 0
while ($i -lt $args.Count) {
    $a = [string]$args[$i]
    switch -Exact ($a) {
        '-GelvLane' { $i++; if ($i -lt $args.Count) { $lane = [string]$args[$i] }; break }
        '-GelvTask' { $i++; if ($i -lt $args.Count) { $task = [string]$args[$i] }; break }
        '-GelvLabel' { $i++; if ($i -lt $args.Count) { $label = [string]$args[$i] }; break }
        '-GelvJobs' { $i++; if ($i -lt $args.Count) { $jobs = [int]$args[$i] }; break }
        '-GelvTimeoutSec' { $i++; if ($i -lt $args.Count) { $timeoutSec = [int]$args[$i] }; break }
        '-GelvLockTimeoutSec' { $i++; if ($i -lt $args.Count) { $lockTimeoutSec = [int]$args[$i] }; break }
        '-GelvStaleMinutes' { $i++; if ($i -lt $args.Count) { $staleMinutes = [int]$args[$i] }; break }
        '-GelvSharedTarget' { $shared = $true; break }
        '-GelvNormalPriority' { $normal = $true; break }
        '-GelvNoBuildLock' { $noLock = $true; break }
        '-GelvQuiet' { $quiet = $true; break }
        default { [void]$cargoArgs.Add($a); break }
    }
    $i++
}
if ($cargoArgs.Count -eq 0) {
    Write-Host 'usage: gelv-cargo.ps1 [-GelvLane L] [-GelvTask T] [-GelvLabel X] [-GelvJobs N] [-GelvTimeoutSec S] [-GelvLockTimeoutSec S] [-GelvStaleMinutes N] [-GelvSharedTarget] [-GelvNormalPriority] [-GelvNoBuildLock] [-GelvQuiet] <cargo args...>'
    exit 64
}
$code = Start-GelvRun -FilePath 'cargo' -Arguments ([string[]]$cargoArgs.ToArray()) -Cwd (Get-Location).Path -Lane $lane -Task $task -Label $label -Jobs $jobs -TimeoutSec $timeoutSec -SharedTarget:$shared -NormalPriority:$normal -NoBuildLock:$noLock -LockTimeoutSec $lockTimeoutSec -StaleMinutes $staleMinutes -Quiet:$quiet
exit ([int]$code)