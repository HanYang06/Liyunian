# 团队协作与 Git 管理 skill 的创建（2026-12-27）

## 背景

用户要求把本轮“蜂群”开发积累的协作经验与 Git 管理问题固化成两个 skill：团队协作与 Git 管理。`liyunian-docs` 之外原有一个空的 `.agents/skills/liyunian-git/` 目录（从未写入内容）。

## 本轮 Git 状态体检（`integrate` 在 `dbe00cf` 时）

- `main` 停在 `ef01e7f`；`origin/main...integrate` 为 0 / 74（`integrate` 领先远端 74 个提交，正常处于 gate 之间，未 push）；`integrate` 上 125 个 merge commit。
- 分支 112 个：`task/*` 104、`verify/*` 3、`fix/*` 2、`integrate`、`main`、harness 工作树分支 1 个；无备份/临时分支；无 tag、无 stash。
- worktree 19 个：主工作树（`integrate`）+ 13 个在途任务 + 3 个过期 `verify-batch-1/2/3`（旧快照）+ harness 的 `.agents/worktrees/dsh-…`。
- `.gitignore` 只有 `target/`；日志根在仓库外 `D:/Project/Liyunian-logs`；`core.autocrlf=true`；remote `origin` = `git@github.com:HanYang06/Liyunian.git`。

## 暴露的 Git 管理问题（已写入 skill 的规则/恢复手册）

1. **并发自合并竞态**：`integrate` 只有一个被检出的主工作树；无锁时两个 lane 同时 merge → 一个要回退重做（`m5-batch3` 与 `m4-runtime-uia` 曾发生）。→ `.git/integrate.lock` + 短临界区。
2. **持锁做长时间 rebase/解冲突**：`m5-batch3b` 分支大 rebase 持锁数分钟，`theme-font` 等锁被阻塞。→ 先在自己 worktree 完成 rebase/解冲突，再取锁；冲突 abort 后立即还锁。
3. **过期/共享清单文件冲突**：`runtime.rs` 末尾测试、README、`samples/mod.rs`、`api_surface`/`component_tokens` 导出数频繁冲突；trybuild `.stderr` 因新增 `From<VirtualList<K,M>>` 过期导致稳定失败。→ 保留双方、重算并集、`TRYBUILD=overwrite` 检查。
4. **包装器退出码假 0**（PS 5.1）：`Start-Process -PassThru` 未 `WaitForExit/Refresh` 时 `ExitCode` 为 null，被 `[int]` 成 0 → 真实编译失败报 OK。→ `exit_code.txt` marker + WaitForExit/Refresh + null 保护（`dbe00cf`）；排错看日志。
5. **旧验证快照**：`verify-batch-3` 在 `b826fd3`（早于静默窗口/构建锁/多次合并）报告的问题部分已在最新 `integrate` 修掉。→ 验证报告必须写快照 commit，行动前在最新快照复跑。
6. **分支/worktree 堆积与缺少 tag**：112 分支、19 worktree；无 gate tag；`verify-batch-*` 过期 worktree 未清。→ 本次清掉 3 个过期 verify worktree（保留分支）；skill 写入 gate 时打 annotated tag 与合并分支清理策略。
7. **主工作树在 `integrate` 而非 `main`**：所有跨工作树命令需显式 `git -C D:/Project/Liyunian …`；一个分支同一时刻只能被一个 worktree 检出，任务分支不得检出 `integrate`/`main`。

## 交付

- `.agents/skills/liyunian-team/SKILL.md`：角色（lead/lane/verifier/docs lane）、整块交付单位、详细派发与任务队列、新/老成员差异与轮换、合并模型、验证分层（任务基本检查/闸门四项/抖动/稳定失败/trybuild）、资源治理、沟通规范、失败模式、反模式。
- `.agents/skills/liyunian-git/SKILL.md`：分支模型、历史规则、commit 风格、合并锁协议、冲突解决、worktree/分支生命周期、gate 合并与推送、恢复手册、当前仓库事实与常用命令。
- `AGENTS.md` 的 Repository notes 增加两个 skill 的指引；`.gitignore` 未改（日志在仓库外、锁与共享 target 在 `.git` 内、`.agents/worktrees` 属 harness）。
- 清理 `verify-batch-1/2/3` worktree（分支 `verify/batch-*` 保留）。

## 规则遵循

`.agents/skills/` 属 agent 文档，按锁定规则用英文撰写；本记录（docs/notes）用中文。两个 skill 是活的：后续机制或真实事故变化时更新。
