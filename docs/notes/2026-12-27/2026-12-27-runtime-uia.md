# 运行时语义树/UIA 接线记录（runtime-uia，2026-12-27）

任务：把已合入的语义树运行时构建（`src/semantics_runtime.rs`）与 AccessKit/UIA 桥（`src/adapter/a11y.rs`）接到
运行时与 `ViewRoot`：`ViewHost` 应用在真实窗口的语义树可构建、可读回、动作可回写，并接 GPUI 的无障碍合成节点路径。
分支 `task/m4-runtime-uia`，工作树 `D:/Project/Liyunian-worktrees/m4-runtime-uia`，从 main `3757d1c` 切出（含
merge 运行时交互闭环）；交付时 main 连续前进（`68a5594` 图像运行时/M5 批 1/ViewGeometry → `3e05f08` 滚动接线与浮层 B →
`5264392` 图像布局叶/M5 批 2），任务分支每次以 `git rebase main` 线性重放（只 rebase，不 merge main），解决
`runtime.rs`/`adapter/view.rs`/`adapter/view_session.rs`/`tests/fixtures_app.rs`/`README.md` 冲突并同步了
`tests/view_geometry_layout.rs`/`tests/view_geometry_interaction.rs` 旧「semantics 为 None」断言、`Image` 根/布局叶语义、
合成 Window 根不占元素身份路径 `/` 的修正；浮层 B 合入后把语义 `Dismiss` 接到 `OverlayWiring::dismiss_scope`（与键盘 Esc 同一路径）。写作用域：`src/runtime.rs`、新增 `src/runtime_semantics.rs`、`src/adapter/view.rs`、
`src/adapter/a11y.rs`（回调签名小改）、`src/adapter/view_session.rs`、`src/testing.rs`（仅加 `ViewSession::dispatch_action`
与文档同步）、`src/lib.rs`（注册私有 `mod runtime_semantics;`）、`src/semantics_runtime.rs`（crate 内接口扩展，见下）、
`tests/uia_runtime.rs`、`gelv/ui/README.md`、本记录；并同步更新了**预期被新契约改变的既有测试**：
`tests/fixtures_app.rs`、`tests/view_session.rs`、`tests/view_session_text.rs`、`tests/view_geometry_layout.rs`、
`tests/view_geometry_interaction.rs`（旧断言 `ViewCapture.semantics` 为 `None` / 失败产物 `semantics.json == "null"` /
`semantics: unavailable`）。未改 `focus.rs`/`state.rs`/`box_model.rs`/`typography.rs`/
`semantics.rs`/`layout.rs`/`interaction.rs` 既有语义；未改其它 lane 的 scroll/overlays/image/text_input/components 独立文件；
未改根 `Cargo.toml`/`AGENTS.md`/`docs/roadmap.md`/`docs/todo.md`；无新依赖（Cargo.toml/Cargo.lock 不变）。

## 1. 交付

- **`src/runtime_semantics.rs`（新，crate 私有）**：`SemanticFrame`（`ui_scale`、`hidden_origins`、`focus_snapshot`、
  `focus_origins`、`scope_origins`、`pressable_states`、`node_rects`、`extras`、`root_rect`）、`BuiltSemantics`（`runtime`/
  `snapshot`/`node_origins`）与 `build_frame(root, &frame)`；`ROOT_ACCESSIBLE_NAME = "格律应用"`；`origin_box_path`（把
  元素身份路径还原为 lowered Box 子路径，忽略 `/c` 与 `#divider`）。
- **`src/semantics_runtime.rs`（crate 内接口扩展）**：`Walker` 记录 `origins`（元素身份路径 → `NodeId`）与反向
  `node_origins`；`SemanticsRuntime::{origins, node_for_origin, origin_of}`；`SemanticBuildInput::hidden_origins`
  （按元素身份路径前缀隐藏子树，按 `/` 与 `#` 段边界匹配，避免 `/1` 误配 `/10`）；`SplitPane` 分隔条语义节点
  （`Role::Separator`、名称取 `AccessibleName`、身份段 `#divider`、无动作；位于两窗格之间）；`Image` 根按 `alt`/装饰性
  进语义树（非装饰且 alt 非空 → `Role::Image`、名称 alt；装饰性不建节点）；合成 Window 根不写入 `origins`（`/` 属于根元素
  自身）；新增 2 项单测。
