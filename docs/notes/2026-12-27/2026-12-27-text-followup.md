# m4-text-followup：文本输入收尾（语义/UIA 消费、TextField/TextArea 真实行为、TextAreaHeight、焦点滚入）

> 过程与决策记录，2026-12-27。任务板 task-69，owner `theme-font`。分支 `task/m4-text-followup`，基线 `integrate`（含 `m4-text-wiring-view2`、runtime-uia、icon wiring、M5 批 4）。结果文档以 `gelv/ui/README` §17/§20/§21 与 `gelv/components/README` 批 2/限制为准，本记录保留决定、测试与缺口。

## 1. 交付范围

- **A 文本语义与动作（`gelv/ui`）**：`semantics_runtime::walk_target` 增加 `text-input` 分支 → `emit_text_input`（单行 `Role::TextInput` / 多行 `Role::MultilineTextInput`；states `read_only`/`disabled`/`invalid`/`required` + 外层 live；动作 `SetValue` + `Focus`；原子语义）。运行时 `semantic_frame` 把文本输入焦点目标（`place.focus_id → place.key`）并入 `focus_origins`，把已提交文本经 `extras.value` 写入语义节点；`RuntimeCommandSink` 接通 `SetValueText`（`set_text_input_value` → `apply_set_value`：只读/禁用拒绝、相同值不发、文本变化一次 `on_change`）与 `Focus`（文本输入焦点目标同一 `FocusModel`，`FocusCause::AssistiveTech` + `on_focus` 对账）。AccessKit 桥原样消费快照（value/required/invalid/read_only/SetValue/Focus 已由 a11y 单测覆盖）。
- **A 语义作者扩展**：`TextInput` 原语新增 `required(bool)` 与显式 `name(impl Into<String>)`（`SemanticAttrs` 增 `name`，外层覆盖、内层合并）；`emit_text_input` 名称优先取显式 `name`，否则在 `build_semantics` 中按 `labelled_by` 指向的静态文本派生（未设标签/缺名称仍报原缺名诊断）。`TextField`/`TextArea` 把 `label` 写入 `TextInput::name`，`show_label(true)` 时同时写 `labelled_by("label")`：`show_label(false)` 省略标签节点后仍保留可访问名称，不再产生悬空关系。
- **B TextField/TextArea 真实行为**：新增 `gelv/components/tests/component_text_behavior.rs`（真实窗口 `ViewSession`，1 项）：标签点击聚焦、键入/退格/系统剪贴板粘贴（多字符一次 on_change）、清除按钮（一次 on_change、不重复、`replace_text_with_history` 撤销恢复）、单行 Enter 提交、多行 Enter 换行与主修饰键+Enter 显式提交、on_focus/on_blur 至多一次、只读可聚焦/选择/复制不改文本、禁用不聚焦不编辑不产生消息且不显示错误、placeholder 占位像素与输入后画面变化、leading/trailing 图标真实绘制（几何槽位 + 非背景像素）、`show_label(false)`/required/名称/description/error 关系与 invalid/live 语义、TextAreaHeight 输入叶与外框像素高度（含 AutoGrow 夹到最大行）、清除/撤销历史。
- **B 组件缺陷修复**：`TextInput` 多行主修饰键+Enter 在运行时 `handle_key_with` 提交一次 `on_submit`（不插入换行、不改文本、不发 on_change；普通 Enter 仍换行；单行 Enter 走接线层提交）；`field_root`/`label_row` 接受可选 `TextInputState`，标签行包成无角色 `Pressable`（`focusable(false)` + `focus_text_input(state)`）：点击只把焦点交给绑定输入，不进入 Tab 顺序、不产生语义节点与消息。`Pressable` 新增 `focus_text_input`（`PressableNode` 带 `TextInputState` 句柄；激活时运行时按句柄身份找 owner → 聚焦文本输入焦点目标；无消息、不改文本）。`RadioGroup` 调用 `field_root(..., None)`（组级无文本句柄）。
- **C TextAreaHeight 像素**：`TextInput` 新增 `min_rows(u8)`/`max_rows(u8)`（多行才生效；单行忽略；0 归一为 1，max 夹到 ≥ min）；`lower_text_input` 用 `typography::resolve_text_style(theme, role, tone).line_height` 解析真实主题行高，给输入叶盒设 `min_height_dp`/`max_height_dp`（行数 × 行高），`TextInputLeaf::measure` 同步夹取测量高度。`TextArea` 把 `TextAreaHeight::{FixedRows, AutoGrow}` 映射为 min/max 行数；外框高度 = 输入叶高度 + 上下 `space.2` + 上下 `border.1`（真实主题 3 行 = 66dp 叶、76dp 外框；AutoGrow(2,4) 单行 = 44dp 叶、54dp 外框，5 行 = 88dp 叶、98dp 外框）。
- **D 焦点滚入**：`ScrollAreaFrame` 增 `box_path`（来自 `ScrollMount::box_path`）；`RuntimeCore::reveal_focused_text_input` 用当帧塑形环境重排聚焦输入取光标矩形（窗口坐标，仅按输入自身内容盒裁剪，不被祖先滚动视口裁剪吞掉），按「输入盒路径位于滚动区域内容 `box_path + [0]` 之下」找祖先滚动链（最内层在前），经 `ScrollRuntime::reveal_rect` 最小必要滚动；`layout_frame_with` 在焦点对账后调用，偏移变化返回 needs_reeval 让内容按新偏移重排（CPU 测试：ScrollArea 内 5 输入，键盘焦点进最末 → 下滚到光标可见；回到第一个 → 滚回顶部）。
- **E 文档**：`gelv/ui/README` §20/§21 与 §10 文本输入限制、`gelv/components/README` 批 2 表/守卫与测试/限制、本过程记录；微软拼音人工门禁步骤沿用 `gelv/ui/README` §17（文本输入挂载段）与 `docs/notes/2026-12-27/2026-12-27-text-wiring-view2.md`。

