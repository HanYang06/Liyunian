# 集成分支协作规则（2026-12-27，用户要求调整）

## 背景

恢复开发后每个任务由 worker 自己跑 fmt/clippy/相关测试，再自己合并到 main；多 lane 并行时验证与合并耗时占比过高，且出现「multi lane 并发合并同一 main」的竞态（m5-batch3 与 m4-runtime-uia 的合并冲突需要回退重做）。用户明确要求：lead 亲自管控一条独立集成分支；各 lane 按需求自行执行、只保证基本 cargo 检查（类型检查、格式）即可回报；测试与完整验证由 lead 统一做；整块收口通过后再统一并入上游。

## 规则（已写入 AGENTS.md「Working as a team」与 docs/roadmap.md）

- lead 掌控集成分支 `integrate`，是开发期间唯一汇合点；`main` 是闸门分支，只在 lead 在 `integrate` 快照上统一验证（fmt / clippy --workspace / cargo test --workspace / cargo deny）通过后由 lead 一次合入 `main`（里程碑 gate 才 push）。
- 每个任务分支/worktree 从 `integrate` 切出；同步只用 `git rebase integrate`，从不把 `integrate`/`main` merge 进任务分支。
- worker 回报前只做基本检查：`cargo fmt --all -- --check` + `cargo check`（或限定 crate 的 `cargo clippy -p <crate> --all-targets --all-features --locked -- -D warnings`）；少量便宜且有针对性的单测可选；不再跑全套测试、trybuild、真实窗口全量或 workspace 全量。
- worker 不自行合并、不提交到 `integrate`/`main`；回报 HEAD、改动摘要、关键决定与已知缺口，由 lead 简审 diff 后由 lead `git merge --no-ff task/<name>` 合入 `integrate`，随后 lead 清理任务 worktree（保留分支）。
- 测试代码仍随任务提交（单元/真实窗口测试都是交付物的一部分），只是默认不在任务内反复长跑；lead 在收口时统一跑、失败再定位给对应 lane 修。
- 验证 agent 只在 lead 通知的 `integrate` 快照（verify/batch-N 分支/worktree）上跑完整四项，不再各自在旧 main 快照上长跑；已知偶发真实窗口时序抖动单跑确认。

## 起点状态

- `integrate` 从 `main` `ef01e7f` 切出，lead 提交 `097740e`（AGENTS.md/roadmap 规则更新）。
- 已用新流程广播全部 lane（token-core、theme-base、theme-color、theme-font、theme-tools、iced-scout、runtime-uia、verifier）。
- 在途任务（分支已存在）：m5-icon-wiring（theme-tools）、m4-overlays-content（iced-scout）、m5-image-component（theme-color）、m5-batch4（theme-base）、m5-batch3b（token-core）、m4-text-wiring-view2→m4-text-followup（theme-font）。
