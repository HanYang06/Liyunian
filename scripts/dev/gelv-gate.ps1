# 格律闸门四项验证脚本（Windows PowerShell 5.1 / PowerShell 7 兼容）。
#
# 用法示例（任意工作目录；<repo> 为包含 scripts/dev 的仓库/快照工作树根）：
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -Snapshot <sha>
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -RepoRoot D:/Project/Liyunian-worktrees/verify-batch-N -Snapshot <sha> -Jobs 4
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -Help
#
# 在 -RepoRoot（默认脚本所在仓库/工作树根）依次执行四项标准检查，每项都经 scripts/dev/gelv-dev.ps1 -Run 受治理运行：
# 自动取构建锁 .git/gelv-build.lock（除非 -NoBuildLock）、默认 -j 4/BelowNormal、完整输出落到共享日志根。
#   1) cargo fmt --all -- --check
#   2) cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
#   3) cargo test --workspace --locked --no-fail-fast
#   4) cargo deny check
# 每项完整输出复制为 <OutDir>/<step>.log，并写 <OutDir>/summary.md（快照 commit、结果表、失败目标/测试名提取、耗时）。
# 默认 OutDir：<日志根>/gate-<shortsha>-<yyyyMMdd-HHmmss>（日志根默认 D:/Project/Liyunian-logs，GELV_LOG_DIR 可覆盖）。
# 退出码：0 四项全过；1 有失败项（含超时 124）；75 构建锁等待超时（该步未执行，后续步骤未运行）；
#         64 参数/仓库/快照错误；-Help 与 -DryRun 返回 0。运行手册见 docs/notes/2026-12-27/2026-12-27-gate-runbook.md。
[CmdletBinding()]
param(
    [string]$RepoRoot = '',
    [string]$Snapshot = '',
    [string]$OutDir = '',
    [int]$Jobs = 4,
    [switch]$NoBuildLock,
    [int]$TimeoutSec = 0,
    [int]$LockTimeoutSec = 900,
    [switch]$DryRun,
    [switch]$Help
)

$ErrorActionPreference = 'Continue'
try { [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false) } catch { }
. (Join-Path $PSScriptRoot 'gelv-common.ps1')

function Show-GelvGateUsage {
    Write-Host 'gelv-gate.ps1 - Gate verification: run the four standard checks on a frozen snapshot'
    Write-Host ''
    Write-Host 'Usage:'
    Write-Host '  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 [-Snapshot <commit>] [-RepoRoot <path>] [-OutDir <dir>] [-Jobs 4] [-NoBuildLock] [-TimeoutSec N] [-LockTimeoutSec 900]'
    Write-Host '  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -DryRun [-Snapshot <commit>] [-RepoRoot <path>] [-OutDir <dir>]'
    Write-Host '  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -Help'
    Write-Host ''
    Write-Host 'Parameters:'
    Write-Host '  -RepoRoot <path>     Worktree/repository root to verify (default: repository containing this script).'
    Write-Host '  -Snapshot <commit>   Commit the run is attributed to (default: current HEAD). Resolved with git; recorded in summary.'
    Write-Host '  -OutDir <dir>        Output directory for <step>.log and summary.md (default: <logroot>/gate-<shortsha>-<timestamp>).'
    Write-Host '  -Jobs <n>            CARGO_BUILD_JOBS passed to the wrapper (default 4).'
    Write-Host '  -NoBuildLock         Pass -NoBuildLock to the wrapper (only for lightweight, non-building runs).'
    Write-Host '  -TimeoutSec <n>      Per-step timeout passed to the wrapper; 0 = no timeout (default 0; 124 on expiry).'
    Write-Host '  -LockTimeoutSec <n>  Build-lock wait limit passed to the wrapper (default 900; 75 on expiry).'
    Write-Host '  -DryRun              Resolve snapshot/outdir and print the four planned commands; do not run anything.'
    Write-Host '  -Help                Show this help and exit 0.'
    Write-Host ''
    Write-Host 'Steps (in order, each via scripts/dev/gelv-dev.ps1 -Run, lane=verifier task=gate):'
    Write-Host '  1) cargo fmt --all -- --check'
    Write-Host '  2) cargo clippy --workspace --all-targets --all-features --locked -- -D warnings'
    Write-Host '  3) cargo test --workspace --locked --no-fail-fast'
    Write-Host '  4) cargo deny check'
    Write-Host ''
    Write-Host 'Outputs: <OutDir>/fmt.log clippy.log test.log deny.log summary.md'
    Write-Host 'Exit codes: 0 all four passed; 1 a step failed; 75 build lock wait timed out; 64 bad arguments.'
    Write-Host 'Runbook: docs/notes/2026-12-27/2026-12-27-gate-runbook.md'
}

