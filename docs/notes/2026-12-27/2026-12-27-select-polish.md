# Select/Listbox 收尾记录（select-polish：初始活动项、Up/Down 展开步进、悬停活动项、typeahead 清空、虚拟列表、容器焦点环、集合语义、标签聚焦）

- 日期：2026-12-27；任务：Select/Listbox 收尾（docs-guard 遗留清单第 1 项）；owner lane select-polish；分支 `task/m5-select-polish`，worktree `D:/Project/Liyunian-worktrees/m5-select-polish`，基于 integrate `dbe00cf`（含 scripts/dev 退出码修复）切出。
- 写作用域：`gelv/ui/src/{focus.rs,interaction.rs,virtual_list.rs,runtime.rs}`、`gelv/components/src/{select.rs,field.rs,radio_group.rs,text_field.rs,text_area.rs}`、`gelv/ui/tests/focus_keyboard.rs`、`gelv/components/tests/{component_behavior_select.rs,component_behavior_select_virtual.rs}`、设计文档 `listbox.md`/`kernel-components.md`/`field-framework.md`/`focus-keyboard.md`/`overlays.md`/`scrolling.md`/`component-runtime.md`、`gelv/components/README.md`、`docs/notes/2026-12-27/2026-12-27-docs-guard.md` 与本记录。未改 root Cargo/AGENTS/roadmap/todo、未新增依赖、未改既有基线。

## 1. 交付摘要

### 1.1 Select（`gelv/components/src/select.rs`）

- 触发控件：`Pressable(Role::ComboBox)`（`FocusRole::ComboBox`）保持 `expanded/required/read_only/disabled/invalid/value/labelled_by/described_by/error_message/focus_radius`，展开时追加 `controls("listbox")`（关闭的 Popup 内容按可见性隐藏出语义树，关系不能指向隐藏节点，所以关闭时不挂）；标签行改 `LabelFocus::NextControl`（无角色 `Pressable(focusable(false)).focus_next(true)`），点击只把焦点移到同容器内之后的触发控件（`Pointer` 来源、不打开、不产生消息）。
- 展开内容：`Popup(focus_content(true), dismiss_on_outside_press(true))` 内 `FocusScope(Role::ListBox, name=label, semantic_id("listbox"), roving(Vertical/OnConfirm/wrap/home_end/typeahead), trap(false), focus_ring(RADIUS_3))`，包一个宽 Fill 的 `Frame::column`：
  - `VirtualList::<String, M>`（key = 选项完整标签）：`auto_scope(false)`（作用域由 ListBox 承担）、`item_height(Fixed(size.token()))`、`height(SizeRule::Hug)`（按内容总高度夹到浮层安全区）、默认 overscan 4、`typeahead(|i| (!disabled).then(|| label))`、`selected_key` = 「选中且启用项，否则首个启用项」的标签、`reveal_initial_active(true)`。选项 `Pressable(Role::ListBoxOption)`（完整标签名称、`selected`=父层值、`disabled`、`focusable(!disabled)`、`focus_radius(radius.2)`），行宽 Fill、行高 `size.control.*`、固定 check 标记槽 + 单行省略标签；选中/悬停/按下/活动轮廓/禁用视觉沿用原规则。
  - 全部选项禁用时追加零尺寸无角色可聚焦 `Pressable` 焦点槽：列表没有活动项，Enter/Space 没有可提交目标，Esc/Tab 仍由浮层关闭协议处理（槽不建语义节点、不可见、不进 Tab 顺序）。
- 诊断口径保持不变（空标签/缺选项/空选项标签/重复值/重复标签），重复标签改为哈希分组 O(n) 收集后取最小 `(i, j)` 对，诊断文本与原双循环一致；重复值仍是 `V: PartialEq` 下的 O(n²) 检查（V 无 Hash 约束）。
- 提交/关闭协议保持单消息：异值且设 `on_change` 只发 `on_change(V)`（页面 `update` 同时把 `open` 置 false）；未设 `on_change` 或同值提交只发 `on_open_change(false)`；Esc/外部点击/触发按钮再次点击/Tab/Shift+Tab 由浮层运行时各发一次 `on_open_change(false)`。
- 滚动/重建策略：每次构建新建 `VirtualListState`（内含共享 `ScrollState`）；页面重建或重开时从选中项（否则首个启用项）重新开始并滚入视野；打开期间滚动/键盘/悬停不重建页面所以活动项与滚动保持；未新增页面句柄/公开 Select 状态类型。

