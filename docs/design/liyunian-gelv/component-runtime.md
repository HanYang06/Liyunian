
# 组件运行时与页面元素树

相关文档：[component-api.md](component-api.md) · [ui-foundation.md](ui-foundation.md) · [engineering-foundation.md](engineering-foundation.md) · [box-model.md](box-model.md) · [layout-responsive.md](layout-responsive.md) · [typography.md](typography.md) · [text-input.md](text-input.md) · [focus-keyboard.md](focus-keyboard.md) · [accessibility.md](accessibility.md) · [overlays.md](overlays.md) · [scrolling.md](scrolling.md) · [motion.md](motion.md) · [kernel-components.md](kernel-components.md)

## 1. 它是什么

组件运行时是格律基座里把“页面视图、应用状态与用户输入”连成闭环的那一层。它持有消息队列与视图宿主的窗口：按页面的视图函数把应用状态变成页面元素树，把输入事件经交互原语变成消息，再经应用的更新函数得到新状态并重建视图。页面元素树 `Element<M>` 是页面、产品组件、内核组件与基座之间唯一的视图值：页面与组件都只产出它，运行时只消费它。

运行时属于 `gelv/ui` 的原语与运行时部分；组件库 `gelv_components` 只通过 `gelv_ui` 的公开原语构造 `Element<M>`，不扩展节点种类，也不接触渲染器、GPUI 类型或原始样式。运行时拥有挂载、调度、消息分发、重建与诊断；它不拥有业务状态机、业务数据、异步执行器、网络或文件访问。应用的更新函数在 UI 线程上运行；异步工作由应用自己启动，并通过消息回投结果。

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
- 不透明：没有公开字段、变体或节点构造器。页面不能 `match`，也不能从内部节点拼出一个 `Element<M>`。元素是拥有型描述值，**实现 `Clone`：克隆共享同一份不可变节点（`Rc::clone`，廉价），供组件把 `Element` 槽位捕获进 `Fn` 内容闭包（`Pressable` 的内容闭包会随交互状态重复求值；同一节点克隆后可能出现在多处，运行时身份按 access 路径而非节点指针推导）；克隆不是深拷贝，节点树仍不可变，页面仍不能在节点层操作**。
- 页面通过布局原语、`Text`、`Surface` 与内核组件产生元素；`gelv_components` 通过 `gelv_ui` 的公开原语产生元素，并在自己的 `Into<Element<M>>` 实现里完成本地校验与语义属性。
- 转换约定：`gelv_ui` 自己的原语与值类型为 `Element<M>` 实现 `From`；`gelv_components` 的组件构建器为 `Element<M>` 实现 `Into`（例如 `impl<M: Clone + 'static> Into<Element<M>> for Button<M>`）。组件类型在 `gelv_components` 本地而 `Element` 在 `gelv_ui`，孤儿规则下 `impl<M> From<Button<M>> for Element<M>` 不成立；直接实现 `Into` 合法，槽位与容器只约束 `impl Into<Element<M>>`，页面写法不变。
- `Box` 仍是 `gelv_ui` 的几何原语（非泛型、`child(Box)`），经 `From<Box> for Element<M>` 作为无消息子树嵌入。可容纳组件子树的容器由布局原语、`Surface`、`ScrollArea`、`SplitPane`、`Adaptive` 等构造。`Frame<M>` 是供 `Surface`/`Button`/`Badge` 等组件展开的低层带样式容器原语（token 表面/圆角/抬升/裁剪/内边距/对齐/子元素，不产生语义节点；页面应使用组件而非直接 `Frame`）。
- 诊断构造与错误类型：`UiError::new(impl Into<String>)` 是公开构造，`message()` 给出中文可读消息。组件与运行时都用同一种错误类型报告作者错误，不新增第二套错误枚举。

### 2.2 内部节点种类（私有）

节点表示是 `gelv_ui` 的私有实现；下表是节点类别与它们的来源、运行时职责。组件不新增节点种类：组件的 `Into<Element<M>>` 把自身展开为这些原语的组合。

| 节点类别 | 来源（原语；组件落到这里） | 运行时职责 |
| --- | --- | --- |
| 容器（盒 / 布局 / 带样式容器） | `Box`、`HStack`、`VStack`、`Grid`、`Spacer`、`Frame<M>`（供 `Surface`、`Button`、`IconButton`、`Badge`、字段与浮层组件展开的低层带样式容器，不产生语义节点）、`SplitPane`、`Tabs` 内容容器、字段外围结构、`Dialog` 内容容器 | 盒协议测量/排布、裁剪、命中、绘制；子元素查找；`Frame` 降为带样式 Box 加 Stack/FrameLayout 子项 |
| 文本 | `Text` 原语（`type.*` 角色 + 语义 tone） | 塑形、测量、断行、省略、基线、绘制；布局测量与绘制共用同一换行上界；静态文本语义 |
| 图标 | `gelv_ui::icons::IconGlyph`（14 个 v0 图标闭集 `Icon`、`IconSize`、语义 tone、可选可访问名称；`gelv_components::Icon` 以 `IconName` 重导出图标名）；`Icon`、`IconButton`、字段、`Menu`、`Dialog`、`Toast` 的图标槽落到这里 | 按最终 tone 解析 `color.text.*` 后矢量重画并受有效裁剪；信息性图标产生 `Role::Image` 语义节点，装饰性隐藏 |
| 图像 | `ImageView<M>`（`ImageSource`、`ImageFit`、圆角 token、宽高规则、`on_load`/`on_error`）；`gelv_components::Image<M>` 转发它 | 布局叶先于像素；异步解码、占位/失败 chrome（`error` 图标 + 空间允许时「无法加载图片」）、取消与卸载、加载/失败消息至多一次 |
| 交互（`Pressable`） | 交互原语；`Button`、`IconButton`、`Checkbox`、`Switch`、`RadioOption`、`ListRow`（有 `on_press` 时）、`Tab`、`MenuItem`、`ListBoxOption`、`Select` 触发控件、字段标签（只聚焦文本输入）、`Dialog` 关闭按钮等 | hover/pressed/focus-visible/disabled/loading、指针/键盘激活、状态闭包求值、语义动作与状态（含 `required`/`read_only`/`value`/`expanded`） |
| 焦点作用域（`FocusScope`） | 焦点原语；`RadioGroup`、`Tabs`、`Menu`、`Listbox`（`Select` 展开列表）、`VirtualList` 与组件自行组合的组语义 | 焦点组、roving、陷阱、初始焦点与归还、组语义（`required`/`invalid`/`disabled`/`modal`） |
| 文本输入（`TextInput`） | 文本输入接线；`TextField`、`TextArea` 落到这里 | 编辑、IME、光标/选区、滚动到可见、textbox 语义与动作（`SetValue`/`Focus`）、清除动作 |
| 滚动视口（`Scroll`） | `ScrollArea<M>` 与 VirtualList 占位盒的视口机制 | 滚动、滚动条、滚动链、滚动锚定、焦点最小必要滚入；`on_scroll` 帧末入队 |
| 虚拟列表（`VirtualList`） | `gelv_ui::VirtualList<K, M>`（`gelv_components` 重导出），`kind = "virtual_list"` | 只对实现索引调用 `key_at`/`item`；实现窗口 = 可见 ± overscan + 固定项；同构滚动占位盒与同一 `ScrollState`；稳定 key 身份段 `/@<id>`；高度回填、待修正一次、回收、roving 焦点与 Collection 语义 |
| 可拖拽分隔（`Split`） | `SplitPane` | 分隔条拖拽/键盘调整/指针捕获/双击复位、窗格最小尺寸与溢出诊断、`on_resize`/`on_reset` |
| 自适应（`Adaptive`） | `Adaptive` | 按可用内联宽度只挂选中方案；未选方案不绑定、不布局、不参与命中与语义 |
| 浮层（`Overlay`） | `Popup<M>`、`Modal<M>`、`Tooltip<M>`、`ToastHost<M>`（`gelv_components` 的 `Popover`/`Menu`/`Dialog`/`Tooltip`/`Select`/`ToastHost` 落到这里）；内容子树由同一 RuntimeHook 以 `overlay:<key>` 前缀降低 | 提升到窗口浮层宿主；锚定/避让/层级/模态/inert/退场/焦点归还；嵌套浮层局部锚点与父链层序；Toast 队列、按钮焦点目标与 live 公告 |
| 语义包装（透明） | 任意 `Element<M>` 上的 `semantic_id`/`semantic_scope`/`labelled_by`/`described_by`/`error_message`/`controls`/`semantic_live` | 透明占据同一身份路径，把语义属性合并到被包装节点；不增加节点类别意义上的布局盒 |
| 诊断（`Diagnostic`） | `Element::diagnostic` | 不绘制、不挂载；`validate()` 返回诊断 |

