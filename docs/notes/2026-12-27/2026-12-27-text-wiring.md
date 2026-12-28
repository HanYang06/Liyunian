# 文本输入接线模型（M4 文本输入接线·模型段）过程记录（2026-12-27）

任务：M4 文本输入接线（task-46，Timeline tree=tree-d6410adbbe657be9，tasks=m4-text-wiring-model）。分支 `task/m4-text-wiring-model`，worktree `D:/Project/Liyunian-worktrees/m4-text-wiring-model`，从 main `e16f4c6`（含 `text_input` 内核、`focus` 模型、排版集成、`semantics`、`scroll` 模型）切出；本分支先在该基线上提交功能提交，再按新规 `git rebase main` 到最新 main（见 §6）。写作用域：`gelv/ui/src/text_input.rs`、`gelv/ui/src/text_input_wiring.rs`（新，crate 私有）、`gelv/ui/src/lib.rs`、`gelv/ui/tests/text_wiring_state.rs`（新）、`gelv/ui/tests/text_wiring_primitive.rs`（新）、`gelv/ui/tests/api_surface.rs`、`gelv/ui/tests/compile_fail.rs`、`gelv/ui/tests/ui/pass_text_input_public_api.rs`（新）、`gelv/ui/tests/ui/fail_text_input_raw_style.rs` + `.stderr`（新）、`gelv/ui/README.md`、`docs/notes/`。未改 `adapter/`、`contract/`、`paint`、`focus.rs`、`layout.rs`、`typography.rs`、父级设计文档、根 `Cargo.toml`、`AGENTS.md`、`docs/roadmap.md`、`docs/todo.md`，未新增依赖与基线；`interaction.rs` 只在 `semantic_attrs_of` 追加 `TextInputNode` 分支（+import、文档一行），不改既有语义。

本记录是过程记录：记下设计依据、取舍、接口与证据；当前事实以 `gelv/ui/README.md` §20、§3、§10、§11 与源码文档为准。

## 1. 依据与起点

设计依据：`docs/design/liyunian-gelv/text-input.md`（全文：数据模型、编辑流程、IME、编辑命令与键盘、指针、撤销重做、提交/校验、视觉与无障碍、与排版层关系、不变量、验收）；`component-runtime.md` §3.3（`TextInput<M>` 与 `TextInputState` 的职责边界、精确签名）、§6.1/§6.2/§6.7（挂载、焦点/键盘/指针路由、文本输入接线一行的接口需求）；`component-api.md` §4（三种状态与句柄归属）与 §9 冻结契约；`docs/notes/2026-12-26/2026-12-26-component-api-contract.md` §10.1 的 `TextInputState` 精确签名（`single_line`/`multiline`/`is_multiline`/`text`/`set_text`/`replace_text_with_history`）与 `TextField`/`TextArea` 对 `TextInput` 的用法；`docs/notes/2026-12-26/2026-12-26-text-input-kernel.md`（内核决定与接口）；`docs/notes/2026-12-27/2026-12-27-element-runtime-contract.md`（元素树/运行时边界与 `TextInput` 原语）。

起点：`gelv/ui/src/text_input.rs` 已有纯值内核 `TextInputModel`（`&mut self`；`Selection`/`Composition`/`Motion`/`EditCommand`/`EditOutcome`/撤销重做/显式事务/IME 会话/`prepare_input` 归一化；`tests/text_input*.rs` 既有 38 项测试语义保持不变）；`focus.rs` 的 `KeyEvent`/`Key`/`Modifiers`/`KeyPhase`/`KeyCommand::TextInput(KeyEvent)`/`ImeDisposition`；`typography.rs` 的 `TextLayout`/`LineBox`/`LaidOutRun`/`TextLayoutRequest`/`layout_text`/`Shaper`/`MeasureShaper`/`segment_text`/`TextRole`/`TextTone`；`scroll.rs` 的 `ScrollState::scroll_rect_into_view(Rect) -> bool`（在 rebase 到含 `scroll` 的 main 后直接调用，不再自造滚动量类型）；`semantics.rs` 的 `Role::{TextInput, MultilineTextInput}`、`States`、`Action::{SetValue, Focus}`、`ActionValue::Text`；`element.rs` 的 `Element<M>`/`ElementNode<M>` 私有节点协议。

`SemanticId` 起步时不在 main（`m4-interaction` 未合入）：第一版按 lead 裁定不定义占位/第二份 `SemanticId`，先交付其余部分；随后 main `40b80c6` 合入 `m4-interaction`（`semantics::SemanticId` 与元素语义附着 `SemanticAttrs`/`semantic_attrs_of`），本分支 rebase 后补齐 `TextInput` 的 `semantic_id`/`labelled_by`/`described_by`/`error_message(impl Into<SemanticId>)` 四个 builder 与 `TextInputNode` 的 `SemanticAttrs`（复用 `crate::semantics::SemanticId` 与 interaction 的附着约定，未造第二份类型），并在 `interaction::semantic_attrs_of` 的合并链追加 `TextInputNode` 分支（只读合并，不改既有语义）。

## 2. 决定

### 2.1 三层结构与可见性

