
# 组件运行时与页面元素树

相关文档：[component-api.md](component-api.md) · [ui-foundation.md](ui-foundation.md) · [engineering-foundation.md](engineering-foundation.md) · [box-model.md](box-model.md) · [layout-responsive.md](layout-responsive.md) · [typography.md](typography.md) · [text-input.md](text-input.md) · [focus-keyboard.md](focus-keyboard.md) · [accessibility.md](accessibility.md) · [overlays.md](overlays.md) · [scrolling.md](scrolling.md) · [motion.md](motion.md) · [kernel-components.md](kernel-components.md)

## 1. 它是什么

组件运行时是格律基座里把“页面视图、应用状态与用户输入”连成闭环的那一层。它持有消息队列与视图宿主的窗口：按页面的视图函数把应用状态变成页面元素树，把输入事件经交互原语变成消息，再经应用的更新函数得到新状态并重建视图。页面元素树 `Element<M>` 是页面、产品组件、内核组件与基座之间唯一的视图值：页面与组件都只产出它，运行时只消费它。

运行时属于 `gelv/ui` 的原语与运行时部分；M5 组件库只通过 `gelv_ui` 的公开原语构造 `Element<M>`，不扩展节点种类，也不接触渲染器、GPUI 类型或原始样式。运行时拥有挂载、调度、消息分发、重建与诊断；它不拥有业务状态机、业务数据、异步执行器、网络或文件访问。应用的更新函数在 UI 线程上运行；异步工作由应用自己启动，并通过消息回投结果。

## 2. 页面元素 `Element<M>`

### 2.1 公开形状

```rust
// gelv_ui（gelv_components 重导出）
pub struct Element<M: Clone + 'static> { /* 私有节点 */ }

impl<M: Clone + 'static> Element<M> {
    /// 静态校验整棵视图树：按深度优先顺序返回第一条可读诊断；没有诊断时返回 Ok。
    pub fn validate(&self) -> Result<(), UiError>;
    /// 只携带一条校验诊断、不绘制任何内容的元素；组件校验失败时返回它。
    pub fn diagnostic(message: impl Into<String>) -> Self;
}
```

- `M` 是页面消息类型，约束 `M: Clone + 'static`。`Element<M>` 没有生命周期参数：回调、item 构建器与方案子树都拥有自己的数据（`'static`）；需要跨闭包共享的数据用 `Arc` 或克隆值移入。
- 不透明：没有公开字段、变体或节点构造器。页面不能 `match`，也不能从内部节点拼出一个 `Element<M>`。元素是拥有型描述值，**实现 `Clone`：克隆共享同一份不可变节点（`Rc::clone`，廉价），供组件把 `Element` 槽位捕获进 `Fn` 内容闭包（`Pressable` 的内容闭包会随交互状态重复求值；同一节点克隆后可能出现在多处，运行时身份按 access 路径而非节点指针推导）；克隆不是深拷贝，节点树仍不可变，页面仍不能在节点层操作**（2026-12-27 lead 裁定，M5 批 3）。
- 页面通过布局原语、`Text`、`Surface` 与内核组件产生元素；`gelv_components` 通过 `gelv_ui` 的公开原语产生元素，并在自己的 `Into<Element<M>>` 实现里完成本地校验与语义属性。
- 转换约定：`gelv_ui` 自己的原语与值类型为 `Element<M>` 实现 `From`；`gelv_components` 的组件构建器为 `Element<M>` 实现 `Into`（例如 `impl<M: Clone + 'static> Into<Element<M>> for Button<M>`）。组件类型在 `gelv_components` 本地而 `Element` 在 `gelv_ui`，孤儿规则下 `impl<M> From<Button<M>> for Element<M>` 不成立；直接实现 `Into` 合法，槽位与容器只约束 `impl Into<Element<M>>`，页面写法不变。
- `Box` 仍是 `gelv_ui` 的几何原语（非泛型、`child(Box)`），经 `From<Box> for Element<M>` 作为无消息子树嵌入。可容纳组件子树的容器由布局原语、`Surface`、`ScrollArea`、`SplitPane`、`Adaptive` 等构造。`Frame<M>` 是供 `Surface`/`Button`/`Badge` 等组件展开的低层带样式容器原语（token 表面/圆角/抬升/裁剪/内边距/对齐/子元素，不产生语义节点；页面应使用组件而非直接 `Frame`）。
- 诊断构造与错误类型：`UiError::new(impl Into<String>)` 是公开构造，`message()` 给出中文可读消息。组件与运行时都用同一种错误类型报告作者错误，不新增第二套错误枚举。

### 2.2 内部节点种类（私有）

节点表示是 `gelv_ui` 的私有实现；下表是节点类别与它们的来源、运行时职责。M5 组件不新增节点种类：组件的 `Into<Element<M>>` 把自身展开为这些原语的组合。

| 节点类别 | 来源（M4 原语；M5 组件落到这里） | 运行时职责 |
| --- | --- | --- |
| 容器（盒 / 布局） | `Box`、`HStack`、`VStack`、`Grid`、`Spacer`、`Surface`、`SplitPane`、`Tabs` 内容容器、字段外围结构、`Dialog` 表面 | 盒协议测量/排布、裁剪、命中、绘制；子元素查找 |
| 文本 | `Text` 原语（`type.*` 角色 + 语义 tone） | 塑形、测量、断行、省略、基线、绘制；静态文本语义 |
| 图像 | 图像子系统的 `Image` 节点 | 异步解码、占位/失败、取消与卸载、加载/失败消息 |
| 交互（`Pressable`） | 交互原语；`Button`、`IconButton`、`Checkbox`、`Switch`、`Radio` 项、`ListRow`、`Tab`、`MenuItem`、`Listbox` 选项等组件落到这里 | hover/pressed/focus-visible/disabled/loading、指针/键盘激活、状态闭包求值、语义动作与状态 |
| 焦点作用域（`FocusScope`） | 焦点原语；`RadioGroup`、`Tabs`、`Menu`、`Listbox`、`VirtualList`、`Dialog` 的焦点作用域落到这里 | 焦点组、roving、陷阱、初始焦点与归还、组语义 |
| 文本输入（`TextInput`） | 文本输入接线；`TextField`、`TextArea` 落到这里 | 编辑、IME、光标/选区、滚动到可见、textbox 语义与动作、清除动作 |
| 滚动视口（`Scroll`） | `ScrollArea` 与 `VirtualList` 的视口机制 | 滚动、滚动条、滚动链、滚动锚定；虚拟列表的惰性项实现、回收与焦点保持 |
| 可拖拽分隔（`Split`） | `SplitPane` | 分隔条拖拽/键盘调整/指针捕获/复位、窗格最小尺寸与溢出 |
| 自适应（`Adaptive`） | `Adaptive` | 按可用内联宽度只挂选中方案；未选方案不绑定、不布局、不参与命中与语义 |
| 浮层（`Overlay`） | 浮层原语：弹出、模态、Tooltip 锚点、Toast 区域 | 提升到窗口浮层宿主；锚定/避让/层级/模态/inert/退场/焦点归还；Toast 队列与 live region |
| 诊断（`Diagnostic`） | `Element::diagnostic` | 不绘制、不挂载；`validate()` 返回诊断 |