各节点类别的实例由对应子系统在 `gelv_ui` 内独占的文件提供（`ElementNode` 私有协议可新增类别，`Element` 公开 API 不变）；共享的内部契约（节点枚举、测量上下文、挂载上下文）只增不改既有语义。适配绘制只在 `adapter` 内按节点类别增加分支，公共名字里不出现 GPUI 类型。运行时 lowering 把节点转成同一份 Box 布局树：`Text`、`ImageView`、`IconGlyph` 降为布局叶/占位槽，`ScrollArea` 与 `VirtualList` 降为带 `ChildLayout` 的裁剪占位盒，浮层节点在基础树中只保留触发者或零尺寸占位并另行布局内容树。

### 2.3 校验与诊断

静态校验在组件的 `Into<Element<M>>` 中完成：空标签或空名称、缺少必填槽位、重复值/重复 key、参数形状不合法等作者错误，直接返回 `Element::diagnostic(可读消息)`。`Element::validate()` 遍历视图树，按深度优先顺序返回第一条诊断（`UiError`）；没有诊断时返回 `Ok(())`。`validate()` 是纯函数，不依赖窗口、主题快照或运行时，测试与组件编译样例可以直接调用。

挂载期诊断由运行时在挂载时检查：同一个 `TextInputState` 被两个已挂载的输入控件绑定、虚拟列表出现重复或缺失的稳定 key、`Image` 无法确定布局盒子、`SplitPane` 最小尺寸之和超过可用宽度等。它们同样以可读的 `UiError` 报告，属于作者/数据错误，不是业务错误。

校验是视图挂载的事务边界：`validate()` 或挂载诊断失败时该视图树不挂载。初始视图失败使宿主 `run()` 返回 `Err(UiError)`；后续重建失败使宿主以同一错误结束，不把非法树挂上去，也不静默丢弃诊断。业务校验错误（字段错误文案等）不走这条通道，而是由父层状态经 `error` 属性回到组件。

## 3. 交互原语与组件的构造方式

`gelv_components` 是独立 crate。它不能直接构造 `Element` 的内部节点，也不应该为每个组件在运行时里开一个专用节点种类；它把每个组件展开为 `gelv_ui` 公开原语的组合。为此 `gelv_ui` 除布局、`Text`、滚动、分隔、`Adaptive` 与浮层原语外，还公开下列交互原语。它们与布局原语一样只接收 token 句柄、闭枚举、语义角色、回调和子元素，不接受裸颜色、裸尺寸、裸时长、GPUI 类型或公共 trait object。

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
    pub fn expanded(&self) -> bool;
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
    /// 激活时只把焦点交给绑定 `TextInputState` 的文本输入（字段标签点击聚焦）：不产生消息、不改文本；
    /// 标签同时设 `focusable(false)` 使自己不进入 Tab 顺序。
    pub fn focus_text_input(self, state: TextInputState) -> Self;
    /// 激活时把焦点移到同一容器（身份路径父前缀）内之后的下一个启用可聚焦目标（非文本控件标签点击聚焦
    /// 控件用：不产生消息、不进语义树；标签同时设 `focusable(false)`）。
    pub fn focus_next(self, focus_next: bool) -> Self;
    /// 语义状态与值：`required`/`read_only` 写入语义状态（`read_only` 允许 `Role::ComboBox`），
    /// `value` 成为语义节点值（`Select` 触发控件的当前标签）。它们不改变激活键或指针行为。
    pub fn required(self, required: bool) -> Self;
    pub fn read_only(self, read_only: bool) -> Self;
    pub fn value(self, value: impl Into<String>) -> Self;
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
- 语义状态由同一份 `Pressable` 属性换算：`disabled`/`loading`/`selected`/`invalid`/`checked`/`expanded`/`required`/`read_only` 写入语义节点状态，`value` 写入节点值；展开状态与值不改变激活路径。没有 `on_press` 绑定的 `Pressable` 不产生激活消息（受控组件在父层不接受变更时保持原值）。
- `focus_text_input` 只用于字段标签等“点击只移交焦点”的激活：运行时按 `TextInputState` 句柄身份找到其挂载的输入控件并请求焦点，不产生消息、不进入语义树（标签 `Pressable` 无 role 且 `focusable(false)`）。`focus_next` 用于非文本控件的字段标签（`Select`）：激活后在 lowering 顺序里找同一容器父前缀内之后的下一个启用可聚焦目标并请求焦点（`Pointer` 来源，不产生消息、不打开/提交控件）。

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
    /// 容器焦点环（圆角 token；默认不绘制）：焦点位于本作用域（含子作用域）内且焦点可见时在容器边缘画环，
    /// 域内聚焦成员不再各自重复画环（Select 的 Listbox 用）。
    pub fn focus_ring(self, radius: Token<Length>) -> Self;
    /// 组级语义状态：只写入语义节点状态，不改变焦点、roving 或键盘行为（组内各项禁用仍由
    /// 各 `Pressable` 的 `disabled`/`focusable(false)` 负责）。
    pub fn required(self, required: bool) -> Self;
    pub fn invalid(self, invalid: bool) -> Self;
    pub fn disabled(self, disabled: bool) -> Self;
    /// 组语义：RadioGroup / TabList / List / Menu / ListBox 等角色与名称、描述、关系。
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
- 逻辑焦点与真实焦点：设计上组内实际焦点停在组容器上、活动项通过活动后代关系暴露给辅助技术；当前运行时的 roving 组把焦点目标建在成员 `Pressable` 上（活动项即聚焦成员，语义树把它作为焦点节点暴露，不是 Tab 停靠点），`FocusScope::focus_ring` 让焦点环画在容器边缘；`Role::ListBox` roving 作用域内指针悬停把启用成员设为活动项（焦点可见来源，移出保留）、指针按下聚焦成员也用可见来源以保持活动高亮与容器环。焦点离开再进入时，停靠点按当前选中项优先（`FollowFocus` 组）或首个启用项计算。
- `trap(true)` 只用于模态（`Dialog`）；陷阱内的 Tab 循环、Esc 关闭与关闭后焦点归还由浮层原语与焦点子系统共同实现；非模态浮层（Menu、Popover、Select）不做焦点陷阱，关闭后焦点回到触发者。
- 组级 `required`/`invalid`/`disabled` 写入组语义节点的状态：`RadioGroup` 用 `invalid` 与 `error_message("error")` 成对成立（字段错误存在且未禁用），`required` 对应字段必填，`disabled` 对应整组禁用；`trap` 同时映射为语义模态状态。

### 3.3 文本输入原语 `TextInput<M>`

编辑内核是纯值 `TextInputModel`（`&mut self`，见 text-input.md）；页面持有的是共享句柄 `TextInputState`（包装一个 `TextInputModel`，`Clone`、`&self`、内部可变），由文本输入接线交付。`TextField`/`TextArea` 由 `TextInput` 原语加字段框架组合而成。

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

`Dialog`、`Popover`、`Menu`、`Select`、`Tooltip`、`ToastHost` 是 `gelv_components` 的组件壳；它们落到 `gelv_ui::overlays` 的节点上（`Popup<M>`、`Modal<M>`、`Tooltip<M>`、`ToastHost<M>`，共享类型 `DismissReason`、`OverlayPlacement`、`OverlaySide`、`OverlayAlign`、`ToastId`、`ToastEndReason`、`ToastTone`、`ToastSpec<M>`、`ToastHostState<M>`）。`Popup`/`Modal`/`Tooltip` 的触发者与基础树同一次 lowering；内容子树由运行时以同一 `RuntimeHook` 单独布局、绘制、命中并建语义记录。

