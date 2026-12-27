# 组件运行时与页面元素树

相关文档：[component-api.md](component-api.md) · [ui-foundation.md](ui-foundation.md) · [engineering-foundation.md](engineering-foundation.md) · [box-model.md](box-model.md) · [layout-responsive.md](layout-responsive.md) · [typography.md](typography.md) · [text-input.md](text-input.md) · [focus-keyboard.md](focus-keyboard.md) · [accessibility.md](accessibility.md) · [overlays.md](overlays.md) · [scrolling.md](scrolling.md) · [motion.md](motion.md) · [kernel-components.md](kernel-components.md)

## 1. 它是什么

组件运行时是格律基座里把「页面视图、应用状态与用户输入」连成闭环的那一层。它持有消息队列与视图宿主的窗口：按页面的视图函数把应用状态变成页面元素树，把输入事件经交互原语变成消息，再经应用的更新函数得到新状态并重建视图。页面元素树 `Element<M>` 是页面、产品组件、内核组件与基座之间唯一的视图值：页面与组件都只产出它，运行时只消费它。

运行时属于 `gelv/ui` 的原语与运行时部分。组件库 `gelv_components` 只通过 `gelv_ui` 的公开原语构造 `Element<M>`，不扩展节点种类，也不接触渲染器、GPUI 类型或原始样式；`gelv_ui` 的公开模块（`element`、`interaction`、`layout`、`scroll`、`overlays`、`text_input`、`semantics`、`runtime` 与仅 `test-support` 公开的 `testing` 等）构成页面与组件可用的构造面，节点协议、挂载上下文、适配层与各运行时内核保持 crate 私有。运行时拥有挂载、调度、消息分发、重建与诊断；它不拥有业务状态机、业务数据、异步执行器、网络或文件访问。应用的更新函数在 UI 线程上运行；异步工作由应用自己启动，并通过消息回投结果。状态、主题、缩放、过渡、消息队列、浮层宿主与 Toast 队列都属于一个宿主实例，没有全局可变状态。

## 2. 页面元素 `Element<M>`

### 2.1 公开形状

```rust
// gelv_ui（gelv_components 重导出）
pub struct Element<M: Clone + 'static> { /* 私有节点：Rc<dyn ElementNode<M>> */ }

impl<M: Clone + 'static> Element<M> {
    /// 静态校验整棵视图树：按前序（节点自身先于子元素、兄弟按声明顺序）深度优先返回第一条可读诊断；没有诊断时返回 Ok。
    pub fn validate(&self) -> Result<(), UiError>;
    /// 只携带一条校验诊断、不绘制任何内容的元素；组件校验失败时返回它。
    pub fn diagnostic(message: impl Into<String>) -> Self;
    /// 语义附着（返回包装后的元素；规则见 §6.6）。
    pub fn semantic_id(self, id: impl Into<SemanticId>) -> Self;
    pub fn semantic_scope(self) -> Self;
    pub fn labelled_by(self, id: impl Into<SemanticId>) -> Self;
    pub fn described_by(self, id: impl Into<SemanticId>) -> Self;
    pub fn error_message(self, id: impl Into<SemanticId>) -> Self;
    pub fn controls(self, id: impl Into<SemanticId>) -> Self;
    pub fn semantic_live(self, live: Live) -> Self;
}

impl<M: Clone + 'static> Clone for Element<M>;              // Rc::clone 共享同一份不可变节点
impl<M: Clone + 'static> From<Box> for Element<M>;
impl<M: Clone + 'static> From<Text> for Element<M>;
impl<K: Clone + Eq + 'static, M: Clone + 'static> From<VirtualList<K, M>> for Element<M>;
```

`M` 是页面消息类型，约束 `M: Clone + 'static`。`Element<M>` 没有生命周期参数：回调、item 构建闭包与方案子树都拥有自己的数据，需要跨闭包共享的数据以 `Arc` 或克隆值移入。元素是不透明类型：没有公开字段、变体或节点构造器，页面不能 `match` 它，也不能从内部节点拼出元素。元素是拥有型描述值，`Clone` 克隆共享同一份不可变节点（`Rc::clone`，廉价），供组件把 `Element` 槽位捕获进 `Fn` 内容闭包；`Pressable` 的内容闭包随交互状态重复求值，同一节点克隆后可能出现在多处，运行时身份按访问路径而不是节点指针推导。克隆不是深拷贝，节点树仍不可变，页面仍不能在节点层操作。

页面通过布局原语、`Text`、`Surface` 与内核组件产生元素；`gelv_components` 通过 `gelv_ui` 的公开原语产生元素，并在自己的 `Into<Element<M>>` 实现里完成本地校验与语义属性。转换约定按孤儿规则分布：`gelv_ui` 自己的原语与值类型（`Box`、`Text`、`VirtualList<K, M>`、`Frame<M>`、`Pressable<M>` 等）为 `Element<M>` 实现 `From`；`gelv_components` 的组件构建器为 `Element<M>` 实现 `Into`（例如 `impl<M: Clone + 'static> Into<Element<M>> for Button<M>`），槽位与容器只约束 `impl Into<Element<M>>`，页面写法不因此改变。`Box` 仍是 `gelv_ui` 的非泛型几何原语，经 `From<Box>` 作为无消息子树嵌入；可容纳组件子树的容器由布局原语、`Surface`、`ScrollArea`、`SplitPane`、`Adaptive` 等构造。`Frame<M>` 是供 `Surface`、`Button`、`Badge`、`Switch`、`Tabs` 等组件展开的低层带样式容器原语（token 表面、边框、圆角、抬升、裁剪、内边距、对齐与子元素，不产生语义节点），页面使用组件而不是直接使用 `Frame`。

`UiError::new(impl Into<String>)` 是公开构造，`message()`、`Display` 与 `Error` 给出同一条中文可读消息。组件与运行时都用同一种错误类型报告作者错误，不新增第二套错误枚举。`Element::diagnostic` 携带一条作者提供的诊断消息；空或纯空白消息仍算一条诊断，`validate()` 用兜底文本「元素校验失败：诊断消息为空」报告，不把它当作无诊断。多条诊断按前序返回第一条：节点自身的诊断先于其子元素，兄弟按声明顺序。

### 2.2 内部节点种类（私有）

节点表示是 `gelv_ui` 的私有实现。下表是节点类别及其来源与运行时职责；组件不新增节点种类，组件的 `Into<Element<M>>` 把自身展开为这些原语的组合。

| 节点类别 | 来源（原语；组件落到这里） | 运行时职责 |
| --- | --- | --- |
| 容器（盒 / 布局 / 带样式容器） | `Box`、`HStack`、`VStack`、`Grid`、`Spacer`、`Frame<M>`、`SplitPane`、`Tabs` 内容容器、字段外围结构、`Dialog` 内容容器 | 盒协议测量/排布、裁剪、命中、绘制；子元素查找；`Frame` 降为带样式 Box 加 Stack/FrameLayout 子项且语义透明 |
| 文本 | `Text` 原语（`type.*` 角色 + 语义 tone + 对齐/换行/行数上限/溢出） | 塑形、测量、断行、省略、基线、绘制；布局测量与绘制共用同一换行上界；静态文本语义（`Heading`/`Text`） |
| 图标 | `gelv_ui::icons::IconGlyph`（14 个图标闭集 `Icon`、`IconSize`、语义 tone、可选可访问名称；`gelv_components::Icon` 以 `IconName` 重导出图标名）；`Icon`、`IconButton`、字段、`Menu`、`Dialog`、`Toast` 的图标槽落到这里 | 按最终 tone 解析 `color.text.*` 后矢量重画并受有效裁剪；信息性图标（非装饰且有名称）产生 `Role::Image` 语义节点，装饰性隐藏 |
| 图像 | `ImageView<M>`（`ImageSource`、`ImageFit`、圆角 token、宽高规则、`on_load`/`on_error`）；`gelv_components::Image<M>` 转发它 | 布局叶先于像素；异步解码、占位/失败 chrome（`error` 图标 + 空间允许时「无法加载图片」）、取消与卸载、加载/失败消息至多一次；信息性图像语义与失败描述 |
| 交互（`Pressable`） | 交互原语；`Button`、`IconButton`、`Checkbox`、`Switch`、`RadioOption`、`ListRow`（有 `on_press` 时）、`Tab`、`MenuItem`、`ListBoxOption`、`Select` 触发控件、字段标签（只聚焦文本输入或下一控件）、`Dialog` 关闭按钮等 | hover/pressed/focus-visible/disabled/loading/selected/invalid/checked/expanded、指针/键盘激活、状态闭包求值、语义动作与状态（含 `required`/`read_only`/`value`/`collection`/`range`） |
| 焦点作用域（`FocusScope`） | 焦点原语；`RadioGroup`、`Tabs`、`Menu`、`Listbox`（`Select` 展开列表）、`VirtualList` 与组件自行组合的组语义 | 焦点组、roving、陷阱、初始焦点与归还、容器焦点环、组语义（`required`/`invalid`/`disabled`/`busy`/`collection`/`range`/`modal`） |
| 文本输入（`TextInput`） | 文本输入接线；`TextField`、`TextArea` 落到这里 | 编辑、IME、光标/选区、滚动到可见、内部行滚动、textbox 语义与动作（`SetValue`/`Focus`）、清除动作由组件用 `Pressable` 组合 |
| 滚动视口（`Scroll`） | `ScrollArea<M>` 与 `VirtualList` 占位盒的视口机制 | 滚动、滚动条、滚动链、滚动锚定、焦点最小必要滚入；`on_scroll` 帧末入队；`Role::ScrollView` 语义与竖直范围 |
| 虚拟列表（`VirtualList`） | `gelv_ui::VirtualList<K, M>`（`gelv_components` 重导出），节点类别 `kind = "virtual_list"` | 只对实现索引调用 `key_at`/`item`；实现窗口 = 可见 ± overscan + 固定项；同构滚动占位盒与同一 `ScrollState`；稳定数字 id 身份段 `/@<id>`；高度回填、待修正一次、回收、roving 焦点与 `Collection` 语义；浮层内容内同一管线 |
| 可拖拽分隔（`Split`） | `SplitPane` | 分隔条拖拽/键盘调整/指针捕获/双击复位、窗格最小尺寸与溢出诊断、`on_resize`/`on_reset` |
| 自适应（`Adaptive`） | `Adaptive` | 按可用内联宽度只挂选中方案；未选方案不绑定、不布局、不参与命中与语义 |
| 浮层（`Overlay`） | `Popup<M>`、`Modal<M>`、`Tooltip<M>`、`ToastHost<M>`（`gelv_components` 的 `Popover`/`Menu`/`Dialog`/`Tooltip`/`Select`/`ToastHost` 落到这里）；内容子树由同一 `RuntimeHook` 以 `overlay:<key>` 前缀降低 | 提升到窗口浮层宿主；锚定/避让/层级/模态/inert/退场/焦点归还；嵌套浮层局部锚点与父链层序；Toast 队列、按钮焦点目标与 live 公告 |
| 语义包装（透明） | 任意 `Element<M>` 上的 `semantic_id`/`semantic_scope`/`labelled_by`/`described_by`/`error_message`/`controls`/`semantic_live` | 透明占据同一身份路径，把语义属性合并到被包装节点；不增加节点类别意义上的布局盒 |
| 诊断（`Diagnostic`） | `Element::diagnostic` | 不绘制、不挂载；`validate()` 返回诊断 |

各节点类别的实例由对应子系统在 `gelv_ui` 内独占的文件提供。私有协议 `ElementNode<M>` 规定节点自身的静态诊断、逻辑子元素、类型擦除、类别短名（`box`、`text`、`scroll`、`virtual_list`、`image`、`icon-glyph`、`pressable`、`focus_scope`、`text-input`、`split`、`adaptive`、`popup`、`modal`、`tooltip`、`toast-host`、`semantic`、`diagnostic` 等）与虚拟列表的擦除访问接口；`Element::from_node`、`Element::node`、`as_box`/`as_text`/`as_image`/`as_scroll` 是 crate 内访问点，公共名字里不出现节点类型。适配绘制只在 `adapter` 内按节点类别增加分支，公共名字里不出现 GPUI 类型。运行时 lowering 把节点转成同一份 Box 布局树：`Text`、`ImageView`、`IconGlyph` 降为布局叶或占位槽，`ScrollArea` 与 `VirtualList` 降为带 `ChildLayout` 的裁剪占位盒，`Adaptive` 只降低选中方案，`SplitPane` 由 `SplitNode` 分配窗格与分隔条，浮层节点在基础树中只保留触发者或零尺寸占位并另行布局内容树。

### 2.3 校验与诊断

静态校验在组件的 `Into<Element<M>>` 中完成：空标签或空名称、缺少必填槽位、重复值或重复 key、参数形状不合法等作者错误直接返回 `Element::diagnostic(可读消息)`。`Text::max_lines(0)` 在元素层是静态诊断「Text 的 max_lines 必须 ≥ 1」；直接调用排版请求时该值按 1 行夹取。`Element::validate()` 遍历视图树，按前序返回第一条诊断（`UiError`），没有诊断时返回 `Ok(())`。它是纯函数，不依赖窗口、主题快照或运行时，测试与组件编译样例直接调用。

挂载期诊断由运行时在挂载时检查，同样以可读的 `UiError` 报告：同一个 `TextInputState` 被两个已挂载的输入控件绑定（文本为「TextInputState 同时被 文本输入控件 #a 与 文本输入控件 #b 绑定；一个缓冲区只能有一个可编辑控件」）、虚拟列表在实现窗口内出现重复或缺失的稳定 key、图像无法确定布局盒子、`SplitPane` 最小尺寸之和超过可用宽度、语义节点 id 重复或关系目标缺失/类型不符、`error_message` 目标未标记 invalid 等。它们属于作者/数据错误，不是业务错误；业务校验错误（字段错误文案等）由父层状态经属性回到组件。

校验是视图挂载的事务边界：`validate()`、可挂载检查 `check_mountable` 或挂载期诊断失败时该视图树不挂载。初始视图失败使宿主 `run()` 返回 `Err(UiError)`，窗口不进入运行循环；后续重建失败使宿主以同一错误结束，不把非法树挂上去，也不静默丢弃诊断。`check_mountable` 在开窗或替换旧树前拒绝未知或未接入的节点类别，错误文本包含节点类别与实际 lowering 错误。

## 3. 交互原语与组件的构造方式

`gelv_components` 是独立 crate。它不能直接构造 `Element` 的内部节点，也不为每个组件在运行时里开专用节点种类；它把每个组件展开为 `gelv_ui` 公开原语的组合。为此 `gelv_ui` 除布局、`Text`、滚动、分隔、`Adaptive` 与浮层原语外，还公开下列交互原语。它们与布局原语一样只接收 token 句柄、闭枚举、语义角色、回调和子元素，不接受裸颜色、裸尺寸、裸时长、GPUI 类型或公共 trait object；`gelv/ui/tests/api_surface.rs` 对公开文件、样式面文件与公开签名做对应守卫。

### 3.1 可激活原语 `Pressable<M>`

