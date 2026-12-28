# 2026-12-27 M5 批 3（组织与集合前半）：ListRow、Tabs/TabItem 与滚动/分隔重导出过程记录

## 任务与范围

- 任务：m5-batch3（task-65），分支 `task/m5-batch3`，worktree `D:/Project/Liyunian-worktrees/m5-batch3`，从 main `719604d`（含批 1、runtime interaction/image/scroll wiring、view-geometry）切出；交付前 `git rebase main` 到最新（本记录验证段注明最终 base）。
- 交付：`gelv/components/src/list_row.rs`（`ListRow<M>`）、`src/tabs.rs`（`TabItem<K, M>`/`Tabs<K, M>`）、`src/lib.rs`（模块与重导出 `ScrollArea`/`ScrollState`/`ScrollAxis`/`ScrollBarVisibility`/`ScrollAlign`/`VirtualListState`/`VirtualItemHeight`/`SplitPane`/`SplitDirection`/`SplitRatio`/`SplitState`；`SplitPane` 等批 1 已导出）、`Element<M>: Clone`（lead 2026-12-27 裁定授权，`gelv/ui/src/element.rs` + 文档）、`tests/component_api_samples.rs`（批 3 调用形状与错误表）、`tests/component_tokens.rs`（批 3 token）、`tests/api_surface.rs`（公开文件/样式面白名单/导出快照/README 清单）、`tests/component_behavior_batch3.rs`（真实窗口）、`tests/compile_fail.rs` + `tests/ui/{pass_batch3_public_api,fail_batch3_raw_style}.rs`、`gelv/components/README.md`、本记录、`gelv/ui/README.md`、`docs/design/liyunian-gelv/component-runtime.md` §2.1、`docs/notes/2026-12-26/2026-12-26-component-api-contract.md`（Element Clone 裁定表述）。
- 未改 `gelv_ui` 其它语义、`runtime.rs`/`adapter/*`/`testing`、其它 lane 文件、根清单、既有基线；未新增依赖。`VirtualList<K, M>` 组件壳不在本批（依赖运行时惰性实现/回收机制，另行任务）。

## Element<M>: Clone（lead 裁定的最小跨 lane 改动）

- 阻塞：`ListRow` 契约同时有 `leading/trailing(impl Into<Element<M>>)` 任意元素槽位与 `on_press(M)`；契约样例 §6.1 的邮件行同时使用 `.trailing(IconButton...)` 与 `.on_press(...)`。`Pressable::new` 内容闭包是 `Fn(InteractionState) -> Element<M> + 'static`，运行时会在基线构造、lowering 首次求值与每次公共交互状态快照变化（hover/pressed/selected/disabled…）时重新求值；`Element<M>` 原先不实现 `Clone`，任意槽位移入闭包后无法重建。
- 报告 lead 后获授权：`gelv/ui/src/element.rs` 增加 `impl<M: Clone + 'static> Clone for Element<M> { fn clone(&self) -> Self { Self { node: Rc::clone(&self.node) } } }`（内部本为 `Rc<dyn ElementNode<M>>`，克隆共享同一不可变节点、廉价、非深拷贝）。不改变 `validate`/节点协议/身份规则；同一节点克隆后可能出现在多处，运行时身份按 access 路径而非节点指针（本批未发现运行时按节点指针做身份）。
- 文档同步：`element.rs` 模块/结构/Clone 注释、`gelv/ui/README.md`（§1 摘要、模块表、§10 元素树条）、`docs/design/liyunian-gelv/component-runtime.md` §2.1（「不要求 Clone」→ 实现 Clone 共享节点，记录裁定）、`docs/notes/2026-12-26/2026-12-26-component-api-contract.md` §3.1 规则 1；`docs/notes/2026-12-27/2026-12-27-element-core.md` 等历史过程记录按 lead 指示不改历史，以本记录注明裁定。
- 守卫/样例：gelv-ui `api_surface`（element 模块公开项守卫只允许 `pub struct Element`，Clone impl 的 `fn clone` 不是 `pub fn`）与 `compile_fail` 通过；`fail_element_non_clone_message`（`M: Clone` 约束）不受影响。
- `ListRow` 的 `row_content` 在交互路径每次求值克隆捕获的 leading/trailing（`Element::clone`），静态路径直接消耗一次；状态变化时槽位不丢失。

## ListRow<M>

