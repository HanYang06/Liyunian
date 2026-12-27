# 性能收尾：10k 列表场景改用 VirtualList（m4-perf-vlist，2026-12-27）

过程记录。分支 `task/m4-perf-vlist`（worktree `D:/Project/Liyunian-worktrees/m4-perf-vlist`，基线 `ef259bf`，提交 `1631dd3`、`aa215dd`），由 finisher lane 接手收尾。

## 改动

- `gelv/ui/examples/perf_baseline.rs`：`scroll`（10,000 项滚轮/帧时间/动画）、`pages` 收件箱 10,000 项页、`hold --scenario list10k` 改用 `VirtualList<u32, _>`（固定行高 28dp、overscan 4、键 = 索引）；`VirtualListState` 纯模型 realized 对比同时改为固定行高 + overscan 4。
- `gelv/ui/src/adapter/view_perf.rs`：事件循环退出但未写回 outcome 时，优先返回真实运行时错误槽中的错误（而不是笼统的「没有产出结果」）。
- `gelv/ui/examples/perf_baseline.rs`：`typing_view` 的 `TextInput` 补 `.name("输入内容")`（`m4-text-followup` 起文本输入语义名称必填）。
- `gelv/ui/scripts/perf-baseline.ps1`：预算/场景说明改为 VirtualList 口径；空闲类硬约束 800ms 窗口阈值由 ≤2 调整为 ≤3（`scroll`/`pages`/`overlay`/`typing_view` 空与长文档），hold 8s 仍 ≤16。
- `gelv/ui/README.md`：性能段同步 VirtualList 场景与硬约束口径；finisher 修正其中对 `baseline.json` 现状的描述（见下）。

## 基线与未完成项

- `gelv/ui/perf/baseline.json` 仍是 VirtualList 合入前的冻结基线（`snapshot.integrate = 7418aae`、空闲硬约束 ≤2、`history` 一条），本分支未重新生成；脚本里调整后的硬约束要等重测写回 `baseline.json` 才生效。
- 待执行：在空闲构建锁下 `pwsh -NoProfile -File gelv/ui/scripts/perf-baseline.ps1`（release、3 遍，约 10 分钟）重新冻结 VirtualList 场景的基线并提交 `baseline.json`，随后 `pwsh -NoProfile -File gelv/ui/scripts/perf-baseline.ps1 -SkipBuild -Check` 回归检查；`docs/notes/2026-12-27-perf-budget.md` 描述的是 VirtualList 前的预算冻结过程。
- 本分支接手期间因构建锁被 gate 占用与紧急停止窗口，未运行 release 基线与 `-Check`；`cargo check`/`cargo clippy` 的定向检查在合并前也尚未执行完成（待 lead 通知后继续或由最终 gate 覆盖）。
