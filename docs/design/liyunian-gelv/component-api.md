# 格律 · 组件 API 形式

相关文档：[ui-foundation.md](ui-foundation.md) · [foundation-scope.md](foundation-scope.md) · [component-runtime.md](component-runtime.md) · [kernel-components.md](kernel-components.md)

## 1. 目标：扇骨少，扇面宽

格律的组件 API 在“入口窄”与“出口宽”之间取一个固定形状：页面只掌握少量稳定概念——组件、变体、尺寸、状态、事件、槽位——并依靠组合、槽位与闭枚举覆盖大量界面；界面差异不靠不断增加的 style 参数表达。

把底座 API 全部摊开，入口会宽得没有边界，每个页面都得自己拼装渲染与样式；反过来，若抽象到只剩一个万能组件，表达空间又窄得难以覆盖真实页面，最后只能绕过组件库。格律选择的形状是少数稳定的扇骨，靠它们展开足够大的扇面：语义入口保持窄，组合出口保持宽。语义入口包括组件、变体、尺寸、状态、事件与槽位；组合出口包括容器原语、`.child(...)`/`.children(...)`、命名槽位、闭枚举变体，以及布局原语的几何 token 句柄。

## 2. 调用面与访问边界

| 调用面 | 由谁写 | 可以使用 | 接触不到 |
| --- | --- | --- | --- |
| 页面与业务视图 | 业务代码 | 布局原语、`Text`、内核组件、几何 token 句柄、消息、`gelv_ui` 的运行时与语义类型 | 原始样式、绘制接口、底座类型、私有节点 |
| 产品组件 | 页面之上的可复用组合 | 页面可用的全部公开名字，外加槽位与组合 | 直接读文件、绕过原语另造内核控件、底座类型 |
| 格律内核 | 维护格律的代码 | 原语、token 句柄、底座适配、状态机、焦点与浮层 | 业务语义与业务数据 |
| 底座适配层 | `gelv_ui` 的私有模块 `adapter`、`contract` | GPUI 0.3.0 的窗口、绘制、平台文本系统与输入桥 | 把底座类型、底层绘制入口或私有节点泄漏到公开签名 |

公共 API 不出现底座类型。页面在自己的代码里写不出 GPUI 的窗口、实体、元素、绘制或样式类型；这些名字即使出现在 `gelv_ui` 的源码里，也只存在于 `adapter` 与 `contract` 两个私有模块，或只在不对外导出的实现体内部。底座是 GPUI 0.3.0，它的版本、后端与适配边界见 [ui-foundation.md](ui-foundation.md) §5。

访问边界由 crate 结构固定下来。`gelv_ui` 的模块分两类：19 个无条件公开模块（`box_model`、`element`、`focus`、`geometry`、`icons`、`image`、`interaction`、`layout`、`metrics`、`motion`、`overlays`、`runtime`、`scroll`、`semantics`、`text_input`、`theme`、`time`、`tokens`、`typography`）与只在 `test-support` 特性下开启的 `testing`，其余模块私有；公开名字只经根 `pub use` 重导出，根导出清单为 79 个名字，由 `gelv_ui/tests/api_surface.rs` 的快照固定。`gelv_components` 的全部模块私有，26 个内核组件只经根 `pub use` 暴露，根导出清单为 80 个名字，同样由 `gelv_components/tests/api_surface.rs` 的冻结快照固定。两个 crate 的根导出集合就是页面可导入的公开面；`testing` 之外的测试设施、节点类型与状态机实现都不在公开面上。

页面依赖 `gelv_components` 与 `gelv_ui` 的组合。`gelv_components` 原样重导出页面常用的 `gelv_ui` 原语与值类型（`Element`、`AccessibleName`、`UiError`、`Text`、布局原语、`ScrollArea`、`VirtualList` 等），并把 `tokens` 与 `box_model` 两个模块直接暴露为 `gelv_components::tokens` 与 `gelv_components::box_model`；运行时宿主（`ViewHost`、`MessageSender`）、语义模型（`semantics`）、测试会话（`testing`）、主题（`Theme`）、`tokens` 常量与低层原语（`Frame`、`ImageView`、`IconGlyph`、`Pressable`、`FocusScope`、`Popup`、`Modal`、低层 `Tooltip`/`ToastHost`）直接依赖 `gelv_ui`。`gelv_components` 不重导出 `Frame`，也不重导出与组件同名的低层浮层原语；这种划分让组件名与低层原语名各自唯一，页面不通过组件 crate 拿到第二套节点构造入口。

## 3. 调用语法

### 3.1 三段式

