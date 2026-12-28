# 运行时集成记录（批次 1：layout；interaction 待接）（2026-12-27）

任务：m4-runtime-integration 批次 1（task-48，Timeline tree=tree-d6410adbbe657be9），分支 `task/m4-runtime-integration`，worktree `D:/Project/Liyunian-worktrees/m4-runtime-integration`，从 main `399502a`（runtime 最小闭环 + layout）切出；实现期间 main 前进到 `40b80c6`（merge: task/m4-interaction），已 `git rebase main`（无 merge main）并在此之上继续。写作用域：`runtime.rs`、`adapter/view.rs`、新增 `tests/runtime_layout.rs`、本记录（后续补 README；未触碰 testing.rs/test_support.rs/image.rs/layout.rs/interaction.rs）。

## 本次已交付（layout 接入）
- 挂载分派：`check_mountable` 除 `Box`/`Text` 外接受可被 `layout::lower_element` 降为 Box 的布局原语节点（HStack/VStack/Grid/Spacer/Adaptive/SplitPane；用探针叶工厂试降判断，未知/未接入类别仍返回含 kind 的可读 `UiError`）。
- `ViewRoot::render` 非 Text 根统一经 `layout::lower_element(element, Some(&factory))` 降为 Box → `RenderContext::layout` → `paint_scene`；布局原语几何、裁剪、阴影与命中复用既有 Box 协议。`Adaptive` 的选中方案按 `ChildLayout` 的容器可用内联宽度在 lowering/测量/排布中决定（未选方案不测量/排布/命中；交互绑定与语义仍待 interaction 挂载后按选中方案处理）。`SplitPane` 的窗格/分隔条几何由 lowering 的 `SplitLayout` 生成并绘制（`SplitState` 锚定、拖拽/键盘/双击交互、on_resize/on_reset 与溢出诊断上报尚未接）。
- Text 叶：从元素树递归收集 `Text`（`children()` DFS），用 recording `TextShaper` 对每个文本做自然排版记录簇/空串/省略号度量 → `RecordedShaper` 快照 → `layout::typography_text_factory` 构造 `TextLeafFactory`（`TextMeasure`/`LeafMeasure`）；每帧重建（主题/缩放/字体变化自然跟随）。绘制：lowering 后按 lowering 顺序把 `Text` 叶映射回 `LaidOutBox` 的 `content_box`，作为 `TextSceneItem`（clip 取该盒有效裁剪）画在 Box 场景之上（Box 的 `LeafMeasure` 只测不画的限制在运行时层补齐）。记录宽度为 `None`（自然排版）以覆盖簇/空串/省略号请求；未命中仍由排版层报 `InvalidShape`。
- 测试：`tests/runtime_layout.rs`（真实窗口，1 个会话）：HStack 红蓝块 + 16dp gap（探针像素：红、gap 背景、蓝）+ Text 叶墨迹；根 Adaptive 宽 1600dp → Expanded（信息色、无红/蓝）；96dp HStack 内 Adaptive → Compact（危险色、容器外无绘制）；SplitPane 横向 50/50 左右红/蓝（探针按 report 的 system_scale/viewport 推算中点）。`runtime_window`/`runtime_window_text`/`runtime_core` 既有测试保持通过。

## 尚未完成（批次 1 其余项，下一增量继续）
- interaction 挂载：`PressableNode`/`FocusScopeNode`/`SemanticWrapperNode` 分派、`PressableNode::evaluate_for` 内容闭包实时求值、`activate()` → 消息、`focus_role_for` 注册 `FocusTarget`、`FocusScopeNode::to_model_scope`/`register_scope`/`open_scope`/`close_scope`、trap/roving、`InteractionState`/`StateWeights` 与 `StateLayer` tick/`ReducedMotion`/`next_deadline`、`paint_state` 状态层与焦点环层、`semantic_attrs_of` 语义骨架。
- 命中与命令：`LaidOutBox::hit_test` 到元素身份 → `PointerTargetId` 的映射（需要 lowering 时记录交互节点对应的 Box 路径/几何；当前 Box lowering 未携带元素身份）、`PointerHit` 构造、`PointerOutcome` 的 Activate/FocusRequest 写回、`KeyCommand::Activate` → Pressable 激活、hover/pressed 驱动状态层与闭包重求值（只重绘不重建同逻辑）。
- SplitPane 交互：`SplitNode::geometry`/`anchor_layout`/`apply_drag`/`apply_key`/`apply_reset` 与 `SplitState`；分隔条 `divider_hit` 命中优先、双击复位、`on_resize`/`on_reset` 入队、`SPLIT_OVERFLOW_DIAGNOSTIC` 报告、分隔条焦点/语义名称。
- Adaptive 未选方案不绑定句柄/语义/焦点（依赖 interaction 挂载与身份表）；布局节点在 Box lowering 后与元素身份的对应表；`Host`/ViewHost 运行循环共用；`layout` 节点内部 handle（SplitState）跨重建的身份保持。

## 限制
- 运行时暂不支持 `Pressable`/`FocusScope`/语义包装（在 main 已合入但本批未挂载）：`check_mountable`/`lower_element` 报可读 UiError。
- Text 叶预排版记录不含换行后可能出现的额外省略号请求以外的度量；若 `Text` 的 `max_lines`/ellipsis 在容器宽度下需要排版层未在自然排版请求过的省略号，当前快照可覆盖 `…`（自然排版在同一 `Text` 上如触发 ellipsis 会记录；无 max_lines 截断时不会出现），未命中时报 `InvalidShape` 并结束宿主。
- Text 叶的裁剪只用 `effective_clip` 矩形，不切圆角；多个 Text 叶与 Box 场景分层绘制（文本在 Box 场景之上），z 序与真实内容混合（文本在带背景覆盖的 Box 之上）在极端重叠场景可能与单树 z 序不同；本批测试无此重叠。
