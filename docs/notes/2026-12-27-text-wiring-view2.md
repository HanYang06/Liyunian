# 文本输入运行时与适配层挂接（m4-text-wiring-view2）过程记录（2026-12-27）

任务：M4 文本输入接线 (b)（task-57 续 / 新分支 `task/m4-text-wiring-view2`，Timeline tree=tree-d6410adbbe657be9）。分支从 main `3757d1c`（runtime interaction 闭环）切出，worktree `D:/Project/Liyunian-worktrees/m4-text-wiring-view2`。

## 1. 起点与范围

已合入 main 的前序交付：`text_input.rs`（`TextInputModel`/`TextInputState`/`TextInput<M>`/`TextInputNode<M>`）、`text_input_wiring.rs`（键/IME/指针/几何/语义纯逻辑）、`text_input_runtime.rs`（CPU 胶水：挂载/owner/双绑定诊断、事件→apply、消息规则、`TextInputLayoutHost`）、`adapter/text_input.rs`（像素几何/颜色/`TextInputOverlay`/IME 归一化/剪贴板 helper）、`semantics_runtime.rs` + `adapter/a11y.rs`（语义树，尚未接 runtime）。main `3757d1c` 已合入 runtime interaction 闭环：`LayoutHook` lowering、`FrameScene`、`evaluate_live`/`layout_frame`、`pointer_hit_at`、焦点/状态层/焦点环、SplitPane 交互与语义记录。

本次交付：在新 ViewRoot/render 管线上挂接 `TextInputNode`：运行时挂载（身份/绑定诊断/焦点/命中/键/IME/指针/消息/语义记录/SetValue 入口）+ 适配层绘制（文本/占位/光标/选区/组字下划线）+ GPUI `EntityInputHandler`（IME/字符/剪贴板）+ 真实窗口与 CPU 测试 + README/记录。

## 2. 关键决定

### 2.1 运行时挂载（`runtime.rs`）