- 签名按契约 §5.3：`new(title: impl Into<String>)`、`leading(impl Into<Element<M>>)`、`description(impl Into<String>)`、`meta(impl Into<String>>)`、`trailing(impl Into<Element<M>>)`、`selected(bool)`（默认 false）、`disabled(bool)`、`fixed_height(Token<Length>)`、`on_press(M)`；`Into<Element<M>>`。
- 校验：标题空/仅空白 → `Element::diagnostic("ListRow 标题不能为空（可访问名称来源）")`（先于任何槽位/交互构建）。
- 布局：`Frame::row` 宽 `Fill(1)`、`min_height = space.8`（48dp）、`padding_x = space.4`（12dp）、`padding_y = space.3`（8dp）、`gap = space.3`（8dp）、圆角 `radius.2`（4dp）；`fixed_height(token)` 覆盖高度（`SizeRule::fixed`）。子项顺序：leading? → 文本列 `VStack`（`width Fill(1)`、`gap space.1`；title `Text::body` + description? `Text::caption`）→ meta?（`Text::caption`）→ trailing?。**文本列以 Fill(1) 吃掉剩余水平空间，等价于在文本列之后放 Spacer 把 meta/trailing 推到行尾**，同时让 title/description/meta 在有限宽度里单行省略（`wrap(NoWrap).max_lines(1).overflow(Ellipsis)`）；纯文本 tone：title Primary、description/meta Secondary、disabled 一律 Disabled。
- 有 `on_press`：整行 `Pressable`（role `ListItem`、名称=标题、`selected`、`disabled`、`focus_radius = radius.2`、`on_press(message)`）；Enter 立即激活、Space 释放激活（`FocusRole::ListItem` 由 gelv_ui 焦点模型决定）、指针单击激活；disabled 不激活/不聚焦/不发消息。基础表面 `color.bg.surface`，hover/pressed/selected/disabled 由运行时 Pressable 状态层按权重叠画（组件内容闭包不重复换 token；selected 用共享 `color.state.selected` 层）。
- 无 `on_press`：静态 `Frame` 行（非交互），`selected(true)` 直接以 `color.state.selected` 作行背景（叠在父表面/canvas）、`disabled` 只影响文字 tone；**无 hover/pressed 反馈、无消息、不建立 `ListItem` 语义**（title 等 `Text` 仍进入语义树）。缺口原因：`gelv_ui` 没有给任意 `Element` 附非交互角色/状态的公开 API，且无 `Pressable` 就没有承载 selected 的状态层；待原语提供非交互语义角色或 `VirtualList` 宿主补集合语义。
- 行内 `IconButton`（trailing）是嵌套 `Pressable`：运行时命中路径取最近（最深）目标，点击只触发 IconButton 消息，不触发行 `on_press`（真实窗口断言）。
- 未做：列表 roving 托管（`VirtualList` 宿主）——行本身独立时是 Tab 停靠点；行内 leading/trailing 可交互元素各自是焦点目标。

## Tabs<K, M> / TabItem<K, M>