### 1.2 gelv_ui 原语与运行时扩展

- `focus.rs`：新增 `FocusRole::ComboBox`（Enter/Space 激活规则同 Button）与关闭态 Plain ArrowUp/ArrowDown 的 `KeyCommand::Expand { target, step: ExpandStep::{Previous,Next} }`（重复按键不重复产生命令）；`TypeaheadBuffer` 内部可见供运行时虚拟列表复用；提取 `typeahead_match_labels(&[&str], current, buffer)` 供虚拟列表按逻辑索引标签做同一匹配算法。
- `interaction.rs`：`Pressable::focus_next(bool)`（激活时把焦点移到同一容器父前缀内之后的下一个启用可聚焦目标，`Pointer` 来源）；`FocusScope::focus_ring(Token<Length>)`（域内焦点可见时在容器边缘画焦点环，域内聚焦成员不再重复画环）。
- `virtual_list.rs`：`VirtualList` 新增 `.auto_scope(bool)`（默认 true；false 时不自动包 `FocusScope(Role::List)`）、`.typeahead(impl Fn(usize) -> Option<String> + 'static)`（惰性可见标签来源：`Some` 可匹配、`None` 禁用/跳过）、`.reveal_initial_active(bool)`（`selected_key` 初始活动项在首帧最小滚入视野）；`VirtualListLayout::measure` 支持 `height(Hug)`（返回内容总高度夹到可用高度，VirtualList 高度得以按内容收缩）；内核 trait 增 `active_id/has_labels/label_at/typeahead_match` 并把 `layout_snapshot` 带上总高度；`set_active_index` 记录上次初始活动项避免每帧重复 reveal。
- `runtime.rs`：
  - 浮层内容（Popup/Modal 内容树）支持 `VirtualList`：lowering 不再拒绝，身份键与 `eval_walk` 同规则带 `overlay:<key>` 前缀；`layout_overlay_contents` 在内容 laid 树里做虚拟列表 `finish_layout` 并回传 virtual_reeval；浮层内容 ScrollArea/滚动帧/几何/语义走既有 overlay 管线。
  - 初始焦点：`overlay_focus_hint` 优先取含虚拟列表的浮层内容里该列表当前活动项的行根目标（`kernel.active_id()`，校验 `entry.tree == key`），否则退回内容里 lowering 顺序最前的启用可聚焦目标；非虚拟 roving 不变。
  - 关闭态 Up/Down：`KeyCommand::Expand` 先激活触发控件（发打开请求消息）并记录 `pending_expand = (FocusId, ExpandStep)`；任何新按键/指针按下作废旧记录；`evaluate_live` 开头 `apply_pending_expand` 在浮层已 Opening/Open 时于虚拟列表内核里步进一个可进入项（跳过 `label_at == None`、按该内容内 `Role::ListBox` 作用域的 roving wrap 环绕）、`reveal_active` + `request_focus`。
  - 虚拟列表键盘：`handle_virtual_list_key` 读取聚焦目标所在作用域的 `Role::ListBox`/roving wrap；Listbox 内 PageUp/PageDown 不绑定（返回 None）；带标签来源时跨全量逻辑项跳过禁用项、按 wrap 环绕；默认 VirtualList 仍 clamp 首尾/跳过已实现禁用行。
  - 虚拟列表 typeahead：`handle_key_with` 在焦点模型前拦截聚焦于带标签来源列表项时的字符键 → `handle_virtual_list_typeahead`（RuntimeCore 共享 `virtual_typeahead` 缓冲，1 秒窗口、忽略大小写前缀、同字符循环、禁用跳过、环绕、只移动不提交、最小滚入并请求落焦点）。非字符键/指针按下清空；浮层打开/关闭/再次打开转变由 `sync_overlay_transitions`（比较宿主 Opening/Open 键集合）同时清空 `KeyDispatcher::reset_typeahead()` 与虚拟 typeahead 缓冲。
  - 指针：`Role::ListBox` roving 作用域内的启用成员悬停时把焦点以 `Keyboard` 来源移到悬停项（活动项持久、指针移出保留）；指针按下对 Listbox 成员的 `FocusRequest` 也用 `Keyboard` 来源（保持活动轮廓与容器焦点环）；禁用项/留白/滚动条不改变活动项。
  - 容器焦点环：`focused_scope_ring` 在基础场景与浮层内容场景按聚焦目标的 `FocusScope` 链找最近配置 `focus_ring` 的活动作用域，画在作用域 border box 上（窗口级/内容局部后由适配层平移）；聚焦成员自身不再画环。
  - 集合语义：`semantic_frame` 把虚拟列表容器 `Collection::container(total)` 落到最近的活动 `FocusScope` 语义节点（默认自动作用域的 List 或 Select 的 ListBox；`auto_scope(false)` 也正确），实现项 `Collection::item(total, index)`；浮层内容里的键经 `semantic_origin_for_runtime_key` 映射回元素身份路径。
  - 激活：`activate_target_key` 读 `Pressable::focus_next()`，激活后把焦点移到同一容器父前缀内之后的下一个启用可聚焦目标（不跨容器、不产生消息）。