- `TextInputModel`（纯值内核，保持既有语义与 38 项测试）；
- `TextInputState`（公开共享句柄：`#[derive(Clone)]`，`Arc<Mutex<TextInputStateInner { model, binding }>>` + 不可变 `multiline`；`&self` 内部可变；没有全局状态）；
- `TextInput<M: Clone + 'static>`（公开原语：句柄 + 排版角色/tone + 占位/只读/禁用/无效 + 无载荷消息回调；`From<TextInput<M>> for Element<M>` 生成 crate 私有 `TextInputNode<M>`，`kind() == "text-input"`，无子元素/无静态诊断）；
- `text_input_wiring`（crate 私有模块：所有键/IME/指针/几何/滚入/语义纯逻辑；不读窗口/系统时间/OS 剪贴板；不公开、不进 `PUBLIC_FILES`；`api_surface` 的 `text_input_wiring_stays_crate_private` 守卫并扫描不引用 GPUI 标识符）。

页面只看到 `TextInputState` 与 `TextInput<M>`（根重导出）；`TextInputModel` 仍是 `pub mod text_input` 的内核类型。`text_input.rs` 加入 `STYLE_SURFACE_FILES`，公开构造器只允许语义角色/tone、`impl Into<String>` 占位、结构布尔、消息值、共享句柄与（将来的）`SemanticId`；`text_input_builder_exposes_only_semantic_controls` 锁定 `TextInput` 的方法集合，`pass_text_input_public_api`/`fail_text_input_raw_style` 锁定调用形状与裸样式拒绝。

### 2.2 `TextInputState` 的锁、身份与绑定

- 每个方法只锁一次、只做一次内核调用，不跨回调持锁、不嵌套加锁；互斥锁中毒时 `unwrap_or_else(PoisonError::into_inner)` 取回内部值继续使用（测试用持锁 panic 验证：之后仍可 `text()`/`set_text` 并恢复）。`TextInputState` 是 `Send + Sync`。
- 身份：`buffer_identity()` = `Arc` 指针，`same_buffer()` = `Arc::ptr_eq`；克隆共享同一缓冲区与内核状态（选区、撤销历史、组字会话、绑定）。`set_text` 规范化（单行换行/制表符→空格；多行 CRLF/CR→LF）、取消组字、清空撤销/重做、光标置末尾；`replace_text_with_history` 取消组字后整段替换记为单个可撤销事务并清空重做栈。
- 单所有者：`bind_owner(owner: u64) -> Result<(), u64>`（运行时分配的稳定控件标识；已被另一个 owner 绑定时返回 `Err(existing)`；同一 owner 重复绑定幂等）、`unbind_owner(owner)`（只由持有者解除）、`bound_owner()`。运行时在挂载时绑定并在冲突时报可读诊断（M5 的 `TextField`/`TextArea` 标签由组件在诊断文本里给出，原语只提供冲突事实）；绑定不改变内核状态。
- crate 内辅助：`with_model(|&mut TextInputModel| ..)`（接线层在一次锁内执行内核调用并取结果）、`display() -> TextInputDisplay`（组字时把组合区间替换为 preedit 的显示文本、显示光标与 `DisplayComposition { start, end, caret }`；未组字时为已提交文本 + 模型选区/光标）。

### 2.3 键位映射与编辑结果

`map_key_event(KeyEvent) -> KeyIntent` 是纯函数：只处理按下阶段（释放由 focus 层的 Space 激活规则处理）；带 Alt 的键不归文本输入（与 focus 的 `is_text_editing_key` 一致）。映射集合与 focus 一致：

| 输入 | 意图 |
| --- | --- |
| 字符（非控制字符，含中文标点/emoji 字符） | `Edit(InsertText(字符))` |
| Space | `Edit(InsertText(" "))` |
| Backspace / Delete | `Edit(Backspace)` / `Edit(Delete)` |
| ← / →（Shift 可带） | `Edit(Move { PrevGrapheme/NextGrapheme, extend })` |
| ↑ / ↓（Shift 可带） | `VisualLine { delta: -1/+1, extend }`（按布局行盒，保持目标列） |
| Home / End（Shift 可带） | `LineEdge { end, extend }`（当前可视行行首/行尾） |
| PageUp / PageDown（Shift 可带） | `Page { direction: -1/+1, extend }`（行步长 = 宿主 `page_lines()`，至少 1） |
| Enter（可带 Shift） | `Enter`（`apply_key` 按句柄单/多行决定：单行提交、多行换行；组字中只确认组字） |
| 主修饰 A / C / X / V（无 Shift） | 全选 / 复制 / 剪切 / `Paste`（`Paste` 从 `Clipboard::read_text` 读文本再应用） |
| 主修饰 Z / 主修饰 Shift+Z / 主修饰 Y（Y 无 Shift） | 撤销 / 重做 / 重做 |
| 主修饰 Backspace / Delete | 按词删除（`BackspaceWord` / `DeleteWord`） |
| 主修饰 ← / →（Shift 可带） | 按词移动（`Move { PrevWord/NextWord, extend }`） |
| 主修饰 ↑ / ↓（Shift 可带） | `Paragraph { forward, extend }`（按 LF 段落边界跳转） |
| 主修饰 Home / End（Shift 可带） | 文首 / 文末（`Move { DocumentStart/DocumentEnd, extend }`） |
| Tab、Escape、主修饰 Enter/Space/PageUp/PageDown、Alt 组合、控制字符、释放阶段 | `Ignore`（不归文本输入） |