构造器说明“它是什么”，链式方法说明“它怎样、发生了什么”，槽位与子元素说明“里面有什么”。三段合在一个拥有型构建器上，最后转换成 `Element<M>`：

~~~rust
Button::primary("保存")
    .size(ControlSize::Md)
    .disabled(!dirty)
    .loading(saving)
    .on_press(Msg::Save)
~~~

~~~rust
VStack::<Msg>::new()
    .gap(tokens::SPACE_3)
    .child(Text::title("收件箱"))
    .child(Text::body("还有 3 封未读邮件。"))
    .child(Button::secondary("整理").on_press(Msg::TidyInbox))
~~~

~~~rust
Dialog::<Msg>::new("删除这封邮件？")
    .open(deleting)
    .body(Text::body("删除后无法恢复。"))
    .actions([
        Button::secondary("取消").on_press(Msg::Close),
        Button::danger("删除").on_press(Msg::Delete),
    ])
~~~

组件自身不定义 `From<Component> for Element<M>`：`Element<M>` 属于 `gelv_ui`，组件属于 `gelv_components`，孤儿规则使组件只实现 `Into<Element<M>>`。页面函数在返回 `Element<Msg>` 的位置显式写 `.into()`；嵌套进 `.child(...)`、`.body(...)`、`.actions(...)` 等接收 `impl Into<Element<M>>` 的参数时转换自动完成。组件与布局原语都只产出 `Element<M>`，元素树再把它交给 `ViewHost<S, M>` 挂载与驱动。

### 3.2 构造与链式的分工

必填的语义身份放在构造器里：`Button` 的变体构造器接收标签（`primary`/`secondary`/`quiet`/`danger(impl Into<String>)`），`IconButton` 接收图标与名称（`new`/`primary`/`secondary`/`quiet`/`danger(icon: IconName, name: impl Into<AccessibleName>)`），`TextField`/`TextArea` 接收标签与 `TextInputState`，`RadioGroup`/`Select` 接收标签、当前值与选项，`Dialog` 接收标题，`Tabs` 接收当前选中 key 与 `TabItem` 列表，`Menu`/`Popover`/`Tooltip` 接收触发器，`Image` 接收 `ImageSource` 与 alt 或声明装饰性。构造器完成后对象已经可用：默认状态是完整可用的组合（尺寸默认 `ControlSize::Md`、`disabled`/`loading` 默认 false、按钮宽度默认 `Hug`、文本默认 `TextTone::Primary`/`TextAlign::Start`/`TextWrap::Word`/`TextOverflow::Clip`、图像默认 `ImageFit::Cover`、`tokens::RADIUS_3` 与 `Hug`、`DialogSize::Md`、`TextAreaHeight::rows(3)`、`VirtualList` 的默认 `VirtualItemHeight::Estimated(tokens::SPACE_10)`、`overscan` 4 与 `Fill(1)` 宽高），调用者按需追加状态，不需要逐项填空。

链式方法只暴露闭集与结构布尔：尺寸（`ControlSize`/`IconSize`）、语义变体、禁用、加载、选中、无效、必填、只读、展开、宽度规则（`SizeRule`，其中 `fill` 接收 `FillWeight`，`FillWeight` 位于 `gelv_components::box_model`）、图标槽（只接 `IconName`）、文本内容（`impl Into<String>`）与槽位。样式链不存在于公开面：`.blue()`、`.rounded()`、`.big()` 之类会把样式拆成第四段，变体枚举与控件语义角色已经覆盖这些选择。按钮没有 `padding`、`color`、`radius` 或 `height` 入口；颜色、字体、圆角、阴影与动效由组件语义变体从 token 角色中选择。只有布局原语与低层容器 `Frame` 接受几何 token 句柄，例如 `.gap(tokens::SPACE_3)`、`.padding(tokens::SPACE_4)`、`.width(SizeRule::fill(FillWeight::ONE))`。

语义变体使用闭枚举或语义构造器：`Button::primary`、`Button::danger`、`Badge::success`、`Toast::warning`、`ControlSize::{Sm, Md, Lg}`、`StatusTone::{Neutral, Accent, Success, Warning, Danger}`、`DialogSize::{Sm, Md, Lg}`、`RadioGroupDirection::{Vertical, Horizontal}`、`TextAreaHeight::{rows, auto_grow}`（`#[non_exhaustive]` 的 `FixedRows(u8)`/`AutoGrow { min_rows, max_rows }`）与 `MenuEntry::{Item, Separator}`（`#[non_exhaustive]`）。按变体炸出的 `PrimaryButton`、`DangerButton` 类型不存在；`RadioOption`/`SelectOption`/`TabItem`/`MenuItem` 这类条目类型各自承担自己的槽位与状态。