# 从一份完整日志中提取失败线索：FAILED / test result: FAILED / error[ / error: / fmt Diff / panicked at。
# 使用大小写敏感匹配，避免把 '0 failed' 误判为 FAILED。
function Get-GateFailureLines {
    param([string]$LogPath, [string]$Key)
    $result = @()
    if (-not (Test-Path -LiteralPath $LogPath)) { return $result }
    $lines = @(Get-Content -LiteralPath $LogPath -Encoding UTF8 -ErrorAction SilentlyContinue)
    foreach ($line in $lines) {
        if ($null -eq $line) { continue }
        $text = [string]$line
        if ($text -cmatch 'FAILED') { $result += $text.TrimEnd(); continue }
        if ($text -cmatch '^error\[') { $result += $text.TrimEnd(); continue }
        if ($text -cmatch '^error: ') { $result += $text.TrimEnd(); continue }
        if ($text -cmatch 'panicked at ') { $result += $text.TrimEnd(); continue }
        if (($Key -eq 'fmt') -and ($text -cmatch '^Diff in ')) { $result += $text.TrimEnd(); continue }
        if (($Key -eq 'deny') -and ($text -cmatch '^error')) { $result += $text.TrimEnd(); continue }
    }
    return $result
}

# 失败步骤没有命中提取模式时，退回读取日志末尾几行（例如 cargo 元数据错误/deny 工具错误）。
function Get-GateLogTail {
    param([string]$LogPath, [int]$Lines = 8)
    if (-not (Test-Path -LiteralPath $LogPath)) { return @() }
    $all = @(Get-Content -LiteralPath $LogPath -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
    if ($all.Count -eq 0) { return @() }
    $start = [Math]::Max(0, $all.Count - $Lines)
    return @($all[$start..($all.Count - 1)])
}

# 汇总测试目标结果行：test result: ok/FAILED. N passed; N failed; N ignored。
function Get-GateTestTotals {
    param([string]$LogPath)
    $passed = 0; $failed = 0; $ignored = 0; $resultLines = 0
    if (-not (Test-Path -LiteralPath $LogPath)) {
        return [pscustomobject]@{ passed = 0; failed = 0; ignored = 0; result_lines = 0 }
    }
    $lines = @(Get-Content -LiteralPath $LogPath -Encoding UTF8 -ErrorAction SilentlyContinue)
    foreach ($line in $lines) {
        if ([string]$line -match '^test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored') {
            $passed += [int]$Matches[2]
            $failed += [int]$Matches[3]
            $ignored += [int]$Matches[4]
            $resultLines += 1
        }
    }
    return [pscustomobject]@{ passed = $passed; failed = $failed; ignored = $ignored; result_lines = $resultLines }
}

# 用本次 gate 的唯一 label 在共享日志根（index.jsonl 优先，runs/ 扫描兜底）找回该步的完整日志路径。
function Find-GateRunRecord {
    param([string]$LogRoot, [string]$Label)
    $indexPath = Join-Path $LogRoot 'index.jsonl'
    if (Test-Path -LiteralPath $indexPath) {
        $lines = @(Get-Content -LiteralPath $indexPath -Encoding UTF8 -ErrorAction SilentlyContinue)
        for ($i = $lines.Count - 1; $i -ge 0; $i--) {
            $line = [string]$lines[$i]
            if ([string]::IsNullOrWhiteSpace($line)) { continue }
            $o = $null
            try { $o = $line | ConvertFrom-Json } catch { $o = $null }
            if ($null -eq $o) { continue }
            if (([string]$o.label) -ne $Label) { continue }
            $logPath = [string]$o.log_path
            if (-not $logPath) { continue }
            $runDir = Split-Path -Parent $logPath
            return [pscustomobject]@{ run_id = [string]$o.run_id; log = $logPath; stdout = (Join-Path $runDir 'stdout.out'); stderr = (Join-Path $runDir 'stderr.err') }
        }
    }
    $runsDir = Join-Path $LogRoot 'runs'
    if (Test-Path -LiteralPath $runsDir) {
        $dirs = @(Get-ChildItem -LiteralPath $runsDir -Directory -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending)
        foreach ($d in $dirs) {
            $metaPath = Join-Path $d.FullName 'meta.json'
            if (-not (Test-Path -LiteralPath $metaPath)) { continue }
            $m = $null
            try { $m = (Get-Content -LiteralPath $metaPath -Raw -Encoding UTF8) | ConvertFrom-Json } catch { $m = $null }
            if ($null -eq $m) { continue }
            if (([string]$m.label) -ne $Label) { continue }
            return [pscustomobject]@{ run_id = [string]$m.run_id; log = (Join-Path $d.FullName 'log.txt'); stdout = (Join-Path $d.FullName 'stdout.out'); stderr = (Join-Path $d.FullName 'stderr.err') }
        }
    }
    return $null
}

if ($Help) { Show-GelvGateUsage; exit 0 }

# ---------------- 定位仓库与快照 ----------------
if (-not $RepoRoot) { $RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot) }
if (-not (Test-Path -LiteralPath $RepoRoot)) { Write-Host ('[gelv-gate] repo root not found: ' + $RepoRoot); exit 64 }
$RepoRoot = (Resolve-Path -LiteralPath $RepoRoot).Path
$inside = & git -C $RepoRoot rev-parse --is-inside-work-tree 2>$null
if (($LASTEXITCODE -ne 0) -or (([string]$inside).Trim() -ne 'true')) { Write-Host ('[gelv-gate] not a git worktree: ' + $RepoRoot); exit 64 }
$headFull = ([string](& git -C $RepoRoot rev-parse HEAD 2>$null)).Trim()
if (-not $headFull) { Write-Host '[gelv-gate] cannot resolve HEAD'; exit 64 }
$branch = ([string](& git -C $RepoRoot rev-parse --abbrev-ref HEAD 2>$null)).Trim()
if (-not $Snapshot) { $Snapshot = $headFull }
$snapRaw = & git -C $RepoRoot rev-parse --verify ($Snapshot + '^{commit}') 2>$null
if (($LASTEXITCODE -ne 0) -or (-not $snapRaw)) { Write-Host ('[gelv-gate] cannot resolve snapshot commit: ' + $Snapshot); exit 64 }
$snapFull = ([string]$snapRaw).Trim()
$snapShort = $snapFull.Substring(0, [Math]::Min(7, $snapFull.Length))
$headShort = $headFull.Substring(0, [Math]::Min(7, $headFull.Length))
$snapMatchesHead = ($snapFull -eq $headFull)
if (-not $snapMatchesHead) { Write-Host ('[gelv-gate] warning: snapshot ' + $snapShort + ' differs from HEAD ' + $headShort + '; the working tree at HEAD is what will be built') }
$snapSubject = ([string](& git -C $RepoRoot log -1 --format=%s $snapFull 2>$null)).Trim()
$dirtyLines = @(& git -C $RepoRoot status --porcelain 2>$null)
$dirtyCount = $dirtyLines.Count

