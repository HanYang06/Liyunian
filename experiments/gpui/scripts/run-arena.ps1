#requires -Version 7.0
# 重跑 M3 擂台 GPUI：token 冒烟、真实窗口截图（四 profile / 100-200% 缩放 / 紧凑布局 / 浮层 / override）、
# 确定性、启动耗时、bench、内存采样与 UIA 冒烟。会短暂弹出真实窗口。
# 用法：pwsh -NoProfile -File scripts/run-arena.ps1 [-SkipBuild] [-SkipUia] [-SkipMemory]
param([switch]$SkipBuild, [switch]$SkipUia, [switch]$SkipMemory)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$env:CARGO_TERM_COLOR = 'never'
if (Test-Path (Join-Path $root '.cargo-home')) { $env:CARGO_HOME = (Join-Path $root '.cargo-home') }
$arenaDir = Join-Path $root 'evidence/arena'
$shotDir = Join-Path $arenaDir 'screenshots'
$analysisDir = Join-Path $arenaDir 'analysis'
$logDir = Join-Path $root 'evidence/logs'
foreach ($d in @($arenaDir, $shotDir, $analysisDir, $logDir)) { New-Item -ItemType Directory -Force -Path $d | Out-Null }
$exe = Join-Path $root 'target/debug/arena.exe'

function Invoke-Arena([string]$name, [string[]]$rest) {
    Write-Host ">>> $name"
    $log = Join-Path $logDir "arena-$name.log"
    & cargo run -q --bin arena --offline -- @rest 2>&1 | Tee-Object -FilePath $log | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "$name 失败 (exit $LASTEXITCODE)，见 $log" }
}
function Read-Json([string]$relative) { return Get-Content (Join-Path $root $relative) -Raw | ConvertFrom-Json }
$results = [ordered]@{}
function Record([string]$name, [bool]$pass, [string]$note = '') {
    $results[$name] = @{ pass = $pass; note = $note }
    $tag = if ($pass) { 'PASS' } else { 'FAIL' }
    Write-Host ("[{0}] {1} {2}" -f $tag, $name, $note)
}

if (-not $SkipBuild) {
    Write-Host '>>> build arena'
    & cargo build --bin arena --offline 2>&1 | Tee-Object -FilePath (Join-Path $logDir 'arena-build-final.log') | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'arena 构建失败' }
}

# 1) token 系统冒烟（不需要窗口）
Invoke-Arena 'tokens' @('--mode', 'tokens')
$tokens = Read-Json 'evidence/arena/analysis/tokens.json'
Record 'tokens.all_pass' ([bool]$tokens.all_pass)
foreach ($c in $tokens.checks) { Record "tokens.$($c.name)" ([bool]$c.pass) }