### 3.3 回调与消息

回调只携带消息或把载荷映射成消息。无载荷动作直接接收消息值 `M`：`on_press(M)`（`Button`/`IconButton`/`ListRow`/`Pressable`）、`on_change(M)`/`on_submit(M)`/`on_focus(M)`/`on_blur(M)`（`TextField`/`TextArea`）、`on_load(M)`/`on_error(M)`（`Image`）、`on_scroll(M)`（`ScrollArea`）、`on_resize(M)`/`on_reset(M)`（`SplitPane`）。带载荷的动作接收 `impl Fn(载荷) -> M + 'static` 的映射：`on_change(Fn(bool) -> M)`（`Checkbox`/`Switch`）、`on_change(Fn(V) -> M)`（`RadioGroup`/`Select`）、`on_change(Fn(K) -> M)`（`Tabs`）、`on_select(Fn(K) -> M)`（`Menu`）、`on_open_change(Fn(bool) -> M)`、`on_dismiss(Fn(DismissReason) -> M)`、`on_remove(Fn(ToastId, ToastEndReason) -> M)`（`ToastHost`）。`Pressable::on_press_with(impl Fn() -> M + 'static)` 用于按次计算消息；枚举元组变体构造器本身即可充当映射函数，例如 `.on_change(Msg::Changed)`。

回调名使用动作词：`on_press`、`on_change`、`on_submit`、`on_select`、`on_dismiss`、`on_open_change`、`on_scroll`、`on_resize`、`on_reset`、`on_load`、`on_error`、`on_focus`、`on_blur`、`on_remove`。`on_click` 不存在，原始指针事件不交给业务。回调的返回值类型是 `M`，不是执行结果；组件不等异步结果、不返回 `Result`、不做网络或文件访问，应用在 `update` 里把消息变成新状态或命令。一次启用状态下的激活发出恰好一个消息；`disabled` 或 `loading` 不发出消息；`Select` 的 `on_change` 只在选中值变化时发出，`Tabs` 的 `on_change` 只在激活另一个启用标签时发出。

浮层关闭请求遵循 [overlays.md](overlays.md) §6.2 的协议：组件设置了 `on_dismiss` 时，关闭请求只发 `on_dismiss(DismissReason)`；没有设置 `on_dismiss` 时，发 `on_open_change(false)`。打开请求只走 `on_open_change(true)`。父层持有打开状态（`.open(bool)`），组件只报告请求。

### 3.4 子元素、槽位与句柄

容器与单槽位接收 `impl Into<Element<M>>`，列表槽位接收 `impl IntoIterator<Item = impl Into<Element<M>>>`。`HStack`、`VStack`、`Grid`、`Frame`、`Surface`、`ScrollArea`、`FocusScope`、`Pressable` 的子元素用 `.child(...)`/`.children(...)`；`Dialog` 的命名槽位是 `body(impl Into<Element<M>>)` 与 `actions(impl IntoIterator<Item = impl Into<Element<M>>>)`；`ListRow` 是 `leading`/`trailing`；`TabItem` 是 `panel`；`Popover` 是 `content`；`Tooltip`/`Menu` 的构造器接收触发器；`Pressable::new(impl Fn(InteractionState) -> Element<M> + 'static)` 的内容是只读状态闭包；`Image` 不接收子元素。异构子元素用 `.child(...)` 逐个追加，`.children(...)` 接受同类型数组或产生 `impl Into<Element<M>>` 的迭代器。

`Element<M>` 是不透明的拥有型值，`M: Clone + 'static`；它实现 `Clone`，克隆共享同一份不可变节点（`Rc::clone`，不是深拷贝），供组件把槽位捕获进 `Fn` 内容闭包。页面不能 `match` 元素、不能手工构造内部节点、不能导入私有节点协议；元素由 `From<Box>`、`From<Text>`、`From<VirtualList<K, M>>`、`From<Frame<M>>`、`From<IconGlyph>`、`From<ImageView<M>>`、各组件与布局原语的 `Into` 与 `Element::diagnostic` 产生。`Element::validate()` 是纯函数，按前序深度优先返回第一条可读诊断；`Element::diagnostic(impl Into<String>)` 只携带一条诊断、不绘制内容。元素还携带语义附着方法 `semantic_id`、`semantic_scope()`（无参数）、`labelled_by`、`described_by`、`error_message`、`controls` 与 `semantic_live`，供上层把语义关系挂到元素上；组件节点自身也会建立这些关系。