`apply_key(state, controller, attributes, event, host) -> TextInputApply`：

- 未映射/禁用 → `consumed=false`、无变化；
- 只读：允许移动、Shift 扩展、全选、复制、指针选择与单行 Enter 提交；拒绝插入/换行/删除/按词删除/粘贴/剪切/撤销/重做（`consumed=true`、无变化、不写剪贴板、历史不变）；
- 单行 Enter（非组字）→ `submitted=true`、文本不变；多行 Enter → `InsertNewline`；组字中 Enter → 只 `commit_composition`（不提交、不换行；下一次 Enter 才按规则）；
- 上下行/翻页/Home/End/段落/指针点击在组字时先确认组字（只读时丢弃），再按确认后的显示文本重新取几何；
- 复制/剪切把内核 `EditOutcome::clipboard` 写入 `host.clipboard()` 并置 `clipboard_written`；粘贴读剪贴板后交内核 `Paste`（归一化与撤销组由内核保证；空剪贴板消费但不改文本）；
- 每次有文本/选区/preedit 变化的操作后，用当前显示快照的光标矩形调用 `host.scroll_state()` 的 `scroll_rect_into_view`（`scrolled` 报告偏移是否改变）。

`TextInputApply { consumed, submitted, text_changed, selection_changed, composition_changed, needs_relayout, clipboard_written, scrolled }` + `redraw()`：运行时据此发 `on_change`（仅 `text_changed`）、`on_submit`（仅 `submitted`）、重排（`needs_relayout`）、重绘（`redraw()`）与滚动条刷新（`scrolled`）。

### 2.4 输入法（IME）

`ImeEvent::{Start { preedit, caret }, Update { preedit, caret }, Commit { text: Option<String> }, Cancel, Blur}`；`apply_ime(state, attributes, event, host)`。

- Start/Update：preedit 不写已提交缓冲区、不进撤销、不改选区/版本、`text_changed=false`；只报 `composition_changed`（重绘 preedit 下划线）与 `needs_relayout`（显示文本变了）；没有活动会话时 `update_preedit`/`begin_composition` 以当前选区为组合区间；
- Commit：`text: Some(s)` → 用 `update_preedit(s)` + `commit_composition` 以平台结果串整体提交；`text: None` → `commit_composition` 提交当前 preedit；一次撤销组、文本改变时一次 `text_changed`；空 preedit 提交等同取消；
- Cancel：`cancel_composition` 丢弃 preedit，不改文本/历史/选区；
- **失焦统一提交**：`Blur` 调 `blur(true)`（只读时 `blur(false)` 取消）：提交活动 preedit（不丢用户已输入内容）、清理会话、断开连续键入合并；之后 `display()` 不再有 `composition`；
- 只读：Start/Update/Commit 被忽略（不开始组字）；已存在的会话在 Cancel/Blur 时丢弃/提交（只读时取消）；禁用：只做 `Blur` 清理（`blur(false)`），其余忽略；
- 组字期间输入法未消费的编辑键（字符/Space/退格/删除/粘贴/剪切/复制/撤销/重做）由内核忽略（接线消费、无变化）；这是「输入法未消费的键不触发业务快捷键」的最后一层兜底——`ImeDisposition::Consumed` 由 focus 层在分发入口处理。

### 2.5 指针与几何

`TextInputGeometry` 的设计原因：`TextLayout` 的 `LaidOutRun` 只有整段 run 宽度（`LineBox.runs` 无逐簇 x），指针命中、光标 x 与选区矩形都需要每簇推进。因此 `TextInputGeometry::new(layout, shaper)` 用**同一 `MeasureShaper`** 逐簇重算推进：对每行的每个 run 的 `segment_text(&run.text)` 簇，调用 `shaper.shape(ShapeRequest { text: 簇文本, family: run.family, weight: run.weight, size_dp: run.size })`，`advance = width + run.tracking`（与 `typography::layout_text` 的 `ClusterMetric.advance`、`adapter::text` 的 `pen_x += cluster.width_dp + tracking` 同一规则）；宽度非有限或为负按 0。簇的原文区间为 `run.start + cluster.start..run.start + cluster.end`；省略号 run 的簇标记 `ellipsis` 且来源区间取行尾锚点 `line.source_end`。`layout_with(shaper, catalog, theme, request)` 内部调 `typography::layout_text` 再 `new`；真实运行时传与排版同一份 `adapter::text::RecordedShaper` 留痕快照（`TextMeasure` 路径已经这样用），测试用 mock shaper。