- 签名按契约 §5.3：`TabItem::new(key: K, label: impl Into<String>)`、`icon(IconName)`、`disabled(bool)`、`panel(impl Into<Element<M>>)`；`Tabs::new(selected: K, tabs: impl IntoIterator<Item = TabItem<K, M>>)`、`label(impl Into<AccessibleName>)`、`size(ControlSize)`（默认 Md）、`width(SizeRule)`/`height(SizeRule)`（默认 `Fill(1)`）、`on_change(impl Fn(K) -> M + 'static)`；`Into<Element<M>>`。
- 静态校验顺序与精确文本（契约错误表可读诊断；`K: Clone + Eq` 无 `Debug`/`Display`，因此重复/缺失消息不含 key 值，已记录）：空 tabs → `Tabs 至少需要一个标签`；任一 `TabItem` 空/仅空白 label → `TabItem 标签不能为空（可访问名称来源）`；重复 key → `Tabs 标签 key 重复`；selected key 不在集合 → `Tabs 选中 key 不在标签集合`；选中标签缺面板 → `Tabs 选中标签缺少面板`（未选标签可缺面板——其面板不挂载）。空 key 的通用检测对 `K: Clone + Eq` 不可行（契约 `Tabs 标签 key 为空`），未做，记录为缺口。
- 只挂载选中标签的面板：`Tabs::into` 在构建标签条前把选中标签的 `panel` 取出、其余 `TabItem.panel` 随迭代丢弃——未选面板不进元素树、不占布局、不绑定句柄、不命中；面板内 `Pressable` 不注册（真实窗口断言：点击面板区域只产生当前选中面板的消息）。
- 布局：根 `VStack`（width/height 缺省 `Fill(1)`、`gap = space.3`（8dp））子项 = 标签条 + 选中面板；标签条 `HStack`（width `Fill(1)`、`gap = space.1`（2dp）、align Center）内每个标签 `Pressable` 内容为列（高度 `size.control.*`、宽 Hug、align Center）：标签行（`height Fill(1)`、`padding_x = space.3`（8dp）、`gap = space.2`（4dp）、justify/align Center；可选装饰 `IconGlyph` 尺寸 `ControlSize::icon_size()`、tone 随状态、`decorative(true)`；`Text::label` 单行省略）+ 底部选中指示线（固定 `space.7`×`border.2` = 32×2dp、列内水平居中；选中铺 `color.accent.default`，未选保留 2dp 槽位不铺色）。**决定：标签内容宽（Hug）、指示线固定 32dp 居中短线**——原语 `Frame` 的 Hug 容器里跨轴 Fill 子项会按父可用宽度解析（会把标签撑满整行），所以不做全宽指示线/等宽标签；该视觉在内容宽标签下稳定且不依赖 Text 宽度。
- 语义/状态：标签 `Pressable` role `Tab`、名称=label、`selected = key==selected`、disabled、`focus_radius = radius.3`；tone：disabled → Disabled，选中 → Primary，其余 → Secondary；标签无基础表面（内容闭包直接按 `InteractionState` 选 `state.hover`/`state.pressed`，运行时不叠层——与 quiet 变体同一口径）。
- 键盘/roving：标签条包 `FocusScope`（role `TabList`、可选名称=label；`RovingFocus::new(Horizontal, FollowFocus).home_end(true)`；默认 wrap true）。Tab 进入 roving 组落在选中标签（`Pressable.selected(true)` 是组内初始落点）；左右方向键在启用标签间移动并自动激活（运行时 `RovingSelect` → 激活入口 → 标签的 `on_press_with`）、Home/End 到首尾、首尾环绕、禁用标签跳过且不可聚焦；选中标签与禁用标签不挂激活消息（选中标签无 `on_press_with`，激活不产生消息）；`on_change` 只在激活另一个启用标签时恰好一次。指针点击未选启用标签经 `Pressable` 激活一次；点击选中/禁用标签不发消息。
- 语义关系：根 `VStack` 用 `Element::semantic_scope()` 开作用域（保证多个 Tabs 实例并存时相对 id 不冲突）；标签 `semantic_id("tab-N")`（N=声明下标），选中标签 `controls("panel-N")`；面板 `FocusScope` role `TabPanel`、`semantic_id("panel-N")`；**不设 `panel.labelled_by(tab-N)`**：runtime-uia 合入后 `semantics_runtime` 校验关系目标类型，`labelled_by`/`described_by`/`error_message` 只能指向静态文本（`Text`/`Heading`），而标签是 `tab` 节点，会报「语义关系目标类型不符」（实测 `window/group-1/panel-0` labelled_by → `window/group-1/tab-0` 是 tab）。保留 `selected tab.controls(panel-N)`（`controls` 须指向非静态文本节点，`TabPanel` 合法）；反向 tab ↔ panel 关联记录为缺口。`ViewSession::capture().semantics` 当前为 `None`（语义快照接点未填），行为测试不读语义快照；UIA 桥接由运行时/语义任务消费。
- `TabItem` 的 `icon` 使用 `IconGlyph`（装饰）：当前 main 上 `IconGlyph` 仍降为图标槽尺寸的空白盒（实际图标绘制未合入 view；本批未改 runtime/绘制），行为测试只验证标签高度/指示线/面板几何与像素，不核对图标墨迹——记录为既有缺口。

## 重导出与公开面

- `gelv_components` 根新增重导出：`ScrollArea`、`ScrollState`、`ScrollAxis`、`ScrollBarVisibility`、`ScrollAlign`、`VirtualListState`、`VirtualItemHeight`（`SplitPane`/`SplitDirection`/`SplitRatio`/`SplitState` 批 1 已有）。与 `gelv_ui` 是同一类型（api_samples 做同类型赋值断言）。未重导出 `Frame`/`RovingFocus` 等原语内部配置名（组件展开用；`Frame` 由 `gelv_ui::Frame` 提供）。
- `tests/api_surface.rs`：`PUBLIC_FILES` 10 项（+list_row.rs、tabs.rs）；`STYLE_SURFACE_FILES` 8 项（+两者）；导出名字快照新增 10 个（ListRow、TabItem、Tabs、ScrollAlign、ScrollArea、ScrollAxis、ScrollBarVisibility、ScrollState、VirtualItemHeight、VirtualListState）；样式面白名单补 `K`/`Fn`/`TabItem`/`static`（泛型 key、回调、'static）；README 清单/源文件存在性检查同步。
- 公开 API 守卫结果：`public_signatures_never_expose_bare_style_values`、`public_code_never_mentions_backend_types`、导出快照全过。

## 测试与验证