- `RuntimeHook::lower` 识别 `TextInputNode<M>`：收集 `InputSighting<M>`（key/box_path/parent_focus/scope/sighting；文本输入叶不进通用 `content_paths`/`text_items`），降为 `GelvBox`（width `Fill(ONE)`、height `Hug`、content `TextInputLeaf`）。`TextInputLeaf` 用 `TextLeafFactory`＋`TextMeasure` 测量当前显示文本（空文本且未组字 → 占位文字；占位也为空 → 单个空格取行高），单行 `NoWrap`、多行 `Word`。
- `layout_frame` 拆为 `layout_frame_with(viewport, text_leaf, now, env)`（旧 `layout_frame` 保留为无环境包装）：Adaptive 选择后 `resolve_text_inputs` 把 sighting 按 laid 路径过滤为活动节点，`TextInputRuntime::sync(sightings)`（`text_input_runtime.rs` 新增：按缓冲区身份分配稳定 owner、同一句柄双绑定/外部占用报可读 `UiError` 并回滚、集合内重复先报错、卸载解绑；**保留同一 owner 的 `focused` 标记与控制器**，重建不重复发 on_focus，拖动锚点/目标列跨重建保留；`mount(&Element)` 保留为扫描树包装用于单测）。活动节点记 `ActiveTextInput { key, laid_path, owner, focus_id, pointer_id, disabled, parent_focus, scope, origin, content_width, clip }`。
- **焦点 id 按 owner**（`input-focus:{owner}`），不是按 lowering 路径：同一句柄跨重建/跨 Adaptive 方案保持同一焦点目标；新模式/新句柄不会继承旧焦点（旧目标移除，FocusModel 回退为空），点击后重新 on_focus。`PointerTargetId` 仍按 lowering 路径（命中位置身份）。
- `sync_focus`：文本输入在 Pressable 之后注册为 `FocusTarget`（`FocusRole::TextInput`、`enabled/focusable/tab_stop = !disabled`、parent/scope 取 lowering 栈）；失效 id 移除；`text_input_focus_ids` 记录已注册集合。Tab 顺序 = Pressable 先、文本输入按 lowering 顺序（未按阅读顺序交错；记录为限制）。
- 焦点消息：`reconcile_text_input_focus(now, env)` 在 `handle_key_with`/`handle_pointer_with` 末尾、`layout_frame_with` 的 `sync_focus` 之后调用：`focused_now && !was` → `focus_in`（禁用拒绝、重复不重复发）；`!focused_now && was` → `run_text_input(focus_out)`（按模型 `ImeEvent::Blur` 提交 preedit：文本改变时先 on_change 再 on_blur）。禁用/卸载导致焦点目标被移除时旧槽位已卸载，不发 on_blur（限制）。
- 键：`handle_key_with` 在 `KeyDispatcher::dispatch` 用 `ImeDisposition::Composing`（聚焦文本输入正在组字）或 `Inactive`；`KeyCommand::TextInput(event)` 取当前聚焦输入 owner → `TextInputRuntime::handle_key` → `apply_key`；消息入队 + `redraw`/`consumed` 决定请求帧；`TextInput` 不再进 `deferred_commands`。旧 `handle_key` 包装保留（无环境 `NullTextInputHost`）。
- 指针：`pointer_hit_at`：活动文本输入 laid 路径进 `hit_targets`；命中时禁用返回 `PointerHit::disabled`、否则 `PointerHit { accepts_pointer:true, focusable:true, style: PointerStyle::TextInput, draggable:false, activation:false }`。`handle_pointer_with`：`Press`→聚焦（FocusRequest 映射到文本输入 focus id）+ `pointer_down(内容坐标, shift)`（Shift 由适配层 `set_pointer_shift` 传入；记录 `text_input_drag`）；**按下后每次 `Move`** 调 `pointer_move` 扩展选区（不依赖 PointerModel 的拖拽阈值；拖出控件仍按内容坐标夹取）；`Release`/`CancelInteraction`/`CaptureReleased` → `pointer_up` 清拖动；`FocusRequest` 同时支持 Pressable 与文本输入目标。窗口失焦清拖动。
- 消息：`dispatch_text_input_outcome` 把 `TextInputOutcome::messages` 逐条 `MessageSender::send`（顺序：on_change → on_submit；focus_out 为 on_change → on_blur）；`changed` = consumed || redraw || needs_relayout || scrolled || 有消息。
- IME：`RuntimeCore::handle_ime(event, now, env)` 取聚焦 owner → `TextInputRuntime::handle_ime` → `apply_ime`（preedit 不写已提交文本、不触发 on_change；提交一次 on_change；取消不改文本）。
- 语义：`SemanticRecordKind::TextInput(TextInputSemantics)`（role/value/选区/read_only/disabled/invalid/accepts_set_value）+ 合并语义属性（外层 SemanticWrapper 优先）与 paths；`set_text_input_value(key, value, now, env)` 以 lowering key 定位并调用 `apply_set_value`（只读/禁用拒绝；相同值不发消息）。语义树/UIA 的 `SemanticCommandSink` 派发尚未接（入口已备，`#[allow(dead_code)]`）。
- 塑形覆盖：`text_input_shape_specs()` 返回当前元素树扫描（含新挂载/新句柄）+ 活动 places 的「显示文本/占位文字」两套 `Text`（宽度：places 带内容宽度），使当帧 `TextLeafFactory`/`RecordedShaper` 覆盖输入与占位簇（曾出现切换模式后新句柄占位文字未被录制 → 多行占位测量 0 高的缺陷，已修复并把两套文本都纳入录制）。

### 2.2 适配层（`adapter/view.rs`、`adapter/paint.rs`、`adapter/text_input.rs`）

