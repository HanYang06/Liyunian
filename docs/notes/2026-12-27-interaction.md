# 交互原语与元素语义附着实现记录（2026-12-27）

任务：M4 交互原语与元素语义附着（task-43，Timeline tree=tree-d6410adbbe657be9，tasks=m4-interaction）。分支 `task/m4-interaction`，工作树 `D:/Project/Liyunian-worktrees/m4-interaction`，从 main `d4dcfc2`（focus 模型合入后的 main）切出；提交后 main 先后前进到 `e16f4c6`（合入 task/m4-scroll）、`59cf4ef`（合入 task/m4-svg）、`75f5fe2`（合入 task/m4-layout）与 `399502a`（合入 task/m4-host-runtime），按分支治理新规用 `git rebase main`（不 merge）四次整理为线性分支：最终为 `0aba76b`（功能/测试/守卫/文档）+ `6dd8de8`（README §18 与记录）+ `34fddee`（记录）+ `ab5726a`（STYLE_SURFACE_FILES 格式化）+ `7ccb712`（记录）+ 记录更新提交，全部线性在 main `399502a` 之上，无 merge 节点。写作用域：新增 `gelv/ui/src/interaction.rs`、`gelv/ui/tests/interaction.rs`、`gelv/ui/tests/ui/fail_interaction_raw_style.rs` / `.stderr`、`gelv/ui/tests/ui/pass_interaction_public_api.rs`；在 `gelv/ui/src/semantics.rs` 仅新增公开 `SemanticId` 类型与文档；改 `gelv/ui/src/lib.rs`、`gelv/ui/tests/api_surface.rs`、`gelv/ui/tests/compile_fail.rs`、`gelv/ui/README.md`；新增本记录。没有改 `adapter`/`contract`/`paint`、`focus.rs` 既有语义、`state.rs` 既有语义、`typography.rs`、`box_model.rs` 既有几何、`layout.rs`/`image.rs`、根 `Cargo.toml`/`AGENTS.md`/`docs/roadmap.md`/`docs/todo.md` 或任何基线；没有新增依赖（`Cargo.lock` 不变）。

## 1. 交付范围与边界

本任务交付 [component-runtime.md](../../docs/design/liyunian-gelv/component-runtime.md) §3.1（`Pressable<M>`）、§3.2（`FocusScope<M>` 与 roving）、§6.6（语义 id、作用域与关系）与 [2026-12-27-element-runtime-contract.md](2026-12-27-element-runtime-contract.md) §5 `m4-interaction` 行的**平台无关模型层**：`gelv/ui/src/interaction.rs`（公开为 `pub mod interaction`，根重导出 `InteractionState`/`Pressable`/`FocusScope`）、`gelv/ui/src/semantics.rs` 新增的公开 `SemanticId`（根重导出）、任意 `Element<M>` 的语义附着方法。`RovingFocus`/`RovingAxis`/`RovingActivation` 直接复用 `focus.rs` 的公开类型并在根重导出，不定义第二套同名类型；`focus::FocusScope` 是模型类型，根重导出的 `FocusScope` 是 `interaction::FocusScope<M>`。

交付内容：

- `InteractionState`：交给内容闭包的只读公共快照（`Clone + Copy + Debug + PartialEq + Eq` + 手写 `Default`；`hovered`/`pressed`/`focus_visible`/`disabled`/`loading`/`selected`/`invalid`/`checked`/`expanded`）。与 crate 私有 `state::InteractionState` 状态机同名不同层，内部用 `use crate::state as state_layer;` 别名区分。
- `Pressable<M>`：`new(impl Fn(InteractionState) -> Element<M> + 'static)`、`role`/`name`/`description`、`disabled`/`loading`/`selected`/`invalid`/`checked`/`expanded`、`focusable`（默认 true）、`focus_radius(Token<Length>)`、`on_press`/`on_press_with`、`semantic_id`/`labelled_by`/`described_by`/`error_message`/`controls`；`From<Pressable<M>> for Element<M>` 产出 crate 私有 `PressableNode<M>`。
- `FocusScope<M>`：`new(impl Into<Element<M>>)`、`roving(focus::RovingFocus)`、`trap(bool)`、`role`/`name`/`description`、`semantic_id`/`labelled_by`/`described_by`/`error_message`；`From<FocusScope<M>> for Element<M>` 产出 crate 私有 `FocusScopeNode<M>`。
- 任意 `Element<M>` 的语义附着：`semantic_id`/`semantic_scope`/`labelled_by`/`described_by`/`error_message`/`controls`/`semantic_live(Live)`，私有 `SemanticWrapperNode<M>` 包装层（`children()` 返回内部元素、`validate()` 继承诊断），多次调用逐层合并。
- `SemanticId`（`semantics.rs`，公开类型）：相对语义标识，`new(impl Into<String>) -> Result<Self, UiError>`、`as_str`、`Display`/`AsRef<str>`/`Clone`/`Debug`/`PartialEq`/`Eq`/`Hash`/`PartialOrd`/`Ord`、`From<&str>`/`From<String>`（非法值 `#[track_caller]` panic）、`From<&SemanticId>`。
- crate 内求值/激活/语义描述接口与到 `state`/`focus`/`semantics` 的接点（见 §3、§4），当前由单元测试覆盖；消费它们的 `m4-host-runtime`/`m4-uia` 尚未接入。

