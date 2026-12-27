# 浮层接线收尾记录（m4-overlays-content：内容子树 RuntimeHook、Modal 焦点、Toast 交互、嵌套浮层）

- 日期：2026-12-27；任务板 task-66（Timeline tree-d6410adbbe657be9 / m4-overlays-content）；owner iced-scout。
- 分支 / worktree：`task/m4-overlays-content`（`D:/Project/Liyunian-worktrees/m4-overlays-content`），从 main `3e05f08`（含 overlays B）切出；按新流程已 `git rebase integrate`：先到 `094b67f`（含 runtime-uia、text-input、icon、image 等 lane；内核冲突已按双方保留合并），随后 integrate 前进到 `bd0c89d`（M5 批 4 浮层与反馈组件合并）再次 rebase 无冲突。
- 写作用域：`gelv/ui/src/overlays_wiring.rs`、`runtime.rs`、`adapter/view.rs`、`adapter/overlays.rs`、`tests/overlays_wiring_content*.rs`、README §22、本记录；未改 `adapter/view_session.rs`、`layout.rs`、公开 API、其它 lane 语义与基线。

## 1. 交付

### 1.1 浮层内容子树接入 RuntimeHook（`runtime.rs` / `overlays_wiring.rs` / `adapter/overlays.rs` / `adapter/view.rs`）

