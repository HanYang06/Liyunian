# 依次运行 emoji COLR 探针的五个场景并做像素分析。
# 用法：pwsh -NoProfile -File scripts/run-probe.ps1 [-SkipBuild] [-Scenario colr-fixtures] [-Python <python>]
param(
    [switch]$SkipBuild,
    [string]$Scenario = "",
    [string]$Python = "python"
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    if (-not $SkipBuild) {
        cargo build --bin emoji-colr-probe 2>&1 | Tee-Object -FilePath evidence/logs/build.log | Select-Object -Last 15
        if ($LASTEXITCODE -ne 0) { throw "cargo build 失败" }
    }
    $scenarios = if ($Scenario) { @($Scenario) } else { @("colr-fixtures", "mono-fixtures", "colr-sizes", "mono-sizes", "colr-weights", "twemoji-fixtures", "twemoji-sizes", "twemoji-weights") }
    $exe = Join-Path $root "target/debug/emoji-colr-probe.exe"
    foreach ($name in $scenarios) {
        & $exe $name
        if ($LASTEXITCODE -ne 0) { throw "探针场景 $name 失败" }
        & $Python (Join-Path $root "scripts/analyze_emoji_pixels.py") --scenario $name
        if ($LASTEXITCODE -ne 0) { throw "像素分析 $name 失败" }
    }
} finally {
    Pop-Location
}