各节点类别的实例由对应子系统在 `gelv_ui` 内独占的文件提供；共享的内部契约（节点枚举、测量上下文、挂载上下文）在 `contract` 内只增不改既有语义。适配绘制只在 `adapter` 内按节点类别增加分支，公共名字里不出现 GPUI 类型。

### 2.3 校验与诊断

静态校验在组件的 `Into<Element<M>>` 中完成：空标签或空名称、缺少必填槽位、重复值/重复 key、参数形状不合法等作者错误，直接返回 `Element::diagnostic(可读消息)`。`Element::validate()` 遍历视图树，按深度优先顺序返回第一条诊断（`UiError`）；没有诊断时返回 `Ok(())`。`validate()` 是纯函数，不依赖窗口、主题快照或运行时，测试与 M5 编译样例可以直接调用。

挂载期诊断由运行时在挂载时检查：同一个 `TextInputState` 被两个已挂载的输入控件绑定、虚拟列表出现重复或缺失的稳定 key、`Image` 无法确定布局盒子、`SplitPane` 最小尺寸之和超过可用宽度等。它们同样以可读的 `UiError` 报告，属于作者/数据错误，不是业务错误。

校验是视图挂载的事务边界：`validate()` 或挂载诊断失败时该视图树不挂载。初始视图失败使宿主 `run()` 返回 `Err(UiError)`；后续重建失败使宿主以同一错误结束，不把非法树挂上去，也不静默丢弃诊断。业务校验错误（字段错误文案等）不走这条通道，而是由父层状态经 `error` 属性回到组件。

## 3. 交互原语与组件的构造方式

M5 的 `gelv_components` 是独立 crate。它不能直接构造 `Element` 的内部节点，也不应该为每个组件在运行时里开一个专用节点种类；它把每个组件展开为 `gelv_ui` 公开原语的组合。为此 `gelv_ui` 除布局、`Text`、滚动、分隔、`Adaptive` 与浮层原语外，还公开下列交互原语。它们与布局原语一样只接收 token 句柄、闭枚举、语义角色、回调和子元素，不接受裸颜色、裸尺寸、裸时长、GPUI 类型或公共 trait object。

### 3.1 可激活原语 `Pressable<M>`

```rust
// gelv_ui::interaction（根重导出）
#[derive(Clone, Copy, Debug, Default)]
pub struct InteractionState { /* 私有 */ }

impl InteractionState {
    pub fn hovered(&self) -> bool;
    pub fn pressed(&self) -> bool;
    pub fn focus_visible(&self) -> bool;
    pub fn disabled(&self) -> bool;
    pub fn loading(&self) -> bool;
    pub fn selected(&self) -> bool;
    pub fn invalid(&self) -> bool;
    pub fn checked(&self) -> ToggleState; // False / True / Mixed
}

pub struct Pressable<M: Clone + 'static> { /* 私有 */ }

impl<M: Clone + 'static> Pressable<M> {
    /// 由交互状态到视觉子树的构建函数。状态变化时只重新求值这棵子树，不调用页面 view/update。
    pub fn new(content: impl Fn(InteractionState) -> Element<M> + 'static) -> Self;
    /// 语义角色（Button / CheckBox / Switch / RadioButton / Tab / ListItem / MenuItem / Option 等），
    /// 激活键、语义动作与状态由角色决定。
    pub fn role(self, role: Role) -> Self;
    /// 可访问名称与描述（可见文本来自内容；图标按钮等无可见文本的控件必须显式给出名称）。
    pub fn name(self, name: impl Into<String>) -> Self;
    pub fn description(self, description: impl Into<String>) -> Self;
    /// 父层传入的状态；disabled/loading 时不激活、不发消息。视觉状态经 InteractionState 交给内容闭包。
    pub fn disabled(self, disabled: bool) -> Self;
    pub fn loading(self, loading: bool) -> Self;
    pub fn selected(self, selected: bool) -> Self;
    pub fn invalid(self, invalid: bool) -> Self;
    pub fn checked(self, checked: ToggleState) -> Self;
    /// 是否参与 Tab 焦点顺序；默认 true。位于 roving 焦点组中的项由组接管。
    pub fn focusable(self, focusable: bool) -> Self;
    /// 焦点环形状（圆角 token）；由焦点子系统在窗口级焦点层绘制，避免被父级裁剪。默认跟随内容 Background 的圆角。
    pub fn focus_radius(self, radius: Token<Length>) -> Self;
    /// 激活时发出的消息值；disabled/loading 时不发。
    pub fn on_press(self, message: M) -> Self;
    /// 需要先写交互句柄再发消息时使用（如清除输入、修改拆分比例）：闭包在 UI 线程同步执行并返回消息。
    /// 它只允许改交互句柄或组件内部短暂状态，不执行异步、不读业务数据。
    pub fn on_press_with(self, action: impl Fn() -> M + 'static) -> Self;
    /// 语义 id 与关系（相对当前语义作用域，见 §6.6）。
    pub fn semantic_id(self, id: impl Into<SemanticId>) -> Self;
    pub fn labelled_by(self, id: impl Into<SemanticId>) -> Self;
    pub fn described_by(self, id: impl Into<SemanticId>) -> Self;
    pub fn error_message(self, id: impl Into<SemanticId>) -> Self;
    pub fn controls(self, id: impl Into<SemanticId>) -> Self;
    pub fn expanded(self, expanded: bool) -> Self;
}
```

- 内容闭包在挂载、重建以及 hover/pressed/focus-visible/父层属性变化时重新求值，返回该控件当前状态的视觉子树（通常是 `Box`/`Surface` + `Text` + 图标）。因此组件对 `accent/danger` 等需要状态专用 token 的表面可以在闭包里按 `InteractionState` 选 `ACCENT_HOVER`/`ACCENT_PRESSED` 等语义句柄；中性表面也可在这一层选择状态层，而不需要页面参与。闭包不产生消息、不改业务状态；它只读 `InteractionState` 与组件捕获的数据。
- 激活键按语义角色：`Button`/`Link` 为 Enter 立即激活、Space 在内部释放时激活；`CheckBox`/`Switch`/`RadioButton` 为 Space；`ListItem`/`MenuItem`/`Option` 为 Enter 或 Space；不显示可按压反馈的节点不绑定激活键。指针在命中区内按下并在内部释放才激活，拖出取消；disabled/loading 不进入激活、不产生任何回调。
- 状态层与动效：`InteractionState` 是状态源；状态层叠画、颜色过渡与减少动态效果遵循 color-surfaces 与 motion 文档，由原语/状态层子系统实现，组件闭包只负责选择基础语义句柄。

### 3.2 焦点原语 `FocusScope<M>` 与 roving