- **`src/runtime.rs`**：`SemanticRecordKind::Text { role, name }`、`SemanticRecordKind::Image { name, decorative }` 与 `SemanticRecord.rect`（最终 dp 几何；文本/目标/作用域/Image 叶/附着容器）；
  `MountState::semantic_paths`（语义附着容器的 lowered Box 路径）；`live_text_keys`（与 `live_texts` 平行的元素身份
  路径，由 `eval_walk` 收集）；`RuntimeCore` 新增 `ui_scale`/`viewport_dp`/`live_text_keys`/`semantics`/
  `semantics_dirty`；`set_ui_scale`/`set_viewport_dp`/`refresh_semantics`/`semantics_snapshot`/
  `dispatch_semantic_action` 与 `semantic_frame`；`RuntimeCommandSink` 实现 `SemanticCommandSink`；`layout_frame` 在
  场景构建后把语义缓存标 dirty；`rebuild`/`handle_key`/`handle_pointer`/失焦/离开置 dirty；`rebuild_semantic_records`
  为 Pressable/Scope/Attrs/Divider/Text/Image 叶计算几何（`semantic_visible_rect`：border box（Text 取 content box）按
  `effective_clip` 与视口裁剪，空/非正面积省略）；`clear_frame` 同时清 `live_text_keys` 并置 `semantics_dirty`；
  `semantic_frame` 为信息性 Image 根把 `/` 的 bounds 记为视口（Image 根不参与布局帧）；布局内 Image 叶由
  `FrameImageItem` 的 `border_box`/`clip` 写入 `rect` 并进入语义记录。
- **`src/adapter/view.rs`**：`ViewRoot::new` 把 `ui_scale` 写入核心；`render` 把 `viewport_dp` 写入核心，在挂载循环
  （含 Text 根）之后调 `refresh_semantics`，失败走 `fail` 结束宿主并返回 `UiError`；GPUI 根 div 设
  `gpui::accesskit::Role::Window`、`aria_label(根名称)` 与 `a11y_synthetic_children(|builder| push_synthetic_children(...))`；
  `window.is_a11y_active()` 时每帧 `register_action_listeners`，回调在 UI 线程调 `dispatch_semantic_action`，
  `Handled` 时 `window.refresh()`。
- **`src/adapter/a11y.rs`**：`register_action_listeners` 回调签名改为 `FnMut(ActionRequest, &mut Window, &mut App)`，
  便于 `window.refresh()`；映射/还原/`push_synthetic_children`/`accesskit_tree_update` 未变。
- **`src/adapter/view_session.rs`**：`capture_on_ui` 从 `RuntimeCore::semantics_snapshot()` 取快照写入 `ViewCapture.semantics`
  （缺失时兜底 `refresh_semantics`）；新增 `SessionCommand::DispatchAction`，在 UI 线程调用
  `dispatch_semantic_action`，`Handled` 时 `window.refresh()` + `settle_view` 后再回状态/结果。
- **`src/testing.rs`**：`ViewCapture.semantics` 文档更新为运行时每帧构建的确定性快照；新增公开测试入口
  `ViewSession::dispatch_action(&ActionRequest) -> Result<ActionOutcome, UiError>`（与真实窗口动作同一入口）；
  `ViewCapture`/`capture` 文档同步。
