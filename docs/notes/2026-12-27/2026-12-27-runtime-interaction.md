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

## 批次 2 第二批交付：运行时交互闭环（已完成，提交 5b34d72 / 28b113c / a0a0b3e）

- **layout.rs（lead 授权）**：`LowerHook::lower(element, box_path, access)` 增加 lowered Box 路径与元素身份路径（`LowerStep::{Child(usize), Content}`）；`LowerHook::layout_node(element, box_path, access, LayoutNodeKind::{Adaptive, Split})` 通知布局节点；新增 `lower_element_at(element, text_leaf, box_path, access, hook)` 供交互节点内容在同一 Box 槽位继续 lowering；`lower_element`/`lower_element_with_hook` 默认行为、诊断与既有测试不变（新增路径/通知单测）。
- **runtime.rs**：`RuntimeHook` 接管 SemanticWrapper（语义 attrs 记到身份，外层合并优先）、FocusScope（作用域登记与 roving/trap 开关、trap 挂载即 `open_scope`、卸载/变非 trap 即 `close_scope` 归还 opener）、Pressable（公共状态快照变化或页面代次变化才 `evaluate` 内容闭包，缓存旧子树于身份表，内容 lowering 递归同一 hook）；身份路径推导稳定 `FocusId`/`PointerTargetId`/`ScopeId`；`Adaptive` 布局后按 `content_box` 宽度选类并把 lowered 路径翻译成 laid 路径，未选方案目标不注册/不命中/不保留；`Pressable` 未设角色按 `FocusRole::Other`，`enabled=!disabled`、`tab_stop=focusable`、`parent`/`scope` 取最近 Pressable/FocusScope。每帧 `evaluate_live`（`tick` 状态层 + 对账 + 按需求值 + 收集文本）→ `layout_frame`（lowering → 布局 → Adaptive/Split 同步 → 焦点同步/失效目标清理与回退 → 状态层对账 → 场景）循环至多 `MAX_MOUNT_PASSES = 4` 轮。`PointerModel` 消费：`pointer_hit_at` 先查活动分隔条 `divider_hit`（裁剪到 SplitPane 有效裁剪）再按 `LaidOutBox` 命中路径向上找最近目标，disabled/loading 返回 `PointerHit::disabled`；`FocusRequest`→`focus(Pointer)`；`Activate`→`PressableNode::activate`→`MessageSender::send`；`KeyCommand::{Activate, RovingSelect, RovingConfirm}` 同一入口；分隔条本地键方向键/Home/End→`apply_key`；分隔条拖拽 `apply_drag` 仅实际变化时把 `on_resize` 记入 `pending_resize`（每帧每分隔条一条、帧首入队、最终值以 `SplitState` 为准）；同一分隔条 500ms/4dp 内再次按下→`apply_reset`+`on_reset`；`SPLIT_OVERFLOW_DIAGNOSTIC` 以 `UiError` 结束宿主并记入诊断表。状态层事件来源：父层 `SetDisabled/SetLoading/SetSelected/SetInvalid`、指针 hover/press、焦点（Pointer/Keyboard 来源）与 `KeyInput`、`WindowBlur`、卸载 `Unmount`；键盘 Space 按下挂起 `pressed` 视觉、释放激活；`ReducedMotion` 注入每个状态层；`next_deadline` 汇总状态层最早截止时间。`check_mountable` 改用探针 hook 接受交互原语与语义包装。语义记录（Pressable `InteractiveSemantics`、Scope `ScopeSemantics`、divider 名称、合并 `SemanticAttrs`、路径）导出到 `RuntimeCore::semantic_records()` 供 m4-uia 后续建树。
- **adapter/view.rs + adapter/paint.rs**：`ViewRoot::render` 对非 Text 根运行挂载循环（每轮求值 → 收集文本 → 建文本工厂 → `layout_frame`，直到无需再求值）；帧首 `flush_outgoing()` 把上一帧记下的 `on_resize` 入队并由本帧批处理消费（修正：在 render 末尾 `window.refresh()` 不会立即再出帧，导致待处理消息不送货）；基础 Box 场景之后叠画 `paint_state` 状态层背景（内容根有背景 token 时按 `ACCENT_DEFAULT`/`DANGER_DEFAULT`/中性选择 `StateSurface`；前景由内容闭包按 `InteractiveState` 自选，运行时不再叠画文本前景），文本之后、所有裁剪之外绘制窗口级焦点环（`border.2` 环宽（2dp）、`space.1` 间隔（2dp）以 `color.focus.ringoffset` 填充、再外为 `color.focus.ring`；圆角取 `Pressable::focus_radius` 否则内容 Box 圆角；`paint::physical_rect`/`border_px`/`radius_px` 物理像素吸附）；活动过渡/截止时间由 `schedule_deadline` 定时任务唤醒（以 `timer_generation` 换代失效、注入时钟未推进时不刷新、窗口关闭自动退出）。指针事件改为在 `ViewRoot` 内先 `pointer_hit_at` 再传 `hit: Some/None` 给运行时。移除旧 `collect_text_items`/`collect_text_leaves`（文本项由运行时按 lowering 顺序与 Adaptive 路径翻译生成）。
- **adapter/view_session.rs（必要最小改动，已记录）**：`ViewCapture` 的几何读回在非 Box/Text 根（交互/布局原语根）时使用 `RuntimeCore::frame_laid_clone()` 的最后一帧布局树，避免测试扩展自行 lowering 无法识别交互节点；未改 `testing.rs`/`adapter/test_support.rs`。
- **测试**：`src/runtime.rs` 新增 7 项 CPU 交互测试（共 17 项）；新增 `tests/runtime_interaction.rs`（单个 `ViewSession` 会话，`UiScale::ONE`、`ReducedMotion::Reduced`、`ManualClock`；场景间经 `Mode::Blank` 卸载目标让焦点回退为空）：Pressable 悬停/按下/释放激活→update/rebuild→像素闭环（内容闭包按状态选语义色，悬停 ACCENT_HOVER、按下 DANGER_PRESSED）、状态层叠画过渡（`STATE_HOVER`/`STATE_PRESSED` sRGB source-over 期望像素）、disabled/loading 不命中不激活且 `on_press_with` 计数为 0、Tab/Enter/Shift+Tab 与焦点环像素（环/间隔/内部像素，Tab 切换环移动）、roving FollowFocus（方向键即选中 + 选中层像素）与 OnConfirm（方向键只移动、Enter 确认）、trap 模态 Tab 循环与关闭归还（焦点环像素跟随）、SplitPane 拖拽（指针捕获跨出分隔条 100dp、每帧一条 on_resize、指针下移）、键盘 →/Home/End、双击复位 on_reset、只读无操作；Adaptive Compact 点击命中与悬停层像素。
- **验证（本 worktree，提交前实跑）**：`cargo fmt --all -- --check` 通过；`cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings` 通过；`cargo test -p gelv-ui --lib runtime::tests --features test-support --locked` 17 passed；`tests/runtime_interaction.rs` 1 passed；`runtime_layout`、`runtime_window`、`runtime_core`、`api_surface` 16 passed；`runtime_window_text` 首次在组合命令中一次 `WaitIdle` 帧计数断言偶发失败、单独重跑 1 passed（环境首帧时序，未改该测试；后续全量由 lead 批跑）。

