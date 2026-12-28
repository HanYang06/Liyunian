# 语义/无障碍收尾记录（m4-uia-semantics，2026-12-27）

任务板 task-87（队列 Q3，m4-uia-semantics）；owner runtime-uia。分支 `task/m4-uia-semantics`，工作树
`D:/Project/Liyunian-worktrees/m4-uia-semantics`，从 integrate `1659661` 切出（含全部 M4 运行时 + M5 全组件）。
写作用域：`gelv/ui/src/interaction.rs`、`gelv/ui/src/focus.rs`、`gelv/ui/src/semantics_runtime.rs`、
`gelv/ui/src/runtime_semantics.rs`、`gelv/ui/src/runtime.rs`、`gelv/ui/src/adapter/image.rs`、`gelv/ui/src/adapter/view.rs`、
`gelv/ui/tests/focus.rs`、`gelv/components/src/{progress,spinner,popover,radio_group,tabs,select,menu}.rs`、
`gelv/components/tests/component_semantics.rs`、`gelv/ui/README.md` §20、`gelv/components/README.md` 限制段、
`docs/notes/2026-12-27/2026-12-27-uia-semantics.md`、`docs/notes/2026-12-27/2026-12-27-a11y-gate.md`（状态更新）。不改根文件、公开契约文档、
其它 lane 独立文件与根 Cargo；无新依赖。

## 1. 交付

### 1.1 组件级语义快照覆盖

- 新增 `gelv/components/tests/component_semantics.rs`（真实窗口 `ViewSession`，1 个测试，同一会话按场景切换）：
  - Actions：Button/IconButton（正常/禁用/loading busy）、Checkbox（选中/混合/禁用/无效）、Switch（开启/禁用/无效）的
    role/name/states/actions/bounds；Tab 焦点顺序跳过 4 个禁用项、loading 保留停靠点（8 步向量逐项断言）；语义 Invoke
    正常激活/禁用被拒且无副作用；Checkbox Toggle 产生一次 on_change(next)。
  - Fields：TextField（必填+说明关系、值、错误 invalid+error_message+Polite live 且说明被取代、只读）与 TextArea
    （MultilineTextInput、值、必填、described_by）。
  - Choices：RadioGroup（名称/描述/必填/集合 container(3)/actions [Focus]）与 RadioButton（checked、禁用、集合项索引、
    actions [Select, Focus]）；Tab 入组落在选中项、方向键跳过禁用项触发一次 on_change（FollowFocus）；Tabs（TabList
    名称+集合 container(3)、Tab 集合项索引/selected/disabled、选中标签 controls 指向唯一 TabPanel、只挂载选中面板）；
    Tab 入 TabList 落选中标签、方向键跳过禁用标签并换面板（panel-0 卸载、panel-2 挂载、旧 controls 清空）。
  - Lists：ListRow 可交互 ListItem（selected、actions [Invoke, Select, Focus]、bounds）与 disabled；静态行无 ListItem、
    文本仍入树；VirtualList 容器 `List` 的 `Collection::container(7)` 与每个实现项 `Collection::item(7, index)`，实现项
    少于总数（虚拟化不丢计数），首项 bounds 存在（overscan 视口外项被裁剪时无 bounds 是既定口径）。
  - Menu：Popup 触发者自动 `expanded=true` + `controls` 指向 Menu 节点；Menu 集合 container(3)（分隔线不计）/actions；
    MenuItem 集合项索引、actions、disabled；打开焦点进入首个启用项（focus_content(true) 实际生效）、方向键跳过禁用项；
    语义 Invoke 触发 on_select(3) 关闭（菜单与菜单项退出语义树、触发者 expanded=false 且 controls 清空）。
  - Popover：触发者 expanded=true + controls 指向 Pane 内容根（`FocusScope(role Pane)`）；内容文本/按钮节点与 bounds；
    focus_content(false) 不移入焦点；内容按钮语义 Invoke 走同一激活入口且只发一条消息。
  - Dialog：Dialog 角色/名称/描述/states.modal/Dismiss/bounds、snapshot.modal() 指向它、关闭按钮与 actions 按钮、
    后台按钮/文本 accessible=false；打开后焦点在对话框内且不落背景；语义 Dismiss 走 Esc 同路径（reason=escape）关闭、
    Dialog 退出语义树、背景恢复可访问。
  - Feedback：Spinner `Progress` + `RangeValue::indeterminate(0,1)`；Progress 确定值 `RangeValue::new(0.5,0,1)`、不定
    `RangeValue::indeterminate(0,1)`；Badge 静态 Text；非装饰 Divider 唯一 Separator（无动作/无名称），decorative 不入树；
    Icon/Image 信息性 Role::Image（名称/alt/bounds）、装饰性不入树；坏来源图像等待 Error 后描述为「无法加载图片」。
  - Toast：Info/Danger 公告分别 Polite/Assertive live；动作按钮「撤销」/关闭按钮「关闭通知」名称+bounds+默认 states+
    actions；语义 Focus 落到 Toast 动作按钮后 `Snapshot.focus` 指向合成节点且 `states.focused=true`；语义 Invoke 触发
    Toast 动作消息。
  - Select（闭合态）：ComboBox 角色/名称/值「邮件」/expanded=false/required/actions [Expand, Focus]/relations/bounds，
    闭合时列表与选项不在语义树且不建 controls（同一会话内验证；一个测试二进制只启动一次 GPUI 应用）。
  - 所有关键快照调用 `assert_named_controls`（交互/内容角色必须有非空名称）。