# 1b) 字体注册表 / 字重匹配 / emoji 回退与 CBDT 实测
Invoke-Arena 'fonts' @('--mode', 'fonts', '--profile', 'light', '--scale', '1.0', '--out', 'fonts')
$fonts = Read-Json 'evidence/arena/analysis/fonts.json'
Record 'fonts.probe_ran' ([bool]($fonts.weight_checks.Count -eq 3))
foreach ($w in $fonts.weight_checks) {
    $familyKey = ($w.family -replace ' ', '_')
    Record ("fonts.weight_distinct.$familyKey") ([bool]$w.weights_distinct) (($w.widths_400_500_600 | ForEach-Object { [math]::Round($_, 2) }) -join '/')
}
$uiFams = @($fonts.emoji_via_body.summary.used_families)
$emojiFams = @($fonts.emoji_via_emoji_role.summary.used_families)
Record 'fonts.emoji_fixture_no_tofu' ([int]$fonts.emoji_via_body.summary.total_tofu_glyphs -eq 0) ("tofu=" + $fonts.emoji_via_body.summary.total_tofu_glyphs)
Record 'fonts.ui_chain_any_emoji_flag' ([bool]$fonts.emoji_via_body.summary.any_is_emoji) ("ui_chain_any_is_emoji=" + $fonts.emoji_via_body.summary.any_is_emoji)
Record 'fonts.packaged_noto_fallbacks_unused_in_ui_chain' (((($uiFams -contains 'Segoe UI Symbol') -or ($uiFams -contains 'Segoe UI Emoji'))) -and -not ($uiFams -contains 'Noto Color Emoji') -and -not ($uiFams -contains 'Noto Emoji') -and -not ($uiFams -contains 'Noto Sans Symbols 2') -and -not ($uiFams -contains 'Noto Sans Math')) ("ui_chain_used=" + ($uiFams -join ','))
Record 'fonts.emoji_role_primary_noto_color_emoji' (($emojiFams.Count -ge 1) -and ($emojiFams[0] -eq 'Noto Color Emoji') -and [bool]$fonts.emoji_via_emoji_role.summary.any_is_emoji) ("emoji_role_used=" + ($emojiFams -join ','))
Record 'fonts.emoji_role_no_tofu' ([int]$fonts.emoji_via_emoji_role.summary.total_tofu_glyphs -eq 0) ("tofu=" + $fonts.emoji_via_emoji_role.summary.total_tofu_glyphs)
$legacy = $fonts.legacy_weight_family_names_present
Record 'fonts.legacy_weight_family_names_absent' (-not ($legacy.'Inter Medium' -or $legacy.'Inter SemiBold' -or $legacy.'Noto Sans SC Medium' -or $legacy.'Noto Sans SC SemiBold')) ("present=" + ((($legacy.PSObject.Properties | Where-Object { $_.Value }) | ForEach-Object { $_.Name }) -join ','))
$cjkFams = @($fonts.cjk_checks | ForEach-Object { $_.runs } | ForEach-Object { $_.family } | Sort-Object -Unique)
Record 'fonts.cjk_falls_back_to_noto_sans_sc' (($cjkFams -contains 'Noto Sans SC') -and ($cjkFams.Count -le 3)) ("cjk_families=" + ($cjkFams -join ','))
$cjkTofu = ($fonts.cjk_checks | ForEach-Object { $_.runs } | ForEach-Object { [int]$_.tofu_glyphs } | Measure-Object -Sum).Sum
Record 'fonts.cjk_no_tofu' ($cjkTofu -eq 0) ("tofu=" + $cjkTofu)
$cjkBounds = @($fonts.cjk_weight_probe | ForEach-Object { [math]::Round([double]$_.glyph_bounds_li_20px.h, 3) })
Record 'fonts.cjk_fallback_weight_follows' (($cjkBounds.Count -eq 3) -and ($cjkBounds[0] -lt $cjkBounds[1]) -and ($cjkBounds[1] -lt $cjkBounds[2])) ("li_glyph_bounds_h_20px=" + ($cjkBounds -join '/'))
$metricsJson = ($fonts.weight_checks | ForEach-Object { $_.family + ':' + (($_.distinct_signals.PSObject.Properties | Where-Object { $_.Value } | ForEach-Object { $_.Name }) -join '+') }) -join '; '
Record 'fonts.weight_distinct_signals_recorded' ([bool]$metricsJson) $metricsJson

# 2) 截图矩阵
$shots = @(
    @('light-100', @('--mode','shot','--profile','light','--scale','1.0','--out','light-100')),
    @('dark-100', @('--mode','shot','--profile','dark','--scale','1.0','--out','dark-100')),
    @('light-high-100', @('--mode','shot','--profile','light-high','--scale','1.0','--out','light-high-100')),
    @('dark-high-100', @('--mode','shot','--profile','dark-high','--scale','1.0','--out','dark-high-100')),
    @('light-125', @('--mode','shot','--profile','light','--scale','1.25','--out','light-125')),
    @('light-150', @('--mode','shot','--profile','light','--scale','1.5','--out','light-150')),
    @('light-200', @('--mode','shot','--profile','light','--scale','2.0','--out','light-200')),
    @('light-compact', @('--mode','shot','--profile','light','--scale','1.0','--window','600x800','--out','light-compact')),
    @('light-compact-bottom', @('--mode','shot','--profile','light','--scale','1.0','--window','600x800','--wheel','80','--out','light-compact-bottom')),
    @('light-override', @('--mode','shot','--profile','light','--scale','1.0','--override','--out','light-override')),
    @('light-palette', @('--mode','shot','--profile','light','--scale','1.0','--overlay','palette','--out','light-palette')),
    @('light-modal', @('--mode','shot','--profile','light','--scale','1.0','--overlay','modal','--out','light-modal')),
    @('dark-toast', @('--mode','shot','--profile','dark','--scale','1.0','--overlay','toast','--out','dark-toast')),
    @('light-100-run2', @('--mode','shot','--profile','light','--scale','1.0','--out','light-100-run2'))
)
foreach ($shot in $shots) { Invoke-Arena $shot[0] $shot[1] }
foreach ($shot in $shots) {
    $png = Join-Path $shotDir ($shot[0] + '.png')
    $meta = Join-Path $analysisDir ($shot[0] + '.json')
    Record "shot.$($shot[0])" ((Test-Path $png) -and (Test-Path $meta))
}

