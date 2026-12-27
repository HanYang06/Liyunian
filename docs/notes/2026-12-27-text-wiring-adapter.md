# 文本输入接线（适配层段）过程记录（2026-12-27，中间状态）

任务：M4 文本输入接线（task-57，Timeline tree=tree-d6410adbbe657be9，tasks=m4-text-wiring）。分支 `task/m4-text-wiring-adapter`，工作树 `D:/Project/Liyunian-worktrees/m4-text-wiring-adapter`，从 main `00e7ed4` 切出。

## 当前状态（中间交付）

此刻 main 上**尚无 `TextInputState`/`TextInput`/`TextInputNode`/`TextInputController`/`TextInputGeometry`/`TextInputHost`**（`m4-text-wiring-model` 分支未合入，`gelv/ui/src/text_input_wiring.rs` 不存在），因此本段先交付不依赖模型的适配层纯辅助：`gelv/ui/src/adapter/text_input.rs`（+ `adapter/mod.rs` 声明），并已自测：`cargo fmt --all -- --check` 0、`cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings` 0、`cargo test -p gelv-ui --lib adapter::text_input` 5 passed。

已交付内容：
- 像素几何（与绘制同规则：边分别 round）：`caret_rect`（1 物理像素竖线，不可见返回 None）、`selection_rects`（逐行高亮，宽 0 的行至少 1px）、`underline_rects`（组字/拼写下划线贴行底）、`candidate_box`（IME 候选框锚定矩形，光标底下方 2px）；输入结构 `CaretVisual`/`LineBandVisual`/`PaintRect`。
- 颜色：`text_input_colors(&Theme)` 解析 `color.text.primary`（文本/光标/preedit）、`color.selection.background`/`text`（选区背景/文字与下划线）、`color.text.disabled`（占位符/禁用）、`color.danger.default`（invalid）；`placeholder_visible(committed_empty, composing)`。
- 剪贴板：`clipboard_read(&App) -> Option<String>`、`clipboard_write(&App, &str)`（GPUI 内置 `read_from_clipboard`/`write_to_clipboard` + `ClipboardItem::new_string`；不新增依赖）。
- IME/文本归一化：`normalize_ime_replacement(Option<Range<usize>>, &str) -> ImeEdit::{Preedit, Commit{range_utf16, text}, Unmark}`（对应 GPUI `EntityInputHandler::replace_text_in_range` 的入参；`None`+非空→preedit Start/Update，`Some(range)`→Commit，空替换/unmark→Cancel）、`utf16_offset_to_byte`/`byte_to_utf16_offset`（GPUI 平台 UTF-16 偏移 ↔ 模型字节偏移；越界夹到末尾、代理对中间向后取整）、`normalize_pasted_text`（CRLF/CR→LF；单行换行/Tab→空格；丢弃 NUL 与其余 C0 控制字符）。

## 待完成（阻塞于 m4-text-wiring-model 合入 main）

- `gelv/ui/src/text_input_runtime.rs`：TextInputNode 挂载/句柄身份与 `bind_owner` 绑定诊断（同一句柄两个已挂载控件→挂载期 `UiError`「TextInputState 同时被 … 绑定；一个缓冲区只能有一个可编辑控件」）、`KeyCommand::TextInput`→`apply_key`、IME→`apply_ime`、指针→`pointer_down/move/up`、`TextInputApply`→消息规则（on_change 仅 text_changed、on_submit 单行 Enter、on_focus/on_blur 各至多一次）、只读/禁用、`apply_set_value`（语义 SetValue）、几何缓存（`TextInputGeometry::layout_with` + `RecordedShaper`/`TextLayout`，可用宽度变化重算）与光标滚入（`TextInputApply.scrolled`→`ScrollState`）。
- 适配层挂接：`adapter/view.rs` 中 `ViewRoot` 绘制文本（`TextLayout`）+ 光标/选区/组字下划线叠加（用本文件几何/颜色）、`EntityInputHandler` 实现（见下）与剪贴板实现（`text_input_wiring::Clipboard` 用 `clipboard_read/write` 包一层）；`runtime.rs` 的挂载分派 KeyCommand/pointer/IME 路由；`testing`/ViewSession 真实窗口测试 `tests/text_wiring_window*.rs`（键入、Backspace/方向键/选区、只读/禁用、单行 on_submit vs 多行换行、指针点选/拖动、复制/粘贴、IME preedit/commit/cancel、双绑定诊断、超宽/多行滚入、语义 SetValue）。
- 与 `runtime-core` 的 `m4-runtime-interaction` 合入后的 `runtime.rs`/`adapter/view.rs` 挂接需先协调（当前 main 的 runtime 最小闭环无 TextInput/IME 挂载）。

## GPUI 0.3.0 IME/剪贴板事实（核对 registry 源码）

