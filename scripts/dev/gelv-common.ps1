# 格律开发治理公共库（Windows PowerShell 5.1 / PowerShell 7 兼容）。
#
# 由 scripts/dev 下的入口脚本点源（dot-source）；lane 也可以在自己的 PowerShell 脚本里点源后直接
# 调用构建锁/合并锁函数，把锁的获取与释放放进同一个 try/finally：
#   . scripts/dev/gelv-common.ps1
#   $lock = Enter-GelvMergeLock -Lane runtime-core -Task task-76 -Purpose 'merge silent windows'
#   try { git -C D:/Project/Liyunian merge --no-ff task/m4-dev-infra -m 'merge: ...' }
#   finally { Exit-GelvMergeLock -Token $lock.Token }
#
# 约定：
# - 构建锁 .git/gelv-build.lock：串行化 Cargo 构建/测试等重负载命令；gelv-dev.ps1 -Run 与
#   gelv-cargo.ps1 自动获取并在命令结束后释放。
# - 合并锁 .git/integrate.lock：串行化对 integrate 的短临界区（确认 + git merge --no-ff），
#   与构建锁分离；持锁只做短临界区，冲突时 abort 并立即释放锁。
# - 两种锁都是目录（New-Item -ItemType Directory 原子创建），目录内 owner.txt 记录
#   lane/task/pid/locker_pid/time/purpose/token；pid 是持有锁的调用方进程（CLI -Lock 记录父进程，
#   即等待 -Lock 命令返回后仍存活的 shell/agent 进程），用于存活性判定。
# - 控制台输出一律英文 ASCII，避免 Windows 控制台代码页问题；注释中文。

$ErrorActionPreference = 'Continue'