- 触发者与浮层内容成对出现：浮层节点携带触发者、内容子树、首选位置与避让要求；运行时把浮层登记到每窗口唯一的浮层宿主，按层 token、打开顺序与父链决定绘制/命中顺序。浮层声明键按整棵元素树路径派生（如 `root/3`；嵌套浮层如 `root/3/0/0`）。
- 打开状态是父层 `bool` 属性；原语只报告关闭请求：关闭请求生成 `DismissReason`，设有 `on_dismiss` 时只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`，同一次关闭请求只调用一次回调；打开请求 `on_open_change(true)` 由页面/组件在用户激活触发者时发出，原语不改业务 `open`。父层仍是 `open` 的所有者并把它传回组件。
- 浮层内容内的身份带 `overlay:<key>` 前缀：交互目标/焦点键为 `focus:`/`pointer:` + `overlay:<key>/<元素路径>`，内容内 `FocusScope` 作用域为 `scope:` + 同上，内容根的作用域 id 为 `overlay:<key>`（与 `OverlayFocusPolicy::scope_for` 一致）；内容语义记录的 origin 映射回元素树路径（`Popup` 内容子项下标 1、`Modal` 为 0；`Tooltip` 不建独立节点，文本并入触发者 description）。
- 模态（`Dialog`/`Modal`）设置遮罩、焦点陷阱与背景 inert；`initial` 取内容里 lowering 顺序最靠前的启用可聚焦目标（可以是 `Pressable`、焦点作用域成员或 `TextInput`；内容含虚拟列表时优先取其当前活动项行根目标），有触发者时 `opener` 取触发者子树首个焦点目标，否则回退打开瞬间的当前焦点目标；关闭后经 `FocusModel::close_scope` 把焦点归还 `opener`（仍存在时），否则按焦点回退规则。内容内 `ScrollArea` 的 `scroll:<handle>` 与可拖拽 `SplitPane` 分隔条目标带浮层作用域并参与陷阱的 Tab 循环。`Popup` 的 `focus_content(true)`（`Menu`/`Select`）同样在打开时把初始焦点移入内容；`focus_content(false)` 只登记焦点作用域、不移动焦点。
- 嵌套浮层：子浮层锚点取父浮层内容里的局部矩形，再按父宿主窗口矩形 + 表面内边距（`space.4` = 12dp）换算到窗口坐标；父浮层已处于 Opening/Open/Closing 时子浮层才打开。父链使子浮层的有效层级不低于父链最大层值并总排在祖先之上；关闭父浮层时先以 `Programmatic` 关闭全部后代（各自唯一关闭消息）再关父浮层；外部点击只关闭最上层相关浮层并把焦点归还其触发者。
- `ToastHost` 以节点形式出现在视图树中，运行时把它提升到 `layer.toast` 区域；`ToastHostState<M>` 是父层克隆共享的投递句柄（`push`/`clear` 只入队，宿主在下一次 `tick` 按顺序处理），`ToastHostModel<M>` 拥有可见堆叠（≤3）、等待队列（FIFO ≤16）、模态暂缓区（≤3）、计时/暂停、关闭与事件；计时与暂停使用注入的 `Clock`，`next_deadline` 参与帧调度。`ToastHost` 的 `on_remove` 按 `Removed(id, reason)` 映射消息，`Action` 事件直接发动作消息，`Announce` 事件按 `Role::Text` + `states.live` 进入语义树。
- Toast 的运行时接线：每条可见且可交互的 Toast 把动作按钮与关闭按钮登记为窗口焦点目标（焦点 id 为 `toast-action:<id>`、`toast-close:<id>`，顺序先动作后「关闭通知」，追加在普通焦点顺序末尾）；焦点进入、指针悬停在该条或窗口失活都暂停其计时；指针在 Toast 表面按命中区域激活动作/关闭（按下即生效一次），键盘 Enter/Space 走同一激活入口，焦点在 Toast 按钮上按 Esc 关闭该条（`Dismissed`）；模态存在时可见可交互 Toast 退回暂缓区，不可交互信息型仍显示并播报。
- 浮层内容支持的节点：`Box`、`Text`、布局原语（含 `Adaptive`、`Frame`、`SplitPane`）、`Pressable`、`FocusScope`、语义包装、`TextInput`、`ImageView`/`Image`、`IconGlyph`、`ScrollArea` 与嵌套浮层节点（`Popup`/`Tooltip` 触发者内联降低并作为嵌套锚点；`Modal`/`ToastHost` 占位）；`VirtualList` 在内容内返回可读 `UiError`。内容内的 `TextInput`/`Image`/`IconGlyph`/`ScrollArea`/`SplitPane` 只在浮层内容 live（声明 `open` 或宿主 Opening/Open）时解析/命中/绘制，`ScrollArea` 的内容滚动帧与 `on_scroll` 并入全局滚动运行时，内容内 `SplitPane` 的分隔条以 `overlay:<key>/…` 身份键登记焦点/指针目标并按内容 laid 树求几何（窗口坐标用于命中/拖拽/键盘调整；`on_resize`/`on_reset` 走同一 `SplitNode` 纯模型）。内容滚动区域的焦点目标 `scroll:<handle>` 带所在浮层/非 roving 组作用域，进入模态陷阱的 Tab 循环（注册顺序在内容 `Pressable` 与文本输入之后），非模态浮层的滚动目标随浮层作用域在 Tab 离开时关闭并继续。`Popup` 触发者的 `expanded`/`controls` 关系由运行时语义构建注入（`controls` 仅在内容根产生非静态文本语义节点时设置）。
- 首帧与退场：浮层宿主定位与内容图像/滚动帧挂载在同一渲染帧内完成——适配层在宿主同步/打开后补跑一轮运行时布局并再对账图像阶段，打开首帧定位时内容图像（窗口坐标 Stage 项）与内容滚动帧/滚动条/焦点状态已经挂载并绘制，图像像素在异步解码完成后出现；退场（Closing）内容不再交互，但内容图像随宿主矩形继续绘制直到宿主移除。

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
- **主题与 UiScale**：主题是宿主创建时注入的已预热快照，一个宿主运行期间不变；切换主题即换一份快照并重新创建宿主（“跟随系统外观”由应用外壳在创建宿主前选择 profile；陈列室的四主题矩阵由分场会话（用新主题重开窗口）覆盖）。有效 `UiScale = 系统 DPI × app_scale`；系统 DPI 来自窗口，窗口 DPI 变化时适配层用 `UiScale::recompute(previous_system_dpi, new_system_dpi, None)` 重算并整窗重建约束与布局，不做局部缩放；应用缩放变化在第一版只在创建宿主时给出。
- **减少动态效果与时钟**：默认由适配层读取系统“减少动态效果”设置；`with_reduced_motion` 显式覆盖。时钟通过 `Clock` 抽象注入：默认 `SystemClock`，测试与确定性环境总是显式注入 `ReducedMotion` 与 `ManualClock`。时钟只驱动过渡运行时与 Toast/Tooltip 计时；不读系统墙钟做动画判定。减少动态效果不改变状态语义、焦点、命中区与 Toast 时长（toast.md）。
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

真实窗口的确定性测试直接驱动 `view/update` 运行时，而不是只画静态 Box 场景。`testing` 模块（仅 `test-support`）在既有 `InputScript`/`CapturedImage`/`GeometryReport` 之上提供 `ViewSession<S, M>`、`ViewGeometry`、`ViewCapture`、`ViewNodeKind` 与 `dispatch_action`；它们复用同一运行时（同一挂载、消息、焦点、布局与绘制路径），不开测试专用后门。

```rust
// gelv_ui::testing（仅 test-support）
pub struct ViewSession<S: Clone + Send + 'static, M: Clone + Send + 'static> { /* 私有 */ }
impl<S: Clone + Send + 'static, M: Clone + Send + 'static> ViewSession<S, M> {
    pub fn new(
        theme: Theme,
        ui_scale: UiScale,
        reduced_motion: ReducedMotion,
        clock: Arc<ManualClock>,
        state: S,
        view: impl Fn(&S) -> Element<M> + Send + 'static,
        update: impl FnMut(&mut S, M, &MessageSender<M>) + Send + 'static,
    ) -> Result<Self, UiError>;
    pub fn sender(&self) -> MessageSender<M>;
    pub fn state(&self) -> &S;                 // 最近一次命令后的状态克隆快照
    pub fn event_log(&self) -> &[String];
    pub fn run_script(&mut self, script: &InputScript) -> Result<ViewScriptReport, UiError>;
    pub fn advance_clock(&mut self, by: Duration) -> Result<(), UiError>;
    pub fn capture(&mut self) -> Result<ViewCapture, UiError>;
    pub fn dispatch_action(&mut self, request: &ActionRequest) -> Result<ActionOutcome, UiError>;
}