```rust
pub struct FocusScope<M: Clone + 'static> { /* 私有 */ }

impl<M: Clone + 'static> FocusScope<M> {
    pub fn new(content: impl Into<Element<M>>) -> Self;
    /// 组内只有一个 Tab 停靠点；方向键在启用的可聚焦项间移动。FollowFocus：焦点移动同时激活该项
    /// （RadioGroup、Tabs）；OnConfirm：移动只改活动焦点，Enter/Space/指针才激活（Menu、Listbox）。
    pub fn roving(self, config: RovingFocus) -> Self;
    /// 模态焦点陷阱；关闭/卸载时把焦点归还给打开者（若仍存在）。
    pub fn trap(self, trap: bool) -> Self;
    /// 组语义：RadioGroup / TabList / List / Menu / Dialog 等角色与名称、描述、关系。
    pub fn role(self, role: Role) -> Self;
    pub fn name(self, name: impl Into<String>) -> Self;
    pub fn description(self, description: impl Into<String>) -> Self;
    pub fn semantic_id(self, id: impl Into<SemanticId>) -> Self;
    pub fn labelled_by(self, id: impl Into<SemanticId>) -> Self;
    pub fn described_by(self, id: impl Into<SemanticId>) -> Self;
    pub fn error_message(self, id: impl Into<SemanticId>) -> Self;
}

#[non_exhaustive] pub enum RovingAxis { Vertical, Horizontal, Both }
#[non_exhaustive] pub enum RovingActivation { FollowFocus, OnConfirm }

/// roving 键位配置的闭集：轴、激活方式、是否首尾环绕、是否绑定 Home/End、是否启用首字符 typeahead。
#[derive(Clone, Copy, Debug)]
pub struct RovingFocus { /* 私有 */ }

impl RovingFocus {
    pub fn new(axis: RovingAxis, activation: RovingActivation) -> Self;
    pub fn wrap(self, wrap: bool) -> Self;          // 默认 true
    pub fn home_end(self, bound: bool) -> Self;     // 默认 true；RadioGroup v0 为 false
    pub fn typeahead(self, enabled: bool) -> Self;  // 默认 false；Menu/Listbox 为 true（按可见标签前缀）
}
```

- roving 组的键盘、typeahead 与活动项规则以 `radio-group.md`、`listbox.md`、`kernel-components.md` 的对应组件为准；`FocusScope` 只提供组语义、单一 Tab 停靠点、方向键/Home/End/typeahead 的移动、激活方式与焦点环/活动高亮所需的状态。组内选项仍是 `Pressable`（或列表行），活动项不进入业务值。
- 逻辑焦点与真实焦点：组内实际焦点停在组容器上，活动项通过活动后代关系暴露给辅助技术；选项不是 Tab 停靠点。焦点离开再进入时，停靠点按当前选中项优先（`FollowFocus` 组）或首个启用项计算。
- `trap(true)` 只用于模态（`Dialog`）；陷阱内的 Tab 循环、Esc 关闭与关闭后焦点归还由浮层原语与焦点子系统共同实现；非模态浮层（Menu、Popover、Select）不做焦点陷阱，关闭后焦点回到触发者。

### 3.3 文本输入原语 `TextInput<M>`

编辑内核是纯值 `TextInputModel`（`&mut self`，见 text-input.md）；页面持有的是共享句柄 `TextInputState`（包装一个 `TextInputModel`，`Clone`、`&self`、内部可变），由 M4 文本输入接线交付。`TextField`/`TextArea` 由 `TextInput` 原语加字段框架组合而成。

```rust
// gelv_ui::text_input（根重导出；组件契约里的 TextInputState 即此）
#[derive(Clone)]
pub struct TextInputState { /* 私有：共享句柄，包装 TextInputModel */ }

pub struct TextInput<M: Clone + 'static> { /* 私有 */ }

impl<M: Clone + 'static> TextInput<M> {
    /// 单行/多行由句柄决定（single_line/multiline）；行数与可见行数由 TextArea 的布局约束给出。
    pub fn new(state: TextInputState) -> Self;
    /// 文本的排版角色与语义 tone（字段框架由组件在外围组合）。
    pub fn text_role(self, role: TextRole) -> Self;
    pub fn tone(self, tone: TextTone) -> Self;
    pub fn placeholder(self, text: impl Into<String>) -> Self;
    pub fn disabled(self, disabled: bool) -> Self;
    pub fn read_only(self, read_only: bool) -> Self;
    pub fn invalid(self, invalid: bool) -> Self;
    pub fn on_change(self, message: M) -> Self;   // 已提交文本变化；无载荷，应用读 state.text()
    pub fn on_submit(self, message: M) -> Self;   // TextField 的 Enter；TextArea 由组件决定是否启用主修饰键+Enter
    pub fn on_focus(self, message: M) -> Self;
    pub fn on_blur(self, message: M) -> Self;
    pub fn semantic_id(self, id: impl Into<SemanticId>) -> Self;
    pub fn labelled_by(self, id: impl Into<SemanticId>) -> Self;   // 字段 label 的语义 id
    pub fn described_by(self, id: impl Into<SemanticId>) -> Self;  // 字段说明的语义 id
    pub fn error_message(self, id: impl Into<SemanticId>) -> Self; // 字段错误的语义 id
}
```

- `TextInput` 负责：接收焦点与键盘/IME/指针选区的接线、编辑命令与事务、光标/选区/preedit 绘制与滚入、只读/禁用行为、textbox 的语义（名称、描述、值、选区、只读、无效、禁用）与 SetValue 动作、滚动到光标可见、失焦提交/取消组字的规则。它不负责：字段标签/说明/错误布局、清除按钮（组件用 `Pressable` + `on_press_with` 写回 `set_text("")` 并发 `on_change`）、提交按钮、业务校验；这些属于字段框架与页面。
- `TextField`/`TextArea` 在 `TextInput` 外包字段框架（标签、说明、错误消息区、必填/只读/禁用、前后图标、清除动作），用相对语义 id 建立 label/description/error 关系；字段的布局稳定与错误让位遵循 field-framework.md。
- 焦点与 IME 组字优先于快捷键；组字期间方向键/Enter/Esc 先给输入法；失焦时按 text-input.md 的规则提交或取消组字。`TextInputState` 是已提交文本的唯一数据源：`on_change` 无载荷，应用在读消息时取 `state.text()`。

### 3.4 浮层与 Toast 原语的接口要求

`Dialog`、`Popover`、`Menu`、`Select`、`Tooltip`、`Toast` 是 M5 组件；它们落到 M4 浮层原语提供的节点上。原语的精确 builder 名由浮层子系统任务冻结，组件层依赖下列契约：

