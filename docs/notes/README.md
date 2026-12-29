# 过程与分析记录索引

`docs/notes/` 收录理与念与格律开发过程中的过程记录：按日期记录决策、调查、变更、验收与交接，说明事情如何发生、当时有哪些取舍与证据，以及哪些问题尚未解决。这些记录是写于当天的历史快照，不是当前事实；当前事实以[格律设计文档](../design/liyunian-gelv/README.md)、[开发路线图](../roadmap.md)、[当前待办](../todo.md)与各子系统 README（入口见[根 README](../../README.md)）为准，文档总入口是 [docs/README.md](../README.md)。

想查一个决定为何这样定、备选方案如何比较、某次验收发现或遗留了什么时，从这里按日期与主题找对应记录；要了解系统现在如何工作，从[文档入口](../README.md)进入设计文档与路线图。每条记录里的路径、提交号、分支名、计数与待办只反映写作当时的状态；部分记录写于工作进行中，其结论可能已被同日或后续记录更新。每条链接右侧的一句话概括该记录的范围与主要结论，不替代原文。

## 2026-12-30

- [CI 测试分布检查与周期性全量测试（2026-12-30）](2026-12-30/2026-12-30-ci-test-distribution.md) — 检查现有 GitHub Actions 测试分布，把 PR 轻量测试拆成按变更 crate 运行，新增每周全量测试与失败自动创建 `ci-failure` issue 的工作流。
- [UI 底座超级文件拆分与结构整理（2026-12-30）](2026-12-30/2026-12-30-ui-foundation-split.md) — 把 `gelv/ui/src` 与超大测试/示例按职责机械拆分到目录模块，同步 API 守卫与文档链接，新增 1200 行源文件上限守卫；修复 resvg 0.51 编译基线。

## 2026-12-26