- **测试**：`tests/uia_runtime.rs`（真实窗口 `ViewSession`，单个测试二进制一次应用运行）：初始快照含 Window 根
  （名称、bounds）、Heading/Text、Button/CheckBox（动作/状态/checked）、禁用按钮、分隔条 Separator（名称、≥8dp
  命中区 bounds）；两次捕获快照与 JSON 确定性一致；`dispatch_action` Invoke 回写状态并经重建更新文本节点、Focus
  后键盘 Enter 激活同一目标、Toggle 切换 checkbox；禁用/缺失/未声明动作 Rejected 无副作用；模态对话框打开→
  `states.modal`/`snapshot.modal`/焦点进入/后台 `accessible=false`/后台 Invoke Rejected/独立 trap 的 Dismiss Rejected→关闭
  按钮 Invoke 恢复后台可达与焦点归还打开者；Box 根 Window-only 与 Text 根 Window+Heading 最小语义树；恢复交互
  视图。`src/runtime.rs` 5 项 CPU 测试：语义树快照/动作/焦点/拒绝、模态 inert 与 Dismiss（独立 trap 拒绝）、Adaptive 未选方案
  隐藏与切换、分隔条与语义错误（重复 id）返回可读 `UiError`、Image 根 alt/装饰性与 Text 根 Window bounds。`src/semantics_runtime.rs` +2 项（origins/hidden_origins
  前缀边界、SplitPane Separator）。

## 2. 关键决定

- **两遍构建**：`SemanticBuildInput` 的 `focus`/`pressable_states`/`extras`/`bounds` 以全局 `NodeId` 为键，而 `NodeId` 在
  `build_semantics` 遍历元素树时分配。`build_frame` 第一遍仅结构 + `hidden_origins` 取得 `origins` 映射，第二遍带
  焦点/状态/几何/`extras` 正式构建；两遍隐藏输入一致，节点集合与 id 分配一致，结构诊断两遍都会报告。
- **元素身份路径**：与运行时 `access_key` 同一编码（根 `/`、子项 `/0`、Pressable/FocusScope 内容槽 `/c`、分隔条
  `/#divider`），因此语义节点 ↔ 挂载目标键直接对应：`Activate` 的节点 origin 即挂载目标键；`Focus` 经挂载目标表
  取 `FocusId`。
- **焦点映射**：`FocusModel::snapshot()` → `resolve_focus_state`；`focus_origins` 只含活动 Pressable 目标（无角色
  Pressable 无语义节点自然跳过），`scope_origins` 含活动 `FocusScope`。分隔条 FocusId 不映射：`Separator` 在闭集动作表
  里没有 `Focus` 动作，映射它会让 `TreeBuilder::focus` 报错；模态下来自分隔条的焦点在快照里为 `None`（记录为限制）。
  模态可达性由 `TreeBuilder` 的 modal/inert 规则保证，后台节点 `accessible=false` 且语义动作 `Rejected`。
- **bounds**：Pressable 取 lowered 内容根 border box；FocusScope/Attrs 取最终布局节点 border box；Text 取 content box；
  分隔条取 `SplitRuntime.divider_hit`（已含祖先裁剪）；根 Window 取视口。全部先按节点 `effective_clip` 再按视口裁剪，
  空/非正面积不写 bounds；`PixelBounds::from_dp` 使用与绘制一致的有效 `UiScale`。
- **Adaptive 隐藏**：`AdaptiveRecord` 记录元素身份路径 `origin`；未选方案按 `origin/{position}` 写入 `hidden_origins`，
  整棵子树不进入语义树（也不参与重复 id 等诊断）。
- **根名称**：未新增 `ViewHost::with_accessible_name` 公开 API（公开面冻结）；核心默认根 Window 名称「格律应用」，
  由 `ROOT_ACCESSIBLE_NAME` 定义并记录在 README §17/§20。
- **动作 sink**：`Activate` → `activate_target_key`（`PressableNode::activate` → 消息入队，与指针/键盘共用）；`Focus` →
  `FocusModel::focus(FocusCause::AssistiveTech)` + `reconcile_layers`；`Dismiss` → 沿语义节点元素身份路径向上匹配浮层
  声明键（`root…`）→ `OverlayWiring::dismiss_scope(scope, DismissReason::Escape, &mut focus, now)`（与键盘 Esc 同一路径，
  消息入队；独立 `FocusScope` trap 或不经浮层宿主时返回 `Rejected` 无副作用）；`SetValueText`/`SetValueNumber`/
  `Increment`/`Decrement` 返回 `Rejected`（文本输入/滑块尚未接入运行时）。语义层先做可达/禁用/动作/只读/值校验；sink 失败返回 `Rejected`，不产生消息/状态变化。