pub struct ViewCapture {
    pub image: CapturedImage,
    pub geometry: ViewGeometry,
    pub semantics: Option<Snapshot>,          // 运行时每帧构建的确定性语义树快照
}

#[non_exhaustive]
pub enum ViewNodeKind { Box, Text, Divider }

pub struct ViewNodeGeometry {
    pub path: String,                         // 元素身份路径（根为 "/"）
    pub kind: ViewNodeKind,
    pub border_box: Rect,                     // 以下几何均为逻辑 dp
    pub padding_box: Rect,
    pub content_box: Rect,
    pub baseline: f64,
    pub has_baseline: bool,
    pub clip_rect: Option<Rect>,              // 本盒开启 clip 时的裁剪矩形
    pub effective_clip: Option<Rect>,         // 祖先 clip ∩ 本盒 clip
    pub overflow: Overflow,
}

pub struct ViewOverlayGeometry { pub path: String, pub rect: Rect }

pub struct ViewGeometry { /* 私有 */ }
impl ViewGeometry {
    pub fn profile(&self) -> &str;
    pub fn ui_scale(&self) -> f32;
    pub fn system_scale(&self) -> f32;
    pub fn viewport_logical(&self) -> Size;
    pub fn image_size(&self) -> (u32, u32);
    pub fn nodes(&self) -> &[ViewNodeGeometry];
    pub fn node(&self, path: &str) -> Option<&ViewNodeGeometry>;
    pub fn overlays(&self) -> &[ViewOverlayGeometry];
    pub fn to_json(&self) -> serde_json::Value;
    pub fn to_json_string(&self) -> String;
}
```

- `ViewSession::new` 要求 `S`/`M`: `Clone + Send + 'static` 且 `view`/`update` 闭包 `Send + 'static`（会话在独立 UI 线程上运行与 `ViewHost::run` 相同的 `RuntimeCore`/`ViewRoot`/消息唤醒泵）；生产入口 `ViewHost` 的非 `Send` 约束保持不变。窗口固定 1280×800 逻辑视口；一个测试二进制只能创建一个会话（`application().run` 不重入），多次脚本/捕获复用同一窗口。会话的命令/脚本步骤追加到 `event_log()`；`capture()` 的 `semantics` 是运行时上一帧构建的确定性语义树快照（含静态文本、`Pressable`、焦点作用域组、分隔条、bounds、焦点/模态/inert、浮层内容、公告与语义动作），Box/Text 根也有最小语义树。
- `run_script` 以真实窗口输入路径派发 `InputStep`：`Key`、`Click`、`Scroll`、`MoveTo`、`Hover`、`PointerDown`、`PointerUp`、`ImeSetComposition`/`ImeCommit`/`ImeCancel`；每步返回 `ViewStepReport { description, handled, frames_before, frames_after }`，`ViewScriptReport { steps, frames }`。IME 步骤目前是显式 no-op（`handled = false`），仍刷新一帧维持脚本节拍；文本输入的中文输入覆盖走 `TextInputModel`/`apply_ime` 的 CPU 测试与真实平台 IME 路径，真实中文输入法人工门禁见 accessibility.md。
- `advance_clock(by)` 推进注入的 `ManualClock` 并让运行时处理消息与到期工作（过渡、Toast/Tooltip 计时、滚动条淡出），通过 `next_deadline` 调度，不真实等待；空闲时不产生帧。
- `dispatch_action(&ActionRequest)` 与真实窗口 AccessKit/UIA 动作共用同一入口（`RuntimeCore::dispatch_semantic_action` → 语义树校验 → 与指针/键盘相同的命令路径），返回 `Handled`/`Rejected` 并更新 `state()`；下一次 `capture().semantics` 反映新快照。
- `ViewSession::run_script` 的脚本步骤、`MessageSender::send` 与 `advance_clock` 之后都会等待运行时空闲（消息批处理→重建→布局→绘制）再返回；`capture()` 同样先等待已排队消息/帧稳定。
- `ViewGeometry` 与既有 Box 场景的 `GeometryReport` 完全独立（不改其字段或 16 张基线）。路径约定与运行时元素身份一致：根为 `/`；布局/Box 子项按声明顺序追加 `/index`；`Pressable`/`FocusScope` 的内容子树追加 `/c`；``semantic_id`` 等语义包装透明、不增加路径段；`Adaptive` 只报告选中方案（按该方案在 Adaptive 子项中的声明序号，未选方案不出现）；`SplitPane` 两窗格为 `/0`、`/1`，合成视觉分隔条为 `<path>#divider`；`ViewNodeKind::Divider` 描述该分隔条。节点按先序排列，同一路径唯一。
- `ViewGeometry::overlays()` 在宿主条目（声明键，如 `root/3`）与 Toast 条目（`toast-item:<id>`）之后追加已定位浮层内容的元素几何（元素树路径，如 Popup 内容 `/3/1/...`、Modal 内容 `/3/0/...`；内容根、活动 `Pressable` 目标、活动作用域、活动文本输入、内容图标/图像/文本/`ScrollArea` 视口），仅宿主 Opening/Open/Closing 且已定位时出现；矩形为窗口 dp。内容内非上述类别的 Box/布局节点不进入 `ViewGeometry::nodes`。
- 失败产物：`ViewCapture::write_failure_artifacts(dir, expected, log)` 写 `actual.png`、`diff.png`、`geometry.json`、`semantics.json`（不可得时为 `null`）与 `report.txt`（差异统计、节点数、语义可用性、调用方日志），返回 `ImageDiff`。

## 6. 渲染与子系统接线

### 6.1 从元素树到一帧

运行时把元素树经同一份 `RuntimeHook` lowering 成一份 Box 布局树；`Text` 叶由 `TextMeasure` 在真实主题/字体目录下测量（布局换行上界由 `TextWrapRecorder` 记录，绘制复用同一 `max_width` 与 f64 应用缩放口径），`ImageView` 叶与 `IconGlyph` 槽参与同一 Box 排布，`ScrollArea` 与 `VirtualList` 降为带 `ChildLayout` 的裁剪占位盒，`Adaptive` 只降低选中方案，`SplitPane` 由 `SplitNode` 分配窗格与分隔条，浮层在基础树只保留触发者或零尺寸占位并另行布局内容树。一帧按以下顺序完成：