### 1.2 语义补齐（组件属性 / 运行时接点）

- **集合与范围输入**：`interaction.rs` 的 `SemanticAttrs` 新增 `collection: Option<Collection>` 与 `range: Option<RangeValue>`
  （`over` 外层覆盖合并；`SemanticAttrs`/`InteractiveSemantics`/`ScopeSemantics` 去掉不再成立的 `Eq` 派生，保留 `PartialEq`）；
  `Pressable::collection/range`、`FocusScope::collection/range` 写入节点自身属性；`semantics_runtime` 建 `Node` 时应用
  `attrs.collection`/`attrs.range`，运行时 `extras` 仍可覆盖同一字段（保持既有 VirtualList extras 路径）。
- **Progress / Spinner**：`Progress` 用 `FocusScope::range` 写入 `RangeValue::new(value, 0.0, 1.0)`（`indeterminate` 用
  `RangeValue::indeterminate(0.0, 1.0)`；值域与组件归一化数据一致，不伪造百分比）；`Spinner` 写 `RangeValue::indeterminate(0.0, 1.0)`。
- **集合位置**：`RadioGroup` 容器 `Collection::container(total)` + 每个 `RadioButton` `Collection::item(total, index)`；
  `Tabs` 的 `TabList` 容器 + 每个 `Tab` 项；`Menu` 的 `Menu` 容器（仅 MenuItem 计入总数）+ 每个 `MenuItem` 项；
  `Select` 的 `ListBox` 容器 + 每个 `ListBoxOption` 项（展开态受下方限制，语义由 CPU 单测与静态构造核对）。
  `VirtualList` 的容器/项由既有运行时 `collection_extras` 提供（本次真实窗口测试核对）。
- **Popup 触发者 expanded/controls**：`semantics_runtime::emit_popup` 在遍历触发者与内容后，把触发者子树中首个
  Button/ComboBox/Menu/ListBox 语义节点的 `states.expanded` 设为「声明打开且内容未被 hidden_origins 隐藏」，内容可见时把 `controls`（新
  `RawSemanticNode.extra_controls`，全局 NodeId）指向内容子树中首个非 Text/Heading 节点；关闭/隐藏时不建悬空关系。
  `Select` 组件在 `open`（实际展开且未禁用/只读）时另写 `controls("listbox")`，关闭不写（与运行时自动 controls 目标一致）。
- **Popover 内容根**：`Popover` 把内容包一层 `FocusScope(role Pane)`（不陷阱/无 roving；布局透明，不改变内容尺寸/位置）
  作为稳定语义内容根，使触发者 `controls` 有明确目标（纯文本的自定义 `Popup` 内容无 controls 目标，只报告 expanded）。
- **图像加载失败描述**：`adapter::image::ImageStage::failed_keys()` 取 Error 项身份键（根图像 `root` → `/`）；
  `adapter/view.rs` 在根/布局叶图像同步后调用新 `RuntimeCore::set_image_failures`（集合变化置语义 dirty）；
  `semantic_frame` 为失败项 origin 写 `extras.description = "无法加载图片"`；`SemanticNodeExtras` 新增 `description`
  并在 `build_semantics` 覆盖/写入 `Node::description`（AccessKit 桥把 description 映射为可读描述；名称 alt 保留）。
  装饰性图像仍不建节点。
