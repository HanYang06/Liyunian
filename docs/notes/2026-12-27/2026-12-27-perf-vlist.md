# 性能收尾：10k 列表场景改用 VirtualList、幽灵性能窗口修复与脚本兜底（m4-perf-vlist，2026-12-27）

过程记录。分支 `task/m4-perf-vlist`（worktree `D:/Project/Liyunian-worktrees/m4-perf-vlist`，提交 `1631dd3`、`aa215dd`、`6615ced`），由 finisher lane 接手收尾；先 rebase 到 `8e2cf99`，随后在 integrate 前进到 `9e15186` 后再次 rebase 到最新 `9e15186`（两次 README 冲突均保留双方内容：上游 README 的全部更新 + 性能段的 VirtualList/脚本/基线现状说明）。

## 改动

- `gelv/ui/examples/perf_baseline.rs`：`scroll`（10,000 项滚轮/帧时间/动画）、`pages` 收件箱 10,000 项页、`hold --scenario list10k` 改用 `VirtualList<u32, _>`（固定行高 28dp、overscan 4、键 = 索引）；`VirtualListState` 纯模型 realized 对比同时改为固定行高 + overscan 4。
- `gelv/ui/examples/perf_baseline.rs`：`typing_view` 的 `TextInput` 补 `.name("输入内容")`（`m4-text-followup` 起文本输入语义名称必填）。
- `gelv/ui/src/adapter/view_perf.rs`：事件循环退出但未写回 outcome 时，优先返回真实运行时错误槽中的错误（而不是笼统的「没有产出结果」）；性能窗口改用 `silent_window_options` 并在 `open_window` 回调首行 `place_window_offscreen(window)`。
- `gelv/ui/scripts/perf-baseline.ps1`：预算/场景说明改为 VirtualList 口径；空闲类硬约束 800ms 窗口阈值由 ≤2 调整为 ≤3（`scroll`/`pages`/`overlay`/`typing_view` 空与长文档），hold 8s 仍 ≤16。
- `gelv/ui/README.md`：性能段同步 VirtualList 场景、离屏静默窗口、脚本超时/清理、硬约束口径与 `baseline.json` 现状（见下）。

## 幽灵性能窗口根因与修复

- 现象：后台跑 `perf_baseline.exe` 时桌面出现一个可见的顶层窗口「格律 — 视图性能窗口」，关闭/杀进程前一直留在桌面。
- 根因：`gelv/ui/src/adapter/view_perf.rs` 的 `run_window` 用 `window_options(cx, "格律 — 视图性能窗口")` 创建窗口，但与其他所有测试/会话开窗点（`test_support`、`view_session`、`view`、`icon`、`image_test_support`）不同，**没有在 `open_window` 回调里调用 `place_silent_window`**。`test-support` 下 `window_options` 只做到 `focus=false` + `WindowKind::PopUp`（不抢焦点、无任务栏），窗口位置仍是屏幕内居中且 `show: true`，所以它可见地留在桌面。
- 修复（`gelv/ui/src/adapter/app.rs`）：把离屏摆放拆成无条件函数 `place_window_offscreen`（Win32 `SetWindowPos` 移到 `(-32000, -32000)`，`SWP_NOSIZE|SWP_NOZORDER|SWP_NOACTIVATE`；仍是 crate 内唯一 `#[allow(unsafe_code)]`），`place_silent_window` 改为在 `windows_visible()` 为真时返回、否则调用它；新增 `silent_window_options` 返回不看 `test-support` 特性也不看 `GELV_VISIBLE_WINDOWS` 的静默窗口选项（`focus=false`、`WindowKind::PopUp`、`show=true`）。`view_perf` 使用 `silent_window_options` + `place_window_offscreen`，因此即使非 `test-support` 构建或外部设置了 `GELV_VISIBLE_WINDOWS=1`，性能窗口也始终离屏、不抢焦点、无任务栏。
- 脚本兜底（`gelv/ui/scripts/perf-baseline.ps1`）：入口把 `GELV_VISIBLE_WINDOWS` 置为 `'0'` 并捕获所有子进程 PID；`Invoke-Mode`/`Measure-Hold` 用 `Start-Process` 隐藏窗口、重定向 stdout/stderr 并设超时（`-ModeTimeoutSec`，默认 120s；hold 为请求秒数 + 30s），超时/失败/结束都 `taskkill /T /F` 终止进程树（再 `Stop-Process -Force` 兜底）；`finally` 里 `Stop-AllPerfProcesses` 清理本次启动过的 PID 以及任何可执行路径等于本 worktree `target/release/examples/perf_baseline.exe` 的残留 `perf_baseline` 进程。脚本已通过 PowerShell 解析器检查（`Parser::ParseFile` 无错误）。
- 范围说明（按 lead 调整）：只在代码层修复并做基本检查；release 基线重测、`-Check` 与离屏/无残留窗口的实机复核由 lead 统一验证。注意当前 worktree 的 `target/release/examples/perf_baseline.exe` 仍是修复前构建的旧 exe，重测时须先重新构建 release（脚本不带 `-SkipBuild` 默认会重新构建）。

## 基本检查

- `cargo fmt --all -- --check`：通过（rebase 到 `9e15186` 后复跑通过）。
- `cargo check -p gelv-ui --all-targets --all-features --locked`（经 `scripts/dev/gelv-cargo.ps1 -GelvLane perf-finisher -GelvTask perf -GelvJobs 4` 构建锁运行；`8e2cf99` 基线上 run `20261227-164853-perf-finisher-perf-9500` 通过，rebase 到 `9e15186` 后 run `20261227-165040-perf-finisher-perf-695b` 再次通过，exit 0，`Finished dev profile ... in 14.77s`）。
- 未执行：`cargo clippy` 全量、release 基线 3 遍重测、`-Check`、真实窗口离屏/进程残留实机验证（由 lead 统一复核）。

## 基线与未完成项

- `gelv/ui/perf/baseline.json` 仍是 VirtualList 合入前、且脚本阈值调整前的冻结基线（`snapshot.integrate = 7418aae`、空闲硬约束 ≤2、`history` 一条，测量提交 `038f545`）；本分支未重新生成，也没有修改 `baseline.json`。
- 待 lead 统一复核：在最新 integrate 的 release 构建（重新编译 `view_perf.rs` 的离屏修复）上运行 `pwsh -NoProfile -File gelv/ui/scripts/perf-baseline.ps1`（默认 3 遍，约 10 分钟）重测 VirtualList 场景并写回 `baseline.json`（更新 `snapshot`/`commit`/`measured_on`、VirtualList 场景数字、保留 `history` 并把旧 v2 文档追加进 `history`；`budget` 与脚本 `$hardConstraints` 的 ≤3 阈值一致），随后运行 `pwsh -NoProfile -File gelv/ui/scripts/perf-baseline.ps1 -SkipBuild -Check` 并确认无 `perf_baseline` 残留进程/无可见窗口。
- `docs/notes/2026-12-27/2026-12-27-perf-budget.md` 记录的是 VirtualList 前的预算冻结过程；其末尾已追加当前状态说明（旧基线待重测写回、幽灵窗口修复与脚本兜底）。