- [字体选型与回退链记录（2026-12-26）](2026-12-26/2026-12-26-font-selection.md) — 记录当时的 UI、Mono、Emoji 三组字体选型、许可证与回退链；其中 emoji 字体与三条 `font.*` 链后来由 `2026-12-26-emoji-asset-switch.md` 取代。
- [GPUI 0.3.0 下 COLR 彩色 emoji 实测记录](2026-12-26/2026-12-26-emoji-colr-probe.md) — 在 GPUI 0.3.0 / DirectWrite 下实测 Noto Color Emoji（CBDT 与 COLRv1）均不可用、Twemoji Mozilla（COLRv0）可画彩色、Noto Emoji 单色可回退，并给出选型建议。
- [emoji 字体资产切换记录（2026-12-26）](2026-12-26/2026-12-26-emoji-asset-switch.md) — 按实测把 emoji 资产切换为 Twemoji Mozilla（彩色主字体）与 Noto Emoji（单色回退），同步主题、测试与设计文档，并声明取代字体选型记录中的 emoji 与 `font.*` 条目。
- [GPUI 0.3.0 能力预检（Windows）](2026-12-26/2026-12-26-gpui-precheck.md) — 预检 GPUI 0.3.0 在 Windows 上的能力与阻塞项：工具链需抬到 1.101.0、圆角裁剪子内容不成立、无法嵌入原生视图。
- [GPUI 0.3.0 M3 擂台记录](2026-12-26/2026-12-26-gpui-arena.md) — 用真实 token 核与主题搭模拟工作台，测量 GPUI 0.3.0 的加载、缩放、长列表、浮层、键盘与 UIA 能力，并记录字体硬伤。
- [iced 0.14 能力预检记录](2026-12-26/2026-12-26-iced-precheck.md) — 预检 iced 0.14 在 Windows 上开箱可用与必须由格律自建的能力，并列出需要设计决定的问题。
- [iced 0.14 M3 擂台记录](2026-12-26/2026-12-26-iced-arena.md) — 在独立 experiments 工作区用真实 token 核、主题与字体搭 iced 0.14 模拟页面，按同口径测量作为底座对比。
- [M3 底座选型报告：GPUI 0.3.0](2026-12-26/2026-12-26-base-selection.md) — 综合预检与擂台证据选定 GPUI 0.3.0（Windows D3D11 后端）与 Rust 1.101.0，不选 iced 0.14，并列出所需缓解措施。
- [M4 组件 API 精确契约：签名、句柄归属与五段调用样例](2026-12-26/2026-12-26-component-api-contract.md) — 冻结 M5 内核组件的公开 API 形状：可编译签名、错误表、状态句柄归属与五段调用样例。
- [M1.5 独立验收记录](2026-12-26/2026-12-26-m15-acceptance.md) — 独立验收 M1.5 复合值、解析上下文与 CSS 适配器，记录缺口、修复与复验结果。
- [M2 独立验收记录](2026-12-26/2026-12-26-m2-acceptance.md) — 独立验收 M2 主题数据与主题工具（themes/、gelv-theme、字体资产），记录通过项与缺口。
- [M3 独立验收记录](2026-12-26/2026-12-26-m3-acceptance.md) — 独立验收 M3 交付，包括选型报告与设计同步、工具链抬升，以及 UIA 计数与五段样例的修正复验。
- [M4 度量与颜色值记录](2026-12-26/2026-12-26-metrics-color.md) — 落地 crate 私有 sRGB 值层与 sRGB 编码值上的 source-over 实证，并把取整、物理像素吸附、hairline、圆角夹取与缩放换算收敛到 `metrics.rs`。
- [排版核心实现记录](2026-12-26/2026-12-26-typography-core.md) — 实现平台无关排版核心：字体目录与回退、emoji 呈现路由、断行/测量/省略算法与 `Text` 构建器。
- [UI 文本适配层切片记录](2026-12-26/2026-12-26-text-adapter.md) — 实现 GPUI 适配层的文本切片：塑形/测量/绘制、`Node::Text` 与字体注册查询。
- [文本输入编辑内核：决定与接口](2026-12-26/2026-12-26-text-input-kernel.md) — 实现平台无关的 `TextInputModel` 编辑内核，记录 grapheme 边界、选区、IME 组字、撤销重做与剪贴板边界。
- [无障碍语义树模型记录](2026-12-26/2026-12-26-semantics-model.md) — 实现平台无关语义树模型：稳定 `NodeId`、闭集角色、状态、动作、关系与快照结构。
- [动效运行时（M4 第 7 步）过程记录](2026-12-26/2026-12-26-motion-runtime.md) — 实现动效运行时：时长/曲线 token、标准过渡、中断重定向与减少动态效果；2026-12-26 起，2026-12-27 收尾。

## 2026-12-27

### 协作、流程与开发基础设施

- [集成分支协作规则](2026-12-27/2026-12-27-integration-workflow.md) — 记录用户要求调整后的协作规则：lead 管控集成分支 `integrate`，lane 只保证基本检查，测试与完整验证由 lead 统一做。
- [命名约定](2026-12-27/2026-12-27-naming-convention.md) — 记录平实、自解释的命名约定与大小写形态，并列出留待统一拍板的既有名字候选。
- [团队协作与 Git 管理 skill 的创建](2026-12-27/2026-12-27-team-git-skills.md) — 把本轮蜂群开发的协作经验与 Git 管理问题固化为 `.agents/skills/liyunian-team` 与 `liyunian-git` 两个 skill。
- [开发基础设施记录（静默测试窗口 / 构建与合并锁 / 进程治理 / 日志聚合）](2026-12-27/2026-12-27-dev-infra.md) — 交付静默测试窗口、构建锁与合并锁、仓库进程治理、日志聚合以及 `scripts/dev` 退出码缺陷修复。
- [M4 暂停检查点记录](2026-12-27/2026-12-27-pause-checkpoint.md) — 记录配额中断与 Timeline 暂停时 `main` 与各 worktree 的状态、已合入分支与其余任务的检查点保存。
- [鼠标点击只在一个窗口生效的事故与排查](2026-12-27/2026-12-27-shell-mouse-incident.md) — 用 Win32 工具排查桌面鼠标输入误路由事故，记录恢复步骤与真实窗口测试挂起留下的后患。
- [热载 / 延迟热载（dev-only）想法记录](2026-12-27/2026-12-27-hot-reload-design.md) — 记录普通热重启、重叠式双进程延迟热载与 dylib 热换三条路线、交换协议、难点与验证顺序。
- [下一阶段重新分配](2026-12-27/2026-12-27-next-stage-replan.md) — 隔离旧收口时间线的 7 个未结项，重新分配到文档治理、devtools、热重载、业务与人工验收四组。