- 最终 base：`git rebase main` 到 main `efb73bb`（含批 1/批 2、runtime interaction/image/scroll wiring、view-geometry、overlays B、runtime-uia 语义树）；与批 2 在 `gelv/components` 共用文件（lib.rs/README/api_surface/component_api_samples/component_tokens/compile_fail）冲突按双方保留合并（导出名字快照并集 54 个；`PUBLIC_FILES` 16、`STYLE_SURFACE_FILES` 13；批 2/批 3 样例与命令并存）。
- runtime-uia 合入后的语义关系修正：`semantics_runtime` 在挂载/捕获时解析并校验语义关系（`labelled_by`/`described_by`/`error_message` 只能指向静态文本 `Text`/`Heading`，`controls` 须指向非静态文本；缺失/自指/类型不符是可读 `UiError`）。Tabs 原先 `panel.labelled_by(tab-N)` 在真实窗口捕获时报「语义关系目标类型不符：节点 `window/group-1/panel-0` 的 labelled_by 需指向静态文本节点（Text/Heading），而 `window/group-1/tab-0` 是 tab」；已移除该反向关系，保留选中标签 `controls(panel-N)`（TabPanel 为非静态文本节点，合法），根 `semantic_scope` 与 `tab-N`/`panel-N` id 保留；反向 tab ↔ panel 关联记录为缺口。`component_behavior_batch3` 重新通过（35s）。
- `cargo fmt --all -- --check`：通过。
- `cargo clippy -p gelv-components -p gelv-ui --all-targets --all-features --locked -- -D warnings`：通过（exit 0）。
- gelv-components：`--lib` 10 passed（批 1/批 2/批 3 模块单测）；`component_api_samples` 8 passed（批 1/2/3 调用形状与错误表）；`component_tokens` 6 passed（含批 3 token 测试）；`api_surface` 5 passed；`compile_fail` 1 passed（trybuild 7 样例：批 1 2 fail + 1 pass、批 2 1 fail + 1 pass、批 3 1 fail + 1 pass，约 71s）；`component_behavior_batch3` 1 passed（真实窗口，约 39s）。行为测试断言内容见文件头与上文（ListRow 像素/交互/键盘、Tabs 点击/面板像素/roving 自动激活/跳过禁用/环绕/Home/End/Md/Sm 几何与指示线像素、trailing IconButton 只发自身消息）。
- gelv-ui（Element Clone 相关）：`--lib` 317 passed（含 `element::tests`）；`api_surface` 20 passed；`compile_fail` 1 passed（约 194s）。未新增/修改 `tests/ui` 样例：Clone 不新增公开方法名/类型，`element_module_exports_only_element_and_keeps_node_protocol_crate_private` 守卫仍通过（Clone impl 的 `fn clone` 非 `pub fn`），`fail_element_non_clone_message`（`M: Clone` 约束）不受影响。
- 未跑全量 workspace/deny 与其它 lane 的真实窗口测试（按 lead 要求不全量）；批 2 的 `component_behavior_batch2` 未重跑（其代码未改，API 列表并集后 `cargo check --all-targets` 通过）。
## 决定、遗留与后续

- ListRow 无 `on_press` 的语义：静态 Frame + title Text；不建 ListItem 语义（缺口，见上）。
- ListRow 选中视觉：可交互行走运行时状态层（基础 `bg.surface` + selected 层）；静态行铺 `state.selected`（叠父表面/canvas）。
- Tabs：标签内容宽 + 32dp 居中指示线 + `space.1` 标签间距；标签条与面板间距 `space.3`；标签高度=ControlSize token；自动激活 FollowFocus；选中/禁用不挂激活消息；只挂选中面板；`semantic_scope` 根 + tab/panel 相对 id 关系；错误文本不含 key 值（K 无 Debug 约束）。
- 遗留：`VirtualList<K, M>` 组件壳（另行任务）；`Tabs` 超多标签水平滚动；`Tabs` 空 key 通用校验；`ListRow` 非交互 ListItem 语义/selected 语义；`IconGlyph` 实际绘制（main 既有缺口，标签图标仅槽位布局）；语义快照/`TabPanel` 关系在 `ViewSession` 不可读（平台桥由语义/UIA 任务）；`InputScript::key` 只发 KeyDown，ListRow 的 Space「释放激活」由 gelv_ui 焦点/交互模型测试覆盖（与批 1 同口径）；`VirtualList` 中的行 roving 托管未接。
- 后续 M5 批 3 另一任务可做 `VirtualList<K, M>` 壳（消费 `VirtualListState`/`virtual_list_geometry`/`realization_delta`），并补 ListRow 在列表内的 roving/集合语义（需要运行时惰性实现接点）。