$gateStart = Get-Date
$stamp = $gateStart.ToString('yyyyMMdd-HHmmss')
$logRoot = Get-GelvLogRoot
$gateId = 'gate-' + $snapShort + '-' + $stamp
if (-not $OutDir) { $OutDir = Join-Path $logRoot $gateId }
$OutDir = [System.IO.Path]::GetFullPath($OutDir)
$summaryPath = Join-Path $OutDir 'summary.md'

$steps = @(
    [pscustomobject]@{ key = 'fmt'; command = 'cargo fmt --all -- --check' },
    [pscustomobject]@{ key = 'clippy'; command = 'cargo clippy --workspace --all-targets --all-features --locked -- -D warnings' },
    [pscustomobject]@{ key = 'test'; command = 'cargo test --workspace --locked --no-fail-fast' },
    [pscustomobject]@{ key = 'deny'; command = 'cargo deny check' }
)

$shellExe = 'powershell.exe'
if ($PSVersionTable.PSEdition -eq 'Core') { $shellExe = 'pwsh.exe' }
$devScript = Join-Path $PSScriptRoot 'gelv-dev.ps1'
if (-not (Test-Path -LiteralPath $devScript)) { Write-Host ('[gelv-gate] missing wrapper: ' + $devScript); exit 64 }