### 文档同步、核对与审计

- [设计文档同步记录（m4-docs-sync）](2026-12-27/2026-12-27-docs-sync.md) — 把 26 份设计文档同步到与实现一致，并完成 token key、公开导出名与相对链接的交叉核对。
- [文档守卫与遗留缺口核对记录（docs-guard）](2026-12-27/2026-12-27-docs-guard.md) — 把一次性文档交叉核对固化为 `scripts/dev/check-docs.ps1` 守卫，并盘点当时仍开放的实现缺口与责任 lane。
- [API 契约与导出核对记录（m4-api-audit）](2026-12-27/2026-12-27-api-audit.md) — 逐项对照冻结的组件 API 契约与实现，记录已裁定的偏差、补充公开原语，并修复可修的守卫、README 与样例缺口。

### M4 元素树、运行时与原语

- [M4 元素树与组件运行时契约](2026-12-27/2026-12-27-element-runtime-contract.md) — 冻结 `Element<M>` 形状、私有节点模型、事件→消息→更新→重建流程、`ViewHost`/`MessageSender`、帧调度与实现拆分，并落入 `component-runtime.md`。
- [元素树基础 `Element<M>` 记录](2026-12-27/2026-12-27-element-core.md) — 实现不透明、拥有型的 `Element<M>` 元素树基础：校验诊断、私有节点协议与公开形状。
- [Box 核心记录](2026-12-27/2026-12-27-box-core.md) — 实现 Box 核心协议：测量、排布、裁剪、绘制与 Box 构建器的纯模型。
- [布局原语（task-41 / m4-layout）过程记录](2026-12-27/2026-12-27-layout.md) — 交付 HStack/VStack/Grid/Spacer/Adaptive/SplitPane 的公开构建器与共享类型、基于 Box 的纯布局算法、`Element<M>` 集成与 SplitPane 纯交互模型。
- [焦点/键盘/指针平台无关模型实现记录](2026-12-27/2026-12-27-focus-model.md) — 实现 `FocusModel`、`KeyDispatcher` 与 `PointerModel`：焦点顺序/roving/陷阱、键盘分发、指针捕获与命中。
- [交互原语与元素语义附着实现记录](2026-12-27/2026-12-27-interaction.md) — 实现 `Pressable`/`FocusScope` 等交互原语，以及元素上的语义附着与关系。
- [交互状态层（M4 第 7 步）过程记录](2026-12-27/2026-12-27-state-layer.md) — 实现交互状态层：状态机、`paint_state`、`StateLayer` 以及叠加优先级与过渡的模型。
- [格律抬升与阴影记录](2026-12-27/2026-12-27-elevation.md) — 实现 flat/raised/overlay/modal 四级抬升、多层阴影配方及主题与渲染契约。
- [视图宿主与运行时记录](2026-12-27/2026-12-27-host-runtime.md) — 交付 `ViewHost`/`MessageSender` 最小垂直切片：消息 FIFO 批处理、重建、帧调度、真实窗口输入归一化与挂载绘制。
- [排版集成记录](2026-12-27/2026-12-27-typography-integration.md) — 把平台无关排版核心接到 GPUI 塑形与绘制：`TextWrap` 命名对齐、GPUI `TextShaper`、`Text`→`Node::Text` 绘制、文本测量与基线。
- [运行时文本测量/绘制折行一致性修复记录](2026-12-27/2026-12-27-text-wrap-fix.md) — 修复运行时文本测量与绘制折行不一致的问题并补相应基线。
- [文本输入接线：模型段过程记录（2026-12-27）](2026-12-27/2026-12-27-text-wiring.md) — 实现文本输入接线的模型段：编辑会话以及键盘/指针/IME 事件到编辑命令的映射。
- [文本输入接线：适配层段过程记录（中间状态）](2026-12-27/2026-12-27-text-wiring-adapter.md) — 记录文本输入接线的适配层段（中间状态）：GPUI 输入事件、IME 与绘制挂接。
- [文本输入运行时与适配层挂接记录（m4-text-wiring-view2）](2026-12-27/2026-12-27-text-wiring-view2.md) — 把文本输入模型挂接到运行时与适配层，完成文本输入接线闭环。
- [文本输入收尾记录（m4-text-followup）](2026-12-27/2026-12-27-text-followup.md) — 收尾文本输入：语义/UIA 消费、TextField/TextArea 真实行为、`TextAreaHeight` 与焦点滚入。
- [运行时集成记录（批次 1：layout）](2026-12-27/2026-12-27-runtime-integration.md) — 把布局节点接入运行时（批次 1），记录 lowering、消息重建与验证。
- [运行时集成批次 2 记录（interaction 挂载接点）](2026-12-27/2026-12-27-runtime-interaction.md) — 把交互原语接入运行时布局 lowering 钩子，完成交互闭环与真实窗口验证。
- [运行时收尾记录（m4-runtime-polish）](2026-12-27/2026-12-27-runtime-polish.md) — 收尾运行时：系统光标映射、减少动态效果下的定时帧、`Text::max_lines(0)` 静态诊断、ViewGeometry 覆盖补全与离窗/失焦清理修复。
- [测试扩展记录（task-49 / m4-testing-extension）](2026-12-27/2026-12-27-testing-extension.md) — 交付测试扩展：真实窗口 `ViewSession`、截图/几何捕获、输入脚本扩展与失败产物写入。
- [验收 fixtures 记录（task-56 / m4-fixtures）](2026-12-27/2026-12-27-fixtures.md) — 用纯 CPU 与真实窗口 fixtures 跨原语组合验证公开 API 形状、校验诊断与运行时消息。
- [ViewGeometry/ViewSession 扩展记录（task-61 / m4-view-geometry）](2026-12-27/2026-12-27-view-geometry.md) — 扩展 ViewGeometry/ViewSession：元素身份路径几何、布局与交互读回，并更新 fixtures。

