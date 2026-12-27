# 格律教程

格律的教程面向要使用它写界面的人：从在 Windows 上跑起仓库、写出第一页，到参数、样例阅读、进阶用法与排障。教程讲“怎么做、为什么这样做、背后机制是什么”，围绕使用路径组织，步骤和示例可以很具体。

教程不替代设计文档。[格律设计文档](../design/liyunian-gelv/README.md)陈述格律现在的设计是什么、有哪些约束以及约束为什么成立；教程解释怎样使用这些设计，两者常互相链接。决策经过、调查证据与验收记录属于过程，保存在按日期归档的[过程记录](../notes/README.md)里。项目总览与仓库地图在[仓库 README](../../README.md)，开发治理脚本见 [scripts/dev/README.md](../../scripts/dev/README.md)，入口总览在[文档索引](../README.md)。

## 七篇教程

- [快速入门 · quick-start.md](quick-start.md)：在 Windows 上确认仓库可构建，打开陈列室并运行五个样例，理解消息循环、状态归属、主题准备与布局测量四件事，然后新建 crate 写出标题、计数与按钮组成的第一页。文中给出成功标志与常见问题的检查。
- [格律 API 导览 · api-tour.md](api-tour.md)：跟着“快速捕获”小面板从主题值、token 句柄和已预热的主题走到 `Element<M>`、消息更新、`ViewHost`、组件与 `ViewSession` 真实窗口测试。读完后有一张按需查阅的 API 地图，知道每层负责什么、何时直接用原语、何时用组件。
- [参数详解 · parameters.md](parameters.md)：把参数分成主题 token、组件与布局闭集参数、宿主与运行参数三类，说明值写在哪、默认从哪来、改动会在哪里生效。覆盖 106 个角色与四份 profile、dp/UiScale/取整、`SizeRule` 与响应式、文本角色与换行、组件尺寸档与状态默认值。
- [格律参考 · reference.md](reference.md)：从一次点击到一帧的链路出发，速查 crate 依赖、公开模块与根导出、26 个内核组件入口、106 个 token 族与代表 key、错误与诊断、最短启动入口、常用命令与脚本、环境变量以及基线和性能文件位置。适合已经动手、需要查名字、命令或文件位置的时候。
- [读懂样例 · examples.md](examples.md)：讲解陈列室与五个集成样例（邮箱、工作区、表单、删除确认、大文本编辑）怎样组装页面，以及真实窗口测试怎样用输入脚本、可控时钟、几何和语义快照断言行为。每个样例都总结值得借鉴的模式与边界，并说明把它们变成真实页面还需要补什么。
- [进阶用法 · advanced-usage.md](advanced-usage.md)：面向已经能写出可运行页面的读者，讨论状态放置与跨重建身份、文本输入与输入法、浮层与嵌套浮层、滚动与虚拟列表、主题扩展、语义无障碍、确定性测试、开发治理与性能预算。每章从真实处境出发解释机制，再给出写法。
- [排障与常见问题 · troubleshooting.md](troubleshooting.md)：把错误放回它出现的关口——主题准备、编译期样式守卫、挂载前 `validate()` 诊断、文本输入绑定、浮层与焦点、滚动与虚拟列表、真实窗口测试、缩放与 DPI、`test-support`、构建锁与日志——再给出对应修法。末尾附 `scripts/dev` 命令速查。

## 推荐阅读顺序

1. [快速入门](quick-start.md)：先把仓库跑起来，写出第一页。
2. [格律 API 导览](api-tour.md)：把第一页里的每一层展开，形成 API 地图。
3. [读懂样例](examples.md)：看陈列室与五个样例怎样使用同一套 API，以及测试如何驱动真实窗口。
4. [参数详解](parameters.md)：把值、默认值与改动位置归位。
5. [进阶用法](advanced-usage.md)：处理状态与身份、输入法、浮层、滚动、主题扩展、无障碍、测试、治理与性能。
6. [格律参考](reference.md)与[排障与常见问题](troubleshooting.md)：前者查名字、命令与文件位置，后者按错误所在关口定位问题。

不必一次读完：先读跟手头问题最近的一篇，其余当作案头参考。想追问某条规则为什么这样定，从每篇章首或末尾的设计文档链接进入[格律设计文档](../design/liyunian-gelv/README.md)；当时的取舍与证据在[过程记录](../notes/README.md)。

## 按目标跳转

| 目标 | 先读 | 再读 |
| --- | --- | --- |
| 在本机跑起来，看到格律长什么样 | [快速入门](quick-start.md)的环境、陈列室与样例小节 | [读懂样例](examples.md)的陈列室与测试小节；[gelv/gallery](../../gelv/gallery/README.md) 与 [gelv/samples](../../gelv/samples/README.md) |
| 理解一个页面怎样从状态变成窗口 | [格律 API 导览](api-tour.md) | [组件运行时](../design/liyunian-gelv/component-runtime.md)、[组件 API 形式](../design/liyunian-gelv/component-api.md) |
| 知道某个值从哪来、怎样改 | [参数详解](parameters.md) | [Token 运行时](../design/liyunian-gelv/tokens.md)、[主题与度量](../design/liyunian-gelv/theme-metrics.md)、[颜色、表面与状态层](../design/liyunian-gelv/color-surfaces.md) |
| 照着一个完整页面写 | [读懂样例](examples.md) | 五个示例的源码与测试（[gelv/samples](../../gelv/samples/README.md)） |
| 查名字、导出、组件入口、命令与文件位置 | [格律参考](reference.md) | [组件 API 形式](../design/liyunian-gelv/component-api.md) 与 [内核组件](../design/liyunian-gelv/kernel-components.md) |
| 页面变大，需要可靠的输入法、浮层、滚动、主题与无障碍 | [进阶用法](advanced-usage.md) | 各章开头链接的设计文档 |
| 出错、测试卡住或基线不一致 | [排障与常见问题](troubleshooting.md) | [scripts/dev/README.md](../../scripts/dev/README.md)、[过程记录](../notes/README.md) |
| 理解某条约束为什么这样定 | [格律设计文档](../design/liyunian-gelv/README.md) | [过程记录](../notes/README.md) |
| 参与开发、构建、合并与验证 | [scripts/dev/README.md](../../scripts/dev/README.md) | [开发路线图](../roadmap.md)、[当前待办](../todo.md)、[工程基座](../design/liyunian-gelv/engineering-foundation.md) |