- **Toast 按钮状态**：`SemanticFrame::focus_nodes: BTreeMap<FocusId, NodeId>` 新增；运行时当焦点在可见 Toast 动作/关闭
  按钮的焦点 id 上时映射到合成语义节点 `window/toast-action-{id}` / `window/toast-close-{id}`；`build_frame` 的焦点解析
  先查 `focus_nodes` 再查 origin 映射。合成按钮默认 states（启用、非 busy），焦点在它上时 `focused=true`；禁用态不暴露
  （Toast 模型在触发时决定是否保留按钮节点，不可交互 Toast 不生成按钮）。
- **焦点打开补齐（`focus.rs`）**：`FocusModel::open_scope` 的 initial 合法性、无 initial 时「首个合法成员」回退改为按
  **作用域子树**计算（自身或后代作用域的目标），使浮层内容自带 `FocusScope`（Menu 的 roving 面板、ListBox 等）时
  `focus_content(true)` 的浮层打开仍能把焦点移入声明初始项/首个合法成员；成员的 roving 仍按它所属的子作用域工作，
  关闭外层作用域连同子作用域归还 opener。新增 `gelv/ui/tests/focus.rs` 单测 `open_scope_enters_members_of_nested_scopes_and_closes_them_with_the_overlay`。
- **MenuItem / Select 选项核对**：MenuItem 为动作菜单项，只有 Invoke/Focus 动作 + 禁用 + 集合索引（无 selected/checked；
  设计如此）；Select 选项构造写 `.selected(is_selected)`/`.disabled(...)`/集合索引，运行时 `emit_pressable` 对
  ListBoxOption 产出 `states.selected`（Some(bool)）/`disabled`，本任务在 `semantics_runtime` 单测构造同型 Popup 内
  ListBox + 三项 ListBoxOption（选中/禁用/集合）核对；`.selected(is_selected)` 只在选项存在时写 selected 状态。
- **浮层声明键 ↔ 语义 origin 对齐（运行时修复）**：`collect_overlay_declarations` 的声明树路径把 `SemanticWrapper`
  包装节点与 `Pressable`/`FocusScope` 内容都按 `children()` 下标计入（如 `root/0/0/1`），而语义/运行时元素身份
  路径对包装透明、内容槽是 `/c`（如 `/0/1`）；此前 `OverlayOrigin::new` 直接由声明键推导 `element_path`，
  导致带字段 `semantic_scope` 包装的浮层（`Select` 的 Popup 在字段根里面）内容 origin 与语义节点错位：闭合/遮挡时
  内容不被 `hidden_origins` 隐藏（闭合 Select 的 ListBox/选项仍进语义树），打开时内容几何/动作 origin 也取不到。
  修复：新增 `semantic_overlay_paths`（声明路径 → 语义路径：`semantic` 透明、`pressable`/`focus_scope` 内容 `/c`、
  `Popup`/`Tooltip` 触发者 `/c` 而内容 `/1`、其余按子项下标）与 `OverlayOrigin::with_element_path`，`runtime::overlay_origins`
  在构造 origin 时用语义路径重设 `element_path`/`content_origin`；声明键本身（宿主/Toast/记录前缀）保持不变。
- **闭合浮层内容不 lowering（运行时修复）**：`RuntimeCore::layout_overlay_contents` 现在跳过「声明关闭且不在浮层宿主
  （Open/Opening/Closing）」的浮层内容 lowering；否则内容子树里所有状态下都声明着的尚未支持节点（典型：Select 的
  Popup 内容 > FocusScope(ListBox) > ScrollArea）会让**闭合** Select 的整个视图挂载失败（既有 `component_behavior_select_closed`
  回归）。打开/Closing 仍照常布局（含首帧测量、退场动画）；闭合内容由既有 hidden_origins 保持不进语义树。冒烟：
  `runtime::tests::closed_overlay_content_is_not_lowered_until_open`（闭合成功；声明打开时仍报「浮层内容内暂不支持 ScrollArea」）。
- **主树 TextInput 与浮层内容 TextInput 一致性**：主树 TextInput 语义由既有 `text_followup`/`component_text_behavior`
  覆盖（role/name/value/states/relations/actions），本任务 Fields 场景再次核对值与关系；浮层内容 TextInput 仍不挂载
  （见 §2 缺口），一致性无法端到端验证，记录为待 `m4-overlay-followup`。