1. **构建**：`view(&S)` 得到 `Element<M>`。
2. **校验**：`Element::validate()` 通过；失败即放弃挂载并报告 `UiError`。
3. **挂载**：遍历元素树——解析 `Adaptive` 选中方案与 `Tabs` 选中面板（只挂选中分支）；绑定父层交互句柄（检查 `TextInputState` 单一绑定）；对 `VirtualList` 只对被实现的索引调用 `key_at`/`item`；把浮层与 `ToastHost` 节点登记到浮层宿主并收集内容树；按身份对齐短暂状态；为 `Pressable` 求值内容闭包（传入 `InteractionState`）；建立焦点图与语义记录；记录诊断。
4. **布局**：按 Box 协议测量与排布所有已挂载子树；布局可能需要多轮“求值→lowering→布局”收敛（Adaptive 重选、焦点滚入改变偏移、虚拟列表高度回填/待修正、文本输入行高变化），每帧最多 `MAX_MOUNT_PASSES` 轮；计算命中矩形、滚动帧与语义 bounds。
5. **绘制**：按层与顺序输出场景——基础层（容器背景/边框/圆角/裁剪、状态层、文本字形运行、图像、图标矢量、滚动条）；窗口级焦点环层（不被滚动或圆角裁剪吞掉）；浮层宿主按层与父链顺序绘制（遮罩、表面、内容场景、内容图像/图标/文本/输入/滚动条、Toast 表面与按钮状态层）；全部颜色/尺寸/圆角/阴影/时长只经已预热主题快照与 token 解析，GPUI 类型不越过适配层。
6. **语义**：用最终 bounds 与浮层可见性完成语义树，导出 `Snapshot` 供测试与 AccessKit/UIA 桥；语义动作经同一 `ActionHandler` 命令路径派发。
7. **帧末**：滚动 `on_scroll` 每帧至多一条经 `ScrollNotifier::flush` 克隆消息入队；`next_deadline` 取过渡、滚动条淡出、Tooltip/Toast 计时与动画的最近到期时刻参与下一帧调度。

### 6.2 焦点、键盘、指针与命中

- 命中测试与绘制共用最终布局几何与有效裁剪；阴影与焦点环不参与命中；滚动条命中优先于其内容；`PointerModel` 管理 hover/pressed 与指针捕获（按钮在命中区内释放才激活，拖出取消；滚动条与分隔条按下后捕获、离开轨道或窗口继续追踪、释放结束）；窗口失焦清空 hover/pressed/capture 并按取消处理。
- 焦点由窗口级 `FocusModel` 持有：稳定 `FocusId` 由元素身份路径/句柄身份派生（`Pressable`、`FocusScope`、`SplitPane` 分隔条、`TextInput`、滚动区域 `scroll:<handle>`）；`KeyDispatcher` 按焦点作用域（模态陷阱、roving、typeahead）把按键映射为命令（Activate、FocusRequest、DismissOverlay、Scroll、文本输入等）。`Button`/`Link` 的 Enter 立即激活，`CheckBox`/`Switch`/`RadioButton` 的 Space 在释放时激活（由 `FocusRole` 决定激活键）；输入法组字优先于编辑键与快捷键。
- 指针点击与键盘/辅助技术动作走同一命令路径：`PointerOutcome` 的激活、焦点请求与 `KeyCommand::Activate` 最终调用同一个 `PressableNode::activate`（disabled/loading 拒绝，`on_press`/`on_press_with` 各至多一次）；语义动作经 `ActionHandler` 派发到同一入口。
- 焦点环由运行时在窗口级焦点层绘制：`focus-visible` 才显示，用 `color.focus.ring`/`color.focus.ringoffset`，形状取 `Pressable::focus_radius` 或内容 Box 圆角（缺省回退），宽度 `border.2`、间隔 `space.1`；不被滚动容器、圆角容器或相邻表面裁剪。
- 焦点变化时，若焦点目标位于 `ScrollArea` 内容内，运行时按最内层在前的滚动链调用 `ScrollRuntime::reveal_rect` 做最小必要滚入（已完全可见不滚、不居中），只在焦点目标变化的那一帧触发一次；文本输入的光标/选区滚入由文本输入运行时按同一 `reveal_rect` 协议处理。浮层内容 laid 树内的目标按所属内容树取盒（宿主表面矩形 + 内边距换算为窗口坐标）并只匹配同一 laid 树的滚动链，内容内 `TextInput` 的光标/选区滚入同理（见 §6.4）。

### 6.3 滚动与虚拟化

- `ScrollArea<M>` 与 `VirtualList<K, M>` 在 lowering 阶段都降为开启 `clip` 的滚动占位盒（`ScrollArea` 的内容作子项；`VirtualList` 的子项只含本帧实现项，由 `VirtualListLayout` 按项前缀顶部快照 + 偏移定位并裁剪）。滚动布局由占位盒 `ChildLayout` 写回共享 `ScrollState` 的 viewport/content 尺寸与夹取后的偏移；滚动条 overlay 不占内容布局。
- 运行时把滚轮/触控板增量、键盘滚动命令、滚动条轨道/thumb 指针拖动与程序化滚动统一交给滚动运行时：滚动链最内层先、轴独立、边界传外层不反弹；滚动条自动显隐由 `note_scrollbar_activity` 与淡出 `next_deadline` 驱动；每次偏移实际变化后 `on_scroll` 经每区域 `ScrollNotifier` 节流，**帧末** `take_scroll_messages` 把至多一条消息克隆进消息队列（随后触发唤醒/下一帧批处理），最终 `offset()` 准确。纯布局夹取导致的偏移收敛不触发 `on_scroll`。
- `VirtualList` 复用同一 `ScrollState` 与滚动占位盒：每帧只对 `realized()`（可见 ± overscan + 固定项：活动项、焦点/IME 项、浮层锚点项）调用 `key_at`/`item`，未实现项只保留逻辑元数据与估计高度；布局后按实测 border box 回填项高度并对总高度/偏移/待修正变化做一轮收敛。稳定 key 身份段为 `/@<id>`（id 按“逻辑索引 + 同一 key”复用），回收后重新实现身份不变；活动/选中按稳定 key 保留，默认单个 `FocusScope`（`Role::List`）承载 roving（`auto_scope(false)` 时由调用方自带作用域，如 Select 的 ListBox），方向键/Home/End/PageUp/PageDown 只移动活动项并最小必要滚入，Enter/Space 激活行自身 `Pressable` 的 `on_press`；列表与实现项向语义层提供 `Collection`（容器信息落在最近的活动 `FocusScope` 节点；总数是逻辑项数，未实现项照常计数；浮层内容内的虚拟列表键经 overlay 映射回元素身份路径）。`height(Hug)` 时占位盒测量按内容总高度夹到可用高度；`typeahead(标签来源)` 启用字符键 1 秒缓冲 typeahead 与按标签跳过禁用项（`None`），`Role::ListBox` 作用域内 PageUp/PageDown 不绑定、按 roving 配置环绕；`reveal_initial_active(true)` 让 `selected_key` 初始活动项首帧最小滚入。虚拟列表在浮层内容（Popup/Modal 内容树）内与基础树同一管线工作。重复 key 只在两个重复项同时落入实现窗口时以 `UiError`「VirtualList key 重复：index i 与 index j」诊断（不做 10k 全量 `key_at` 扫描）。
- 边界与限制：VirtualList 只支持纵向虚拟化，不支持横向；无滚动条 builder（滚动条固定 `Auto`），无列表级 `on_scroll`/列表级激活事件（行自身 `Pressable` 的 `on_press` 是消息来源）；可变高度在 `Estimated` 模式按实测回填并锚定，`Fixed` 模式忽略回填；项需自身可聚焦（如带 `on_press` 的 `ListRow`）才能成为活动焦点落点，纯静态项不建焦点目标；`selected_key` 变化时惰性模式做一次 O(n) `key_at` 扫描（不设置/不变时 0 次）；`VirtualListState` 保持 `Send`，惰性 key 闭包按线程登记（跨线程配置/解析/销毁不受支持）；行内 typeahead 默认不做（仅设置 `typeahead(标签来源)` 时按可见标签匹配）；未设置标签来源时禁用行跳过只对当前实现窗口内已实现的行生效。
- 滚动条淡出、平滑滚动与焦点环过渡由动效运行时驱动；只有活动过渡/滚动/计时器到期才请求帧。

### 6.4 浮层与 Toast