- 渲染顺序：Box 场景 → 状态层叠画 → 文本输入选区背景（`paint::paint_bands` 裁剪容器 + 色带）→ 文本（通用 `scene.text_items` + 每个 `TextInputPlacement` 一项：非空显示文本用节点 tone；空且未组字且 `committed_empty` 时用占位文字 `TextTone::Disabled`；再空用 " "）→ 文本输入光标/组字下划线（`paint_bands`）→ 焦点环（既有）→ 根 canvas 输入处理器。
- 文本输入几何：用 `render_text_scene` 的报告（同一 `TextLayout` + `ShapeTrace`）→ `RecordedShaper::from_trace` → `TextInputGeometry::new(layout, shaper)`；`geometry.caret(display.caret)`、`geometry.selection_rects(display.selection)`、组字区间 `Selection::new(comp.start, comp.end)`；转 `CaretVisual`/`LineBandVisual` 后调 `text_input_overlay(theme, caret, selection, composition, origin, ui_scale)`（`CaretVisual.visible = focused && !disabled`；无闪烁定时）。选区色带颜色 `colors.selection_background`，光标 `colors.caret`，组字下划线 `colors.composition_underline`；文本输入内容裁剪 = 内容区 ∩ `effective_clip`（适配层 `PaintRect` 物理像素，绘制走 `RenderContext::physical_to_logical`）。候选框 `overlay.candidate` 已算出但未注入平台（GPUI/OS 自行定位候选窗；`Window::ime_candidate_bounds` 是 getter）。
- 事件：`on_key_down` 对可打印字符键（无 Ctrl/平台键/Alt 的字符与 Space）在 `focused_text_input()` 可编辑时直接 return，让 GPUI 文本输入路径插入（Windows WM_CHAR / `dispatch_keystroke` 的 key_char 回退 → `EntityInputHandler::replace_text_in_range`）；其它映射键经 `handle_key_with` 后 `cx.stop_propagation()`（阻止 dispatch_keystroke 回退把 Enter 的 `\n`/Tab 的 `\t` 再送输入处理器）。`on_key_up` 走 `handle_key_with`（Release）。鼠标 Down/Up/Move 经 `handle_pointer_with`；Down 前 `set_pointer_shift(event.modifiers.shift)`。
- `ViewRoot` 实现 `EntityInputHandler`（`'static`）：`text_for_range`（显示文本 UTF-16 范围）；`selected_text_range`（只读/禁用返回 None；UTF16Selection 带 reversed）；`marked_text_range`（组字区间）；`unmark_text`→`ImeEvent::Cancel`；`replace_text_in_range`：纯控制字符忽略，**未组字的单字符**走 `handle_key_with(Key::Character(ch)|Key::Space)`（`apply_key InsertText`，保留连续键入合并撤销组），其余经 `adapter::text_input::ime_replace_event` → `ImeEvent::Commit`；`replace_and_mark_text_in_range`：经 `ime_mark_event(new_text, new_selected_range)`→`ImeEvent::Update`（空且未组字按 Cancel）；`bounds_for_range`/`character_index_for_point` 用 `focused_input_geometry`（新录制 `RecordedShaper` + `TextInputGeometry::layout_with`，空显示用 " " 取行高）；`accepts_text_input` = 聚焦文本输入存在且非禁用非只读。
- 注册：render 末尾加铺满的 `canvas`，paint 回调 `window.handle_input(&focus_handle, ElementInputHandler::new(bounds, view_entity), cx)`（仅根视图聚焦时平台采用；每帧重注册）。文本输入事件处理环境 `with_text_input(window, cx, run)`：`ensure_catalog`＋录制所有 `text_input_shape_specs` 的 `RecordedShaper`＋`GpuiClipboard::new(&*cx)`（`text_input_wiring::Clipboard` 实现：`App::read_from_clipboard`/`write_to_clipboard`）＋ `TextInputEnv { shaper, catalog, clipboard, scroll: None, page_lines: 3 }`；字体目录不可用时以 `None` 环境执行（空宿主，仅文本编辑无几何/剪贴板）。
- `adapter/text_input.rs` 新增 `GpuiClipboard`、`ime_mark_event`、`ime_replace_event`（Windows 口径：`replace_and_mark_text_in_range` 是 preedit 更新、`replace_text_in_range` 是提交；与早先 `normalize_ime_replacement(None,..)→Preedit` 的通用假设不同，保留旧 helper 及其测试，新增口径 helper 并注释）；`adapter/paint.rs` 新增 `PaintBand`/`OverlayBandGroup`/`paint_bands`。
- `runtime.rs` 的 `text_with_role` 改 `pub(crate)` 供适配层构造 `Text`；`FocusedTextInput`/`TextInputPlacement` 为 crate 私有场景/IME 快照。`adapter/view.rs` 的 `record_shaper` 用 `TextShaper::from_window_recording`＋`RecordedShaper::from_trace`（与布局/绘制同一 GPUI Shaper 度量）。

### 2.3 GPUI 0.3.0 事实（核对 registry 源码）