```rust
// gelv_ui::interaction（根重导出）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InteractionState { /* 私有；Default 为静止挂载态 */ }

impl InteractionState {
    pub fn hovered(&self) -> bool;
    pub fn pressed(&self) -> bool;
    pub fn focus_visible(&self) -> bool;
    pub fn disabled(&self) -> bool;
    pub fn loading(&self) -> bool;
    pub fn selected(&self) -> bool;
    pub fn invalid(&self) -> bool;
    pub fn checked(&self) -> ToggleState; // Off / On / Mixed，默认 Off
    pub fn expanded(&self) -> bool;
}

pub struct Pressable<M: Clone + 'static> { /* 私有 */ }

impl<M: Clone + 'static> Pressable<M> {
    /// 由交互状态到视觉子树的构建函数。状态变化时只重新求值这棵子树，不调用页面 view/update。
    pub fn new(content: impl Fn(InteractionState) -> Element<M> + 'static) -> Self;
    /// 语义角色（Button / CheckBox / Switch / RadioButton / Tab / ListItem / MenuItem / ListBoxOption / ComboBox 等），
    /// 激活键、语义动作与状态由角色决定；未设角色时不产生语义节点、无键盘激活键。
    pub fn role(self, role: Role) -> Self;
    /// 可访问名称与描述（可见文本来自内容；图标按钮等无可见文本的控件由显式名称给出）。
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
    /// 焦点环形状（圆角 token）；由焦点子系统在窗口级焦点层绘制，避免被父级裁剪。默认跟随内容 Box 的圆角。
    pub fn focus_radius(self, radius: Token<Length>) -> Self;
    /// 激活时发出的消息值；disabled/loading 时不发。与 on_press_with 写同一激活槽位，后设置者生效。
    pub fn on_press(self, message: M) -> Self;
    /// 需要先写交互句柄再发消息时使用（如清除输入、修改拆分比例）：闭包在 UI 线程同步执行并返回消息。
    /// 它只允许改交互句柄或组件内部短暂状态，不执行异步、不读业务数据。
    pub fn on_press_with(self, action: impl Fn() -> M + 'static) -> Self;
    /// 激活时只把焦点交给绑定 TextInputState 的文本输入（字段标签点击聚焦）：不产生消息、不改文本。
    pub fn focus_text_input(self, state: TextInputState) -> Self;
    /// 激活时把焦点移到同一容器（身份路径父前缀）内之后的下一个启用可聚焦目标（非文本控件标签点击聚焦控件用）。
    pub fn focus_next(self, focus_next: bool) -> Self;
    /// 语义状态与值：required/read_only 写入语义状态（read_only 允许 Role::ComboBox），
    /// value 成为语义节点值（Select 触发控件的当前标签）。它们不改变激活键或指针行为。
    pub fn required(self, required: bool) -> Self;
    pub fn read_only(self, read_only: bool) -> Self;
    pub fn value(self, value: impl Into<String>) -> Self;
    pub fn expanded(self, expanded: bool) -> Self;
    /// 语义 id 与关系（相对当前语义作用域，见 §6.6）。
    pub fn semantic_id(self, id: impl Into<SemanticId>) -> Self;
    pub fn labelled_by(self, id: impl Into<SemanticId>) -> Self;
    pub fn described_by(self, id: impl Into<SemanticId>) -> Self;
    pub fn error_message(self, id: impl Into<SemanticId>) -> Self;
    pub fn controls(self, id: impl Into<SemanticId>) -> Self;
    /// 集合位置与数值范围（列表项/单选组/进度等；写入语义节点输入）。
    pub fn collection(self, collection: Collection) -> Self;
    pub fn range(self, range: RangeValue) -> Self;
}
```

内容闭包在挂载、重建以及 hover/pressed/focus-visible/父层属性变化时重新求值，返回该控件当前状态的视觉子树（通常是 `Box`/`Surface` + `Text` + 图标）。组件对 `accent`/`danger` 等需要状态专用 token 的表面可以在闭包里按 `InteractionState` 选 `ACCENT_HOVER`/`ACCENT_PRESSED` 等语义句柄；中性表面在这一层选择状态层，不需要页面参与。闭包不产生消息、不改业务状态，只读 `InteractionState` 与组件捕获的数据。运行时的状态层叠画根据内容根 `Box` 的背景 token 推断表面语义组（`ACCENT_DEFAULT` 对应强调组、`DANGER_DEFAULT` 对应危险组，其余为中性），前景色由内容闭包自己按状态选择；`quiet` 一类无底色控件由闭包直接选 `color.state.*` 状态色，有底色控件由状态层叠画，两者不重复叠加。

激活键由语义角色对应的 `FocusRole` 统一决定：`Button`/`Link` 为 Enter 按下立即激活、Space 在内部释放时激活；`CheckBox`/`Switch`/`RadioButton` 为 Space；`ListItem`/`MenuItem`/`Option` 为 Enter 或 Space；`ComboBox` 的 Enter/Space 发出打开请求，关闭态下 Up/Down 产生展开并前进一步的命令；不显示可按压反馈的节点不绑定激活键。指针在命中区内按下并在内部释放才激活，拖出取消；disabled/loading 不进入激活、不调用回调、不产生消息，loading 保持焦点与尺寸。重复按键（`repeat`）不重复触发激活或破坏性命令；Space 按下挂起 pressed 视觉、释放触发激活。`pressed` 只作为视觉状态，不写入语义 `states.pressed`（普通按钮不是切换按钮；可切换按钮的语义状态由 `checked` 表达）。

语义状态由同一份 `Pressable` 属性换算：`disabled`/`loading`/`selected`/`invalid`/`checked`/`expanded`/`required`/`read_only` 写入语义节点状态，`value` 写入节点值，`collection`/`range` 写入集合与范围输入；展开状态与值不改变激活路径。语义动作按角色给出并经 `Role::allows` 过滤：`Button` 为 Invoke（显式设置 `checked` 时加 Toggle），`CheckBox`/`Switch` 为 Toggle，`RadioButton`/`Tab`/`ListBoxOption` 为 Select，`ListItem` 为 Select + Invoke，`MenuItem` 为 Invoke，`ComboBox` 为 Expand/Collapse，`focusable` 为真且角色允许时追加 Focus。没有 `on_press`/`on_press_with` 绑定的 `Pressable` 不产生激活消息（受控组件在父层不接受变更时保持原值）；`on_press` 与 `on_press_with` 写同一个激活槽位，后设置者替换前者，同一次激活至多出一条消息。未设 `role` 的 `Pressable` 不产生语义节点、不绑定键盘激活键，但内容闭包、焦点环、指针按下/释放与 `on_press` 照常工作。

`focus_text_input` 用于字段标签等「点击只移交焦点」的激活：运行时按 `TextInputState` 句柄身份找到其挂载的输入控件并请求焦点（控件禁用时不生效），不产生消息、不进入语义树；标签同时设 `focusable(false)` 使其不进入 Tab 顺序。`focus_next` 用于非文本控件的字段标签：激活后在 lowering 顺序里找同一容器父前缀内之后的下一个启用可聚焦目标并请求焦点（`Pointer` 来源，不产生消息、不打开/提交控件）。两种激活都只改变焦点，不改变语义节点存在性。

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
    /// 各 Pressable 的 disabled/focusable(false) 负责）。
    pub fn required(self, required: bool) -> Self;
    pub fn invalid(self, invalid: bool) -> Self;
    pub fn disabled(self, disabled: bool) -> Self;
    pub fn busy(self, busy: bool) -> Self;
    /// 组语义：RadioGroup / TabList / List / Menu / ListBox / Dialog 等角色与名称、描述、关系。
    pub fn role(self, role: Role) -> Self;
    pub fn name(self, name: impl Into<String>) -> Self;
    pub fn description(self, description: impl Into<String>) -> Self;
    pub fn semantic_id(self, id: impl Into<SemanticId>) -> Self;
    pub fn labelled_by(self, id: impl Into<SemanticId>) -> Self;
    pub fn described_by(self, id: impl Into<SemanticId>) -> Self;
    pub fn error_message(self, id: impl Into<SemanticId>) -> Self;
    /// 组集合位置（容器用 Collection::container(total)）与数值范围（进度/滑块）。
    pub fn collection(self, collection: Collection) -> Self;
    pub fn range(self, range: RangeValue) -> Self;
}

#[non_exhaustive] pub enum RovingAxis { Vertical, Horizontal, Both }
#[non_exhaustive] pub enum RovingActivation { FollowFocus, OnConfirm }

/// roving 键位配置的闭集：轴、激活方式、是否首尾环绕、是否绑定 Home/End、是否启用首字符 typeahead。
#[derive(Clone, Copy, Debug)]
pub struct RovingFocus { /* 私有 */ }

impl RovingFocus {
    pub fn new(axis: RovingAxis, activation: RovingActivation) -> Self;
    pub fn wrap(self, wrap: bool) -> Self;          // 默认 true
    pub fn home_end(self, bound: bool) -> Self;     // 默认 true；RadioGroup 为 false
    pub fn typeahead(self, enabled: bool) -> Self;  // 默认 false；Menu/Listbox 为 true（按可见标签前缀）
}
```

roving 组的键盘、typeahead 与活动项规则以 `radio-group.md`、`listbox.md`、`kernel-components.md` 的对应组件为准；`FocusScope` 提供组语义、单一 Tab 停靠点、方向键/Home/End/typeahead 的移动、激活方式与焦点环/活动高亮所需的状态。组内选项仍是 `Pressable`（或列表行），活动项不进入业务值。`RadioGroup` 与 `Tabs` 使用 `FollowFocus`（焦点移动即激活），`Menu` 与 `Listbox` 使用 `OnConfirm`（移动只改活动焦点，Enter/Space 才确认）；`RadioGroup` 不绑定 Home/End 与 typeahead，`Menu`/`Listbox` 启用按可见标签前缀的 typeahead，缓冲窗口为 1 秒（`TYPEAHEAD_WINDOW`），非字符键、指针按下与浮层开关会清空缓冲。`VirtualList` 自带纵向、`OnConfirm`、不环绕、不绑 Home/End 的 roving 作用域；`Select` 的列表复用外层 `Role::ListBox` 作用域时关闭自动作用域。

逻辑焦点与真实焦点：组内实际焦点停在当前活动成员的 `Pressable` 目标上，活动项通过活动后代关系暴露给辅助技术，语义树把它作为焦点节点暴露，不是 Tab 停靠点；`FocusScope::focus_ring` 让焦点环画在容器边缘，域内成员不再各自重复画环。`Role::ListBox` 的 roving 作用域内指针悬停把启用成员设为活动项（焦点可见来源，移出后保留），指针按下聚焦成员同样用可见来源以保持活动高亮与容器环。焦点离开再进入时，停靠点按当前选中项优先（`FollowFocus` 组）或首个启用项计算。

`trap(true)` 只用于模态（`Dialog`）；语义构建要求 `states.modal` 只出现在 `Dialog` 角色上，其他角色 trap 会得到可读的 `UiError`。陷阱内的 Tab 循环、Esc 关闭与关闭后焦点归还由浮层原语与焦点子系统共同实现；非模态浮层（`Menu`、`Popover`、`Select`）不做焦点陷阱，关闭后焦点回到触发者。组级 `required`/`invalid`/`disabled`/`busy` 写入组语义节点的状态：`RadioGroup` 用 `invalid` 与 `error_message` 成对成立（字段错误存在且未禁用），`required` 对应字段必填，`disabled` 对应整组禁用，`busy` 对应加载/忙碌（`Spinner` 的 `Role::Progress` 名称与 busy 并存）；`collection`/`range` 分别承载集合位置与进度/范围值。

### 3.3 文本输入原语 `TextInput<M>`

编辑内核是纯值 `TextInputModel`（`&mut self`，见 text-input.md）；页面持有的是共享句柄 `TextInputState`（包装一个 `TextInputModel`，`Clone`、`&self`、内部可变），由文本输入接线交付。`TextField`/`TextArea` 由 `TextInput` 原语加字段框架组合而成。

```rust
// gelv_ui::text_input（根重导出；组件契约里的 TextInputState 即此）
#[derive(Clone)]
pub struct TextInputState { /* 私有：共享句柄，包装 TextInputModel */ }

impl TextInputState {
    pub fn single_line() -> Self;
    pub fn multiline() -> Self;
    pub fn is_multiline(&self) -> bool;
    pub fn text(&self) -> String;
    pub fn set_text(&self, text: impl AsRef<str>);
    pub fn replace_text_with_history(&self, text: impl AsRef<str>);
}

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
    pub fn required(self, required: bool) -> Self;
    pub fn name(self, name: impl Into<String>) -> Self;
    pub fn min_rows(self, rows: u8) -> Self;
    pub fn max_rows(self, rows: u8) -> Self;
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

`TextInput` 负责接收焦点与键盘/IME/指针选区的接线、编辑命令与事务、光标/选区/preedit 绘制与滚入、只读/禁用行为、textbox 的语义（名称、描述、值、选区、只读、无效、必填、禁用）与 `SetValue`/`Focus` 动作、滚动到光标可见、失焦提交或取消组字的规则。它不负责字段标签/说明/错误布局、清除按钮（组件用 `Pressable` + `on_press_with` 写回 `set_text("")` 并发 `on_change`）、提交按钮与业务校验；这些属于字段框架与页面。编辑模型维护撤销/重做历史（默认上限 100 步，`UNDO_MERGE_INTERVAL` 为 500ms 的合并窗口）；`TextArea` 通过 `min_rows`/`max_rows` 给出自动高度约束，内容超过 `max_rows` 时在输入内部纵向滚动，外框高度不增长。文本值经 `SetValue` 语义动作走同一编辑内核（`replace_text_with_history`）；只读、禁用或无目标时拒绝且无副作用，相同文本不改变也不发 `on_change`，文本变化时发一次 `on_change`。

`TextField`/`TextArea` 在 `TextInput` 外包字段框架（标签、说明、错误消息区、必填/只读/禁用、前后图标、清除动作），用相对语义 id 建立 label/description/error 关系；字段的布局稳定与错误让位遵循 field-framework.md。焦点与 IME 组字优先于快捷键；组字期间方向键/Enter/Esc 先给输入法；失焦时按 text-input.md 的规则提交或取消组字并发出对应的 `on_blur`。`TextInputState` 是已提交文本的唯一数据源：`on_change` 无载荷，应用在读消息时取 `state.text()`。同一 `TextInputState` 只能绑定一个已挂载输入控件；第二个绑定在挂载期以同一 `UiError` 报告，未选中的 `Adaptive` 方案与未选中的 `Tabs` 面板不绑定句柄，也不触发该诊断。

### 3.4 浮层与 Toast 原语的接口要求

`Dialog`、`Popover`、`Menu`、`Select`、`Tooltip`、`ToastHost` 是 `gelv_components` 的组件壳；它们落到 `gelv_ui::overlays` 的节点上（`Popup<M>`、`Modal<M>`、`Tooltip<M>`、`ToastHost<M>`，共享类型 `DismissReason`、`OverlayPlacement`、`OverlaySide`、`OverlayAlign`、`OverlayInsets`、`ToastId`、`ToastEndReason`、`ToastTone`、`ToastSpec<M>`、`ToastHostState<M>`、`ToastHostModel<M>`、`ToastHostConfig` 等）。`Popup`/`Modal`/`Tooltip` 的触发者与基础树同一次 lowering；内容子树由运行时以同一 `RuntimeHook` 单独布局、绘制、命中并建语义记录。

触发者与浮层内容成对出现：浮层节点携带触发者、内容子树、首选位置与避让要求；运行时把浮层登记到每窗口唯一的浮层宿主，按层 token、打开顺序与父链决定绘制/命中顺序。浮层声明键按整棵元素树路径派生（如 `root/3`；嵌套浮层如 `root/3/0/0`）。`Popup` 默认关闭、首选 `OverlayPlacement` 的默认边/对齐、外部点击可关闭、不移动焦点；缺少内容时报「Popup 缺少内容」。`Modal` 默认关闭、不显示关闭按钮、Esc 与遮罩点击可关闭；标题为可见标题兼可访问名称，空标题报「Modal 标题不能为空（可访问名称来源）」。`Tooltip` 没有 `open` 属性与回调，空提示文本报「Tooltip 提示文本不能为空」。