### 滚动与虚拟化

- [滚动与虚拟化纯模型：决定与接口](2026-12-27/2026-12-27-scroll-model.md) — 实现滚动与虚拟化平台无关纯模型：`ScrollState` 偏移/夹取/滚动链/焦点滚入、滚动条几何与拖动、锚定与 `VirtualListState`。
- [滚动原语（ScrollArea / scroll_wiring）过程记录](2026-12-27/2026-12-27-scroll-primitive.md) — 实现 `ScrollArea` 公开原语、crate 内 `ScrollNode` 与 `scroll_wiring` 运行协议。
- [滚动接线过程记录（滚动条绘制辅助与 ScrollArea 挂载/运行时）](2026-12-27/2026-12-27-scroll-wiring.md) — 完成滚动条绘制辅助与运行时协议，以及 `ScrollArea` 的挂载/布局/绘制/输入/`on_scroll`/帧调度。
- [滚动收尾：焦点最小滚入接线（m4-scroll-polish，部分交付）](2026-12-27/2026-12-27-scroll-polish.md) — 交付滚动收尾中的通用焦点变化最小滚入；出窗捕获、滚动语义、像素验证与文档留待后续记录。
- [滚动收尾余项记录（m4-scroll-polish2）](2026-12-27/2026-12-27-scroll-polish2.md) — 完成出窗指针捕获、滚动区域语义/UIA、滚动条 4 主题 × 4 缩放像素验证、VirtualList 锚点修复与收尾文档。

### 浮层

