# 运行时集成批次 2 记录（interaction 挂载接点：layout lowering hook）（2026-12-27）

任务：m4-runtime-interaction 批次 2（task-52，Timeline tree=tree-d6410adbbe657be9），分支 task/m4-runtime-interaction，worktree D:/Project/Liyunian-worktrees/m4-runtime-interaction，从 main 163cfa2 切出（含 runtime 布局接入与 interaction 40b80c6）。

## 本次交付（lead 授权的跨 lane 小改）

- gelv/ui/src/layout.rs：新增 crate 私有 LowerHook<M> trait 与 lower_element_with_hook(element, text_leaf, hook)；lower_inner 在 Box/Text/布局原语分支之后、未知类别报错之前调用 hook.lower(element)，返回 Some(Box) 即采用；lower_element 改为使用 NoLowerHook（恒 Ok(None)）的薄包装。布局原语（HStack/VStack/Grid/Spacer/Adaptive 三方案/SplitPane 两窗格）的子元素递归 lowering 均透传同一个 hook，因此交互节点可嵌套在任意布局容器里。公开 API、布局语义、既有诊断与既有 layout 测试不变。
- 新增 layout 单元测试 2 条：lower_hook_replaces_unknown_node_while_default_reports_it（无 hook 时 unknown-leaf 报「布局 lowering 尚不支持元素节点类别：unknown-leaf」；hook 替换为 8×8dp 叶盒）；lower_hook_recurses_through_stack_adaptive_and_split_pane（HStack 内 1 个未知节点 + Adaptive 三方案 3 个 → hook 被调 4 次；SplitPane 两窗格 2 个 → 调 2 次）。

## 运行时使用方式（下一步实现，接口已就绪）

运行时在 adapter/view.rs 用 lower_element_with_hook(element, Some(factory), &mut RuntimeHook { text_leaf, ... }) 降低元素树，RuntimeHook 实现 LowerHook<M>：
- SemanticWrapperNode → 记录 attrs（semantic_attrs_of 合并）到内部元素身份后 lower_element_with_hook(inner, text_leaf, self)；
- FocusScopeNode → 登记 scope（to_model_scope/register_scope）后 lower_element_with_hook(content, text_leaf, self)；
- PressableNode → 由当前 InteractionState evaluate_for 得内容元素后 lower_element_with_hook(内容, text_leaf, self)，并为本节点保留身份/PointerTargetId/FocusId；
- 返回 Ok(None) 的其他未知类别继续得到原有「布局 lowering 尚不支持元素节点类别」错误。
运行时同时维护「元素身份路径（父身份 + 声明顺序；Adaptive 仅选中方案参与、SplitPane 窗格/分隔条稳定）↔ lowered Box 子项索引路径（Vec<usize>）」side table，用于把 LaidOutBox::hit_test 结果映射回元素身份 → PointerTargetId/FocusId（Box 树子项顺序与元素 lowering 顺序一致，Adaptive 三方案、SplitPane 两窗格都是全部 lowering 为子 Box，选中由 ChildLayout 决定）。

## lead 授权的跨 lane 可见性小改（interaction.rs）

- interaction.rs：`PressableNode` 的 `attrs`/`role`/`focus_role`/`is_focusable`/`is_disabled`/`is_loading`/`focus_radius`/`name`/`description`/`target_state`/`evaluate`/`evaluate_for`/`activate`/`semantics` 与 `FocusScopeNode` 的 `attrs`/`roving`/`is_trap`/`content`/`role`/`name`/`description`/`to_model_scope`/`semantics` 改为 `pub(crate) fn`（只加可见性，不改行为）；`SemanticWrapperNode` 改为 `pub(crate) struct` 并新增 `pub(crate) fn attrs(&self) -> &SemanticAttrs`、`pub(crate) fn inner(&self) -> &Element<M>`（字段保持私有）。公开 API、语义与 interaction 既有测试不变。此改动由 lead 明确授权（任务分支内直接改）。

## 尚未完成（本批次剩余项）

- 运行时 LowerHook 实现与交互挂载（Pressable/FocusScope/SemanticWrapper 的 evaluate/register/attrs）、身份 side table、命中映射（PointerHit/PointerTargetId）、PointerOutcome/KeyCommand 消费（Activate→消息、FocusRequest、roving/trap、DismissOverlay 预留）、每目标 StateLayer/ReducedMotion/next_deadline、paint_state 状态层与焦点环层、SplitPane 交互（geometry/anchor_layout/apply_drag/apply_key/apply_reset/on_resize/on_reset/SPLIT_OVERFLOW_DIAGNOSTIC/分隔条焦点语义）、语义骨架记录、tests/runtime_interaction.rs。
- 当前分支仅含 layout hook 小改 + 测试 + 本记录；task-52 未完成（保持 in_progress），后续增量继续在运行时侧接入。

## 限制

- hook 只提供「未知节点 → Box」的接管点，不提供布局配置读取；运行时 lowering 时仍需按 Box 子项顺序与元素 lowering 顺序对齐来维护身份映射（Adaptive 全部方案都会 lower 成子 Box，但只有选中方案参与测量/排布/命中）。