- 行归属 `line_of(offset)`：优先取 `source_start == offset` 的行（软换行边界归下一行开头、空行归自身）；否则取包含该偏移的最后一行（硬换行前的偏移归上一行行尾）；
- `x_in_line`：行首/行尾取 `offset_x` / `offset_x + width`（省略号行行尾含省略号宽）；行内按簇边界取 x，簇右缘若紧邻下一簇则用下一簇 x；
- `caret(offset)` → `CaretGeometry { line, x, top, height, baseline: top + line.baseline }`（`rect()` 给出宽度 0 的矩形；空文本没有行盒时返回零矩形，绘制层用角色行高补光标高度）；
- `selection_rects(selection)`：逐行取选区与行内保留原文的交集；选区越过行尾（含换行/软换行边界）时该行延伸到行宽末端；行内没有保留文本但行（含换行）被选中（空行）给零宽段便于绘制层显示选中的换行；折叠选区为空；
- `offset_at(point)`：按 y 取所在可视行（首行之上取首行、末行之下取末行），x 按簇中点取最近边界；行尾之外取行尾（省略号行取被省略的原文末尾）；空行取行首；空文本返回 0；
- `move_vertical(offset, delta, goal_x)`：目标列 = `goal_x` 或当前光标 x；目标行 = 夹在 0..行数-1；到首/末行偏移不动、目标列保留；目标偏移 = `offset_at_x(target, 目标列)`，返回 `(目标偏移, 目标列)`。`TextInputController` 保存目标列；水平移动/编辑/鼠标点击清空目标列。

`TextInputController`：`goal_x: Option<f64>`、`drag_anchor: Option<usize>`；`reset()` 清空（失焦/重建失败/卸载）；`is_dragging()` 供运行时保持指针捕获。

指针：`pointer_down(state, controller, attributes, point, shift, host)` 在禁用时不消费；组字中先确认组字（只读时丢弃）再用新文本命中；`shift` 时 `set_selection(anchor_before, hit)`，否则 `set_caret(hit)`；随后 `drag_anchor = 当前选区 anchor`（拖动延伸的固定端）；`pointer_move` 仅在拖动中生效，把焦点扩展到最近边界（保持 anchor；若刚确认组字改了文本，anchor 取确认后的选区 anchor）；`pointer_up(controller) -> bool` 结束拖动（不激活、不改选区）。拖出控件/视口的追踪、双击选词/三击选行不在 v0 核心（pointer capture 由运行时负责，`pointer_move` 的越界坐标由几何夹取）。

### 2.6 滚入

直接用 `scroll::ScrollState::scroll_rect_into_view(Rect)`（`scroll` 已在 main）：接线层不自己算滚动量、不读视口；运行时通过 `TextInputHost::scroll_state()` 给配置好的滚动句柄（单行 `ScrollAxis::Horizontal`、多行纵向或按 TextArea 设计；视口/内容尺寸由运行时 `set_metrics`/`set_viewport`）。`complete()` 在消费且（文本/选区/preedit 变化）时用 `geometry.caret(display.caret).rect()` 调一次 `scroll_rect_into_view`，`TextInputApply.scrolled` 记录返回值（偏移是否改变）。滚动子系统合入前的预留接口已由 rebase 后的真实调用取代。

### 2.7 剪贴板抽象

crate 私有 `Clipboard` trait：`read_text(&mut self) -> Option<String>`、`write_text(&mut self, &str)`；`MemoryClipboard`（测试/运行时测试用）。生产实现由适配层包系统剪贴板（GPUI 剪贴板），本任务不接 OS 剪贴板。接线层只在复制/剪切时写、在粘贴时读；粘贴文本的归一化与撤销组由内核 `EditCommand::Paste`/`prepare_input` 完成（单行换行/制表符→空格，多行 CRLF/CR→LF）。

### 2.8 语义描述与 SetValue

`TextInputSemantics { role, value, selection, read_only, disabled, invalid, accepts_set_value }` + `ACTIONS = [SetValue, Focus]`；`semantics(state, attributes, invalid)` 只读内核文本/选区，不改变状态、不产生 live 播报。`role` 只区分 `Role::TextInput`/`Role::MultilineTextInput`；名称/标签/说明/错误关系由组件语义属性给出（不在描述里重复）。当前 `semantics` 模型没有选区字段：`selection` 作为平台桥接点暴露并记录在 README §10/§16 与本节。`apply_set_value(state, attributes, value, host)`：禁用/只读 → 未消费（拒绝）；否则 `replace_text_with_history(value)`（按单/多行归一化、取消组字、单个可撤销事务、清空重做栈），`text_changed` 为真时一次 on_change，相同文本为假。运行时把语义 `ActionValue::Text` 交给它并按结果发消息、在下一次语义快照体现新值。

语义附着属性：`TextInput<M>::semantic_id`/`labelled_by`/`described_by`/`error_message(impl Into<SemanticId>)` 写入 `TextInputNode` 的 `SemanticAttrs`（与 `Pressable`/`FocusScope` 同一约定；`described_by` 按调用顺序累积去重；`SemanticId` 非法字面量按 `From<&str>` 约定 panic、动态文本走 `SemanticId::new`）。`interaction::semantic_attrs_of(element)` 从内到外合并：外层 `Element::semantic_id`/`labelled_by`/`error_message` 覆盖、`described_by` 追加去重、`semantic_scope` 取或；`TextInputNode` 是该合并链的底层分支（本任务只给 `semantic_attrs_of` 添加该分支与 import，不改其它语义）。`semantics(state, attrs, invalid)` 与此处分开：前者是值/状态/动作描述，后者是节点相对 id 与关联关系；运行时合并两者建 `semantics::Node`。