- 运行时在 `layout_frame` 里新增 `layout_overlay_contents`：对所有顶层与内容内浮层内容（`overlay_content_keys`：Popup 有 content / Modal，按声明收集顺序）用与基础树**同一个 `RuntimeHook`** lowering：`target_prefix = "overlay:<key>"`，内容内交互目标/作用域身份为 `overlay:<key>/<元素身份路径>`（`Pressable` 焦点/指针 ID = `focus:/pointer:` + 该键；`FocusScope` 作用域 = `scope:` + 该键），`scope_stack` 初始为 `overlay:<key>` 焦点作用域（与 `OverlayFocusPolicy::scope_for` 同一 id，由 `overlays_wiring::overlay_scope_id` 给出）；`overlay_key = Some(key)` 让 `Pressable`/`FocusScope` 条目带 `tree` 标记。
- 内容里可嵌套的节点 = `RuntimeHook` 支持的节点：`Box`/`Text`/布局原语（含 `Adaptive`，内容树内按 `record.tree == Some(key)` 独立解析选中方案的 laid 路径）/`Pressable`/`FocusScope`/`SemanticWrapper`，以及浮层节点本身（嵌套 Popup/Tooltip 触发者内联降低并观测锚点；Modal/ToastHost 占位）。`ScrollArea`、`SplitPane` 在浮层内容内返回可读 `UiError`（「浮层内容内暂不支持 ScrollArea/SplitPane」），待各自运行时协议支持多 laid 树后再接。rebase 到 integrate `094b67f` 后，`RuntimeHook` 已含 `TextInput`/`Image`/`IconGlyph` 的 lowering 分支：它们在浮层内容内会完成布局（不再报未知类别），但内容 laid 树内的解析/绘制/输入/语义未接入——`resolve_text_inputs`/图像解析/`resolve_icons` 只针对基础 laid 树（`resolve_icons` 按 `overlay:` 前缀跳过内容内图标记录，避免误配到基础树同路径节点），内容内 `TextInput` 不可聚焦/无绘制，内容内 `Image`/`IconGlyph` 不绘制、无图像/图标语义记录。
- `evaluate_live` 与 `layout_frame` 同序：基础树求值（Popup/Tooltip 只走触发者，Modal/ToastHost 跳过）后按 `overlay_content_keys` 对每个内容树用同一前缀求值 Pressable 内容闭包与收集文本；`layout_overlay_contents` 的文本切片按同一顺序消费 `live_texts`（内容路径先序）。
- 每个浮层内容测量：约束 `max = 安全区 - 表面内边距×2`（`Theme` space.4=12dp，`OverlayWiring::safe_size` = 视口 - 16dp 边距），`inner_size = min(measured, max)`，总尺寸 `= measured + 24` 夹到安全区（供 `position_for` 的 `overlay_content_sizes`）；laid 树以内容根为 (0,0)（`box_model::layout` + 内容 `inner_size` 视口）。内容根宽高未指定时按 `Hug`（与 B 阶段一致）。
- 内容内交互目标只在「当前元素树声明 `open=true`」或「宿主条目 Opening/Open」时激活（`live`）：打开首帧（接线槽 `declared_open` 尚未更新的那一帧）也能注册目标、计算 `initial` 并在 `complete_open → OverlayHost::show` 里 `open_scope`；未打开/关闭后的内容目标不进入焦点顺序/命中/状态层。`declared` 取自本帧 `collect_overlay_declarations` 的 `open` 值（本帧重建后的新值），并回退接线槽/宿主状态。
- 运行时尚存：`target.tree = Some(OverlayKey)`、`scope.tree`、`AdaptiveRecord.tree`；`translate_path` 基础树只匹配 `tree == None`，新增 `translate_path_in/translate_path_overlay` 按树过滤；`with_pressable(tree, access, f)`/`locate_element(..., key_prefix, ...)` 支持在浮层内容元素内按前缀定位 `PressableNode`（`activate_target_key` 对内容目标生效）；`locate_element` 补上 Popup/Tooltip 的 `Content → trigger` 下降（基础触发者目标激活需要）。
- 命中：`pointer_hit_at` 先按宿主 `effective_order` 自上而下在内容 laid 树内做与基础树相同的 `hit_path`（局部坐标 = 窗口点 - (浮层 rect 原点 + 12dp)），命中内容 `hit_targets` → `PointerHit`（支持 disabled/loading 与焦点请求）；随后才是既有「模态 inert / 指针落在可接收输入浮层内不穿透」守卫与基础树命中。
- 绘制：`FrameScene` 新增 `overlay_contents: BTreeMap<OverlayKey, OverlayContentScene>` 与 `overlay_content_sizes`；`OverlayContentScene = { laid, overlays(状态层叠画), focus_ring, text_items, hit_targets, inner_size }`。状态层/焦点环在 `reconcile_layers` **之后**由 `build_overlay_scene` 按最新权重构建（避免焦点环一帧滞后）。适配层 `adapter/overlays.rs` 的 `OverlayPaintKind::Content { scene: &OverlayContentScene }` 直接绘制运行时 laid 场景：表面 elevation + 内层 div（`paint_scene` + `paint_state_overlays` + 文本项 `render_text_scene`）；内容内焦点环平移为窗口坐标后在 `paint_overlay_layer` 里紧跟内容项于窗口级叠加；旧适配层内容 lowering/测量代码删除（`OverlayLowerHook` 保留为 `allow(dead_code)` 查询/复用）。`adapter/view.rs` 的打开请求改用运行时 `overlay_content_sizes` 作为尺寸，并用 `core.overlay_focus_hint(&key)` 写回 `OverlayWiring::set_focus_hint` 后再 `complete_open`。
- 焦点提示：`RuntimeCore::overlay_focus_hint`：`opener` = 触发者子树首个焦点目标（基础 lowering Popup 分支用 `lower_overlay_trigger` 前后的 `seen_targets` 记录；嵌套浮层在其父内容 lowering 里记录），Modal 无触发者时回退当前焦点目标（刚激活打开它的控件）；`initial` = 内容 `seen_targets` 中首个活动可聚焦目标（按 `overlay:<key>/` 前缀匹配，active && focusable && 非 disabled/loading）。`complete_open` 既有策略把 trap/opener/initial 交给 `FocusModel::open_scope`：Modal trap、`focus_content(true)` Popup 移入初始焦点、关闭时 `close_scope` 归还 opener；`KeyDispatcher` 的 Esc/Tab（DismissOverlay）随焦点进入作用域而自然生效；运行时 Esc 兜底仅在焦点不在浮层作用域/没有 DismissOverlay 命令时使用。
- 焦点状态层时序：适配层在浮层打开与 Toast 焦点目标同步后调用 `RuntimeCore::reconcile_after_overlay()`；`handle_overlay_pointer_down` 非 Free 路径也立即 `reconcile_layers()`：使 `open_scope`/`close_scope` 产生的焦点状态过渡从本帧/本事件时钟开始计时（否则冻结时钟下要等下一帧才启动过渡，焦点环延迟）。
- 兼容：几何索引现在与 lowering 身份一致——Popup/Tooltip 触发者为 `/N/c`（原来 `/N/0`），Modal/ToastHost 只报占位 Box，不进入内容子树；`overlays_wiring.rs`/`overlays_wiring_reduced.rs` 的触发者几何路径断言已同步为 `/2/c`、`/3/c`。

