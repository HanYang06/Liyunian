# 理与念 · 开发路线图

相关：[格律设计文档](design/liyunian-gelv/README.md) · [格律教程](guides/README.md) · [当前待办](todo.md) · [过程记录](notes/README.md)

> 路线图说明接下来按什么顺序做、每段做到什么程度；设计文档是约束来源，选型、决策与验收的过程细节留在 `docs/notes/`。

## 现在在哪

- 格律的基座已经完整落地：`gelv/token`（Token 运行时）、`gelv/theme`（主题语义层，106 角色、语义/对比度检查与清单导出）、`gelv/ui`（私有 GPUI 0.3.0 适配层、基座原语、运行时与测试扩展）、`gelv/components`（26 个内核组件）、`gelv/gallery`（陈列室、四主题×四缩放基线）与 `gelv/samples`（五个集成样例）都在仓库中并通过统一闸门。
- 工程基础设施已经就位：构建锁与合并锁、进程治理、日志聚合、`scripts/dev/gelv-gate.ps1` 四项闸门、`scripts/dev/check-docs.ps1` 文档交叉守卫、真实窗口静默测试、截图/几何/语义/抬升/文本基线与冻结的 release 性能预算（`gelv/ui/perf/baseline.json`）。
- 文档体系已经统一：根 README 以叙事介绍项目；`docs/design/liyunian-gelv/` 的 25 份设计文档（另有入口 README）按当前实现与落定契约改写为叙事/陈述体；`docs/guides/` 提供从快速入门到进阶用法与排障的人性化教程；`docs/notes/` 保留按日期的过程记录；各入口 README 与索引已打通。
- 两个里程碑闸门已经记在 tag 上：`gate/m4-m5-m6`（快照 `cff2bbf`，四项全绿，1162 passed / 0 failed / 1 ignored 人工门禁）与 `gate/p99-base`（快照 `ac30594`，fmt/clippy/deny 通过，测试唯一失败为 `runtime_image_frames` 真实窗口时序抖动、单测复跑通过，记录见 `docs/notes/2026-12-28/2026-12-28-gate-p99.md`）。
- 开发工具的基础包 `gelv-devtools/p99` 已经建立（当前只有最小可执行入口）；下一阶段围绕 devtools、热重载与业务种子页展开。
- 人工勘验（真实 UIA/Narrator、微软拼音 IME、跨机/跨显示器基线、硬件延迟）延后到业务上线后直接拿业务试，清单仍保留在 `docs/notes/2026-12-27/2026-12-27-a11y-gate.md` 与 `docs/todo.md`。

## 接下来

### 1. 文档治理（本轮完成）

根 README 叙事化并加徽章；25 份设计文档（另有入口 README）逐项对照实现并改为叙事/陈述体；`docs/guides/` 建成七篇教程（快速入门、格律 API 导览、参数详解、格律参考、读懂样例、进阶用法、排障与常见问题）；文档总索引、设计/教程入口与过程记录索引统一；文档守卫扩展到教程索引、notes 索引与入口链接；`AGENTS.md`、本路线图与 `docs/todo.md` 同步现状。具体过程见 `docs/notes/` 的 2026-12-28 记录。

### 2. 开发工具 devtools（下一步）

以 `gelv-devtools/p99` 为落点发展开发期工具，先把性能并入 devtools，再做 Inspector：

- **性能观测与预算**：在真实运行时场景上给出 P50/P80/P99 与可观测面板；用 `VirtualList` 的真实组件路径重测 10k 场景、把结果写回 `gelv/ui/perf/baseline.json` 并让 `-Check` 可用。设计文档已如实区分冻结基线与当前 harness 的口径差异。
- **Inspector P0**：语义树、几何、焦点顺序、命中、token、事件与帧轨迹；dev-only，不进入生产公开 API。
- 文档治理中确认的实现缺口（见 `docs/todo.md` 的“文档治理中确认的实现缺口”）随各自子系统任务收口。

### 3. 热重载（单独任务，工程量偏大）

按 `docs/notes/2026-12-27/2026-12-27-hot-reload-design.md` 推进重叠式双进程延迟热载、`gelv-dev watch` supervisor 与资源/主题热载；保持 dev-only，不影响发布构建与生产路径。