- 触发者与浮层内容成对出现：浮层节点携带触发者的锚定关系、内容子树、首选位置与避让要求；运行时把浮层内容提升到每窗口唯一的浮层宿主，按 `layer.popover`/`layer.modal`/`layer.toast` 与父链顺序绘制和接收输入。
- 打开状态是父层 `bool` 属性；浮层节点接受 `open`、关闭请求回调 `on_dismiss: impl Fn(DismissReason) -> M` 与所需策略（`dismiss_on_escape`、`dismiss_on_outside_press`、`focus_content`、`show_close_button` 等由组件映射为原语属性）。同一次关闭请求只产生一条消息的规则（设了 `on_dismiss` 只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`）由组件在组合时确定唯一的关闭回调，原语只调用一次。
- 模态（`Dialog`）设置遮罩、焦点陷阱与背景 inert，初始焦点进入内容或第一个可交互项，关闭并在退场结束后把焦点归还打开者；锚定/避让/翻转/平移与视口约束、焦点归还、退场期间不可交互、结束后卸载属于原语与运行时。
- `ToastHost` 以节点形式出现在视图树中，运行时把它提升到 `layer.toast` 区域；队列、堆叠、计时、暂停、模态暂缓与 polite/assertive live region 由 `ToastHostState<M>` 与宿主持有，不进入普通布局；动作触发与移除通知产生组件契约规定的消息。计时与暂停使用注入的 `Clock`，其下一个到期时间参与帧调度。

### 3.5 组件的展开示例

- `Button`：`Pressable::new(|state| 视觉子树)` + `role(Role::Button)` + 名称（label）+ `disabled`/`loading` + `focus_radius` + `on_press(message)`；图标由 `Icon` 原语作为内容放进闭包，图标装饰隐藏。`IconButton` 同样组合，名称由 `AccessibleName` 给出。
- `Checkbox`/`Switch`：`Pressable` + 角色 `CheckBox`/`Switch` + `checked` 状态；激活消息在组件转换时按“下一次值”计算（`Checkbox` 在 `indeterminate` 时下一次为选中），因此 `on_change` 的映射闭包属于组件数据，`Pressable` 只负责激活。标签文本放在 `Pressable` 内容里，整块命中区可点。
- `RadioGroup`/`Tabs`：`FocusScope`（`FollowFocus`，Radio 不绑定 Home/End 与 typeahead，Tabs 绑定左右键与 Home/End）+ 每个选项的 `Pressable`（角色 `RadioButton`/`Tab`，`checked`/`selected` 状态）；激活消息映射到 `on_change(value/key)`。Tabs 只挂选中标签的面板。
- `Menu`/`Listbox（`Select` 展开列表）`：`FocusScope`（`OnConfirm`、typeahead、Home/End）+ `Pressable` 选项（角色 `MenuItem`/`Option`，`selected` 状态）；活动项与选中项分离由 `FocusScope`/`Listbox` 契约提供；关闭与焦点归还由浮层原语提供。
- `ListRow`：`Pressable`（角色 `ListItem`，`selected`/`disabled` 状态）+ `leading`/`trailing` 槽位与纯文本字段；放在 `VirtualList` 中时行不建立自己的 Tab 停靠点，由列表的焦点作用域 roving 托管。
- `Dialog`：`FocusScope`（`trap(true)`、角色 `Dialog`、名称=标题、描述=可选描述）+ 模态浮层原语 + 内容/actions 槽位；关闭按钮与 actions 中的按钮各自是 `Pressable` 组件（Button/IconButton），各自发消息。
- `Image`：图像节点（来源句柄 `ImageSource`、alt/装饰、适合模式、圆角、尺寸/纵横比、`on_load`/`on_error`）；解码与缓存属于图像子系统，`Image` 组件只组合节点与参数。
- `Spinner`/`Progress`：非交互展示；可见加载/进度语义、减少动态效果由原语与动效运行时提供，不产生业务消息。

页面不接触上述交互原语；它们与布局原语同属基座层公开 API（组件构造面）。页面只通过内核组件与布局原语得到 `Element<M>`。

## 4. 事件、消息、更新与重建

### 4.1 视图函数与更新函数

页面以一对函数交给宿主：视图函数 `view(&S) -> Element<M>` 是显式状态的纯函数，更新函数 `update(&mut S, M, &MessageSender<M>)` 是唯一修改应用状态的地方。两者都拥有 `'static` 生命周期并在 UI 线程上运行；`S`、`M` 不要求 `Send`/`Sync`，只有跨线程回投消息时才需要 `M: Send`（见 §5.1 的 `MessageSender`）。

- 视图函数只读 `&S`：不修改状态、不读全局可变值、不做 IO、不发消息、不等待异步。它把需要移入回调的数据（`Arc`、句柄克隆、复制值）显式克隆进闭包。视图函数与更新函数都不接触窗口、GPUI 类型、主题快照或渲染上下文。
- 更新函数收到一条消息，同步修改 `&mut S`，可以在其中克隆 `MessageSender<M>` 启动后台工作（线程、执行器或应用自有任务），也可以什么都不做。它不直接调用视图函数：运行时在当前批消息全部处理完后调用一次 `view(&S)`。
- 命令与异步属于应用：运行时没有命令类型、没有执行器、没有超时与重试策略。后台工作完成、失败或重试后，调用 `sender.send(M)` 把结果变成一条新消息；消息按到达顺序进入同一队列，由运行时更新状态并重建。
- 没有全局可变状态，也没有全局主题或全局消息总线：状态、主题、UiScale、过渡运行时、消息队列、浮层宿主与 Toast 队列都属于一个宿主实例（一个窗口）。卸载宿主后其 `MessageSender` 仍可被后台任务持有，`send` 变成无操作（消息丢弃，不 panic）。

### 4.2 事件来源与处理

运行时把每类输入归一到一组命令；命令要么只改变组件上下文的短暂状态（可能只重算该交互子树并请求一帧），要么调用组件回调得到一条消息（入队）。原始指针、键盘、IME 事件不交给页面。

| 来源 | 运行时/原语处理 | 产出 |
| --- | --- | --- |
| 指针移动 | 用最终布局与有效裁剪做命中；hover 目标变化才更新 hover 状态 | 短暂状态；不发消息 |
| 指针按下/释放 | Pressable：命中区内按下显示 pressed，释放且仍在内部才激活；拖出取消；指针捕获归原语（滚动条、分隔条） | 激活时一条回调消息（若绑定） |
| 指针拖拽 | 滚动条、SplitPane 分隔条等按原语规则写入 `ScrollState`/`SplitState`；按钮拖出不激活 | 原语写句柄；可选 on_resize/on_scroll 消息 |
| 键盘 | 焦点系统按 Tab 顺序、roving 组、组件键位（Enter/Space/方向键/Home/End/Esc）、模态作用域分发；输入法组字优先于快捷键 | 激活/移动/关闭请求；只移动焦点的键不发业务消息 |
| 输入法 | 适配层归一为组字/提交/取消；进入 `TextInputState` 的 `TextInputModel`；preedit 不写已提交缓冲 | 提交时一次 on_change；取消不发 |
| 滚动 | 滚轮/触控板/键盘/滚动条驱动 `ScrollState`；滚动链、边界夹取、滚动锚定、焦点滚入由滚动子系统处理 | 可选 on_scroll：可节流，一帧至多一次；最终 `offset()` 准确 |
| 定时器与动效 | 注入的 `Clock` 驱动 `TransitionRuntime` 与 Toast/Tooltip 计时器；到期推进过渡、触发超时/移除 | 过渡完成可能改变挂载树；Toast 超时/移除消息 |
| 浮层关闭请求 | Esc、外部点击、关闭按钮、触发者切换、锚点丢失经浮层原语产生 `DismissReason` | 组件映射为 `on_dismiss(reason)` 或 `on_open_change(false)`（二选一）；焦点归还 |
| 异步完成回投 | `MessageSender::send(M)` 入队并唤醒运行时 | 一批消息，触发更新与重建 |
| 图像加载/失败 | 图像子系统完成解码后、且来源仍挂载且未被替换，才产生回调 | 每个来源请求至多一次 on_load/on_error |
| Toast 动作/移除 | Toast 宿主激活动作按钮或某条结束时 | 动作消息（若绑定）与 `on_remove(ToastId, ToastEndReason)` |
| 语义动作（UIA） | Invoke/Toggle/SetValue/Scroll 等经语义节点校验后派发到与指针/键盘相同的命令 | 与对应输入相同的消息 |
| 窗口尺寸/DPI 变化 | 不产生消息；重算视口/UiScale，重新选择 Adaptive 方案并重建布局 | 无业务消息；状态与句柄保留 |

- disabled/loading 的控件不进入激活路径：不调用回调、不发消息、不移动焦点；loading 不销毁焦点与尺寸。
- 同一用户动作只产生一条消息（Toast 动作触发按 toast.md 另有移除通知的两条协议除外）；事件被消费后不再冒泡到全局快捷键。
- 指针移动未改变 hover/活动目标、滚轮到边界、重复的失焦/聚焦尝试等不产生帧请求与消息。