需要句柄的交互状态由父层持有并传入可克隆、内部可变的句柄：文本缓冲是 `TextInputState`（`single_line()`/`multiline()`、`is_multiline()`、`text()`、`set_text(impl AsRef<str>)`、`replace_text_with_history(impl AsRef<str>)`），滚动是 `ScrollState`，虚拟列表是 `VirtualListState<K>`，可拖拽分隔是 `SplitState`，Toast 的队列与计时属于 `ToastHostState<M>` 宿主句柄。一个 `TextInputState` 只绑定一个可编辑控件；同一句柄被两个控件绑定时，运行时报 `TextInputState 同时被 文本输入控件 #a 与 文本输入控件 #b 绑定；一个缓冲区只能有一个可编辑控件`（按控件 owner id 定位）。

## 4. 状态、事件、反馈与执行

### 4.1 单向循环

~~~text
状态 -> 视图 -> 组件 -> 事件 -> 消息 -> 更新 -> 新状态
                                   └-> 命令/异步 -> 消息 -> 更新
~~~

数据向下，事件向上。视图是由显式输入决定的纯函数，业务数据不藏在组件里。组件只发出语义事件，应用把事件变成消息，在更新里改状态或返回要执行的命令。组件不等异步结果，也不直接读文件、发网络请求、改业务数据；异步完成、失败与重试全部回到状态，组件看到的是 `loading`、`error`、`disabled` 等属性，不拥有异步生命周期。

回调的返回值不是 `Result` 或任务句柄；反馈是下一次渲染的输入。发送中的按钮由父层同时设 `.disabled(!valid || sending)` 与 `.loading(sending)`；成功或失败改变状态后，下一次渲染自动反映。禁用或加载时组件自身拒绝激活并阻止事件，不把“别点”的责任交给每个页面；加载态保持尺寸与焦点，向语义层暴露忙态，显示静态忙态指示。

### 4.2 三类状态

属性状态由父层传入，是业务状态的投影：`checked`、`indeterminate`、`value`、`selected`、`selected_key`、`error`、`invalid`、`disabled`、`loading`、`required`、`read_only`、`open`、`expanded`（`Pressable` 的 `expanded(bool)` 与 `InteractionState::expanded()`）。组件把这些属性映射到语义状态与视觉状态，不保存它们。

短暂表现状态由组件内部原语与运行时管理：hover、pressed、focus-visible、指针捕获、拖拽、roving 活动项与浮层退场。`InteractionState` 是内容闭包看到的只读状态快照，访问器为 `hovered`、`pressed`、`focus_visible`、`disabled`、`loading`、`selected`、`invalid`、`checked() -> ToggleState` 与 `expanded`。组件的内容闭包据此选择语义 tone 或背景；状态本身由 `Pressable`/`FocusScope` 与私有状态层驱动，页面不手动写 hover 颜色，也不持有焦点句柄。

需要显式句柄的交互状态由父层或组件持有并传入，见 §3.4 与 [text-input.md](text-input.md)、[scrolling.md](scrolling.md)、[overlays.md](overlays.md)。焦点、hover、pressed、roving 活动项、拖拽过程与浮层关闭后的退场属于组件上下文或运行时内部，不暴露成可调句柄；浮层的开关是父层的 `bool` 属性，由 `on_open_change` 与 `on_dismiss` 报告请求。

## 5. UI 结构怎么表达

UI 结构靠组合，不靠继承：没有组件类层次，也没有万能 props 包。容器用 `.child(...)`/`.children(...)`；有固定语义位置的组件用命名槽位（`Dialog` 的 `body`/`actions`、`ListRow` 的 `leading`/`trailing`、`TabItem` 的 `panel`、`Popover` 的 `content`、`Tooltip`/`Menu` 的触发器）。没有真实用途的槽位不预留，也不为某个页面预写巨型组件。

条件与循环使用普通 Rust 的 `if`、`match`、`for` 与 `Iterator`；不存在模板语言，也不存在 JSX 式宏。宏若存在，也只能是同一套构建器调用的语法糖，不能形成第二套 API。可变长列表使用稳定 key：`VirtualList::new(count, key_at)` 的 key 来源与 `item` 构建器、`state(VirtualListState<K>)` 一起决定焦点保持、选择状态、滚动锚定与复用；`key_at` 要求 `K: Clone + Eq + 'static`，列表在回收与重建之间按 key 而不是下标保持身份。

同一组件族只保留一种组合方式，不混用“整套子组件”与“单组件插槽”两种范式。`Tabs` 的标签与面板由 `TabItem` 成对声明，只挂载选中标签的面板；`Select` 的选项由 `SelectOption` 列表声明，列表本身不是公开组件，而是 `Select` 的 `Popup` 内容里的内部组合。

