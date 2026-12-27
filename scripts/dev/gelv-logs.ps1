# 格律运行日志查询与清理（Windows PowerShell 5.1 / PowerShell 7 兼容）。
#
# 日志由 gelv-dev.ps1 -Run / gelv-cargo.ps1 写入日志根（默认 D:/Project/Liyunian-logs，GELV_LOG_DIR 可覆盖）：
#   <logRoot>/runs/<run_id>/{log.txt,stdout.out,stderr.err,meta.json,command.ps1}
#   <logRoot>/index.jsonl（每次运行一行摘要）与 <logRoot>/latest.txt（最近一次 log.txt 路径）。
#
# 用法示例：
#   ... gelv-logs.ps1 -List                       # 最近 20 次运行（-Limit 调整，-Lane/-Task 过滤）
#   ... gelv-logs.ps1 -Latest                     # 最近一次运行的元数据与日志路径
#   ... gelv-logs.ps1 -Tail 60                    # 最近一次运行日志尾部 60 行（默认行为等价 -Tail 80）
#   ... gelv-logs.ps1 -Lane runtime-core -Task task-76 -Tail 40
#   ... gelv-logs.ps1 -Failures                   # 失败运行列表 + 每个失败的最后 20 行摘要（-Tail 调整）
#   ... gelv-logs.ps1 -Grep "error\[E" -Lane runtime-core   # 在匹配运行的日志里正则搜索（run_id:行号: 文本）
#   ... gelv-logs.ps1 -RunId <run_id> -Tail 100   # 指定一次运行
#   ... gelv-logs.ps1 -Path <log.txt> -Grep foo   # 直接查询任意日志文件
#   ... gelv-logs.ps1 -Clean -MaxFiles 200 -MaxTotalMB 512   # 从最旧开始删除，保留数量与总大小上限
[CmdletBinding()]
param(
    [int]$Tail = 0,
    [switch]$Latest,
    [string]$Lane = '',
    [string]$Task = '',
    [string]$RunId = '',
    [string]$Path = '',
    [string]$Grep = '',
    [switch]$Failures,
    [switch]$List,
    [switch]$Clean,
    [int]$MaxFiles = 200,
    [int]$MaxTotalMB = 512,
    [int]$Limit = 20
)
$ErrorActionPreference = 'Stop'
try { [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false) } catch { }
. (Join-Path $PSScriptRoot 'gelv-common.ps1')

$logRoot = Get-GelvLogRoot
$indexPath = Join-Path $logRoot 'index.jsonl'
$latestPath = Join-Path $logRoot 'latest.txt'
$runsDir = Join-Path $logRoot 'runs'

# 读取 index.jsonl，跳过损坏行（例如清理后遗留的半个 JSON）。
function Get-GelvLogIndex {
    $entries = New-Object System.Collections.ArrayList
    if (-not (Test-Path -LiteralPath $indexPath)) { return $entries }
    foreach ($raw in (Get-Content -LiteralPath $indexPath -Encoding UTF8 -ErrorAction SilentlyContinue)) {
        $line = ([string]$raw).Trim()
        if (-not $line) { continue }
        $obj = $null
        try { $obj = $line | ConvertFrom-Json } catch { $obj = $null }
        if ($null -eq $obj -or $null -eq $obj.run_id) { continue }
        [void]$entries.Add($obj)
    }
    return $entries
}

function Get-GelvRunStarted {
    param($Entry)
    try { return [datetimeoffset]::Parse([string]$Entry.started_at).LocalDateTime } catch { return [datetime]::MinValue }
}

# 按 Lane/Task 过滤并按开始时间倒序（最新在前）。
function Select-GelvLogEntries {
    param($Entries, [string]$Lane = '', [string]$Task = '')
    $filtered = @($Entries | Where-Object {
        ((-not $Lane) -or ([string]$_.lane -eq $Lane)) -and ((-not $Task) -or ([string]$_.task -eq $Task))
    })
    $sorted = @($filtered | Sort-Object -Property @{ Expression = { Get-GelvRunStarted -Entry $_ } } -Descending)
    return $sorted
}