### 4.3 消息队列、批处理与同帧合并

运行时持有一个先进先出的消息队列。输入回调同步返回的 `M`、定时器到期产生的消息与 `MessageSender::send` 的消息都进入同一队列；回调不直接调用更新函数。

1. **入队**：一次输入事件按确定顺序调用至多一组回调，产生的消息依次入队；异步/定时器消息在到达时入队并唤醒运行时。
2. **批处理**：运行时在有消息时逐条取出消息调用 `update(&mut S, msg, &sender)`；更新函数运行期间新入队的消息（包括它是自己 `send` 的）进入下一批，不在本次调用栈里递归触发更新。
3. **重建与出帧**：当前可处理的批全部处理完后调用一次 `view(&S)`、校验并挂载；若还有待处理消息，继续下一批与下一次重建，直到队列为空或达到每帧的处理上限（上限由运行时实现固定，建议 256 条消息），剩余的留到下一帧继续，保证消息最终按顺序处理且 UI 不会因应用自激消息而饿死渲染。
4. **同一帧合并**：一帧之内可以处理多批消息与多次视图重建，但只布局、绘制并提交一帧；同一批内的多条消息合并为一次重建。没有消息、没有输入、没有活动过渡或到期计时器时不请求帧。

### 4.4 重建、身份与状态保持

元素树是描述值，运行时每次重建都从 `view` 得到一棵新树并挂载；它不原地修改旧树。重建时父层持有的业务状态与句柄不丢，短暂状态与焦点按身份对齐。

**身份**：运行时为挂载节点分配稳定身份，规则是——虚拟列表项用稳定 key `K`；绑定父层交互句柄的控件（`TextInputState`、`ScrollState`、`SplitState`、`VirtualListState`、`ToastHostState`）优先以句柄身份识别（同一个句柄跨重建、跨 Adaptive 方案切换仍是同一控件）；其余节点用“父身份 + 子项声明顺序”的路径。语义 id 只用于无障碍关系，不决定焦点身份。

**保持规则：**

- 父层句柄：`TextInputState` 的缓冲区、选区、IME 组字与撤销历史，`ScrollState`/`VirtualListState` 的偏移、锚点与活动 key，`SplitState` 的比例，`ToastHostState` 的队列、可见项、计时与播报状态，都随句柄跨重建保留；重建只重新绑定，不重置。同一 `TextInputState` 同时被两个已挂载控件绑定是挂载期诊断；未挂载的 Adaptive 方案与未选中的 Tabs 面板不绑定句柄，也不触发该诊断。
- 焦点与短暂状态：hover、pressed、focus-visible、焦点、roving 活动项、滚动条自动显隐、分隔条拖动、Tooltip 延迟、浮层退场进度与过渡轨道按身份保留。焦点控件仍在且启用时保持焦点与 focus-visible；被卸载、禁用或移出可见树时按 focus-keyboard 回退到最近合法祖先、浮层打开者或窗口默认焦点，不留在失效节点上。
- 弹窗与浮层的打开状态是父层 `bool`；父层把它设为 `false` 后浮层进入 Closing，退场结束才卸载；重建不会重新开始已开始的退场，也不会重复进入。关闭后焦点归还打开者（仍存在时）。
- Adaptive 与 Tabs：只挂载选中分支；方案切换或标签切换时，父层状态与句柄保留，短暂状态按身份保留；新分支中没有原焦点节点时按回退规则处理，新分支中有绑定同一 `TextInputState` 的输入控件时焦点恢复到它；滚动锚点由滚动子系统按 `ScrollState` 保持。未选分支不布局、不命中、不进语义树、不参与句柄绑定。
- 虚拟列表：被实现的项是“视口可见项 + overscan + 固定项”；固定项包括当前活动项、持有焦点或正在 IME 组字的项、作为打开浮层锚点的项。项构建闭包只对被实现的索引调用，`key_at` 用于被实现索引与按 key 定位；被回收的项释放其元素、回调、短暂状态与未完成的过渡，图像解码与加载回调随卸载取消；选中、活动与滚动锚点按稳定 key 保留，活动项滚出视口或被回收后仍保留逻辑焦点，滚回或键盘移动到它时重新实现并滚入视野。
- loading/disabled：不激活、不发消息；为当前焦点控件设置 disabled 前先确定焦点去向；loading 保持焦点与尺寸。
- 失效回调：回调只属于产生它的那棵已挂载树。重建后旧树的回调被丢弃，输入只分发给当前命中或焦点节点；未选分支、被回收的列表项、已关闭浮层与已卸载组件的回调不再被调用。已经由回调返回并入队的消息是有效消息，照常处理；`MessageSender` 的消息属于应用层，与元素是否挂载无关。
- 过渡轨道以“身份 + 属性”命名；同一轨道在重建后继续，重定向从当前值续接，不因重建跳变或重新开始（motion.md）。

## 5. 视图宿主与帧调度

### 5.1 视图宿主入口 `ViewHost<S, M>`

```rust
// gelv_ui（根重导出）
pub struct ViewHost<S: 'static, M: Clone + 'static> { /* 私有 */ }

impl<S: 'static, M: Clone + 'static> ViewHost<S, M> {
    /// 显式主题、初始状态、纯视图函数与消息更新函数；默认应用缩放 1.0、SystemClock、
    /// 减少动态效果取宿主对系统设置的读取。
    pub fn new(
        theme: Theme,
        state: S,
        view: impl Fn(&S) -> Element<M> + 'static,
        update: impl FnMut(&mut S, M, &MessageSender<M>) + 'static,
    ) -> Self;
    /// 应用缩放（100% = 1.0、125% = 1.25、150% = 1.5、200% = 2.0）；非法值在 run 时报错，不 panic。
    #[must_use]
    pub fn with_app_scale(self, app_scale: f32) -> Self;
    /// 显式覆盖减少动态效果（测试与确定性环境总是注入）。
    #[must_use]
    pub fn with_reduced_motion(self, reduced: ReducedMotion) -> Self;
    /// 注入单调时钟（默认 SystemClock；确定性测试用 Arc<ManualClock>）。
    #[must_use]
    pub fn with_clock(self, clock: Arc<dyn Clock + Send + Sync>) -> Self;
    /// 打开窗口、构建初始视图并运行到窗口关闭；作者错误或运行时失败返回可读的 UiError。
    pub fn run(self) -> Result<(), UiError>;
}

/// 可克隆的消息投递句柄：入队并唤醒运行时，不直接调用 update。
#[derive(Clone)]
pub struct MessageSender<M: Clone + 'static> { /* 私有 */ }

impl<M: Clone + 'static> MessageSender<M> {
    /// 在 UI 线程或（M: Send 时）任意线程投递一条消息；宿主结束后的投递是无操作。
    pub fn send(&self, message: M);
}
```