- 浮层节点由运行时提升到每窗口唯一的浮层宿主，不参与普通布局与普通祖先裁剪；锚点取触发者最终 border box（嵌套浮层取父浮层内容局部矩形换算到窗口坐标）。浮层内容由同一 `RuntimeHook` 以 `overlay:<key>` 前缀 lower 成独立的 laid 场景，交互目标/焦点作用域/文本/图像/图标/输入/滚动条在内容本地坐标计算、按层序绘制与命中；命中优先取宿主 `effective_order` 自上而下的内容 laid 树，再是模态/背景守卫与基础树。
- 层级由层 token、打开顺序与父链决定；只有最上层相关链接收指针/键盘/辅助技术；模态（`Dialog`/`Modal`）带遮罩、背景 inert 与焦点陷阱，初始焦点进入内容里 lowering 顺序最靠前的启用可聚焦目标，关闭后焦点归还 `opener`；关闭请求产生 `DismissReason`，组件的唯一关闭回调发一次消息；`open=false` 进入 Closing（退场动画后由 `finish_close` 卸载），退场期间不可交互。关闭父浮层先以 `Programmatic` 关闭所有后代。打开只由页面/组件在触发者激活时发 `on_open_change(true)`，原语只报告关闭请求。
- `ToastHost` 节点提升到 `layer.toast` 区域；可见堆叠、等待队列、模态暂缓、计时与暂停、live 公告由 `ToastHostModel<M>`/`ToastHostState<M>` 持有；Toast 不在普通布局里，不抢焦点；每条可见可交互 Toast 的动作/关闭按钮注册为窗口级焦点目标（先动作后关闭通知，追加在普通焦点顺序末尾），焦点/悬停/窗口失活暂停计时；按钮各持状态层（hover/pressed 权重按 `fast` 过渡，非二值），指针在命中区内按下显示 pressed、命中区内释放才激活一次，按钮外释放或拖出取消（回到按钮不恢复），空格键盘激活同一入口；焦点在按钮上按 Esc 关闭该条；动作与移除通知按 toast.md 产生消息；计时使用注入 `Clock` 并参与帧调度（连续动画期间按帧节奏只预约未来帧，纯计时器不触发中间帧）；`Announce` 事件进入语义树（`Role::Text` + `states.live`）。
- 浮层宿主、定位、模态、关闭动画与 Toast 区域的实现属于浮层子系统；运行时负责收集节点、内容布局、挂载/卸载、层级与输入路由；组件负责把属性与消息映射到浮层原语。
- 限制：浮层内容内不支持 `VirtualList`（返回可读 `UiError`）；`ViewGeometry::nodes` 不报告内容内通用 Box/布局节点（内容元素几何在 `overlays()`，含内容内分隔条 `<路径>#divider`）；浮层内容图像解码完成前只按 Stage 项挂载、像素在异步解码后出现；`Popup` 触发者 `controls` 仅在内容根产生非静态文本语义节点时设置。

### 6.5 语义树与 UIA

- 语义模型是 `gelv_ui::semantics` 的平台无关闭集：28 个角色（Window、Dialog、Pane、Group、Button、CheckBox、RadioButton、RadioGroup、Switch、ComboBox、TextInput、MultilineTextInput、List、ListItem、ListBox、ListBoxOption、Menu、MenuItem、TabList、Tab、TabPanel、Tooltip、Progress、Slider、Separator、Image、Text、Heading）、10 个动作（Invoke、Toggle、Select、Expand、Collapse、SetValue、Increment、Decrement、Focus、Dismiss）与节点状态集合（focused、disabled、selected、checked、pressed、expanded、required、invalid、modal、read_only、busy、multiselectable、live）。`TreeBuilder` 校验名称/动作/关系/模态/焦点后得到不可变 `SemanticTree`，`Snapshot` 是确定性导出（`SNAPSHOT_SCHEMA = "gelv-ui.semantics.v1"`）。角色允许的动作表、必须有名称的角色集与关系校验在构建期检查；`error_message` 要求目标 invalid。
- 运行时从已挂载元素上的语义属性（角色、名称、描述、状态、动作、关系、bounds、集合、范围、live、inert）与最终布局几何构建语义帧：静态 `Text`/`Heading` 显式建节点；`TextInput`/`MultilineTextInput` 带名称、当前值（已提交文本，不含 preedit）、只读/无效/必填/禁用状态与 `SetValue`/`Focus` 动作；`ImageView` 信息性图像建 `Role::Image` + alt 名称（装饰性隐藏）；信息性 `IconGlyph` 建独立 `Role::Image` 节点（无动作、不可聚焦，bounds 为最终 border box）；`VirtualList` 的列表容器与实现项带 `Collection`（总数为逻辑项数，未实现项不建节点但计数不丢）；字段的 label/description/error 以相对关系指向节点。语义动作由 `RuntimeCommandSink` 派发到与指针/键盘完全相同的挂载节点命令（Activate→`activate_target_key`、Focus→`FocusModel`、SetValue→文本输入 `apply_set_value`、Dismiss→浮层关闭、Toast 按钮→Toast 模型）；模态作用域与 inert 内节点不可动作。
- 浮层语义：浮层可见性由 `OverlayVisibility { key, parent, modal, semantic_visible, can_receive_input, state }`（按宿主有效顺序）决定；未可见 `Modal` 隐藏整个 Dialog 节点、未可见 `Popup` 只隐藏内容子树而保留触发者；`Modal` 合成 `Role::Dialog` 节点（名称=可见标题、描述=可选 description、`states.modal=true`、动作 `Dismiss`、bounds=宿主表面矩形）并把宿主焦点作用域映射到该节点；`Popup` 内容内 `Menu`/`MenuItem`/`ListBox`/`ListBoxOption` 等由内容内 `FocusScope`/`Pressable` 的语义角色产生，bounds = 宿主表面矩形 + 表面内边距 + 内容 laid 盒；`Popup` 触发者注入 `expanded`（按 `open`）与 `controls`（指向内容根自身的非静态文本语义节点；内容隐藏/仅静态文本时省略）；`Tooltip` 不建可聚焦节点，文本并入触发者 description（已有描述以 `；` 合并）；`Toast` 的公告作为 Window 根下的 `Role::Text` 节点（稳定 id `window/live-announcement-{id}`，`states.live` 由 tone 决定：info/success/warning Polite、danger Assertive），保留最近一批公告直到新公告到达；可交互 Toast 的按钮合成 `Role::Button` 节点（`window/toast-action-{id}` / `window/toast-close-{id}`，动作 `Invoke`/`Focus`，bounds 取 Toast 条目内的动作/关闭命中矩形）。
- 平台桥：适配层把语义树映射到 GPUI 的 AccessKit/UI Automation（角色、名称、描述、值、状态、动作、bounds、焦点），`Dialog` 以带名称的顶层窗口语义暴露。GPUI 0.3.0 只在 `window.is_a11y_active()`（有 UIA 客户端/读屏连接）时构建并发送 AccessKit 树；`TreeUpdate.focus` 只跟随 GPUI 根节点，合成语义节点不能成为 GPUI 的 `FocusedElement`（UIA Focus/Invoke 动作会回调格律焦点模型并更新快照）；UIA 侧没有独立 `Dismiss`/`Increment`/`Decrement` 动作（由键盘/关闭按钮走同一处理器）。真实 UIA 读回由 `scripts/uia/uia_readback.ps1` 与 `#[ignore]` 的 `gelv/ui/tests/uia_gate.rs` 执行；Narrator 与中文输入法人工门禁见 accessibility.md，当前未完成。

### 6.6 语义 id、作用域与关系