打开状态是父层 `bool` 属性；原语只报告关闭请求：关闭请求生成 `DismissReason`（`Escape`、`OutsidePress`、`TriggerActivated`、`AnchorLost`、`CloseButton`、`Programmatic` 六个变体），设有 `on_dismiss` 时只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`，同一次关闭请求只调用一个关闭回调；打开请求 `on_open_change(true)` 由页面/组件在用户激活触发者时发出，原语不改业务 `open`。父层仍是 `open` 的所有者并把它传回组件。第一次打开那次按下的释放不算外部点击，遮罩刚出现时不把打开点击转成关闭（防误触）。

浮层内容内的身份带 `overlay:<key>` 前缀：交互目标/焦点键为 `focus:`/`pointer:` + `overlay:<key>/<元素路径>`，内容内 `FocusScope` 作用域为 `scope:` + 同上，内容根的作用域 id 为 `overlay:<key>`（与 `OverlayFocusPolicy::scope_for` 一致）；内容语义记录的 origin 映射回元素树路径（`Popup` 内容子项下标 1、`Modal` 为 0；`Tooltip` 不建独立节点，文本并入触发者 description，已有描述以「；」合并）。

模态（`Dialog`/`Modal`）设置遮罩、焦点陷阱与背景 inert；初始焦点取内容里 lowering 顺序最靠前的启用可聚焦目标（可以是 `Pressable`、焦点作用域成员或 `TextInput`；内容含虚拟列表时优先取其当前活动项行根目标，`Dialog` 的关闭按钮在 `show_close_button(true)` 时成为初始焦点），有触发者时 `opener` 取触发者子树首个焦点目标，否则回退打开瞬间的当前焦点目标；关闭后经 `FocusModel::close_scope` 把焦点归还 `opener`（仍存在时），否则按焦点回退规则。内容内 `ScrollArea` 的 `scroll:<handle>` 与可拖拽 `SplitPane` 分隔条目标带浮层作用域并参与陷阱的 Tab 循环（注册顺序在内容 `Pressable` 与文本输入之后）。`Popup` 的 `focus_content(true)`（`Menu`/`Select`）同样在打开时把初始焦点移入内容；`focus_content(false)` 只登记焦点作用域、不移动焦点。

嵌套浮层：子浮层锚点取父浮层内容里的局部矩形，再按父宿主窗口矩形 + 表面内边距（`space.4` = 12dp）换算到窗口坐标；父浮层处于 Opening/Open/Closing 时子浮层才打开。父链使子浮层的有效层级不低于父链最大层值并总排在祖先之上；关闭父浮层时先以 `Programmatic` 关闭全部后代（各自唯一关闭消息）再关父浮层；外部点击只关闭最上层相关浮层并把焦点归还其触发者。

`ToastHost` 以节点形式出现在视图树中，运行时把它提升到 `layer.toast` 区域；`ToastHostState<M>` 是父层克隆共享的投递句柄（`push`/`clear` 只入队，宿主在下一次 `tick` 按顺序处理），`ToastHostModel<M>` 拥有可见堆叠（≤3）、等待队列（FIFO ≤16，满时丢弃最早等待项）、模态暂缓区（≤3）、计时/暂停、关闭与事件；计时与暂停使用注入的 `Clock`，`next_deadline` 参与帧调度。`ToastHost` 的 `on_remove` 按 `Removed(id, reason)` 映射消息（`ToastEndReason` 为 `Timeout`/`Dismissed`/`ActionTriggered`/`HostCleared`），`Action` 事件直接发动作消息，`Announce` 事件按 `Role::Text` + `states.live` 进入语义树。

Toast 的运行时接线：每条可见且可交互的 Toast 把该条实际存在的动作按钮与关闭按钮登记为窗口焦点目标（焦点 id 为 `toast-action:<id>`、`toast-close:<id>`，顺序先动作后「关闭通知」`TOAST_CLOSE_LABEL`，追加在普通焦点顺序末尾）；焦点进入、指针悬停在该条或窗口失活都暂停其计时；指针在 Toast 表面按命中区域激活动作/关闭（按下显示 pressed，命中区内释放才生效一次，按钮外释放或拖出取消），键盘 Enter/Space 走同一激活入口（Space 按下挂起、释放激活），焦点在 Toast 按钮上按 Esc 关闭该条（`Dismissed`）；模态存在时可见可交互 Toast 退回暂缓区，不可交互信息型仍显示并播报。无动作 Toast 默认显示 4 秒，带动作 8 秒（只有关闭按钮不延长），退场时长默认 90ms（减少动态效果下为 0）。

浮层内容支持的节点：`Box`、`Text`、布局原语（`HStack`/`VStack`/`Grid`/`Spacer`/`Adaptive`/`Frame`/`SplitPane`）、`Pressable`、`FocusScope`、语义包装、`TextInput`、`ImageView`/`Image`、`IconGlyph`、`ScrollArea`、`VirtualList` 与嵌套浮层节点（`Popup`/`Tooltip` 触发者内联降低并作为嵌套锚点；`Modal`/`ToastHost` 占位）。`VirtualList` 在浮层内容内与基础树同一惰性实现、回收、滚入与集合语义；`SplitPane` 在内容内以窗口坐标求几何、支持键盘/拖拽/复位与 `on_resize`/`on_reset`。内容内的 `TextInput`/`Image`/`IconGlyph`/`ScrollArea`/`SplitPane`/`VirtualList` 只在浮层内容 live（声明 `open` 或宿主 Opening/Open）时解析/命中/绘制；`ScrollArea` 的内容滚动帧与 `on_scroll` 并入全局滚动运行时。内容滚动区域的焦点目标 `scroll:<handle>` 带所在浮层/非 roving 组作用域，进入模态陷阱的 Tab 循环，非模态浮层的滚动目标随浮层作用域在 Tab 离开时关闭并继续。`Popup` 触发者的 `expanded`/`controls` 关系由运行时语义构建注入（`expanded` 按打开状态，`controls` 仅在内容根产生非静态文本语义节点时设置）。

首帧与退场：浮层宿主定位与内容图像/滚动帧挂载在同一渲染帧内完成——适配层在宿主同步/打开后补跑一轮运行时布局并对账图像阶段，打开首帧定位时内容图像（窗口坐标 Stage 项）与内容滚动帧/滚动条/焦点状态已经挂载并绘制，图像像素在异步解码完成后出现；退场（Closing）内容不再交互，但内容图像随宿主矩形继续绘制直到宿主移除。

### 3.5 组件的展开示例

`Button` 由 `Pressable::new(|state| 视觉子树)` + `role(Role::Button)` + 名称（label）+ `disabled`/`loading` + `focus_radius` + `on_press(message)` 组成；图标以 `IconGlyph` 原语放进内容闭包，装饰性隐藏。`IconButton` 同样组合，名称由 `AccessibleName` 给出。`Checkbox`/`Switch` 是 `Pressable` + `CheckBox`/`Switch` 角色 + `checked` 状态；激活消息在组件转换时按「下一次值」计算（`Checkbox` 在 `indeterminate` 时下一次为选中），因此 `on_change` 的映射闭包属于组件数据，`Pressable` 只负责激活；标签文本放进内容，整块命中区可点。

`RadioGroup`/`Tabs` 由 `FocusScope`（`FollowFocus`；`RadioGroup` 不绑定 Home/End 与 typeahead，`Tabs` 绑定左右键与 Home/End）加每个选项的 `Pressable`（角色 `RadioButton`/`Tab`，`checked`/`selected` 状态）组成，激活消息映射到 `on_change(value/key)`；`Tabs` 只挂选中标签的面板。`Menu`/`Listbox`（`Select` 展开列表）由 `FocusScope`（`OnConfirm`、typeahead、Home/End）加 `Pressable` 选项（角色 `MenuItem`/`ListBoxOption`，`selected` 状态）组成；`Select` 的列表使用 `VirtualList` 承载选项、外层 `Role::ListBox` 作用域与容器焦点环；活动项与选中项分离由 `FocusScope`/`Listbox` 契约提供，关闭与焦点归还由浮层原语提供。

`ListRow` 是 `Pressable`（角色 `ListItem`，`selected`/`disabled` 状态）加 `leading`/`trailing` 槽位与纯文本字段；放在 `VirtualList` 中时行不建立自己的 Tab 停靠点，由列表的 roving 作用域托管。`Dialog` 展开为 `Modal` 浮层原语（标题作为可见标题与可访问名称，内容为标题行、可选关闭按钮、描述、body 与 actions 的列容器，`show_close_button` 与关闭策略直接映射）；`Modal` 原生承担模态作用域、焦点陷阱与关闭归还；关闭按钮与 actions 中的按钮各自是 `Pressable` 组件（Button/IconButton），各自发消息。`Image` 是图像节点（来源句柄 `ImageSource`、alt/装饰、适合模式、圆角、尺寸/纵横比、`on_load`/`on_error`）；解码与缓存属于图像子系统，`Image` 组件只组合节点与参数。`Spinner`/`Progress` 是非交互展示，`Spinner` 旋转与不定进度由 `Activity` 与 `ProgressLoop` 驱动，可见加载/进度语义经 `range`/`busy` 写入，减少动态效果下为静态，不产生业务消息；确定进度随父层数据更新。

页面不接触上述交互原语；它们与布局原语同属基座层公开 API（组件构造面）。页面只通过内核组件与布局原语得到 `Element<M>`。

## 4. 事件、消息、更新与重建

### 4.1 视图函数与更新函数

页面以一对函数交给宿主：视图函数 `view(&S) -> Element<M>` 是显式状态的纯函数，更新函数 `update(&mut S, M, &MessageSender<M>)` 是唯一修改应用状态的地方。两者都拥有 `'static` 生命周期并在 UI 线程上运行；`S`、`M` 不要求 `Send`/`Sync`，只有需要跨线程回投消息时才要求 `M: Send`（见 §5.1 的 `MessageSender`）。

视图函数只读 `&S`：它不修改状态、不读全局可变值、不做 IO、不发消息、不等待异步；需要移入回调的数据（`Arc`、句柄克隆、复制值）显式克隆进闭包。视图函数与更新函数都不接触窗口、GPUI 类型、主题快照或渲染上下文。更新函数收到一条消息，同步修改 `&mut S`，可以在其中克隆 `MessageSender<M>` 启动后台工作（线程、执行器或应用自有任务），也可以什么都不做；它不直接调用视图函数，运行时在当前批消息全部处理完后调用一次 `view(&S)`。

命令与异步属于应用：运行时没有命令类型、没有执行器、没有超时与重试策略。后台工作完成、失败或重试后，调用 `sender.send(M)` 把结果变成一条新消息；消息按到达顺序进入同一队列，由运行时更新状态并重建。没有全局可变状态，也没有全局主题或全局消息总线：状态、主题、UiScale、过渡运行时、消息队列、浮层宿主与 Toast 队列都属于一个宿主实例（一个窗口）。卸载宿主后其 `MessageSender` 仍可被后台任务持有，`send` 变成无操作（消息丢弃，不 panic）。

### 4.2 事件来源与处理

运行时把每类输入归一到一组命令；命令要么只改变组件上下文的短暂状态（可能只重算该交互子树并请求一帧），要么调用组件回调得到一条消息（入队）。原始指针、键盘、IME 事件不交给页面。

| 来源 | 运行时/原语处理 | 产出 |
| --- | --- | --- |
| 指针移动 | 用最终布局几何与有效裁剪做命中（已定位的浮层内容按其 laid 树优先）；hover 目标变化才更新 hover 与状态层；指针离开窗口只清 hover、保留按下与捕获 | 短暂状态；不发消息 |
| 指针按下/释放 | 先经浮层接线判外部点击、触发者切换与模态遮罩（打开那次按下的释放不算外部点击）；`Pressable` 在命中区内按下显示 pressed，在内部释放且未拖出才激活；滚动条、SplitPane 分隔条、文本选区取得指针捕获并在窗口外继续追踪；disabled/loading 目标返回禁用命中，不接收指针 | 激活时一条回调消息（若绑定）；原语写句柄 |
| 指针拖拽 | 滚动条 thumb 映射偏移、SplitPane 分隔条 `apply_drag` 写入 `SplitState`、文本输入拖选；分隔条只在值实际变化时每帧至多一条 `on_resize`，同一分隔条 500ms 且 4dp 内再次按下触发 `apply_reset` 与 `on_reset` | 原语写句柄；可选 `on_resize`/`on_scroll` 消息 |
| 键盘 | 焦点系统按优先级分发：输入法已消费的键 → 最顶层浮层/模态局部键（Esc 关闭、非模态浮层 Tab 离开）→ Tab/Shift+Tab → 当前焦点控件本地键（roving、激活键、虚拟列表方向/Home/End/PageUp/PageDown/typeahead、分隔条方向/Home/End、文本编辑）→ 祖先键盘作用域 → 全局快捷键；已消费的键不再冒泡，模态打开时后台作用域与全局快捷键失效，重复键不重复触发激活 | 激活/移动/关闭请求；只移动焦点的键不发业务消息 |
| 输入法 | 适配层的 `EntityInputHandler` 把平台组字/提交/取消归一为 `ImeEvent`；编辑进入 `TextInputState` 的 `TextInputModel`；preedit 不写已提交缓冲；组字期间方向键/Enter/Esc 先给输入法；失焦按规则提交或取消组字 | 提交时一次 `on_change`；取消不发 |
| 滚动 | 滚轮/触控板、键盘滚动命令、滚动条轨道/thumb 与程序化目标都驱动共享 `ScrollState`；滚动链最内层先、轴独立、边界传外层；滚动条自动显隐与淡出；焦点滚入与文本光标/选区滚入按最小必要；布局纯夹取不产生通知 | 可选 `on_scroll`：一帧至多一次（可叠加时间窗口），帧末入队；最终 `offset()` 准确 |
| 定时器与动效 | 注入的 `Clock` 驱动状态层过渡、`TransitionRuntime`、浮层进退场、Toast/Tooltip 计时、滚动条淡出、程序化滚动动画与 `Activity`（Spinner/不定进度）；连续动画按至多 16ms 的节拍预约下一帧，纯等待计时器只在到期时请求帧 | 过渡完成可能改变挂载树；Toast 超时/移除与浮层状态消息 |
| 浮层关闭请求 | Esc、外部点击、触发者切换、锚点丢失、关闭按钮与父层程序化关闭经浮层原语产生 `DismissReason` | 组件映射为 `on_dismiss(reason)` 或 `on_open_change(false)`（二选一）；焦点归还 |
| 异步完成回投 | `MessageSender::send(M)` 入队并在帧外唤醒运行时；帧内投递不重复唤醒，帧末按剩余队列预约下一帧 | 一批消息，触发更新与重建 |
| 图像加载/失败 | 图像子系统完成解码或失败后、且来源仍挂载且未被替换，才产生回调；缓存命中挂载即 Loaded，无 Loading 帧；解码完成经共享唤醒回调请求一帧 | 每个来源请求至多一次 `on_load`/`on_error` |
| Toast 动作/移除/公告 | 宿主激活动作按钮、某条结束或某条首次可见时 | 动作消息（若绑定）、`on_remove(ToastId, ToastEndReason)`、`Announce` 进入语义 live region |
| 语义动作（UIA） | Invoke/Toggle/Select/Expand/Collapse/SetValue/Focus/Dismiss 经语义节点校验后派发到与指针/键盘相同的命令；不可达、inert、禁用、未声明动作或非法值被拒绝 | 与对应输入相同的消息；SetValue 文本变化发一次 `on_change` |
| 窗口尺寸变化 | 视口变化触发整窗重排并重新选择 Adaptive 方案；有效缩放为系统 DPI × 应用缩放，当前只在创建宿主时由窗口系统 DPI 与应用缩放合成。跨显示器 DPI 变化后以 `UiScale::recompute(previous_system_dpi, new_system_dpi, None)` 重算并整窗重建约束与布局是设计条款：`recompute` 只提供纯数值重算，适配层尚未监听 DPI 变化也未做整窗重建（见 [docs/todo.md](../../todo.md) 的已知缺口），不做局部缩放 | 无业务消息；状态与句柄保留 |

disabled/loading 的控件不进入激活路径：不调用回调、不发消息、不移动焦点；loading 不销毁焦点与尺寸。disabled 目标不接收指针命中，也不产生可触发的语义动作。同一用户动作只产生一条消息（Toast 动作触发按 toast.md 另有移除通知的两条协议除外）；事件被消费后不再冒泡到全局快捷键。指针移动未改变 hover/活动目标、滚轮到边界、重复的失焦/聚焦尝试、注入时钟推进但没有到期工作等情形不产生帧请求与消息。系统光标样式取指针模型的角色（`Clickable` → 手形、`TextInput` → I 形、`Drag` → 拖动、`Default`/`Disabled` → 箭头；滚动条拖动中强制 `Drag`），在下一帧绘制期整窗设置，事件处理只更新指针模型并按需请求帧。

### 4.3 消息队列、批处理与同帧合并

运行时持有一个先进先出的消息队列。输入回调同步返回的 `M`、定时器与过渡到期产生的消息、图像加载/失败回调与 `MessageSender::send` 的消息都进入同一队列；回调不直接调用更新函数。共享邮箱由 `Mutex` 保护队列、关闭标记、帧内激活标记与唤醒回调，因此 `M: Send` 时 `MessageSender<M>` 自动是 `Send + Sync`。

1. **入队**：一次输入事件按确定顺序调用至多一组回调，产生的消息依次入队；异步、定时器与图像回调消息在到达时入队并唤醒运行时。帧处理期间的入队只追加到队列，不重复唤醒；帧末由运行时按剩余队列决定是否请求下一帧。
2. **批处理**：运行时在有消息时按当前帧预算取出一批（每帧至多 `MAX_MESSAGES_PER_FRAME` = 256 条）并逐条调用 `update(&mut S, msg, &sender)`；更新函数运行期间新入队的消息（包括它自己 `send` 的）进入下一批，不在本次调用栈里递归触发更新。每批消息处理完后调用一次 `view(&S)`、校验、可挂载检查并替换当前根元素；`update` 自投递的链式消息在同一帧继续按批处理，直到预算用尽或队列为空。
3. **重建与出帧**：重建是 `view` → `validate` → `check_mountable` → 替换当前根元素的一次事务；校验或可挂载检查失败时旧树不被替换，宿主以同一错误结束。重建递增页面代次（用于决定 `Pressable` 内容闭包是否重新求值）并置语义树为脏。布局与绘制不在消息处理里做：适配层在一次渲染帧中对最终根元素只做一次布局与绘制，因此一帧内处理多批消息、发生多次视图重建时只提交一帧画面。
4. **同帧合并与空闲**：同一批内的多条消息合并为一次重建；一帧内可以处理多批但只布局、绘制并提交一次；每帧预算用尽时剩余消息留在队列，帧末请求下一帧继续，保证消息最终按顺序处理，也避免应用自激消息饿死渲染。没有消息、没有输入、没有活动过渡或到期计时器时不请求帧；注入时钟推进而没有到期工作时也不产生帧。

### 4.4 重建、身份与状态保持