- **与 `Host` 共存**：`Host::new(theme, Box).with_app_scale(f32).run()` 保持不变，用于静态 Box 场景与原语夹具；`ViewHost` 是带消息的页面元素树入口。`Host` 不增加 view/update 方法，两个入口共用适配层的窗口、字体注册与主题/UiScale 处理，互不替代。
- **主题与 UiScale**：主题是宿主创建时注入的已预热快照，一个宿主运行期间不变；切换主题即换一份快照并重新创建宿主（“跟随系统外观”由应用外壳在创建宿主前选择 profile；陈列室的四主题矩阵由分场会话或后续的主题切换入口覆盖）。有效 `UiScale = 系统 DPI × app_scale`；系统 DPI 来自窗口，窗口 DPI 变化时适配层用 `UiScale::recompute(previous_system_dpi, new_system_dpi, None)` 重算并整窗重建约束与布局，不做局部缩放；应用缩放变化在第一版只在创建宿主时给出。
- **减少动态效果与时钟**：默认由适配层读取系统“减少动态效果”设置；`with_reduced_motion` 显式覆盖。测试与确定性环境总是显式注入 `ReducedMotion` 与 `ManualClock`。时钟只通过 `Clock` 读取，驱动过渡运行时与 Toast/Tooltip 计时；不读系统墙钟做动画判定。减少动态效果不改变状态语义、焦点、命中区与 Toast 时长（toast.md）。
- **窗口与单窗口边界**：第一版一个 `ViewHost` 打开一个可调整大小的真实窗口，初始逻辑视口 1280×800；窗口大小变化触发整窗重排与 Adaptive 重新选择，状态与句柄保留。窗口关闭后 `run` 返回 `Ok(())`，挂载树、消息队列、过渡与计时器随之释放，`MessageSender` 之后的投递是无操作。一个进程只启动一次 GPUI 应用（与现有测试环境相同），多窗口与多顶层（命令面板等）留给后续扩展：每个窗口各自拥有主题、UiScale、消息队列、浮层宿主与 Toast 队列，不共享可变全局状态。
- **错误**：`run` 在打开窗口前检查应用缩放等参数；初始视图的 `validate()` 或挂载诊断失败、后续重建的诊断失败、字体/窗口/渲染基础设施失败都返回 `Err(UiError)`（可读消息）。作者错误不进入业务错误通道，也不以空白窗口继续运行。
- **`MessageSender<M>` 的线程语义**：句柄内部是共享队列与唤醒回调；当 `M: Send` 时它自动是 `Send + Sync`，可克隆给后台线程/任务；当 `M` 不是 `Send` 时只能在 UI 线程使用。`send` 入队并请求一帧（或唤醒事件循环），从不在调用线程同步执行 `update`；队列保持到达顺序。

### 5.2 帧调度

运行时只在有工作可做时请求帧；空闲时不轮询、不持续渲染，空闲窗口在一段时间内的帧数为 0（与现有 `run_hold` 的 idle 语义一致）。请求帧的来源：

1. 输入事件改变了短暂状态（hover、pressed、focus-visible、拖拽）或产生了消息；
2. 消息队列非空：处理一批消息、更新状态、重建视图；
3. 过渡运行时非空闲：下一帧时间取 `TransitionRuntime::next_deadline()`，每帧用注入的 `Clock` 调用 `tick(now)`，完成时 `poll_completed()` 并执行完成动作（浮层退场结束卸载、焦点归还等）；空闲（`is_idle()`）后不再为自己的轨道请求帧；
4. 计时器：Toast 自动消失与暂停/恢复、Tooltip 延迟、滚动条淡出等待等使用同一注入时钟，运行时取最近到期时间参与调度；
5. `MessageSender::send` 或适配层的唤醒：入队后请求一帧；
6. 窗口尺寸/DPI/缩放变化、图像解码完成或失败（仅仍挂载的来源）、语义动作等。

每帧的顺序：读取 `now = clock.now()` → 推进过渡与到期计时器 → 处理到期完成动作 → 按 §4.3 处理消息批（含重建；重建后重新校验）→ 对变更做布局 → 绘制提交 → 计算下一个截止时间（过渡与计时器的最小值）；没有截止时间与待处理消息时不预约下一帧。重建不会重置过渡：同一“身份 + 属性”的轨道继续并按当前值重定向；减少动态效果下状态立即成立，不产生过渡帧，也不改变计时规则。

### 5.3 测试环境扩展

真实窗口的确定性测试需要直接驱动 `view/update` 运行时，而不是只画静态 Box 场景。`testing` 模块（仅 `test-support`）在现有 `InputScript`/`CapturedImage`/`GeometryReport` 之上扩展一个会话入口；它复用同一运行时（同一挂载、消息、焦点、布局与绘制路径），不开测试专用后门。候选形状（精确签名由测试环境任务冻结）：

```rust
// gelv_ui::testing（仅 test-support）
pub struct ViewSession<S: 'static, M: Clone + 'static> { /* 私有 */ }
impl<S: 'static, M: Clone + 'static> ViewSession<S, M> {
    pub fn new(
        theme: Theme,
        ui_scale: UiScale,
        reduced_motion: ReducedMotion,
        clock: Arc<ManualClock>,
        state: S,
        view: impl Fn(&S) -> Element<M> + 'static,
        update: impl FnMut(&mut S, M, &MessageSender<M>) + 'static,
    ) -> Result<Self, UiError>;
    pub fn sender(&self) -> MessageSender<M>;
    pub fn state(&self) -> &S;
    /// 以真实窗口输入路径派发脚本（点击/按键/滚轮；IME 与指针移动步骤由文本输入与测试任务扩展 InputStep）。
    pub fn run_script(&mut self, script: &InputScript) -> Result<InputReport, UiError>;
    /// 推进注入的 ManualClock 并处理到期过渡/计时器与消息，不真实等待。
    pub fn advance_clock(&mut self, by: Duration) -> Result<(), UiError>;
    /// 当前帧图像、元素几何（按身份路径/稳定 key）与语义树快照；不修改状态。
    pub fn capture(&mut self) -> Result<ViewCapture, UiError>;
}

pub struct ViewCapture {
    pub image: CapturedImage,
    pub geometry: ViewGeometry,
    pub semantics: Option<Snapshot>,
}

/// 元素树几何报告（新增）：按元素身份路径与列表项稳定 key 报告 border box、内容区、基线、裁剪与浮层位置。
/// 不改既有 Box 场景的 `GeometryReport` 与 16 个基线；精确字段由测试环境任务冻结。
pub struct ViewGeometry { /* 私有 */ }
```

需求：固定 1280×800 逻辑视口与显式主题/UiScale/减少动态效果/时钟；一个测试二进制一次应用运行（多次脚本复用同一会话，一如现有 `RenderSession`）；输入脚本走真实命中、焦点与消息路径；测试可注入 `MessageSender` 模拟异步完成；可读回状态与语义快照。几何读回使用新增的 `ViewGeometry`（与 `ViewCapture` 一起，lead 裁定）：按元素身份（路径与列表项稳定 key）报告 border box、内容区、基线、裁剪与浮层位置；既有 Box 场景的 `GeometryReport` 与 16 个基线保持不变。`InputStep` 扩展指针移动与 IME 步骤。语义快照来自格律语义构造层的确定性导出。失败时保留实际图像、差异图、几何、语义树与消息/事件日志。

## 6. 渲染与子系统接线

### 6.1 从元素树到一帧