- Windows 平台：非控制字符键入由 `WM_CHAR` → `parse_char_message` → `InputHandler::replace_text_in_range(None, char)` 进入（`gpui_platform_windows-0.3.0/src/events.rs`）；`WM_IME_COMPOSITION` 的 `GCS_COMPSTR` 走 `replace_and_mark_text_in_range(None, comp, caret_utf16)`，`GCS_RESULTSTR` 走 `replace_text_in_range(None, result)`；`WmKeydown` 的 `keystroke.key_char` 由 `ToUnicode` 得到（控制字符被过滤）。
- `dispatch_keystroke`（测试 `InputScript::Key` 用）：`dispatch_event(KeyDown)` 若 propagate 且 `key_char` 有值则对已注册输入处理器 `dispatch_input`（→ `replace_text_in_range(None, text)`）。因此测试可直接覆盖字符输入路径；同时要求文本输入实体实现 `EntityInputHandler` 并在 paint 阶段 `window.handle_input`。
- `ElementInputHandler<V>` 通过 `Entity` 更新调用 `EntityInputHandler` 各方法；`Window::handle_input` 只在 `focus_handle.is_focused` 时登记，下一帧生效；`Window::notify_text_input_changed(&focus_handle)` 通知平台内容变化（本次在 IME/字符/替换后调用）。
- `ImGui`/`InputHandler` 的平台查询 `prefers_ime_for_printable_keys` 只在 macOS 平台路径使用；Windows 走 WM_CHAR，因此本次决定在 `on_key_down` 抑制可打印字符键进入编辑命令（见 2.1/2.2）。

## 3. 测试与证据

- `gelv/ui/src/runtime.rs` 新增 CPU 测试（`--lib text_input_cpu` 4 项）：
  - `text_input_cpu_mount_layout_ime_commit_cancel_and_scene`：TextInput lowering/布局（`FrameScene.text_inputs`/`text_items` 不含输入叶/语义记录 value/role/SetValue 可用）、点击聚焦（on_focus）、IME Start/Update（preedit 不写已提交文本、显示快照含组字）、Commit（一次 on_change、value/选区更新为已提交文本末尾）、Cancel（丢弃 preedit 不发消息）。
  - `text_input_cpu_tab_blur_commits_preedit_and_set_value_rules`：两输入 VStack；Shift 扩展/组字中 Tab 失焦提交 preedit（先 on_change 再 on_blur）并聚焦第二个输入（on_focus）、语义 values 双输入；`set_text_input_value` 写第一个输入（/0）一次 on_change、相同值/未知 key 不写不改、只读拒绝 SetValue 与键入并报 read_only/accepts_set_value=false。
  - `text_input_cpu_disabled_semantics_and_duplicate_binding_diagnostic`：禁用命中不可交互、不聚焦/不编辑、语义 disabled；`check_mountable` 对树内共享 `TextInputState` 两节点报「TextInputState 同时被 … 绑定；一个缓冲区只能有一个可编辑控件」；运行中 rebuild 出现双绑定返回 Err 且旧树保留。
  - `text_input_cpu_new_handle_after_mode_switch_refocuses_on_click`：换新句柄 + rebuild 后旧焦点目标移除（focused None）、新输入不继承焦点、点击重新聚焦并键入/多行 Enter 换行（验证焦点 id 按 owner 与重建重建切换语义）。
- `gelv/ui/tests/text_wiring_window.rs`（真实窗口，`ViewSession`，UiScale::ONE、ReducedMotion::Reduced、ManualClock；约 26s）：单输入场景：初始占位文字墨迹、未聚焦无光标（占位为禁用色）、点击聚焦 on_focus 与光标像素（内容区起点 `color.text.primary`）、键入 a/b（经 EntityInputHandler 单字符走 apply_key）文本与两次 on_change、退格、单行 Enter on_submit 不改文本、Shift+左选区背景像素（sRGB blend 期望）与键入替换（ax）、多行 Enter 换行且第二行起点光标、不发 on_submit、多行继续键入；指针按下+拖动+释放出现选区色带并键入替换；只读可聚焦但键入/退格不改文本不 on_change；禁用点击/按键画面不变且无消息；WithButton：点击输入聚焦、Shift+Tab 离开发 on_blur、Tab 回来再发一次 on_focus；Ctrl+A/C/End/Ctrl+V 经系统剪贴板往返文本翻倍（ab→abab）。
- `gelv/ui/tests/text_wiring_window_binding.rs`（真实窗口独立二进制，约 0.2s）：初始视图两个节点共享同一 `TextInputState` → `ViewSession::new` 在开窗前返回可读 `UiError`（含「TextInputState 同时被」「一个缓冲区只能有一个可编辑控件」）。
- 既有回归：`cargo test -p gelv-ui --lib runtime::tests`（40+ 项通过）、`text_input_runtime`（6 项通过，含 sync 改造后）、`api_surface`/`semantics*`/`runtime_*` 相关按自测（见提交回报）。