元素树是描述值，运行时每次重建都从 `view` 得到一棵新树并挂载；它不原地修改旧树。重建时父层持有的业务状态与句柄不丢，短暂状态与焦点按身份对齐。

**身份**：运行时为挂载节点分配稳定身份。访问路径的编码是：根 `/`；布局/Box 子项按声明顺序追加 `/{index}`；`Pressable`/`FocusScope` 的内容子树追加 `/c`；语义包装透明、不增加路径段；`Adaptive` 只进入选中方案并按该方案在 `Adaptive` 子项中的声明序号追加段；`SplitPane` 两窗格为 `/0`、`/1`，合成视觉分隔条为 `<SplitPane 路径>#divider`；虚拟列表实现项的身份段为 `{列表路径}/@<id>`，其中 `id` 是稳定数字 id，同一逻辑索引 + 同一稳定 key 在回收与重建之间保持同一 id；浮层内容在运行时内部使用 `overlay:<key>/…` 键，语义与几何 origin 映射回元素树路径（`Popup` 内容子项下标 1、`Modal` 为 0）。虚拟列表项用稳定 key `K`；绑定父层交互句柄的控件（`TextInputState`、`ScrollState`、`SplitState`、`VirtualListState`、`ToastHostState`）以句柄身份识别（同一个句柄跨重建、跨 `Adaptive` 方案切换仍是同一控件）；其余节点用「父身份 + 子项声明顺序」的路径。滚动区域焦点目标为 `scroll:<handle>`，Toast 按钮焦点目标为 `toast-action:<id>` 与 `toast-close:<id>`。语义 id 只用于无障碍关系，不决定焦点身份。

**保持规则：**

- 父层句柄：`TextInputState` 的缓冲区、选区、IME 组字与撤销历史，`ScrollState`/`VirtualListState` 的偏移、锚点、实现窗口与活动/选中 key，`SplitState` 的比例与第一窗格尺寸锚点，`ToastHostState` 的队列、可见项、计时与播报状态，都随句柄跨重建保留；重建只重新绑定，不重置。同一个 `TextInputState` 同时被两个已挂载控件绑定是挂载期诊断；未挂载的 `Adaptive` 方案与未选中的 `Tabs` 面板不绑定句柄，也不触发该诊断。`on_scroll` 的节流状态与观察偏移按 `ScrollState` 句柄在重建间保持。
- 焦点与短暂状态：hover、pressed、focus-visible、焦点、roving 活动项、滚动条自动显隐、分隔条拖动、Tooltip 延迟、浮层退场进度与过渡轨道按身份保留。焦点控件仍在且启用时保持焦点与 focus-visible；被卸载、禁用或移出可见树时按 focus-keyboard 的回退链落到 roving 组入口、最近合法祖先、浮层打开者、顶层模态内首个合法项、窗口默认焦点或首个停靠点，不留在失效节点上。文本输入焦点变化时对账 `on_focus`/`on_blur` 与失焦组字；虚拟列表的焦点目标同步到当前活动行；`FocusScope` 的模态陷阱在挂载时打开作用域、卸载或退出模态时关闭并把焦点归还打开者。
- 弹窗与浮层的打开状态是父层 `bool`；父层把它设为 `false` 后浮层进入 Closing，退场结束才卸载；重建不会重新开始已开始的退场，也不会重复进入。关闭后焦点归还打开者（仍存在时）。Closing 内容不接受交互，但已挂载的内容图像随宿主矩形绘制到移除。
- `Adaptive` 与 `Tabs`：只挂载选中分支；方案切换或标签切换时，父层状态与句柄保留，短暂状态按身份保留；新分支中没有原焦点节点时按回退规则处理，新分支中有绑定同一 `TextInputState` 的输入控件时焦点恢复到它；滚动锚点由滚动子系统按 `ScrollState` 保持。未选分支不绑定、不布局、不命中、不进语义树；发现阶段可能为收集文本而求值未选 `Adaptive` 方案中 `Pressable` 的内容闭包，但其目标、状态层、命中、焦点与绘制都不挂载。
- 虚拟列表：被实现的项是「视口可见项 + overscan + 固定项」；固定项包括当前活动项、持有焦点或正在 IME 组字的项、作为打开浮层锚点的项。项构建闭包 `item` 与 `key_at` 只对被实现的索引（以及按 key 定位）调用，实现集合在一帧内缓存，供 lowering、几何、语义与定位复用；被回收的项释放其元素、回调、短暂状态与未完成的过渡，图像解码与加载回调随卸载取消；选中、活动、展开与滚动锚点按稳定 key 保留，活动项滚出视口或被回收后仍保留逻辑焦点，滚回或键盘移动到它时重新实现并滚入视野；高度回填在估计模式下最多修正一次待修正请求。
- loading/disabled：不激活、不发消息；为当前焦点控件设置 disabled 前先确定焦点去向；loading 保持焦点与尺寸。
- 失效回调：回调只属于产生它的那棵已挂载树。重建后旧树的回调被丢弃，输入只分发给当前命中或焦点节点；未选分支、被回收的列表项、已关闭浮层与已卸载组件的回调不再被调用。已经由回调返回并入队的消息是有效消息，照常处理；`MessageSender` 的消息属于应用层，与元素是否挂载无关。
- 过渡轨道以「身份 + 属性」命名；同一轨道在重建后继续，重定向从当前值续接，不因重建跳变或重新开始（motion.md）。减少动态效果下状态立即成立，不生成过渡帧。

## 5. 视图宿主与帧调度

### 5.1 视图宿主入口 `ViewHost<S, M>`

```rust
// gelv_ui（根重导出）
pub struct ViewHost<S: 'static, M: Clone + 'static> { /* 私有 */ }

impl<S: 'static, M: Clone + 'static> ViewHost<S, M> {
    /// 显式主题、初始状态、纯视图函数与消息更新函数；默认应用缩放 1.0、SystemClock、
    /// 默认减少动态效果为 `ReducedMotion::Full`（系统「减少动态效果」设置的读取尚未接入适配层），
    /// 由 `with_reduced_motion` 显式覆盖。主题固定，运行期间不切换。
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
    pub fn with_reduced_motion(self, reduced_motion: ReducedMotion) -> Self;
    /// 注入单调时钟（默认 SystemClock；确定性测试用 Arc<ManualClock>）。
    #[must_use]
    pub fn with_clock(self, clock: Arc<dyn Clock + Send + Sync>) -> Self;
    /// 打开窗口、构建初始视图并运行到窗口关闭；作者错误或运行时失败返回可读的 UiError。
    pub fn run(self) -> Result<(), UiError>;
}

/// 可克隆的消息投递句柄：入队并唤醒运行时，不直接调用 update。
#[derive(Clone)]
pub struct MessageSender<M: Clone + 'static> { /* 私有：共享邮箱 + 唤醒回调 */ }

impl<M: Clone + 'static> MessageSender<M> {
    /// 在 UI 线程或（M: Send 时）任意线程投递一条消息；宿主结束后的投递是无操作。
    pub fn send(&self, message: M);
}
```

**与 `Host` 共存**：`Host::new(theme, Box).with_app_scale(f32).run()` 是静态 Box 场景与原语夹具的入口，保持不变；`ViewHost` 是带消息的页面元素树入口。`Host` 不增加 view/update 方法，两个入口共用适配层的窗口选项、字体注册与主题/UiScale 处理，互不替代。

**主题与 UiScale**：主题是宿主创建时注入的已预热快照，一个宿主运行期间不变；切换主题即换一份快照并重新创建宿主（「跟随系统外观」由应用外壳在创建宿主前选择 profile；陈列室与样例的多主题矩阵由分场会话用新主题重开窗口覆盖）。有效 `UiScale = 系统 DPI × app_scale`；系统 DPI 来自窗口，在创建宿主时与 `app_scale` 合成（`UiScale::from_app_scale`）。`UiScale::recompute(previous_system_dpi, new_system_dpi, None)` 是提供数值重算的纯函数与钩子；跨显示器 DPI 变化后用 `recompute` 重算并整窗重建约束与布局是设计条款，当前适配层不监听 `WM_DPICHANGED`、也未做整窗重建（见 [docs/todo.md](../../todo.md) 的已知缺口），不做局部缩放；应用缩放只在创建宿主时给出，默认 1.0，合法值是有限正数，`run` 在打开窗口前拒绝非有限或非正值并返回「应用缩放必须是有限正数，收到 {值}」。

**减少动态效果与时钟**：`ViewHost::new` 默认 `ReducedMotion::Full`，`with_reduced_motion` 显式覆盖；宿主对系统「减少动态效果」设置的读取尚未接入适配层（见 [docs/todo.md](../../todo.md) 的已知缺口）；确定性测试总是显式注入 `ReducedMotion` 与 `ManualClock`。时钟经 `Clock` 抽象注入，默认 `SystemClock`；时钟只驱动过渡运行时、状态层、滚动动画与 Toast/Tooltip 计时，不读系统墙钟做动画判定。减少动态效果不改变状态语义、焦点、命中区与 Toast 时长：过渡与退场立即成立（Toast 退场时长为 0），计时与暂停规则不变。

**窗口与单窗口边界**：一个 `ViewHost` 打开一个可调整大小的真实窗口，初始逻辑视口 1280×800，窗口标题为「格律 — 页面」。窗口大小变化触发整窗重排与 `Adaptive` 重新选择，状态与句柄保留。窗口关闭后 `run` 返回 `Ok(())`，挂载树、消息队列、过渡与计时器随之释放，`MessageSender` 之后的投递是无操作。一个进程只启动一次 GPUI 应用；多窗口与多顶层（命令面板等）不在单窗口宿主的模型内：每个窗口各自拥有主题、UiScale、消息队列、浮层宿主与 Toast 队列，不共享可变全局状态。

**错误**：`run` 在打开窗口前检查应用缩放、初始视图的 `validate()` 与可挂载检查；参数非法、初始诊断或不可挂载节点类别都返回 `Err(UiError)`，不打开窗口。字体注册、窗口创建、渲染与运行基础设施失败、后续重建的校验/挂载失败、语义构建失败与排版失败都结束宿主并返回可读的 `UiError`；作者错误不进入业务错误通道，也不以空白窗口继续运行。

**`MessageSender<M>` 的线程语义**：句柄内部是共享邮箱与唤醒回调；当 `M: Send` 时它自动是 `Send + Sync`，可克隆给后台线程或任务；当 `M` 不是 `Send` 时只能在 UI 线程使用。`send` 入队并请求一帧（或在帧内只入队），从不在调用线程同步执行 `update`；队列保持到达顺序。宿主结束关闭邮箱、清空队列并丢弃唤醒回调，之后的 `send` 是无操作。图像解码等后台完成通知复用同一唤醒回调请求一帧，而不增加消息或改变帧内入队的去重语义。

### 5.2 帧调度

运行时只在有工作可做时请求帧；空闲时不轮询、不持续渲染，空闲窗口在一段时间内的帧数为 0。请求帧的来源是：输入事件改变了短暂状态（hover、pressed、focus-visible、拖拽）或产生了消息；消息队列非空（处理一批消息、更新状态、重建视图）；状态层过渡、浮层过渡、程序化滚动动画、`Activity`（Spinner/不定进度）等活动，`next_deadline` 取活动过渡与计时器的最早截止时间，每帧用注入的 `Clock` 调用 `tick(now)` 并执行完成动作（浮层退场结束卸载、焦点归还等）；计时器（Toast 自动消失与暂停/恢复、Tooltip 延迟、滚动条淡出、`on_scroll` 时间窗口）使用同一注入时钟；`MessageSender::send`、后台完成唤醒或适配层请求；窗口尺寸/缩放变化（跨显示器 DPI 变化按 §5.1 尚未接入）、图像解码完成或失败（仅仍挂载的来源）、语义动作。连续动画存在时（活动指示、状态层权重过渡、浮层过渡、程序化滚动动画）下一帧压在 `ANIMATION_FRAME_INTERVAL`（16ms）内，作为显示刷新的调度量子，而不是用户可见的动效时长；动效相位与时长只来自主题 `motion.*` token（活动指示用 `ProgressLoop`，`slow` + `linear`）。纯等待类截止时间（Toast 超时、Tooltip 延迟、滚动条淡出、`on_scroll` 时间窗口）不触发中间帧；空闲或减少动态效果下没有过渡帧。

一帧由适配层驱动，顺序固定：

1. **消息与重建**：取 `now = clock.now()`，调用 `step(now)` 按 §4.3 处理当前帧预算内的消息批，每批结束后重建并校验；失败即结束宿主。
2. **图像根与布局**：图像根先做自身阶段对账；其余根运行「求值 → lowering → 布局 → 对账」循环，至多 `MAX_MOUNT_PASSES`（4）轮。求值阶段推进状态层权重、对账交互状态、按公共状态快照或页面代次变化重新求值 `Pressable` 内容闭包并收集文本叶；文本经 `TextMeasure`/`TextShaper` 在真实主题与字体目录下测量，`TextWrapRecorder` 记录换行上界供绘制复用同一 `max_width` 与 f64 应用缩放口径；布局按 Box 协议排布，同步 `Adaptive` 选中方案与 `SplitPane` 几何，对账焦点目标、失效目标清理与回退、状态层并构建场景。
3. **浮层宿主**：同步浮层声明、推进浮层过渡/Tooltip/Toast 计时、测量定位并处理打开请求；本帧有浮层打开时再补跑一轮布局，使内容图像（窗口坐标 Stage 项）、内容滚动帧/滚动条与焦点状态在打开首帧即已挂载；随后对账布局内图像叶与错误占位 chrome。
4. **绘制**：基础层按顺序输出容器背景/边框/圆角/裁剪/阴影、状态层叠画、活动指示叠加层（Spinner 弧/不定进度段）、图标矢量、文本、文本输入选区背景、窗口级焦点环、文本输入光标/组字下划线、滚动条 overlay、图像叶、错误占位、浮层宿主层（按宿主有效顺序：遮罩、表面、内容场景与内容媒体/滚动条、Toast 表面与按钮状态层），并在绘制期设置整窗系统光标样式；全部颜色/尺寸/圆角/阴影/时长只经已预热主题快照与 token 解析，GPUI 类型不越过适配层。
5. **语义**：用最终 bounds 与浮层可见性构建或刷新语义树快照（仅脏时重建，一帧至多一次），并挂接 GPUI 根容器的 Window 语义、合成子节点与动作监听（仅无障碍激活时）。
6. **帧末**：计算 `next_deadline(now)`，只在截止时间晚于当前注入时刻时用注入时钟轮询（至多 8ms 一步，任务随渲染代次失效）预约定时唤醒；结束帧处理并决定是否仍有剩余消息或本帧新开的浮层需要下一帧；滚动 `on_scroll` 消息在此之后经 `MessageSender` 入队以触发唤醒泵。分隔条的 `on_resize`/`on_reset` 消息在帧末记下、下一帧开头入队并由该帧批处理消费。

`next_deadline(now)` 取所有活动状态层（含 Toast 按钮状态层）、滚动运行时（滚动条淡出、程序化动画结束、`on_scroll` 时间窗口）与浮层接线（浮层过渡、Tooltip 延迟、Toast 计时）截止时间的较早者；任何连续动画处于活动状态时，它返回 `now + 16ms` 或更早的未来截止时间，避免已过期截止时间压住动画帧；没有待办或全部静止时返回 `None`。重建不会重置过渡：同一「身份 + 属性」的轨道继续并按当前值重定向；减少动态效果下状态立即成立，不生成过渡帧，也不改变计时规则。

### 5.3 测试环境扩展

真实窗口的确定性测试直接驱动 `view/update` 运行时，而不是只画静态 Box 场景。`testing` 模块（仅 `test-support` 特性）在既有 `InputScript`/`CapturedImage`/`GeometryReport` 之上提供 `ViewSession<S, M>`、`ViewGeometry`、`ViewCapture`、`ViewNodeKind`、`ViewScrollbarGeometry` 与 `dispatch_action`；模块级还提供 `run_view_script`、`run_view_perf`、`measure_view_reflow` 等入口。它们复用同一运行时（同一挂载、消息、焦点、布局、绘制与语义路径），不设测试专用后门。

```rust
// gelv_ui::testing（仅 test-support）
pub struct ViewSession<S: Clone + Send + 'static, M: Clone + Send + 'static> { /* 私有 */ }
impl<S: Clone + Send + 'static, M: Clone + Send + 'static> ViewSession<S, M> {
    #[allow(clippy::too_many_arguments)]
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
pub enum ViewNodeKind { Box, Text, Divider, Image, Icon, Scroll }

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

pub struct ViewScrollbarGeometry {
    pub path: String,                         // <area>#scrollbar-v / #scrollbar-h
    pub area: String,                         // 所属滚动区域身份路径
    pub orientation: ScrollBarOrientation,
    pub track: Rect,
    pub thumb: Rect,
    pub clip_rect: Rect,
    pub visible: bool,
    pub opacity: f64,
}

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
    pub fn scrollbars(&self) -> &[ViewScrollbarGeometry];
    pub fn scrollbar(&self, path: &str) -> Option<&ViewScrollbarGeometry>;
    pub fn to_json(&self) -> serde_json::Value;
    pub fn to_json_string(&self) -> String;
}
```