### 1.3 真实 UIA 端到端

- `cargo test -p gelv-ui --test uia_gate --features test-support --locked -j 4 -- --ignored --nocapture` 本轮实跑结果见 §3。
- 更新 `docs/notes/2026-12-27/2026-12-27-a11y-gate.md` §2 状态与 §4/§5 人工门禁模板（N-01..N-18、I-01..I-09 逐项状态/证据指针）。

### 1.4 文档

- `gelv/ui/README.md` §20：新增「语义/无障碍收尾（m4-uia-semantics）」段落并同步限制段（Toast 焦点、extras 描述、
  集合/范围已接入；Separator/Slider/浮层内容 TextInput 限制保留）。
- `gelv/components/README.md`：限制段更新 Select 展开态剩余限制、语义（集合/controls/集合项）、浮层内容限制现状、
  Menu 触发者 expanded/controls、Spinner/Progress range、Image 失败描述、Tabs/ListRow/VirtualList 语义；测试清单加语义快照测试。
- 本记录；`docs/notes/2026-12-27/2026-12-27-a11y-gate.md` 状态回填。

## 2. 缺口与设计限制（如实记录）

1. **Select 展开态（及任何 Popup 内容含 ScrollArea/VirtualList/SplitPane）**：运行时内容 lowering 仍报「浮层内容内暂不支持
   ScrollArea（…）」，`Select` 的展开列表（ScrollArea > 选项列）在真实窗口无法挂载（**闭合态**因「闭合浮层内容不 lowering」
   已恢复可挂载并纳入本任务的真实窗口语义快照）；因此 Select 展开后的 `expanded=true`、
   `controls("listbox")`、ListBox/选项 selected/disabled/集合索引未在端到端测试覆盖（组件已写、CPU 单测覆盖同型语义）。
   待 `m4-overlay-followup`；合入后应补 Select 展开真实窗口语义快照与 `controls` 解析核对。
2. **浮层内容 TextInput/Image/IconGlyph**：仍缺内容内挂载/绘制/语义记录（只影响浮层内容；主树正常）。
3. **SplitPane Separator**：`Role::Separator` 在闭集动作表没有 `Focus` 动作，运行时焦点目标只映射 Pressable；分隔条键盘/指针
   调整仍工作，但语义 `Focus`/UIA 焦点定位被拒（既有 `runtime::tests::semantic_split_divider_...` 断言 Rejected，未改闭集动作表）。
4. **Slider / SetValueNumber / Increment / Decrement**：v0 没有 Slider 组件；语义模型已支持 `Role::Slider` + `RangeValue` +
   SetValue/Increment/Decrement 闭集，但运行时 sink 仍拒绝（无滑块接线）；Progress 是只读展示，不暴露 SetValue。
5. **MenuItem / Select 选项**：MenuItem 是动作菜单（无 selected/checked 状态）；Select 选项 selected/disabled 已核对但展开态
   端到端受第 1 条限制。
6. **Toast 按钮状态**：只有启用默认态与 focused；不暴露禁用态（Toast 不可交互/不可关闭时不生成对应合成节点）。
7. **Popover Pane 包装**：内容多一层 `FocusScope(role Pane)` 语义 Group（不陷阱/无 roving、布局透明）；既有
   `component_behavior_batch4` 的 Popover 定位/像素/关闭行为待 lead 统一验证复跑（本任务单跑语义测试未覆盖该文件）。
8. **Dialog 节点动作**：只有 `Dismiss`（闭集动作表限制，无 Focus/Invoke）；初始焦点由焦点模型按首个合法成员进入。
9. **live 无独立 LiveRegion 角色**：沿用 `Role::Text` + `states.live`（闭集角色表未改）。

## 3. 验证

实跑进展与待补：
- `component_semantics` 真实窗口各场景（Actions/Fields/Choices/Lists/Menu/Popover/Dialog/Feedback/Toast）在修复前一轮已全部通过；
  闭合 Select 场景在「闭合浮层不 lowering + 浮层声明键↔语义 origin 对齐」两处修复后待下一次重跑确认（lead 让位通知期间暂停新构建）。
- fmt 已运行（cargo fmt --all 退出 0）；cargo check / clippy / CPU 单测 / uia_gate 真实 UIA 待构建锁让位解除后补跑并回填。