## 4. 未完成/交接

- 真实中文输入法（微软拼音）人工门禁未做：步骤写入 README §17「文本输入挂载（m4-text-wiring-view2）」段（组字/候选/退格删拼音/取消/提交/选区替换/失焦提交；需 `ViewHost` 真实窗口 + 外层 Box 命中高度）。
- 滚动容器滚入：`Scroll` 运行时挂载尚未合入，`TextInputLayoutHost.scroll = None`；`TextInputApply.scrolled` 目前恒 false（单行水平/多行纵向的 `ScrollState` 注入待滚动接线）。
- IME 候选窗定位：`TextInputOverlay::candidate` 矩形已算（`candidate_box`），未调用平台候选框注入；Windows 侧由 GPUI/OS IME 处理（`bounds_for_range` 已提供窗口逻辑像素矩形，供 GPUI 候选窗/触摸选择使用）。
- 语义树/UIA：`SemanticRecordKind::TextInput` 已导出（value/选区/状态/动作可用性/attrs）；`SemanticsRuntime`/`AccessKit` 树构建与 `SemanticCommandSink` 的 SetValue 派发尚未接 runtime（入口 `RuntimeCore::set_text_input_value` 已备）；Narrator 人工门禁仍属 uia 阶段遗留。
- Tab 顺序：Pressable 先、文本输入按 lowering 顺序；若需要在同一视图交错按阅读顺序，需要在 `sync_focus` 合并两个记录流（后续任务）。
- 禁用/卸载焦点回退不发 on_blur（旧槽位已从 `TextInputRuntime` 移除；可在卸载前收集 focused owner 并调 `focus_out` 后再 sync，需要避开 `sync` 内的解绑顺序——后续修复）。
- Adaptive 未选方案里的输入不绑定/不注册（`translate_path` 过滤）；`Pressable` 内容中的输入经 lowering 收集与 `resolve_text_input_inputs` 活动；但首帧塑形留痕 `text_input_shape_specs` 的扫描按元素树 children 不含 Pressable 闭包内容（若首帧只有 Pressable 内容里的输入，可能首帧零高、下一帧/事件后恢复）。
- 光标闪烁：未做定时闪烁（`CaretVisual.visible` 仅聚焦&&非禁用；`ReducedMotion` 不参与）；`TextInputOverlay` 的候选框与 `selection_text` 颜色未用于绘制（文本按节点 tone 绘制；选区文字颜色不改）。
- 真实窗口测试较慢（约 26s，主要来自软件渲染/截图与逐步骤帧等待；环境负载高时 `ViewSession` 8s 空闲等待可能偶发超时；测试本身为单会话多场景，失败时可按步骤定位）。

## 5. 分支与自测

- 分支 `task/m4-text-wiring-view2`（worktree `D:/Project/Liyunian-worktrees/m4-text-wiring-view2`），从 main `3757d1c` 切出，线性提交，不 merge main；lead 放行后 rebase 当前 main 并 `git merge --no-ff task/m4-text-wiring-view2` 合入、清理 worktree、保留分支（不 push）。
- 自测命令：`cargo fmt --all -- --check`、`cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings`、`cargo test -p gelv-ui --lib runtime::tests`（含 `text_input_runtime`）、`--test text_wiring_window --features test-support`、`--test text_wiring_window_binding --features test-support`、相关既有测试（`runtime_interaction`/`runtime_window*`/`api_surface`/`semantics*`/`semantics_snapshot`）。