- 语义 id 是相对标识：非空且去空白非空、不得包含 `/`、不得包含空白或控制字符（`SemanticId::new` 校验，字面量 `From<&str>` 非法时 panic）；`semantic_id`、`semantic_scope` 与 `labelled_by`/`described_by`/`error_message`/`controls` 都存相对标识，只在最近语义作用域内有意义。`semantic_scope()` 在元素上声明作用域；运行时把作用域路径用 `NodeId::child` 前缀到相对 id 生成全局唯一 `NodeId`（如字段根路径加 `/label`、`/input`、`/error`）；虚拟列表项以 `/@<id>` 段进入路径；浮层内容运行时键 `overlay:<key>/…` 通过 `OverlayOrigin` 映射为元素树路径 origin（嵌套浮层按最长声明键/最长内容前缀匹配）。根窗口下的自动节点 id 以 `window/` 开头（如 `window/image-0`、`window/live-announcement-{id}`）。
- 关系（`labelled_by`、`described_by`、`error_message`、`controls`）在同一作用域内解析；目标必须存在且不自指，否则是挂载期诊断（可读 `UiError`）；`error_message` 还要求目标节点 `invalid=true`（错误消息与 invalid 必须同时成立）。组件只在目标存在时设置关系（如字段没有说明时不设 `described_by`；`show_label(false)` 时省略可见标签节点也不设 `labelled_by`，名称由显式 `TextInput::name` 保留）。
- 语义附着方法可在任意 `Element<M>` 上调用（`semantic_id`、`semantic_scope`、`labelled_by`、`described_by`、`error_message`、`controls`、`semantic_live`）；交互原语上的同名方法转发到同一份语义属性；`semantic_live(Live)` 设置节点播报等级（字段错误消息与状态文本用 Polite）。页面不设置语义 id，组件与产品组件组合时使用相对 id，不要求页面传入。

### 6.7 子系统边界与接口需求

