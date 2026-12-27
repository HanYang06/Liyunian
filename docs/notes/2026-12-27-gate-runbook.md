# 2026-12-27 · 闸门验证运行手册（四项标准检查）

> 过程记录/操作手册，2026-12-27。适用：lead 在 `integrate` 收口时冻结快照，verifier 从该快照切独立 worktree，用 `scripts/dev/gelv-gate.ps1` 跑完整四项标准检查并给出可行动的失败清单。固化自 `verify-batch-1/2/3` 的实操（batch-2 因流程变更中止，batch-3 在 `b826fd3` 上首轮发现 trybuild 过期、滚动锚点、文本夹具缺名称、Tooltip 几何路径与真实窗口挂起）。配套脚本用法见 `scripts/dev/README.md` §9。

## 0. 一页流程

1. lead 冻结 `integrate` 快照（记下完整 commit sha 与主题），通知各 lane 让位构建。
2. verifier 从该 commit 切独立 worktree：`git worktree add D:/Project/Liyunian-worktrees/verify-batch-N -b verify/batch-N <full-sha>`；确认 `HEAD` 等于快照，不修改代码。
3. 在 worktree 内运行 `scripts/dev/gelv-gate.ps1 -Snapshot <full-sha> -TimeoutSec 2400`：经 `scripts/dev/gelv-dev.ps1 -Run` 受治理运行（自动取构建锁、`-j 4`、BelowNormal），四项依次为 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked --no-fail-fast`、`cargo deny check`；每项完整日志与 `summary.md` 写进 `D:/Project/Liyunian-logs/gate-<shortsha>-<timestamp>/`。
4. 读 `summary.md`：四项 exit code、耗时、pass/fail/ignored 合计、失败目标/测试名/断言；抖动候选照 §4 单跑确认。
5. 稳定失败交给所属 lane 或 `fix/`/`task/gate-fix-N` 修复；verifier 不改代码；trybuild `.stderr` 按 §6 更新。
6. 修复合入 `integrate` 后 lead 再冻结新快照；新 `verify/batch-(N+1)` 复跑；四项全绿才关闭闸门。
7. lead 把 `integrate` 合入 `main`，按里程碑规则 `tag`/push（verifier 不做这些）。

贯穿原则：

- **verifier 不改代码**：验证 worktree 是只读快照（除 `docs/notes/` 记录外不写）；修复在任务分支完成并自合并回 `integrate`。
- **单次只跑一个 cargo、`-j 4`**；构建/测试走 `scripts/dev` 包装器（占构建锁），轻量只读检查可加 `-NoBuildLock` 或直接运行。
- **退出码不是唯一证据**：wrapper 退出码自 `dbe00cf` 起已可信，但仍要同时看日志与 `summary.md`（`FAILED`、`test result: FAILED`、`error[`、`test result:` 行数）；历史上 PS 5.1 的 `ExitCode=null` 曾被误记成 0。
- **锁让位**：lead 通知让位时，其它 lane 暂停启动新 cargo；verifier 跑 gate 前可看 `.git/gelv-build.lock/owner.txt`（或 `scripts/dev/gelv-dev.ps1 -LockStatus`）；owner 是 gate/verify 时不要抢。
- **快照必须与报告一致**：`gelv-gate.ps1` 把 `-Snapshot`、实际 HEAD、是否一致、worktree 是否 dirty 写进 `summary.md`；不一致或 dirty 的结果只能算工作树验证。

## 1. 冻结快照与建验证 worktree

```powershell
git -C D:/Project/Liyunian status --short        # 期望干净
git -C D:/Project/Liyunian log --oneline -1      # 记下完整 sha 与主题
git worktree add D:/Project/Liyunian-worktrees/verify-batch-N -b verify/batch-N <full-sha>
git -C D:/Project/Liyunian-worktrees/verify-batch-N rev-parse HEAD   # 必须等于 <full-sha>
```

- 不在 lead 独占的 `D:/Project/Liyunian`（`integrate`）或其它 lane 的 worktree 上跑 gate：`integrate` 在 gate 期间可能继续被合并，工作树会被改变。
- 每个批次用新 worktree/新分支名（`verify/batch-N`）；旧的验证 worktree 在分析结束后清理：`git worktree remove D:/Project/Liyunian-worktrees/verify-batch-N --force`，必要时 `git worktree prune`；**保留** `verify/batch-N` 分支（快照/记录引用）。
- 新 worktree 默认独立 `target/`（冷构建，耗时长）；同一 worktree 复跑会快很多。不要为了省时间共享 target 导致与其它 lane 争锁。
- 只有 lead 明确冻结快照后才开始长跑；若中途收到流程变更/让位/新快照通知，按通知保存已有日志与结果并停止（batch-2 的教训）。

## 2. 运行 gate 脚本

```powershell
cd D:/Project/Liyunian-worktrees/verify-batch-N
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -DryRun -Snapshot <full-sha>   # 先看解析结果，不执行
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -Snapshot <full-sha> -TimeoutSec 2400
```

参数（细节见 `scripts/dev/README.md` §9 与 `-Help`）：

- `-RepoRoot`：默认脚本所在仓库/工作树根（在 verify worktree 内运行即为快照）。
- `-Snapshot`：默认当前 HEAD；通过 `git rev-parse --verify <rev>^{commit}` 解析，写进 `summary.md`；与 HEAD 不一致会告警并在摘要记 `matches_head=False`。
- `-OutDir`：默认 `<日志根>/gate-<shortsha>-<yyyyMMdd-HHmmss>`，日志根默认 `D:/Project/Liyunian-logs`（`GELV_LOG_DIR` 覆盖）。
- `-Jobs`：默认 4，经 wrapper 设为 `CARGO_BUILD_JOBS`。
- `-NoBuildLock`：仅确定不编译的轻量场景；gate 的四项都会编译/运行，不要用它绕过锁。
- `-TimeoutSec`：单步超时（0=不限；建议 2400）。到点 wrapper 杀进程树并返回 124（该步记 TIMEOUT，gate 继续其余步骤）。真实窗口测试偶发挂起时，它比无限等待更可诊断。
- `-LockTimeoutSec`：构建锁等待上限（默认 900）；超时该步不执行、返回 75，gate 停止后续步骤并把未运行标为 `NOT_RUN`。

脚本行为要点：

- 四项**按顺序、各自独立运行**；`cargo test` 带 `--no-fail-fast`（不带的话 cargo 会在第一个失败目标处停止——batch-3 首轮只跑了 4 个目标就结束）。非 75 的失败**不会**中止后续步骤，便于一次收齐四项结果。
- 每步调用 `scripts/dev/gelv-dev.ps1 -Run "<cargo 命令>" -Lane verifier -Task gate -Label gate-<sha>-<ts>-<step> -Jobs 4`；每步自动取/释放构建锁；日志在 `<logRoot>/runs/<run_id>/`；gate 把该步 `log.txt` 复制为 `<OutDir>/<step>.log` 并记录 wrapper run_id。
- 结束时写 `<OutDir>/summary.md` 并在控制台打印摘要；退出码：`0` 四项全过、`1` 有失败/超时、`75` 构建锁等待超时、`64` 参数/仓库/快照错误；`-Help`/`-DryRun` 返回 0。

耗时参考（2026-12-27，Win11 / i7-11800H / 32GB 级，debug，新 worktree 冷 target，可能有并行 lane 构建）：

| 步骤 | 参考耗时 | 备注 |
| --- | --- | --- |
| fmt | 1–3 s | 不编译，但要拉取 manifest |
| clippy（workspace scripts，全部 targets/features） | 冷 2m20s–3m36s；热 ~0.3 s | 依赖（gpui）冷编译占大头 |
| test（`--no-fail-fast`） | 冷 26.7 分钟（含 3 个真实窗口挂起约 12.5 分钟、2 个被中止；无挂起约 14 分钟） | 140 个目标（135 测试二进制 + 5 组 doctest）；`gelv-ui` `compile_fail` 83 s、`gelv-components` `compile_fail` 首跑 256 s / 试 build 缓存后 44 s |
| deny | ~25 s | 首次可能更新 advisory 库（视网络） |

机器上有并行 lane 构建时所有时间拉长（batch-3 首轮 clippy 140 s、test 冷编译受竞争影响）；以 `summary.md` 记录为准。

## 3. 读 summary 与从日志定位失败

- `<OutDir>/summary.md` 字段：Result/退出码、Snapshot（完整 sha 与主题）、HEAD 与是否一致、worktree 是否 dirty、OutDir、Jobs、构建锁/超时设置、rustc/cargo 版本、环境、四项结果表（Exit/Duration/Status/Log 链接）、`test totals`（passed/failed/ignored/result lines）、每步 wrapper run_id、失败提取、已知抖动提醒、日志清单。
- 脚本提取失败的模式（`Get-GateFailureLines`，`FAILED` 大小写敏感）：`FAILED`、`test result: FAILED`、`^error\[`、`^error: `、`panicked at `；fmt 另加 `^Diff in `；deny 另加 `^error`。没有任何命中时回退到日志末 8 行（例如 cargo 元数据错误、工具自身 `[ERROR]` 输出）。
- 每个 `<step>.log` 是 wrapper `log.txt` 的副本：头部（run_id/lane/task/command/cwd/jobs/build_lock/timeout）、完整 stdout+stderr、尾部（exit_code/timed_out/duration/log/stdout/stderr 路径）与 failure tail。原始文件在 `<logRoot>/runs/<run_id>/`（另有 `stdout.out`、`stderr.err`、`meta.json`、`command.ps1`、`exit_code.txt`）。
- 常用定位命令：

```powershell
# 本次 gate 的运行（按 lane/task 过滤）
powershell -NoProfile -File scripts/dev/gelv-logs.ps1 -Lane verifier -Task gate -List -Limit 20
powershell -NoProfile -File scripts/dev/gelv-logs.ps1 -RunId <run_id> -Tail 100
powershell -NoProfile -File scripts/dev/gelv-logs.ps1 -Failures -Limit 10
# 直接查 gate 的日志副本
Select-String -Path D:/Project/Liyunian-logs/gate-<sha>-<ts>/test.log -Pattern 'FAILED|test result: FAILED|error\[' -CaseSensitive
Select-String -Path D:/Project/Liyunian-logs/gate-<sha>-<ts>/clippy.log -Pattern '^error'
```

- 失败要素：
  - 失败目标：`error: test failed, to rerun pass \`-p <crate> --test <binary>\``（或 Cargo 的 `test result: FAILED` 上一个 `Running` 块）；
  - 失败测试名：`^test <name> ... FAILED$`；
  - 断言：`---- <name> stdout ----` 后的 `panicked at <file>:<line>`、`assertion ...`/中文断言（期望/实际/差值）；
  - trybuild：`tests/ui/<file>.rs [should fail to compile] ... mismatch` 与 `EXPECTED:`/`ACTUAL OUTPUT:`；
  - 编译/守卫：`error[E....]`、`api_surface`/导出计数/`PUBLIC_FILES`、`compile_fail` 的 pass 用例失败等；
  - 挂起：`test <name> has been running for over 60 seconds` 后长期无输出（单测进程 CPU 低）。
- 不要只看退出码：`exit 0` 也核对 `test result:` 行数与 `failed=0`、ignored 是否符合预期（默认 ignored 通常只有 `#[ignore]` 的真实 UIA 门禁 `uia_gate` 1 项）。

## 4. 已知抖动与挂起（单跑确认）

已知抖动候选（均为真实窗口测试的帧数/像素/时序，重负载或窗口可见时偶发；单跑常通过）：

- `gelv-ui`：`runtime_window`（空闲帧数如 6 vs 5）、`runtime_window_text`（帧数 6 vs 3）、`runtime_interaction`、`view_geometry_interaction`（焦点环颜色像素）、`input_script`（偶发多出 `mouse_down/up`，环境真实鼠标点击干扰）、`overlays_wiring_content_toast`（Tab 焦点像素）、其它 `overlays_wiring*`、`text_wiring_window*`、`scroll_wiring*`、`view_session*` 等真实窗口测试；
- `gelv-components`：`component_behavior*`（例：batch-3 的 `component_behavior_batch3` 行悬停状态层像素 `[251,250,248]` vs 期望 `[234,233,230]`；更早 `component_behavior` 的 hover 像素）、“组件行为在真实窗口”的其它二进制；
- 任何“真实窗口 + 像素采样/帧计数/焦点/悬停”的测试在并发构建或可见窗口下都可能抖动。

单跑确认（一次一个 cargo，`-j 4`，gate 空闲时经 wrapper；`-p` 单跑与 workspace 的 feature 统一不同，首次会重编 `gelv-ui` 约 20 s，不是失败）：

```powershell
powershell -NoProfile -File scripts/dev/gelv-cargo.ps1 -GelvLane verifier -GelvTask gate-check test -j 4 -p gelv-ui --test runtime_window --locked
powershell -NoProfile -File scripts/dev/gelv-cargo.ps1 -GelvLane verifier -GelvTask gate-check test -j 4 -p gelv-components --test component_behavior_batch3 --locked
```

- 单跑 1–2 次通过 → 归为抖动，记录“全量失败摘要 + 单跑通过（耗时/次数）”，不算稳定失败。
- 单跑仍同样失败 → 稳定失败，进入 §5。
- 纯模型（无窗口）测试失败一般**不是**抖动，直接按稳定失败处理（例：`scroll_list` 的 `insertion_and_deletion_above_preserve_first_visible_item` 在 `b826fd3` 两次都是 `expected 636, got 600`）。
- 挂起：正常真实窗口测试约 5–40 s；若 `has been running for over 60 seconds` 后数分钟无进展且 CPU 很低，判为挂起。`b826fd3` 上 `component_behavior_select_closed`、`text_wiring_window` 两次（全量与单跑）都挂起 >150 s；该快照早于静默窗口（`7e74a79`）与构建锁（`79ea033`），到最新 `integrate` 复跑确认是否消失。gate 里用 `-TimeoutSec` 限制；手工单跑挂起时记录现象后终止该测试进程，不要让挂起吃掉整批时间；不要改测试超时来掩盖。
- 每次单跑后把：测试名、首次失败断言/像素值、单跑结果（passed/failed/耗时/次数）、快照 sha 写进回报；抖动项不要派修代码。

## 5. 稳定失败 → 派修/修复

- verifier 产出的失败清单要素：测试名（`crate --test binary::test`）、`文件:行`、期望/实际或报错摘要、复现次数（全量 + 单跑）、是否纯模型/真实窗口、涉及文件（源码/测试/夹具）、wrapper run_id 与 `<OutDir>` 日志路径、快照 sha。
- 不改代码：按子系统派给对应 lane（滚动/虚拟列表、组件、runtime/ui、无障碍/语义、主题/令牌等），或在 `integrate` 上开 `fix/<name>` / `task/gate-fix-N` 分支修；修复应带回归测试与文档/过程记录，按正常任务流自合并回 `integrate`（基于旧 integrate 不要求例行 rebase；只有上游变化影响该分支时才 rebase；合并走 `--no-ff` + 合并锁；新规见 AGENTS/liyunian-git）。
- 典型类别与处理：
  - **trybuild stderr 过期**：公开新增 `From<…>`/方法导致帮助列表或错误信息变化 → §6；
  - **纯模型逻辑 bug**：如 `VirtualListState` 锚点保持（在锚点上方插入 3 项后 offset 应随 key 移动 +3h；期望 636 实际 600，疑似 `gelv/ui/src/scroll.rs::adjust_after_change` 沿用旧锚点索引而非按 key 重定位）→ 改实现并保留回归测试；
  - **旧夹具遇到新校验**：如 `TextInput::new(...).placeholder(...)` 未设 `.name(...)`，语义树强制可访问名称报“缺少可访问名称：name 不能为空或纯空白”（`gelv/ui/tests/text_wrap_consistency.rs`）→ 给夹具加 `.name(...)`（placeholder 不冒充 name）；
  - **几何/身份路径缺失**：如 `component_behavior_batch4` 初始捕获缺 `/2/0`（Tooltip 触发器子节点）→ 由浮层/几何所属 lane 判断是身份路径未导出还是测试预期过期，修实现或测试并补守卫；
  - **守卫/快照计数过期**：`PUBLIC_FILES`/导出名/`api_surface`/`component_*_samples` 等清单按并集重算，不手抄单侧；
  - **clippy `-D warnings`**：错误摘要取 `error:` 行与 `-->` 位置；由所属 lane 修；不要用 `#[allow]` 掩盖。
- 修复后按规则在受影响 crate 跑基本检查（`cargo fmt --all -- --check`、`cargo check` 或 scoped clippy），真实窗口/像素修复若涉及时序，尽量在修后单独跑相关测试 1–2 次。

## 6. trybuild 处理

- 症状：`tests/ui/<name>.rs [should fail to compile] ... mismatch` / `[should pass] ... error`；`compile_fail.log` 有 `EXPECTED:` 与 `ACTUAL OUTPUT:` 两块，差异常在帮助列表（如 `= help: … implements trait From<T>` 多一行 `From<VirtualList<K, M>>`）、错误信息或行号。
- 定位：确认是哪条公开变化导致（`git log`/diff 新增的 public `From`/方法/参数类型）；`gelv-ui`、`gelv-components`、`gelv-token` 各有自己的 `compile_fail` 目标与 `tests/ui/*.stderr`。
- 更新（仅对受影响 crate，走构建锁/让位窗口，`-j 4`）：

```powershell
$env:TRYBUILD='overwrite'; powershell -NoProfile -File scripts/dev/gelv-cargo.ps1 -GelvLane verifier -GelvTask gate-fix test -j 4 -p gelv-components --test compile_fail --locked
Remove-Item Env:TRYBUILD
git diff -- '*.stderr'        # 只接受预期变化：新增行/行号/错误信息随 API 变化
powershell -NoProfile -File scripts/dev/gelv-cargo.ps1 -GelvLane verifier -GelvTask gate-fix test -j 4 -p gelv-components --test compile_fail --locked   # 再跑确认通过
```

- 提交 `.stderr` 的 diff 必须审查：只含预期的新增/变更行，不带无关快照；在修复记录里说明哪条公开 API 变化导致。不要盲目 `TRYBUILD=overwrite` 整个 workspace 后全量提交。

## 7. 复跑与收口

- 修复合入 `integrate` 后 lead 再冻结新快照 → 新 `verify/batch-(N+1)`（新分支，从新 sha 切）复跑 gate；旧验证 worktree 清理、分支保留。
- 全绿标准：fmt/clippy/test/deny 四项 exit 0；test 无 `FAILED`、无 `test result: FAILED`、无挂起/超时；ignored 只有预期项（`uia_gate` 等 `#[ignore]`）；trybuild 全过；deny 四类 ok；summary 的 Snapshot 与 HEAD 一致且 worktree clean。
- 由 lead 把 `integrate` 合入 `main`（一步合并，gate 线只在此后前进）并按里程碑 `tag`/push `origin`；verifier 不 push、不改 `main`/`integrate`。
- 记录：把最终全绿快照 sha、四项 exit/耗时/合计、日志与 `<OutDir>`、已知抖动单跑结果、残余风险写进 `docs/notes/` 的验收/批次记录；保留 verify 分支名与 merge 记录。

## 8. 首次固化实测（2026-12-27，脚本自测）

- 语法/参数：Windows PowerShell 5.1.26100 与 PowerShell 7.7.1 下 AST 解析均无错误；PS 5.1 `-Help` exit 0；PS 5.1/7 `-DryRun`（含从其它 cwd 调用）正确解析快照、默认输出目录与四项命令且不执行；无效 `-Snapshot` exit 64。
- 冒烟（不编译、不占构建锁）：临时 git 仓库（无 Cargo.toml）+ `-RepoRoot <tmp> -NoBuildLock -TimeoutSec 60` + 隔离 `GELV_LOG_DIR`：四项都在 2–3 s 内失败但流程完整——wrapper 真实退出码被传递（fmt 1、clippy 101、test 101、deny 1），四个 `<step>.log` 复制到 OutDir，`summary.md` 写出快照/HEAD/结果表/失败提取（无命中项的末尾回退），gate 退出 1；总耗时 ~10 s。
- 真实全量 gate 尚未用本脚本跑过（等 lead 通知后在最新 `integrate` 快照上跑）。`b826fd3` 的批次数据来自直接 cargo，用作耗时与失败形态参照：fmt 0；clippy 0（140 s，`gelv-samples` 有 cargo manifest warning：unused dependency `gelv-components`）；deny 0（25 s）；test 首轮 fail-fast 963 s 停在 `gelv-components --test compile_fail`，`--no-fail-fast` 全量 26.7 分钟：140 个目标、1018 passed / 8 failed / 1 ignored，另有 3 个真实窗口目标挂起被中止。稳定失败：trybuild `fail_batch4_raw_style.stderr` 缺 `From<VirtualList<K, M>>`（lead 已在 `55fbd02` 修）、`scroll_list` 锚点（`adjust_after_change`）、`text_wrap_consistency` 的 TextInput 缺可访问名称、`component_behavior_batch4` 缺 `/2/0` 几何路径；抖动项：`component_behavior_batch3`、`overlays_wiring_content_toast`、`runtime_window`、`runtime_window_text`、`view_geometry_interaction`（各单跑通过）；挂起：`component_behavior_select_closed`、`text_wiring_window`（本快照两次 >150 s）、`text_wrap_consistency`（首轮挂起、单跑暴露上述语义名称错误）。

## 9. 教训清单

- fail-fast 掩盖失败：gate 固定 `--no-fail-fast`；单包/单目标复跑用 `-p ... --test ...`。
- `cargo test -p` 与 `--workspace` feature 统一不同会重编 `gelv-ui`（首次约 20 s）——不是失败。
- 旧快照（无静默窗口/无构建锁）上真实窗口测试会挂起或像素/帧数抖动；到最新 `integrate` 复跑确认；新设施已显著降低此类问题。
- 历史 wrapper 退出码 bug（`dbe00cf` 修复）提醒：任何“通过”都要日志与摘要互证；`gelv-gate.ps1` 即使 wrapper 报错也会保留日志并提取失败行。
- 已知抖动必须单跑 1–2 次；稳定失败要可复现、有测试名/断言/文件/日志；不把纯模型失败当抖动。
- verifier 只写 `docs/notes/`；修复由 lane 完成并自合并；gate 结论必须对应最终全绿快照；不 push、不改 main/integrate。
- 文档与脚本改动走任务分支自合并（`task/gate-runbook` → `integrate`）；本例改动范围仅 `scripts/dev/` 与 `docs/notes/`。