### 4. 业务种子页

把 `samples::mail` 升格为真实邮件页，用真实业务页面压测基座，并作为人工勘验的载体；存储、网络、邮件协议仍属于产品/领域层，不进入格律基座。

### 5. 人工勘验（延后）

真实 UIA/Narrator、微软拼音 IME、跨机/跨显示器基线与硬件延迟不阻塞开发；等业务种子页可用后直接拿业务试。

### 6. 顺手项

- 定开源协议与版权声明，补 `LICENSE`、`Cargo.toml` 的 `license` 字段与 README 徽章。
- 补一个真实使用公开常量句柄的样例，人工核对 rust-analyzer 的补全、跳转与重命名。

## 已经完成的里程碑

- **M1.5 复合值契约**：`type.*`、`elevation.*`、`shadow-layer(...)` 等复合 token，CSS 方言与 JSON/TOML 适配器，`ParseContext` 嵌套引用/环/字段路径错误，`SignedLength`、`FontStack`、`TextStyle`、`Elevation`。
- **M2 主题数据**：`themes/` 的 base 与四个 profile，106 个必需语义角色的清单/引用/语义/对比度检查与清单导出。
- **M3 底座选型**：在 GPUI 0.3.0 与 iced 0.14 上做真实主题擂台，选定 GPUI 0.3.0（Windows D3D11），并把底座短板与应对写进设计文档。
- **M4 基座原语**：适配层边界与 API 封口、确定性测试环境、度量/颜色、Box 核心、布局原语、焦点/键盘/指针、文本输入、排版、状态层、抬升、动效、滚动与虚拟化、浮层、图像/图标管线、元素树与运行时、语义树与 AccessKit/UIA 桥、`ViewGeometry`/`ViewSession`。
- **M5 内核组件与陈列室**：26 个内核组件（展示与操作、输入、组织与集合、浮层与反馈、Select），陈列室与四主题×四缩放基线。
- **M6 集成样例**：`mail`、`workspace`、`form`、`confirm`、`editor` 五个薄样例与真实窗口测试；完成定义验收记录见 `docs/notes/2026-12-27/2026-12-27-m6-accept.md` 与 `docs/notes/2026-12-27/2026-12-27-m5-acceptance.md`。

过程的细节、验收证据与修复记录在各里程碑的 `docs/notes/` 记录中，这里只保留完成状态的摘要。

## 怎么推进

开发以任务为单位，按依赖并行推进。lead 负责派发、审查与统一验证；实现由 lane agent 在自己的 worktree 与分支上完成，基本检查通过后通过合并锁用 `git merge --no-ff` 合回 `integrate`。`main` 只在 lead 统一验证通过后前进，里程碑闸门打 tag 并推送；不重写共享历史，不做 PR 流程。

- 任务以完整交付为完成：实现、测试、文档与验收证据一起到位；同一子系统的相邻缺口并入同一任务，不拆成零碎小修。
- 工作区共享文件（根 `Cargo.toml`、`AGENTS.md`、本路线图、`docs/todo.md`、`.agents/skills/`）由 lead 维护；worker 需要改动时先提出。
- 设计文档是约束来源；实现证明设计条款不成立时，先改设计文档再改代码与测试。
- 文档按 `liyunian-docs` 的体裁分工：设计文档与 README 只陈述当前真相，教程解释怎么做与为什么，过程记录按日期保存决策/调查/验收；文档守卫与统一闸门负责防回归。
- 真实窗口测试、全量测试、trybuild、性能基线与跨形状核对由 lead 在闸门统一执行；worker 只做基本检查与少量针对性单测。
- 资源治理：Cargo 构建走 `scripts/dev` 包装器串行化并记录日志；真实窗口测试默认离屏静默；不并发运行重负载构建。

## 一直适用的几条做法

- Token 核不依赖任何 UI 框架；只有一个底座；页面拿不到裸样式、裸颜色、裸尺寸和底座类型，缺能力就回基座补。
- 子系统交付时把自己的测试、基线与检查一起带上，不拖到最后补。
- 不拿 demo 或“先凑个能跑”倒推实现；模块是否完成看设计条款与工程基座的完成定义。
- 这些都是为了自己用着顺手、代码将来还能改，不是为了走流程或给别人看。
