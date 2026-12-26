# M3 擂台 iced 侧的一键复现脚本。
# 在 experiments/iced 目录下运行：
#   pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/arena-run.ps1
# 产物写入 evidence/arena/{analysis,logs,screenshots}。

$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
New-Item -ItemType Directory -Force -Path 'evidence\arena\analysis', 'evidence\arena\logs', 'evidence\arena\screenshots' | Out-Null

Write-Output '== 1/9 构建 arena =='
cargo build -q -p iced-arena --bin arena 2>&1 | Tee-Object -FilePath 'evidence\arena\logs\arena-build.log'
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Output '== 2/9 无头测试（整个实验 workspace，tiny-skia，单线程） =='
$env:ICED_TEST_BACKEND = 'tiny-skia'
cargo test --workspace -- --test-threads=1 2>&1 | Tee-Object -FilePath 'evidence\arena\logs\cargo-test.log' | Select-String -Pattern 'test result|Running|error'
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Output '== 3/9 token 系统冒烟 =='
cargo run -q -p iced-arena --bin arena -- --mode tokens 2>&1 | Tee-Object -FilePath 'evidence\arena\logs\tokens.log' | Out-Null
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Output '== 4/9 字体 / emoji 探针 =='
cargo run -q -p iced-arena --bin arena -- --mode typography 2>&1 | Tee-Object -FilePath 'evidence\arena\logs\typography.log' | Out-Null
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Output '== 5/9 token 传播截图对比 =='
cargo run -q -p iced-arena --bin arena -- --mode propagation 2>&1 | Tee-Object -FilePath 'evidence\arena\logs\propagation.log' | Out-Null
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Output '== 6/9 无头基准 =='
cargo run -q -p iced-arena --bin arena -- --mode bench 2>&1 | Tee-Object -FilePath 'evidence\arena\logs\bench.log' | Out-Null
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Output '== 7/9 截图矩阵（跨进程重复两次） =='
cargo run -q -p iced-arena --bin arena -- --mode matrix 2>&1 | Tee-Object -FilePath 'evidence\arena\logs\matrix-run1.log' | Out-Null
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Copy-Item 'evidence\arena\analysis\matrix.json' 'evidence\arena\analysis\matrix-run1.json' -Force
cargo run -q -p iced-arena --bin arena -- --mode matrix 2>&1 | Tee-Object -FilePath 'evidence\arena\logs\matrix-run2.log' | Out-Null
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Copy-Item 'evidence\arena\analysis\matrix.json' 'evidence\arena\analysis\matrix-run2.json' -Force
$h1 = (Get-FileHash 'evidence\arena\analysis\matrix-run1.json' -Algorithm SHA256).Hash
$h2 = (Get-FileHash 'evidence\arena\analysis\matrix-run2.json' -Algorithm SHA256).Hash
$lines = @(
    "matrix run1 sha256=$h1",
    "matrix run2 sha256=$h2",
    "cross-process identical=$($h1 -eq $h2)"
)
$lines | Set-Content -Path 'evidence\arena\logs\determinism.txt' -Encoding UTF8
$lines | ForEach-Object { Write-Output $_ }
if ($h1 -ne $h2) { Write-Output 'WARN: 两次 matrix 结果不一致'; exit 3 }

Write-Output '== 8/9 真实窗口内存（idle / heavy） =='
pwsh -NoProfile -ExecutionPolicy Bypass -File 'scripts\arena-memory.ps1' 2>&1 | Tee-Object -FilePath 'evidence\arena\logs\memory.log' | Out-Null

Write-Output '== 9/9 真实窗口 UIA 冒烟 =='
pwsh -NoProfile -ExecutionPolicy Bypass -File 'scripts\arena-uia.ps1' 2>&1 | Tee-Object -FilePath 'evidence\arena\logs\uia.log' | Select-Object -Last 16
Write-Output '== 完成 =='