## 2. API / 行为变化

- 公开（`TextInput`，`api_surface::text_input_builder_exposes_only_semantic_controls` 白名单同步）：`required(bool)`、`name(impl Into<String>)`（语义构造器，白名单 `String`/`Into`）、`min_rows(u8)`、`max_rows(u8)`（行数为内容数值，白名单 `u8`）。`TextField`/`TextArea` 精确签名不变，行为按 §5.3 契约落地（required 语义、show_label、clearable、on_submit、TextAreaHeight）。
- 公开（`Pressable`）：`focus_text_input(TextInputState)`（标签点击等只移交焦点的激活；本任务内由组件字段标签使用）。
- crate 内：`SemanticAttrs.name`、`TextInputSemantics.required`、`TextInputNode::{required,min_rows,max_rows}`、`TextInputSighting/Slot.required`、`ScrollAreaFrame.box_path` + `with_box_path`、`ActiveTextInput.content`（自身内容盒，供焦点滚入裁剪）、`RuntimeCore::reveal_focused_text_input`、`field_root(props, control, label_focus)`、`label_row(label, required, disabled, focus)`。
- 语义：字段的输入节点名称来自 `TextInput::name(label)`（`show_label(false)` 同）；`labelled_by` 仍指向可见标签文本（`show_label(true)`），AccessKit 同时得到 label 关系；`error_message` 要求 invalid 且错误被禁用抑制时不写关系。`extras.value` 为已提交文本（不含 preedit），每次布局/输入后由 `semantic_frame` 刷新，语义树缓存仅 dirty 时重建。

## 3. 关键决定

1. **语义节点来源是元素树 + 运行时值**：`emit_text_input` 直接从 `TextInputNode` 读取角色/状态/语义附着；运行时只补焦点映射与当前值（`extras.value`）。不把 `SemanticRecordKind::TextInput` 当作建树输入，记录仍保留作诊断/测试读回（含 `required`）。
2. **可访问名称**：字段的可见 label 文本是名称来源；`TextInput::name(label)` 显式写入（`show_label(false)` 仍保留），`build_semantics` 对未设 name 的文本输入回退按 `labelled_by` 标签文本派生（静态文本目标已通过关系校验）。
3. **行数高度在运行时按真实主题解析**：组件 `Into` 不读 Theme；`TextInput::{min_rows,max_rows}` 只表达行数范围，`lower_text_input` 用与文字排版同一份 `resolve_text_style` 行高换算 dp；固定行数同时设 min/max（恰 n 行），AutoGrow 设 min/max（内容行数夹取）；超出最大行数由输入内容盒裁剪（外框不增长）。
4. **焦点滚入用 `ScrollRuntime::reveal_rect`（窗口坐标）而不是接线层 `host.scroll_state()`**：`host.scroll_state()` 的 `scroll_rect_into_view` 以内容坐标直接滚单个 `ScrollState`，不适合多级 `ScrollArea` 链；运行时用光标窗口矩形与祖先滚动链做最小必要滚动，并把偏移变化转成再跑一轮布局（与 `needs_reeval` 同路）。输入自身被 `max_rows` 裁剪的光标不触发外层滚动。
5. **标签点击聚焦用句柄委托而非消息**：标签是字段文案，不应产生 `on_change`/消息或语义按钮；`Pressable::focus_text_input` 以 `TextInputState` 句柄身份定位 owner，运行时直接 `FocusModel::focus(Pointer)`（下一次布局对账 on_focus）。`focusable(false)` 使标签不进 Tab 顺序；无 role 使其不建语义节点。
6. **多行显式提交在运行时**：焦点在 `FocusRole::TextInput` 时主修饰键+Enter 不在接线层 `map_key_event` 集合（原契约决定由组件决定）；运行时 `handle_key_with` 判断多行 + `on_submit` 存在 + 非组字 → 发一次 `on_submit`，否则该组合无效果。
7. **清除/撤销**：`clear_action` 的 `Pressable` 调 `replace_text_with_history("")` 发一次 on_change；`TextInput` 自身不监听外部文本变化，不重复发消息（真实窗口测试断言）；撤销栈恢复由内核历史保证，重新聚焦输入后 Ctrl+Z 恢复。