$rustcVersion = ''
$cargoVersion = ''
try { $rustcVersion = ([string](& rustc --version 2>$null)).Trim() } catch { $rustcVersion = '' }
try { $cargoVersion = ([string](& cargo --version 2>$null)).Trim() } catch { $cargoVersion = '' }
$osVersion = [System.Environment]::OSVersion.VersionString
$psVersion = $PSVersionTable.PSVersion.ToString()

if ($DryRun) {
    Write-Host '===== gelv-gate dry run (nothing executed) ====='
    Write-Host ('repo root:    ' + $RepoRoot);
    Write-Host ('branch:       ' + $branch);
    Write-Host ('HEAD:         ' + $headFull);
    Write-Host ('snapshot:     ' + $snapFull + ' (' + $snapShort + ') matches_head=' + [string]$snapMatchesHead);
    Write-Host ('subject:      ' + $snapSubject);
    Write-Host ('dirty paths:  ' + $dirtyCount);
    Write-Host ('log root:     ' + $logRoot);
    Write-Host ('out dir:      ' + $OutDir);
    Write-Host ('jobs:         ' + $Jobs + '  build_lock=' + [string](-not $NoBuildLock) + '  timeout_sec=' + $TimeoutSec + '  lock_timeout_sec=' + $LockTimeoutSec);
    Write-Host 'steps:';
    $dryIndex = 0;
    foreach ($step in $steps) {
        $dryIndex += 1;
        Write-Host ('  ' + $dryIndex + ') [' + $step.key + '] ' + $step.command + '  ->  ' + (Join-Path $OutDir ($step.key + '.log')));
    }
    Write-Host ('summary:      ' + $summaryPath);
    exit 0
}

if (-not (Test-Path -LiteralPath $OutDir)) { New-Item -ItemType Directory -Path $OutDir -Force | Out-Null }
if ($dirtyCount -gt 0) {
    Write-Host ('[gelv-gate] warning: worktree has ' + $dirtyCount + ' uncommitted path(s); results are for the working tree, not only the snapshot commit')
}
Write-Host ('[gelv-gate] snapshot ' + $snapShort + ' (HEAD ' + $headShort + ', branch ' + $branch + ') in ' + $RepoRoot)
Write-Host ('[gelv-gate] out dir: ' + $OutDir)