- [浮层平台无关模型与公开原语记录（overlays）](2026-12-27/2026-12-27-overlays-model.md) — 实现浮层平台无关模型（定位/翻转避让、层级、模态、焦点与生命周期）及公开原语。
- [浮层接线记录（A 阶段：纯逻辑与绘制模块）](2026-12-27/2026-12-27-overlays-wiring.md) — 交付浮层接线 A 阶段的纯逻辑与绘制模块：层值与锚点间距、槽位同步、退场过渡及绘制辅助。
- [浮层接线收尾记录（m4-overlays-content）](2026-12-27/2026-12-27-overlays-content.md) — 收尾浮层内容子树：`RuntimeHook`、Modal 焦点、Toast 交互与嵌套浮层。
- [浮层内容收尾二记录（m4-overlay-followup）](2026-12-27/2026-12-27-overlay-followup.md) — 补齐浮层内容内的 TextInput/Image/IconGlyph/ScrollArea、Toast 视觉与内容几何读回。
- [浮层内容剩余缺口收尾记录（m4-overlay-gaps）](2026-12-27/2026-12-27-overlay-gaps.md) — 收尾浮层内容剩余缺口：Popup 触发者语义、首帧定位挂载、嵌套浮层/Toast/模态 trap 回归与真实窗口测试。

### 图像与图标

- [图标管线（M5 批 1 前置）过程记录](2026-12-27/2026-12-27-icons.md) — 以 `build.rs` 构建期读取 `assets/icons` 生成并校验几何表，交付公开 `icons` 模块（`Icon`/`IconSize`/`icon_geometry`）、适配层图标绘制与真实窗口探针。
- [M5 批 1 收尾：IconGlyph 运行时矢量绘制与信息性图标语义（task-63）](2026-12-27/2026-12-27-icon-wiring.md) — 把 `IconGlyph` 接入运行时矢量绘制，并用信息性图标语义暴露可访问名称。
- [图像资源核心（M4→M5 批 1 前置）记录](2026-12-27/2026-12-27-image-core.md) — 实现图像资源核心：来源与格式探测、后台解码与取消、缓存、失败记录与 `fit_image` 拟合几何。
- [受限静态 SVG 子集记录](2026-12-27/2026-12-27-svg-subset.md) — 实现受限静态 SVG 子集：白名单校验、按目标尺寸/密度栅格化与拒绝用例。
- [图像节点与适配层绘制记录](2026-12-27/2026-12-27-image-node.md) — 实现 crate 内 `ImageNode`/`ImageMount`、每窗口图像阶段、纹理上传与真实窗口像素探针。
- [图像布局叶与公开低层图像元素原语记录](2026-12-27/2026-12-27-image-leaf.md) — 实现 `ImageView<M>`、`image_leaf_box`、`FrameImageItem` 与 `ImageStage` 身份对账。
- [图像节点运行时接线记录](2026-12-27/2026-12-27-image-runtime.md) — 把图像节点接到 `ViewHost` 图像根、每窗口 `ImageStage<M>`、回调消息与帧唤醒。
- [M5 图像组件、错误占位 chrome 与图像语义记录](2026-12-27/2026-12-27-m5-image-component.md) — 实现 `gelv_components::Image<M>`、`paint_icon` 失败提示与 `SemanticRecordKind::Image` 语义记录。

### 语义与无障碍

- [语义树运行时构建与 AccessKit/UIA 桥记录](2026-12-27/2026-12-27-uia.md) — 从运行时构建语义树并接 AccessKit/Windows UIA 平台桥。
- [运行时语义树/UIA 接线记录（runtime-uia）](2026-12-27/2026-12-27-runtime-uia.md) — 把语义树运行时与 AccessKit/UIA 桥接到运行时与 `ViewRoot`，使真实窗口的语义树可构建、读回与动作回写。
- [浮层内容语义/UIA 映射收尾记录（m4-uia-overlay）](2026-12-27/2026-12-27-uia-overlay.md) — 补齐浮层内容的语义节点、关系与 UIA 映射并加测试。
- [语义/无障碍收尾记录（m4-uia-semantics）](2026-12-27/2026-12-27-uia-semantics.md) — 收尾组件级语义快照覆盖、集合/关系/动作与无障碍行为，并更新门禁记录状态。
- [无障碍门禁脚手架与验收记录（m4-uia-gate）](2026-12-27/2026-12-27-a11y-gate.md) — 交付真实 Windows UIA 读回脚本 `scripts/uia/uia_readback.ps1` 与门禁脚手架/人工门禁清单，并记录验收范围与结果。

### M5 组件、陈列室与性能