# 2b) emoji 呈现像素分析（light-100 截图）
Invoke-Arena 'pixels' @('--mode','pixels','--a', (Join-Path $shotDir 'light-100.png'), '--out','emoji-pixels')
$px = Read-Json 'evidence/arena/analysis/emoji-pixels.json'
Record 'pixels.ui_chain_emoji_ink' ([int]$px.ui_chain_line.ink_pixels -gt 2000) ("ink=" + $px.ui_chain_line.ink_pixels)
Record 'pixels.ui_chain_has_colored_glyph' (@($px.ui_chain_line.vivid_colored_components).Count -ge 1) ("colored_components=" + @($px.ui_chain_line.vivid_colored_components).Count + ' areas=' + ((@($px.ui_chain_line.vivid_colored_components) | ForEach-Object { $_.area_px }) -join ','))
Record 'pixels.emoji_role_line_label_ink' ([int]$px.emoji_role_line.ink_pixels -gt 500) ("label_ink=" + $px.emoji_role_line.ink_pixels)
Record 'pixels.emoji_role_line_blank_right_of_label' ([int]$px.emoji_role_line.ink_pixels_right_of_label -eq 0) ("right_of_label_ink=" + $px.emoji_role_line.ink_pixels_right_of_label + ' label_end_x=' + $px.emoji_role_line.label_end_x)

# 3) 确定性 + 传播 diff
Invoke-Arena 'diff-determinism' @('--mode','diff','--a', (Join-Path $shotDir 'light-100.png'), '--b', (Join-Path $shotDir 'light-100-run2.png'), '--out','diff-determinism')
$d1 = Read-Json 'evidence/arena/analysis/diff-determinism.json'
Record 'determinism.light-100-png' ([bool]$d1.same_size -and [int]$d1.diff_pixels -eq 0) ("diff_pixels=" + $d1.diff_pixels)
Invoke-Arena 'diff-light-dark' @('--mode','diff','--a', (Join-Path $shotDir 'light-100.png'), '--b', (Join-Path $shotDir 'dark-100.png'), '--out','diff-light-dark')
$d2 = Read-Json 'evidence/arena/analysis/diff-light-dark.json'
Record 'themes.light_vs_dark_differs' ([bool]$d2.same_size -and [int]$d2.diff_pixels -gt 50000) ("diff_ratio=" + $d2.diff_ratio)
Invoke-Arena 'diff-light-override' @('--mode','diff','--a', (Join-Path $shotDir 'light-100.png'), '--b', (Join-Path $shotDir 'light-override.png'), '--out','diff-light-override')
$d3 = Read-Json 'evidence/arena/analysis/diff-light-override.json'
Record 'tokens.override_propagates_to_pixels' ([bool]$d3.same_size -and [int]$d3.diff_pixels -gt 1000) ("diff_pixels=" + $d3.diff_pixels)
$light = Read-Json 'evidence/arena/analysis/light-100.json'
$dark = Read-Json 'evidence/arena/analysis/dark-100.json'
Record 'tokens.profile_switch_same_geometry' ([bool]$light.same_size -or ($light.image.w -eq $dark.image.w -and $light.image.h -eq $dark.image.h)) ("light=$($light.image.w)x$($light.image.h) dark=$($dark.image.w)x$($dark.image.h)")

# 4) 启动耗时（进程起点 → 首帧 on_next_frame 回调）
$starts = @()
foreach ($i in 1..3) {
    Invoke-Arena "startup-$i" @('--mode','startup','--profile','light','--scale','1.0','--out',"startup-$i")
    $s = Read-Json "evidence/arena/analysis/startup-$i.json"
    $starts += [double]$s.first_frame_ms
}
$startup = [ordered]@{ runs_ms = $starts; min_ms = ($starts | Measure-Object -Minimum).Minimum; max_ms = ($starts | Measure-Object -Maximum).Maximum; avg_ms = ($starts | Measure-Object -Average).Average; note = '进程起点(main 入口)到第一次 on_next_frame 回调；3 次独立进程；未清 OS 文件缓存，非严格冷启动' }
$startup | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8 (Join-Path $analysisDir 'startup-summary.json')
Record 'startup.first_frame_measured' (($starts | Where-Object { $_ -gt 0 }).Count -eq 3) ("avg_ms=" + [math]::Round($startup.avg_ms,1))

