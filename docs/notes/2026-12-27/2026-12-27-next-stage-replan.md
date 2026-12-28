# 2026-12-27 下一阶段重新分配

## 背景

- M4/M5/M6 已在快照 `cff2bbf` 上通过最终四项检查（1162 passed / 0 failed / 1 ignored，唯 `uia_gate` 人工门禁被忽略）；`integrate` 并入 `main`（`b30f0dd`），annotated tag `gate/m4-m5-m6` 已 push 到 origin。
- 旧收口时间线 `tree-b3dc2acaf50a3ea5` 的导出文件（项目根目录 `格律 v0 收口与验收（gate → main → 人工门禁 → backlog）.timeline.json`）在本记录完成后删除。
- 旧时间线剩余 7 个未结叶子：`manual-gates`、`backlog-perf-vlist`、`backlog-docs-truth`、`backlog-api-audit`、`cand-devtools-inspector`、`cand-deferred-hot-reload`、`cand-business-seed`。
- 用户决定：这 7 项不按原样执行，隔离后重新分配；文档治理（设计文档改为叙事/陈述体、notes 统一修订勘验、AGENTS.md 与 README 完善）先立为要项，什么时候做后面再定。

## 隔离与归属对照（旧 7 项 → 新安排）

| 旧叶子（旧树 id） | 原任务板 | 新归属 | 处理 |
| --- | --- | --- | --- |
| `manual-gates` 人工门禁 | task-94 | `manual-verification-deferred` | 延后：等业务上线直接拿业务试 |
| `backlog-perf-vlist` VirtualList 10k 性能基线 | task-95 | `devtools-perf-observability` | 并入 devtools：真实 P50/P80/P99 + 可观测面板，顺带重测写回 baseline.json |
| `backlog-docs-truth` 文档真相同步 | task-96 | `design-docs-narrative` + `notes-consolidation` | 并入文档治理 |
| `backlog-api-audit` API 审计小项 | task-97 | `api-audit-cleanup` | 保留（文档治理组） |
| `cand-devtools-inspector` Inspector P0 | — | `devtools-inspector` | 保留（devtools 组） |
| `cand-deferred-hot-reload` 延迟热载 | — | `hot-reload` | 单独成任务（工程量偏大） |
| `cand-business-seed` 业务种子页 | — | `business-seed` | 保留（业务与人工验收组，先于人工勘验） |

## 新时间线 `tree-5e1429708fa552de` 的分组

1. **文档治理（要项，先立）**：`design-docs-narrative`（26 份设计文档改叙事/陈述体）；`notes-consolidation`（98 份 notes 统一修订勘验整理）；`agents-readme-polish`（AGENTS.md 与各级 README）；`api-audit-cleanup`（原 API 审计小项）。
2. **开发工具 devtools（性能并入）**：`devtools-inspector`（Inspector P0）；`devtools-perf-observability`（真实 P50/P80/P99 + 可观测面板 + VirtualList 10k 基线重测写回）。
3. **热重载（单独成任务）**：`hot-reload`（重叠式双进程延迟热载 + gelv-dev watch supervisor + 资源/主题热载；验证顺序见 `docs/notes/2026-12-27/2026-12-27-hot-reload-design.md`）。
4. **业务与人工验收**：`business-seed`（把 `samples::mail` 升格为真实邮件页）；`manual-verification-deferred`（延后的人工勘验）。
5. **已隔离的原 7 项**：以 retired 叶子留档，各自指向新归属。

## 规则

- 文档治理按 `.agents/skills/liyunian-docs`：结果文档（设计文档）只陈述“现在是怎样”，用第三人称、现在时、陈述语气；祈使式规约、版本/日期/状态、what changed、待办检查表与决策过程移出或改写为设计性质；过程记录留在 notes（可有日期与历史）。
- 性能只在 devtools 里做真实度量（P50/P80/P99），不再单独列性能基线任务。
- 人工勘验不阻塞任何开发；等业务上线直接拿业务试。
- 本次只做“隔离 + 重新分配 + 登记（时间线与 todo/roadmap）”；正式开工顺序由用户后续拍板，尚未启动任何子代理或代码改动。
