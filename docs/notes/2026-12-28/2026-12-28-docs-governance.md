# 2026-12-28 分支收尾与文档治理记录

## 范围

本轮先把当时的 `integrate` 收尾并并入 `main`，随后统一处理仓库文档：根 README 叙事重写与徽章；设计文档目录逐项对照实现并改为叙事/陈述体；新建面向使用者的教程体系；统一文档索引、README 家族、过程记录索引与文档守卫；同步 `AGENTS.md`、路线图、待办和最新过程记录。

## 分支收尾（先做）

- `39eaf5c` 新增 `gelv-devtools/p99` 基础包；`ac30594` 补齐该包缺失的 crate 文档、`Cargo.lock` 与 IDE 模块登记，`clippy -p p99` 通过。
- `ac30594` 快照的闸门记录在 [2026-12-28-gate-p99.md](2026-12-28-gate-p99.md)：fmt/clippy/deny 通过，test 总数 1161 passed / 1 failed / 1 ignored，唯一失败为 `runtime_image_frames` 的真实窗口时序抖动，单测复跑通过。
- `integrate` 合并入 `main`（`5285a8c`），annotated tag `gate/p99-base` 打在 `ac30594`，`main` 推送到 `origin`；清理 18 个已合并的旧 `fix/*`、`task/*` 分支（保留 `main` 与 `integrate`），并 prune worktree。

## 文档治理的交付

- 根 `README.md` 从前往后重写为叙事总览并加静态徽章（Rust 1.101.0、Windows 优先、GPUI 0.3.0、文档入口）。
- `docs/design/liyunian-gelv/` 的 25 份设计文档与入口 README 全部按实现与落定契约核对，补全机制、参数、默认值、错误与测试/守卫现状，改为第三人称现在时的叙事/陈述体；设计条款与已知实现缺口的边界在正文与 [当前待办](../../todo.md) 中保持一致。
- 新建 `docs/guides/` 教程体系：快速入门、格律 API 导览、参数详解、格律参考、读懂样例、进阶用法、排障与常见问题，以及教程索引；教程讲做法、为什么与背后机制，主要章节链接设计文档与源码。
- 统一 `docs/README.md`、设计入口 README、教程索引、过程记录索引与各入口链接；重建 `docs/notes/README.md`，覆盖全部过程记录并补上此前漏收的条目。
- 审计并修订 `gelv/{theme,ui,components,gallery,samples}`、`scripts/{dev,uia}`、`assets/{fonts,icons}`、基线目录的 README，清理 39 个源文件中的过期过程注释（只改注释，不改行为）。
- 同步 `AGENTS.md` 的 Current state、`docs/roadmap.md` 与 `docs/todo.md`；把对照实现时确认的缺口按子系统登记到待办，不把未接线能力写成已实现。
- 独立评审记录在 [2026-12-28-docs-review.md](2026-12-28-docs-review.md)；评审指出的必须修复项（跨显示器 DPI 重算与减少动态效果的现在时错误、教程参数说明、过时引用/测试名、硬编码计数等）已全部修正，文档守卫再补强为精确 token 边界、行内代码剥离、引用式链接、公开模块与全仓 Markdown 链接检查。

## 验证

- 文档守卫：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/check-docs.ps1` 通过；输出覆盖设计文档、106 token key、79/80 根导出、20 个 `gelv_ui` 公开模块、26 个内核组件、教程索引、过程记录索引与全仓本地链接（具体计数见提交与运行输出）。
- 教程代码：在仓库外的临时 crate 用 `cargo check --all-targets` 核对快速入门完整页面、API 导览与主要示例/测试代码；修正 5 处 API、类型与数值错误。
- 最终完整闸门：快照 `7127b2e`（运行手册与命令见 `scripts/dev/README.md`），输出目录 `D:/Project/Liyunian-logs/gate-7127b2e-20261228-051453`；fmt、clippy --workspace、cargo test --workspace（**1162 passed / 0 failed / 1 ignored**，200 个 result 行）与 `cargo deny check` 全部通过。
- 更早一次在 `93d243a` 上的闸门发现 4 项读取文档/README 的验收守卫失败（组件 README 缺 `Checkbox` 行内代码、`typography.md` 角色表与 `layout-responsive.md`/`elevation.md` 示例锚点、`tokens.md` 组合示例锚点）；这些是文档重写与验收测试之间的格式契约问题，已修复文档并同步 `m2_acceptance_values` 的断点锚点后，相关测试逐一复跑通过并由 `7127b2e` 的完整闸门覆盖。

## 合入、标签与清理

- 最终快照 `7127b2e` 通过闸门后，`integrate` 以 fast-forward 方式并入 `main`，annotated tag `gate/docs-unified` 打在闸门提交上，并推送 `main` 与该 tag 到 `origin`。
- 全部文档任务分支（`task/design-*`、`task/guide-*`、`task/docs-*`、`task/notes-index`、`task/readme-*` 等）在合并后清理，worktree 全部移除并 prune；最终只保留 `main` 与 `integrate` 两条本地分支和主工作树。

## 仍待处理

人工门禁（真实 UIA/Narrator、微软拼音 IME、跨机/跨显示器基线、硬件延迟）继续延后；对照实现确认的运行时/组件/性能缺口与性能基线重测已按子系统记录在 [当前待办](../../todo.md)，留待 devtools、热重载与业务种子页等后续任务认领。