## 6. 类型共享与公共名字

`gelv_components` 不定义第二套原语类型。以下 `gelv_ui` 名字在 `gelv_components` 根上以同一类型重导出：`Element`、`AccessibleName`、`UiError`、`Box`、`SizeRule`、`GridTrack`、`HStack`、`VStack`、`Grid`、`Spacer`、`Adaptive`、`MainAxis`、`CrossAxis`、`SizeClass`、`SplitPane`、`SplitDirection`、`SplitRatio`、`SplitState`、`Text`、`TextAlign`、`TextOverflow`、`TextRole`、`TextTone`、`TextWrap`、`ScrollArea`、`ScrollAxis`、`ScrollBarVisibility`、`ScrollAlign`、`ScrollState`、`VirtualList`、`VirtualListState`、`VirtualItemHeight`、`TextInputState`、`IconSize`、`DismissReason`、`OverlayPlacement`、`OverlaySide`、`OverlayAlign`、`ToastEndReason`、`ToastId`、`ToastHostState`、`ToastTone`，以及 `tokens` 与 `box_model` 两个模块。`VirtualList<K, M>` 定义在 `gelv_ui` 的私有模块 `virtual_list`，公开路径是 `gelv_ui::VirtualList`；`gelv_components::VirtualList` 只是同一类型的 `pub use`。

一些名字在两侧承担不同角色：

- `IconName` 是 `gelv_ui::Icon` 的别名。`gelv_components::Icon` 是非泛型展示组件，提供 14 个关联常量（`Icon::Check`、`Icon::Close` 等，值类型是 `IconName`）与 `new(IconName)`；`gelv_ui::icons::IconGlyph` 是低层绘制原语，不重导出到根，也不重导出到 `gelv_components`。
- `Image<M>` 一对一转发 `gelv_ui::image::ImageView<M>`，并重导出 `ImageSource` 与 `ImageFit`；`ImageView<M>` 本身留在 `gelv_ui::image` 模块路径上。
- `ToastHost<M>` 是 `gelv_components` 的包装组件，`new(ToastHostState<M>)` + `on_remove(impl Fn(ToastId, ToastEndReason) -> M + 'static)`；`gelv_ui` 根上的 `ToastHost` 是低层原语。`Tooltip` 同样有组件与低层原语两个名字，`gelv_components` 只重导出共享闭集与 `ToastHostState` 等类型，不重导出 `Popup`、`Modal`、低层 `Tooltip` 或低层 `ToastHost`。
- `Frame<M>` 是带表面样式的行/列容器原语（`row()`/`column()`、`gap`/`justify`/`align`/`width`/`height`/`min_width`/`min_height`/`padding`/`padding_x`/`padding_y`/`background`/`border`/`radius`/`elevation`/`clip`/`activity`/`child`/`children`），只属于 `gelv_ui` 并只从 `gelv_ui` 根导出；组件用它展开，页面在需要自定义表面容器时直接依赖 `gelv_ui`。
- `SizeRule::fill` 接收 `FillWeight`，`FillWeight::{ONE, TWO, THREE, new(u32), value()}` 定义在 `gelv_ui::box_model`；页面经 `gelv_components::box_model::FillWeight` 使用。`gelv_components` 根不直接导出 `FillWeight`。
- 低层交互与浮层原语 `InteractionState`、`Pressable`、`FocusScope`、`RovingFocus`、`RovingAxis`、`RovingActivation`、`Popup`、`Modal`、`Tooltip`（低层）、`ToastHost`（低层）属于 `gelv_ui`；构造组件的内核使用它们，产品组件在没有对应组件可用时才直接组合它们。

公开的闭集与语义类型构成共享词汇：`ControlSize::{Sm, Md, Lg}` 带 `ALL`、`token() -> Token<Length>` 与 `icon_size() -> IconSize`，对应 `size.control.sm/md/lg` 与 `size.icon.sm/md/lg`；`IconSize::{Sm, Md, Lg}`；`TextRole` 七项；`TextTone`、`TextAlign`、`TextWrap`、`TextOverflow`；`StatusTone`、`ToastTone`、`ToastEndReason`、`DialogSize`、`RadioGroupDirection`、`TextAreaHeight`、`MenuEntry`、`DismissReason`、`OverlayPlacement`、`OverlaySide`、`OverlayAlign`；`SplitDirection`、`SplitRatio::{percent(u8), HALF}`、`SplitState::{new, first_fraction, reset}`、`ScrollAxis`、`ScrollBarVisibility`、`ScrollAlign`、`VirtualItemHeight::{fixed, estimated}`。`gelv_ui` 的公开模块还包括 `geometry`（`Point`/`Size`/`Rect`）、`metrics`（`UiScale`）、`motion`（`TransitionRuntime`、`StandardTransition`、`ReducedMotion`、`Activity`）、`focus`（`FocusModel`、`KeyDispatcher`、`PointerModel` 等）、`semantics`（`Role`、`States`、`Action`、`Snapshot` 等）、`theme`（`Theme`）、`time`（`Clock`、`ManualClock`、`SystemClock`）、`runtime`（`ViewHost`、`MessageSender`）与 `testing`（`ViewSession`、`ViewCapture`、`ViewGeometry`、`InputScript` 等，仅 `test-support`）。