### 2.9 未做与边界

- 不改 `adapter/`/`contract/`/`paint`：不做 GPUI 键盘/IME/剪贴板事件接入、不做光标/选区/preedit 绘制、不接 `ViewHost` 运行时与命令分发；
- 不改 `focus.rs`/`layout.rs`/`typography.rs` 既有语义；`interaction.rs` 只加 `semantic_attrs_of` 的 `TextInputNode` 分支、其 import 与文档一行（不改既有语义）；不新增公开模块（`text_input_wiring` 私有）；`lib.rs` 只加 `mod text_input_wiring;` 与 `pub use text_input::{TextInput, TextInputState};`；
- 不定义第二份 `SemanticId`：复用 `crate::semantics::SemanticId`（根重导出）与 `crate::interaction::SemanticAttrs`；
- `text_input.rs` 的 crate 内身份/绑定/显示快照与 `TextInputNode` 读取、以及 `text_input_wiring` 都还没有生产调用点：`text_input_wiring.rs` 模块级 `#![allow(dead_code)]`，`text_input.rs` 的 crate 内 impl/节点加 `#[allow(dead_code)]`；运行时（`m4-text-wiring` / `ViewHost`）接入后移除。
- 不做真实中文输入法（微软拼音等）人工验收、真实窗口冒烟与截图回归；内核既有 38 项测试与 `text_input*.rs` 集成测试保持不变。

## 3. 接口（crate 内运行时/适配层）

- 公开：`TextInputState::{single_line, multiline, is_multiline, text, set_text, replace_text_with_history}`；`TextInput<M>::{new, text_role, tone, placeholder, disabled, read_only, invalid, on_change, on_submit, on_focus, on_blur, semantic_id, labelled_by, described_by, error_message}` + `From<TextInput<M>> for Element<M>`。
- crate 内 `TextInputState`：`buffer_identity`、`same_buffer`、`bind_owner`、`unbind_owner`、`bound_owner`、`with_model`、`display`。
- `TextInputNode<M>`：`state`、`text_role`、`tone`、`placeholder`、`disabled`、`read_only`、`invalid`、`on_change_message`、`on_submit_message`、`on_focus_message`、`on_blur_message`、`semantic_attrs`（`Element::node().as_any().downcast_ref::<TextInputNode<M>>()`；`interaction::semantic_attrs_of` 识别该节点并读取其 `SemanticAttrs`）。
- `text_input_wiring`：`Clipboard`、`MemoryClipboard`、`TextInputAttributes { read_only, disabled }`、`TextInputHost { geometry, now, clipboard, scroll_state, page_lines }`、`TextInputController { new, reset, is_dragging, goal_x }`、`TextInputApply`、`TextInputDisplay`/`DisplayComposition`、`KeyIntent`/`map_key_event`、`apply_key`、`apply_ime`/`ImeEvent`、`pointer_down`/`pointer_move`/`pointer_up`、`apply_set_value`、`TextInputGeometry::{layout_with, new, layout, line_count, line_of, line_edge, caret, selection_rects, offset_at, offset_at_x, move_vertical}`、`CaretGeometry`/`SelectionRect`、`caret_geometry`/`selection_geometry`/`composition_geometry`、`TextInputSemantics`/`semantics`。

## 4. 测试与证据

- `text_input_wiring.rs` 内 21 项单元测试（`TestHost`：仓库真实 Light 主题 + 打包字体目录 + 固定规则 mock `MeasureShaper`（ASCII 8dp、空格 4dp、非 ASCII 16dp、行高 22/基线 16）+ 内存剪贴板 + 可控 `now`/`page_lines`/`ScrollState`）：
  - 几何：光标/命中（ASCII、中文、空行、末尾换行产生的空行）、选区逐行矩形（含空行零宽段、软换行边界）、上下行目标列与边界夹取；
  - 键映射全表（字符/中文/emoji/Space/退格/Delete/方向/Home/End/PageUp/PageDown/Enter/主修饰 A/C/V/X/Z/Z+Shift/Y/Backspace/Delete/方向/Home/End/段落、Alt/Tab/Esc/释放/控制字符/主修饰 Enter/Space/PageDown 的 Ignore）；
  - 应用：grapheme 级插入/退格/删除、Shift 扩展与收缩；单行 Enter 提交 vs 多行换行 vs 组字中 Enter；只读（选择/复制/提交允许，修改类全部拒绝且历史不变）；禁用（键/指针/IME/SetValue 全部未消费）；撤销/重做（停止 500ms 合并分组的两个撤销组、Ctrl+Y 与 Ctrl+Shift+Z）、单/多行粘贴归一化与空剪贴板；复制/剪切只写剪贴板且只有剪切改文本；上下行/Home/End/翻页/目标列/Shift 扩展；段落跳转与文首文尾；
  - 滚入：`ScrollState` 纵向 3 行在 44dp 视口里下移到行 2 只滚 22dp、回行 1 不再滚；单行横向 64dp 在 30dp 视口里 End 滚到 34dp、Home 滚回 0；
  - IME：preedit 更新不改已提交文本/选区/历史（显示快照与 preedit 光标、下划线/光标几何）；`Commit{text: Some}` 与 `{text: None}`；`Cancel` 不改文本/历史；`Blur` 提交并清理；选区替换 + 组字中 Backspace/字符/粘贴/撤销被忽略 + 组字中 Enter 只确认（单/多行）；只读拒绝组字与中途转只读的清理；撤销恢复被替换的选区文本；
  - 指针：按下/拖动/Shift 扩展/越界夹取/抬起/未拖动不消费/空行点击/只读允许/禁用拒绝；组字中点击先确认再定位；
  - 语义：角色/值/选区/状态/`accepts_set_value`/`ACTIONS`；`SetValue` 的单行 CRLF 归一化、重复文本不报变化、可撤销、只读/禁用拒绝、多行保留换行；
  - 句柄：克隆共享缓冲区、身份不同、绑定冲突/幂等/非持有者不能解除、共享内核状态、`replace_text_with_history` 可撤销、锁中毒恢复。