- [M5 批 1 组件与低层图标/带样式容器原语记录](2026-12-27/2026-12-27-components-batch1.md) — 创建 `gelv-components`，交付低层 `Frame`/`IconGlyph` 原语与批 1 组件（Surface、Divider、Badge、Button、IconButton、Icon 等）及对应守卫与测试。
- [M5 批 2 输入组件记录](2026-12-27/2026-12-27-components-batch2.md) — 交付字段框架与输入组件：TextField、TextArea/`TextAreaHeight`、Checkbox、Switch、RadioGroup/RadioOption。
- [M5 批 3（组织与集合前半）记录](2026-12-27/2026-12-27-components-batch3.md) — 交付 ListRow、Tabs/TabItem 与 `ScrollArea`/`SplitPane` 等重导出；`Element<M>: Clone` 由 lead 裁定并记录。
- [M5 批 3b：VirtualList 组件壳与运行时惰性实现/回收记录](2026-12-27/2026-12-27-components-batch3b.md) — 交付 `VirtualList<K, M>` 组件壳与运行时惰性实现、回收、高度回填/锚定、roving 焦点、键盘滚入与 10k 性能测试。
- [M5 批 4 浮层与反馈记录](2026-12-27/2026-12-27-components-batch4.md) — 交付浮层与反馈组件：Tooltip、Popover、Menu、Dialog、Toast/ToastHost、Spinner、Progress 及真实窗口测试。
- [M5 批 4b Select 记录](2026-12-27/2026-12-27-components-select.md) — 交付 `Select<V, M>`/`SelectOption<V>` 组件、契约签名与校验/守卫测试；真实窗口展开态行为留待依赖合入后补跑。
- [Select/Listbox 收尾记录（select-polish）](2026-12-27/2026-12-27-select-polish.md) — 收尾 Select/Listbox：初始活动项、Up/Down 展开步进、悬停活动项、typeahead 清空、虚拟列表、容器焦点环、集合语义与标签聚焦。
- [动效与反馈收尾记录（m5-motion-feedback）](2026-12-27/2026-12-27-motion-feedback.md) — 收尾 Spinner/Progress 活动指示、连续动画帧节奏、Toast 按钮交互与 TextArea 内部滚动；记录中检查证据段留待 gate 后补。
- [M5 陈列室与验收设施记录（gelv-gallery）](2026-12-27/2026-12-27-gallery.md) — 交付陈列室与验收设施：11 分节、四主题 × 四缩放矩阵、截图/几何/语义基线、键盘与指针脚本、对比度检查及结构与基线测试。
- [M4 性能预算冻结记录](2026-12-27/2026-12-27-perf-budget.md) — 把 release 性能基线 harness 扩展到全部必测场景，实测 3 遍后冻结预算与硬约束，并提供 `-Check` 回归检查脚本。
- [性能收尾记录（m4-perf-vlist）](2026-12-27/2026-12-27-perf-vlist.md) — 把 10k 列表场景改用 `VirtualList`、修复桌面上的幽灵性能窗口、为性能脚本加超时与清理兜底；基线重测与写回留待 lead。

### M6 样例

- [设置/表单页样例记录（m6-sample-form）](2026-12-27/2026-12-27-samples-form.md) — 实现 `samples::form` 设置/表单页样例：表单字段、Select、RadioGroup、Switch/Checkbox、Toast 与保存/撤销流程。
- [工作区样例记录（samples::workspace）](2026-12-27/2026-12-27-m6-sample-workspace.md) — 实现 `samples::workspace` 三栏工作区样例：分栏、面板切换、紧凑/中/展开方案、主题与缩放。
- [删除确认模态流样例记录（m6-sample-confirm）](2026-12-27/2026-12-27-sample-confirm.md) — 实现 `samples::confirm` 删除确认模态流样例：Popover、Menu、Dialog 的焦点进入/关闭归还与 Toast 撤销。
- [大文本与中文编辑样例记录（samples::editor）](2026-12-27/2026-12-27-sample-editor.md) — 实现 `samples::editor` 大文本与中文编辑样例：多字段编辑、预览同步、只读/禁用与页面滚动。
- [邮箱式多栏 + 10k 虚拟列表示例记录（m6-sample-mail）](2026-12-27/2026-12-27-sample-mail.md) — 实现 `samples::mail` 邮箱式三栏样例：10k 虚拟邮件列表、选择/键盘/滚轮、阅读栏与更多操作菜单；记录未读键碰撞修复与收尾时未跑完的验收项。
- [M6 五样例无障碍/语义专项审计](2026-12-27/2026-12-27-m6-a11y-audit.md) — 只读审计五个 M6 样例的语义树、键盘/焦点测试覆盖与缺口，逐样例给出建议；审计中 mail 的行号与集合计数基于未合入的早期版本。
- [M6 验收与收尾记录（m6-accept）](2026-12-27/2026-12-27-m6-accept.md) — 整理 M6 样例验收对照表，补 confirm/workspace 的 CPU 状态机测试并清理样例依赖；记录当时 `samples::mail` 仍在途、5 样例整体未关闭。