边界：不接触 GPUI/窗口/绘制；不调用页面 `view`/`update`；不接真实指针/键盘/IME 事件；不改 `focus.rs`、`state.rs`、`semantics.rs` 既有行为（`semantics.rs` 只新增 `SemanticId` 与文档）；不改 `box_model` 几何、`typography`、`layout`/`image`。

## 2. 关键决定

### 2.1 `InteractionState` 与状态层

- 公共 `InteractionState` 是**只读快照**（字段私有，只能由 crate 内构造），`Default` 表示静止挂载态：全部短暂状态 false、`checked = ToggleState::Off`、`expanded = false`。它不是状态机：不接收事件、不存 mounted/focused。
- **`expanded()` 是契约 §3.1 方法清单之外的唯一新增访问器**。契约列了 `checked()` 未列 `expanded()`；按 lead 派发把父层 `expanded` 一并放进公共快照（只增访问器，不改既有名字），因为 ComboBox/下拉按钮的内容闭包同样需要按展开态选视觉语义。`expanded(bool)` builder 本身在契约内。已在模块文档、README §10/§18 与本记录说明。
- 换算：`InteractionState::from_layer(&state::InteractionState, checked, expanded)` 逐字段读取状态机的 hovered/pressed/focus_visible/disabled/loading/selected/invalid，并用传入的父层 `checked`/`expanded`；`PressableNode::target_state(&transient)` 在此基础上把父层 `disabled`/`loading`/`selected`/`invalid` 以 OR 并入（`checked`/`expanded` 直接取父层属性；`expanded.unwrap_or(false)`）。不修改状态机本身。
- `state_weights(&InteractionState) -> state::StateWeights` 把公共快照换算回五个视觉权重（hover/pressed/selected/disabled/focus_visible，每个 0.0/1.0）。与 `StateWeights::from_state` 不同：不区分“未挂载”，默认快照得到全零权重；`loading`/`invalid` 不进入颜色权重（沿用状态层既有语义）。`state.rs` 保持 crate 私有，`pub(crate)` 只读取 `StateWeights` 字段构造。

### 2.2 未设 `role` 的 `Pressable` 默认策略

- **不默认 `Button`**：`role == None` 时 `semantics().role == None`（运行时不为它建语义节点）、`focus_role()` 返回 `None`（运行时按 `FocusRole::Other` 注册，无键盘激活键），但内容闭包、`focusable`、`focus_radius`、指针按下/释放与 `on_press`/`on_press_with` 照常工作——它是组件层显式设角色之前的纯指针可点外壳。若默认 Button，会给未声明用途的容器/自绘区域凭空加 Invoke 动作与 Enter/Space 激活键，语义与键盘行为都不诚实；组件契约要求语义角色按行为显式选择。
- 未设角色时 `semantics().actions` 为空、`states.checked`/`selected`/`expanded` 为 None；`disabled`/`invalid`/`busy` 仍从快照推导。`focusable` 仍报告声明值（运行时用 `states` 决定注册时的可用性）。

### 2.3 角色、激活键与语义描述