- **GPUI 挂接**：使用 GPUI 自带 `Div` 的 `StatefulInteractiveElement::{role, aria_label, a11y_synthetic_children}`
  （不新增自定义 `Element`），根 div 即 Window 语义节点；`a11y_synthetic_children` 的闭包每次渲染重新提供（被
  `a11y_synthetic_children` 内部 `take`）。GPUI 0.3.0 在 `draw_roots` 开头 `a11y.begin_frame` 清空 `action_listeners`，
  且只在 `is_a11y_active()` 时调用；未激活时不清理，因此只在 `window.is_a11y_active()` 时每帧注册，避免未激活期间
  累积重复监听。
- **错误处理**：语义构建失败在 `ViewRoot::render` 的 `refresh_semantics` 作为 `UiError` 走 `fail`（写回 outcome、
  `cx.quit()`），`ViewHost::run`/`ViewSession::new` 返回 `Err`；不记录日志吞掉。初始视图语义校验发生在首帧布局之后
  （需要最终布局与 Adaptive 选中方案），因此不是开窗前校验（`validate`/`check_mountable` 仍在开窗前）。
- **缓存**：`layout_frame`/`rebuild`/输入/失焦置 `semantics_dirty`；`refresh_semantics` 仅在 dirty 或尚无缓存时重建，
  一帧最多一次（`ViewRoot` 在挂载循环后调用）；无变化帧不重复构建。

## 3. 验证（交付前实跑）

- `cargo fmt --all -- --check`（通过，提交前 `cargo fmt --all`）；`cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings` → 0（第三次 rebase 后重跑）。
- `cargo test -p gelv-ui --lib runtime::tests --features test-support --locked` → 46 passed（含 `semantics_runtime` 16、
  `runtime::tests` 24、`text_input_runtime` 6；第三次 rebase 后重跑）；`cargo test -p gelv-ui --lib a11y` → 5 passed。
- `cargo test -p gelv-ui --test uia_runtime --features test-support --locked` → 1 passed（第三次 rebase 后重跑）。
- 第二次 rebase（含滚动/浮层接线）后实跑通过：`overlays_wiring`（1）、`overlays_wiring_reduced`（1）、`scroll_wiring`（1）、
  `scroll_wiring_interaction`（1）、`scroll_wiring_nested`（1）、`scroll_wiring_pointer`（1）、`runtime_interaction`（1）、
  `runtime_layout`（1）、`runtime_window`（1）、`runtime_image`（1）、`runtime_core`（4）、`api_surface`（19）、`view_session`（1）、
  `view_session_text`（1）、`fixtures_app`（1）、`fixtures_app_layout`（1）、`view_geometry_layout`（1）、`view_geometry_interaction`（1）。
  第三次 rebase（含图像布局叶/组件批 2）后实跑通过：`runtime_image_layout`（1）、`fixtures_app`（1）、`view_session_text`（1），
  以及上述 CPU 46 与 `uia_runtime`。
- 已知偶发：`runtime_interaction` 曾在 rebase 前组合命令中 `Tab 在模态内移到第二个按钮` 像素断言偶发失败一次、单独重跑通过；
  `runtime_window` 曾在 rebase 前组合命令中 `推进 ManualClock 不强制帧` 帧计数断言偶发失败一次、单独重跑通过；
  `view_geometry_interaction` 曾在第二次 rebase 后组合命令首轮焦点环像素断言偶发失败一次、单独重跑通过；均与既有环境首帧
  时序记录类似，未改这些测试。未全量复跑 workspace（按 lead 节奏由 lead 批量跑）。
## 4. 未完成 / 限制 / 交接

- **真实窗口 UIA 读回与 Narrator 人工门禁仍未完成**：GPUI 0.3.0 只在 `window.is_a11y_active()`（读屏/UIA 客户端
  连接）时构建并发送 AccessKit 树，无公开强制激活/注入接口；本机无自动化 UIA 客户端依赖。`register_action_listeners`
  需要真实窗口且仅在 a11y 激活时注册，`adapter::a11y` 的 5 项 CPU 单测覆盖映射/动作还原/节点 id，但监听回调与合成节点
  在真实 UIA 客户端下的行为未自动验证。人工步骤见 README §20。