`ViewSession::new` 要求 `S`/`M`: `Clone + Send + 'static` 且 `view`/`update` 闭包 `Send + 'static`：会话在独立的 UI 线程（`gelv-view-session`）上经通道下发命令，持有与 `ViewHost::run` 相同的 `RuntimeCore`/`ViewRoot`/消息唤醒泵；`state()` 返回会话内最近一次命令后的克隆快照。测试专用的 `Send` 约束不改变生产入口 `ViewHost` 的非 `Send` 契约。窗口固定 1280×800 逻辑视口；一个测试二进制只能创建一个会话（`application().run` 不重入），多次脚本/捕获复用同一窗口。显式注入主题、有效 `UiScale`、`ReducedMotion` 与 `Arc<ManualClock>`；`sender()` 可交给后台线程投递。

`run_script` 以真实窗口输入路径派发 `InputStep`：`Key`、`Click`、`Scroll`、`MoveTo`、`Hover`、`PointerDown`、`PointerUp`、`ImeSetComposition`/`ImeCommit`/`ImeCancel`；事件派发与 `run_input_script` 共用真实路径，每步等待运行时空闲并返回 `ViewStepReport { description, handled, frames_before, frames_after }`，脚本返回 `ViewScriptReport { steps, frames }`。IME 步骤在测试脚本中是显式空操作（`handled = false`），仍刷新一帧维持脚本节拍；真实窗口的平台 IME 组字由根视图的 `EntityInputHandler` 路径处理，中文输入法的平台人工检查见 accessibility.md。`advance_clock(by)` 推进注入的 `ManualClock` 并让运行时处理到期工作（消息、过渡、Toast/Tooltip 计时、滚动条淡出、`on_scroll` 时间窗口），经 `next_deadline` 调度，不真实等待；空闲时不产生帧。`dispatch_action(&ActionRequest)` 与真实窗口 AccessKit/UIA 动作共用同一入口（`RuntimeCore::dispatch_semantic_action` → 语义树校验 → 与指针/键盘相同的命令路径），返回 `Handled`/`Rejected` 并更新 `state()`；下一次 `capture().semantics` 反映新快照。`run_script` 的每一步、`advance_clock` 与 `capture` 都等待运行时空闲（消息批处理→重建→布局→绘制）再返回；`event_log()` 记录命令与脚本步骤（步骤描述与 `handled`/帧数、`advance_clock:<毫秒>ms`、`capture`、`dispatch_action:<动作>@<目标>`），作为失败产物报告的日志来源。

`capture()` 先等待已排队消息/帧稳定，再读回当前帧截图、元素几何与语义快照；`semantics` 是运行时上一帧构建的确定性语义树快照，包含静态文本、`Pressable`、焦点作用域组、分隔条、bounds、焦点/模态/inert、浮层内容、公告与语义动作；Box 根与 Text 根也有最小语义树（Window 根加静态文本节点）。捕获本身不修改应用状态，除非存在待处理消息。

`ViewGeometry` 与既有 Box 场景的 `GeometryReport` 完全独立（不改其字段或 16 张基线）。路径约定与运行时元素身份一致：根为 `/`；布局/Box 子项按声明顺序追加 `/index`；`Pressable`/`FocusScope` 的内容子树追加 `/c`；语义包装透明、不增加路径段；`Adaptive` 只报告选中方案（按该方案在 `Adaptive` 子项中的声明序号，未选方案不出现）；`SplitPane` 两窗格为 `/0`、`/1`，合成视觉分隔条为 `<path>#divider`（`ViewNodeKind::Divider`）；虚拟列表实现项为 `<列表路径>/@<id>` 并递归其子树（`id` 为稳定数字 id，回收后滚回时恢复原路径）；`ScrollArea` 节点为 `ViewNodeKind::Scroll`，内容子树位于 laid 子项 0；图像叶为 `Image`、图标字形为 `Icon`，文本叶与 Text 根为 `Text`。节点按先序排列，同一路径唯一。`nodes()` 报告基础树；浮层内容不进入 `nodes`。

`ViewGeometry::overlays()` 在宿主条目（声明键，如 `root/3`）与 Toast 条目（`toast-item:<id>`）之后追加已定位浮层内容的元素几何（元素树路径，如 `Popup` 内容 `/3/1/...`、`Modal` 内容 `/3/0/...`；包括内容根、活动 `Pressable` 目标、活动作用域、活动文本输入、内容图标/图像/文本、`ScrollArea` 视口与内容内 `SplitPane` 分隔条 `<路径>#divider`），只在宿主处于 Opening/Open/Closing 且已定位时出现，矩形为窗口 dp；内容内非上述类别的 Box/布局节点不进入这一列表。`ViewGeometry::scrollbars()` 报告基础树滚动区域的 overlay 滚动条（路径 `<area>#scrollbar-v` 或 `#scrollbar-h`，纵向在前、横向在后，仅可滚动轴有条目，轨道/thumb/可见区域/显隐/透明度为窗口 dp 与本帧策略结果）；浮层内容内的滚动条不在该列表，随内容几何与绘制层处理。几何单位为逻辑 dp，捕获图像为物理像素（`image_size`），两者按与绘制一致的 `UiScale`/系统 DPI 口径换算。`ViewGeometry::to_json`/`to_json_string` 输出稳定 JSON（`nodes`、`overlays`、`scrollbars` 等）。

失败产物：`ViewCapture::write_failure_artifacts(dir, expected, log)` 写 `actual.png`、`diff.png`、`geometry.json`、`semantics.json`（不可得时为 `null`）与 `report.txt`（差异统计、几何节点数、语义可用性与调用方日志），返回 `ImageDiff`；目录创建与写盘失败返回 `UiError`。

## 6. 渲染与子系统接线

### 6.1 从元素树到一帧

运行时把元素树经同一份 `RuntimeHook` lowering 成一份 Box 布局树；`Text` 叶由 `TextMeasure` 在真实主题与字体目录下测量（布局换行上界由 `TextWrapRecorder` 记录，绘制复用同一 `max_width` 与 f64 应用缩放口径），`ImageView` 叶与 `IconGlyph` 槽参与同一 Box 排布，`ScrollArea` 与 `VirtualList` 降为带 `ChildLayout` 的裁剪占位盒，`Adaptive` 只降低选中方案，`SplitPane` 由 `SplitNode` 分配窗格与分隔条，浮层在基础树只保留触发者或零尺寸占位并另行布局内容树。一帧由适配层在一次渲染中完成以下阶段：

1. **构建与校验**：`view(&S)` 得到 `Element<M>`；`Element::validate()` 与 `check_mountable` 通过后进入挂载，失败即放弃挂载、不替换旧树并报告 `UiError`。
2. **挂载**：遍历元素树，解析 `Adaptive` 选中方案与 `Tabs` 选中面板（只挂选中分支）；绑定父层交互句柄（检查 `TextInputState` 单一绑定）；对 `VirtualList` 只对被实现的索引调用 `key_at`/`item`；把浮层与 `ToastHost` 节点登记到浮层宿主并收集内容树；按身份对齐短暂状态与焦点目标；为 `Pressable` 求值内容闭包（传入 `InteractionState`）；建立焦点图与语义记录；记录诊断。
3. **布局**：按 Box 协议测量与排布所有已挂载子树。布局可能需要多轮「求值→lowering→布局→对账」收敛（`Adaptive` 重选、焦点滚入改变偏移、虚拟列表高度回填/待修正、文本输入行高变化、状态层对账），每帧至多 `MAX_MOUNT_PASSES`（4）轮；每轮求值阶段按公共状态快照或页面代次变化重新求值 `Pressable` 内容闭包、推进状态层权重并收集本帧文本叶与文本输入显示文本，文本叶按 lowering 顺序录制塑形留痕供测量与绘制共用。布局后同步 `Adaptive` 选中方案与 `SplitPane` 几何，对账焦点目标（失效目标清理与回退）并构建场景：命中矩形、滚动帧、滚动条、图像项、图标项、活动指示项、分离的文本输入放置与语义 bounds。
4. **绘制**：基础层按顺序输出容器背景/边框/圆角/裁剪/阴影，其上叠画状态层（按状态机权重与表面语义组选择 `color.state.*` 或强调/危险组的 hover/pressed/disabled 角色，前景由内容闭包选定），再上是活动指示叠加层（Spinner 弧/不定进度段），然后是图标矢量、文本、文本输入选区背景、窗口级焦点环、文本输入光标与组字下划线、滚动条 overlay、图像叶、错误占位 chrome；浮层宿主按有效顺序绘制遮罩、表面、内容场景（含内容媒体/输入/滚动条）与 Toast 表面/按钮状态层；系统光标样式在本帧绘制回调中整窗设置。全部颜色/尺寸/圆角/阴影/时长只经已预热主题快照与 token 解析，GPUI 类型不越过适配层。
5. **语义**：用最终布局 bounds 与浮层可见性构建或刷新语义树（仅脏时重建，一帧至多一次），导出 `Snapshot` 供测试与 AccessKit/UIA 桥；在 GPUI 根容器上挂接 Window 语义、根名称、合成子节点与动作监听；语义构建错误与其它挂载期诊断一样结束宿主并返回 `UiError`。
6. **帧末**：滚动 `on_scroll` 每帧至多一条经滚动运行时 `flush` 克隆消息，在本帧结束之后入队以触发唤醒；分隔条的 `on_resize`/`on_reset` 消息在帧末记下、下一帧开头入队；`next_deadline` 取状态层、滚动、浮层与 Toast 计时以及连续动画节拍的最近到期时刻参与下一帧调度。

### 6.2 焦点、键盘、指针与命中

命中测试与绘制共用最终布局几何与有效裁剪；阴影与焦点环不参与命中，圆角不缩命中，滚动条命中优先于其内容；浮层命中先按宿主 `effective_order` 自上而下取内容 laid 树，再由模态/背景守卫与基础树处理。`PointerModel` 管理 hover/pressed 与指针捕获：按钮在命中区内释放才激活，拖出取消；滚动条、分隔条与文本选区按下后捕获，离开轨道或窗口继续追踪，释放结束；指针离开窗口只清 hover、保留按下与捕获；窗口失焦清空 hover/pressed/capture 并按取消处理，同时暂停浮层与 Toast 计时、清空滚动条/文本选区/分隔条拖拽状态。disabled 目标不接收指针，命中返回禁用结果。系统光标样式取指针模型角色并在下一帧绘制期设置（映射见 §4.2）。

焦点由窗口级 `FocusModel` 持有：稳定 `FocusId` 由元素身份路径或句柄身份派生（`Pressable`、`FocusScope`、`SplitPane` 分隔条、`TextInput`、滚动区域 `scroll:<handle>`、Toast 动作/关闭按钮）；Tab/Shift+Tab 按挂载登记顺序（元素先序）移动停靠点，roving 组只保留一个停靠点，模态作用域限制可聚焦集合；焦点目标被禁用、移除或卸载时按回退链落到 roving 组入口、最近合法祖先、浮层打开者、顶层模态内首个合法项、窗口默认焦点或首个停靠点。`focus-visible` 只由来源决定：指针聚焦不显示焦点环，键盘、辅助技术与程序化聚焦显示；文本输入始终保留可见光标。`KeyDispatcher` 按 §4.2 的优先级把按键映射为命令（`Activate`、`FocusRequest`、`RovingSelect`、`RovingConfirm`、`DismissOverlay`、`Scroll`、文本输入编辑、`Expand` 等），已被消费的键不再冒泡；重复键不重复触发激活或破坏性命令。`Button`/`Link` 的 Enter 立即激活，`CheckBox`/`Switch`/`RadioButton` 的 Space 切换，`ComboBox` 的 Enter/Space 发出打开请求、关闭态 Up/Down 展开并前进一步，`SplitPane` 分隔条的方向键/Home/End 调整比例（步长 `space.5`），虚拟列表的方向/Home/End/PageUp/PageDown 与 typeahead 在焦点模型分派前拦截。

指针点击、键盘激活与辅助技术动作走同一命令路径：`PointerOutcome` 的激活、焦点请求与 `KeyCommand::Activate` 最终调用同一个 `PressableNode::activate`（disabled/loading 拒绝，`on_press`/`on_press_with` 各至多一次）；语义动作经 `ActionHandler` 派发到同一入口。分隔条拖拽由 `apply_drag` 写入共享 `SplitState`，只在实际值变化时每帧至多记一条 `on_resize`，同一分隔条 500ms 且 4dp 内再次按下触发 `apply_reset` 与 `on_reset`；`draggable(false)` 的分隔条对拖动与键盘调整是无操作，双击复位被跳过。文本输入的指针按下聚焦并定位光标/选区，拖选由指针捕获持续到释放。

焦点环由运行时在窗口级焦点层绘制：`focus-visible` 才显示，用 `color.focus.ring` 与外圈 `color.focus.ringoffset` 间隔，宽度取 `border.2`（2dp）、间隔取 `space.1`（2dp），形状取 `Pressable::focus_radius` 或内容 Box 圆角（缺省从布局结果读取）；焦点环不被滚动容器、圆角容器或相邻表面裁剪。`FocusScope::focus_ring` 启用容器焦点环时，焦点位于该作用域（含子作用域）内就在容器边缘绘环，域内成员不再各自重复画环。

焦点变化时，若焦点目标位于 `ScrollArea` 内容内，运行时按最内层在前的滚动链调用 `ScrollRuntime::reveal_rect` 做最小必要滚入（已完全可见不滚、不居中），只在焦点目标变化的那一帧触发一次；文本输入的光标/选区滚入由文本输入运行时按同一 `reveal_rect` 协议处理。浮层内容 laid 树内的目标按所属内容树取盒（宿主表面矩形 + 表面内边距换算为窗口坐标）并只匹配同一 laid 树的滚动链，内容内 `TextInput` 的光标/选区滚入同理。焦点进入 `TextInput`/`TextArea` 时对账 `on_focus`，离开时对账 `on_blur` 并按规则提交或取消组字；焦点进入 `Toast` 按钮时暂停该条计时，离开后恢复。

### 6.3 滚动与虚拟化

`ScrollArea<M>` 与 `VirtualList<K, M>` 在 lowering 阶段都降为开启 `clip` 的滚动占位盒：`ScrollArea` 的内容作子项；`VirtualList` 的子项只含本帧实现项，由 `VirtualListLayout` 按项前缀顶部快照 + 偏移定位并裁剪到占位盒内。滚动布局由占位盒的 `ChildLayout` 写回共享 `ScrollState` 的 viewport/content 尺寸与夹取后的偏移；滚动条 overlay 不占内容布局。`ScrollArea` 默认纵向轴、`ScrollBarVisibility::Auto`、宽高 `Fill(1)`、无 `on_scroll`，内容必填（缺失报「ScrollArea 缺少内容」）；`Hidden` 只隐藏视觉滚动条，滚轮/键盘/辅助技术滚动与程序化滚动仍然有效；`Always` 恒显示；`Auto` 在滚动或指针靠近时显示，空闲 `SCROLLBAR_IDLE_DELAY`（1000ms）后按 `ScrollbarFade`（`fast` + `exit`）淡出，减少动态效果下立即切换。滚动条轨道/thumb 几何由滚动子系统计算，overlay 厚度 8dp、内缩 2dp；按下 thumb 进入拖动并取得指针捕获，拖出轨道按位置夹取映射偏移，在窗口外也继续追踪，松开释放；按在轨道上按一页滚动；任何落在滚动条上的按下都由滚动条消费，不传给内容选择或文本选中。

滚动输入统一交给滚动运行时：滚轮/触控板增量、键盘滚动命令（方向键按行、PageUp/PageDown 按视口、Home/End 到纵向首尾）、滚动条轨道/thumb 拖动与程序化目标都落到同一组偏移更新；滚动链最内层先、轴独立、边界传外层不反弹；`scroll_locked` 只阻止用户发起的滚动，程序化滚动与焦点滚入不受锁定影响，`chain_enabled` 决定是否参与滚动链。内容或视口变化时偏移按新的最大值收敛；用户本来贴底（偏移距最大偏移不超过 `STICK_TO_BOTTOM_TOLERANCE` = 0.5dp 且内容本来可滚动）时，追加内容或高度变化继续保持贴底，用户已经向上阅读时不被拉到底。程序化 `scroll_to_animated` 使用 `ScrollTo` 过渡（`deliberate` + `standard`），短距离从 `fast` 起步、移动距离达到 `SCROLL_TO_FULL_DISTANCE`（480dp）时用完整时长，减少动态效果下立即完成；滚轮或新的程序化目标会打断并替代动画。每次偏移实际变化后 `on_scroll` 经每区域 `ScrollNotifier` 节流，**帧末** `take_scroll_messages` 把至多一条消息克隆进消息队列（可叠加时间窗口），最终 `offset()` 准确；纯布局夹取导致的偏移收敛不触发 `on_scroll`，焦点滚入是程序化滚动、会触发通知。