- `focus_role_for(Role) -> Option<FocusRole>`：`Button`/`ComboBox` → `FocusRole::Button`（Enter 立即激活、Space 释放激活）、`CheckBox` → `CheckBox`、`Switch` → `Switch`、`RadioButton` → `RadioButton`、`Tab` → `Tab`（无自身激活键，由 roving 组处理）、`ListItem` → `ListItem`、`MenuItem` → `MenuItem`、`ListBoxOption` → `Option`；其余角色与未设角色 → `None`（`FocusRole::Other`，不绑定激活键）。测试用真实 `FocusModel`+`KeyDispatcher` 逐角色验证 Enter/Space 的 `KeyCommand::Activate { target, key }` 与该映射一致。
- 语义描述 `InteractiveSemantics { role: Option<Role>, name, description, states: States, actions: Vec<Action>, attrs: SemanticAttrs, focusable: bool }`（`pub(crate)`，只读交给运行时/`m4-uia`）。`states`：`disabled`/`invalid`/`busy`（= loading）来自公共快照；`checked` 对 `CheckBox`/`Switch`/`RadioButton` 恒 `Some(self.checked)`（默认 Off），对 `Button` 仅显式调用 `checked(...)` 时 `Some`；`selected` 对 `ListItem`/`Tab`/`ListBoxOption` 恒 `Some(self.selected)`；`expanded` 显式设置时 `Some(v)`、`ComboBox` 未设按 `Some(false)`；`live` 取节点自身 `attrs.live`（`Pressable`/`FocusScope` 没有 `semantic_live` builder，恒为 Off；外层 `Element::semantic_live` 由运行时合并 `semantic_attrs_of` 后写入 `States.live`）；`pressed` 恒 `None`（普通按钮不是切换按钮，避免 UIA 误暴露 Toggle；`States.pressed` 字段保留给后续可切换按钮），`focused` 留空由运行时填。
- 动作先按角色/属性推导、再经 `Role::allows` 过滤、按 `Action::ALL` 顺序排列并去重：`Button` → `Invoke`（显式 `checked` 时加 `Toggle`）；`CheckBox`/`Switch` → `Toggle`；`RadioButton`/`Tab`/`ListBoxOption` → `Select`；`ListItem` → `Select`+`Invoke`；`MenuItem` → `Invoke`；`ComboBox` → `Expand`/`Collapse`（`expanded.unwrap_or(false)` 决定给哪个）；`focusable` 为真且角色允许时追加 `Focus`；未覆盖角色落入 `Invoke` 再被过滤（通常为空）。**`expanded` 对 `Button` 只写语义 `expanded` 状态、不产生 Expand/Collapse**：`Role::allows(Button)` 只允许 Invoke/Toggle/Focus（只有 `ComboBox` 允许 Expand/Collapse），过滤后不会出现不合法动作。已在模块文档、README §18 与测试说明。
- `pressed` 的视觉表达由公共快照 `pressed()` 与状态层权重负责；语义 `States.pressed` 不写。

### 2.4 激活回调：`on_press` 与 `on_press_with`

- 两者写同一个“激活槽位”：`on_press(M)` 存 `Option<M>` 并清 action 闭包；`on_press_with(impl Fn() -> M + 'static)` 存 `Box<dyn Fn() -> M>` 并清 message；**后设置者替换前者**，不会同时触发两条消息。
- `PressableNode::activate(&self) -> Activation<M> { accepted, message }`：`disabled || loading` → `accepted=false, message=None`，**不调用闭包**；否则 `accepted=true`，有 action 则同步调用一次 `action()`、否则克隆 `on_press` 消息；两者都没设时 `accepted=true, message=None`（无消息的激活）。键盘激活（`KeyCommand::Activate`）、指针内部释放与语义动作共用该入口（一次用户动作至多一条消息）。
- 构建元素（`From`）不调用激活闭包；闭包只在激活时调用。

### 2.5 元素语义附着与合并规则

- `SemanticAttrs { id: Option<SemanticId>, scope: bool, labelled_by: Option<SemanticId>, described_by: Vec<SemanticId>, error_message: Option<SemanticId>, controls: Vec<SemanticId>, live: Option<Live> }`（`pub(crate)`）。相对 id 只保存，不拼作用域前缀、不解析关系目标。
- 任意 `Element<M>` 的每个语义方法包一层私有 `SemanticWrapperNode<M> { attrs, inner }`：`children()` 返回 `[inner]`（静态校验与遍历继承内部诊断），`as_any` 供运行时 downcast，`kind() = "semantic"`。**不修改 `element.rs`**：方法写在 `interaction.rs` 的 `impl<M: Clone + 'static> Element<M>` 里。
- `Pressable`/`FocusScope` 的同名 builder（`semantic_id`/`labelled_by`/`described_by`/`error_message`，Pressable 另有 `controls`）写节点自身 `attrs`，不再包一层；`FocusScope` 没有 `controls`（契约未列），外层 `Element::controls` 仍可附着。
- `semantic_attrs_of(&Element<M>) -> SemanticAttrs` 递归合并：遇到包装节点取 `wrapper.attrs.over(&semantic_attrs_of(&inner))`（内层先、外层后）；`id`/`labelled_by`/`error_message`/`live` 后者覆盖，`described_by`/`controls` 按内→外顺序追加去重，`scope` 取或；遇到 `PressableNode`/`FocusScopeNode` 返回其自身 `attrs` 作为合并链底层；其它节点返回默认（不递归子元素——语义属性属于节点自身）。
- `described_by`/`controls` 的 builder 自身也去重（重复调用只保留第一次）；空/非法 `SemanticId` 走 `Into<SemanticId>` 的 `From` 在调用点 panic，动态文本用 `SemanticId::new(text)?`。
- **live 只能在 `Element` 上附着**：契约的 `Pressable`/`FocusScope` 方法清单没有 `semantic_live`，因此不添加该 builder；`Pressable`/`FocusScope` 的 `semantics()` 中 `states.live` 恒 Off，运行时需把 `semantic_attrs_of(&element)` 合并后的 `live` 写入 `States.live`（语义直方图文档 §3 接口已注明）。