- 公开面集成（纯 CPU）：`tests/text_wiring_state.rs` 4 项（单/多行归一化、`replace_text_with_history` 规范化与整段替换、克隆共享与 `Send + Sync`、`text()` 快照）；`tests/text_wiring_primitive.rs` 6 项（TextField/TextArea 调用形状、默认/属性、消息类型只需 `Clone + 'static`、属性不改文本、`Element::diagnostic` 是唯一无效元素通道、语义 builder 接受 `&str`/`String`/`SemanticId` 并与外层 `Element` 语义附着叠加）；
- API 守卫：`api_surface.rs` 的 `STYLE_SURFACE_FILES` 加 `text_input.rs`（白名单加 `TextInput`/`TextInputState`/`TextInputModel`/`EditCommand`/`EditOutcome`/`Composition`/`Selection`/`Duration`/`Range`/`M`/`SemanticId`）、`expected_uses` 加 `pub use text_input::{TextInput, TextInputState};`、新增 `text_input_builder_exposes_only_semantic_controls` 与 `text_input_wiring_stays_crate_private`；`PUBLIC_FILES` 长度不变（18，`text_input.rs` 已在清单；`text_input_wiring.rs` 不入）；
- trybuild：`tests/compile_fail.rs` 新增 `fail_text_input_raw_style.rs`（6 个不存在的方法：`font_size`/`text_color`/`background`/`font_family`/`padding`/`max_length`）与 `pass_text_input_public_api.rs`；`.stderr` 已用 `TRYBUILD=overwrite` 生成并审阅（仅新文件，既有 `.stderr` 无变化）。

结果见 §6（最终 rebase 后的四项检查与计数）。

## 5. 与 adapter / 运行时（`gpui-scout` 的 `m4-text-wiring`）的交接

1. 适配层：把 GPUI 键盘事件归一化为 `focus::KeyEvent`（主修饰键、repeat、phase；IME 组字时先得到 `ImeDisposition`），把 IME 事件映射为 `ImeEvent`（组字开始/更新/提交/取消、失焦），实现 `text_input_wiring::Clipboard` 包系统纯文本剪贴板；这三者都是 crate 内接口，不需要公开新 API。
2. 运行时：每个挂载的 `TextInput` 节点持有 `TextInputController` + 实现 `TextInputHost` 的宿主（`geometry` 用当前显示文本 + 当帧排版与 `RecordedShaper` 快照构造 `TextInputGeometry`；`now` 用注入 `Clock`；`clipboard` 用适配层实现；`scroll_state` 为单行/多行配置好的 `ScrollState`；`page_lines` 给可见行数）。焦点 `TextInput` 目标的 `KeyCommand::TextInput(event)` → `apply_key`；IME 回调 → `apply_ime`；指针命中并按下/移动/抬起（含指针捕获）→ `pointer_*`；语义 `SetValue`（`ActionValue::Text`）→ `apply_set_value`；按 `TextInputApply` 发 `on_change`/`on_submit`，焦点变化发 `on_focus`/`on_blur`，`needs_relayout` 时重排并重建几何，`redraw()` 时重绘，`scrolled` 时刷新滚动条/裁剪内容；挂载时 `bind_owner` 并处理冲突、卸载时 `unbind_owner` 与 `controller.reset()`。
3. 绘制：用 `caret_geometry`/`selection_geometry`/`composition_geometry` 画光标、选区高亮、preedit 下划线（颜色 `color.selection.*` 与正文语义色，像素对齐在适配层）；`TextInputGeometry::layout()` 给占位/裁剪尺寸；占位文字由运行时在文本为空时排版 `placeholder`（不进值、不影响 on_change/语义值）。
4. 语义：运行时把 `semantics()` 映射为语义节点（角色、value、read_only/disabled/invalid 状态、`SetValue` 动作、bounds），名称/描述/错误关系由 M5 字段组件通过语义属性建立；`selection` 作为平台桥接点（当前语义模型无选区字段）。
5. 语义：运行时用 `interaction::semantic_attrs_of(element)` 读取 `TextInput` 的 `SemanticAttrs`（含外层 `Element` 语义附着）与 `semantics(state, attributes, invalid)` 的值/状态/动作描述，组成语义节点（相对 id 加作用域前缀、关系解析到 label/description/error 目标）；`SemanticId` 的非法字面量在 `From<&str>` 处按既有约定 panic，动态文本走 `SemanticId::new`；四个语义 builder 与 `TextInputNode::semantic_attrs` 已交付（见 §2.8）。