`VirtualList` 复用同一 `ScrollState` 与滚动占位盒：每帧只对 `realized()`（可见 ± overscan + 固定项：活动项、持有焦点或 IME 组字的项、浮层锚点项）调用 `key_at`/`item`，未实现项只保留逻辑元数据与估计高度；一帧内求值得到的实现项元素被缓存，lowering、几何、语义与定位复用同一份结果。布局后按实测 border box 回填项高度并对总高度/偏移/待修正请求做一轮收敛：`Estimated` 模式回填并按锚点保持阅读位置，待修正请求在目标项实测后最多修正一次，`Fixed` 模式忽略回填。稳定 key 身份段为 `/@<id>`（`id` 按逻辑索引与同一 key 复用），回收后重新实现身份不变；活动/选中/展开/滚动锚点按稳定 key 保留，默认单个 `FocusScope`（`Role::List`）承载 roving（`auto_scope(false)` 时由调用方自带作用域，如 Select 的 ListBox），方向键/Home/End/PageUp/PageDown 只移动活动项并最小必要滚入，跳过实现窗口内的禁用行（`None` 标签同样跳过），不发消息；Enter/Space 激活行自身 `Pressable` 的 `on_press`。`typeahead(标签来源)` 启用 1 秒缓冲的按可见标签前缀 typeahead，非字符键、指针按下与浮层开关清空缓冲；`reveal_initial_active(true)` 让初始活动项首帧最小滚入；`height(Hug)` 时占位盒测量按内容总高度夹到可用高度；`selected_key` 变化时按 key 解析做一次 O(n) `key_at` 扫描（不设置或不变时不发生）。

列表与实现项向语义层提供集合信息：列表自带滚动区域 `Role::ScrollView` 节点（名称默认「滚动区域」，可聚焦，竖直范围为 `value`=当前偏移、`min`=0、`max`=最大偏移），实现项作为其子节点（身份路径 `{path}/@{id}`）；容器 `Collection::container(total)` 落在最近的活动 `FocusScope` 节点（`List`/`ListBox`），每个实现项带 `Collection::item(total, index)`，总数始终是逻辑项数，未实现项照常计数。浮层内容内的虚拟列表与基础树同一管线工作，其键经 overlay 映射回元素身份路径。重复 key 只在两个重复项同时落入实现窗口时以 `UiError`「VirtualList key 重复：index i 与 index j」诊断，不做全量 `key_at` 扫描。

虚拟列表的边界：只支持纵向虚拟化，不支持横向；没有滚动条 builder（固定 `Auto`），没有列表级 `on_scroll` 或列表级激活事件（行自身 `Pressable` 的 `on_press` 是消息来源）；项需自身可聚焦（如带 `on_press` 的 `ListRow`）才能成为活动焦点落点，纯静态项不建焦点目标，列表 roving 仍可停在其活动键上并保持集合语义；`VirtualListState` 为 `Send`，惰性 key 闭包按线程登记（跨线程配置/解析/销毁不受支持）；行内 typeahead 默认不做，未设置标签来源时禁用行跳过只对本帧实现窗口内已实现的行生效；父层直接对共享 `ScrollState` 做程序化动画时占位盒位置在下一帧收敛，按 key/index 定位为一次性落点。滚动条淡出、程序化动画、状态层过渡与活动指示由动效运行时驱动，只有活动过渡、动画、滚动或计时器到期才请求帧。

### 6.4 浮层与 Toast

浮层节点由运行时提升到每窗口唯一的浮层宿主，不参与普通布局与普通祖先裁剪；锚点取触发者最终 border box（嵌套浮层取父浮层内容局部矩形，按父宿主窗口矩形 + 表面内边距 `space.4`（12dp）换算到窗口坐标）。浮层内容由同一 `RuntimeHook` 以 `overlay:<key>` 前缀 lower 成独立的 laid 场景，交互目标/焦点作用域/文本/图像/图标/输入/滚动条/分隔条/虚拟列表在内容本地坐标计算、按层序绘制与命中；命中优先取宿主 `effective_order` 自上而下的内容 laid 树，再是模态/背景守卫与基础树。

层级由层 token 值、打开顺序与父链决定（`LayerValues` 来自主题的 `layer.base`/`layer.popover`/`layer.modal`/`layer.toast`）：层值小在下、大在上，同层后开在上，子浮层排在父链之上且有效层级不低于父链最大层值；只有最上层相关链接收指针、键盘与辅助技术输入；模态（`Dialog`/`Modal`）带遮罩、背景 inert 与焦点陷阱，其下所有层对指针/键盘/辅助技术不可达。初始焦点进入内容里 lowering 顺序最靠前的启用可聚焦目标（内容含虚拟列表时优先取其当前活动项行根目标），关闭后焦点归还 `opener`；关闭请求产生 `DismissReason`，组件的唯一关闭回调发一次消息；`open=false` 进入 Closing（退场动画后由 `finish_close` 卸载），退场期间不可交互，中断退场再打开不叠加实例。关闭父浮层先以 `Programmatic` 关闭所有后代（每个后代各自一次关闭消息）；外部点击只关闭最上层相关浮层并归还焦点；打开那次按下的释放不算外部点击，遮罩刚出现时不把打开点击转成关闭。打开只由页面/组件在触发者激活时发 `on_open_change(true)`，原语只报告关闭请求；锚点被卸载或隐藏按策略调用 `anchor_lost`，锚点/视口/DPI 变化通过 `reposition` 重新定位而不改状态、焦点与顺序。定位数学由 `place_overlay` 完成：输入锚点矩形、浮层测量尺寸、可用视口与主题安全边距/间距、首选边与对齐，输出最终矩形、有效边/对齐、是否翻转或平移以及最大宽高（内容内部滚动，不挤压变形）；`OverlayPlacement` 默认边/对齐由闭集类型给出。

`ToastHost` 节点提升到 `layer.toast` 区域；`ToastHostState<M>` 的 `push`/`clear` 只入队，`ToastHostModel<M>` 在下一次 `tick` 按调用顺序消费操作并持有可见堆叠（`TOAST_MAX_VISIBLE` = 3）、等待队列（FIFO，`TOAST_WAITING_CAPACITY` = 16，满时丢弃最早等待项并按 `HostCleared` 结束、不显示不播报不触发动作）、模态暂缓区（`TOAST_MAX_DEFERRED` = 3）、计时/暂停、结束原因与事件；视觉堆叠顺序为最早到最新（自上而下），宽为 Hug 且受 `TOAST_MAX_WIDTH_DP`（420dp）与安全区约束，堆叠间距 4dp、距边 8dp、内边距 12dp、动作按钮 64×28dp、关闭按钮 24dp。无动作 Toast 显示 4 秒，带动作 8 秒（只有关闭按钮不延长），退场时长默认 90ms（可由主题 `ToastExit` 覆盖，减少动态效果下 `effective_exit` 为 0、立即不可交互并移除）；悬停、焦点进入或窗口失活暂停计时，全部解除后从剩余时长继续；结束立即进入 Closing、退场结束才移除；动作事件只发一次并按 `ActionTriggered` 结束，用户关闭为 `Dismissed`，自动超时为 `Timeout`，宿主清理或队列丢弃为 `HostCleared`。模态打开时可见的可交互 Toast 冻结剩余时长按原顺序进入暂缓区并让出名额（等待队列中只有无动作且无关闭按钮的信息型可补位，交互式等待项被跳过不阻塞后面的信息型），模态全关后暂缓项优先于等待队列恢复且不重播；`Announce` 只在某条首次可见时产生一次，live 等级由 tone 决定（info/success/warning 为 Polite，danger 为 Assertive），保留最近一批公告直到新公告到达。

Toast 的运行时接线：Toast 不在普通布局里，不抢普通焦点；每条可见且可交互 Toast 的动作按钮与关闭按钮（按该条实际存在的按钮）登记为窗口级焦点目标（焦点 id 为 `toast-action:<id>`、`toast-close:<id>`，顺序先动作后「关闭通知」，按可见顺序最早到最新追加在普通焦点顺序末尾）；按钮状态层按 `fast` 过渡（非二值，减少动态效果立即），指针在命中区内按下显示 pressed、命中区内释放才激活一次，按钮外释放或拖出取消（回到按钮不恢复），键盘 Enter/Space 走同一激活入口（Space 按下挂起、释放激活）；焦点进入该条或指针悬停在该条暂停计时，窗口失活暂停所有可见条目；焦点在 Toast 按钮上按 Esc 关闭该条（`Dismissed`）；动作与移除通知按 toast.md 产生消息。Toast 计时使用注入 `Clock` 并参与帧调度：连续动画期间按帧节奏只预约未来帧，纯计时器只在到期时请求帧。

浮层宿主、定位、模态、关闭动画与 Toast 区域的实现属于浮层子系统；运行时负责收集节点、内容布局、挂载/卸载、层级与输入路由，组件负责把属性与消息映射到浮层原语。浮层语义见 §6.5。内容内通用 Box/布局节点不进入 `ViewGeometry::nodes`（内容元素几何在 `overlays()`，含内容根、活动交互目标、作用域、文本输入、图标/图像/文本、`ScrollArea` 视口与 `SplitPane` 分隔条 `<路径>#divider`）；浮层内容图像解码完成前只按 Stage 项挂载、像素在异步解码后出现；浮层内容内的滚动条不在 `ViewGeometry::scrollbars()`；`Popup` 触发者的 `controls` 关系仅在内容根产生非静态文本语义节点时设置。

### 6.5 语义树与 UIA

语义模型是 `gelv_ui::semantics` 的平台无关闭集：29 个角色（Window、Dialog、Pane、Group、Button、CheckBox、RadioButton、RadioGroup、Switch、ComboBox、TextInput、MultilineTextInput、List、ListItem、ListBox、ListBoxOption、Menu、MenuItem、TabList、Tab、TabPanel、Tooltip、Progress、Slider、Separator、Image、Text、Heading、ScrollView）、10 个动作（Invoke、Toggle、Select、Expand、Collapse、SetValue、Increment、Decrement、Focus、Dismiss）与节点状态集合（`focused`、`disabled`、`selected`、`checked`、`pressed`、`expanded`、`required`、`invalid`、`modal`、`read_only`、`busy`、`multiselectable`、`live`）。角色允许的动作表是闭集：`Button` 允许 Invoke/Toggle/Focus，`CheckBox`/`Switch` 允许 Toggle/Focus，`RadioButton`/`Tab`/`ListBoxOption` 允许 Select/Focus，`ComboBox` 允许 Expand/Collapse/Focus，`TextInput`/`MultilineTextInput` 允许 SetValue/Focus，`ListItem` 允许 Select/Invoke/Focus，`Slider` 允许 SetValue/Increment/Decrement/Focus，`Dialog` 允许 Dismiss，`Menu`/`ListBox` 允许 Focus/Dismiss，`MenuItem` 允许 Invoke/Focus，`RadioGroup`/`List`/`TabList`/`ScrollView` 允许 Focus，其余容器、内容与示意角色不允许动作。`TreeBuilder` 校验名称、动作、关系、模态与焦点后得到不可变 `SemanticTree`：需要非空名称的角色（交互控件、内容、进度、工具提示、模态对话框、单选组与选项列表等）在名称为空时被拒绝；`focused` 只由树级焦点派生，节点输入带有 `focused = true` 会被拒绝；`modal` 只允许 `Dialog`；关系目标存在且类型相符是关系成立的条件；`error_message` 以目标 `invalid=true` 为前提。`Snapshot` 是确定性导出，模式为 `SNAPSHOT_SCHEMA = "gelv-ui.semantics.v1"`；`SemanticError`/`SemanticErrorKind` 报告可读的语义错误。

运行时从已挂载元素上的语义属性（角色、名称、描述、状态、动作、关系、bounds、集合、范围、live、inert）与最终布局几何构建语义帧。`runtime_semantics` 做两遍构建：第一遍只以结构、`hidden_origins` 与自适应隐藏输入取得元素身份路径到 `NodeId` 的映射，第二遍带焦点、交互状态、附加语义（value/help/collection/range/level）、bounds 与公告正式构建；两遍隐藏输入一致，节点集合与 id 分配一致，结构诊断两遍都会报告。语义记录在布局后回填最终 dp 几何（Pressable 取 lowered 内容根 border box，FocusScope 与语义容器取最终布局节点 border box，静态文本取 content box，图标/图像取叶盒，分隔条取含祖先裁剪的命中矩形，根 Window 取视口），每个矩形先按节点 `effective_clip` 再按视口裁剪，空或非正面积不写 bounds；`PixelBounds::from_dp` 使用与绘制一致的有效 `UiScale`。未选 `Adaptive` 方案整棵子树与语义不可见的浮层内容进入 `hidden_origins` 而不进入语义树（也不参与重复 id 等诊断）。

节点类别到语义的映射：静态 `Text` 按 `TextRole::Heading` 产生 `Heading`、其余产生 `Text`，名称为文本内容，空或纯空白文本不建节点；带语义附着的布局/Box 容器合成 `Group` 节点承载 id、作用域与关系，无标记时透明透传子元素。有 `role` 的 `Pressable` 产生对应语义节点（role/name/description/states/actions），其内容是展示子树、不继续产生子语义节点；未设 `role` 时沿内容继续遍历（有语义标记时先合成 `Group`）。有 `role` 的 `FocusScope` 产生组节点并把内容作为子节点，`trap(true)` 映射为 `Dialog` 的模态状态；无 `role` 时透明（有语义标记时合成 `Group`）。`TextInput` 单行产生 `TextInput`、多行产生 `MultilineTextInput`，带名称、描述关系、当前值（已提交文本，不含 preedit）、只读/无效/必填/禁用状态与 `SetValue`/`Focus` 动作，当前值由运行时经节点级附加语义提供。信息性 `ImageView` 与 `IconGlyph` 产生 `Role::Image` 节点（名称取 `alt` 或可访问名称，装饰性或无 alt/名称时隐藏）；图像加载失败时语义节点描述为「无法加载图片」。`ScrollArea` 与虚拟列表产生 `Role::ScrollView` 节点（名称默认「滚动区域」，动作 `Focus`，竖直范围 `range` 为 value=当前偏移、min=0、max=最大偏移，水平偏移未建模），滚动区域焦点目标映射到该节点。虚拟列表的容器 `Collection` 落在最近的活动 `FocusScope` 节点、实现项带 `Collection::item(total, index)`；`RadioGroup` 等集合容器同样经 `collection` 写入。`Progress`/`Spinner` 经 `FocusScope::range` 写入范围值（`Progress` 归一化 value/min/max，`Spinner` 使用不确定范围并带 `busy`）；`SplitPane` 的窗格按子项顺序遍历并产生 `Separator` 语义节点（名称为可访问名称，动作表为空，身份 `#divider`，快照焦点在分隔条上时映射为空）。字段的 label/description/error 以相对关系指向节点（见 §6.6）。

浮层语义由宿主可见性与有效顺序决定：`OverlayVisibility { key, parent, modal, semantic_visible, can_receive_input, state }` 描述每个浮层；未可见 `Modal` 隐藏整个 Dialog 节点、未可见 `Popup` 只隐藏内容子树而保留触发者。`Modal` 合成 `Role::Dialog` 节点（名称=可见标题、描述=可选描述、`states.modal = true`、动作 `Dismiss`、bounds=宿主表面矩形），并把宿主焦点作用域映射到该节点；关闭 Dialog 的 `Dismiss` 动作与键盘 Esc 走同一关闭路径。`Popup` 内容中的 `Menu`/`MenuItem`/`ListBox`/`ListBoxOption` 等由内容内 `FocusScope`/`Pressable` 的语义角色产生，bounds = 宿主表面矩形 + 表面内边距 + 内容 laid 盒；`Popup` 触发者注入 `expanded`（按打开状态且内容可见）与 `controls`（指向内容根的第一个非静态文本语义节点；内容隐藏或仅静态文本时省略）。`Tooltip` 不产生可聚焦的 Tooltip 语义节点，提示文本并入触发者子树首个语义节点的 description（已有描述以「；」合并）。Toast 公告作为 Window 根下的 `Role::Text` 节点（稳定 id `window/live-announcement-{id}`，`states.live` 由 tone 决定），保留最近一批公告直到新公告到达；可交互 Toast 的按钮合成 `Role::Button` 节点（`window/toast-action-{id}` / `window/toast-close-{id}`，动作 `Invoke`/`Focus`，bounds 取 Toast 条目内的动作/关闭命中矩形）。合成 Window 根节点的 id 固定为 `window`，默认名称「格律应用」，bounds 取视口；它不占用元素身份路径 `/`。