$stepResults = @()
Push-Location -LiteralPath $RepoRoot
try {
    foreach ($step in $steps) {
        $label = $gateId + '-' + $step.key
        $stepStart = Get-Date
        Write-Host ''
        Write-Host ('[gelv-gate] ===== step ' + $step.key + ': ' + $step.command + ' =====')
        $devArgs = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $devScript, '-Run', $step.command, '-Lane', 'verifier', '-Task', 'gate', '-Label', $label, '-Jobs', [string]$Jobs)
        if ($NoBuildLock) { $devArgs += '-NoBuildLock' }
        if ($TimeoutSec -gt 0) { $devArgs += @('-TimeoutSec', [string]$TimeoutSec) }
        if ($LockTimeoutSec -gt 0) { $devArgs += @('-LockTimeoutSec', [string]$LockTimeoutSec) }
        & $shellExe @devArgs
        $code = $LASTEXITCODE
        if ($null -eq $code) { $code = 1 }
        $code = [int]$code
        $durationSec = [math]::Round(((Get-Date) - $stepStart).TotalSeconds, 1)
        $record = Find-GateRunRecord -LogRoot $logRoot -Label $label
        $stepLog = Join-Path $OutDir ($step.key + '.log')
        $runId = ''
        if (($null -ne $record) -and $record.log -and (Test-Path -LiteralPath $record.log)) {
            Copy-Item -LiteralPath $record.log -Destination $stepLog -Force
            $runId = [string]$record.run_id
        } else {
            $note = 'no wrapper log captured for step ' + $step.key + ' (exit=' + $code + '); see console output or ' + $logRoot
            [System.IO.File]::WriteAllText($stepLog, ($note + [Environment]::NewLine), (New-Object System.Text.UTF8Encoding($false)))
        }
        $failures = @(Get-GateFailureLines -LogPath $stepLog -Key $step.key)
        $totals = $null
        if ($step.key -eq 'test') { $totals = Get-GateTestTotals -LogPath $stepLog }
        $status = 'FAIL'
        if ($code -eq 0) { $status = 'PASS' }
        if ($code -eq 75) { $status = 'LOCK_TIMEOUT' }
        if ($code -eq 124) { $status = 'TIMEOUT' }
        $stepResults += [pscustomobject]@{ key = [string]$step.key; command = [string]$step.command; exit_code = $code; duration_sec = $durationSec; status = $status; log = $stepLog; run_id = $runId; failures = $failures; totals = $totals }
        Write-Host ('[gelv-gate] step ' + $step.key + ' done: exit=' + $code + ' status=' + $status + ' duration=' + $durationSec + 's')
        if ($code -eq 75) { Write-Host '[gelv-gate] build lock wait timed out (75); stopping remaining steps'; break }
    }
} finally {
    Pop-Location
}

# 未运行的步骤（仅构建锁等待超时会发生）按原顺序补记。
$ranKeys = @($stepResults | ForEach-Object { $_.key })
foreach ($step in $steps) {
    if ($ranKeys -notcontains $step.key) {
        $stepResults += [pscustomobject]@{ key = [string]$step.key; command = [string]$step.command; exit_code = $null; duration_sec = $null; status = 'NOT_RUN'; log = ''; run_id = ''; failures = @(); totals = $null }
    }
}
$overallCode = 0
foreach ($r in $stepResults) {
    if ($r.status -eq 'LOCK_TIMEOUT') { $overallCode = 75 }
    elseif (($r.status -ne 'PASS') -and ($overallCode -eq 0)) { $overallCode = 1 }
}
$overallLabel = 'PASS'
if ($overallCode -eq 1) { $overallLabel = 'FAIL' }
if ($overallCode -eq 75) { $overallLabel = 'LOCK_TIMEOUT' }
$totalDuration = [math]::Round(((Get-Date) - $gateStart).TotalSeconds, 1)