- **GPUI 焦点与语义焦点**：GPUI 0.3.0 的 `TreeUpdate.focus` 只跟随 GPUI 自身焦点节点（根 div Window）；合成节点不能
  成为 GPUI 焦点，因此 UIA 客户端的焦点报告与格律 `Snapshot.focus` 可能不一致（快照/语义状态正确，平台焦点跟随
  根窗口）。`aria_active_descendant` 不能指向合成节点；如需真实 UIA 焦点，需要后续改用 GPUI 真实元素节点或上游暴露
  注入点。
- **Dismiss / SetValueText / SetValueNumber / Increment / Decrement**：`Dismiss` 已接浮层宿主（语义 Dialog/Menu/ListBox
  节点的元素身份路径向上匹配浮层声明键 `root…` → `OverlayWiring::dismiss_scope(…, DismissReason::Escape, …)`，与键盘 Esc
  同一路径；独立 `FocusScope` trap 或无浮层声明时返回 `Rejected` 无副作用）；`SetValueText`/`SetValueNumber`/`Increment`/
  `Decrement` 因文本输入/滑块节点尚未接入本运行时，sink 返回 `Rejected`（无副作用）。
- **Image**：独立 Image 根已接语义（非装饰且 alt 非空 → `Role::Image`、名称 alt、bounds 取视口；装饰性不建节点）；Image 作为
  普通布局叶/嵌套图像仍待 lowering 接线，`Image` 的 UIA 暴露仍随 Narrator 人工门禁。
- **浮层语义/hidden**：已合入的浮层 B（`Popup`/`Modal`/`Tooltip`/`ToastHost`）内容目前仍按元素树被语义遍历（`children()`），
  但浮层内容节点不参与基础布局挂载，其语义 bounds/focus 映射未接；按浮层宿主 `semantic_visible` 隐藏已关闭/退场浮层
  的 `hidden_origins` 过滤也未接（后续项）；`Dismiss` 已接浮层宿主作用域关闭。
- **extras / hidden 预留**：`SemanticFrame.extras`（value/help/collection/range/level）与 `hidden`（浮层）管线已定义并
  按元素身份转换，但当前没有对应节点产生；文本输入 value/readOnly/selection、Collection/虚拟列表、
  Slider range 待相应 lane 接线后在 `semantic_frame` 填 `extras`/`hidden`。
- **分隔条语义**：`SplitPane` 分隔条为 `Role::Separator`（名称、bounds、无动作）；焦点在分隔条上时 `Snapshot.focus` 为
  `None`（`Separator` 不允许 `Focus` 动作，闭集动作表未改）；分隔条键盘/指针调整与焦点环仍按运行时交互闭环工作。
- **视觉/像素无变化**：本次不改变绘制、命中、状态层或焦点环；只新增语义构建/读回/a11y 桥与测试。
- **跨 lane 小改**：`semantics_runtime.rs`（origins/hidden_origins/SplitPane 分隔条/2 单测）、`a11y.rs`（监听回调签名）、
  `lib.rs`（私有模块注册）、`testing.rs`（`ViewSession::dispatch_action`）、既有测试期望更新（fixtures_app /
  view_session / view_session_text）；请 lead 审查时一并确认。

## 5. 人工验收步骤（Narrator / UIA，未完成）

1) 在有桌面的 Windows 上通过一个使用 `ViewHost` 的页面（或使用 `ViewSession` 的夹具）运行应用；
2) 启动讲述人（Win+Ctrl+Enter）或 UIA 客户端，焦点进入窗口后读取树；
3) 核对：根 Window 名称「格律应用」；静态 Text/Heading 节点名称；Button/CheckBox/Tab/ListItem 等角色、名称、状态、
   动作；Dialog 模态（背景不可达、顶层窗口语义）；关系（labelled_by/described_by/error_message/controls）；
   分隔条 Separator 名称与 bounds；`capture().semantics` 中的 bounds 与物理像素一致；UIA Invoke/Toggle/Focus 动作触发后
   应用状态/快照与键盘/指针一致；Dismiss/SetValue/Increment/Decrement 在接线合入前不产生副作用；
4) 关闭讲述人后确认无残留焦点/状态。