## 7. 作者错误与诊断

错误统一走 `UiError`（`UiError::new(impl Into<String>)`、`message() -> &str`、`Display`）；它是一个可读消息类型，不把底座错误类型带进公开签名，业务错误（字段校验失败、网络失败）属于应用状态，不进入 `UiError`。组件与布局原语把作者错误做成静态诊断，由 `Element::validate()` 报告；`validate()` 是纯函数，按前序深度优先返回第一条诊断（节点自身先于子元素，兄弟按声明顺序），消息为空时使用兜底文本「元素校验失败：诊断消息为空」。元素在 lowering 与挂载前先经 `validate()`，静态诊断失败的元素树不挂载。各组件在自己的作者错误中按检查顺序返回第一条：标签或标题是否为空，是否缺少选项或菜单项，选项或条目标签是否为空，值或 key 是否重复，结构槽位是否缺失，选中项是否归属标签集合。

`AccessibleName` 是非空可访问名称类型：空或仅空白在构造期被拒绝，`new(impl Into<String>) -> Result<Self, UiError>` 的错误消息为「可访问名称不能为空或仅空白」；字面量入口 `From<&str>`/`From<String>` 对同一错误直接 panic，用于作者在源码里写死空名称的场景。接受名称的组件参数写 `impl Into<AccessibleName>`，动态文本走 `AccessibleName::new`；`IconButton`、信息性 `Icon`、`Image` 的 alt、分隔条等以它为名称来源，带可见标签的控件以可见文本为名称来源，`TextField`/`TextArea` 的 label 即使 `show_label(false)` 仍写入输入的名称。`IconGlyph::decorative(false)` 而无名称的诊断是「IconGlyph 声明为信息性图标，必须提供可访问名称（accessible_name）」；`Image` 无 alt 又未声明装饰性时是「Image 必须提供非空 alt 或显式声明为装饰性」。

组件的作者诊断是公开可读文案，按组件归组如下：

| 来源 | 诊断文本 |
| --- | --- |
| `Button` | `Button 标签不能为空（可访问名称来源）；无文字按钮请用 IconButton` |
| `Badge` | `Badge 文本不能为空（含义由文本表达）` |
| `Checkbox` / `Switch` | `Checkbox 缺少标签（可访问名称来源）` / `Switch 缺少标签（可访问名称来源）` |
| `TextField` / `TextArea` | `TextField 缺少标签（可访问名称来源）` / `TextArea 缺少标签（可访问名称来源）`；`TextField 需要 TextInputState::single_line()，收到多行状态` / `TextArea 需要 TextInputState::multiline()，收到单行状态` |
| `ListRow` | `ListRow 标题不能为空（可访问名称来源）` |
| `Tooltip` | `Tooltip 提示文本不能为空` |
| `Popover` | `Popover 缺少内容` |
| `Dialog` | `Dialog 标题不能为空（可访问名称来源）` |
| `Menu` / `MenuItem` | `Menu 缺少菜单项`、`MenuItem 缺少标签（可访问名称来源）`、`Menu 菜单项 key 不能为空`（key 为 `&str`/`String` 时可判定）、`Menu 菜单项 key 重复：第 i 项与第 j 项` |
| `Select` | `Select 缺少标签（可访问名称来源）`、`Select 缺少选项`、`Select 选项标签不能为空（可访问名称来源）`、`Select 选项值重复：第 i 项与第 j 项`、`Select 选项标签重复：第 i 项与第 j 项（标签）` |
| `RadioGroup` / `RadioOption` | `RadioGroup 缺少标签（可访问名称来源）`、`RadioGroup 缺少选项`、`RadioGroup 选项标签不能为空（可访问名称来源）`、`RadioGroup 选项值重复：第 i 项与第 j 项` |
| `Tabs` / `TabItem` | `Tabs 至少需要一个标签`、`TabItem 标签不能为空（可访问名称来源）`、`Tabs 标签 key 重复`、`Tabs 选中 key 不在标签集合`、`Tabs 选中标签缺少面板` |
| `Toast` | `Toast 消息不能为空`、`Toast 动作标签不能为空（可访问名称来源）`；`Toast::validate()` 单独返回这两个诊断，因为 `Toast` 不是元素节点 |