## 6. 分支、rebase 与最终检查

基线：从 main `e16f4c6`（含 `scroll` 模型）切出，功能提交 `4c96511`（12 文件，+4290/−20）。按新规同步 main 一律 `git rebase main`（不使用 `git merge main`），共六次：

1. **第一次 rebase 到 `75f5fe2`**（布局原语/`AccessibleName`、SVG）：冲突 `lib.rs`/`api_surface.rs`/`compile_fail.rs`/`README.md`，保留双方（`lib.rs`：`mod svg;` + `mod text_input_wiring;`；`compile_fail`：布局 3 个 fail + 布局 pass + 文本输入 fail/pass；`api_surface`：`STYLE_SURFACE_FILES` 4 项、白名单合并、`expected_uses` 合并、布局与文本输入守卫并存；`README`：「还没做」取 main 版并改文本输入措辞、§10 保留 main 条目并插内核改写与接线模型条目、模块地图/私有清单/命令速查合并、文本输入章由 §16 改 §17 并同步引用）。自测 fmt/clippy `-p gelv-ui`/lib 182/api_surface 11/text_wiring 4+5/trybuild 通过后 amend 为 `f872ea6`。
2. **第二次 rebase 到 `40b80c6`**（`m4-interaction`：`Pressable`/`FocusScope`/`SemanticId`/元素语义附着、以及 `runtime` §17 与 `interaction` §18）：再冲突 `lib.rs`/`api_surface.rs`/`compile_fail.rs`/`README.md`，保留双方（`lib.rs`：`pub use semantics::SemanticId;` 与 `pub use text_input::{TextInput, TextInputState};` 并存；`api_surface`：`STYLE_SURFACE_FILES` 5 项（box_model/interaction/layout/typography/text_input）、白名单合并 interaction 词表（`InteractionState`/`ToggleState`/`Role`/`SemanticId`/`Live`/`RovingFocus`/`Fn`/`static`）与文本输入词表、`expected_uses` 同时保留 runtime 与 text_input 行；`compile_fail`：保留 interaction/runtime/layout 的 fail/pass 与文本输入的 fail/pass；`README`：5 处冲突——模块地图用 main 最新的 interaction/semantics 行 + 本任务的 text_input 新行与 text_input_wiring 行，§10 保留 main 的元素树/runtime/尚未交付/状态层条目并改「尚未交付」措辞，§11 插入 `TextInputState`/`TextInput` 条目并在私有清单插 `text_input_wiring`，文本输入章由 §17 改 **§19** 并同步引用，main 的 §17 runtime 与 §18 interaction 保留）。另补回第一次解决时丢失的 `api_surface` 布局守卫测试（以 main `40b80c6` 为准）与本任务原提交的两个文本输入守卫测试（按本轮语义方法更新断言）。
3. **语义补齐**（rebase 后，独立提交）：`TextInput` 加 `attrs: SemanticAttrs` 与四个 builder（`semantic_id`/`labelled_by`/`described_by`/`error_message(impl Into<SemanticId>)`）；`TextInputNode` 加 `attrs` 与 `semantic_attrs()`；`From<TextInput<M>>` 搬运 `attrs`；`interaction::semantic_attrs_of` 加 `TextInputNode` 分支（+import、文档一行）；`text_input.rs` 新增单元测试 `semantic_attributes_of_text_input_merge_with_element_attachments`（默认值、四 builder、`described_by` 去重累积、外层 `Element` 附着覆盖/追加/作用域、禁用属性不影响附着）；`tests/text_wiring_primitive.rs` 新增语义调用形状测试（`&str`/`String`/`SemanticId` 与 `Element` 叠加）；`tests/ui/pass_text_input_public_api.rs` 加四个语义 builder；`api_surface` 的 `text_input_builder_exposes_only_semantic_controls` 期望集合加四个方法名；README §1/§3/§10/§11/§20 与本记录把「待 SemanticId」改为已交付。

4. **第三次 rebase 到 `7b21a0d`**（`m4-overlays-model` 浮层模型/公开原语与 docs/plan）：仅 `README.md` 两处冲突（§10：main 的 overlays 新条目 + API 守卫 + 文本输入内核/接线模型条目 + scroll/语义/元素/runtime/尚未交付；§18 interaction「余项」之后接本任务文本输入节），保留 main 的 overlays/runtime/interaction 内容与我们的文本输入条目；其余文件自动合并。