- 剪贴板：`gpui::App::read_from_clipboard(&self) -> Option<ClipboardItem>`、`write_to_clipboard(&self, ClipboardItem)`；`ClipboardItem::new_string(String)`，`entries: Vec<ClipboardEntry>`（`ClipboardEntry::String(ClipboardString{ text, .. })`）。
- IME/文本输入：`gpui::input::EntityInputHandler`（挂在 Entity 上：`selected_text_range`/`marked_text_range`/`text_for_range`/`replace_text_in_range(Option<Range<usize>>, &str)`/`unmark_text`/`text_for_range`，偏移为 UTF-16）与窗口级 `gpui::InputHandler`；`Window::handle_input` 供平台注入；`Window::ime_candidate_bounds` 返回 `Option<Bounds<Pixels>>`。GPUI 0.3.0 不会把系统 IME 组字事件自动送给任意根视图：需在 `adapter/view.rs` 的 `ViewRoot` Entity 上实现 `EntityInputHandler`（维护 marked range/选区、把 `replace_text_in_range`/`unmark_text` 归一化为 `ImeEvent` 并转给运行时）才进入 IME 路径；`focus::ImeDisposition` 的 IME 优先分发已有，但真实 IME 事件源依赖该实现。
- 真实中文输入法（微软拼音）人工门禁**未做**：待运行时/视图挂接完成后按 README 步骤手动验收（组字/候选/提交/失焦提交/取消、光标/选区/剪贴板与物理像素 bounds）。

## 分支

- 从 main `00e7ed4` 切出，线性提交，不 merge main；lead 放行后 rebase 到当前 main 并 `git merge --no-ff` 合入、清理 worktree、保留分支。

## 追加：text_input_runtime 胶水（CPU 单测 6 个通过）

- 新增 gelv/ui/src/text_input_runtime.rs（lib.rs 加私有 mod text_input_runtime;）：TextInputRuntime<M>（mount(&Element<M>) 扫描 TextInputNode 按缓冲区身份分配稳定 owner 并 ind_owner，同一句柄双绑定/外部占用返回可读 UiError「TextInputState 同时被 文本输入控件 #a 与 #b 绑定；一个缓冲区只能有一个可编辑控件」并回滚本次新绑定；卸载/重建解绑旧句柄、保留同句柄 owner 与控制器集合）、handle_key（pply_key）、handle_ime（pply_ime）、pointer_down/move/up、is_dragging、handle_set_value（pply_set_value）、ocus_in/focus_out（on_focus/on_blur 各至多一次；失焦按模型规则提交 preedit → 先 on_change 再 on_blur）、semantics(owner)（TextInputSemantics：role/value/readOnly/disabled/invalid/accepts_set_value/selection）、TextInputOutcome { apply, messages, redraw }（on_change 仅 text_changed、on_submit 仅 submitted）；TextInputLayoutHost 实现 TextInputHost（真实主题/字体目录/MeasureShaper 快照，TextLayoutRequest::new(role, display).tone(tone).wrap(多行 Word/单行 NoWrap)[.max_width(available)] → TextInputGeometry::layout_with，单条缓存按显示文本命中；注入 now/clipboard/scroll/page_lines）。
- CPU 单测 6 个：挂载 owner 稳定/重建保持/卸载解绑/双绑定诊断与回滚；键入/Backspace/单行 Enter 提交/多行 Enter 换行及消息规则；焦点/失焦/IME preedit 不写已提交文本/失焦提交 preedit/Commit/Cancel；只读与禁用（拒绝修改/可聚焦/不接受 SetValue/语义字段）与 SetValue 相同值不发消息、多行角色；指针按下/拖动/松开选区与剪贴板粘贴（MockShaper 8dp/ASCII 度量）；TextInputLayoutHost 几何缓存、单行不换行与受限宽度多行换行。
- 自测：cargo test -p gelv-ui --lib text_input_runtime → 6 passed；fmt/clippy 见本次提交回报。
- 未完成：dapter/text_input.rs 的 TextInputOverlay 叠加绘制 helper（用已交付几何/颜色把 CaretGeometry/SelectionRect/DisplayComposition 转成 PaintRect 与光标/选区/下划线/候选框；GPUI ViewRoot 实际绘制待 adapter/view.rs 挂接）、真实窗口测试 	ests/text_wiring_window*.rs、runtime.rs 挂载/事件路由（等 m4-runtime-interaction 合入后 rebase 再改；当前 runtime 无 TextInput 挂载）、语义桥接（TextInputSemantics → semantics_runtime 的 value/read_only/invalid/SetValue；当前 semantics_runtime 尚未接 TextInputNode 节点类别）、真实中文输入法人工门禁。
- 分支：7c6cbf4 适配层辅助 → 本次 eat(text-input): 运行时胶水与 CPU 单测，线性在 main 4bb6343 之上。