# ---------------- summary.md ----------------
$md = New-Object System.Collections.ArrayList
[void]$md.Add('# Gate verification summary');
[void]$md.Add('');
[void]$md.Add('- **Result**: ' + $overallLabel + ' (gate exit code ' + $overallCode + ')');
[void]$md.Add('- **Snapshot**: ' + $snapFull + ' (' + $snapShort + ') — ' + $snapSubject);
[void]$md.Add('- **HEAD at run**: ' + $headFull + ' (' + $headShort + ', branch ' + $branch + ') — snapshot matches HEAD: ' + [string]$snapMatchesHead);
[void]$md.Add('- **Repository root**: ' + $RepoRoot);
[void]$md.Add('- **Worktree status**: ' + $(if ($dirtyCount -eq 0) { 'clean' } else { 'dirty (' + $dirtyCount + ' path(s))' }));
[void]$md.Add('- **Gate started**: ' + $gateStart.ToString('yyyy-MM-dd HH:mm:ss'));
[void]$md.Add('- **Total duration**: ' + $totalDuration + ' s (' + [math]::Round($totalDuration / 60.0, 1) + ' min)');
[void]$md.Add('- **OutDir**: ' + $OutDir);
[void]$md.Add('- **Jobs**: ' + $Jobs + ' (CARGO_BUILD_JOBS via scripts/dev/gelv-dev.ps1; wrapper BelowNormal priority)');
[void]$md.Add('- **Build lock**: ' + $(if ($NoBuildLock) { 'disabled (-NoBuildLock)' } else { 'enabled (.git/gelv-build.lock, per step)' }) + '; LockTimeoutSec=' + $LockTimeoutSec + '; TimeoutSec=' + $TimeoutSec);
[void]$md.Add('- **Versions**: ' + $rustcVersion + '; ' + $cargoVersion);
[void]$md.Add('- **Environment**: ' + $osVersion + '; PowerShell ' + $psVersion + ' (wrapper shell: ' + $shellExe + ')');
[void]$md.Add('- **Wrapper**: scripts/dev/gelv-dev.ps1 -Run (lane=verifier, task=gate); every step log copied here from the shared log root ' + $logRoot);
[void]$md.Add('');
[void]$md.Add('## Results');
[void]$md.Add('');
[void]$md.Add('| # | Step | Command | Exit | Duration (s) | Status | Log |');
[void]$md.Add('| --- | --- | --- | --- | --- | --- | --- |');
$rowIndex = 0
foreach ($r in $stepResults) {
    $rowIndex += 1
    $exitText = '-'; if ($null -ne $r.exit_code) { $exitText = [string]$r.exit_code }
    $durText = '-'; if ($null -ne $r.duration_sec) { $durText = [string]$r.duration_sec }
    $logText = '-'; if ($r.log) { $logText = '[' + $r.key + '.log](' + $r.key + '.log)' }
    [void]$md.Add('| ' + $rowIndex + ' | ' + $r.key + ' | `' + $r.command + '` | ' + $exitText + ' | ' + $durText + ' | ' + $r.status + ' | ' + $logText + ' |');
}
[void]$md.Add('');
$testResult = $null
foreach ($r in $stepResults) { if ($r.key -eq 'test') { $testResult = $r } }
if (($null -ne $testResult) -and ($null -ne $testResult.totals)) {
    [void]$md.Add('- Test totals (parsed from `test result:` lines): passed=' + $testResult.totals.passed + ', failed=' + $testResult.totals.failed + ', ignored=' + $testResult.totals.ignored + ', result lines=' + $testResult.totals.result_lines);
}
foreach ($r in $stepResults) {
    if ($r.run_id) { [void]$md.Add('- ' + $r.key + ' wrapper run_id: `' + $r.run_id + '`'); }
}
[void]$md.Add('');
[void]$md.Add('## Failed targets and tests (extracted from step logs)');
[void]$md.Add('');
[void]$md.Add('Extraction patterns (case-sensitive where needed): `FAILED`, `test result: FAILED`, `error[`, `error: `, `panicked at `, fmt `Diff in `.');
[void]$md.Add('');
$anyFailureLines = $false
foreach ($r in $stepResults) {
    $fails = @($r.failures)
    if (($r.status -ne 'PASS') -and ($fails.Count -eq 0)) {
        $anyFailureLines = $true
        [void]$md.Add('### ' + $r.key);
        [void]$md.Add('');
        $exitShown = '-'; if ($null -ne $r.exit_code) { $exitShown = [string]$r.exit_code }
        [void]$md.Add('- status ' + $r.status + ', exit ' + $exitShown + ': no matching failure lines extracted; see `' + $r.key + '.log` (or the console output for lock/timeout).');
        $tail = @(Get-GateLogTail -LogPath $r.log -Lines 8)
        if ($tail.Count -gt 0) {
            [void]$md.Add('- last lines of `' + $r.key + '.log`:');
            foreach ($t in $tail) {
                $tText = [string]$t
                if ($tText.Length -gt 300) { $tText = $tText.Substring(0, 300) + '...' }
                [void]$md.Add('  - ' + $tText);
            }
        }
        [void]$md.Add('');
        continue
    }
    if ($fails.Count -eq 0) { continue }
    $anyFailureLines = $true
    [void]$md.Add('### ' + $r.key);
    [void]$md.Add('');
    $shown = 0
    foreach ($f in $fails) {
        if ($shown -ge 120) { [void]$md.Add('- ... (' + ($fails.Count - 120) + ' more matching lines; see `' + $r.key + '.log`)'); break }
        $text = [string]$f
        if ($text.Length -gt 400) { $text = $text.Substring(0, 400) + '...' }
        [void]$md.Add('- ' + $text);
        $shown += 1
    }
    [void]$md.Add('');
}
if (-not $anyFailureLines) { [void]$md.Add('(none: no failure lines extracted)'); [void]$md.Add('') }
[void]$md.Add('## Known flaky candidates (re-run singly 1-2 times before calling a failure)');
[void]$md.Add('');
[void]$md.Add('runtime_window, runtime_window_text, runtime_interaction, view_geometry_interaction, input_script, component_behavior*, overlays_wiring* (real-window frame/pixel timing); see `docs/notes/2026-12-27/2026-12-27-gate-runbook.md`.');
[void]$md.Add('');
[void]$md.Add('## Logs');
[void]$md.Add('');
foreach ($r in $stepResults) {
    if ($r.log) { [void]$md.Add('- `' + $r.key + '.log`: full captured output of step ' + $r.key + ' (copied from the wrapper run log)'); }
}
[void]$md.Add('- Shared log root: `' + $logRoot + '` (`scripts/dev/gelv-logs.ps1 -Lane verifier -Task gate -List` / `-Grep` / `-Failures`)');

