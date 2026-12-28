# 理与念 · 文档

理与念的文档按读者要回答的问题分成几条线：根 README 是项目总览，教程教怎样使用格律，设计文档陈述当前设计并给出约束，过程记录保存决策与证据，路线图与待办说明先后顺序和眼前动作。这几类文档互相链接，各自只写自己那一类事实。

在线文档站：<https://hanyang06.github.io/Liyunian/>，由 GitHub Pages 从本目录构建；本页同时是文档站的首页。

## 文档分工

| 文档 | 回答什么 | 入口 |
| --- | --- | --- |
| 根 README | 理与念与格律是什么、设计取向、建设现状、仓库各目录的职责。它是项目总览，不是教程，也不充当 API 手册。 | [仓库 README](../README.md) |
| 教程（`docs/guides/`） | 怎样把格律用起来：从环境准备与第一页，到参数、样例、参考、进阶用法与排障；讲步骤、为什么这样做与背后的机制。 | [教程索引](guides/README.md) |
| 设计文档（`docs/design/liyunian-gelv/`） | 格律当前的设计真相与约束来源：每个子系统现在是什么、由哪些机制与约束构成、约束为什么成立。它不是教程；实现证明某条约束不成立时，先改设计文档，再改代码与测试。 | [格律设计文档](design/liyunian-gelv/README.md) |
| 过程记录（`docs/notes/`） | 按日期保存的决策、调查、验收与交接：事情如何发生、当时权衡了什么、证据是什么。当前事实以设计文档、路线图与子系统 README 为准。 | [过程记录索引](notes/README.md) |
| 路线图与待办 | [路线图](roadmap.md) 说明开发顺序、每个里程碑的完成标准与推进方式；[待办](todo.md) 列出眼前要做的事。开发顺序与当前动作以这两份为准；与设计文档冲突时，以设计文档为准。 | [路线图](roadmap.md) · [待办](todo.md) |

## 按目标选择阅读路径

### 第一次来

从[仓库 README](../README.md)知道理与念与格律在做什么，再读[快速入门](guides/quick-start.md)：在 Windows 上确认构建、打开陈列室、跑过五个样例，并写出一页带计数按钮的页面。之后看[读懂样例](guides/examples.md)，或直接运行[组件陈列室](../gelv/gallery/README.md)与[五个集成样例](../gelv/samples/README.md)，对照真实代码里状态、视图、消息与更新怎样接起来；[格律 API 导览](guides/api-tour.md)给出从 token 到可交互页面的整张地图。

### 准备开发

1. 跟完[快速入门](guides/quick-start.md)第 6 节，亲手写出并运行第一页。
2. 读[格律 API 导览](guides/api-tour.md)，弄清视图函数、组件构造器、`ViewHost`、消息队列与测试会话各自的位置。
3. 写页面前查[组件 API 形式](design/liyunian-gelv/component-api.md)与[组件运行时与页面元素树](design/liyunian-gelv/component-runtime.md)；选组件与属性查[内核组件](design/liyunian-gelv/kernel-components.md)。
4. 值从哪来、怎样改，查[参数详解](guides/parameters.md)；名字、导出、命令与文件位置查[格律参考](guides/reference.md)；[读懂样例](guides/examples.md)逐章拆解陈列室与五个样例。
5. 构建、日志与检查走 [scripts/dev/README.md](../scripts/dev/README.md)；测试环境、基线与组件完成定义见[工程基座](design/liyunian-gelv/engineering-foundation.md)。

### 查设计原因

从[格律设计文档](design/liyunian-gelv/README.md)的总纲读起：[ui-foundation.md](design/liyunian-gelv/ui-foundation.md) 说明分层与 Token 对象模型，[foundation-scope.md](design/liyunian-gelv/foundation-scope.md) 判定哪些能力属于基座，[component-api.md](design/liyunian-gelv/component-api.md) 规定调用形式与公开边界。需要某个子系统的机制或约束时直接看对应分组；设计文档只陈述当前设计，当时有哪些备选、为什么选中这一项、验证数据与验收记录，沿链接去[过程记录](notes/README.md)查看。

### 查历史决策

过程记录按日期归档在[过程记录索引](notes/README.md)，覆盖 UI 底座选型、组件 API 契约、元素树与运行时契约、文档同步、验收与交接等条目。典型入口：[M3 底座选型报告](notes/2026-12-26/2026-12-26-base-selection.md)、[组件 API 契约](notes/2026-12-26/2026-12-26-component-api-contract.md)、[元素树与组件运行时契约](notes/2026-12-27/2026-12-27-element-runtime-contract.md)、[集成分支协作规则](notes/2026-12-27/2026-12-27-integration-workflow.md)。开发顺序看[路线图](roadmap.md)，眼前事项看[待办](todo.md)。

### 参与维护

- 仓库工作规则在 [AGENTS.md](../AGENTS.md)；里程碑顺序以及任务如何分派、合入见[路线图](roadmap.md)的“怎么推进”，当前做法记录在[集成分支协作规则](notes/2026-12-27/2026-12-27-integration-workflow.md)与[闸门验证运行手册](notes/2026-12-27/2026-12-27-gate-runbook.md)。
- 构建锁、合并锁、进程治理、日志、四项闸门与文档守卫的命令和退出码在 [scripts/dev/README.md](../scripts/dev/README.md)；测试层、截图/几何/语义基线、API 封口、性能预算与文档交叉守卫的设计见[工程基座](design/liyunian-gelv/engineering-foundation.md)。
- 改动组件、接口或文档后，同步设计文档并运行 `scripts/dev/check-docs.ps1` 文档守卫；当前要做的维护项见[待办](todo.md)。

## 其他关键入口

| 位置 | 内容 |
| --- | --- |
| [scripts/dev/README.md](../scripts/dev/README.md) | 构建锁、合并锁、进程治理、日志、四项闸门与文档守卫 |
| [gelv/gallery/README.md](../gelv/gallery/README.md) | 组件陈列室：11 个分节、四主题四缩放、基线与运行入口 |
| [gelv/samples/README.md](../gelv/samples/README.md) | 五个集成样例：mail、workspace、form、confirm、editor |