## 未完成 / 交接（B 接线与后续）

- 滚动（`ScrollArea`/Scroll 节点 lowering、滚轮/键盘 `ScrollCommand`/滚动条/焦点滚入/`on_scroll` 节流与显隐 deadline）、文本输入（`TextInput` 节点、`KeyCommand::TextInput`、IME）、浮层/Toast（节点收集、`DismissOverlay`、层级/模态 inert 与 Toast 计时）、image/overlay 绑定：`check_mountable` 仍未接入这些节点类别；`KeyCommand::{TextInput, Scroll, DismissOverlay, Shortcut}` 已记录到 `RuntimeCore::deferred_commands` 但未消费。
- 语义树/UIA：`RuntimeCore::semantic_records()` 已导出 Pressable/Scope/divider/语义附着记录与路径，`TreeBuilder`/`ActionHandler`/AccessKit 映射尚未接；`ViewCapture.semantics` 仍为 `None`；`ViewGeometry` 对交互根使用 laid 路径（非元素身份路径），待语义/几何桥统一。
- 过渡/动效：`next_deadline`、`StateLayer::tick` 与 `schedule_deadline` 已接入；交互像素测试使用 `ReducedMotion::Reduced`，`ReducedMotion::Full` 下由截止时间驱动定时帧的真实窗口用例未补；状态层前景色由内容闭包负责，未在运行时对文本重新上色。
- 指针样式（cursor）未映射到 GPUI；分隔条双击间隔/距离为运行时常量（500ms/4dp）；Space 的按下/释放激活只在 CPU 单测覆盖（当前 `InputScript` 的 `key` 只派发 key down），窗口 Enter 激活覆盖；`on_resize` 每帧一条的语义在拖拽脚本（多次移动同帧）与 CPU 测试均覆盖。
- 已知决定：状态层叠画以内容根 `Box` 的背景 token 推断表面（`ACCENT_DEFAULT`/`DANGER_DEFAULT`→对应语义组，其余→中性）；若内容闭包同时按状态自选语义色，会得到状态层语义组角色与该表面颜色的正确合成（不在运行时二次叠画文本前景）。未选 `Adaptive` 方案的 `Pressable` 内容闭包在发现阶段可能被求值一次以收集文本，但其目标/状态层/命中/焦点/绘制均不挂载（不注册、不命中、不保留状态层）。