### 2.6 `SemanticId` 校验规则

- 只拒绝会破坏相对路径或可读性的值：(1) 空或仅空白；(2) 含 `/`（作用域路径分隔符，保留给运行时前缀）；(3) 含任何空白或控制字符。错误用 `UiError`，消息可读中文：「语义 id 不能为空或仅空白」「语义 id {id} 是相对标识，不得包含 '/'」「语义 id {id} 不得包含空白或控制字符（发现 U+{:04X}）」。
- 约定小写字母/数字/连字符（§6.6），但校验不强制小写（不把组件作者已有的可读 key 判死，例如 `Field_Name` 合法）。
- `From<&str>`/`From<String>` 是字面量便捷入口，非法值带 `#[track_caller]` panic，消息同 `new` 的错误文本（仿组件契约 §3.5 `AccessibleName` 约定）。定义了 `Display`、`AsRef<str>`、`From<&SemanticId>`、`Hash`/`Ord`（可作集合键）。
- 定义在 `semantics.rs`（语义模型文件，不引入 GPUI；不在样式面白名单内），根重导出 `pub use semantics::SemanticId;`。

### 2.7 `Pressable` 节点与求值

- `From<Pressable<M>> for Element<M>`：先用「Default + 父层属性」求值一次内容闭包得到 `baseline: Element<M>`（供 `children()` 静态校验/遍历，`validate()` 因此继承内容诊断），并保留内容闭包与全部属性。`PressableNode` 自身 `diagnostic()` 为默认（无自身诊断），`kind() = "pressable"`。
- `PressableNode::evaluate(&InteractionState) -> Element<M>` 按给定公共快照重新求值内容闭包；`evaluate_for(&state::InteractionState) -> Element<M>` 先换算（`target_state`）再求值。每次求值恰好调用一次闭包，不调用页面 `view`/`update`，不缓存状态变化后的子树（运行时持有/替换）。
- `children()` 只返回基线子树（不是实时子树）；静态 `validate()` 用基线（默认+父层属性）检查内容，运行时用 `evaluate_for` 取实时子树。
- 访问器：`attrs()`、`role()`、`focus_role()`、`is_focusable()`、`is_disabled()`、`is_loading()`、`focus_radius() -> Option<Token<Length>>`、`name()`、`description()`、`target_state()`、`evaluate()`、`evaluate_for()`、`activate()`、`semantics()`。`focus_radius` 只存 token；未设时运行时跟随内容 `Box` 的圆角（`BoxGeometry` 提供）。

### 2.8 `FocusScope` 节点与挂载描述

- `From<FocusScope<M>> for Element<M>` 产出 `FocusScopeNode<M> { content, roving, trap, role, name, description, attrs }`；`children()` 返回 `[content]`，`kind() = "focus_scope"`。
- `FocusScopeNode::to_model_scope(ScopeId) -> focus::FocusScope`：`focus::FocusScope::new(id).trap(self.trap)`，再按配置 `.roving(config)`；`parent`/`opener`/`initial`/`dismiss_on_escape` 由运行时按浮层与焦点顺序补齐（本模块不改 `focus.rs` 语义）。`roving()`/`is_trap()`/`content()`/`role()`/`name()`/`description()`/`attrs()` 供挂载。
- `FocusScopeNode::semantics() -> ScopeSemantics { role, name, description, states: States, actions, attrs }`：`states.modal = trap`、`states.live` 同 Pressable 规则（Off，运行时合入外层 `semantic_live`）；`actions` 只含 `Role::allows` 允许的 `Focus`/`Dismiss`（按 `Action::ALL` 顺序）：`RadioGroup`/`List`/`TabList` → `[Focus]`、`Menu`/`ListBox` → `[Focus, Dismiss]`、`Dialog` → `[Dismiss]`、未设或不允许的角色 → 空。
- `FocusScope` 只提供组语义、单一 Tab 停靠点、方向键/Home/End/typeahead 的移动、激活方式与焦点环/活动高亮所需的状态；组内选项仍是 `Pressable`（或列表行），活动项不进入业务值；`trap(true)` 只用于模态。