语义动作由 `RuntimeCommandSink` 实现 `SemanticCommandSink` 并派发到与指针/键盘完全相同的挂载节点命令：`Activate`（由 Invoke/Toggle/Select/Expand/Collapse 还原）调用 `activate_target_key`，最终落到 `PressableNode::activate` 与消息入队；`Focus` 走 `FocusModel::focus`（`AssistiveTech` 来源）并同步状态层与文本输入焦点对账；`Dismiss` 沿语义节点的元素身份路径向上匹配浮层声明键，调用浮层宿主的 `dismiss_scope`（与键盘 Esc 同一路径），独立 `FocusScope` trap 或没有浮层声明时返回 `Rejected`；`SetValueText` 找到活动文本输入并调用文本输入的设置值入口（`replace_text_with_history`），只读、禁用或找不到目标时拒绝且无副作用，相同文本不改变也不发 `on_change`，变化时发一次 `on_change`；Toast 动作/关闭按钮经 Toast 模型激活/关闭。运行时的命令路径没有滑块目标，`SetValueNumber`、`Increment` 与 `Decrement` 返回 `Rejected` 且无副作用。不可达、inert、禁用、未声明动作或非法值的请求在语义层被拒绝为 `Rejected`，不产生消息或状态变化；`Modal` 与 inert 子树内的节点不可动作。

平台桥：适配层把语义树映射到 GPUI 的 AccessKit/UI Automation（角色、名称、描述、值、状态、动作、bounds、关系、集合、范围与 live）。节点 id 用与 GPUI 自身哈希域分开的确定性 FNV-1a 映射；只输出可访问节点，子节点与关系过滤到可访问集合；角色映射覆盖全部 29 个角色（`Text` → AccessKit Label 并同时写 label 与 value，`Heading` → Heading，`Separator` → Splitter，`Progress` → ProgressIndicator，其余同名映射）；状态映射 disabled/selected/checked/pressed/expanded/required/invalid/modal/read_only/busy/multiselectable/live，`focused` 由 `TreeUpdate::focus` 表达；动作映射中 Invoke/Toggle/Select 合并为 AccessKit 的 Click 并按节点声明的动作与角色还原，Expand/Collapse 映射同名动作，SetValue 带文本或数值，Increment/Decrement 与 Focus 同名映射，`Dismiss` 在 AccessKit 侧没有独立动作（平台侧经 Esc 或关闭按钮 Invoke 走同一命令）；`Collection` 映射 size_of_set/position_in_set，`RangeValue` 映射 numeric value/min/max/step（不确定值不写数值），`level` 映射 level。GPUI 0.3.0 只在 `window.is_a11y_active()`（有 UIA 客户端或读屏连接）时构建并发送 AccessKit 树；根容器承担 Window 语义与根名称，合成语义节点经 `a11y_synthetic_children` 推入；动作监听每帧重新注册（GPUI 每帧清空监听表）。`TreeUpdate.focus` 只跟随 GPUI 自身焦点节点（根容器），合成语义节点不能成为 GPUI 的 `FocusedElement`，`aria_active_descendant` 也不能指向合成节点，因此 UIA 客户端的焦点报告与格律 `Snapshot.focus` 可能不一致（快照与语义状态正确，平台焦点跟随根窗口）。真实 UIA 读回由 `scripts/uia/uia_readback.ps1` 与 `#[ignore]` 的 `gelv/ui/tests/uia_gate.rs` 执行；Narrator 与中文输入法的平台人工检查列在 accessibility.md。

### 6.6 语义 id、作用域与关系

语义 id 是相对标识：非空且去空白非空，不含 `/`、空白或控制字符（`SemanticId::new` 校验并返回可读 `UiError`；字面量 `From<&str>`/`From<String>` 非法时带调用位置 panic）。小写、数字与连字符是命名约定而非硬校验。`semantic_id`、`semantic_scope` 与 `labelled_by`/`described_by`/`error_message`/`controls` 都存相对标识，只在最近语义作用域内有意义。`semantic_scope()` 在元素上声明作用域；运行时把作用域路径用 `NodeId::child` 前缀到相对 id 生成全局唯一 `NodeId`：合成的 Window 根 id 为 `window`，顶层相对 id `save` 的全局 id 是 `window/save`；带 `semantic_scope` 的节点成为作用域根，自身 id 为 `前缀/相对id`（没有显式 id 时自动生成），其后代相对 id 以它的全局 id 为前缀；作用域节点的关系在声明者的外层作用域解析，后代的相对 id 在最近作用域内解析。没有显式 `semantic_id` 的语义节点按角色自动生成段 `{role-kebab}-{n}`（同一作用域内该角色从 1 起编号，跳过已占用 id）；自动 id 与显式 id 共用命名空间，同一作用域内显式 id 重复是挂载期 `UiError`。虚拟列表项以 `/@<id>` 段进入路径；浮层内容运行时键 `overlay:<key>/…` 通过 overlay origin 映射为元素树路径（嵌套浮层按最长声明键与最长内容前缀匹配）；根窗口下的自动节点 id 以 `window/` 开头，例如 `window/live-announcement-{id}`、`window/toast-action-{id}`、`window/toast-close-{id}`、`window/{role}-{n}`，与作者显式 id 冲突时追加序号。

关系（`labelled_by`、`described_by`、`error_message`、`controls`）只在声明者的最近作用域内解析（不跨作用域向上查找）；目标存在且不自指是关系成立的条件，否则成为挂载期诊断（可读 `UiError`）。关系目标还有类型约束：`labelled_by`/`described_by`/`error_message` 只能指向 `Text`/`Heading` 静态文本节点，`controls` 只能指向非静态文本节点，否则被拒绝；`error_message` 还以目标节点 `invalid=true` 为前提（错误消息与 invalid 同时成立）。组件只在目标存在时设置关系：字段没有说明时不设 `described_by`，`show_label(false)` 时省略可见标签节点也不设 `labelled_by`，名称由显式 `TextInput::name` 保留。

语义附着可在任意 `Element<M>` 上调用：`semantic_id`、`semantic_scope()`、`labelled_by`、`described_by`、`error_message`、`controls`、`semantic_live(Live)`，返回包了一层私有语义包装节点的元素（透明占据同一身份路径，`children()` 返回内部元素、`validate()` 继承内部校验）。`Pressable` 与 `FocusScope` 把 `semantic_id`、关系方法与 `collection`/`range` 写入节点自身属性；`TextInput` 把 `semantic_id` 与关系写入节点自身属性；`semantic_scope` 与 `semantic_live` 只经元素包装层提供。多次附着从内到外合并：`semantic_id`、`labelled_by`、`error_message`、`live`、`name`、`collection`、`range` 后者覆盖，`described_by` 与 `controls` 按顺序累积去重，`scope` 取或。`semantic_live(Live)` 设置节点播报等级（字段错误消息与状态文本用 Polite；Toast 的 live 由 tone 决定）。页面不设置语义 id，组件与产品组件组合时使用相对 id，不要求页面传入。

### 6.7 子系统边界与接口需求

| 子系统 | 提供（公开名字） | 对元素树/运行时的接口 |
| --- | --- | --- |
| 元素树与交互原语 | `Element<M>`（`Clone` 共享不可变节点）、`validate`/`diagnostic`、`UiError::new`、语义附着、挂载协议与身份规则；`Pressable<M>`（`new`/`role`/`name`/`description`/`disabled`/`loading`/`selected`/`invalid`/`checked`/`focusable`/`focus_radius`/`on_press`/`on_press_with`/`focus_text_input`/`focus_next`/`required`/`read_only`/`value`/`expanded`/`collection`/`range` 与语义关系）、`FocusScope<M>`（`new`/`roving`/`trap`/`focus_ring`/`required`/`invalid`/`disabled`/`busy`/`role`/`name`/`description`/`collection`/`range` 与语义关系）、`InteractionState`、`RovingFocus`/`RovingAxis`/`RovingActivation` | 节点协议 `ElementNode<M>` 私有、各原语模块注册节点类别；节点枚举与挂载上下文只增不改；`Element::validate` 纯函数；节点类别由运行时 `RuntimeHook` lowering；`Pressable` 内容闭包按公共状态快照与页面代次求值 |
| 布局原语 | `HStack`/`VStack`/`Grid`/`Spacer`/`Adaptive`/`SplitPane`/`Frame<M>` 与共享闭集 `MainAxis`/`CrossAxis`/`SizeClass`/`GridTrack`/`SplitDirection`/`SplitRatio`/`SplitState`；`Frame<M>` 是供组件展开的低层带样式容器（`row`/`column`/`gap`/`justify`/`align`/`width`/`height`/`min_width`/`min_height`/`padding`/`padding_x`/`padding_y`/`background`/`border`/`radius`/`elevation`/`clip`/`child`/`children`，不产生语义节点） | 走 Box 的 `ChildLayout` 钩子与 `allocate_fill`；`Adaptive` 按内容可用内联宽度与主题断点选 `SizeClass`（小于 compact 为 Compact、达到 expanded 为 Expanded、否则 Medium），未选方案不参与挂载、句柄绑定、命中与语义；`Frame` 降为带样式 Box 加 Stack/FrameLayout 子项并保持语义透明；`SplitPane` 最小尺寸默认 `space.7`（32dp）、`draggable` 默认 true、分隔条名称默认「调整窗格大小」、分隔条视觉宽度 `border.1`、命中区至少 `space.3`（8dp），分隔条命中优先、指针捕获、键盘步长 `space.5`、`apply_drag`/`apply_key`/`apply_reset`/`anchor_layout` 与 `on_resize`/`on_reset` 消息、溢出诊断 `SplitPane 溢出：min_first + min_second > 可用宽度` |
| 排版与文本适配 | `Text` 原语（`Text::heading/title/body/bodystrong/label/caption/code(impl Into<String>)`、`TextTone`/`TextAlign`/`TextWrap`/`TextOverflow`，公开 `TextRole`；`Text` 不提供装饰性隐藏）；`TextMeasure`/`TextWrapRecorder` 为 `gelv_ui` 内测量与运行时接线（crate 内） | `Text → Element<M>`；`Text` 叶经 `TextMeasure` 测量并在 lowering 记录换行上界，绘制按同一上界与 f64 应用缩放重排；`max_lines(0)` 在元素层是静态诊断「Text 的 max_lines 必须 ≥ 1」，直接排版请求按 1 行夹取；文本不参与输入状态（输入由 `TextInput` 负责） |
| 图标 | `Icon`（14 个名字闭集）、`IconSize`、`icons::IconGlyph`（`new`/`size`/`tone`/`decorative`/`accessible_name`）、`icon_geometry`/`IconShape`/`IconPathCommand`/`IconInkBounds` 与 `ICON_CANVAS`/`ICON_CONTENT_MIN`/`ICON_CONTENT_MAX`/`ICON_STROKE_WIDTH`/`ICON_CENTER`；`gelv_components::IconName` = `Icon`、`Icon` 组件与 `IconButton` | 构建期由 14 个 SVG 源生成几何表，运行时按 tone 解析 `color.text.*` 后适配层 `adapter::icon` 矢量重画、受有效裁剪；信息性（`decorative(false)` + 名称）产生 `Role::Image` 语义记录，装饰性隐藏 |
| 图像资源 | `ImageSource`、`ImageFit`、`ImageState`、`ImageEvent`、`ImageRuntime`/`ImageRuntimeConfig`/`ImageDecodeGate`、`ImageView<M>`（`new`/`decorative`/`fit`/`radius`/`width`/`height`/`on_load`/`on_error`）、`fit_image`；`gelv_components::Image<M>` 转发 `ImageView<M>` | 布局叶先于像素；`ImageRuntime` 后台解码/缓存/失败记录/取消；`ImageStage` 按身份对账纹理与图像项；`on_load`/`on_error` 至多一次；信息性 `Role::Image` + alt 记录（装饰性隐藏）；错误占位 chrome 在适配层画 `error` 图标与（空间允许时）「无法加载图片」，失败语义描述同为「无法加载图片」；根与布局叶都经 `ViewHost` 绘制 |
| 焦点、键盘与指针 | `gelv_ui::focus`：`FocusModel`/`FocusTarget`/`FocusRole`/`KeyDispatcher`/`KeyCommand`/`PointerModel`/`PointerOutcome`/`PointerHit`/`PointerTargetId`/`PointerStyle`/`FocusSnapshot`/`TYPEAHEAD_WINDOW` 等平台无关纯模型；`RovingFocus` 等从根重导出 | 运行时核心持有焦点模型与指针模型、执行命令；挂载树提供可聚焦节点、组与命中矩形；重建后按身份对齐并回退；滚动目标 `scroll:<handle>`、分隔条目标、文本输入目标与 Toast 按钮目标登记到同一模型；焦点环输出到窗口级焦点层；指针角色映射系统光标 |
| 状态层 | `InteractionState`（公开只读快照）；`gelv_ui` crate 私有 `state` 模块的 `StateLayer`/`paint_state`/`StateWeights`/`StateSurface`（GPUI 无关）与标准过渡 | 运行时/焦点给出交互状态，`Pressable` 把它作为 `InteractionState` 交给内容闭包；状态层与动效由状态层子系统消费 token 与 `TransitionRuntime`；无底色控件由组件闭包直接选状态色、有底色控件由状态层叠画；表面语义组由内容根 `Box` 的背景 token 推断，减少动态效果立即成立 |
| 滚动与虚拟化 | `ScrollState`/`ScrollAxis`/`ScrollBarVisibility`/`ScrollAlign`/`ScrollBarOrientation`/`ScrollBarPart`/`ScrollBarPressOutcome`/`ScrollKey`/`ScrollCommand`/`ScrollCommandOutcome`/`ScrollRequestStatus`/`FixedItemKind`/`ScrollError`/`ScrollArea<M>`（`new`/`axis`/`scrollbar`/`width`/`height`/`on_scroll`/`child`）、`VirtualListState<K>`/`VirtualItemHeight`/`VirtualAnchor`/`RealizedItems`/`VirtualListSemantics`、`VirtualList<K, M>`（`new`/`item`/`state`/`item_height`/`selected_key`/`overscan`/`width`/`height`/`auto_scope`/`typeahead`/`reveal_initial_active`）；`SCROLLBAR_IDLE_DELAY`/`STICK_TO_BOTTOM_TOLERANCE`/`SCROLL_TO_FULL_DISTANCE`；crate 私有 `scroll_wiring`/`runtime_scroll` 运行协议 | 运行时持有 `Scroll` 节点/滚动占位盒并路由滚动/键盘/焦点滚入；虚拟列表在挂载阶段只对实现索引调用 `key_at`/`item`，回收释放，稳定 id 身份段 `/@<id>`；`on_scroll` 帧末入队；语义 `ScrollView`、`Collection` 由列表给出；`VirtualList` 默认 `item_height` 为 `Estimated(space.10)`、`overscan` 为 4、宽高 `Fill(1)` |
| 浮层、锚定与 Toast | `overlays` 模块：`DismissReason`/`OverlayPlacement`/`OverlaySide`/`OverlayAlign`/`OverlayInsets`、`PositionRequest`/`PositionResult`/`place_overlay`、`OverlayHost`/`OverlayOptions`/`OverlayFocusPolicy`/`OverlayLayer`/`LayerValues`/`OverlayKey`/`OverlayState`/`OpenTrigger`/`DismissIntent`/`OverlayInfo`、`TooltipState`/`TooltipPhase`/`TOOLTIP_SHOW_DELAY`、`ToastHostState`/`ToastHostModel`/`ToastHostConfig`/`ToastId`/`ToastEndReason`/`ToastTone`/`ToastSpec`/`ToastAction`/`ToastInfo`/`ToastStatus`/`ToastHostEvent`/`IntoToastSpec`、常量 `TOAST_MAX_VISIBLE`/`TOAST_WAITING_CAPACITY`/`TOAST_MAX_DEFERRED`/`TOAST_CLOSE_LABEL`、原语 `Popup<M>`/`Modal<M>`/`Tooltip<M>`/`ToastHost<M>`；`gelv_components::Popover`/`Menu`/`Dialog`/`Tooltip`/`Toast`/`ToastHost` | 运行时收集并提升浮层节点、以 `overlay:<key>` 前缀 lowering 内容、管理层级/嵌套父链与输入路由、在退场结束后卸载；组件把属性/消息映射为浮层原语；Toast 计时接入 `Clock` 与帧调度、按钮焦点目标与公告进语义树 |
| 文本输入 | `TextInputState`（`single_line`/`multiline`/`is_multiline`/`text`/`set_text`/`replace_text_with_history`，共享句柄）、`TextInput<M>`（`new`/`text_role`/`tone`/`placeholder`/`disabled`/`read_only`/`invalid`/`required`/`name`/`min_rows`/`max_rows`/`on_change`/`on_submit`/`on_focus`/`on_blur` 与语义关系）、`TextInputModel`/`Selection`/`EditCommand`/`Composition`/`EditOutcome`/`Motion`、`UNDO_MERGE_INTERVAL`/`DEFAULT_UNDO_LIMIT`；crate 私有 `text_input_runtime`/`text_input_wiring`/`adapter::text_input`；`gelv_components::TextField`/`TextArea`（`TextAreaHeight`） | 运行时把焦点与 IME/键盘/指针命令路由给焦点的 `TextInput`；句柄跨重建保留；双绑定为挂载期诊断；`SetValue`/`Focus` 语义动作派发到同一编辑内核；`TextArea` 超过 `max_rows` 在输入内部纵向滚动；字段框架由组件在其外组合 |
| 无障碍语义与 UIA | `semantics` 模块：`NodeId`/`SemanticId`/`Role`（含 `ScrollView`）/`Action`/`ToggleState`/`Live`/`States`/`Relation`/`PixelBounds`/`Collection`/`RangeValue`/`Node`/`TreeBuilder`/`SemanticTree`/`Snapshot`/`NodeSnapshot`/`ActionRequest`/`ActionValue`/`ActionOutcome`/`ActionHandler`/`SemanticError`/`SemanticErrorKind`/`SNAPSHOT_SCHEMA`；`gelv_ui` crate 私有 `semantics_runtime`/`runtime_semantics` 与适配层 `adapter/a11y.rs` | 运行时从挂载元素与最终 bounds 建语义树并实现 `ActionHandler`；动作走同一命令；快照供测试；AccessKit/UIA 桥在 `adapter` 内 |
| 动效运行时 | `TransitionRuntime`（`tick`/`is_idle`/`next_deadline`/`poll_completed`/`retarget`）、`ReducedMotion`、`StandardTransition`（`Hover`/`Pressed`/`Selected`/`Disabled`/`FocusRing`/`OverlayEnter`/`OverlayExit`/`TooltipEnter`/`TooltipHide`/`ToastEnter`/`ToastExit`/`ScrollbarFade`/`ScrollTo`/`ProgressLoop`/`LayoutResize`）、`DurationRole`/`EasingRole`/`EasingCurve`/`TransitionTokens`/`TransitionStatus`/`TransitionTiming`/`TransitionView`/`Track`/`Interpolate`/`CompletedTransition`/`Activity`（`Spinner`/`Indeterminate`；`Box::activity`/`Frame::activity`） | 运行时每个窗口持有一份过渡运行时，轨道按身份+属性命名；下一帧时间取 `next_deadline`（连续动画期间按 `ANIMATION_FRAME_INTERVAL` = 16ms 的调度量子只预约未来帧，纯等待计时器不触发中间帧，空闲/减少动态效果返回 `None`）；减少动态效果下立即成立且不请求过渡帧；状态层按标准过渡权重插值；浮层进退场/Toast/Tooltip/滚动条淡出/reveal 动效共用；Spinner/Progress 活动指示由运行时按 `ProgressLoop` 相位叠加绘制，确定进度随数据更新 |
| 运行时宿主与适配层 | `ViewHost<S, M>`（`new`/`with_app_scale`/`with_reduced_motion`/`with_clock`/`run`）、`MessageSender<M>`（`send`）；`Host` 静态 Box 场景入口；可注入时钟 `Clock`/`SystemClock`/`ManualClock`；crate 私有 `RuntimeCore`/`RuntimeHook`/`RuntimeCommandSink`/`FrameWake` 与适配层（`adapter/view.rs`、`adapter/paint.rs`、`adapter/overlays.rs`、`adapter/scroll.rs`、`adapter/image.rs`、`adapter/icon.rs`、`adapter/text_input.rs`、`adapter/a11y.rs`、`adapter/text.rs`、`adapter/app.rs`、`adapter/view_session.rs`、`adapter/test_support.rs`），以及 `runtime_scroll`/`runtime_semantics`/`overlays_wiring`/`scroll_wiring`/`text_input_runtime`/`text_input_wiring`/`virtual_list`/`semantics_runtime`/`state` 等私有模块 | 运行时核心与平台无关；适配层只做事件归一、绘制、主题/字体/窗口与唤醒；GPUI 类型不进入公共层；`ViewHost::run` 初始视图校验失败或运行失败返回 `UiError` |
| 测试环境 | `ViewSession<S, M>`/`ViewGeometry`/`ViewNodeGeometry`/`ViewOverlayGeometry`/`ViewScrollbarGeometry`/`ViewNodeKind`/`ViewCapture`/`ViewScriptReport`/`ViewStepReport`、`InputScript`/`InputStep`（`Key`/`Click`/`Scroll`/`MoveTo`/`Hover`/`PointerDown`/`PointerUp`/`IME` 步骤）/`StepOutcome`/`InputReport`、`CapturedImage`/`ImageDiff`/`GeometryReport`/`RenderSession`/`run_input_script`/`render_cases`/`render_text_cases`/`run_hold`、`ViewRunReport`/`run_view_script`/`ImagePaintItem`/`ImageRunStep`/`ImageRenderSession`/`IconProbeCase`/`IconProbeSession`/`render_icon_probes`/`ViewPerfReport`/`run_view_perf`/`measure_view_reflow` | 复用同一运行时与真实窗口输入路径；`ViewSession` 要求 `S`/`M: Clone + Send + 'static` 且 `view`/`update` 为 `Send`；`dispatch_action` 走同一语义动作入口；语义快照来自运行时语义构造层；既有 Box `GeometryReport` 与 16 基线不变；失败产物写图像/差异/几何/语义/报告 |
| 组件库、陈列室与样例 | `gelv_components` 根导出 26 个内核组件与共享类型（`Text`/`Icon`/`IconName`/`Image`/`Surface`/`Divider`/`Badge`/`Button`/`IconButton`/`TextField`/`TextArea`/`TextAreaHeight`/`Checkbox`/`Switch`/`RadioGroup`/`RadioOption`/`RadioGroupDirection`/`Select`/`SelectOption`/`Tabs`/`TabItem`/`ListRow`/`ScrollArea`/`VirtualList`/`SplitPane`/`Tooltip`/`Popover`/`Menu`/`MenuItem`/`MenuEntry`/`Dialog`/`DialogSize`/`Toast`/`ToastHost`/`Spinner`/`StatusTone`/`Progress`/`ControlSize`，以及 `DismissReason`/`OverlayPlacement`/`OverlaySide`/`OverlayAlign`/`ToastEndReason`/`ToastId`/`ToastHostState`/`ToastTone`/`ScrollState`/`VirtualListState`/`TextInputState` 等重导出，`box_model`/`tokens` 模块，`SizeRule`/`Element`/`UiError` 等 `gelv_ui` 名字）；`gelv_gallery`（组件陈列室）；`gelv_samples`（集成样例） | 组件只通过公开原语构造 `Element<M>` 并实现 `Into`，不新增节点种类、不碰 GPUI/裸样式；组件行为测试用 `ViewSession`；陈列室与样例运行在 `ViewHost` 上 |

