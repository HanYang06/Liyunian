# 格律开发治理入口（Windows PowerShell 5.1 / PowerShell 7 兼容）。
#
# 用法示例（从任意目录运行；脚本路径按仓库根写）：
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -Run "cargo test -p gelv-ui --test runtime_window --locked" -Lane runtime-core -Task task-76 -Label runtime_window
#   ... -List | -Clean | -CleanStale [-ProcessStaleMinutes 30]      # 仓库 cargo/rustc/测试进程治理
#   ... -Lock -Lane runtime-core -Task task-76 -Purpose "merge x"   # 取合并锁 .git/integrate.lock（只做短临界区）
#   ... -Unlock -Lane runtime-core                                   # 释放合并锁
#   ... -LockStatus | -CleanStaleLock [-StaleMinutes 10]             # 查看/清理陈旧锁（合并锁 + 构建锁）
#
# -Run 默认自动获取构建锁 .git/gelv-build.lock（串行化构建/测试），并把默认 CARGO_BUILD_JOBS=4、
# 子进程 BelowNormal 优先级（-NormalPriority 关闭）、可选 -SharedTarget（CARGO_TARGET_DIR=.git/gelv-shared-target）、
# 完整 stdout/stderr 与头部/尾部落盘到日志根（默认 D:/Project/Liyunian-logs）。
# 退出码：子进程原样退出码；-TimeoutSec 超时杀进程树返回 124；构建锁/合并锁等待超时返回 75；
# -Unlock 被其他持有者拒绝返回 4；参数组合错误返回 64。
[CmdletBinding()]
param(
    [string]$Run = '',
    [int]$Jobs = 0,
    [string]$Lane = '',
    [string]$Task = '',
    [string]$Label = '',
    [int]$TimeoutSec = 0,
    [switch]$List,
    [switch]$Clean,
    [switch]$CleanStale,
    [int]$StaleMinutes = 10,
    [int]$ProcessStaleMinutes = 30,
    [switch]$Lock,
    [switch]$Unlock,
    [switch]$LockStatus,
    [switch]$CleanStaleLock,
    [string]$Purpose = '',
    [int]$LockTimeoutSec = 0,
    [switch]$Force,
    [switch]$SharedTarget,
    [switch]$NormalPriority,
    [switch]$NoBuildLock,
    [switch]$Quiet
)
$ErrorActionPreference = 'Stop'
try { [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false) } catch { }
. (Join-Path $PSScriptRoot 'gelv-common.ps1')

if (-not $Lane) { if ($env:GELV_LANE) { $Lane = $env:GELV_LANE } else { $Lane = 'local' } }
if (-not $Task) { if ($env:GELV_TASK) { $Task = $env:GELV_TASK } else { $Task = 'none' } }

function Show-GelvDevUsage {
    Write-Host 'gelv-dev.ps1 - repository dev governance (build lock / merge lock / processes / logged runs)'
    Write-Host '  -Run "<command>" [-Lane L] [-Task T] [-Label X] [-Jobs N] [-TimeoutSec S] [-SharedTarget] [-NormalPriority] [-NoBuildLock] [-Quiet]'
    Write-Host '  -List | -Clean | -CleanStale [-ProcessStaleMinutes 30]'
    Write-Host '  -Lock | -Unlock | -LockStatus | -CleanStaleLock [-Lane L] [-Task T] [-Purpose P] [-LockTimeoutSec S] [-StaleMinutes 10] [-Force]'
    Write-Host '  merge lock: .git/integrate.lock ; build lock: .git/gelv-build.lock ; logs: D:/Project/Liyunian-logs (GELV_LOG_DIR overrides)'
}

$actions = New-Object System.Collections.ArrayList
if ($Run) { [void]$actions.Add('run') }
if ($List) { [void]$actions.Add('list') }
if ($Clean) { [void]$actions.Add('clean') }
if ($CleanStale) { [void]$actions.Add('clean-stale') }
if ($Lock) { [void]$actions.Add('lock') }
if ($Unlock) { [void]$actions.Add('unlock') }
if ($LockStatus) { [void]$actions.Add('lock-status') }
if ($CleanStaleLock) { [void]$actions.Add('clean-stale-lock') }
if ($actions.Count -eq 0) { Show-GelvDevUsage; exit 0 }
if ($actions.Count -gt 1) { Write-Host ('[gelv] choose exactly one action; got: ' + ($actions -join ', ')); exit 64 }
$action = [string]$actions[0]