5. **第四次 rebase 到 `1a17dd6`**（`m4-scroll-primitive`：`ScrollArea`/`ScrollNode` 与 `scroll_wiring` 运行协议，README 新增 scroll §19）：冲突 `README.md`（4 处：§1 交付 bullet 取 main 内核/新 scroll + 本任务接线模型；§3 模块地图取本任务 text_input/text_input_wiring 新行 + main 新 scroll 行；§10 取 main 新 scroll 条目与其余 main 条目 + 本任务内核改写与接线模型，「尚未交付」把「文本编辑内核的接线」改为文本输入系统接线现状；§19/§20 两节并存，本任务文本输入章改为 **§20** 并同步引用）、`tests/api_surface.rs`（`pub use scroll::ScrollArea` 与 `pub use text_input::{TextInput, TextInputState}` 两行并存）、`tests/compile_fail.rs`（`pass_scroll_area_public_api` 与文本输入 fail/pass 并存）；第二提交 replay 时 `README.md` 再两处冲突（main 内核/scroll bullet + 语义补齐后的接线模型 bullet 取代旧版）。当时最终历史：`fc94952`（功能提交）+ `abea331`（语义补齐），父 `1a17dd6`。

6. **第五次 rebase 到 `c7f2c23`**（`m4-testing-extension`：`ViewSession`/`ViewGeometry`/`ViewCapture`/`InputStep` 与 testing 文档）：仅 `README.md` 冲突（§11 API 清单：main 新的 testing 条目与我们的 `TextInputState` 条目并存；第二提交 replay 时同一位置——取语义补齐后的 `TextInputState` 条目 + main 新 testing 条目）；`lib.rs`/`api_surface.rs`/`compile_fail.rs` 自动合并。当时最终历史：`074bea5`（功能提交）+ `6272719`（语义补齐），父 `c7f2c23`。

7. **第六次 rebase 到 `00e7ed4`**（`m4-uia`：语义树运行时 `semantics_runtime` 与 AccessKit/UIA 桥 `adapter/a11y`，README 新增 UIA §20）：冲突 `README.md`（「还没做」取 main 新段落并把「文本编辑内核的接线」改为文本输入系统接线现状；UIA §20 与本任务文本输入节并存，本任务章改为 **§21** 并同步引用（含内核条目「见下一条与 §21」与摘要 bullet）；第二提交 replay 时接线模型 bullet 用语义补齐版（§21）取代旧版，内核/接线条目取语义版）；其余文件自动合并。最终历史：`8b0c87f`（功能提交）+ `ed345fe`（语义补齐，HEAD，含本记录更新），父 `00e7ed4`。

最终分支：`task/m4-text-wiring-model`，父 `00e7ed4`，两条线性提交（`8b0c87f` 功能 + `ed345fe` 语义补齐 HEAD（含本记录更新））；`git diff main --stat` 只包含本任务文件（见提交报告）。审查通过后 `git merge --no-ff task/m4-text-wiring-model -m "merge: task/m4-text-wiring-model 文本输入接线模型（TextInputState/TextInput 与键/IME/指针/几何/语义）"`，清理 worktree、保留分支、不 push。

自测（rebase 与语义补齐后，worktree 根目录；按 lead 2026-12-27 节奏调整，全量 workspace 四项检查由 lead 成批合并后统一跑）：

- `cargo fmt --all -- --check`：通过；
- `cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings`：通过；
- `cargo test -p gelv-ui --lib --locked`：**262 项通过**（含 `text_input_wiring` 21 项、内核 38 项、新增语义属性 1 项与 main 既有测试（含 overlays/runtime/interaction/scroll/testing/uia 等））；
- `cargo test -p gelv-ui --test api_surface --locked`：**18 项通过**（含 `text_input_builder_exposes_only_semantic_controls`、`text_input_wiring_stays_crate_private`、布局/可访问名称、interaction、overlays 与 scroll 守卫）；
- `cargo test -p gelv-ui --test text_wiring_state --test text_wiring_primitive --locked`：**4 + 6 项通过**；
- `cargo test -p gelv-ui --test compile_fail --locked`：**通过**（1 项测试，含新增 fail 样例、带语义 builder 的 pass 样例与 main 的 overlays/runtime/interaction/layout/scroll/testing/uia 用例，约 267s；既有 `.stderr` 未改写，新增 fail 样例 `.stderr` 已生成并审阅）。

未在本任务重复跑：`cargo test --workspace --locked`、`cargo deny check`（无依赖改动；`Cargo.toml`/`Cargo.lock` 未改；按新节奏由 lead 统一跑）。

## 7. 遗留

1. `text_input_wiring` 与 `text_input.rs` 的 crate 内接口暂无生产调用方（`#[allow(dead_code)]`）；GPUI 键盘/IME/剪贴板事件接入、光标/选区/preedit 绘制、`ViewHost` 运行时命令分发、TextArea 内部滚动/行数配置与真实中文输入法人工验收属于 `m4-text-wiring`/运行时/适配层。
2. 当前 `semantics` 模型没有文本选区字段：`TextInputSemantics::selection` 是平台桥接点，待语义层扩展或在 UIA 桥中单独处理。
3. `TextInputNode` 的语义属性已写入 `SemanticAttrs` 且 `semantic_attrs_of` 可读取；运行时把 id/关系/值/状态/动作写入语义树由运行时任务完成；M5 `TextField`/`TextArea` 的字段框架组合（label/description/error 关系、清除按钮、`on_change` 无载荷读 `state.text()`）由组件层完成。
4. `interaction.rs` 的 `semantic_attrs_of` 分支是本任务对 interaction 的唯一改动（只读合并链底层）；若后续 interaction 任务重构该函数，应保留 `TextInputNode` 分支。