### 1.2 Modal / Popup 焦点与打开/关闭消息归属

- Modal：打开时 `trap=true`、`opener`=打开时焦点目标（或触发者目标）、`initial`=内容首个可聚焦项；Tab/Shift+Tab 在模态 trap 内循环；Esc/关闭策略由 `KeyDispatcher` 的 `DismissOverlay{scope}` → `dismiss_scope` 走唯一关闭消息（`on_dismiss` 优先，否则 `on_open_change(false)`）；关闭后 `close_scope` 归还 opener，基础树触发者按钮获得焦点环（真实窗口测试断言）。背景 inert/遮罩点击策略保持（`pointer_hit_at` 守卫 + `OverlayHost::background_inert`）。
- Popup：`focus_content(true)` 时初始焦点移入内容（`open_scope` move_focus；`trap=false`）；Tab 在非模态浮层内由 `KeyDispatcher` 关闭浮层（`DismissOverlay`，reason Programmatic）并继续窗口下一个 Tab 停靠点；指针聚焦不画焦点环（focus-visible 语义）；内容重建通过 `eval_walk`/`RuntimeHook` 每帧重新求值 Pressable 内容，目标身份键稳定（`overlay:<key>/<path>`），焦点与持续交互保持。
- **打开消息归属（决策，已写入 README §22）：** 原语只报告**关闭请求**（`on_dismiss(reason)` 优先，否则 `on_open_change(false)`；唯一、防误触、父子连带按模型）；**打开只由页面/组件层在用户激活触发者时发 `on_open_change(true)`**（M5 组件/页面的触发器 `Pressable` 激活 → 消息 → 父层 `open=true`）。接线/运行时**不**在 `Popup`/`Modal` 原语内硬造打开消息；`Popup::open_message` 仍可供 M5 使用。真实窗口测试里触发者就是用户写的 `Pressable`（`on_press(Msg::OpenPopup(true))`），验证了该归属。

### 1.3 Toast 可交互按钮（`runtime.rs` / `overlays_wiring.rs` / `adapter/view.rs`）

- 每条可见且可交互 Toast 的按钮登记为 FocusTarget：先动作（有 `action_label`）后关闭（`dismissible`），role Button、tab_stop、名称=动作标签/「关闭通知」；注册顺序追加在窗口焦点顺序末尾（基础树/浮层内容目标之后）。`sync_toast_focus_targets` 每帧在 `sync_toast_items` 后调用，移除已消失/非交互 Toast 的旧目标；焦点在按钮上时 `OverlayWiring::set_toast_focused` 设置模型 focused（暂停计时）。
- 键盘：`activate_focus_target` 先识别 `toast-action:<id>` / `toast-close:<id>` 焦点 ID → `activate_toast_action`（动作消息先于 `Removed(ActionTriggered)`）/`dismiss_toast`（`Removed(Dismissed)`）；Enter/Space 走既有 `KeyCommand::Activate`（Space 释放）→ 同一入口。焦点在 Toast 按钮上按 Esc → 运行时兜底先 `dismiss_toast`（Dismissed）。
- 指针路径保持：`handle_overlay_pointer_down` 先 `outside_press`，`pointer_target` 命中 Toast 表面时按 `toast_hit` 分派 Action/Close，返回 `OverlayPointerDown::Overlay`（不触发基础树滚动条/PointerModel；动作/关闭在按下时激活）。Toast 按钮不绘制焦点环/状态层（记为遗留；键盘可达与消息正确已实现并由真实窗口测试断言）。模态时可见可交互 Toast 被暂缓（`sync_toast_focus_targets` 仅处理 visible；`sync_toast_items` 保持区域/条目非交互）。

### 1.4 嵌套浮层（内容内 Popup/Modal）