function Format-GelvRunTable {
    param($Runs, [int]$Limit = 20)
    if ($Runs.Count -eq 0) { Write-Host '[gelv] no matching runs in index'; return }
    Write-Host ('{0,-42} {1,-15} {2,5} {3,6} {4,-14} {5,-16} {6}' -f 'RUN_ID', 'STARTED', 'EXIT', 'DUR_S', 'LANE', 'TASK', 'COMMAND')
    $shown = 0
    foreach ($r in $Runs) {
        if ($Limit -gt 0 -and $shown -ge $Limit) { break }
        $when = Get-GelvRunStarted -Entry $r
        $cmd = [string]$r.command
        if ($cmd.Length -gt 80) { $cmd = $cmd.Substring(0, 80) + '...' }
        $exitLabel = [string]$r.exit_code
        if ($r.timed_out) { $exitLabel = $exitLabel + '!' }
        Write-Host ('{0,-42} {1,-15} {2,5} {3,6} {4,-14} {5,-16} {6}' -f ([string]$r.run_id), $when.ToString('MM-dd HH:mm:ss'), $exitLabel, $r.duration_sec, ([string]$r.lane), ([string]$r.task), $cmd)
        $shown++
    }
    if ($Runs.Count -gt $shown) { Write-Host ('[gelv] showing ' + $shown + ' of ' + $Runs.Count + ' runs (use -Limit to change; 0 shows all)') }
}

# 取得某个 run 的日志路径（优先 index 记录，其次按 run_id 在 runs/ 下找）。
function Get-GelvRunLogPath {
    param($Entry)
    if ($null -ne $Entry -and $Entry.log_path -and (Test-Path -LiteralPath ([string]$Entry.log_path))) { return [string]$Entry.log_path }
    if ($null -ne $Entry -and $Entry.run_id) {
        $candidate = Join-Path (Join-Path $runsDir ([string]$Entry.run_id)) 'log.txt'
        if (Test-Path -LiteralPath $candidate) { return $candidate }
    }
    return ''
}

function Show-GelvLogTail {
    param([string]$LogPath, [int]$Lines, [string]$Title = '')
    if (-not (Test-Path -LiteralPath $LogPath)) { Write-Host ('[gelv] log file missing: ' + $LogPath); return }
    if ($Title) { Write-Host ('==== ' + $Title + ' ====') }
    Write-Host ('[gelv] log: ' + $LogPath)
    Get-Content -LiteralPath $LogPath -Encoding UTF8 -Tail $Lines | ForEach-Object { Write-Host $_ }
}