### 6.8 诊断、错误与守卫

`Element::validate()` 静态诊断、挂载期诊断与运行失败都用可读的 `UiError`。初始视图失败不让窗口进入运行循环；后续重建失败结束宿主并返回错误；测试可直接断言错误文本的关键词（组件名/字段/目标）。`Element::validate` 对空或纯空白诊断消息兜底为「元素校验失败：诊断消息为空」；`Text::max_lines(0)` 的静态诊断是「Text 的 max_lines 必须 ≥ 1」；`check_mountable` 在开窗或替换旧树前拒绝未知或未接入节点类别，错误文本为「运行时尚未接入元素节点类别 `{kind}`：当前可挂载 Box、Text、Image 根、布局原语（HStack/VStack/Grid/Spacer/Adaptive/SplitPane）、交互原语（Pressable/FocusScope/语义包装）、ScrollArea、VirtualList、浮层节点（Popup/Modal/Tooltip/ToastHost）与文本输入（TextInput）；{实际 lowering 错误}」。

典型挂载期诊断及其可读文本：同一 `TextInputState` 被两个已挂载输入控件绑定（「TextInputState 同时被 文本输入控件 #a 与 文本输入控件 #b 绑定；一个缓冲区只能有一个可编辑控件」）；虚拟列表在实现窗口内出现重复 key（「VirtualList key 重复：index i 与 index j」）；图像无法确定布局盒子（「Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源」）；`SplitPane` 最小尺寸之和超过可用宽度（「SplitPane 溢出：min_first + min_second > 可用宽度」，浮层内容内同样适用）；语义节点 id 重复、关系目标缺失/自指/类型不符或 `error_message` 目标未 invalid；`states.modal` 出现在非 `Dialog` 角色（「语义状态与角色不兼容：节点 … 只有 dialog 角色可以是模态」）；语义树校验失败包装为「语义树构建失败：…」；内部读取失败为「语义构建内部错误：…」。布局与滚动的静态诊断包括「VStack 不支持基线对齐（只有 HStack 支持）」「Grid 缺少列轨道」「Adaptive 缺少 Compact 方案」等「Adaptive 缺少 … 方案」、「SplitPane 缺少第一窗格」「SplitPane 缺少第二窗格」「ScrollArea 缺少内容」「VirtualList 缺少 item 构建器」「VirtualList 缺少 VirtualListState」。组件静态诊断（如空标签、空 key、空选项等）由 `gelv_components` 的 `Into` 产生并由组件编译样例的错误表覆盖，清单见 [component-api.md](component-api.md) 与 [kernel-components.md](kernel-components.md)；浮层原语的静态诊断包括「Popup 缺少内容」「Modal 标题不能为空（可访问名称来源）」「Tooltip 提示文本不能为空」「Menu 缺少菜单项」「Select 缺少选项」等，`Toast` 通过 `Toast::validate()` 报告「Toast 消息不能为空」「Toast 动作标签不能为空（可访问名称来源）」。运行入口与应用缩放相关错误包括「应用缩放必须是有限正数，收到 {值}」「打开窗口失败: …」「加载排版字体目录失败: …」「排版字体目录尚未准备好」；注入时钟无效、会话线程退出、首帧超时等测试会话错误也以 `UiError` 返回。所有这类错误都属于作者/数据或运行环境错误，以 `UiError` 报告；业务错误（校验失败、网络失败等）是应用状态，经属性回到组件，不进入这条通道。运行时不吞掉诊断、不把作者错误渲染成空白界面。

守卫现状：`gelv/ui/tests/api_surface.rs` 冻结公开模块清单（20 个公开模块，含仅 `test-support` 的 `testing`）、根 `pub use` 快照、公开文件清单、样式面文件清单（`box_model.rs`、`interaction.rs`、`layout.rs`、`typography.rs`、`text_input.rs`）、底座禁用标识符（35 个，`Element` 按裁定豁免但 `gpui`/`gpui_platform`/`accesskit` 与 GPUI 类型仍在禁令内）与禁止作为公开签名参数或返回类型的裸 token 值类型，校验公共源码不出现后端类型与绘制入口、公开签名只接受 token 句柄/闭集/语义参数，并校验 `gelv/ui/README.md` 的根导出清单与 `lib.rs` 双向一致；各构造面（`Text`、`ScrollArea`、`ImageView`、`interaction`、`overlays`、`icons`、`text_input`）有专门的 builder 参数与私有节点守卫。`gelv/ui/tests/compile_fail.rs` 以 trybuild 覆盖元素节点与私有协议不可构造、非 `Clone` 消息被拒绝、GPUI 模块/类型不可导入、裸样式被拒绝、更新函数形状与旧排版名被拒绝、浮层节点保持私有等正反样例。`gelv/components/tests/api_surface.rs` 冻结 80 个根导出名与公共/样式面清单、禁用底座标识符，`compile_fail.rs` 覆盖各批组件公开调用形状与裸样式拒绝，`component_api_samples.rs` 覆盖五段样例与错误表，`component_tokens.rs` 校验 token 使用。`scripts/dev/check-docs.ps1` 核对设计文档中全部 106 个 token key 的完整字符串、`gelv_ui`/`gelv_components` 根导出名以反引号标识符出现、26 个内核组件名与 `kernel-components.md` 的 `### 组件名` 标题一致；本地链接核对覆盖设计文档、根 `README.md`、`docs/README.md`、`docs/roadmap.md`、`docs/todo.md`、教程与过程记录，设计入口、教程索引与过程记录索引分别覆盖全部设计文档、教程与过程记录，根 `README.md` 与 `docs/README.md` 链接主要入口与路线图、待办。运行时测试覆盖元素校验、消息批处理/上限/重建事务、真实窗口输入、交互/焦点/指针、布局与自适应、滚动与虚拟化、浮层与 Toast、图像、文本输入、语义快照与动作、测试会话与几何读回；`uia_gate` 以 `#[ignore]` 标注作为真实 UIA 门禁，Narrator 与中文输入法平台人工检查列在 accessibility.md。

## 7. 边界与不变量

页面只持有 `Element<M>`、应用状态与消息；页面不接触节点表示、运行时上下文、GPUI 类型、裸样式、裸颜色、裸尺寸或公共 trait object。元素树是私有节点上的不透明值，不能 `match`，不能用手工节点构造。消息是唯一从组件流向应用的数据；组件不同步等待业务结果，不读文件/网络，不改业务数据；异步工作由应用启动并经 `MessageSender<M>` 回投。没有全局可变状态、全局主题、全局时钟或全局消息总线；状态、主题、UiScale、过渡、队列、浮层与 Toast 都属于宿主实例；一个宿主对应一个窗口与一份固定主题，一个进程只启动一次 GPUI 应用，一个测试二进制只创建一个 `ViewSession`。

重建只换视图描述，不重置父层句柄、焦点（可保持时）、滚动锚点、IME/选区、分隔比例与 Toast 生命周期；未选分支与被回收项不绑定、不布局、不命中、不进语义；失效回调不送达。校验是挂载的事务边界；disabled/loading 不激活、不发消息；同一用户动作只产生协议规定的一条消息（Toast 动作触发带移除通知的两条协议例外）。空闲不请求帧；只有输入、消息、活动过渡/动画/计时器、尺寸/缩放变化（跨显示器 DPI 变化尚未接入，见 §5.1）、图像解码完成或异步唤醒才请求帧；过渡轨道与计时器都使用注入时钟；减少动态效果不改变语义、焦点、命中与计时，状态立即成立且不产生过渡帧。焦点、键盘、指针与语义（UIA）动作走同一份命令逻辑；语义树、几何、截图与事件日志可由确定性测试环境导出并回归。

机制边界：

- 节点与渲染：`ViewGeometry::nodes` 报告基础树元素身份几何（Box/Text/Divider/Image/Icon/Scroll 类别），浮层内容几何在 `overlays()`；浮层内容内通用 Box/布局节点不逐项进入这两类报告，内容滚动条不在 `scrollbars()`；滚动语义的 `range` 只建模竖直轴。
- 文本输入：文本输入提供语义状态、值与动作的映射；输入法的真实平台路径经根视图的 `EntityInputHandler` 与真实窗口覆盖，`InputStep` 的 IME 步骤在测试会话中是显式空操作。
- 虚拟化：`VirtualList` 只支持纵向、滚动条固定 `Auto`、没有列表级消息；重复 key 只在实现窗口内诊断；惰性 key 闭包按线程登记；行内 typeahead 需显式设置标签来源。
- 浮层与反馈：Toast 按钮没有 disabled/loading 入口；`Popup` 触发者 `controls` 仅在内容根产生非静态文本语义节点时出现；`FocusScope` 的模态陷阱只允许 `Dialog`；`SplitPane` 分隔条是 `Separator` 语义节点、没有 `Focus` 动作，快照焦点在分隔条上时为空。
- 语义动作：命令路径接入 `Activate`、`Focus`、`Dismiss` 与文本 `SetValue`；`SetValueNumber`、`Increment`、`Decrement` 没有运行时目标而返回 `Rejected`；AccessKit 侧没有独立的 Dismiss 动作，UIA 没有独立的 Increment/Decrement/Dismiss 动作。
- 平台：GPUI 0.3.0 只在无障碍客户端连接时构建并发送 AccessKit 树，合成语义节点不能成为 GPUI 的 `FocusedElement`；真实 UIA 读回为 `#[ignore]` 门禁测试，Narrator 与中文输入法的平台人工检查见 accessibility.md；系统光标样式没有 GPUI 读取接口，由映射单测与真实窗口渲染路径保证。
- 组件与样例：26 个内核组件、陈列室与集成样例都经 `gelv_ui` 公开原语与 `ViewHost`/`ViewSession` 运行；陈列室与样例直接依赖 `gelv_ui` 的 `Frame`、运行时、语义与测试导入面。