- 浮层键体系统一为整棵元素树路径：`overlay_content_keys` 返回所有内容声明键（含嵌套，按 `collect_overlay_declarations` 顺序），`evaluate_live`/`layout_overlay_contents` 据此逐个求值/布局；内容 lowering 时用 `nested_overlay_keys(parent_key, content_index, content)` 把内容树里的嵌套浮层声明键（`base_overlay_keys(content)` 的相对键）换算为整树键（Popup 内容子项下标 1、Modal 为 0），驱动 `RuntimeHook` 的 Popup/Tooltip 触发者锚点观测与 `trigger_focus` 记录；`overlay_trigger_focus` 记录合并所有嵌套触发者的焦点目标（供 opener）。
- 嵌套锚点：`layout_overlay_contents` 在内容 layout 后 `collect_overlay_anchors` 得到父内容**局部**矩形，存入 `OverlayContentLayout.nested_anchors` → `FrameScene::overlay_nested_anchors`（嵌套声明键 → (父浮层键, 局部矩形)）；适配层 `overlay_elements_for_frame` 在 `sync_declarations` 前按父浮层宿主矩形 + 12dp 表面内边距递归换算成窗口坐标并入锚点表（父已处于 Opening/Open/Closing；多层由外向内迭代）。
- 层序/父链：`sync_declarations` 的 `nearest_ancestor_key` 对嵌套键给出父声明（如 `root/3/0/0` → `root/3`），`complete_open` 带 `.parent(parent)`；`effective_layer`/`effective_order` 使子浮层在父之上（绘制与命中都按宿主有效顺序）；父 Modal 关闭时 `dismiss_scope` 的 `close_descendants` 先以 `Programmatic` 关闭子浮层并发消息、再发父的关闭消息；子浮层外部点击只关闭子浮层（top 策略）并把焦点归还它在父内容里的触发者；嵌套内容自身也由运行时 `RuntimeHook` 挂载（内容内按钮可点/可键盘激活、焦点作用域=overlay:<nested key>、opener=父内容里的触发者）。

### 1.5 公告与语义记录接点（供 m4-uia 语义树构建消费；rebase 后 integrate 已含 runtime-uia，但内容记录映射仍为接点）

- `RuntimeCore::semantic_records()`（既有）现在包含浮层内容里的 `Pressable`/`FocusScope`/文本/语义附着记录：键带 `overlay:<key>/` 前缀（如 `overlay:root/3/0`、`overlay:root/3/0/0/0`），关闭/未打开时不 active、不出现；`box_path`/`laid_path` 是相对该浮层内容树的路径。为避免误配基础 laid 树同路径节点，浮层内容记录的几何单独处理：目标/作用域/附着的 `rect` 为 None（目标保留相对内容树的 `laid_path`），文本键带前缀且 `box_path` 为空、`laid_path`/`rect` 为 None。rebase 后 `runtime-uia` 语义树构建的 origin 编码（元素树路径，如 `/3/1/0`）不含 `overlay:` 前缀，故内容内目标/文本的语义树焦点、状态、几何与 UIA 动作尚未端到端接通（`semantic_frame` 中内容 Adaptive 也不参与基础 `hidden_origins`）。语义构建接点：按 `overlay_visibility()` 的 `semantic_visible`/`can_receive_input` 决定浮层子树可见/可达；模态打开时 `background_inert()` 使后台节点 inert（FocusModel trap/overlay host 既有），被模态遮挡的浮层后代不再出现在 `can_receive_input`；`topmost_modal`/`chain` 可用于父子关系。
- `RuntimeCore::overlay_visibility() -> Vec<OverlayVisibility { key, parent, modal, semantic_visible, can_receive_input, state }>`（按宿主有效顺序）：给语义树/UIA 构建隐藏与 inert 状态用；`background_inert()` 在 `RuntimeCore::overlays().host()` 可读。
- 公告：适配层每帧把接线 `take_announcements()` 转入 `RuntimeCore.overlay_announcements`（`push/take/overlay_announcements` 访问器，pub(crate)）；模型只在 Toast 首次进入可见堆叠发 Announce，不重复播报；语气→polite/assertive 由 `ToastAnnouncement { id, tone, live, message }` 提供。语义树/live region 一次 `take_overlay_announcements()` 消费。
- Tooltip 作为触发者 description：`OverlayWiring::tooltip_text(key)` 可取值，但触发者→可访问描述的语义挂接（`described_by`/description）需语义树构建侧按声明键对应触发者目标，本任务未在运行时内硬接（记录为接点；`overlay_visibility` 中 Tooltip 非交互、不可接收输入）。