## 3. crate 内接口（运行时/语义桥消费点）

- 节点类型：`PressableNode<M>`、`FocusScopeNode<M>`、`SemanticWrapperNode<M>`（私有）均实现私有 `ElementNode<M>`；运行时通过 `Element::node().as_any().downcast_ref::<...>()` 读取，或调用 `semantic_attrs_of(&Element<M>)`。
- `semantic_attrs_of(&Element<M>) -> SemanticAttrs`；`focus_role_for(Role) -> Option<FocusRole>`；`interaction_state_from_layer(&state::InteractionState, checked, expanded) -> InteractionState`；`state_weights(&InteractionState) -> state::StateWeights`。
- `InteractiveSemantics`（Pressable）、`ScopeSemantics`（FocusScope）、`Activation<M>`（`accepted`/`message`）；`PressableNode`/`FocusScopeNode` 的方法见 §2.7/§2.8。以上均 `pub(crate)`，仅单元测试覆盖时带 `#[allow(dead_code)]` 并写明“运行时/语义桥随后续任务消费”。
- 守卫：`api_surface` 新增 `interaction_module_exposes_only_primitives_and_keeps_nodes_crate_private`，断言 `interaction.rs` 顶层 `pub ` 项只允许 `pub struct InteractionState {`、`pub struct Pressable<M: Clone + 'static> {`、`pub struct FocusScope<M: Clone + 'static> {`；节点/语义属性类型 `pub(crate)` 或私有；四类 crate 内访问点存在且不公开；`Element` 语义方法与 `From<Pressable<M>>`/`From<FocusScope<M>>` 存在。`PUBLIC_FILES` 18 项（含 `interaction.rs`）、`STYLE_SURFACE_FILES` 3 项（含 `interaction.rs`）。
- 样式面白名单新增：`M`、`Element`、`InteractionState`、`ToggleState`、`Role`、`SemanticId`、`Live`、`RovingFocus`、`Fn`、`static`（`Token<Length>` 经 `strip_token_generics` 去掉；`FocusScope`/`Pressable` 只出现在 impl 自身类型里不进入 fn 签名）；全局裸值类型检查对所有 fn（含私有）扫描，`interaction.rs` 不暴露裸 `Length`/`Color` 等；`focus_radius(Token<Length>)` 由 `fail_interaction_raw_style.rs` 守住裸 `f32` 不可编译。
- 导出快照：`expected_modules` 加 `interaction`；`expected_uses` 加 `pub use focus::{RovingActivation, RovingAxis, RovingFocus};`、`pub use interaction::{FocusScope, InteractionState, Pressable};`、`pub use semantics::SemanticId;`；`lib.rs` 文档条目加 `interaction` 与 `InteractionState`/状态机同名不同层说明。

## 4. 与其它子系统的接点

- **状态层（`state.rs`，crate 私有，不改既有语义）**：`state::InteractionState` 仍是事件驱动状态源，`StateWeights`/`paint_state` 仍是权重/绘制值来源。`interaction_state_from_layer` 与 `PressableNode::target_state`/`evaluate_for` 是状态机 → 公共快照的换算点；`state_weights` 是公共快照 → 五权重的反向换算点（0/1 目标值）。真实事件源（`PointerOutcome`/`FocusChange` → `InteractionEvent`）与 `Box`/组件/绘制的状态层消费仍未接。
- **焦点层（`focus.rs`，不改既有语义）**：`PressableNode::focus_role() -> Option<FocusRole>` 供 `FocusTarget::role`（`None` → `FocusRole::Other`）；`PressableNode::is_focusable()`、`name()`/`description()`、`semantics().states` → `FocusTarget::focusable`/`tab_stop`/`enabled`/`selected`/`label`；`FocusScopeNode::to_model_scope(ScopeId)` → `FocusModel::register_scope`/`open_scope`（`opener`/`initial`/`parent` 由运行时补）。测试用真实 `FocusModel` 驱动验证 trap 归还与 roving 单停靠点；本任务不改 `focus.rs`。
- **语义层（`semantics.rs`，仅新增 `SemanticId`）**：运行时用 `InteractiveSemantics`/`ScopeSemantics` + 合并后的 `SemanticAttrs` 建 `semantics::Node`：相对 id 以作用域前缀拼成 `NodeId`（`NodeId::child`），关系目标做存在性/自指校验（挂载期诊断），`Name`/`Description`/`States`/`Action` 直接映射（动作已经 `Role::allows` 过滤），`live` 取合并后的 `attrs.live`，`focused` 由 `FocusSnapshot` 填；语义动作（Invoke/Toggle/Select/Expand/Collapse/Focus）与键盘/指针共用 `PressableNode::activate` 与 `KeyCommand::Activate`。
- **运行时（`m4-host-runtime`，未做）**：每个窗口持有 `FocusModel`/`KeyDispatcher`/`PointerModel`/状态层；挂载/重建与状态变化时对 `PressableNode` 调 `evaluate_for`（或 `evaluate`）取视觉子树，通过 `target_state` 把状态机 + 父层属性交给内容闭包；命中节点映射为 `PointerHit`（disabled 排除或 `PointerHit::disabled`），`PointerOutcome::Activate`/`KeyCommand::Activate`/语义动作统一调用 `PressableNode::activate` 并把 `Activation::message` 交给页面 `MessageSender`；`FocusScopeNode::to_model_scope` 注册作用域并补 `opener`/`initial`/`parent`；焦点环用 `focus_radius`（未设时跟随内容 `Box` 圆角）在窗口级焦点层绘制。
- **适配层（`adapter`/`contract`/`paint`，未改）**：本任务不新增节点绘制分支；交互原语节点不是绘制节点，运行时把它们求值成内容 `Element`（`Box`/`Text` 等）后再走既有布局/绘制路径。语义包装节点不绘制、只携带属性。
- **组件层（M5，`gelv_components`，未做）**：Button/Checkbox/Switch/RadioGroup/Tabs/Menu/Listbox 等由 `Pressable`（角色/名称/状态/回调/语义关系）与 `FocusScope`（roving/trap/组语义）组装；`focus_radius` 取组件圆角 token；内容闭包按 `InteractionState` 选语义状态 token。