$mdArray = @($md)
[System.IO.File]::WriteAllLines($summaryPath, [string[]]$mdArray, (New-Object System.Text.UTF8Encoding($false)))

# ---------------- 控制台摘要 ----------------
Write-Host ''
Write-Host '===== gelv-gate summary ====='
Write-Host ('snapshot: ' + $snapShort + '  HEAD: ' + $headShort + '  match: ' + [string]$snapMatchesHead + '  branch: ' + $branch)
Write-Host ('out dir : ' + $OutDir)
Write-Host ''
Write-Host 'step      exit  duration     status         log'
foreach ($r in $stepResults) {
    $exitText = '-'; if ($null -ne $r.exit_code) { $exitText = [string]$r.exit_code }
    $durText = '-'; if ($null -ne $r.duration_sec) { $durText = [string]$r.duration_sec + 's' }
    $logName = '-'; if ($r.log) { $logName = $r.key + '.log' }
    Write-Host (($r.key.PadRight(9)) + ' ' + ($exitText.PadRight(5)) + ' ' + ($durText.PadRight(12)) + ' ' + ($r.status.PadRight(14)) + ' ' + $logName)
}
if (($null -ne $testResult) -and ($null -ne $testResult.totals)) {
    Write-Host ('test totals: passed=' + $testResult.totals.passed + ' failed=' + $testResult.totals.failed + ' ignored=' + $testResult.totals.ignored + ' result_lines=' + $testResult.totals.result_lines)
}
foreach ($r in $stepResults) {
    if ($r.status -eq 'PASS') { continue }
    $fails = @($r.failures)
    if ($fails.Count -gt 0) { continue }
    $tail = @(Get-GateLogTail -LogPath $r.log -Lines 5)
    Write-Host ('--- ' + $r.key + ': ' + $r.status + ', no extraction match; last ' + $tail.Count + ' line(s) of ' + $r.key + '.log ---')
    foreach ($t in $tail) {
        $text = [string]$t
        if ($text.Length -gt 240) { $text = $text.Substring(0, 240) + '...' }
        Write-Host ('  ' + $text)
    }
}
$printedFail = 0
foreach ($r in $stepResults) {
    $fails = @($r.failures)
    if ($fails.Count -eq 0) { continue }
    Write-Host ('--- ' + $r.key + ': ' + $fails.Count + ' matching failure line(s); first ' + [Math]::Min(12, $fails.Count) + ' shown, full list in summary.md ---')
    $shown = 0
    foreach ($f in $fails) {
        if ($shown -ge 12) { break }
        $text = [string]$f
        if ($text.Length -gt 240) { $text = $text.Substring(0, 240) + '...' }
        Write-Host ('  ' + $text)
        $shown += 1
    }
    $printedFail += 1
}
Write-Host ''
Write-Host ('total duration: ' + $totalDuration + 's')
Write-Host ('summary: ' + $summaryPath)
Write-Host ('RESULT: ' + $overallLabel + ' (exit ' + $overallCode + ')')
exit $overallCode