# 仓库根：scripts/dev 位于仓库根下两层；可用 GELV_REPO_ROOT 覆盖。
function Get-GelvRepoRoot {
    if (-not [string]::IsNullOrWhiteSpace($env:GELV_REPO_ROOT)) {
        return (Resolve-Path -LiteralPath $env:GELV_REPO_ROOT).Path
    }
    return (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
}

# git 公共目录（主工作树的 .git；所有 worktree 共享，锁与共享 target 都放这里）。
function Get-GelvGitCommonDir {
    param([string]$RepoRoot = (Get-GelvRepoRoot))
    $raw = & git -C $RepoRoot rev-parse --git-common-dir 2>$null | Select-Object -First 1
    if (-not $raw) { throw ('git rev-parse --git-common-dir failed in ' + $RepoRoot) }
    $raw = ([string]$raw).Trim()
    if (-not [System.IO.Path]::IsPathRooted($raw)) {
        Push-Location $RepoRoot
        try { $raw = (Resolve-Path -LiteralPath $raw).Path } finally { Pop-Location }
    }
    return [System.IO.Path]::GetFullPath($raw)
}

# 主工作树根（.git 的父目录；日志根与仓库进程匹配都以它为基准）。
function Get-GelvMainWorktreeRoot {
    param([string]$RepoRoot = (Get-GelvRepoRoot))
    return (Split-Path -Parent (Get-GelvGitCommonDir -RepoRoot $RepoRoot))
}

# 日志根：默认 <主工作树根>-logs（D:/Project/Liyunian-logs），可用 GELV_LOG_DIR 覆盖。
function Get-GelvLogRoot {
    if (-not [string]::IsNullOrWhiteSpace($env:GELV_LOG_DIR)) {
        return [System.IO.Path]::GetFullPath($env:GELV_LOG_DIR)
    }
    return ((Get-GelvMainWorktreeRoot) + '-logs')
}

function Get-GelvBuildLockPath {
    return (Join-Path (Get-GelvGitCommonDir) 'gelv-build.lock')
}

function Get-GelvMergeLockPath {
    return (Join-Path (Get-GelvGitCommonDir) 'integrate.lock')
}

function Get-GelvProcessRegistryDir {
    return (Join-Path (Get-GelvGitCommonDir) 'gelv-processes')
}

# 文件名/运行标签清洗：只保留字母数字与 _.-，避免路径注入与过长运行名。
function ConvertTo-GelvFileToken {
    param([string]$Value, [string]$Fallback = 'none')
    if ([string]::IsNullOrWhiteSpace($Value)) { return $Fallback }
    $clean = ($Value.Trim() -replace '[^A-Za-z0-9_.-]', '-')
    $clean = ($clean -replace '-{2,}', '-').Trim('-')
    if ($clean.Length -gt 48) { $clean = $clean.Substring(0, 48) }
    if (-not $clean) { return $Fallback }
    return $clean
}

# 输出一行 [gelv] 前缀消息（控制台）；不写入日志文件的头部/尾部由 Start-GelvRun 负责。
function Write-GelvNote {
    param([string]$Message)
    Write-Host ('[gelv] ' + $Message)
}

# ---------------- 进程查询 ----------------

function Get-GelvProcessInfo {
    param([int]$ProcessId)
    if ($ProcessId -le 0) { return $null }
    try {
        return (Get-CimInstance Win32_Process -Filter ('ProcessId=' + $ProcessId) -ErrorAction Stop | Select-Object -First 1)
    } catch {
        return $null
    }
}

function Get-GelvParentProcessId {
    param([int]$ProcessId = $PID)
    $info = Get-GelvProcessInfo -ProcessId $ProcessId
    if ($null -eq $info) { return 0 }
    return [int]$info.ParentProcessId
}

# CLI -Lock 记录的持有者 PID：取调用方父进程的父进程（一次性工具 shell 之外仍存活的会话/终端进程：
# DSH harness 的 node 进程或交互式终端宿主），这样分两次命令 -Lock / -Unlock 时锁不会因外层 shell 退出
# 立刻被判陈旧；锁龄超过 StaleMinutes 或该进程退出仍会判陈旧。父进程缺失时退回父进程或当前进程。
function Get-GelvCallerOwnerPid {
    param([int]$ProcessId = $PID)
    $parent = Get-GelvParentProcessId -ProcessId $ProcessId
    if ($parent -le 0) { return $ProcessId }
    $grand = Get-GelvParentProcessId -ProcessId $parent
    if ($grand -le 0) { return $parent }
    return $grand
}

function Test-GelvProcessAlive {
    param([int]$ProcessId)
    if ($ProcessId -le 0) { return $false }
    return ($null -ne (Get-Process -Id $ProcessId -ErrorAction SilentlyContinue))
}

# 当前进程及其祖先链（用于匹配进程时排除自己与启动自己的 shell/agent）。
function Get-GelvAncestorPids {
    param([int]$ProcessId = $PID)
    $set = @{}
    $cur = $ProcessId
    for ($i = 0; $i -lt 64 -and $cur -gt 0; $i++) {
        if ($set.ContainsKey($cur)) { break }
        $set[$cur] = $true
        $info = Get-GelvProcessInfo -ProcessId $cur
        if ($null -eq $info) { break }
        $cur = [int]$info.ParentProcessId
    }
    return $set
}

# 匹配仓库根的路径前缀（主工作树与并列的 <根>-worktrees 目录；Windows 反斜杠小写比较）。
function Get-GelvGovernanceRoots {
    $mainRoot = (Get-GelvMainWorktreeRoot).Replace('/', '\').TrimEnd('\')
    $roots = @(($mainRoot + '\'), ($mainRoot + '-worktrees\'))
    $roots += @($env:GELV_EXTRA_ROOTS -split ';' | Where-Object { -not [string]::IsNullOrWhiteSpace($_) } | ForEach-Object { ($_.Trim() -replace '/', '\').TrimEnd('\') + '\' })
    return $roots
}

# 读取 .git/gelv-processes 下由 gelv-dev/gelv-cargo 登记的进程（pid -> 记录）；死进程的登记文件顺手删除。
function Get-GelvProcessRegistry {
    $dir = Get-GelvProcessRegistryDir
    $map = @{}
    if (-not (Test-Path -LiteralPath $dir)) { return $map }
    foreach ($file in (Get-ChildItem -LiteralPath $dir -Filter '*.json' -File -ErrorAction SilentlyContinue)) {
        $entry = $null
        try { $entry = (Get-Content -LiteralPath $file.FullName -Raw -Encoding UTF8 | ConvertFrom-Json) } catch { $entry = $null }
        if ($null -eq $entry -or $null -eq $entry.pid) { Remove-Item -LiteralPath $file.FullName -Force -ErrorAction SilentlyContinue; continue }
        if (-not (Test-GelvProcessAlive -ProcessId ([int]$entry.pid))) { Remove-Item -LiteralPath $file.FullName -Force -ErrorAction SilentlyContinue; continue }
        $map[[int]$entry.pid] = $entry
    }
    return $map
}

# 治理范围内的仓库进程（cargo/rustc/rustdoc/clippy-driver 与 target 下的测试可执行文件）。
# 匹配依据：进程自身 CommandLine/ExecutablePath 含仓库根前缀、其祖先命令行含仓库根（cargo 命令行本身
# 不含工作目录，按启动它的 shell 归属）、或由 gelv-dev/gelv-cargo 登记（registry）。排除当前进程及
# 祖先链；不匹配其它项目的 cargo/rustc。
function Get-GelvGovernedProcesses {
    param([switch]$IncludeAncestors)
    $all = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue)
    $byPid = @{}
    foreach ($p in $all) { $byPid[[int]$p.ProcessId] = $p }
    $ancestors = Get-GelvAncestorPids -ProcessId $PID
    $roots = Get-GelvGovernanceRoots
    $registry = Get-GelvProcessRegistry
    $nativeNames = @('cargo.exe', 'rustc.exe', 'rustdoc.exe', 'clippy-driver.exe')
    $now = Get-Date
    $result = New-Object System.Collections.ArrayList
    foreach ($p in $all) {
        $procId = [int]$p.ProcessId
        if ($procId -le 0) { continue }
        if (-not $IncludeAncestors -and $ancestors.ContainsKey($procId)) { continue }
        $name = [string]$p.Name
        $exe = [string]$p.ExecutablePath
        $cmd = [string]$p.CommandLine
        $own = ($exe + ' ' + $cmd).Replace('/', '\').ToLowerInvariant()
        $matchedBy = ''
        $lowerName = $name.ToLowerInvariant()
        if ($registry.ContainsKey($procId)) {
            $matchedBy = 'registry'
        } elseif ($nativeNames -contains $lowerName) {
            foreach ($root in $roots) {
                if ($own.Contains($root.ToLowerInvariant())) { $matchedBy = 'own-path'; break }
            }
            if (-not $matchedBy) {
                $cur = [int]$p.ParentProcessId
                for ($depth = 0; $depth -lt 8 -and $cur -gt 0; $depth++) {
                    if (-not $byPid.ContainsKey($cur)) { break }
                    $anc = $byPid[$cur]
                    $ancText = ([string]$anc.ExecutablePath + ' ' + [string]$anc.CommandLine).Replace('/', '\').ToLowerInvariant()
                    $hit = $false
                    foreach ($root in $roots) { if ($ancText.Contains($root.ToLowerInvariant())) { $hit = $true; break } }
                    if ($hit) { $matchedBy = 'ancestor-path'; break }
                    $cur = [int]$anc.ParentProcessId
                }
            }
        } else {
            # 仓库构建产物可执行文件：ExecutablePath 位于仓库/worktree 的 target\... 或共享 gelv-shared-target\... 下
            # （测试可执行文件、示例与 build-script 进程都归属本仓库；是否为 .exe 由扩展名判断）。
            $exeLower = $exe.ToLowerInvariant()
            $isTargetExe = $lowerName.EndsWith('.exe') -and ($exeLower.Contains('\target\') -or $exeLower.Contains('\gelv-shared-target\'))
            if ($isTargetExe) {
                $exeNorm = $exe.Replace('/', '\').ToLowerInvariant()
                foreach ($root in $roots) { if ($exeNorm.Contains($root.ToLowerInvariant())) { $matchedBy = 'target-exe'; break } }
            }
        }
        if (-not $matchedBy) { continue }
        $created = $null
        try { $created = [Management.ManagementDateTimeConverter]::ToDateTime($p.CreationDate) } catch { $created = $null }
        if ($null -eq $created -and $p.CreationDate -is [datetime]) { $created = $p.CreationDate }
        $ageMin = 0.0
        if ($null -ne $created) { $ageMin = [math]::Round(($now - $created).TotalMinutes, 1) }
        $parentAlive = Test-GelvProcessAlive -ProcessId ([int]$p.ParentProcessId)
        $shortCmd = $cmd
        if ($shortCmd.Length -gt 180) { $shortCmd = $shortCmd.Substring(0, 180) + '...' }
        [void]$result.Add([pscustomobject]@{
            ProcessId = $procId
            Name = $name
            ParentProcessId = [int]$p.ParentProcessId
            ParentAlive = $parentAlive
            AgeMinutes = $ageMin
            MatchedBy = $matchedBy
            CommandLine = $shortCmd
        })
    }
    return $result.ToArray()
}

# 结束一个进程树（taskkill /T /F 先树后进程；失败再 Stop-Process 兜底）。
function Stop-GelvProcessTree {
    param([int]$ProcessId)
    if (-not (Test-GelvProcessAlive -ProcessId $ProcessId)) { return $false }
    try { & taskkill.exe /PID $ProcessId /T /F 2>$null | Out-Null } catch { }
    Start-Sleep -Milliseconds 200
    if (Test-GelvProcessAlive -ProcessId $ProcessId) {
        try { Stop-Process -Id $ProcessId -Force -ErrorAction SilentlyContinue } catch { }
    }
    return (-not (Test-GelvProcessAlive -ProcessId $ProcessId))
}

# 打印进程列表（-List / -Clean 共用格式）。
function Format-GelvProcessRow {
    param($Process)
    $cmd = [string]$Process.CommandLine
    if ($cmd.Length -gt 90) { $cmd = $cmd.Substring(0, 90) + '...' }
    return ('{0,-7} {1,-16} {2,7} {3,7} {4,-14} {5}' -f $Process.ProcessId, $Process.Name, $Process.ParentProcessId, $Process.AgeMinutes, $Process.MatchedBy, $cmd)
}

# ---------------- 锁 ----------------

# 读取锁目录里的 owner.txt（不存在的文件返回空的有序字典）。
function Read-GelvLockOwner {
    param([string]$LockPath)
    $map = [ordered]@{}
    $ownerFile = Join-Path $LockPath 'owner.txt'
    if (-not (Test-Path -LiteralPath $ownerFile)) { return $map }
    try {
        foreach ($line in (Get-Content -LiteralPath $ownerFile -Encoding UTF8 -ErrorAction Stop)) {
            $idx = $line.IndexOf('=')
            if ($idx -gt 0) { $map[$line.Substring(0, $idx).Trim()] = $line.Substring($idx + 1).Trim() }
        }
    } catch { }
    # 兼容旧式单行 owner 标记（key=value 以空格分隔）：整行解析会把后续字段并入第一个值，
    # 因此发现 lane 含空白或缺少 pid 时按已知键用正则重新解析全部字段。
    if ((-not $map.Contains('pid')) -or ($map.Contains('lane') -and $map['lane'] -match '\s')) {
        try {
            $raw = [string](Get-Content -LiteralPath $ownerFile -Raw -Encoding UTF8)
            foreach ($key in @('lane', 'task', 'pid', 'locker_pid', 'time', 'purpose', 'token')) {
                $m = [regex]::Match($raw, '(?:^|\s)' + [regex]::Escape($key) + '=(.*?)(?=\s+[a-z_]+=|\r|\n|$)')
                if ($m.Success) { $map[$key] = $m.Groups[1].Value.Trim() }
            }
        } catch { }
    }
    return $map
}

# 写 owner.txt：lane/task/pid（持有者调用方进程）/locker_pid（本次执行 -Lock 的进程）/time/purpose/token。
function Write-GelvLockOwner {
    param([string]$LockPath, [string]$Lane, [string]$Task, [int]$OwnerPid, [string]$Purpose, [string]$Token)
    $cleanPurpose = ([string]$Purpose -replace '[\r\n]+', ' ').Trim()
    if (-not $cleanPurpose) { $cleanPurpose = 'none' }
    if (-not $Lane) { $Lane = 'local' }
    if (-not $Task) { $Task = 'none' }
    $lines = @(
        ('lane=' + $Lane),
        ('task=' + $Task),
        ('pid=' + $OwnerPid),
        ('locker_pid=' + $PID),
        ('time=' + (Get-Date -Format o)),
        ('purpose=' + $cleanPurpose),
        ('token=' + $Token)
    )
    [System.IO.File]::WriteAllLines((Join-Path $LockPath 'owner.txt'), $lines, (New-Object System.Text.UTF8Encoding($false)))
}

# 锁状态：exists/owner/age/owner_pid/owner_alive/stale/stale_reason。
# 陈旧判定：owner PID 不存活，或锁年龄（目录 mtime）超过 -StaleMinutes；没有 owner.txt 时只有年龄超阈值才判陈旧。
function Get-GelvLockStatus {
    param([string]$LockPath, [int]$StaleMinutes = 10)
    $owner = Read-GelvLockOwner -LockPath $LockPath
    $exists = Test-Path -LiteralPath $LockPath
    $ageSeconds = 0.0
    $mtime = $null
    if ($exists) {
        $ownerFile = Join-Path $LockPath 'owner.txt'
        if (Test-Path -LiteralPath $ownerFile) { $mtime = (Get-Item -LiteralPath $ownerFile).LastWriteTime }
        else { $mtime = (Get-Item -LiteralPath $LockPath).LastWriteTime }
        $ageSeconds = [math]::Round(((Get-Date) - $mtime).TotalSeconds, 1)
    }
    $ownerPid = 0
    if ($owner.Contains('pid')) { [void][int]::TryParse($owner['pid'], [ref]$ownerPid) }
    $ownerAlive = $false
    if ($ownerPid -gt 0) { $ownerAlive = Test-GelvProcessAlive -ProcessId $ownerPid }
    $stale = $false
    $reason = ''
    if ($exists) {
        if (-not $owner.Contains('pid')) {
            if ($ageSeconds -gt ($StaleMinutes * 60)) { $stale = $true; $reason = 'owner_marker_missing' }
        } elseif (-not $ownerAlive) {
            $stale = $true; $reason = 'owner_pid_not_alive'
        } elseif ($ageSeconds -gt ($StaleMinutes * 60)) {
            $stale = $true; $reason = 'age_exceeds_threshold'
        }
    }
    return [pscustomobject]@{
        path = $LockPath
        exists = $exists
        owner = $owner
        age_seconds = $ageSeconds
        owner_pid = $ownerPid
        owner_alive = $ownerAlive
        stale = $stale
        stale_reason = $reason
    }
}

# 原子创建锁目录并写入 owner.txt；等待重试直到超时或清理到陈旧锁。
# 返回 { acquired, path, token, owner_pid, waited_seconds, status }。
function Enter-GelvLock {
    param(
        [string]$LockPath,
        [string]$Lane = 'local',
        [string]$Task = 'none',
        [string]$Purpose = 'none',
        [int]$TimeoutSec = 60,
        [int]$StaleMinutes = 10,
        [int]$OwnerPid = 0,
        [switch]$NoStaleClean
    )
    if ($OwnerPid -le 0) { $OwnerPid = $PID }
    $token = [guid]::NewGuid().ToString('N')
    $started = Get-Date
    $deadline = $started.AddSeconds([Math]::Max(0, $TimeoutSec))
    $announced = $false
    $lastStatus = $null
    while ($true) {
        try {
            New-Item -ItemType Directory -Path $LockPath -ErrorAction Stop | Out-Null
            try {
                Write-GelvLockOwner -LockPath $LockPath -Lane $Lane -Task $Task -OwnerPid $OwnerPid -Purpose $Purpose -Token $token
            } catch {
                Remove-Item -LiteralPath $LockPath -Recurse -Force -ErrorAction SilentlyContinue
                throw
            }
            $waited = [math]::Round(((Get-Date) - $started).TotalSeconds, 1)
            return [pscustomobject]@{ acquired = $true; path = $LockPath; token = $token; owner_pid = $OwnerPid; waited_seconds = $waited; status = $null }
        } catch {
            $status = Get-GelvLockStatus -LockPath $LockPath -StaleMinutes $StaleMinutes
            $lastStatus = $status
            if ($status.exists -and $status.stale -and -not $NoStaleClean) {
                Write-GelvNote ('removing stale lock ' + $LockPath + ' reason=' + $status.stale_reason + ' owner_pid=' + $status.owner_pid)
                try {
                    $trash = $LockPath + '.stale-' + [guid]::NewGuid().ToString('N').Substring(0, 8)
                    [System.IO.Directory]::Move($LockPath, $trash)
                    Remove-Item -LiteralPath $trash -Recurse -Force -ErrorAction SilentlyContinue
                } catch { }
                continue
            }
            if ((Get-Date) -ge $deadline) {
                $waited = [math]::Round(((Get-Date) - $started).TotalSeconds, 1)
                return [pscustomobject]@{ acquired = $false; path = $LockPath; token = ''; owner_pid = $OwnerPid; waited_seconds = $waited; status = $status }
            }
            if (-not $announced) {
                $owner = $status.owner
                $heldLane = if ($owner.Contains('lane')) { $owner['lane'] } else { '?' }
                $heldTask = if ($owner.Contains('task')) { $owner['task'] } else { '?' }
                Write-GelvNote ('waiting for lock ' + $LockPath + ' held by lane=' + $heldLane + ' task=' + $heldTask + ' pid=' + $status.owner_pid)
                $announced = $true
            }
            Start-Sleep -Milliseconds 500
        }
    }
}

# 释放锁：校验 token（或 -Force）；不存在视为成功。返回是否已释放。
function Exit-GelvLock {
    param([string]$LockPath, [string]$Token = '', [switch]$Force)
    if (-not (Test-Path -LiteralPath $LockPath)) { return $true }
    $owner = Read-GelvLockOwner -LockPath $LockPath
    if (-not $Force) {
        if (-not $Token) {
            Write-GelvNote ('refusing to release ' + $LockPath + ' without token or -Force')
            return $false
        }
        if ($owner['token'] -ne $Token) {
            Write-GelvNote ('owner token mismatch on ' + $LockPath + '; not releasing')
            return $false
        }
    }
    Remove-Item -LiteralPath $LockPath -Recurse -Force -ErrorAction SilentlyContinue
    return (-not (Test-Path -LiteralPath $LockPath))
}

# 清理陈旧锁（仅当 Get-GelvLockStatus 判陈旧）；返回 { removed, reason, status }。
function Clear-GelvStaleLock {
    param([string]$LockPath, [int]$StaleMinutes = 10)
    $status = Get-GelvLockStatus -LockPath $LockPath -StaleMinutes $StaleMinutes
    if (-not $status.exists) { return [pscustomobject]@{ removed = $false; reason = 'absent'; status = $status } }
    if (-not $status.stale) { return [pscustomobject]@{ removed = $false; reason = 'not_stale'; status = $status } }
    $removed = $false
    try {
        Remove-Item -LiteralPath $LockPath -Recurse -Force -ErrorAction Stop
        $removed = $true
    } catch { $removed = $false }
    return [pscustomobject]@{ removed = $removed; reason = $status.stale_reason; status = $status }
}

# 合并锁便捷封装：在同一个脚本里 try/finally 使用。
function Enter-GelvMergeLock {
    param([string]$Lane = 'local', [string]$Task = 'none', [string]$Purpose = 'merge', [int]$TimeoutSec = 60, [int]$StaleMinutes = 10, [int]$OwnerPid = 0)
    return (Enter-GelvLock -LockPath (Get-GelvMergeLockPath) -Lane $Lane -Task $Task -Purpose $Purpose -TimeoutSec $TimeoutSec -StaleMinutes $StaleMinutes -OwnerPid $OwnerPid)
}

function Exit-GelvMergeLock {
    param([string]$Token = '', [switch]$Force)
    return (Exit-GelvLock -LockPath (Get-GelvMergeLockPath) -Token $Token -Force:$Force)
}

# 打印锁状态（merge_lock / build_lock 各一行，字段固定便于脚本解析）。
function Format-GelvLockStatusLine {
    param([string]$Label, [string]$LockPath, [int]$StaleMinutes = 10)
    $s = Get-GelvLockStatus -LockPath $LockPath -StaleMinutes $StaleMinutes
    $owner = $s.owner
    $lane = if ($owner.Contains('lane')) { $owner['lane'] } else { '-' }
    $task = if ($owner.Contains('task')) { $owner['task'] } else { '-' }
    $purpose = if ($owner.Contains('purpose')) { $owner['purpose'] } else { '-' }
    $time = if ($owner.Contains('time')) { $owner['time'] } else { '-' }
    return ('{0}: path={1} exists={2} lane={3} task={4} pid={5} alive={6} age_sec={7} stale={8} reason={9} purpose={10} time={11}' -f $Label, $s.path, $s.exists, $lane, $task, $s.owner_pid, $s.owner_alive, $s.age_seconds, $s.stale, $s.stale_reason, $purpose, $time)
}

# ---------------- 运行与日志 ----------------

# 读取文件自 Offset 起新增的文本；返回文本并把 Offset 更新到当前文件长度（UTF-8 无 BOM）。
function Read-GelvStreamChunk {
    param([string]$Path, [ref]$Offset)
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    $fs = $null
    try {
        $fs = [System.IO.File]::Open($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
    } catch { return '' }
    try {
        if ($fs.Length -le $Offset.Value) { return '' }
        [void]$fs.Seek($Offset.Value, [System.IO.SeekOrigin]::Begin)
        $sr = New-Object System.IO.StreamReader($fs, (New-Object System.Text.UTF8Encoding($false)), $true)
        $text = $sr.ReadToEnd()
        $Offset.Value = $fs.Length
        return $text
    } catch {
        return ''
    } finally {
        if ($null -ne $fs) { $fs.Dispose() }
    }
}

# 逐行读取文本尾部（失败尾部摘要用）。
function Get-GelvTailText {
    param([string]$Path, [int]$Lines = 30)
    if (-not (Test-Path -LiteralPath $Path)) { return @() }
    if ((Get-Item -LiteralPath $Path).Length -eq 0) { return @() }
    try { return @(Get-Content -LiteralPath $Path -Encoding UTF8 -Tail $Lines -ErrorAction Stop) } catch { return @() }
}

# 默认并发度：-Jobs 参数 > 环境 CARGO_BUILD_JOBS > 4（每台机器留出余量，避免多个 lane 同时压满核数）。
function Get-GelvDefaultJobs {
    param([int]$Jobs = 0)
    if ($Jobs -gt 0) { return $Jobs }
    if (-not [string]::IsNullOrWhiteSpace($env:GELV_JOBS)) {
        $parsed = 0
        if ([int]::TryParse($env:GELV_JOBS, [ref]$parsed) -and $parsed -gt 0) { return $parsed }
    }
    if (-not [string]::IsNullOrWhiteSpace($env:CARGO_BUILD_JOBS)) {
        $parsed = 0
        if ([int]::TryParse($env:CARGO_BUILD_JOBS, [ref]$parsed) -and $parsed -gt 0) { return $parsed }
    }
    return 4
}

function Test-GelvTruthy {
    param([string]$Value)
    if ($null -eq $Value) { return $false }
    return (@('1', 'true', 'yes', 'on') -contains $Value.Trim().ToLowerInvariant())
}

# 执行一条受治理的运行：构建锁（默认）+ 默认 CARGO_BUILD_JOBS/低优先级/可选共享 target + 完整日志聚合。
# 参数二选一：-CommandText（任意 PowerShell 命令文本）或 -FilePath + -Arguments（如 cargo 及其参数）。
# 返回退出码：子进程原样退出码；超时杀进程树返回 124；构建锁等待超时返回 75。
function Start-GelvRun {
    param(
        [string]$CommandText = '',
        [string]$FilePath = '',
        [string[]]$Arguments = @(),
        [string]$Cwd = '',
        [string]$Lane = 'local',
        [string]$Task = 'none',
        [string]$Label = '',
        [int]$Jobs = 0,
        [int]$TimeoutSec = 0,
        [switch]$SharedTarget,
        [switch]$NormalPriority,
        [switch]$NoBuildLock,
        [int]$LockTimeoutSec = 900,
        [int]$StaleMinutes = 10,
        [switch]$Quiet
    )
    if (-not $CommandText -and -not $FilePath) { throw 'Start-GelvRun requires -CommandText or -FilePath' }
    if (-not $Lane) { $Lane = 'local' }
    if (-not $Task) { $Task = 'none' }
    if (-not $Cwd) { $Cwd = (Get-Location).Path }
    $Cwd = (Resolve-Path -LiteralPath $Cwd).Path
    $repoRoot = (Get-GelvRepoRoot)
    $gitDir = (Get-GelvGitCommonDir -RepoRoot $repoRoot)
    $logRoot = (Get-GelvLogRoot)
    $jobsValue = Get-GelvDefaultJobs -Jobs $Jobs
    $priorityLabel = if ($NormalPriority) { 'Normal' } else { 'BelowNormal' }
    if (-not $Label) {
        if ($FilePath) { $Label = [System.IO.Path]::GetFileNameWithoutExtension($FilePath) } else { $Label = 'cmd' }
    }
    $runTimestamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $nameToken = ConvertTo-GelvFileToken -Value ($Lane + '-' + $(if ($Task -ne 'none') { $Task } else { $Label })) -Fallback 'run'
    $runId = $runTimestamp + '-' + $nameToken + '-' + [guid]::NewGuid().ToString('N').Substring(0, 4)
    $runDir = Join-Path $logRoot (Join-Path 'runs' $runId)
    New-Item -ItemType Directory -Path $runDir -Force -ErrorAction Stop | Out-Null
    $logPath = Join-Path $runDir 'log.txt'
    $outPath = Join-Path $runDir 'stdout.out'
    $errPath = Join-Path $runDir 'stderr.err'
    $metaPath = Join-Path $runDir 'meta.json'
    $commandPs1 = Join-Path $runDir 'command.ps1'
    # 退出码标记：command.ps1 在 exit 前把最终 $gelvCode 写入该文件；wrapper 优先读它（PS 5.1 的
    # Start-Process -PassThru 在未 WaitForExit/访问 Handle 时 ExitCode 可能为 null，[int]$null 会假 0）。
    $exitMarkerPath = Join-Path $runDir 'exit_code.txt'
    $startedAt = Get-Date

    # 1) 生成命令包装脚本：在指定目录执行并原样返回退出码（命令文本或 cargo 参数数组）。
    $quote = { param([string]$s) return "'" + $s.Replace("'", "''") + "'" }
    $body = ''
    if ($CommandText) {
        $body = $CommandText
    } else {
        $quotedArgs = @($Arguments | ForEach-Object { & $quote ([string]$_) }) -join ','
        $body = '& ' + (& $quote $FilePath) + ' @(' + $quotedArgs + ')'
    }
    $displayCommand = if ($CommandText) { $CommandText } else { $FilePath + ' ' + ($Arguments -join ' ') }
    $wrapperLines = @(
        '# 由 gelv-dev.ps1 / gelv-cargo.ps1 自动生成的单次运行包装脚本（在指定工作目录执行并原样返回退出码）。',
        "`$ErrorActionPreference = 'Continue'",
        'try { [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false); $OutputEncoding = New-Object System.Text.UTF8Encoding($false) } catch { }',
        ('Set-Location -LiteralPath ' + (& $quote $Cwd)),
        '$global:LASTEXITCODE = 0',
        $body,
        '$gelvCode = $LASTEXITCODE',
        'if ($null -eq $gelvCode) { $gelvCode = 0 }',
        ('try { [System.IO.File]::WriteAllText(' + (& $quote $exitMarkerPath) + ', [string]$gelvCode) } catch { }'),
        'exit $gelvCode'
    )
    [System.IO.File]::WriteAllLines($commandPs1, [string[]]$wrapperLines, (New-Object System.Text.UTF8Encoding($true)))

    # 2) 环境与构建锁。
    $sharedEnv = (Test-GelvTruthy -Value $env:GELV_SHARED_TARGET)
    $useShared = ($SharedTarget -or $sharedEnv)
    $sharedTargetDir = Join-Path $gitDir 'gelv-shared-target'
    $savedJobs = $env:CARGO_BUILD_JOBS
    $savedTarget = $env:CARGO_TARGET_DIR
    $buildLock = $null
    $lockWaitSec = $LockTimeoutSec
    if ($lockWaitSec -le 0) { $lockWaitSec = 900 }
    $lockAcquired = $true
    if (-not $NoBuildLock) {
        $lockPurpose = 'run: ' + $(if ($CommandText) { $CommandText } else { $displayCommand })
        if ($lockPurpose.Length -gt 120) { $lockPurpose = $lockPurpose.Substring(0, 120) + '...' }
        $buildLock = Enter-GelvLock -LockPath (Get-GelvBuildLockPath) -Lane $Lane -Task $Task -Purpose $lockPurpose -TimeoutSec $lockWaitSec -StaleMinutes $StaleMinutes
        $lockAcquired = $buildLock.acquired
    }
    if (-not $lockAcquired) {
        $owner = $buildLock.status.owner
        $heldLane = if ($owner.Contains('lane')) { $owner['lane'] } else { '?' }
        $heldTask = if ($owner.Contains('task')) { $owner['task'] } else { '?' }
        Write-GelvNote ('build lock busy after ' + $buildLock.waited_seconds + 's; held by lane=' + $heldLane + ' task=' + $heldTask + ' pid=' + $buildLock.status.owner_pid)
        # 锁没拿到就不执行命令；该次运行不写 index（没有执行）。
        Remove-Item -LiteralPath $runDir -Recurse -Force -ErrorAction SilentlyContinue
        return 75
    }

    $logWriter = $null
    $proc = $null
    $exitCode = 1
    $timedOut = $false
    $registryFile = ''
    try {
        $env:CARGO_BUILD_JOBS = [string]$jobsValue
        if ($useShared) { $env:CARGO_TARGET_DIR = $sharedTargetDir }
        $shellExe = $null
        try { $shellExe = (Get-Process -Id $PID).Path } catch { $shellExe = $null }
        if (-not $shellExe) { if ($PSVersionTable.PSEdition -eq 'Core') { $shellExe = 'pwsh.exe' } else { $shellExe = 'powershell.exe' } }
        $logWriter = New-Object System.IO.StreamWriter($logPath, $false, (New-Object System.Text.UTF8Encoding($false)))
        $logWriter.AutoFlush = $true
        $headerLines = @(
            '==== gelv run ====',
            ('run_id: ' + $runId),
            ('started: ' + $startedAt.ToString('o')),
            ('lane: ' + $Lane),
            ('task: ' + $Task),
            ('label: ' + $Label),
            ('cwd: ' + $Cwd),
            ('repo_root: ' + $repoRoot),
            ('command: ' + $displayCommand),
            ('jobs: ' + $jobsValue),
            ('shared_target: ' + [string]$useShared + $(if ($useShared) { ' (' + $sharedTargetDir + ')' } else { '' })),
            ('priority: ' + $priorityLabel),
            ('build_lock: ' + [string](-not $NoBuildLock)),
            ('timeout_sec: ' + $TimeoutSec)
        )
        if (-not $Quiet) {
            foreach ($h in $headerLines) { [Console]::Out.WriteLine($h) }
            [Console]::Out.WriteLine('')
        }
        foreach ($h in $headerLines) { $logWriter.WriteLine($h) }
        $logWriter.WriteLine('')

        $argLine = '-NoProfile -ExecutionPolicy Bypass -File "' + $commandPs1 + '"'
        $proc = Start-Process -FilePath $shellExe -ArgumentList $argLine -WorkingDirectory $Cwd -PassThru -WindowStyle Hidden -RedirectStandardOutput $outPath -RedirectStandardError $errPath
        if (-not $NormalPriority) {
            try { $proc.PriorityClass = 'BelowNormal' } catch { Write-GelvNote ('could not lower priority: ' + $_.Exception.Message) }
        }
        # 进程登记（-List/-Clean 归属依据；进程退出后由 finally 或下次扫描清理）。
        try {
            $registryDir = Get-GelvProcessRegistryDir
            if (-not (Test-Path -LiteralPath $registryDir)) { New-Item -ItemType Directory -Path $registryDir -Force | Out-Null }
            $registryFile = Join-Path $registryDir ([string]$proc.Id + '.json')
            $entry = [ordered]@{ pid = [int]$proc.Id; run_id = $runId; lane = $Lane; task = $Task; cwd = $Cwd; command = $displayCommand; started = $startedAt.ToString('o'); root = $repoRoot }
            [System.IO.File]::WriteAllText($registryFile, ($entry | ConvertTo-Json -Compress), (New-Object System.Text.UTF8Encoding($false)))
        } catch { $registryFile = '' }

        if (-not $Quiet) { Write-GelvNote ('started run ' + $runId + ' pid=' + $proc.Id + ' jobs=' + $jobsValue + ' priority=' + $priorityLabel) }
        $outPos = [long]0
        $errPos = [long]0
        $deadline = if ($TimeoutSec -gt 0) { (Get-Date).AddSeconds($TimeoutSec) } else { [datetime]::MaxValue }
        while ($true) {
            $chunk = Read-GelvStreamChunk -Path $outPath -Offset ([ref]$outPos)
            if ($chunk) { $logWriter.Write($chunk); if (-not $Quiet) { [Console]::Out.Write($chunk) } }
            $chunk = Read-GelvStreamChunk -Path $errPath -Offset ([ref]$errPos)
            if ($chunk) { $logWriter.Write($chunk); if (-not $Quiet) { [Console]::Out.Write($chunk) } }
            if ($proc.HasExited) { Start-Sleep -Milliseconds 120; break }
            if ((Get-Date) -ge $deadline) {
                $timedOut = $true
                Write-GelvNote ('timeout after ' + $TimeoutSec + 's; killing process tree pid=' + $proc.Id)
                try { & taskkill.exe /PID $proc.Id /T /F 2>$null | Out-Null } catch { }
                Start-Sleep -Milliseconds 400
                if (-not $proc.HasExited) { try { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } catch { } }
                try { [void]$proc.WaitForExit(5000) } catch { }
                break
            }
            Start-Sleep -Milliseconds 150
        }
        # 收尾排空两个流。
        Start-Sleep -Milliseconds 80
        $chunk = Read-GelvStreamChunk -Path $outPath -Offset ([ref]$outPos)
        if ($chunk) { $logWriter.Write($chunk); if (-not $Quiet) { [Console]::Out.Write($chunk) } }
        $chunk = Read-GelvStreamChunk -Path $errPath -Offset ([ref]$errPos)
        if ($chunk) { $logWriter.Write($chunk); if (-not $Quiet) { [Console]::Out.Write($chunk) } }
        if ($timedOut) {
            $exitCode = 124
        } elseif ($proc.HasExited) {
            # 1) 优先读 command.ps1 写入的退出码标记（真实 $LASTEXITCODE，不依赖 Start-Process 的 ExitCode）。
            $markerCode = $null
            if (Test-Path -LiteralPath $exitMarkerPath) {
                try {
                    $markerText = ([System.IO.File]::ReadAllText($exitMarkerPath)).Trim()
                    $parsedCode = 0
                    if ([int]::TryParse($markerText, [ref]$parsedCode)) { $markerCode = $parsedCode }
                } catch { $markerCode = $null }
            }
            if ($null -ne $markerCode) {
                $exitCode = $markerCode
            } else {
                # 2) 回退：先 WaitForExit/Refresh 再读 ExitCode；仍为 null 时按失败（1）处理并提示，绝不静默当 0。
                try { $proc.WaitForExit() } catch { }
                try { $proc.Refresh() } catch { }
                $rawExit = $null
                try { $rawExit = $proc.ExitCode } catch { $rawExit = $null }
                if ($null -eq $rawExit) {
                    Write-GelvNote 'exit code unavailable from process and no exit_code.txt marker; treating as failure (1)'
                    $exitCode = 1
                } else {
                    $exitCode = [int]$rawExit
                }
            }
        } else {
            $exitCode = 1
        }
        $endedAt = Get-Date
        $durationSec = [math]::Round(($endedAt - $startedAt).TotalSeconds, 3)
        # 失败尾部摘要：stderr 非空取 stderr，否则取 stdout；写入日志并打印到控制台。
        $tailLines = @()
        if ($exitCode -ne 0) {
            $tailSource = $errPath
            if (-not (Test-Path -LiteralPath $tailSource) -or (Get-Item -LiteralPath $tailSource).Length -eq 0) { $tailSource = $outPath }
            $tailLines = Get-GelvTailText -Path $tailSource -Lines 25
        }
        $footerLines = @(
            '',
            '==== gelv run end ====',
            ('ended: ' + $endedAt.ToString('o')),
            ('exit_code: ' + $exitCode),
            ('timed_out: ' + [string]$timedOut),
            ('duration_sec: ' + $durationSec),
            ('log: ' + $logPath),
            ('stdout: ' + $outPath),
            ('stderr: ' + $errPath)
        )
        foreach ($f in $footerLines) { $logWriter.WriteLine($f) }
        if ($tailLines.Count -gt 0) {
            $logWriter.WriteLine('')
            $logWriter.WriteLine('---- failure tail (last ' + $tailLines.Count + ' lines of ' + [System.IO.Path]::GetFileName($tailSource) + ') ----')
            foreach ($line in $tailLines) { $logWriter.WriteLine($line) }
        }
        $logWriter.Flush()
        if (-not $Quiet) {
            [Console]::Out.WriteLine('')
            if ($exitCode -ne 0) {
                [Console]::Out.WriteLine('[gelv] FAILED exit=' + $exitCode + ' timed_out=' + [string]$timedOut + ' duration=' + $durationSec + 's')
                if ($tailLines.Count -gt 0) {
                    [Console]::Out.WriteLine('---- failure tail ----')
                    foreach ($line in $tailLines) { [Console]::Out.WriteLine($line) }
                    [Console]::Out.WriteLine('----------------------')
                }
            } else {
                [Console]::Out.WriteLine('[gelv] OK exit=0 duration=' + $durationSec + 's')
            }
            [Console]::Out.WriteLine('[gelv] log: ' + $logPath)
            [Console]::Out.WriteLine('[gelv] list: scripts/dev/gelv-logs.ps1 -List (or -Latest/-Tail/-Failures)')
        }

        # 元数据与索引。
        $meta = [ordered]@{
            run_id = $runId
            started_at = $startedAt.ToString('o')
            ended_at = $endedAt.ToString('o')
            duration_sec = $durationSec
            lane = $Lane
            task = $Task
            label = $Label
            command = $displayCommand
            cwd = $Cwd
            repo_root = $repoRoot
            jobs = $jobsValue
            shared_target = [bool]$useShared
            shared_target_dir = $(if ($useShared) { $sharedTargetDir } else { '' })
            priority = $priorityLabel
            timeout_sec = $TimeoutSec
            build_lock = (-not $NoBuildLock)
            pid = $(if ($proc) { [int]$proc.Id } else { 0 })
            exit_code = $exitCode
            timed_out = $timedOut
            log_path = $logPath
            stdout_path = $outPath
            stderr_path = $errPath
            run_dir = $runDir
        }
        [System.IO.File]::WriteAllText($metaPath, ($meta | ConvertTo-Json -Depth 4), (New-Object System.Text.UTF8Encoding($false)))
        $indexLine = ([ordered]@{ run_id = $runId; started_at = $startedAt.ToString('o'); duration_sec = $durationSec; lane = $Lane; task = $Task; label = $Label; command = $displayCommand; cwd = $Cwd; exit_code = $exitCode; timed_out = $timedOut; jobs = $jobsValue; shared_target = [bool]$useShared; log_path = $logPath }) | ConvertTo-Json -Compress -Depth 3
        [System.IO.File]::AppendAllText((Join-Path $logRoot 'index.jsonl'), $indexLine + [Environment]::NewLine, (New-Object System.Text.UTF8Encoding($false)))
        [System.IO.File]::WriteAllText((Join-Path $logRoot 'latest.txt'), $logPath, (New-Object System.Text.UTF8Encoding($false)))
    } finally {
        if ($null -ne $logWriter) { try { $logWriter.Dispose() } catch { } }
        if ($registryFile -and (Test-Path -LiteralPath $registryFile)) { Remove-Item -LiteralPath $registryFile -Force -ErrorAction SilentlyContinue }
        if ($null -ne $savedJobs) { $env:CARGO_BUILD_JOBS = $savedJobs } else { Remove-Item Env:CARGO_BUILD_JOBS -ErrorAction SilentlyContinue }
        if ($null -ne $savedTarget) { $env:CARGO_TARGET_DIR = $savedTarget } else { Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue }
        if ($null -ne $buildLock -and $buildLock.acquired) { [void](Exit-GelvLock -LockPath (Get-GelvBuildLockPath) -Token $buildLock.token) }
    }
    return [int]$exitCode
}