### 1.6 rebase 到 integrate（`094b67f`，随后 `bd0c89d`）后的合并要点

- 冲突按双方保留解决：`RuntimeHook` 字段（`image_intrinsics` 与 `overlay_key`/`target_prefix`/`trigger_focus`）、`lower` 的图像叶分支 + 内容前缀键、`layout_frame`（`reconcile_text_input_focus`/`resolve_icons`/`icon_items` 与浮层内容 lowering/场景构建按顺序共存）、`handle_key_with`（文本输入与 Toast Esc 兜底/`activate_focus_target(now)` 合并；`handle_key` 仍为测试包装）、`build_scene` 参数（`icon_items` + `overlay_contents`/`overlay_content_sizes`/`overlay_nested_anchors`）、`adapter/view.rs` 的 `on_mouse_down` `Overlay` 分支（用 `self.core.borrow()` 取命中与 `handle_pointer`），其余自动合并。
- 内容环境合并后续注意事项：`layout_frame` 中 `resolve_text_inputs`、图像解析在浮层内容 lowering **之前**，`resolve_icons` 在之后（因此按 `overlay:` 前缀跳过内容图标）；`begin_pass` 每轮清空 `input_sightings`/`images`/`icons`/`adaptives`，内容内这些记录不会跨帧累积或误配基础树；`sync_focus`/`rebuild_semantic_records` 用浮层内容 lowering 后的 `seen_targets`/`seen_scopes` 克隆并传入 `laid`/`splits`，`overlay_focus_hint`/Toast 焦点目标/`reconcile_after_overlay` 与 integrate 既有 `set_ui_scale`/`set_viewport_dp` 并存。
- 内容文本键：`eval_walk` 的 `text_keys` 随 `prefix` 加前缀（基础树保持原键），使 `live_texts`/`live_text_keys` 平行；`rebuild_semantic_records` 对 `overlay:` 前缀的文本/目标/作用域/附着不按基础树翻译几何（见 §1.5）。

## 2. 测试（真实窗口）

- `tests/overlays_wiring_content.rs`：Popup 内容内 Pressable 指针点击/Enter 激活→消息→重建内容保持/身份稳定（焦点环仍在原按钮）；非模态 Popup `focus_content(true)` 初始焦点在内容首个按钮（焦点环像素）；Tab 离开 Popup 按 Programmatic 关闭（唯一消息）且焦点继续到窗口下一个 Tab 停靠点（尾按钮焦点环）；Modal 内容首个可聚焦项初始焦点、Tab 在 trap 内循环、Shift+Tab 逆序、Enter 激活内容按钮、遮罩点击（dismiss_on_outside_press=false）不关/不产消息/焦点不变、Esc 经 KeyDispatcher DismissOverlay(Escape) 唯一关闭、焦点归还打开 Modal 的基础按钮（焦点环像素）。
- `tests/overlays_wiring_content_toast.rs`（ReducedMotion）：Tab 顺序=基础按钮→Toast 动作→Toast 关闭；焦点在 Toast 动作按钮上推进 9s 不超时（聚焦暂停）；Enter 动作→动作消息先于 Removed(ActionTriggered)（减少动态效果退场 0）；关闭按钮 Enter→Removed(Dismissed) 且无动作消息；Toast 动作按钮上 Esc→Removed(Dismissed) 无动作消息；最终无 Toast 残留。
- `tests/overlays_wiring_content_nested.rs`：Modal 内容内 Popup（声明键 `root/3/0/0`）锚点相对内容内触发者（局部 (0,0,64,24) → 窗口内偏移 +4dp）、在父之上（几何顺序/绘制/命中）、内容内按钮可点出消息、外部点击只关嵌套（OutsidePress）父保持、焦点回到内容内触发者（随后 Enter 在触发者上再次打开嵌套验证）；Esc 在模态 trap 内关闭父 Modal 并连带关闭子浮层（先子 Programmatic、后父 Escape 消息各一条，全部移除，焦点归还打开 Modal 的基础按钮焦点环）。
- 合并前（main `3e05f08` 基线上）既有真实窗口测试：`overlays_wiring`、`overlays_wiring_reduced`（几何路径断言同步为触发者 `/2/c`、`/3/c`）、`overlays_position/host/toast/elements`、`api_surface`、`runtime_core`、`runtime_layout`、`view_session`、`lib overlays`（17）、`lib runtime`（46）通过；`runtime_interaction` 为已知真实鼠标环境抖动（main 上同样偶发，不阻塞）。
- rebase 到 integrate `094b67f` 后：`cargo fmt --all -- --check`、`cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings` 通过；`cargo test -p gelv-ui --lib` 332 passed；三份收尾真实窗口测试（`overlays_wiring_content`/`_toast`/`_nested`）各 1 passed（`--test-threads=1`）。随后再次 rebase 到 `bd0c89d`（无冲突），复跑基本检查与三份收尾真实窗口测试（见回报）；其余真实窗口/全量测试按新流程由 lead 统一跑。