1. **构建**：`view(&S)` 得到 `Element<M>`。
2. **校验**：`Element::validate()` 通过；失败即放弃挂载并报告 `UiError`。
3. **挂载**：遍历元素树——解析 `Adaptive` 选中方案与 `Tabs` 选中面板（只挂选中分支）；绑定父层交互句柄（检查单一绑定）；对 `VirtualList` 只对被实现的索引调用 `key_at`/`item`；把浮层与 `ToastHost` 节点登记到窗口浮层宿主；按身份对齐短暂状态；为 `Pressable` 求值内容闭包（传入 `InteractionState`）；建立焦点图与语义节点骨架；记录诊断。
4. **布局**：按 Box 协议测量与排布所有已挂载子树；`Text` 由排版层塑形、断行、测量、省略并给出基线；`Scroll` 视口内容在滚动轴获得无界或足够的可用空间；`Split` 分配两个窗格并尊重最小尺寸；`Adaptive` 选中方案参与布局；浮层内容按锚点与视口约束测量定位；计算命中矩形与语义 bounds。
5. **绘制**：按层与顺序输出场景——基础层（容器背景/边框/圆角/裁剪、状态层、文本字形运行、图像、图标）；窗口级焦点环层（不被滚动或圆角裁剪吞掉）；滚动条与滚动渐隐层；浮层宿主按 `layer.popover`/`layer.modal`/`layer.toast` 与父链顺序绘制（含遮罩、模态、Toast 区域）。所有颜色/尺寸/圆角/阴影/时长只经已预热主题快照与 token 解析；适配层把场景转成 GPUI 元素并绘制，GPUI 类型不越过适配层。
6. **语义**：用最终 bounds 完成语义树，导出快照供测试与 UIA 桥；语义动作用同一份挂载节点与命令逻辑分发。

### 6.2 焦点、键盘、指针与命中

- 命中测试与绘制共用同一份最终几何与有效裁剪；阴影与焦点环不参与命中；指针捕获（按钮在内部释放才激活、滚动条与分隔条的拖拽）由原语/指针子系统管理，捕获丢失按取消处理。
- 焦点顺序取已挂载树的逻辑顺序；复合控件是一个焦点作用域（`FocusScope`），Tab 进入组只停在一个项；模态内的 Tab 循环、背景 inert 与关闭后焦点归还由焦点与浮层子系统共同实现；指针点击与键盘/辅助技术动作走同一命令路径。
- 键盘激活键按角色；`Esc` 由当前焦点所在的浮层/模态处理并产生关闭请求；输入法组字优先于编辑键与快捷键；应用快捷键作用域与焦点上下文由焦点子系统提供，组件不注册全局热键。
- 焦点环由焦点子系统在窗口级焦点层绘制，形状取 `Pressable` 声明的圆角 token 或内容圆角；窗口级绘制保证不被滚动容器、圆角容器或相邻表面裁剪。

### 6.3 滚动与虚拟化

- `Scroll` 节点持父层 `ScrollState`；运行时把滚轮、触控板、键盘滚动、滚动条拖动与程序化滚动统一交给滚动子系统；滚动条 overlay 绘制不占布局；滚动锚定、滚动链与最小必要滚入视野遵循 scrolling.md。
- `VirtualList` 复用同一套视口机制与 `VirtualListState<K>`；被实现的索引集合是“可见项 + overscan + 固定项”（活动项、焦点或 IME 组字项、浮层锚点项）。`key_at` 与 `item` 只对被实现索引调用，未实现项只保留逻辑计数与估计高度；滚动或数据变化后按稳定 key 重定位选中、活动项与锚点；回收释放元素、回调、短暂状态与未完成过渡，图像解码随卸载取消；活动项被回收仍保留逻辑焦点，重新实现时恢复。列表容器与已实现的项向语义层暴露总数与序号（`Collection`），未实现项不丢计数。
- 滚动条淡出、平滑滚动与焦点环过渡由动效运行时驱动；只有活动过渡/滚动期间才请求帧。

### 6.4 浮层与 Toast

- 浮层节点由运行时提升到每窗口唯一的浮层宿主，不参与普通布局与普通祖先的裁剪；锚点取触发者最终 border box；避让、翻转、平移、视口约束、浮层内滚动与超长限高遵循 overlays.md。
- 层级由层 token、打开顺序与父链决定；只有最上层相关链接收指针/键盘/辅助技术；模态（`Dialog`）带遮罩、背景 inert 与焦点陷阱，初始焦点进入第一个可交互项，关闭后焦点归还打开者；关闭请求产生 `DismissReason`，组件的唯一关闭回调发一次消息；`open=false` 进入 Closing，退场结束才卸载；退场期间不可交互。
- `ToastHost` 节点提升到 `layer.toast` 区域；可见堆叠、等待队列、模态暂缓、计时与暂停、polite/assertive live region 由 `ToastHostState<M>` 与宿主持有；Toast 不在普通布局里，不抢焦点；动作与移除通知按 toast.md 产生消息；计时器使用注入 `Clock` 并参与帧调度。
- 浮层宿主、定位、模态、关闭动画与 Toast 区域的实现属于浮层子系统；运行时负责收集节点、挂载/卸载、层级与输入路由；M5 组件负责把属性与消息映射到浮层原语。

### 6.5 语义树与 UIA

- 语义节点来自已挂载元素上的语义属性（角色、名称、描述、状态、动作、关系、bound、集合、范围、live、inert）与布局后的最终 bounds；结构是逻辑阅读顺序。`TreeBuilder` 校验后得到不可变语义树，`Snapshot` 是确定性的测试与桥接输入。
- 语义动作（Invoke、Toggle、Select、Expand/Collapse、SetValue、Scroll、Focus 等）由运行时实现的 `ActionHandler` 派发到与指针/键盘完全相同的挂载节点命令；动作只产生与对应输入相同的消息，不另写一套业务逻辑。模态作用域与 inert 内节点不可动作。
- 静态文本（标题、说明、状态消息）由 `Text` 节点显式携带语义节点（GPUI 的 UIA 不自动暴露静态文本）；`Dialog` 以模态语义与顶层窗口映射暴露；虚拟列表的总数、序号、焦点与选中在语义层保持正确；Toast 与字段错误各自拥有唯一的 live 播报者，不重复播报。
- 平台桥：适配层把语义树映射到 GPUI 的 AccessKit/UI Automation（角色、名称、描述、值、状态、动作、bounds、焦点），`Dialog` 以带名称的顶层窗口语义暴露；真实窗口 UIA 冒烟与 Narrator 人工门禁仍是里程碑验收项。语义树快照来自格律语义构造层，不依赖 GPUI 测试平台。

### 6.6 语义 id、作用域与关系

- 语义 id 是相对标识（非空字符串，建议小写字母/数字/连字符），只在最近语义作用域内有意义；组件在自身根容器上声明作用域，并给内部节点（字段标签、说明、错误、组内项、面板）设置相对 id 与关系。运行时把作用域路径前缀到相对 id，生成全局唯一的 `NodeId`（例如字段根路径加 `/label`、`/input`、`/error`）；虚拟列表项与列表节点以稳定 key 分段，保证重排稳定。
- 关系（`labelled_by`、`described_by`、`error_message`、`controls`）在同一作用域内解析；目标必须存在且不自指，否则是挂载期诊断（可读 `UiError`）。组件只在目标存在时设置关系（如字段没有说明时不设 `described_by`）。
- 语义附着方法可在任意 `Element<M>` 上调用（`semantic_id`、`semantic_scope`、`labelled_by`、`described_by`、`error_message`、`controls`、`semantic_live`）；交互原语上的同名方法转发到同一份语义属性。页面不设置语义 id，组件与产品组件组合时使用相对 id，不要求页面传入。