| 子系统 | 提供（公开名字） | 对元素树/运行时的接口 |
| --- | --- | --- |
| 元素树与交互原语 | `Element<M>`（`Clone` 共享不可变节点）、`validate`/`diagnostic`、`UiError::new`、语义附着、挂载协议与身份规则；`Pressable<M>`（`new`/`role`/`name`/`description`/`disabled`/`loading`/`selected`/`invalid`/`checked`/`focusable`/`focus_radius`/`on_press`/`on_press_with`/`focus_text_input`/`required`/`read_only`/`value`/`expanded` 与语义关系）、`FocusScope<M>`（`new`/`roving`/`trap`/`required`/`invalid`/`disabled`/`role`/`name`/`description` 与语义关系）、`InteractionState`、`RovingFocus`/`RovingAxis`/`RovingActivation` | 节点协议 `ElementNode<M>` 私有、各原语模块注册节点类别；节点枚举与挂载上下文在 `contract` 内只增不改；`Element::validate` 纯函数；节点类别由运行时 `RuntimeHook` lowering |
| 布局原语 | `HStack`/`VStack`/`Grid`/`Spacer`/`Adaptive`/`SplitPane`/`Frame<M>` 与共享闭集 `MainAxis`/`CrossAxis`/`SizeClass`/`GridTrack`/`SplitDirection`/`SplitRatio`/`SplitState`；`Frame<M>` 是供组件展开的低层带样式容器（`row`/`column`/`gap`/`justify`/`align`/`width`/`height`/`min_width`/`min_height`/`padding`/`padding_x`/`padding_y`/`background`/`border`/`radius`/`elevation`/`clip`/`child`/`children`，不产生语义节点） | 走 Box 的 `ChildLayout` 钩子与 `allocate_fill`；按父约束的可用内联宽度选 `SizeClass`；未选方案不参与挂载、句柄绑定、命中与语义；`Frame` 降为带样式 Box 加 Stack/FrameLayout 子项并保持语义透明；`SplitPane` 分隔条命中优先、指针捕获、键盘调整与 `on_resize`/`on_reset` 消息 |
| 排版与文本适配 | `Text` 原语（`Text::heading/title/body/bodystrong/label/caption/code(impl Into<String>)`、`TextTone`/`TextAlign`/`TextWrap`/`TextOverflow`，公开 `TextRole`；`Text` 不提供装饰性隐藏）；`TextMeasure`/`TextWrapRecorder` 为 `gelv_ui` 内测量与运行时接线（crate 内） | `Text → Element<M>`；`Text` 叶经 `TextMeasure` 测量并在 lowering 记录换行上界，绘制按同一上界与 f64 应用缩放重排；`max_lines(0)` 归一为 1；文本不参与输入状态（输入由 `TextInput` 负责） |
| 图标 | `Icon`（14 个 v0 名字闭集）、`IconSize`、`icons::IconGlyph`（`new`/`size`/`tone`/`decorative`/`accessible_name`）、`icon_geometry`/`IconShape`/`IconPathCommand`/`IconInkBounds` 与 `ICON_CANVAS`/`ICON_CONTENT_MIN`/`ICON_CONTENT_MAX`/`ICON_STROKE_WIDTH`/`ICON_CENTER`；`gelv_components::IconName` = `Icon`、`Icon` 组件与 `IconButton` | 构建期由 14 个 SVG 源生成几何表，运行时按 tone 解析 `color.text.*` 后适配层 `adapter::icon` 矢量重画、受有效裁剪；信息性（`decorative(false)` + 名称）产生 `Role::Image` 语义记录，装饰性隐藏 |
| 图像资源 | `ImageSource`、`ImageFit`、`ImageState`、`ImageEvent`、`ImageRuntime`/`ImageRuntimeConfig`/`ImageDecodeGate`、`ImageView<M>`（`new`/`decorative`/`fit`/`radius`/`width`/`height`/`on_load`/`on_error`）、`fit_image`；`gelv_components::Image<M>` 转发 `ImageView<M>` | 布局叶先于像素；`ImageRuntime` 后台解码/缓存/失败记录/取消；`ImageStage` 按身份对账纹理与图像项；`on_load`/`on_error` 至多一次；信息性 `Role::Image` + alt 记录（装饰性隐藏）；错误占位 chrome 在适配层画 `error` 图标与（空间允许时）「无法加载图片」；根与布局叶都经 `ViewHost` 绘制 |
| 焦点、键盘与指针 | `gelv_ui::focus`：`FocusModel`/`FocusTarget`/`FocusRole`/`KeyDispatcher`/`KeyCommand`/`PointerModel`/`PointerOutcome`/`PointerHit`/`PointerTargetId`/`PointerStyle` 等平台无关纯模型；`RovingFocus` 等从根重导出 | 运行时核心持有焦点模型与指针模型、执行命令；挂载树提供可聚焦节点、组与命中矩形；重建后按身份对齐并回退；滚动目标 `scroll:<handle>`、分隔条目标与文本输入目标登记到同一模型；焦点环输出到窗口级焦点层 |
| 状态层 | `InteractionState`（公开只读快照）；`gelv_ui` crate 私有 `state` 模块的 `StateLayer`/`paint_state`/`StateWeights`/`StateSurface`（GPUI 无关）与标准过渡 | 运行时/焦点给出交互状态，`Pressable` 把它作为 `InteractionState` 交给内容闭包；状态层与动效由状态层子系统消费 token 与 `TransitionRuntime`；无底色控件由组件闭包直接选状态色、有底色控件由状态层叠画 |
| 滚动与虚拟化 | `ScrollState`/`ScrollAxis`/`ScrollBarVisibility`/`ScrollAlign`/`ScrollArea<M>`（`new`/`axis`/`scrollbar`/`width`/`height`/`on_scroll`/`child`）、`VirtualListState<K>`/`VirtualItemHeight`、`VirtualList<K, M>`（`new`/`item`/`state`/`item_height`/`selected_key`/`overscan`/`width`/`height`）；crate 私有 `scroll_wiring`/`runtime_scroll` 运行协议 | 运行时持有 `Scroll` 节点/滚动占位盒并路由滚动/键盘/焦点滚入；虚拟列表在挂载阶段只对实现索引调用 `key_at`/`item`，回收释放，稳定 id 身份段；`on_scroll` 帧末入队；语义 `Collection` 由列表给出 |
| 浮层、锚定与 Toast | `overlays` 模块：`DismissReason`/`OverlayPlacement`/`OverlaySide`/`OverlayAlign`、`PositionRequest`/`PositionResult`/`place_overlay`、`OverlayHost`/`OverlayOptions`/`OverlayFocusPolicy`/`OverlayLayer`/`LayerValues`/`OverlayKey`/`OverlayState`/`OpenTrigger`/`DismissIntent`/`OverlayInfo`、`TooltipState`、`ToastHostState`/`ToastHostModel`/`ToastHostConfig`/`ToastId`/`ToastEndReason`/`ToastTone`/`ToastSpec`/`ToastAction`/`ToastInfo`/`ToastStatus`/`ToastHostEvent`/`IntoToastSpec`、原语 `Popup<M>`/`Modal<M>`/`Tooltip<M>`/`ToastHost<M>`；`gelv_components::Popover`/`Menu`/`Dialog`/`Tooltip`/`Toast`/`ToastHost` | 运行时收集并提升浮层节点、以 `overlay:<key>` 前缀 lowering 内容、管理层级/嵌套父链与输入路由、在退场结束后卸载；组件把属性/消息映射为浮层原语；Toast 计时接入 `Clock` 与帧调度、按钮焦点目标与公告进语义树 |
| 文本输入 | `TextInputState`（`single_line`/`multiline`/`text`/`set_text`/`replace_text_with_history`，共享句柄）、`TextInput<M>`（`new`/`text_role`/`tone`/`placeholder`/`disabled`/`read_only`/`invalid`/`required`/`name`/`min_rows`/`max_rows`/`on_change`/`on_submit`/`on_focus`/`on_blur` 与语义关系）、`TextInputModel`/`Selection`/`EditCommand`/`Composition`/`EditOutcome`/`Motion`；`gelv_components::TextField`/`TextArea`（`TextAreaHeight`） | 运行时把焦点与 IME/键盘/指针命令路由给焦点的 `TextInput`；句柄跨重建保留；双绑定为挂载期诊断；`SetValue`/`Focus` 语义动作派发到同一编辑内核；字段框架由组件在其外组合 |
| 无障碍语义与 UIA | `semantics` 模块：`NodeId`/`SemanticId`/`Role`/`Action`/`ToggleState`/`Live`/`States`/`Relation`/`PixelBounds`/`Collection`/`RangeValue`/`Node`/`TreeBuilder`/`SemanticTree`/`Snapshot`/`NodeSnapshot`/`ActionRequest`/`ActionValue`/`ActionOutcome`/`ActionHandler`/`SemanticError`；`gelv_ui` crate 私有 `semantics_runtime`/`runtime_semantics` 与适配层 `adapter/a11y.rs` | 运行时从挂载元素与最终 bounds 建语义树并实现 `ActionHandler`；动作走同一命令；快照供测试；AccessKit/UIA 桥在 `adapter` 内 |
| 动效运行时 | `TransitionRuntime`（`tick`/`is_idle`/`next_deadline`/`poll_completed`/`retarget`）、`ReducedMotion`、`StandardTransition`（`Hover`/`Pressed`/`Selected`/`Disabled`/`FocusRing`/`OverlayEnter`/`OverlayExit`/`TooltipEnter`/`TooltipHide`/`ToastEnter`/`ToastExit`/`ScrollbarFade`/`ScrollTo`/`ProgressLoop`/`LayoutResize`）、`DurationRole`/`EasingRole`/`EasingCurve`/`TransitionTokens`/`TransitionStatus`/`TransitionTiming`/`TransitionView`/`Track`/`Interpolate`/`CompletedTransition`/`Activity`（`Spinner`/`Indeterminate`；`Box::activity`/`Frame::activity`） | 运行时每个窗口持有一份过渡运行时，轨道按身份+属性命名；下一帧时间取 `next_deadline`（连续动画期间按 16ms 调度量子只预约未来帧，纯等待计时器不触发中间帧，空闲/减少动态效果返回 `None`）；减少动态效果下立即成立且不请求过渡帧；状态层按标准过渡权重插值；浮层进退场/Toast/Tooltip/滚动条淡出/reveal 动效共用；Spinner/Progress 不定进度由运行时按 `ProgressLoop` 相位叠加绘制，确定进度随数据更新 |
| 运行时宿主与适配层 | `ViewHost<S, M>`（`new`/`with_app_scale`/`with_reduced_motion`/`with_clock`/`run`）、`MessageSender<M>`（`send`）；`Host` 静态 Box 场景入口；crate 私有 `RuntimeCore`/`RuntimeHook`/适配层（`adapter/view.rs`、`adapter/paint.rs`、`adapter/overlays.rs`、`adapter/scroll.rs`、`adapter/image.rs`、`adapter/icon.rs`、`adapter/text_input.rs`、`adapter/a11y.rs`） | 运行时核心与平台无关；适配层只做事件归一、绘制、主题/字体/窗口与唤醒；GPUI 类型不进入公共层；`ViewHost::run` 初始视图校验失败或运行失败返回 `UiError` |
| 测试环境 | `ViewSession<S, M>`/`ViewGeometry`/`ViewNodeGeometry`/`ViewOverlayGeometry`/`ViewNodeKind`/`ViewCapture`/`ViewScriptReport`/`ViewStepReport`、`InputScript`/`InputStep`（`Key`/`Click`/`Scroll`/`MoveTo`/`Hover`/`PointerDown`/`PointerUp`/IME 步骤）/`StepOutcome`/`InputReport`、`CapturedImage`/`ImageDiff`/`GeometryReport`/`RenderSession`/`run_input_script`/`render_cases`/`render_text_cases`、`ViewRunReport`/`run_view_script`/`ImagePaintItem`/`ImageRunStep`/`ImageRenderSession`/`IconProbeCase`/`IconProbeSession`/`ViewPerfReport`/`run_view_perf`/`measure_view_reflow` | 复用同一运行时与真实窗口输入路径；`ViewSession` 要求 `S`/`M: Clone + Send`；`dispatch_action` 走同一语义动作入口；语义快照来自运行时语义构造层；既有 Box `GeometryReport` 与 16 基线不变；失败产物写图像/差异/几何/语义/报告 |
| 组件库、陈列室与样例 | `gelv_components` 根导出 26 个内核组件与共享类型（`Text`/`Icon`/`IconName`/`Image`/`Surface`/`Divider`/`Badge`/`Button`/`IconButton`/`TextField`/`TextArea`/`TextAreaHeight`/`Checkbox`/`Switch`/`RadioGroup`/`RadioOption`/`RadioGroupDirection`/`Select`/`SelectOption`/`Tabs`/`TabItem`/`ListRow`/`ScrollArea`/`VirtualList`/`SplitPane`/`Tooltip`/`Popover`/`Menu`/`MenuItem`/`MenuEntry`/`Dialog`/`DialogSize`/`Toast`/`ToastHost`/`Spinner`/`StatusTone`/`Progress`/`ControlSize`，以及 `DismissReason`/`OverlayPlacement`/`OverlaySide`/`OverlayAlign`/`ToastEndReason`/`ToastId`/`ToastHostState`/`ToastTone`/`ScrollState`/`VirtualListState`/`TextInputState` 等重导出）；`gelv_gallery`（组件陈列室）；`gelv_samples`（五段集成样例） | 组件只通过公开原语构造 `Element<M>` 并实现 `Into`，不新增节点种类、不碰 GPUI/裸样式；组件行为测试用 `ViewSession`；陈列室与样例运行在 `ViewHost` 上 |

### 6.8 诊断、错误与验收

- `Element::validate()` 静态诊断、挂载期诊断与运行失败都用可读的 `UiError`；`Element::validate` 对空/纯空白诊断消息兜底为「元素校验失败：诊断消息为空」。`check_mountable` 在开窗或替换旧树前拒绝未知/不可挂载节点类别；初始视图失败不让窗口进入运行循环；后续重建失败结束宿主并返回错误；测试可直接断言错误文本的关键词（组件名/字段/目标）。
- 典型挂载期诊断包括：同一 `TextInputState` 被两个已挂载输入控件绑定、虚拟列表在实现窗口内出现重复 key（`VirtualList key 重复：index i 与 index j`）、`Image` 无法确定布局盒子、`SplitPane` 最小尺寸之和超过可用宽度（`SplitPane 溢出：min_first + min_second > 可用宽度`，浮层内容内同样适用）、浮层内容内出现 `VirtualList`（可读 `UiError`）、语义关系目标缺失/自指或 `error_message` 目标未 invalid。它们都属于作者/数据错误，以 `UiError` 报告。
- 运行时不吞掉诊断、不把作者错误渲染成空白界面；业务错误（校验失败、网络失败等）是应用状态，经属性回到组件，不进入 `UiError` 通道。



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