# 5) bench：输入/滚动延迟
Invoke-Arena 'bench' @('--mode','bench','--profile','light','--scale','1.0','--out','bench')
$bench = Read-Json 'evidence/arena/analysis/bench.json'
Record 'bench.typing_samples' ([int]$bench.typing.latency_ms.count -ge 30) ("count=$($bench.typing.latency_ms.count) avg=$([math]::Round($bench.typing.latency_ms.avg,2))ms p95=$([math]::Round($bench.typing.latency_ms.p95,2))ms")
Record 'bench.scroll_samples' ([int]$bench.scroll.latency_ms.count -ge 30) ("count=$($bench.scroll.latency_ms.count) avg=$([math]::Round($bench.scroll.latency_ms.avg,2))ms p95=$([math]::Round($bench.scroll.latency_ms.p95,2))ms rows_per_frame_avg=$([math]::Round($bench.scroll.rows_built_per_frame_avg,2))")
Record 'bench.jump_to_9000_virtualized' ([int]$bench.jump_to_9000.rows_built -gt 0 -and [int]$bench.jump_to_9000.rows_built -lt 100 -and [int]$bench.jump_to_9000.selected_after_jump -eq 9000) ("rows_built=$($bench.jump_to_9000.rows_built) latency=$([math]::Round($bench.jump_to_9000.latency_ms,2))ms")

# 6) 内存采样（外部 PS 采样 WorkingSet / PrivateMemory；idle vs heavy）
if (-not $SkipMemory) {
    foreach ($scenario in @('idle', 'heavy')) {
        $p = Start-Process -FilePath $exe -ArgumentList @('--mode','stay','--profile','light','--scale','1.0','--scenario',$scenario,'--seconds','10') -PassThru
        $samples = @()
        foreach ($at in @(2, 4, 6, 8)) {
            Start-Sleep -Seconds 2
            $proc = Get-Process -Id $p.Id -ErrorAction SilentlyContinue
            if (-not $proc) { break }
            $samples += [ordered]@{ t_s = $at; working_set_mb = [math]::Round($proc.WorkingSet64 / 1MB, 1); private_mb = [math]::Round($proc.PrivateMemorySize64 / 1MB, 1); cpu_s = [math]::Round($proc.CPU, 2) }
        }
        $p.WaitForExit(30000) | Out-Null
        $mem = [ordered]@{ scenario = $scenario; profile = 'light'; ui_scale = 1.0; samples = $samples; note = 'WorkingSet64/PrivateMemorySize64 由 PowerShell Get-Process 外部采样；idle=页面静止；heavy=跳到第 9000 项后每 ~8ms 派发滚动（±90px/步，24 步换向）持续刷新，驱动每帧重建可见行' }
        $mem | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 (Join-Path $analysisDir "memory-$scenario.json")
        $last = $samples | Select-Object -Last 1
        if ($last) { Record "memory.$scenario" ($last.working_set_mb -gt 20) ("working_set_mb=$($last.working_set_mb) private_mb=$($last.private_mb)") } else { Record "memory.$scenario" $false 'no samples' }
    }
}

# 7) UIA 冒烟
if (-not $SkipUia) {
    $app = Start-Process -FilePath $exe -ArgumentList @('--mode','uia','--profile','light','--scale','1.0','--seconds','22') -PassThru
    Start-Sleep -Seconds 3
    pwsh -NoProfile -File (Join-Path $PSScriptRoot 'arena-uia.ps1') 2>&1 | Tee-Object -FilePath (Join-Path $logDir 'arena-uia-inspect.log') | Out-Null
    $uiaExit = $LASTEXITCODE
    $app.WaitForExit(40000) | Out-Null
    $summaryPath = Join-Path $arenaDir 'uia-summary.txt'
    if (Test-Path $summaryPath) {
        $uiaLines = Get-Content $summaryPath
        foreach ($line in $uiaLines) {
            if ($line -match '^(PASS|FAIL)\s+(\S+)') { Record ("uia.$($Matches[2])") ($Matches[1] -eq 'PASS') }
        }
    }
    Record 'uia.script_exit_zero' ($uiaExit -eq 0) ("exit=$uiaExit")
}

$summary = @()
$unexpected = @()
foreach ($key in $results.Keys) {
    $r = $results[$key]
    $summary += ("{0}  {1}  {2}" -f ($(if ($r.pass) { 'PASS' } else { 'FAIL' })), $key, $r.note)
    if (-not $r.pass) { $unexpected += $key }
}
$summary | Set-Content -Encoding utf8 (Join-Path $arenaDir 'summary.txt')
Write-Host ''
Write-Host '========== ARENA SUMMARY =========='
$summary | ForEach-Object { Write-Host $_ }
if ($unexpected.Count -gt 0) {
    Write-Host ('未通过的检查: ' + ($unexpected -join ', '))
    exit 1
}
Write-Host '所有 arena 检查通过。'
exit 0