### 6.7 子系统边界与接口需求

| 子系统 | 提供 | 对元素树/运行时的接口 |
| --- | --- | --- |
| 元素树（本契约） | `Element<M>`、节点模型、`validate()`、`UiError::new`、`Element::diagnostic`、语义附着、挂载协议、身份规则 | 节点枚举与内部挂载上下文在 `contract` 内只增不改；各原语模块注册节点类别与挂载/布局/绘制钩子 |
| 布局原语 | `HStack`/`VStack`/`Grid`/`Spacer`/`Adaptive` 与容器节点；`Adaptive` 只挂选中方案；低层带样式容器 `Frame<M>` 供 `Surface`/`Button`/`Badge` 等组件展开（token 表面/圆角/抬升/裁剪/内边距/对齐/子元素，不产生语义节点；页面应使用组件而非直接 `Frame`） | 走 Box 的 `ChildLayout` 钩子与 `allocate_fill`；按父约束的可用内联宽度选 `SizeClass`；未选方案不参与挂载、句柄绑定、命中与语义；`Frame` 降为带样式 Box + Stack/FrameLayout 子项并保持语义透明 |
| 排版与文本适配 | `Text` 原语（`Text::heading/title/body/bodystrong/label/caption/code(impl Into<String>)`、`TextTone`/`TextAlign`/`TextWrap`/`TextOverflow`，公开 `TextRole`；`Text` 不提供装饰性隐藏）；塑形/测量/断行/省略/基线/绘制；字体策略 | `Text` 转成文本节点（`Text → Element<M>` 由元素树任务提供；已塑形运行可在帧内重建）；盒测量通过 `LeafMeasure` 或等价测量回调接回 Box；文本不参与输入状态（输入由 `TextInput` 负责） |
| 焦点、键盘与指针 | 焦点模型、Tab 顺序、焦点可见性、组/roving/陷阱/归还、激活键、指针捕获与命中调度 | 焦点状态由运行时核心持有、焦点子系统执行命令；挂载树提供可聚焦节点、组与命中矩形；重建后按身份对齐并回退；焦点环输出到窗口级焦点层 |
| 状态层 | hover/pressed/focus-visible/disabled/loading/invalid/selected 状态模型、状态层着色与过渡 | 运行时/焦点给出交互状态，`Pressable` 把它作为 `InteractionState` 交给内容闭包；状态层与动效由状态层子系统消费 token 与 `TransitionRuntime` |
| 滚动与虚拟化 | `ScrollState`/`VirtualListState<K>`、视口、滚动条、锚定、惰性实现与回收 | 运行时持有 `Scroll` 节点并路由滚动/键盘/焦点滚入；虚拟列表在挂载阶段请求被实现项，回收释放；语义集合由列表暴露 |
| 浮层与 Toast | 浮层宿主、锚定/避让/层级、模态/inert/焦点陷阱与归还、关闭生命周期与 `DismissReason`、Toast 区域与 live region | 运行时收集并提升浮层节点、管理层级与输入路由、在退场结束后卸载；组件把属性/消息映射为浮层原语；Toast 计时接入 `Clock` 与帧调度 |
| 无障碍语义与 UIA | 语义模型（角色/状态/动作/关系/树/快照/动作校验与分发）、UIA/AccessKit 桥 | 运行时从挂载元素与最终 bounds 建语义树并实现 `ActionHandler`；动作走同一命令；快照供测试；桥在 `adapter` 内 |
| 文本输入接线 | 公开 `TextInputState` 共享句柄（包装 `TextInputModel`）、`TextInput` 原语、IME/光标/选区/滚入/textbox 语义与动作 | 运行时把焦点与 IME/键盘/指针命令路由给焦点的 `TextInput`；句柄跨重建保留；字段框架由 M5 组件在其外组合 |
| 动效运行时 | `TransitionRuntime`（`tick`/`is_idle`/`next_deadline`/`poll_completed`/`retarget`）、`ReducedMotion`、标准过渡目录 | 运行时每个窗口持有一个（或按消费者分开的）过渡运行时，轨道按身份+属性命名；下一帧时间取 `next_deadline`；减少动态效果下立即成立且不请求过渡帧 |
| 图像资源 | `ImageSource`、元数据、异步解码、取消、缓存、失败记录、拟合几何 | `Image` 节点在挂载时登记来源、卸载时取消；解码完成且来源仍匹配才重绘/发 `on_load`/`on_error`；布局预留盒子先于像素 |
| 运行时宿主与适配层 | `ViewHost<S, M>`、`MessageSender<M>`、运行时核心、GPUI 根视图、事件/IME/滚动/DPI 适配、帧调度 | 运行时核心与平台无关；适配层只做事件归一、绘制、主题/字体/窗口与唤醒；GPUI 类型不进入公共层 |
| 测试环境 | `ViewSession`（`run_script`/`advance_clock`/`capture`/`sender`/`state`）、`ViewGeometry`/`ViewCapture`（新增；不改既有 Box `GeometryReport`/16 基线）、语义/图像读回 | 复用同一运行时与真实窗口输入路径；`InputStep` 扩展指针移动、IME 等步骤；一个测试二进制一次应用运行 |
| M5 组件与陈列室 | `gelv_components` 的 26 个组件、组件测试、陈列室；`gelv_gallery` | 组件只通过公开原语构造 `Element<M>` 并实现 `Into`；不新增节点、不碰 GPUI/裸样式；组件行为测试用 `ViewSession`；陈列室与五段样例运行在 `ViewHost` 上 |

### 6.8 诊断、错误与验收

- `Element::validate()` 静态诊断、挂载期诊断与运行失败都用可读的 `UiError`；初始视图失败不让窗口进入运行循环；后续重建失败结束宿主并返回错误；测试可直接断言错误文本的关键词（组件名/字段/目标）。
- 运行时不吞掉诊断、不把作者错误渲染成空白界面；业务错误（校验失败、网络失败等）是应用状态，经属性回到组件，不进入 `UiError` 通道。

## 7. 边界与不变量

- 页面只持有 `Element<M>`、应用状态与消息；页面不接触节点表示、运行时上下文、GPUI 类型、裸样式、裸颜色、裸尺寸或公共 trait object。元素树是不透明值，不能 `match`，不能用手工节点构造。
- 消息是唯一从组件流向应用的数据；组件不同步等待业务结果，不读文件/网络，不改业务数据。异步工作由应用启动并经 `MessageSender<M>` 回投。
- 没有全局可变状态、全局主题、全局时钟或全局消息总线；状态、主题、UiScale、过渡、队列、浮层与 Toast 都属于宿主实例。
- 重建只换视图描述，不重置父层句柄、焦点（可保持时）、滚动锚点、IME/选区、分隔比例与 Toast 生命周期；未选分支与被回收项不绑定、不布局、不命中、不进语义；失效回调不送达。
- 校验是挂载的事务边界；disabled/loading 不激活、不发消息；同一动作只产生协议规定的一条消息。
- 空闲不请求帧；只有输入、消息、活动过渡/计时器、尺寸/DPI 变化、解码完成或异步唤醒才请求帧；过渡轨道与计时器都使用注入时钟；减少动态效果不改变语义与计时。
- 焦点、键盘、指针与语义（UIA）动作走同一份命令逻辑；语义树、几何、截图与事件日志可由确定性测试环境导出并回归。


