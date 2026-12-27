# 2026-12-27 最终交接记录（M4/M5/M6 收尾）

## 当前状态（2026-12-27 17:00 左右）

- `integrate` HEAD = `517568d`（全部收尾合并已入：M4 运行时接线、M5 全组件与陈列室、M6 五样例、性能预算、dev 基础设施、文档/API 审计、各收尾修复）。`main` 仍停在旧 gate（`ef01e7f`），`origin/main` 更旧；待最终 gate 通过后由 lead 把 `integrate` 并入 `main` 并 push。
- 待验证：最终统一四项 gate 由新验证者 `gate-verify` 在 `verify/batch-4` 快照（`517568d`）运行 `scripts/dev/gelv-gate.ps1`（日志 D:/Project/Liyunian-logs/gate-*，报告 docs/notes/2026-12-27-final-gate.md）。结果未回前不要声称全绿。
- 所有 lane 均已停止/退休（含按 token 用量轮换的老成员）；新成员（finisher-*、conflict-resolver、perf-finisher、merge-finisher-2、gate-verify）完成后亦退出。桌面无幽灵窗口（根因 `view_perf.rs` 开窗漏 `place_silent_window`，已由 `8c426e0` 修：`silent_window_options` + `place_window_offscreen`；`perf-baseline.ps1` 加超时/清理）；无后台 cargo/测试进程；构建/合并锁空闲。
- 人工门禁仍 Pending：真实 UIA/Narrator、微软拼音 IME、跨机/跨显示器基线、硬件延迟等（见 docs/notes/2026-12-27-a11y-gate.md、2026-12-27-m4-acceptance.md、m4-roadmap-acceptance.md）。

## 遗留/backlog（非 gate 阻塞）

- VirtualList 10k 性能基线重测写回 `gelv/ui/perf/baseline.json`（修复后 release exe 重编；`perf-baseline.ps1` 不再弹可见窗口）；跑 `-SkipBuild -Check`。
- 文档真相同步：`m4-api-audit` 后的设计文档回写与缺口状态更新（`docs/notes/2026-12-27-docs-guard.md`），重跑 `scripts/dev/check-docs.ps1`；`docs/notes/README.md` 索引更新（accept-m6 后新增多份 notes）。
- API 审计 §10 列的未修项（`Frame` 未从 gelv_components 重导出、Tabs 空 key 校验、compile_fail 缺 VirtualList 构造样例等）。
- 人工门禁回填与真实 UIA/IME 手工执行。
- 如果最终 gate 报稳定失败：优先按测试归属修复（小问题 lead 直接修；大问题开新 lane），复跑受影响检查后再宣布全绿；抖动项（runtime_window/runtime_interaction/view_geometry_interaction/input_script/component_behavior*/overlays_wiring*）单跑确认即可。

## 流程/工具要点（详见 AGENTS.md、docs/notes/2026-12-27-integration-workflow.md、.agents/skills/liyunian-team 与 liyunian-git）

- 组装规则：lead 管 `integrate`；lane 自行开 worktree/分支，只做 fmt + 基本 cargo check（不跑真实窗口/性能基线/全量测试——由 lead 统一复核）；直接 `git merge --no-ff` 合回 integrate（不必例行 rebase；冲突才 rebase 调整）；合并锁 `.git/integrate.lock` 短临界区；构建用 `scripts/dev/gelv-cargo.ps1`（自动构建锁、-j 4、日志 D:/Project/Liyunian-logs）。
- 按 token 用量轮换成员（会话 usage 在 `~/.dsh/sessions/--D-Project-Liyunian--/<id>/session.v4.jsonl.zstd`）；达到 1–3 亿即退休换新。
- 下一次如果开新会话：读本记录 + AGENTS 的 Current state + docs/todo.md 即可接手 gate 后工作。
