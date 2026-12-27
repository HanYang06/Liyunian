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
- 2026-12-27 追加（用户第二轮要求）：lane agent 获得长期授权，自行开 worktree/分支、必要时把大任务拆成几个完整子交付、基本检查通过后自行 `git rebase integrate` + `git merge --no-ff` 合并回 `integrate`（用 `.git/integrate.lock` 合并锁避免并发冲突；lead 改 `integrate` 也取同一把锁）。lead 改为一次给每条 lane 发一串任务队列，agent 连续做完一个就合并回 `integrate` 再做下一个；lead 审 diff、闸门统一验证、再派修复。

## 起点状态

- `integrate` 从 `main` `ef01e7f` 切出，lead 提交 `097740e`（AGENTS.md/roadmap 规则更新）。
- 已用新流程广播全部 lane（token-core、theme-base、theme-color、theme-font、theme-tools、iced-scout、runtime-uia、verifier）。
- 在途任务（分支已存在）：m5-icon-wiring（theme-tools）、m4-overlays-content（iced-scout）、m5-image-component（theme-color）、m5-batch4（theme-base）、m5-batch3b（token-core）、m4-text-wiring-view2→m4-text-followup（theme-font）。
## 整块交付（2026-12-27 追加，用户要求）

- 一次任务按整块交付派发：完整模块、子系统切片或一批组件（实现、测试、文档、验收证据一体，跨多文件、几百到上千行），不拆成小修小补。
- 同子系统的相邻缺口/后续项并入同一任务与分支处理；lane agent 在当前任务内发现本子系统相邻未完成项（不依赖未合入工作）就一并做完再回报。
- lead 的派发消息要写详细，让 agent 一次拿到完成整块交付所需的全部信息与验收要求。
- 规则已写入 AGENTS.md「Working as a team」与 docs/roadmap.md；提交 `55fdc04`。
## Rebase 规则修正（2026-12-27 追加，用户指出）

- 问题：lane 回报前习惯性 `git rebase integrate`，即使上游变化与自己的分支无关；这抹掉了「分支从哪一版、何时开始开发」的来路信息，还增加冲突与重测。
- 正确前提：只有 `integrate` 的变更**确实影响自己**时才 rebase——与所改文件冲突、所消费的 API/依赖发生变化、或上游变化导致检查失败；并只调整受影响部分。
- 上游前进但无关时：直接 `git merge --no-ff` 把任务分支合入 `integrate`；merge commit 的第二父提交与 merge-base 保留分支起点与开发时间。
- 已更新：AGENTS.md（Working as a team、Development infrastructure 合并锁）、docs/roadmap.md、`.agents/skills/liyunian-git`、`.agents/skills/liyunian-team`。
## Token 用量监控与按量轮换（2026-12-27 追加，用户要求）

- 可见性：DSH 会话存储 `~/.dsh/sessions/--D-Project-Liyunian--/<session-id>/session.v4.jsonl.zstd`；每条 `assistant/message` 事件带 `data.usage {inputTokens, outputTokens, cacheReadTokens, cacheWriteTokens, totalTokens}`；子代理会话 `origin: subagent`、`parentSession` 指向 lead；lead 会话的 `subagent/catalog` 事件给出 childId → 成员名映射。Node 26（`zlib.zstdDecompressSync`）解压汇总即可得每成员累计 token。
- 本轮实测（含 cacheRead 的 total）：theme-font 636M、theme-base 619M、iced-scout 589M、theme-tools 546M、gpui-scout 539M、token-core 498M、theme-color 463M、runtime-uia 350M、runtime-core 184M、verifier 140M；较新的 motion-feedback 117M、overlay-gaps 109M、api-contract 109M、docs-sync 87M、select-polish 71M、design-specs 44M；总计 5.10B。大头是 cacheRead（每步重传前缀），非缓存输入仅 1–2M/成员。
- 规则：成员累计达到约 1–3 亿（或增长很快）即退休换新；老成员立即停止编辑/提交/合并/构建，保留 worktree/分支/未提交改动；由全新成员接手同一 worktree 继续收尾并合并；最终 gate 验证者也用新人。已在 `.agents/skills/liyunian-team` 记录方法。
- 本轮轮换（2026-12-27 16:40 左右）：退休 theme-font/theme-tools/iced-scout/gpui-scout/theme-color/runtime-uia（另 theme-base/token-core 早已退休、verifier 留待最终 gate 换新）；新成员接手：finisher-scroll（m4-scroll-polish2 + m4-uia-semantics）、finisher-runtime（m4-runtime-polish + m4-perf-vlist）、finisher-mail（m6-sample-mail）、finisher-accept-m6（m6-accept + m4-acceptance）、finisher-accept-m5（m5-accept）。