### 验收、闸门与收尾

- [M4 验收记录与人工门禁清单（m4-fixtures-final）](2026-12-27/2026-12-27-m4-acceptance.md) — 整理 M4 自动化证据索引与人工门禁清单，新增 `fixtures_runtime` 跨原语验收样例并记录缺口。
- [M4 路线图完成定义验收资料汇总](2026-12-27/2026-12-27-m4-roadmap-acceptance.md) — 按路线图 M4 的 11 条完成定义逐条汇总实现、测试、基线、记录与人工门禁证据；资料时点在途分支记为未合入。
- [M5 完成定义验收记录（m5-accept）](2026-12-27/2026-12-27-m5-acceptance.md) — 按 8 条组件完成定义逐组件核验 26 个内核组件与陈列室，记录通过项与开放缺口；不代表 lead 的最终门禁结论。
- [闸门验证运行手册（四项标准检查）](2026-12-27/2026-12-27-gate-runbook.md) — 记录 lead 冻结快照、verifier 在只读 worktree 运行 `scripts/dev/gelv-gate.ps1` 四项检查并写报告的流程与口径。
- [最终闸门验证记录（verify-batch-4，快照 517568d）](2026-12-27/2026-12-27-final-gate-batch4.md) — 记录一轮失败的闸门：clippy 11 错、真实窗口 paint 阶段断言 panic 导致 58 个测试二进制崩溃/挂起，以及 3 项纯模型与 2 项守卫稳定失败。
- [最终闸门验证记录（verify-batch-7，快照 cff2bbf）](2026-12-27/2026-12-27-final-gate.md) — 记录 `cff2bbf` 上四项检查全绿：fmt、clippy、test（1162 passed / 0 failed / 1 ignored，trybuild 全过）与 deny。
- [最终交接记录（M4/M5/M6 收尾）](2026-12-27/2026-12-27-final-handoff.md) — 汇总 gate 全绿、`integrate` 并入 `main`、`gate/m4-m5-m6` 注释标签与 push，并列出仍待办的人工门禁、backlog 与候选方向。

## 2026-12-28

- [p99 基础包与下一阶段登记的闸门记录](2026-12-28/2026-12-28-gate-p99.md) — 记录 `ac30594` 快照的闸门结果：fmt/clippy/deny 通过，test 唯一失败 `runtime_image_frames` 为窗口时序抖动且单测复跑通过；随后并入 `main` 并创建 `gate/p99-base` 标签。
- [文档治理评审记录（docs-verify）](2026-12-28/2026-12-28-docs-review.md) — 独立评审根 README、设计文档、教程、索引、README 家族与现状文件，并实测文档守卫：记录核对过的事实与证据、必须修复的事实错误与过时引用、设计条款与已知缺口的边界，以及守卫变异探针与逻辑弱点。
- [分支收尾与文档治理记录](2026-12-28/2026-12-28-docs-governance.md) — 记录 p99 基础包收尾并入 main/gate/p99-base 后的文档治理：README 叙事重写与徽章、25 份设计文档叙事化对照、7 篇教程、索引与守卫加强、评审修复、最终闸门 7127b2e（四项全绿，1162 passed）及合并/标签/清理。