### 1.3 field 框架

- `field.rs` 新增 `LabelFocus::{None, TextInput(TextInputState), NextControl}`，`field_root`/`label_row` 接收它；TextField/TextArea 用 `TextInput`（`focus_text_input`），Select 用 `NextControl`（`focus_next(true)`），RadioGroup 用 `None`。

## 2. 测试

- 纯 CPU：`gelv/ui/tests/focus_keyboard.rs` 新增 `combobox_role_enter_activates_and_arrows_emit_expand_step`（Enter 仍是 Activate；ArrowDown/Up → Expand Next/Previous；重复按键不重复；普通 Button 不产生 Expand）。
- 真实窗口（`ViewSession`，ReducedMotion，ManualClock，静默离屏窗口）：
  - `gelv/components/tests/component_behavior_select.rs`：关闭态语义（ComboBox expanded=false/value/无 ListBox/无 controls/无选项）；Tab 到触发控件、Enter 打开（open:true 一次、expanded=true、controls 指向 ListBox、ListBox 名称=标签、Collection::container(5)、选项名称/selected/disabled/Collection 序号、初始活动项=选中且启用项 每年）；方向键/Home/End 跳过禁用、环绕、PageDown 不移动、活动不提交、选中项不变；typeahead 中文标签/同字符循环/连续前缀/1 秒超时/非字符键清空/无匹配/禁用跳过/不提交；Esc 取消（open:false 一次、值不变、焦点归还、重开活动项回到选中项）；同值 Enter 只关闭（open:false 一次）；关闭态 ↓ 打开并前进到 从不、↑ 打开并后退（跳过禁用）到 每周、异值 Enter 只发一次 change:2（open:false 不追加）；typeahead 提交 change:5；Space 同值提交只发 open:false；悬停设为活动项、移出保留、点击每年提交 change:4；拖出取消不提交不关闭且活动项保留；外部点击/触发按钮再次点击/Tab/Shift+Tab 各发一次 open:false 且焦点归还触发控件或继续到下一个/上一个 Tab 目标；点击字段标签聚焦触发控件且不打开不产生消息；全部禁用 Select（open-disabled:true、选项 disabled、无活动项、Collection::container(2)、Enter/Space/↓ 不提交不关闭、Esc/Tab 关闭并归还/继续焦点）。
  - `gelv/components/tests/component_behavior_select_virtual.rs`：10,000 项 Select（标签 `item00000..item09999`，初始值 5000）；关闭态不实现选项；Tab+Enter 打开后初始活动项=选中项 `item05000`、已实现并滚入 ListBox bounds 内、ListBox Collection::container(10_000)、实现项 Collection::item(10_000, 逻辑索引)、实现项数 8..=80、语义树节点 < 400；悬停画布稳定帧仍惰性；End 到 `item09999`（实现末尾窗口、旧 `item05000` 回收）、Home 回 `item00000`、↓/↑；多字符 typeahead `item05000` 跳转；同值 Enter 只发 open:false 且关闭态不实现选项；重开从选中项 5000 开始；End+Enter 异值提交 change:9999 一次且焦点归还；重开活动项=新选中项 9999、selected 状态正确。

## 3. 决定与保留边界