# ---------------- 合并锁 ----------------
if ($action -eq 'lock') {
    $wait = if ($LockTimeoutSec -gt 0) { $LockTimeoutSec } else { 60 }
    $callerPid = Get-GelvCallerOwnerPid -ProcessId $PID
    # 注意：PowerShell 变量不区分大小写，不能把结果存进 $lock（与 [switch]$Lock 参数同名，会触发 SwitchParameter 转换错误）。
    $lockResult = Enter-GelvLock -LockPath (Get-GelvMergeLockPath) -Lane $Lane -Task $Task -Purpose $Purpose -TimeoutSec $wait -StaleMinutes $StaleMinutes -OwnerPid $callerPid
    if (-not $lockResult.acquired) {
        Write-Host ('[gelv] merge lock busy after ' + $lockResult.waited_seconds + 's: ' + (Format-GelvLockStatusLine -Label 'merge_lock' -LockPath (Get-GelvMergeLockPath) -StaleMinutes $StaleMinutes))
        exit 75
    }
    Write-Host ('[gelv] merge lock acquired: path=' + $lockResult.path + ' token=' + $lockResult.token + ' owner_pid=' + $callerPid + ' waited_sec=' + $lockResult.waited_seconds)
    Write-Host '[gelv] critical section only: confirm main worktree clean/on integrate, git merge --no-ff, then -Unlock (or -Unlock -Force on conflict after git merge --abort). Never build while holding it.'
    exit 0
}
if ($action -eq 'lock-status') {
    Write-Host (Format-GelvLockStatusLine -Label 'merge_lock' -LockPath (Get-GelvMergeLockPath) -StaleMinutes $StaleMinutes)
    Write-Host (Format-GelvLockStatusLine -Label 'build_lock' -LockPath (Get-GelvBuildLockPath) -StaleMinutes $StaleMinutes)
    exit 0
}
if ($action -eq 'clean-stale-lock') {
    foreach ($pair in @(@('merge_lock', (Get-GelvMergeLockPath)), @('build_lock', (Get-GelvBuildLockPath)))) {
        $label = [string]$pair[0]
        $path = [string]$pair[1]
        $res = Clear-GelvStaleLock -LockPath $path -StaleMinutes $StaleMinutes
        if ($res.reason -eq 'absent') { Write-Host ('[gelv] ' + $label + ': absent (' + $path + ')') }
        elseif ($res.removed) { Write-Host ('[gelv] ' + $label + ': removed stale lock (' + $res.reason + ') ' + $path) }
        elseif ($res.reason -eq 'not_stale') { Write-Host ('[gelv] ' + $label + ': not stale, kept: ' + (Format-GelvLockStatusLine -Label $label -LockPath $path -StaleMinutes $StaleMinutes)) }
        else { Write-Host ('[gelv] ' + $label + ': stale (' + $res.reason + ') but could not be removed: ' + $path) }
    }
    exit 0
}
if ($action -eq 'unlock') {
    $path = Get-GelvMergeLockPath
    if (-not (Test-Path -LiteralPath $path)) { Write-Host '[gelv] no merge lock held'; exit 0 }
    $status = Get-GelvLockStatus -LockPath $path -StaleMinutes $StaleMinutes
    $callerPid = Get-GelvCallerOwnerPid -ProcessId $PID
    $allowed = [bool]$Force
    if (-not $allowed) {
        if (-not $status.owner_alive) { $allowed = $true }
        elseif ($status.owner_pid -eq $callerPid -or $status.owner_pid -eq $PID) { $allowed = $true }
        elseif ($Lane -and $status.owner.Contains('lane') -and $status.owner['lane'] -eq $Lane) { $allowed = $true }
    }
    if (-not $allowed) {
        Write-Host ('[gelv] refusing to unlock: ' + (Format-GelvLockStatusLine -Label 'merge_lock' -LockPath $path -StaleMinutes $StaleMinutes))
        Write-Host '[gelv] pass matching -Lane, or -Force only after confirming the owner is gone/finished.'
        exit 4
    }
    Remove-Item -LiteralPath $path -Recurse -Force
    Write-Host ('[gelv] merge lock released: ' + $path)
    exit 0
}

# ---------------- 进程治理 ----------------
if ($action -eq 'list' -or $action -eq 'clean' -or $action -eq 'clean-stale') {
    $procs = @(Get-GelvGovernedProcesses)
    if ($action -eq 'list') {
        if ($procs.Count -eq 0) { Write-Host '[gelv] no matching repository processes'; exit 0 }
        Write-Host ('{0,-7} {1,-16} {2,7} {3,7} {4,-14} {5}' -f 'PID', 'NAME', 'PPID', 'AGE_MIN', 'MATCHED_BY', 'COMMAND')
        foreach ($p in ($procs | Sort-Object ProcessId)) { Write-Host (Format-GelvProcessRow -Process $p) }
        Write-Host ('[gelv] total=' + $procs.Count)
        exit 0
    }
    $targets = @()
    if ($action -eq 'clean') { $targets = $procs }
    else { $targets = @($procs | Where-Object { $_.AgeMinutes -ge $ProcessStaleMinutes -or -not $_.ParentAlive }) }
    if ($targets.Count -eq 0) { Write-Host ('[gelv] no matching repository processes to stop (scanned=' + $procs.Count + ')'); exit 0 }
    $stopped = 0
    foreach ($p in ($targets | Sort-Object ProcessId)) {
        $ok = Stop-GelvProcessTree -ProcessId $p.ProcessId
        if ($ok) { $stopped++ }
        Write-Host (('[gelv] ' + $(if ($ok) { 'killed' } else { 'kill-failed' }) + ' pid=' + $p.ProcessId + ' name=' + $p.Name + ' age=' + $p.AgeMinutes + 'min parent_alive=' + $p.ParentAlive + ' matched=' + $p.MatchedBy))
    }
    Write-Host ('[gelv] stopped=' + $stopped + ' of ' + $targets.Count + ' (scanned=' + $procs.Count + ')')
    exit 0
}

# ---------------- 受治理运行 ----------------
if ($action -eq 'run') {
    $code = Start-GelvRun -CommandText $Run -Cwd (Get-Location).Path -Lane $Lane -Task $Task -Label $Label -Jobs $Jobs -TimeoutSec $TimeoutSec -SharedTarget:$SharedTarget -NormalPriority:$NormalPriority -NoBuildLock:$NoBuildLock -LockTimeoutSec $LockTimeoutSec -StaleMinutes $StaleMinutes -Quiet:$Quiet
    exit ([int]$code)
}
Show-GelvDevUsage
exit 64