重复值诊断使用条目序号（从 1 起）而不用值的 `Debug` 摘要，因为值类型只受 `Clone + PartialEq` 约束，没有可展示的文本形态。`Tabs` 的 key 同样只受 `Clone + Eq` 约束：`Tabs` 检查 key 集合的重复与选中归属；空 key 诊断尚未实现（`K` 的约束不足以静态判定空值），已登记在 [docs/todo.md](../../todo.md) 的已知缺口。

布局、滚动与虚拟列表的诊断同样经 `Element::validate()`：`VStack 不支持基线对齐（只有 HStack 支持）`、`Grid 缺少列轨道`、`Adaptive 缺少 Compact 方案`/`Adaptive 缺少 Medium 方案`/`Adaptive 缺少 Expanded 方案`、`SplitPane 缺少第一窗格`、`SplitPane 缺少第二窗格`、`SplitPane 溢出：min_first + min_second > 可用宽度`、`ScrollArea 缺少内容`、`VirtualList 缺少 item 构建器`、`VirtualList 缺少 VirtualListState`、`VirtualList key 重复：index i 与 index j`。`Text::max_lines(0)` 保留为 `Text` 上的非法值，`Element::validate()` 报「Text 的 max_lines 必须 ≥ 1」；直接排版路径把 0 按 1 行夹取。运行时还会报告只在挂载时才知道的错误，例如同一 `TextInputState` 的重复绑定与图像盒子无法确定。

## 8. 封口、守卫与边界

封死的是会导致第二条视觉或事件通路的入口：

- 裸颜色、裸字号、裸宽度、裸间距、裸圆角、裸阴影、裸动效时长、任意 z 层：公共签名只出现 `Token<...>` 句柄与闭集，`Color`、`Length`、`SignedLength`、`Number`、`Easing`、`FontStack`、`TextStyle`、`Elevation`、`ShadowLayer` 等值类型只作为 `Token<T>` 的泛型实参出现。`Progress::value(f64)` 是归一化进度值域（0.0..=1.0）的数据语义，在签名守卫中有显式白名单。
- 页面直接读 token 文件、解析 KV、调底座绘制接口：`gelv_token` 的源读取与 `gelv_ui` 的适配层都不在页面可导入的名字里。
- 页面把底座类型带进事件与回调：`Element<M>`、`MessageSender<M>`、`UiError` 以及语义类型都是平台无关的。
- 全局可变主题与全局可变状态：主题是显式传入的 `Theme`/`ThemeSnapshot`，组件状态由父层传入或由显式句柄持有。

打开的是组合空间：用现有组件与布局原语组合出页面；产品组件继续组合、封装并只走公开 API；闭枚举变体与内核原语的受控扩展；格律内部的原始绘制与适配能力只在内核层开放。若产品组件反复需要绕过公开 API，那说明格律缺少原语或语义角色，补进基座而不是在页面开洞；临时逃生口只存在于实验分支与陈列室，不进入发布页面。

守卫把这些边界固定为可检查的集合：

- `gelv_ui/tests/api_surface.rs` 冻结 20 个公开模块名与 28 条根 `pub use` 语句（79 个根导出名），登记 25 个公共源文件（`PUBLIC_FILES`）、5 个样式面文件（`STYLE_SURFACE_FILES`）、35 个底座禁用标识符（含 `Element` 豁免的专用测试）与 10 个裸值类型；并检查 `adapter`/`contract` 私有、节点协议私有、颜色/抬升/状态层私有、README 根导出清单与 `lib.rs` 一致。
- `gelv_components/tests/api_surface.rs` 冻结 80 个根导出名，登记 26 个公共源文件、22 个样式面文件、27 个底座禁用标识符与 19 个裸值类型，检查所有模块保持私有、公开签名不出现裸样式或裸数值、`gelv-components` 不依赖 gpui、README 列出全部根导出名。
- `gelv_ui/tests/compile_fail.rs` 用 trybuild 固定 30 个 compile-fail（底座类型与私有模块、裸颜色/尺寸/边距/圆角/填充/抬升/边框、私有节点、非 `Clone` 消息、旧 `TextWrap` 名等）与 11 个 pass 调用形状；`gelv/components/tests/compile_fail.rs` 固定 7 个 compile-fail（各批裸样式与 `IconButton` 缺名称）与 6 个 pass 调用形状。
- `gelv/components/tests/component_api_samples.rs` 含 19 个测试：各批构造形状、错误表断言与五段样例。`scripts/dev/check-docs.ps1` 另核对 106 个必需 token key 在设计文档中以完整 key 出现、79 个 `gelv_ui` 根导出名与 80 个 `gelv_components` 根导出名以反引号标识符出现、26 个内核组件在 [kernel-components.md](kernel-components.md) 有对应 `###` 小节，以及设计文档、入口、教程与过程记录中的全部本地相对链接、设计/教程/过程记录三个索引的覆盖和根 `README.md`/`docs/README.md` 的入口链接。

