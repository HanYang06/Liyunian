# iced 0.14 能力预检的一键复现脚本。
# 在工作树的 experiments/iced 目录下运行：
#   pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/run-precheck.ps1
# 产物全部写入 evidence/logs 与 evidence/screenshots。

$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
New-Item -ItemType Directory -Force -Path 'evidence\logs', 'evidence\screenshots' | Out-Null

# 0) 版本来源证据（crates.io 查询快照随仓库保存，这里打印锁文件解析结果）
Write-Output '== 1/6 无头测试（tiny-skia 后端，单线程） =='
$env:ICED_TEST_BACKEND = 'tiny-skia'
cargo test -p iced-precheck -- --test-threads=1 2>&1 | Tee-Object -FilePath 'evidence\logs\cargo-test.log'
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Output '== 2/6 tiny-skia 截图与像素探针（跨进程重复两次） =='
cargo run -q -p iced-precheck --bin screenshots -- tiny-skia evidence 2>&1 | Tee-Object -FilePath 'evidence\logs\screenshots-tiny-skia-run1.log' | Out-Null
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Copy-Item 'evidence\logs\screenshots-tiny-skia.json' 'evidence\logs\screenshots-tiny-skia-run1.json' -Force
cargo run -q -p iced-precheck --bin screenshots -- tiny-skia evidence 2>&1 | Tee-Object -FilePath 'evidence\logs\screenshots-tiny-skia-run2.log' | Out-Null
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Copy-Item 'evidence\logs\screenshots-tiny-skia.json' 'evidence\logs\screenshots-tiny-skia-run2.json' -Force

$run1 = Get-Content 'evidence\logs\screenshots-tiny-skia-run1.json' -Raw
$run2 = Get-Content 'evidence\logs\screenshots-tiny-skia-run2.json' -Raw
$hash1 = (Get-FileHash 'evidence\logs\screenshots-tiny-skia-run1.json' -Algorithm SHA256).Hash
$hash2 = (Get-FileHash 'evidence\logs\screenshots-tiny-skia-run2.json' -Algorithm SHA256).Hash
$lines = @(
  "tiny-skia run1 sha256=$hash1",
  "tiny-skia run2 sha256=$hash2",
  "tiny-skia cross-process identical=$($run1 -eq $run2)"
)
$lines | Set-Content -Path 'evidence\logs\determinism-across-process.txt' -Encoding UTF8
$lines | ForEach-Object { Write-Output $_ }
if ($run1 -ne $run2) { Write-Output 'WARN: tiny-skia 两次跨进程哈希不一致，请检查'; exit 3 }

Write-Output '== 3/6 wgpu 截图（第二后端，用于跨后端差异对比） =='
cargo run -q -p iced-precheck --bin screenshots -- wgpu evidence 2>&1 | Tee-Object -FilePath 'evidence\logs\screenshots-wgpu.log' | Out-Null
if ($LASTEXITCODE -ne 0) { Write-Output 'WARN: wgpu 截图失败（见 screenshots-wgpu.log）' }

Write-Output '== 4/6 Windows 减少动态效果来源探针 =='
cargo run -q -p iced-precheck --bin os-probe 2>&1 | Tee-Object -FilePath 'evidence\logs\os-probe.log'
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Output '== 5/6 列表构建基准（debug + tiny-skia，仅量级参考） =='
cargo run -q -p iced-precheck --bin bench-list 2>&1 | Tee-Object -FilePath 'evidence\logs\list-bench.log'
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Output '== 6/6 真实窗口：剪贴板自检与 UIA 冒烟 =='
$exe = (Resolve-Path 'target\debug\iced-precheck.exe').Path
$out = Join-Path (Get-Location) 'evidence\logs\clipboard-selftest.stdout.txt'
$err = Join-Path (Get-Location) 'evidence\logs\clipboard-selftest.stderr.txt'
Remove-Item $out, $err -ErrorAction SilentlyContinue
$process = Start-Process -FilePath $exe -ArgumentList '--clipboard-selftest' -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
if (-not $process.WaitForExit(20000)) { $process.Kill(); Write-Output 'WARN: clipboard-selftest 超时' }
Write-Output "clipboard-selftest exit=$($process.ExitCode)"
Get-Content $out -ErrorAction SilentlyContinue

pwsh -NoProfile -ExecutionPolicy Bypass -File 'scripts\uia-probe.ps1' 2>&1 | Tee-Object -FilePath 'evidence\logs\uia-probe.log'
Write-Output '== 完成 =='