# ---------------- 清理 ----------------
if ($Clean) {
    if (-not (Test-Path -LiteralPath $runsDir)) { Write-Host ('[gelv] no runs directory at ' + $runsDir); exit 0 }
    $maxBytes = [long]$MaxTotalMB * 1MB
    $dirs = @(Get-ChildItem -LiteralPath $runsDir -Directory | Sort-Object LastWriteTime -Descending)
    $sizes = @{}
    $total = [long]0
    foreach ($d in $dirs) {
        $size = [long]0
        foreach ($f in (Get-ChildItem -LiteralPath $d.FullName -File -Recurse -ErrorAction SilentlyContinue)) { $size += $f.Length }
        $sizes[$d.FullName] = $size
        $total += $size
    }
    $removed = 0
    $freed = [long]0
    $kept = 0
    foreach ($d in $dirs) {
        $size = [long]$sizes[$d.FullName]
        $overCount = ($MaxFiles -le 0) -or ($kept -ge $MaxFiles)
        $overSize = ($maxBytes -ge 0) -and (($total - $size) -gt $maxBytes)
        if ($overCount -or $overSize) {
            Remove-Item -LiteralPath $d.FullName -Recurse -Force -ErrorAction SilentlyContinue
            $removed++
            $freed += $size
            $total -= $size
        } else {
            $kept++
        }
    }
    # 重写索引：只保留日志仍存在的运行（损坏行丢弃），保持原有顺序。
    $keptLines = New-Object System.Collections.ArrayList
    foreach ($entry in (Get-GelvLogIndex)) {
        $log = Get-GelvRunLogPath -Entry $entry
        if ($log) { [void]$keptLines.Add((($entry | ConvertTo-Json -Compress -Depth 4))) }
    }
    if ($keptLines.Count -gt 0) { [System.IO.File]::WriteAllLines($indexPath, [string[]]$keptLines.ToArray(), (New-Object System.Text.UTF8Encoding($false))) }
    elseif (Test-Path -LiteralPath $indexPath) { Remove-Item -LiteralPath $indexPath -Force -ErrorAction SilentlyContinue }
    # latest.txt 指向已删除的日志时更新为最新存在的日志。
    if (Test-Path -LiteralPath $latestPath) {
        $latestLog = ([string](Get-Content -LiteralPath $latestPath -Encoding UTF8 -ErrorAction SilentlyContinue | Select-Object -First 1)).Trim()
        if (-not $latestLog -or -not (Test-Path -LiteralPath $latestLog)) {
            $newest = @($keptLines | ForEach-Object { try { $_ | ConvertFrom-Json } catch { $null } } | Where-Object { $_ -and $_.log_path } | Sort-Object -Property @{ Expression = { Get-GelvRunStarted -Entry $_ } } -Descending | Select-Object -First 1)
            if ($newest.Count -gt 0) { [System.IO.File]::WriteAllText($latestPath, [string]$newest[0].log_path, (New-Object System.Text.UTF8Encoding($false))) }
            else { Remove-Item -LiteralPath $latestPath -Force -ErrorAction SilentlyContinue }
        }
    }
    Write-Host ('[gelv] cleaned runs=' + $removed + ' freed_mb=' + [math]::Round($freed / 1MB, 2) + ' kept=' + $kept + ' remaining_mb=' + [math]::Round($total / 1MB, 2) + ' (maxFiles=' + $MaxFiles + ' maxTotalMB=' + $MaxTotalMB + ')')
    if (-not $List -and -not $Failures -and -not $Latest -and -not $Grep -and -not $RunId -and -not $Path -and $Tail -le 0) { exit 0 }
}

$entries = Select-GelvLogEntries -Entries (Get-GelvLogIndex) -Lane $Lane -Task $Task

# ---------------- 列表 ----------------
if ($List -and -not $Failures) {
    Format-GelvRunTable -Runs $entries -Limit $Limit
    exit 0
}

# ---------------- 失败摘要 ----------------
if ($Failures) {
    $failed = @($entries | Where-Object { ([int]$_.exit_code -ne 0) -or [bool]$_.timed_out })
    if ($failed.Count -eq 0) { Write-Host '[gelv] no failed runs for the current filter'; exit 0 }
    Format-GelvRunTable -Runs $failed -Limit $Limit
    $tailLines = 20
    if ($PSBoundParameters.ContainsKey('Tail')) { $tailLines = $Tail }
    if ($tailLines -gt 0) {
        $shown = 0
        foreach ($r in $failed) {
            if ($Limit -gt 0 -and $shown -ge $Limit) { break }
            $log = Get-GelvRunLogPath -Entry $r
            if ($log) {
                Show-GelvLogTail -LogPath $log -Lines $tailLines -Title ('FAILED ' + [string]$r.run_id + ' exit=' + [string]$r.exit_code + ' timed_out=' + [string]$r.timed_out)
            }
            $shown++
        }
    }
    exit 0
}

# ---------------- 指定日志文件 / 选择运行 ----------------
$selected = $null
$selectedLog = ''
$explicitSelection = [bool]($Path -or $RunId)
if ($Path) {
    $selectedLog = (Resolve-Path -LiteralPath $Path).Path
} else {
    if ($RunId) {
        $selected = @($entries | Where-Object { [string]$_.run_id -eq $RunId } | Select-Object -First 1)
        if ($selected.Count -eq 0) { $selected = @((Get-GelvLogIndex) | Where-Object { [string]$_.run_id -eq $RunId } | Select-Object -First 1) }
        if ($selected.Count -eq 0) { Write-Host ('[gelv] run not found: ' + $RunId); exit 1 }
        $selected = $selected[0]
        $selectedLog = Get-GelvRunLogPath -Entry $selected
    } else {
        if ($entries.Count -eq 0) { Write-Host '[gelv] no runs recorded for the current filter'; exit 1 }
        $selected = $entries[0]
        $selectedLog = Get-GelvRunLogPath -Entry $selected
    }
}