这些边界的直接后果是：`Frame` 只能经 `gelv_ui` 使用（从 `gelv_components` 根重导出尚未实现）；`Tabs` 没有空 key 诊断；`VirtualList<K, M>` 的构造形状由 CPU 样例覆盖，缺少单独的 trybuild pass 样例；这三项都已登记在 [docs/todo.md](../../todo.md) 的已知缺口。`Image` 的错误占位由适配层在固定盒子内绘制（空间允许时带「无法加载图片」短文案），`ImageSource` 只有 `Clone`、没有 `Hash`；这些边界写在对应子系统文档中。

## 9. 典型调用样例

五段典型调用被固定为编译与校验样例，位于 `gelv/components/tests/component_api_samples.rs`，每段是独立模块里的纯 CPU 构造加 `Element::validate()`，不启动窗口：

1. `sample_mail_list`：邮件列表行——`ListRow` 的图标、标题、摘要、时间、选中、禁用与 `on_press`，放进 `VirtualList`；`Adaptive` 按可用宽度切换单栏/双栏布局。
2. `sample_compose_form`：写邮件表单——`TextField`、`TextArea`、错误、字数、`Button` 的发送 loading、发送与取消；`TextInputState` 由页面状态持有。
3. `sample_delete_dialog`：删除确认框——`Dialog` 的 `body`、`actions`、危险 `Button`、焦点陷阱与关闭后焦点归还由运行时接管，`on_open_change`/`on_dismiss` 报告请求。
4. `sample_workbench`：三栏工作台——`SplitPane` 可拖拽、`Adaptive` 在窄窗口中重排、独立 `ScrollArea`。
5. `sample_settings`：设置页——`Switch`、`Checkbox`、`Select` 的一致受控状态与 `on_change` 映射。

这些样例检验的性质是 API 形状而不是界面效果：页面调用中不出现裸样式、底座类型或原始指针事件；常见场景在少数几行内表达；一次简单调用不需要十几个可选参数；新场景不要求改动基座；rust-analyzer 能补全构造器、变体、方法、槽位与事件。精确签名与核对细节记录在 [组件 API 契约记录](../../notes/2026-12-26/2026-12-26-component-api-contract.md) 与其 §12，以及 [API 核对记录](../../notes/2026-12-27/2026-12-27-api-audit.md)。

## 10. 公开面的准入

一个名字进入公开面，是因为它是通用语义、有真实调用场景，并且不能用现有组件、槽位或变体表达。它若只是把原始样式换个名字暴露，入口仍然回到裸样式，因而不被接纳；它若只服务一个页面的偶然需求，属于产品组件而不是内核。基座能力按“绕不开”提前立契约：原语、布局、状态、焦点、elevation 这些形状若晚立，依赖它们的组件都要返工；具体修饰词按真实需要增长，并在闭枚举与语义角色内部扩展。两者并不矛盾：契约层先立形状，组件层在闭集里长出需要的语义。

## 11. 命名

名字优先用平实、完整的词把意思说清楚，不依赖深奥、学术化或窄领域专有名词，也不让一个词压缩表达多个概念。常见编程缩写可用（`id`、`ui`、`css`、`url`），其余写全：`leading_icon` 不写 `lead_icon`，`dismiss_on_outside_press` 不写 `outside`，`focus_visible` 不写 `fv`。读一个结构体或函数的名字，不需要查词典就知道它做什么。

大小写形态服从可读性：大驼峰（PascalCase）与小驼峰（camelCase）对类型都可用，长名字用驼峰往往更清爽；Rust 惯用风格（类型大驼峰、函数 snake_case）是默认。为可读性偏离 lint 的大小写规则时，局部加 `#[allow(non_snake_case)]`/`#[allow(non_camel_case_types)]` 并写一句注释说明，同一模块内保持一致。这条命名规则适用于公开与内部标识符、任务与记录命名以及 token key。冻结的 v0 公开名字按兼容性规则处理：需要改名时先记录提案，在公开名字兼容性规则下统一决定，不在组件代码里静默加别名。