1. **虚拟化方案**：Select 列表统一使用 `VirtualList`（不论选项数），通过 `auto_scope(false)` 把作用域交给 `FocusScope(Role::ListBox)`；行高固定 `size.control.*`、列表高 `Hug` 按内容高度并受浮层安全区约束；列表宽度由浮层视口约束（内容最大宽 Fill），不随标签宽度收缩（v0 沿用）。
2. **活动项/焦点的表达**：沿用现有架构——活动项是虚拟列表活动项（也是聚焦的选项目标），语义树把它作为焦点节点暴露；列表容器焦点环由 `FocusScope::focus_ring` 画在容器边缘，活动项另有 `accent.default` 轮廓。设计里“实际焦点停在列表容器”的容器焦点目标未单独引入。
3. **全部禁用列表**：零尺寸无角色焦点槽承接焦点；语义树 `focus` 为 `None`（槽不建节点），Esc/Tab 关闭仍正常；这是对“无活动项时 Esc/Tab 仍关闭”的最小实现，记录为实现边界。
4. **关闭态 Up/Down**：`FocusRole::ComboBox` + `KeyCommand::Expand` + `pending_expand` 在打开后下一帧于虚拟列表里步进；打开请求仍只由触发控件激活发 `on_open_change(true)`；重复按键不重复展开。
5. **单消息提交协议**保持：异值只发 `on_change(V)`（页面同时关闭）；同值/无 on_change 发 `on_open_change(false)`。测试按此口径。
6. **`controls("listbox")` 仅展开时**：语义关系不能指向隐藏节点（关闭 Popup 内容按 `overlay_visibility` 隐藏出语义树），关闭态不挂悬空关系。
7. **ScrollState/VirtualListState 重置策略**：每次构建新建；页面重建/重开从选中项（否则首个启用项）重新开始并滚入视野；打开期间交互不重建页面保持状态。未新增 Select 状态句柄。
8. **typeahead 缓冲**：虚拟列表与 `KeyDispatcher` 各自缓冲，浮层 Opening/Open 键集合变化（打开/关闭/重开）时同时清空；非字符键/指针按下清空；1 秒窗口用注入时钟。
9. **标签点击**：`Pressable::focus_next` 在 lowering 顺序里找同一容器父前缀内的下一个启用可聚焦目标（不跨容器）；标签 `focusable(false)` 不进 Tab/语义；焦点来源 `Pointer`（不显示焦点环）。
10. **未在本任务做**：四主题/高对比/100–200% 缩放下的选中/活动/禁用/焦点环/省略号像素断言（容器焦点环像素与 10k 主题像素交给 lead 统一验收/后续像素任务）；Menu/Popover 触发者 `expanded`/`controls` 自动注入（docs-guard 第 2 项其余部分）；内容内 `SplitPane`；RadioGroup Collection；Toast 等其它遗留项。

## 4. 检查与验收证据

- `cargo fmt --all -- --check`、`cargo clippy -p gelv-ui -p gelv-components --all-targets --all-features --locked -- -D warnings`、`cargo check --locked`：见本任务回报（构建锁让位通知期间先完成代码/文档，按 lead 通知后补跑）。
- 真实窗口测试 `component_behavior_select` / `component_behavior_select_virtual`：见回报（lead 统一验证会复跑）。
- `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/check-docs.ps1 -RepoRoot D:/Project/Liyunian-worktrees/m5-select-polish`：PASS（26 设计文档、106 token key、78 gelv_ui 导出、80 gelv_components 导出、26 内核组件、270 链接）。

## 5. 文档同步

- 设计文档当前事实：`listbox.md`（§7 关系/§11 当前实现边界重写）、`kernel-components.md`（Select/VirtualList 构造/行为/边界/无障碍）、`field-framework.md`（Select 标签点击与 controls）、`focus-keyboard.md`（ComboBox Expand、focus_ring/focus_next、Select 键位）、`overlays.md`（Select controls、浮层内容内 VirtualList、Popup 初始焦点优先虚拟列表活动项）、`scrolling.md`（VirtualList 新构造/键盘 typeahead/悬停/集合/限制）、`component-runtime.md`（Pressable::focus_next、FocusScope::focus_ring、虚拟列表与浮层内容/集合、初始焦点）。
- `gelv/components/README.md`：批 4b Select 触发/Listbox/键盘指针 typeahead 行、决定与真实窗口测试，限制与后续接点中的 Select/VirtualList 段更新为当前事实。
- `docs/notes/2026-12-27/2026-12-27-docs-guard.md`：§3.1 增 Select/Listbox 收尾已关闭条目，§3.2 第 1 行标记已关闭，第 6 行去掉 Select 标签点击缺口。