## 3. 已知限制与遗留（关闭本节即后续任务）

1. 浮层内容内的 `ScrollArea`/`SplitPane` 返回可读诊断暂不支持（滚动/分栏运行时当前只服务基础 laid 树）。rebase 后 `RuntimeHook` 已有 `TextInput`/`Image`/`IconGlyph` 分支：它们在内容内可布局，但内容 laid 树内的解析/绘制/输入/语义未接入（内容内 `TextInput` 不可聚焦/不绘制，`Image`/`IconGlyph` 不绘制、无语义记录；`resolve_icons` 按 `overlay:` 前缀跳过内容图标）。`Adaptive` 内文本在内容树内的 `live_texts` 对齐沿用基础树同一假设（多方案文本同基础树限制）。
2. Toast 动作/关闭按钮可键盘 Tab/Enter/Space/Esc 与指针点击，但尚未绘制焦点环/状态层（按钮视觉为 v0 文案表面）；模态下可交互 Toast 暂缓（非交互信息型仍可显示/播报），焦点目标只同步 visible 条目。
3. `Tooltip` 对触发者 `description` 语义的挂接（触发者目标→描述）待语义树构建侧按声明键/触发者身份完成；live region：公告暂存已保留且不重复播报，具体的 polite/assertive 区域与 `ToastAnnouncement` 子节点由语义树侧消费；`overlay_visibility`/`semantic_records` 为接点。rebase 后 integrate 已含 `runtime-uia`，但 `overlay:` 前缀键与元素树 origin 尚未映射，且内容记录几何为空：内容内焦点/状态/几何/UIA 动作/live region 消费未做端到端断言，仍需语义树侧按 `overlay_visibility` + 声明键扩展 origin 映射后再接。
4. 嵌套浮层：锚点按父浮层**窗口矩形 + 内边距 + 父内容局部矩形**换算，仅支持父浮层处于宿主 Opening/Open/Closing 的嵌套（父未登记时子延后打开）；嵌套 `Tooltip` 作为触发者描述的语义不在本次；嵌套在浮层内容里的 `Adaptive`/`FocusScope` 的 trap 归还等沿用同一运行时管线（未单独测 trap 嵌套）。
5. 焦点提示覆盖：Modal opener 取「触发者目标（有触发者子树时）」否则「打开瞬间当前焦点目标」；若 M5 以不聚焦方式程序化打开 Modal 且无焦点目标，opener 为 None（关闭后按 FocusModel 默认回退）。Popup 的 opener 取触发者子树首个焦点目标。
6. Toast 退场/动作的 `Removed` 在减少动态效果下立即发出（ToastHostConfig effective_exit=0），完整动态效果下退场 90ms 后发出；真实窗口测试两条路径均断言（B 阶段 reduced 测试 → toast 测试分别覆盖）。
7. `overlays_wiring.rs` 的 `OverlayLowerHook` 仅保留为 `allow(dead_code)`（内容 lowering 已由 `RuntimeHook` 接管），`top_level_overlay_content_keys` 保留查询（`allow(dead_code)`）；`adapter/view_session.rs` 的 `ViewGeometry::overlays` 仍只报宿主条目与 Toast 矩形（浮层内容内节点的几何由运行时身份表 `semantic_records`/内容场景提供，未扩展进 `ViewGeometry`）。
8. 打开消息归属已明确：原语只发关闭请求；打开由页面/组件层在触发器激活时发 `on_open_change(true)`；接线不硬造打开消息（M5 组件壳接）。
