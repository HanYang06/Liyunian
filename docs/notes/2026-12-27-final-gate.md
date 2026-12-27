# 2026-12-27 · 最终闸门验证（verify-batch-7，快照 cff2bbf）

> 过程记录/验证记录，2026-12-27。独立 verifier（gate-verify-4）在只读验证 worktree 上执行四项标准检查；不改代码、不合并、不 push。

## 快照与运行

- 快照：`cff2bbfe6dea32642c5d272791e14342ccea1932`（`integrate`；主题 `merge: fix/gallery-crlf 修复陈列室基线在 core.autocrlf 全新检出下的换行比较`）。相对上一轮快照 `c7d1f1f` 新增 `c20d56e fix(ui): VirtualKernel 放行 struct_excessive_bools（独立标记非互斥状态机，附理由）` 与 `cff2bbf merge: fix/gallery-crlf`（含 `dca01ef fix(gallery): 基线比较与清单读写归一化换行（CRLF→LF）`）。
- 验证工作树：`D:/Project/Liyunian-worktrees/verify-batch-7`（分支 `verify/batch-7`，从快照切出；运行前 HEAD 等于快照、工作树干净。本记录是运行结束后写在该工作树内的唯一新增文件，未提交、未合并）。
- 命令：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -Snapshot cff2bbfe6dea32642c5d272791e14342ccea1932 -TimeoutSec 3600 -Jobs 4`。
- 结果：**PASS（gate exit 0）**；开始 2026-12-27 20:12:12，总耗时 2601.5 s（43.4 min）。
- 日志目录：`D:/Project/Liyunian-logs/gate-cff2bbf-20261227-201212/`（`summary.md`、`fmt.log`、`clippy.log`、`test.log`、`deny.log`）；原始 wrapper 日志在 `D:/Project/Liyunian-logs/runs/`。
- wrapper run_id：fmt `20261227-201213-verifier-gate-4b81`；clippy `20261227-201542-verifier-gate-216d`；test `20261227-201725-verifier-gate-8a57`；deny `20261227-205528-verifier-gate-a7bd`。
- 环境：Microsoft Windows NT 10.0.26300.0；PowerShell 5.1.26100.10248（wrapper shell）；rustc/cargo 1.101.0（rustc 4fe83d837 2026-12-22；cargo 6b5fa4792 2026-12-16）；`summary.md` 记录 snapshot matches HEAD: True、worktree clean。

## 四项结果（全绿）

| # | 步骤 | 命令 | Exit | 耗时 (s) | 状态 |
| --- | --- | --- | --- | --- | --- |
| 1 | fmt | `cargo fmt --all -- --check` | 0 | 209.1 | PASS |
| 2 | clippy | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 102.4 | PASS |
| 3 | test | `cargo test --workspace --locked --no-fail-fast` | 0 | 2282.9 | PASS |
| 4 | deny | `cargo deny check` | 0 | 6.5 | PASS |

- **fmt**：通过。耗时含等待构建锁：fmt 的 wrapper 运行 20:12:13–20:15:42（208.2 s），其中约 206 s 在等 `gate-verify-3`（`cargo test -p gelv-gallery --locked --no-fail-fast`，锁于 20:11:06 取得）释放，实际 fmt 执行约 3 s。
- **clippy**：通过。上一轮唯一失败项 `VirtualKernel` `clippy::struct_excessive_bools`（`gelv/ui/src/virtual_list.rs`）已由 `c20d56e` 带理由放行；本轮 workspace 全 targets/features 零告警。
- **test**：通过，exit 0，无 FAILED。合计（解析 `test result:` 行）：**passed=1162，failed=0，ignored=1，result lines=199**（193 个测试二进制 + 6 组 doc-test：`gelv_components`/`gelv_gallery`/`gelv_samples`/`gelv_theme`/`gelv_token`/`gelv_ui`）。测试阶段冷编译约 20:17:25–20:35（约 18 分钟），随后全量运行约 20 分钟。
- **deny**：通过（advisories/bans/licenses/sources 全 ok；wrapper 实际 5.88 s）。
- 与上一轮（`c7d1f1f`：passed=1109、failed=17、ignored=1）相比失败清零、通过数净增 36：陈列室 18 个基线目标（`keyboard_light_100`、`matrix_{dark,dark_high,light,light_high}_{100,125,150,200}`、`sections_light_100`）上一轮每个在首测失败即止（0 passed / 1 failed），本轮 harness 换行归一化后每个目标 3 个测试全部运行且通过（3 passed / 0 failed），18 × 2 = 36。

## 稳定失败与抖动

- **稳定失败：无。** 四项全部通过，`summary.md` 失败提取为空（none）。
- **抖动项：无。** 本轮无任何失败或超时，未触发失败项单独复跑（步骤 3 仅针对失败项）；未运行 perf-baseline/benchmark，未运行真实 UIA/Narrator/IME 人工门禁，未启动可见窗口（测试窗口默认离屏静默）。

## ignored 测试

- 1 项 ignored：`uia_real_readback_smoke_names_roles_states_actions_and_set_value`（`gelv-ui`，理由：真实 UIA/Narrator 门禁：需要桌面 Windows 与 powershell.exe UIAutomationClient，`-- --ignored --nocapture`）。与上一轮一致，属预期人工门禁，不计失败。

## trybuild

通过。三组 `compile_fail` 均运行并通过，无 `.stderr` mismatch：

- `gelv-token --test compile_fail`：1 passed；0 failed；5.58 s（`typed_get_rejects_a_mismatched_value_type ... ok`）。
- `gelv-components --test compile_fail`：1 passed；0 failed；162.92 s（`batch1_component_compile_surface ... ok`）。
- `gelv-ui --test compile_fail`：1 passed；0 failed；95.04 s（`api_sealing_compile_failures_hold ... ok`）。

## 日志与证据位置

- 闸门摘要：`D:/Project/Liyunian-logs/gate-cff2bbf-20261227-201212/summary.md`
- 分步日志：同目录 `fmt.log`、`clippy.log`、`test.log`、`deny.log`
- 原始 wrapper 日志：`D:/Project/Liyunian-logs/runs/<run_id>/`（`log.txt`、`stdout.out`、`stderr.err`、`meta.json`）
- 控制台记录：`D:/Project/Liyunian-logs/gate-verify-batch-7.console.log`（`RESULT: PASS (exit 0)`）
- 验证工作树：`D:/Project/Liyunian-worktrees/verify-batch-7`（分支 `verify/batch-7`，HEAD `cff2bbf`）

## 结束状态

gate 结束后检查：无残留 `cargo`/`rustc`/`clippy-driver`/测试 exe 进程，无可见「格律」/`gelv` 窗口；`.git/gelv-build.lock` 已释放（无 owner）。验证 worktree 仅含本记录这一未跟踪新增文件，未提交、未合并、未 push；`integrate` 未被本次验证改动。