## 4. 测试与自测

- `cargo test -j 4 -p gelv-ui --lib text_input_cpu`：7 项通过（原 4 项 + 语义树/SetValue/Focus/required 关系 + 行数高度/滚动焦点滚入 + 多行 Ctrl+Enter 提交）。
- `cargo test -j 4 -p gelv-ui --lib runtime_semantics`（1）、`semantics_runtime`（16）、`text_input_runtime`（6）、`adapter::text_input`（7）通过；`cargo test -j 4 -p gelv-ui --test api_surface`（20 项）通过；`cargo test -j 4 -p gelv-components --lib`（10 项）通过。
- `cargo test -j 4 -p gelv-components --test component_text_behavior`：1 passed（约 29s，真实窗口；仅运行一次用于验证，随后按资源治理不再跑真实窗口）。
- `cargo fmt --all -- --check` 通过；`cargo clippy -j 4 -p gelv-ui -p gelv-components --all-targets --all-features --locked -- -D warnings` 通过。
- 未运行：全量 workspace、trybuild 全量、真实窗口全量（由 lead 统一验证）；真实 UIA/Narrator 与微软拼音人工门禁未做。

## 5. 缺口与后续

- **AutoGrow 超最大行数的内部滚动未接**：当前输入叶高度夹到 `max_rows`，超出内容由 `place.clip`（输入内容盒 ∩ 有效裁剪）裁剪，绘制/光标/指针按同一内容区，不滚入内部下方行。设计：为需要滚动的输入维护按句柄的纵向 `ScrollState`（`set_axis(Vertical)` + `set_metrics(viewport=(width, max_rows×行高), content=(width, 自然内容高))`），经 `TextInputHost::scroll_state()` 交给接线层（`apply_key`/`complete` 已在内容/选区变化后调用 `scroll_rect_into_view(caret_rect)`，坐标即输入内容坐标），再把 `state.offset().y` 应用到 `TextInputPlacement` 的内容原点/光标绘制与指针映射（窗口坐标 = 内容 - offset）。当前宿主 `TextInputLayoutHost.scroll` 只在测试/外部传 `TextInputEnv.scroll` 时可用，运行时每帧构造 env 时未填。
- **微软拼音/中文输入法人工门禁**：组字/候选/提交/取消/失焦仍须人工按 `gelv/ui/README` §17 步骤在真实窗口验收；自动化覆盖 `apply_ime` 与 `EntityInputHandler` 路径（text_wiring_window、CPU IME 用例）。
- **语义选区**：`TextInputSemantics.selection` 仅作平台桥接点；`semantics` 模型没有选区字段，UIA TextPattern 的选区读回未做。
- **清除按钮焦点**：清除按钮是 `Role::Button` 可聚焦 Pressable，点击会把焦点从输入移到按钮（`on_blur` 一次）；重新点击输入恢复。若产品希望点击清除后焦点留在输入，需要另行决定（组件当前遵循按钮可聚焦契约）。
- **标签点击聚焦范围**：`TextField`/`TextArea` 已委托；`RadioGroup`/后续 `Select` 组级无 `TextInputState`，保持不委托；隐藏标签（`show_label(false)`）无可见标签可点。
- **焦点滚入范围**：仅聚焦文本输入的外层 `ScrollArea` 链；通用 Pressable 焦点滚入、ScrollArea 内非文本目标的 reveal 仍留后续（`ScrollRuntime::reveal_rect` 已具备，可按同一 `box_path` 前缀思路接 `focus_origins`）；无塑形环境（CPU 测试无 `TextInputEnv`）时不做滚动。真实窗口全量焦点滚入回归由统一验证覆盖。
- **`show_label(false)` 的标签节点**：不生成隐藏文本节点（避免装饰文本进入语义）；名称由显式 `name` 保留，无 `labelled_by` 关系。`label` 为空/仅空白仍是静态错误。
- **UIA 真实读回/Narrator**：与 `m4-runtime-uia` 记录一致，仍待读屏客户端与人工门禁；本任务只补 CPU 语义快照与真实窗口组件行为（`capture().semantics` 断言名称/角色/值/状态/关系/动作与 bounds）。