## 5. 测试与检查结果

在 worktree 根目录、Rust 1.101.0 下执行。全量四项检查在 main `75f5fe2` 之上的树跑过一次全绿（见下“历史记录”）；随后按 lead 的节奏调整（2026-12-27），分支 rebase 到 main `399502a`（含 runtime 最小闭环）后只重跑 fmt、`clippy -p gelv-ui` 与相关测试，完整四项由 lead 在成批合并后统一跑。

main `399502a` 之上最终树的检查结果（lead 新节奏：相关子集）：

- `cargo fmt --all -- --check` → 退出码 0。
- `cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings` → 退出码 0、无警告（`interaction.rs` 模块级 allow 同上）。
- `cargo test -p gelv-ui --lib interaction` → 26 passed；`cargo test -p gelv-ui --test interaction --test api_surface --test focus --test focus_keyboard --test focus_pointer --test focus_pointer_box` → interaction 11、api_surface 13、focus 13、focus_keyboard 7、focus_pointer 6、focus_pointer_box 2 全部通过；`cargo test -p gelv-ui --test compile_fail` → 1 passed（trybuild 28 个 fail/pass 样例含 interaction 两项）。

main `75f5fe2` 之上的全量检查（历史记录，rebase 后曾全绿）：

- `cargo fmt --all -- --check` → 退出码 0。
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` → 退出码 0、无警告。`interaction.rs` 顶部模块级 allow：`too_many_lines`、`module_name_repetitions`、`must_use_candidate`、`return_self_not_must_use`、`missing_panics_doc`、`missing_errors_doc`、`struct_excessive_bools`、`doc_markdown`；单元测试模块另 allow `assert_is_empty`/`float_cmp`/`type_complexity`。修复过的 clippy 项：`field_reassign_with_default`（语义附着方法改结构体字面量）、`match_same_arms`（MenuItem 与未覆盖角色合并到通配臂并加注释）、`clone_on_copy`（测试用泛型 `clone_of` 验证 Clone 边界）。
- `cargo test --workspace --locked` → 退出码 0，全部通过（main `75f5fe2` + 本分支）：gelv-ui lib 186（含 `interaction::tests` 26 个）、api_surface 13（含新守卫 `interaction_module_exposes_only_primitives_and_keeps_nodes_crate_private`）、interaction 11、element 6、layout_api 5、layout_accessible_name 3、focus 13、focus_keyboard 7、focus_pointer 6、focus_pointer_box 2、scroll 10、scroll_bar 10、scroll_chain 7、scroll_list 14、scroll_stress 2、image_source 8、image_runtime 10、image_geometry 3、image_svg 18、typography 13、typography_layout 13、typography_shaper 1、typography_leaf 5、semantics 19、semantics_snapshot 5、text_input 9、text_input_history 10、text_input_ime 10、text_input_properties 3、box_core 10、elevation 2、screenshots 2、color_blending 1、input_script 1、metrics_scale 5、motion 14、public_api 4、text_draw 1、text_errors 1、text_shape 2、compile_fail 1（trybuild 28 个样例：23 fail + 5 pass，含新增 `fail_interaction_raw_style.rs` 与 `pass_interaction_public_api.rs`）及其余既有套件；doc-tests 8（gelv_theme 2、gelv_token 1、gelv_ui 5）。
- `cargo deny check` → `advisories ok, bans ok, licenses ok, sources ok`，退出码 0；本任务未新增依赖（`Cargo.toml`/`Cargo.lock` 无改动）。
- 本任务目标测试单跑：`cargo test -p gelv-ui --lib interaction` → 26 passed；`cargo test -p gelv-ui --test interaction` → 11 passed；`cargo test -p gelv-ui --test api_surface` → 13 passed；`TRYBUILD=overwrite cargo test -p gelv-ui --test compile_fail` 生成 `fail_interaction_raw_style.stderr`（审阅：`focus_radius(4.0)` 报 E0308 expected `Token<Length>`, found floating-point number，方法定义注记指向 `src/interaction.rs`），之后正常 `cargo test -p gelv-ui --test compile_fail` → 1 passed。
- 三次 rebase 的冲突处理：前两次（main `e16f4c6` 合入 scroll、`59cf4ef` 合入 svg）保留 main 的 scroll 模块/文档/根重导出与 `TextWrap`/SVG 文案，把 interaction 条目、模块、导出（`focus::{RovingActivation, RovingAxis, RovingFocus}`、`interaction::{FocusScope, InteractionState, Pressable}`、`semantics::SemanticId`）与守卫/样例叠加其上；最终 rebase 到 main `75f5fe2`（合入 layout 与 `AccessibleName`）时：`lib.rs` 保留 `layout`/`accessible_name` 模块与全部根重导出并加 interaction 条目/模块/导出；`tests/api_surface.rs` 的 `PUBLIC_FILES` 20→21（加 `interaction.rs`）、`STYLE_SURFACE_FILES` 4 项（`box_model.rs`/`interaction.rs`/`layout.rs`/`typography.rs`）、`expected_modules` 加 `interaction`、`expected_uses` 合并三行、样式白名单保留 main 的 `TextWrap`/layout/`AccessibleName`/`f32` 等词表并加交互 8 个标识符（`InteractionState`/`ToggleState`/`Role`/`SemanticId`/`Live`/`RovingFocus`/`Fn`/`static`）、新增 interaction 守卫测试；`tests/compile_fail.rs` 保留 main 的 `fail_text_old_wrap_name.rs`/`fail_layout_raw_gap.rs`/`fail_layout_raw_width.rs`/`fail_accessible_name_private.rs`/`pass_layout_public_api.rs` 并加 `fail_interaction_raw_style.rs` 与 `pass_interaction_public_api.rs`；`README.md` 以 main（含 typography 集成、scroll、svg、§16 布局原语与可访问名称）为底重新套用 interaction 编辑，交互章节先为 §17（布局 §16）；第四次 rebase 到 `399502a`（合入 runtime 最小闭环）时：`lib.rs` 保留 runtime 模块/文档/根重导出（并去掉自动合并产生的重复 runtime 文档行）；`api_surface` 的 `PUBLIC_FILES` 20→22（`interaction.rs` 与 `runtime.rs`）、`STYLE_SURFACE_FILES` 仍 4 项（`runtime.rs` 不是样式面）、守卫/白名单保留 runtime 词表；`compile_fail` 保留 runtime 的 `fail_runtime_update_shape.rs`/`pass_runtime_public_api.rs` 并加 interaction 两项；README 以 main（§16 布局、§17 运行时）为底，交互章节重编号为 §18（`§16`/`§17` 保留给布局/运行时）；过程记录为新增文件无冲突。
- 验证历史：rebase 前（main `d4dcfc2`，lib 146）、rebase 到 `59cf4ef` 后（lib 162）与 rebase 到 `75f5fe2` 后（lib 186）各跑过一次全量四项全绿；最终 rebase 到 `399502a`（runtime）后按 lead 新节奏只跑 fmt、`clippy -p gelv-ui` 与相关测试（interaction/api_surface/compile_fail/focus 系）全绿，完整四项由 lead 在成批合并后统一跑。

## 6. 残余风险、未验证项与集成余项

- **未接真实运行时/窗口**：纯模型，未接 GPUI 事件循环、真实指针/键盘/IME、命中调度、焦点环绘制、语义树挂载与 UIA 桥；`PressableNode::activate`/`evaluate_for`、`InteractiveSemantics`/`ScopeSemantics`、`semantic_attrs_of`、`state_weights`、`to_model_scope` 当前仅由单元测试覆盖（`#[allow(dead_code)]`），真实事件→状态机→公共快照→视觉子树/语义节点/焦点注册的接线与真实窗口冒烟由 `m4-host-runtime`/`m4-uia` 覆盖。
- **未设 role 的默认**：按 §2.2 不默认 Button；组件层的纯指针可点区域（自定义图标按钮外壳等）若需要键盘/语义必须显式设 `role`，否则只有指针/语义动作入口而无键盘激活键与语义节点。若后续组件契约需要不同默认，应在设计文档补条款后改这里。
- **`InteractionState::expanded()` 扩展**：契约 §3.1 方法清单未列，按 lead 派发新增；记录在模块文档、README §10/§18 与本记录。`expanded(bool)` 自身在契约内。
- **语义状态/动作的取舍**：`pressed` 不写入语义（Button 不是切换按钮）；`expanded` 对 Button 不产生 Expand/Collapse（`Role::allows` 不允许，过滤后无动作，只写 `expanded` 状态）；`checked` 对 Button 仅显式设置时暴露；`selected` 对 ListItem/Tab/ListBoxOption 恒 `Some`；`focusable` 仍报告声明值而不并入 disabled（运行时按 `states.disabled` 决定 `FocusTarget::enabled`）。若 UIA 桥需要 Button 的 Toggle 模式表达可切换按钮，可按显式 `checked` 的动作补充语义 `pressed`（当前不写）。
- **live 仅经 `Element::semantic_live`**：`Pressable`/`FocusScope` 没有 `semantic_live` builder（契约未列），`semantics().states.live` 恒 Off；运行时必须把合并后的 `attrs.live` 写入 `States.live`，否则 live 不会进入语义树。
- **语义附着合并**：`semantic_attrs_of` 只沿包装链与节点自身属性合并，不递归子元素；嵌套 `semantic_scope` 的作用域前缀、关系目标存在性/自指校验由运行时完成（未做）；包装层 `kind() == "semantic"` 与 `PressableNode`/`FocusScopeNode` 的 `kind` 是运行时识别节点类别的稳定字符串。
- **基线子树**：`PressableNode::children()` 返回创建时按 Default+父层属性求值的基线（静态校验/遍历用），不是实时子树；运行时/语义树遍历时必须用 `evaluate_for` 取实时子树，否则会把默认态的视觉内容当作当前内容。若内容闭包在基线态返回诊断节点，`validate()` 继承该诊断（测试覆盖）。
- **`focus_radius` 仅存储**：token 的解析（dp 值/取整/夹取）与焦点环绘制、圆角跟随未设时从内容 `Box` 读取由焦点/绘制与运行时任务完成；本模块不读主题快照。
- **`FocusScope` 与 `focus::FocusScope` 同名**：根重导出的是 `interaction::FocusScope<M>`（原语）；`focus::FocusScope` 是模型类型（需经 `gelv_ui::focus::FocusScope` 使用）。`RovingFocus`/`RovingAxis`/`RovingActivation` 直接复用 `focus` 类型，根重导出与 `focus` 模块路径是同一 `TypeId`（测试覆盖）。
- **组件/运行时的待办**：`on_press_with` 闭包“只允许改交互句柄或组件内部短暂状态、不执行异步、不读业务数据”是调用方约定，本模块同步调用一次但不强制检查；组件层的 `KeyCommand::Activate`/`PointerOutcome::Activate`/语义动作统一分发、`pointer` 内部释放/拖出取消、disabled/loading 不进入激活（`activate` 已拒绝）由运行时保证；`FocusScopeNode::to_model_scope` 不带 `opener`/`initial`/`parent`/`dismiss_on_escape`，运行时需从浮层/焦点顺序补齐；roving 组的选项筛选与 `selected` 更新仍由父层受控。
- **与 design 文档**：实现未发现需要修正的设计冲突；`expanded()` 访问器扩展、Button `expanded` 不产生 Expand/Collapse（`Role::allows` 表既有约束）、live 仅经 `Element::semantic_live` 均是契约/语义模型既有规则下的决定，已写入本记录与 README。
- **分支历史**：分支 `task/m4-interaction` 从 main `d4dcfc2` 切出，经四次 rebase 线性落在 main `399502a`（`0aba76b` 功能/测试/守卫/文档 + `6dd8de8` README §18 与记录 + `34fddee` 记录 + `ab5726a` 格式化 + `7ccb712` 记录 + 记录更新提交），不 merge main；lead 快速审查通过后用 `git merge --no-ff` 合入 main 并清理 worktree、保留分支。