# ---------------- 正则搜索 ----------------
if ($Grep) {
    $targets = @()
    if ($explicitSelection) {
        $title = if ($selected) { [string]$selected.run_id } else { [System.IO.Path]::GetFileName($Path) }
        $targets += ,@($title, $selectedLog)
    } else {
        $take = if ($Limit -gt 0) { [math]::Min($Limit, $entries.Count) } else { $entries.Count }
        for ($idx = 0; $idx -lt $take; $idx++) {
            $e = $entries[$idx]
            $log = Get-GelvRunLogPath -Entry $e
            if ($log) { $targets += ,@([string]$e.run_id, $log) }
        }
    }
    $hits = 0
    foreach ($t in $targets) {
        $title = [string]$t[0]
        $log = [string]$t[1]
        $lineNo = 0
        foreach ($line in (Get-Content -LiteralPath $log -Encoding UTF8 -ErrorAction SilentlyContinue)) {
            $lineNo++
            if ([string]$line -match $Grep) {
                $text = [string]$line
                if ($text.Length -gt 240) { $text = $text.Substring(0, 240) + '...' }
                Write-Host ($title + ':' + $lineNo + ': ' + $text)
                $hits++
            }
        }
    }
    Write-Host ('[gelv] matches=' + $hits + ' in ' + $targets.Count + ' log(s)')
    if (-not $Latest -and $Tail -le 0) { exit 0 }
}

# ---------------- 最新运行元数据 ----------------
if ($Latest) {
    if ($selected) {
        Write-Host ('[gelv] latest run: run_id=' + [string]$selected.run_id + ' lane=' + [string]$selected.lane + ' task=' + [string]$selected.task + ' exit=' + [string]$selected.exit_code + ' timed_out=' + [string]$selected.timed_out + ' duration_sec=' + [string]$selected.duration_sec)
        Write-Host ('[gelv] started=' + [string]$selected.started_at + ' command=' + [string]$selected.command)
        $metaFile = Join-Path (Join-Path $runsDir ([string]$selected.run_id)) 'meta.json'
        if (Test-Path -LiteralPath $metaFile) {
            $meta = $null
            try { $meta = Get-Content -LiteralPath $metaFile -Raw -Encoding UTF8 | ConvertFrom-Json } catch { $meta = $null }
            if ($meta) { Write-Host ('[gelv] stdout=' + [string]$meta.stdout_path + ' stderr=' + [string]$meta.stderr_path + ' jobs=' + [string]$meta.jobs + ' shared_target=' + [string]$meta.shared_target + ' build_lock=' + [string]$meta.build_lock) }
        }
    } elseif ($selectedLog) {
        Write-Host ('[gelv] log: ' + $selectedLog)
    }
    if ($selectedLog) { Write-Host ('[gelv] log: ' + $selectedLog) }
    if ($Tail -gt 0) { Show-GelvLogTail -LogPath $selectedLog -Lines $Tail }
    exit 0
}

# ---------------- 尾部读取（默认行为 = 最近一次日志尾部 80 行） ----------------
$tailLines = $Tail
if ($PSBoundParameters.ContainsKey('Tail')) { $tailLines = $Tail } else { $tailLines = 80 }
if (-not $selectedLog) { Write-Host ('[gelv] log file missing for run: ' + $(if ($selected) { [string]$selected.run_id } else { $Path })); exit 1 }
$title = if ($selected) { [string]$selected.run_id } else { [System.IO.Path]::GetFileName($Path) }
Show-GelvLogTail -LogPath $selectedLog -Lines $tailLines -Title ('TAIL ' + $tailLines + ' ' + $title)
exit 0