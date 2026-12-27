# 格律参考：从一次点击往回看

按钮已经能在窗口里出现，点下去却没有反应；或者你刚在 `view` 里添了一个 `TextField`，窗口还没打开就收到一条中文 `UiError`。这时要找的不是又一遍入门步骤，而是几个具体答案：状态由谁改，焦点为什么回到了触发它的按钮，某个名字从哪个 crate 导出，一条报错在哪一层被拦下。格律把这些答案放在同一条路径上：页面只描述状态对应的元素树，运行时把树变成一帧，把输入变成消息送回页面。沿着这条路看一遍，后面的名字、token、命令与文件就有了位置。

## 从一次点击到一帧

一次点击会依次经过下面几站。每站只做自己的事，边界清楚了，查问题时就能先判断该看哪一层（机制全文见 [component-runtime.md](../design/liyunian-gelv/component-runtime.md)）。

1. **状态在页面手里，视图只读状态。** 页面交给宿主一对函数：纯函数 `view(&S) -> Element<M>` 和唯一修改状态的 `update(&mut S, M, &MessageSender<M>)`。`Element<M>` 是不可变的描述值，克隆共享同一份节点；它不持有业务状态，也不直接接触窗口或主题文件。正在输入的文字、滚动偏移、分栏比例、虚拟列表锚点和 Toast 队列由父层持有句柄（`TextInputState`、`ScrollState`、`SplitState`、`VirtualListState`、`ToastHostState`），把句柄克隆进视图即可跨重建保留；hover、pressed、焦点、输入法组字等短暂状态由运行时按身份记住。
2. **输入先变成消息，不直接改状态。** 指针、键盘、输入法、滚动、定时器到期、无障碍动作以及后台线程的 `MessageSender::send(M)` 最终都落到同一个先进先出队列。`Pressable::on_press` 的回调返回一条 `M`，不会在这一步调用 `update`；消息到达后，运行时才逐条调用 `update`。一次 `update` 里新投递的消息进入下一批，当前批处理完才调用一次 `view`、校验并重建；同一帧里的多批消息共享一次布局与绘制，每帧最多处理 256 条消息。这样消息顺序确定、update 不会递归重入，应用自激的消息也不会把渲染饿死。
3. **重建先校验，再按身份对齐。** `view` 得到新的树后先过 `Element::validate()`，失败就不挂载；`Adaptive` 与 `Tabs` 只挂载选中的分支，`VirtualList` 只对可见范围加减 overscan 和固定项调用键与构建闭包。旧树的回调随旧树丢弃，输入只发给当前挂载树上的目标；焦点、悬停和输入状态按句柄、稳定 key 与访问路径对齐。浮层（`Dialog`、`Menu`、`Popover` 等）在打开时记下当前焦点作为打开者，关闭时把焦点还给仍然可达的打开者，否则按焦点回退规则落到最近的合法祖先或窗口默认焦点——所以焦点不会停在已经卸载的节点上。
4. **布局先定几何，再谈绘制与命中。** `Box` 按约束、`SizeRule::{Fixed, Hug, Fill}`、min/max 与 margin 测量和排布，文本叶由 `TextMeasure` 按字体目录断行测量，`Fill` 在剩余空间里按权重分配并夹到 min/max 后继续分给还没满足的项。一帧里布局可能收敛多轮：`Adaptive` 重选方案、焦点滚入改变滚动偏移、虚拟列表回填实测高度、文本输入行高变化。最终几何同时供绘制、命中测试与语义树的 bounds 使用（见 [box-model.md](../design/liyunian-gelv/box-model.md)、[layout-responsive.md](../design/liyunian-gelv/layout-responsive.md)）。
5. **绘制只读已预热的主题。** 颜色、尺寸、圆角、阴影、时长都从 `Theme` 里的 `ThemeSnapshot` 按 token 句柄取值；状态层按过渡权重叠画，焦点环画在窗口级焦点层，不被滚动容器或圆角裁剪，浮层提升到窗口级宿主绘制。渲染期间不读文件、不做字符串查表。主题在交给宿主前已经被 `Theme::prepare` 整个校验过：引用解析、复合值转换、106 个角色是否齐全、语义规则与对比度都在这一步完成，所以缺一个角色会在这里失败，而不是在屏幕上出现半套主题（见 [tokens.md](../design/liyunian-gelv/tokens.md)、[theme-metrics.md](../design/liyunian-gelv/theme-metrics.md)）。

几条归属关系值得记住，调试时直接对号入座：

| 你看到的东西 | 归谁持有 | 重建之后 |
| --- | --- | --- |
| 业务状态 `S` | 页面与 `ViewHost` | 保留，只由 `update` 修改 |
| `Element<M>` | 每次 `view` 新产生的描述值 | 旧树丢弃，不原地改树 |
| 文本输入、滚动、分栏、虚拟列表、Toast 的句柄 | 父层状态 | 保留，重建只重新绑定 |
| 焦点、hover、pressed、focus-visible、输入法组字、过渡轨道 | 运行时 | 按身份保留，目标失效时回退 |
| 主题、UiScale、消息队列、焦点/键盘/指针模型、浮层与 Toast 宿主 | 一个窗口的宿主实例 | 随宿主结束释放，没有全局状态 |
| 主题 CSS、字体与图标资产 | 启动/开窗前后读取与校验 | 渲染期间不读 |

## crate 与依赖关系

格律的 workspace 根在仓库根目录，成员是 `gelv/*` 与 `gelv-devtools/*`。分层的原则是：越靠下越通用，页面能碰到的名字越少；UI 框架只出现在 `gelv-ui` 的私有适配层里，这样底座变化不会漏到页面，测试也不必为了拿一个类型而启动真实窗口（设计依据：[ui-foundation.md](../design/liyunian-gelv/ui-foundation.md)、[engineering-foundation.md](../design/liyunian-gelv/engineering-foundation.md)）。

| 包 / 路径 | 作用 | 直接依赖 |
| --- | --- | --- |
| `gelv-token`（`gelv/token`） | Token 运行时：类型化句柄、KV 源、适配器、引用与复合值、`TokenStore` 与已预热的 `ThemeSnapshot`；不依赖任何 UI 框架 | `serde`、`serde_json`、`toml` |
| `gelv-theme`（`gelv/theme`） | 主题语义层：106 个必需角色、base 与四个 profile 的装配、语义规则、对比度矩阵与 token 清单导出 | `gelv-token`、`serde_json` |
| `gelv-ui`（`gelv/ui`） | 原语层：私有 GPUI 适配层、`tokens`/`Theme`、`Box` 与布局、排版、图像、图标、焦点/键盘/指针、滚动与虚拟化、浮层、文本输入、语义树、`ViewHost`；另有 `test-support` 特性提供真实窗口测试环境 | `gelv-token`、`gelv-theme`、GPUI（只经私有适配层）、字体/图像/SVG 解码库等 |
| `gelv-components`（`gelv/components`） | 26 个内核组件与 80 个根导出名字；只通过 `gelv-ui` 的公开 API 构造 `Element<M>`，不依赖 GPUI | `gelv-ui`、`gelv-token` |
| `gelv-gallery`（`gelv/gallery`） | 组件陈列室与验收设施：可执行入口 `gelv-gallery`、四主题 × 四缩放矩阵与分节基线；不属于产品入口包 | `gelv-components`、`gelv-ui`、`gelv-theme`、`gelv-token` |
| `gelv-samples`（`gelv/samples`） | 五个集成样例模块（`mail`、`workspace`、`form`、`confirm`、`editor`）；只用公开 API，不含业务存储或网络 | `gelv-ui`、`gelv-components`（测试另用 `gelv-token`、`gelv-theme`） |
| `p99`（`gelv-devtools/p99`） | `gelv-devtools/` 是独立于 `gelv/` 界面层的开发工具成员组；其中的 `p99` 是独立可执行包，不被任何页面 crate 依赖 | 无 |
| `Liyunian`（仓库根） | workspace 根，同时是入口可执行包；界面从 `gelv-gallery`、`gelv-samples` 或你自己的 `ViewHost` 开始 | 无 |

依赖方向可以画成一条线：`gelv-token` → `gelv-theme` → `gelv-ui` → `gelv-components` → `gelv-gallery` / `gelv-samples`。`gelv-ui` 内部的 `adapter` 与 `contract` 是私有模块，GPUI 类型、原始样式值和绘制入口不出现在页面可导入的名字里；`gelv-components` 的 `Cargo.toml` 里没有 `gpui`，`api_surface` 守卫会检查这一点。资产分布在 `themes/`（`base.css` 与 `light.css`、`dark.css`、`light-high.css`、`dark-high.css`）、`assets/fonts/`（启动时递归扫描的打包字体）与 `assets/icons/`（图标登记与受限 SVG 源，图标几何在构建期生成，运行时矢量重画而不解析 SVG）。

## 公开表面：模块与根导出

公开名字由测试冻结：`gelv/ui/tests/api_surface.rs` 锁定 `gelv_ui` 的公开模块与根 `pub use`，`gelv/components/tests/api_surface.rs` 锁定组件 crate 的根导出；两者还拒绝公共源码里出现 GPUI/底座标识符、裸 token 值类型和裸样式参数。要增加一个页面可见的名字，需要同步改 `lib.rs`、快照测试、设计文档，`check-docs.ps1` 再把设计文档与真实导出名对一遍（规则见 [engineering-foundation.md](../design/liyunian-gelv/engineering-foundation.md) 的 API 守卫部分）。

### `gelv_ui` 的公开模块

模块路径和根导出都能用；没有出现在根重导出的类型要走模块路径。

| 模块 | 里面有什么 | 常见入口 |
| --- | --- | --- |
| `tokens` | 106 个标准语义角色的类型化 `Token<T>` 句柄 | `tokens::BG_CANVAS`、`tokens::SPACE_4`、`tokens::TYPE_BODY` |
| `theme` | 已预热主题的封口包装 `Theme` | `Theme::prepare`、`Theme::from_prepared`、`Theme::profile`、`Theme::snapshot` |
| `metrics` | 单一有效缩放 `UiScale`（系统 DPI × 应用缩放）与数值重算 | `UiScale::new`、`from_app_scale`、`recompute`、`effective` |
| `geometry` | 平台无关的 dp 几何值 | `Point`、`Size`、`Rect` |
| `time` | 可注入时钟 | `Clock`、`SystemClock`、`ManualClock` |
| `motion` | 动效运行时、标准过渡目录、活动指示声明 | `TransitionRuntime`、`StandardTransition`、`TransitionTokens`、`ReducedMotion`、`Activity` |
| `icons` | 14 个闭集图标名、三档尺寸、只读几何表、低层 `IconGlyph` 原语 | `Icon`、`IconSize`、`IconGlyph`、`icon_geometry` |
| `image` | 图像来源、后台解码与缓存、失败记录、拟合几何、低层 `ImageView` 原语 | `ImageSource`、`ImageState`、`ImageRuntime`、`fit_image`、`ImageView` |
| `box_model` | 公开绘制原语 `Box` 与测量/排布协议值对象 | `Box`、`SizeRule`、`FillWeight`、`Margin`、`Constraints`、`LeafMeasure`、`LaidOutBox` |
| `typography` | 字体目录、断行/测量/省略、七种排版角色与 `Text` 原语 | `Text`、`TextRole`、`TextTone`、`FontCatalog`、`TextMeasure` |
| `element` | 不透明页面元素树 `Element<M>` | `Element::validate`、`Element::diagnostic`、`From<Box>`、`From<Text>` |
| `layout` | 布局原语与共享闭集 | `HStack`、`VStack`、`Grid`、`Spacer`、`Adaptive`、`SplitPane`、`Frame` |
| `scroll` | 滚动与虚拟化的纯模型、公开句柄与 `ScrollArea` | `ScrollState`、`VirtualListState`、`ScrollArea`、`ScrollAxis`、`ScrollAlign` |
| `interaction` | 交互原语与任意元素上的语义附着 | `Pressable`、`FocusScope`、`InteractionState`；`.semantic_id`、`.labelled_by`、`.described_by`、`.semantic_live` 等 |
| `overlays` | 浮层定位、层级宿主、Tooltip/Toast 模型与公开原语 | `place_overlay`、`OverlayHost`、`DismissReason`、`Popup`、`Modal`、`Tooltip`、`ToastHost`、`ToastSpec` |
| `semantics` | 平台无关的无障碍语义树模型 | `Role`、`Action`、`States`、`TreeBuilder`、`SemanticTree`、`Snapshot`、`ActionRequest` |
| `text_input` | 纯逻辑编辑内核、共享句柄与输入原语 | `TextInputModel`、`TextInputState`、`TextInput`、`Selection`、`EditCommand` |
| `focus` | 窗口级焦点模型、键盘分发与指针状态机 | `FocusModel`、`KeyDispatcher`、`PointerModel`；模块内的 `focus::FocusScope` 是焦点作用域配置，根导出的 `FocusScope` 是交互原语 |
| `runtime` | 视图宿主与消息句柄 | `ViewHost`、`MessageSender` |
| `testing`（仅 `test-support` 特性） | 真实窗口确定性测试环境 | `render_cases`、`run_input_script`、`run_hold`、`ViewSession`、`ViewGeometry`、`repository_theme` |

根重导出的名字按用途分组如下（共 79 个）：

- **宿主、主题与时间：** `Host`、`ViewHost`、`MessageSender`、`Theme`、`UiScale`、`Clock`、`SystemClock`、`ManualClock`
- **元素、错误与名称：** `Element`、`UiError`、`AccessibleName`
- **盒与布局：** `Box`、`SizeRule`、`Frame`、`HStack`、`VStack`、`Grid`、`GridTrack`、`Spacer`、`Adaptive`、`SplitPane`、`SplitDirection`、`SplitRatio`、`SplitState`、`MainAxis`、`CrossAxis`、`SizeClass`
- **排版：** `Text`、`TextRole`、`TextTone`、`TextAlign`、`TextWrap`、`TextOverflow`
- **交互与语义：** `Pressable`、`FocusScope`、`InteractionState`、`RovingFocus`、`RovingAxis`、`RovingActivation`、`SemanticId`
- **图标：** `Icon`、`IconSize`
- **滚动与虚拟列表：** `ScrollArea`、`ScrollState`、`ScrollAxis`、`ScrollBarVisibility`、`ScrollAlign`、`VirtualItemHeight`、`VirtualListState`、`VirtualList`
- **文本输入：** `TextInput`、`TextInputState`
- **浮层与 Toast：** `Popup`、`Modal`、`Tooltip`、`ToastHost`、`ToastHostState`、`ToastSpec`、`ToastId`、`ToastTone`、`ToastEndReason`、`DismissReason`、`OverlayPlacement`、`OverlaySide`、`OverlayAlign`
- **动效：** `Activity`、`CompletedTransition`、`DurationRole`、`EasingCurve`、`EasingRole`、`Interpolate`、`ReducedMotion`、`StandardTransition`、`Track`、`TransitionRuntime`、`TransitionStatus`、`TransitionTiming`、`TransitionTokens`、`TransitionView`

`ImageSource`/`ImageFit` 在 `gelv_ui::image` 下（`gelv-components` 根重导出它们）；`IconGlyph`、`ImageView`、`OverlayHost`、`FocusModel`、`TextInputModel` 等也不在根导出的名单里，页面按模块路径引用。完整的签名与说明见 [`gelv/ui/src/lib.rs`](../../gelv/ui/src/lib.rs)、`gelv/ui/README.md` 的公开 API 清单和 `cargo doc -p gelv-ui --no-deps --open`。

### `gelv_components` 的公开表面

组件 crate 的所有源码模块保持私有，公开名字只从根导出，共 80 个：

- **组件与组件闭集：** `Badge`、`Button`、`Checkbox`、`ControlSize`、`Dialog`、`DialogSize`、`Divider`、`Icon`、`IconButton`、`IconName`、`IconSize`、`Image`、`ListRow`、`Menu`、`MenuEntry`、`MenuItem`、`Popover`、`Progress`、`RadioGroup`、`RadioGroupDirection`、`RadioOption`、`Select`、`SelectOption`、`Spinner`、`StatusTone`、`Surface`、`Switch`、`TabItem`、`Tabs`、`TextArea`、`TextAreaHeight`、`TextField`、`Toast`、`ToastHost`、`Tooltip`、`VirtualList`
- **从 `gelv_ui` 原样重导出的原语与类型：** `AccessibleName`、`Adaptive`、`Box`、`CrossAxis`、`DismissReason`、`Element`、`Grid`、`GridTrack`、`HStack`、`MainAxis`、`OverlayAlign`、`OverlayPlacement`、`OverlaySide`、`ScrollAlign`、`ScrollArea`、`ScrollAxis`、`ScrollBarVisibility`、`ScrollState`、`SizeClass`、`SizeRule`、`Spacer`、`SplitDirection`、`SplitPane`、`SplitRatio`、`SplitState`、`Text`、`TextAlign`、`TextInputState`、`TextOverflow`、`TextRole`、`TextTone`、`TextWrap`、`ToastEndReason`、`ToastHostState`、`ToastId`、`ToastTone`、`UiError`、`VStack`、`VirtualItemHeight`、`VirtualListState`
- **重导出的模块与图像类型：** `box_model`、`tokens`、`ImageFit`、`ImageSource`

`IconName` 就是 `gelv_ui::Icon` 的别名，`Text`、`ScrollArea`、`VirtualList` 等也与 `gelv_ui` 里是同一个类型，不是第二套。页面通常只需在 `Cargo.toml` 里依赖 `gelv-components`（和准备主题时的 `gelv-theme`、`gelv-token`），从 `gelv_components` 根拿组件与重导出的原语。组件 crate 自己的清单见 [`gelv/components/tests/api_surface.rs`](../../gelv/components/tests/api_surface.rs) 与 `gelv/components/README.md`。

## 26 个内核组件与关键构建入口

内核组件是格律公开的基本词汇，由 token 与原语组成；页面不指定裸颜色、裸字号或裸宽度，尺寸与颜色从 `ControlSize`、语义变体和 token 自动映射。构造函数表达“它是什么”，链式方法表达“怎样”和“发生什么”，槽位表达“里面有什么”（设计依据：[kernel-components.md](../design/liyunian-gelv/kernel-components.md)、[component-api.md](../design/liyunian-gelv/component-api.md)）。

### 展示

| 组件 | 构建入口（最常用） | 关键点 |
| --- | --- | --- |
| `Text` | `Text::heading/title/body/bodystrong/label/caption/code(text)`；`.tone`、`.align`、`.wrap`、`.max_lines`、`.overflow` | 静态文本，不可聚焦；`Text::max_lines(0)` 经 `Element::validate()` 报「Text 的 max_lines 必须 ≥ 1」 |
| `Icon` | `Icon::new(IconName)`；`.size(IconSize)`、`.tone(TextTone)`、`.accessible_name(name)` | 14 个图标名闭集；默认装饰性，设为信息性时必须给名称 |
| `Image` | `Image::new(source, alt)` 或 `Image::decorative(source)`；`.fit(ImageFit)`、`.radius(Token<Length>)`、`.width`/`.height(SizeRule)`、`.on_load`/`.on_error` | 默认 `Cover`、`radius.3`、宽高 `Hug`；无点击、不可聚焦 |
| `Surface` | `Surface::flat()/raised()/overlay()/modal()`；`.padding`、`.clip`、`.width`、`.height`、`.child` | 按抬升等级一起选配对表面与边框；无交互事件 |
| `Divider` | `Divider::horizontal()/vertical()`；`.inset`、`.decorative(bool)` | 默认暴露 `Separator` 语义，`decorative(true)` 时隐藏 |

### 操作

| 组件 | 构建入口（最常用） | 关键点 |
| --- | --- | --- |
| `Button` | `Button::primary/secondary/quiet/danger(label)`；`.size`、`.disabled`、`.loading`、`.leading_icon`、`.trailing_icon`、`.width(SizeRule)`、`.on_press(M)` | 标签不能为空；宽度默认 `Hug` |
| `IconButton` | `IconButton::new/primary/secondary/quiet/danger(icon, name)`；`.size`、`.disabled`、`.loading`、`.tooltip`、`.width`、`.on_press(M)` | 名称必填（`AccessibleName`）；`tooltip` 只记录提示文本，不替代名称 |

### 输入

| 组件 | 构建入口（最常用） | 关键点 |
| --- | --- | --- |
| `TextField` | `TextField::new(label, TextInputState)`；`.description`、`.error`、`.placeholder`、`.required`、`.read_only`、`.disabled`、`.size`、`.show_label`、`.leading_icon`、`.trailing_icon`、`.clearable`、`.on_change`/`.on_submit`/`.on_focus`/`.on_blur` | 句柄必须是 `TextInputState::single_line()`；`on_change` 无载荷，读句柄获取文本 |
| `TextArea` | `TextArea::new(label, TextInputState)`；`.height(TextAreaHeight::rows(n)/auto_grow(min, max))`，其余链式方法同输入字段 | 句柄必须是 `TextInputState::multiline()`；默认 `rows(3)` |
| `Checkbox` | `Checkbox::new(label)`；`.checked`、`.indeterminate`、`.disabled`、`.invalid`、`.size`、`.on_change(impl Fn(bool) -> M)` | 没有 `on_change` 时不注册激活 |
| `RadioGroup` | `RadioGroup::new(label, value: Option<V>, options)`；`RadioOption::new(value, label)` + `.disabled`；`.description`、`.error`、`.required`、`.disabled`、`.direction`、`.size`、`.on_change(impl Fn(V) -> M)` | 组受控，`value` 可为空；`V: Clone + PartialEq + 'static` |
| `Switch` | `Switch::new(label)`；`.checked`、`.disabled`、`.invalid`、`.size`、`.on_change(impl Fn(bool) -> M)` | 立即生效的布尔设置 |
| `Select` | `Select::new(label, value: Option<V>, options)`；`SelectOption::new(value, label)` + `.disabled`；`.placeholder`、`.description`、`.error`、`.required`、`.read_only`、`.disabled`、`.size`、`.show_label`、`.open(bool)`、`.on_change`、`.on_open_change` | 展开状态 `open` 由父层持有；提交异值发 `on_change(V)`，同一事件只发一条消息 |

### 组织与集合

| 组件 | 构建入口（最常用） | 关键点 |
| --- | --- | --- |
| `Tabs` | `Tabs::new(selected, tabs)`；`TabItem::new(key, label)` + `.icon`、`.disabled`、`.panel`；`.label`、`.size`、`.width`、`.height`、`.on_change(impl Fn(K) -> M)` | 选中 key 由父层持有；只挂载选中标签的面板 |
| `ListRow` | `ListRow::new(title)`；`.leading`、`.description`、`.meta`、`.trailing`、`.selected`、`.disabled`、`.fixed_height`、`.on_press(M)` | 有 `on_press` 才是可按压行（`ListItem`），否则是静态行 |
| `ScrollArea` | `ScrollArea::new(ScrollState)`；`.axis(ScrollAxis)`、`.scrollbar(ScrollBarVisibility)`、`.width`/`.height(SizeRule)`、`.on_scroll(M)`、`.child` | 默认纵向、`Auto` 滚动条、宽高 `Fill(1)`；缺内容静态诊断「ScrollArea 缺少内容」 |
| `VirtualList` | `VirtualList::new(count, key_at)`；`.item(impl Fn(usize) -> Element<M>)`、`.state(VirtualListState<K>)`、`.item_height(VirtualItemHeight)`、`.selected_key`、`.overscan`、`.width`/`.height`、`.auto_scope(bool)`、`.typeahead`、`.reveal_initial_active` | 只纵向；默认 `Estimated(space.10)`（96dp）、overscan 4、宽高 `Fill(1)`、`auto_scope(true)` |
| `SplitPane` | `SplitPane::new(SplitDirection, SplitState)`；`.first`、`.second`、`.min_first`、`.min_second`、`.draggable`、`.divider_name`、`.width`/`.height`、`.on_resize(M)`、`.on_reset(M)` | 分隔条命中优先且可捕获指针；最小尺寸之和超出可用宽度时报挂载期诊断 |

### 浮层与反馈

| 组件 | 构建入口（最常用） | 关键点 |
| --- | --- | --- |
| `Tooltip` | `Tooltip::new(trigger, text)` | 短文本不能为空；悬停延迟出现、键盘焦点立即出现；不抢焦点、不可交互 |
| `Menu` | `Menu::new(trigger)`；`MenuItem::new(key, label)` + `.icon`、`.shortcut`、`.disabled`；`MenuEntry::item(item)`/`MenuEntry::separator()`；`.open(bool)`、`.items`、`.placement`、`.on_select`、`.on_open_change`、`.on_dismiss` | 只放下拉动作，`open` 由父层持有；关闭协议二选一 |
| `Popover` | `Popover::new(trigger)`；`.open(bool)`、`.content`、`.placement`、`.dismiss_on_outside_press`、`.focus_content`、`.on_open_change`、`.on_dismiss` | 默认 `open(false)`、外部点击关闭、不移动焦点；缺 `content` 是静态诊断 |
| `Dialog` | `Dialog::new(title)`；`.open(bool)`、`.description`、`.body`、`.actions`、`.size(DialogSize)`、`.show_close_button`、`.dismiss_on_escape`、`.dismiss_on_outside_press`、`.on_open_change`、`.on_dismiss` | 默认 Md、不显示关闭按钮、Esc 与外部点击都关闭；模态焦点陷阱与归还由运行时完成 |
| `Toast` | `Toast::info/success/warning/danger(message)`；`.action(label, message)`、`.dismissible(bool)`；`Toast::validate()`；宿主用 `ToastHost::new(ToastHostState)` + `.on_remove(impl Fn(ToastId, ToastEndReason) -> M)` | 每条 Toast 是内容，`ToastHost` 负责队列、时长、暂停与播报；`ToastHostState` 放在父层或线程本地 |
| `Spinner` | `Spinner::new(name)`；`.size(ControlSize)`、`.tone(StatusTone)` | 名称为必填 `AccessibleName`；静态轨道加运行时旋转弧 |
| `Progress` | `Progress::new(name)`；`.value(f64)`（0.0..=1.0）、`.indeterminate(bool)`、`.label`、`.size`、`.tone` | 名称必填；值越界与 NaN 会夹取归一化 |
| `Badge` | `Badge::neutral/accent/success/warning/danger(text)`；`.dot(bool)` | 文本不能为空；无事件、不可聚焦 |

常用默认值值得先知道：`ControlSize` 默认 `Md`（高度映射 `size.control.*`，图标槽映射 `size.icon.*`）；`TextField`/`TextArea` 宽度默认 `Fill`，`Button`/`IconButton` 默认 `Hug`；`Image` 默认 `Cover`、`radius.3`、宽高 `Hug`；`VirtualList` 默认 `Estimated(space.10)`、overscan 4、宽高 `Fill(1)`、`auto_scope(true)`、`reveal_initial_active(false)`；`Dialog` 默认 Md、`show_close_button(false)`、Esc 与外部点击关闭；`Popover` 默认不打开、不聚焦内容、外部点击关闭；`Select` 默认 `open(false)`、`show_label(true)`。其余默认值与每个变体的精确行为在 `kernel-components.md` 与对应源码里，速查时不必背全。

组件会尽量只保留短暂表现状态，把业务值、选中项、加载与错误交给父层，并用一句清楚的错误说话：`on_change` 更新父层状态后，下一帧 `view` 再把新的值、`disabled`、`error` 传回组件。这样表单校验、保存失败与重试都属于应用状态，不会进入 `UiError` 通道（见 [component-api.md](../design/liyunian-gelv/component-api.md)）。

## 106 个语义 token：族与代表 key

页面写的是 token 句柄，不是颜色或长度值。`tokens::BG_SURFACE` 是一个 `Token<Color>`，传错类型在编译期就报错；值和来源全在 `themes/*.css`，同一个句柄在四个 profile 下解析成不同颜色。新增角色先在主题文档登记，再加到 `gelv-theme` 的角色清单，最后在 [`gelv/ui/src/tokens.rs`](../../gelv/ui/src/tokens.rs) 加句柄，`gelv/ui` 的单元测试会核对常量与 `RoleInventory::standard()` 一一对应。

| 族 | 数量 | 句柄类型 | 代表 key（对应常量） |
| --- | --- | --- | --- |
| 颜色 | 42 | `Token<Color>` | `color.bg.canvas`（`BG_CANVAS`）、`color.text.primary`（`TEXT_PRIMARY`）、`color.accent.default`（`ACCENT_DEFAULT`）、`color.focus.ring`（`FOCUS_RING`） |
| 间距 | 11 | `Token<Length>` | `space.0`–`space.10`，如 `space.3`（`SPACE_3`）、`space.4`（`SPACE_4`） |
| 控件 / 图标 / 命中区尺寸 | 7 | `Token<Length>` | `size.control.sm/md/lg`（`CONTROL_SM` 等）、`size.icon.sm/md/lg`（`ICON_SM` 等）、`size.hit.min`（`HIT_MIN`） |
| 圆角 | 7 | `Token<Length>` | `radius.1`–`radius.6`（`RADIUS_1` 等）、`radius.full`（`RADIUS_FULL`） |
| 线宽 | 3 | `Token<Length>` | `border.1`、`border.2`、`border.3`（`BORDER_1` 等） |
| 透明度 | 7 | `Token<Number>` | `opacity.0`–`opacity.6`（`OPACITY_0` 等） |
| 动效时长 | 5 | `Token<Duration>` | `motion.duration.instant/fast/normal/slow/deliberate`（`DURATION_FAST` 等） |
| 动效缓动 | 4 | `Token<Easing>` | `motion.easing.standard/enter/exit/linear`（`EASING_STANDARD` 等） |
| 浮层层级 | 4 | `Token<Number>` | `layer.base/popover/modal/toast`（`LAYER_BASE` 等） |
| 响应式断点 | 2 | `Token<Length>` | `layout.breakpoint.compact`、`layout.breakpoint.expanded`（`BREAKPOINT_COMPACT`、`BREAKPOINT_EXPANDED`） |
| 字体角色 | 3 | `Token<FontStack>` | `font.ui`、`font.mono`、`font.emoji`（`FONT_UI` 等） |
| 排版角色 | 7 | `Token<TextStyle>` | `type.heading/title/body/bodystrong/label/caption/code`（`TYPE_HEADING` 等） |
| 抬升角色 | 4 | `Token<Elevation>` | `elevation.flat/raised/overlay/modal`（`ELEVATION_FLAT` 等） |

计数合计 106：颜色 42、space 11、size 7、radius 7、border 3、opacity 7、duration 5、easing 4、layer 4、breakpoint 2、font 3、type 7、elevation 4。完整的 42 个颜色角色、七个排版角色和四个抬升配方在 [`gelv/theme/README.md`](../../gelv/theme/README.md) 的「必需语义角色清单」；token 对象模型、CSS 方言、引用与复合值在 [tokens.md](../design/liyunian-gelv/tokens.md) 与 [theme-metrics.md](../design/liyunian-gelv/theme-metrics.md)。

准备好主题后，读值只经过已预热的快照：

```rust
use std::sync::Arc;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::{Theme, tokens};

let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
let bundle = ThemeBundle::from_theme_dir("themes", &adapter);
let theme = Theme::prepare(&bundle, ThemeProfile::Light)?;
let gap = theme.snapshot().get(tokens::SPACE_4).dp(); // 12dp 对应的解析值
let background = theme.snapshot().get(tokens::BG_SURFACE);
```

`ThemeProfile` 有 `Light`、`Dark`、`LightHigh`、`DarkHigh`；配色角色必须在各自的 profile 源里声明，其余角色可以在 base 与共享源之间共享。`border.hairline` 是渲染层按 1 物理像素解释的保留语义，直接写进 KV 会作为禁止键报错。主题准备失败返回 `ThemeError` 的某一类（`MissingProfile`、`Source`、`Roles`、`References`、`Token`、`Semantics`、`Contrast`），对比度规则与高对比档的门槛见主题 README。

## 错误与诊断：作者错误和业务错误分开走

格律只有一个给宿主、组件与测试看的统一错误类型 `UiError`：它用一条可读消息记录失败原因，`UiError::new(impl Into<String>)`、`message()`、`Display` 与 `Error` 是完整接口。它覆盖作者/数据错误——空标签、缺少必填槽位、重复 key、绑定冲突、无法确定布局盒子等；**业务错误**（字段校验失败、保存失败、网络失败）不是 `UiError`，而是应用状态，经组件的 `error` 属性回到界面。把两者混在一起，界面就无法区分“你的页面写错了”和“用户这次输入不对”。

### 静态诊断：开窗之前就能发现

组件和原语在转成 `Element<M>` 时，把不满足契约的输入变成只携带一条诊断的 `Element::diagnostic(可读消息)`。`Element::validate()` 是纯函数，按前序（先节点自身，再按声明顺序的子节点）深度优先返回第一条诊断；没有诊断返回 `Ok(())`；空白诊断消息也会失败，并兜底为「元素校验失败：诊断消息为空」。`ViewHost::run` 在打开窗口前先校验初始视图，`Host` 的静态场景也在开窗前完成同样的检查——所以写错的页面不会以空白窗口出现。

| 场景 | 诊断/错误消息（原文） |
| --- | --- |
| `Button::secondary("")` | `Button 标签不能为空（可访问名称来源）；无文字按钮请用 IconButton` |
| `Badge::neutral("  ")` | `Badge 文本不能为空（含义由文本表达）` |
| `IconGlyph::new(Icon::Info).decorative(false)` 未给名称 | `IconGlyph 声明为信息性图标，必须提供可访问名称（accessible_name）` |
| `TextField::new(" ", state)` / 句柄形状不对 | `TextField 缺少标签（可访问名称来源）` / `TextField 需要 TextInputState::single_line()，收到多行状态` |
| `TextArea` 缺标签 / 传入单行句柄 | `TextArea 缺少标签（可访问名称来源）` / `TextArea 需要 TextInputState::multiline()，收到单行状态` |
| `Tabs` 标签集合为空、key 重复、选中 key 不在集合、选中标签缺面板 | `Tabs 至少需要一个标签`、`Tabs 标签 key 重复`、`Tabs 选中 key 不在标签集合`、`Tabs 选中标签缺少面板` |
| `VirtualList` 缺构建器或状态 | 先报 `VirtualList 缺少 item 构建器`，再报 `VirtualList 缺少 VirtualListState` |
| `ScrollArea` 没给子内容 | `ScrollArea 缺少内容` |
| `Grid` 没有列 / `Adaptive` 缺方案 / `SplitPane` 缺窗格 | `Grid 缺少列轨道`、`Adaptive 缺少 Compact 方案` 等、`SplitPane 缺少第一窗格` / `SplitPane 缺少第二窗格` |
| `Text::max_lines(0)` | 经 `Element::validate()` 报 `Text 的 max_lines 必须 ≥ 1`（直接排版按 1 行夹取） |

名称类的构造还有一条分界：`AccessibleName::new(text)` 对空或仅空白返回消息为「可访问名称不能为空或仅空白」的 `Err(UiError)`，动态文本应该走它；字面量便捷入口 `AccessibleName::from(&str)` / `From<String>` 对同样的错误直接 panic，因为空的字面量名称是作者错误。`IconButton::new(icon, "")`、`Spinner::new("")` 这类接收 `impl Into<AccessibleName>` 的构造器遇到空字面量会在构造期 panic；测试里常用 `catch_unwind` 断言这一点。

### 挂载期与运行期诊断

有些错误必须等元素真正挂载、布局之后才能知道，运行时同样用可读的 `UiError` 报告，并把它当作视图挂载的事务边界：初始视图失败让 `run()` 返回 `Err`，后续重建失败结束宿主并返回同一类错误，不把非法树挂上去，也不静默吞掉。典型情形包括：

- 同一个 `TextInputState` 被两个已挂载的输入控件绑定；
- 虚拟列表在当前实现窗口内发现重复 key：`VirtualList key 重复：index i 与 index j`（不做全量扫描，重复项同时进入实现窗口才会被发现）；
- `Image` 无法确定布局盒子：`Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源`；
- `SplitPane` 的最小尺寸之和超过可用宽度：`SplitPane 溢出：min_first + min_second > 可用宽度`；
- 无障碍关系指向不存在或自指的节点，或 `error_message` 指向的节点没有 `invalid=true`；
- 浮层内容里出现不支持的 `VirtualList`。

主题和 token 的准备不使用 `UiError`，而是各自的结构化错误：`gelv_token::TokenError`（带 key、期望类型与 `field_path()`）、`AdapterError`、`TokenValueError`、`Stage`，以及 `gelv_theme::ThemeError` 的七类变体。结构化信息足够定位到哪个源、哪个 key、哪个字段，而 `UiError` 适合给宿主与组件一个可读的最终说明。

### 定位一条错误

最快的办法是拿消息原文在 `gelv/ui/src` 或 `gelv/components/src` 里搜索，消息通常定义成 `pub(crate) const ...` 常量；接着看 [`gelv/components/tests/component_api_samples.rs`](../../gelv/components/tests/component_api_samples.rs) 的错误表测试，那里把每类作者错误和预期消息放在一起。规则来源是 [kernel-components.md](../design/liyunian-gelv/kernel-components.md) 每个组件的「诊断」行与 [component-runtime.md](../design/liyunian-gelv/component-runtime.md) 的「校验与诊断」「诊断、错误与验收」两节；如果一条消息来自主题准备，直接看 `gelv/theme/README.md` 与 `gelv-token` 的错误类型。

## 把页面跑起来：最短入口

一个能响应点击的页面只需要主题、状态、纯视图和更新函数。下面是最短闭环（`themes` 是仓库根下的主题目录；其余上下文省略）：

```rust
use std::sync::Arc;

use gelv_components::{Button, Text, VStack};
use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::{Element, MessageSender, Theme, ViewHost, tokens};

#[derive(Clone)]
enum Msg {
    Add,
}

struct State {
    clicks: u32,
}

fn view(state: &State) -> Element<Msg> {
    VStack::new()
        .gap(tokens::SPACE_3)
        .child(Text::title(format!("已点击 {} 次", state.clicks)))
        .child(Button::primary("点一下").on_press(Msg::Add))
        .into()
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Add => state.clicks += 1,
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir("themes", &adapter);
    let theme = Theme::prepare(&bundle, ThemeProfile::Light)?;
    ViewHost::new(theme, State { clicks: 0 }, view, update)
        .with_app_scale(1.0)
        .run()?;
    Ok(())
}
```

`ViewHost::new` 收下主题、初始状态、`view` 与 `update`。`with_app_scale` 给的是应用缩放，有效 `UiScale` = 窗口系统 DPI × 应用缩放；`with_reduced_motion(ReducedMotion)` 与 `with_clock(Arc<dyn Clock + Send + Sync>)` 用于确定性测试与显式覆盖。`run()` 先校验应用缩放与初始视图，再打开窗口；窗口关闭返回 `Ok(())`，挂载树、消息队列与唤醒回调随之释放，之后 `MessageSender::send` 是空操作。后台线程想回投消息时克隆 `MessageSender`：在 `M: Send` 时它自动是 `Send + Sync`，`send(M)` 只入队并唤醒，不在调用线程同步执行 `update`。

带消息的页面用 `ViewHost`；只想画一棵静态 `Box` 场景时用更小的 `Host::new(theme, scene).with_app_scale(1.0).run()`。两者的主题都必须显式传入，没有全局主题，也没有“当前主题”可以偷读。

| 入口 | 用途与要点 |
| --- | --- |
| `Theme::prepare(&bundle, profile)` / `Theme::from_prepared(prepared)` | 把 `ThemeBundle` 准备成一份不可变 `Theme`；`profile()` 查 profile，`snapshot()` 交给 token 句柄读值。主题在宿主生命周期内不变，换主题就换一份快照并重建宿主 |
| `Host::new(theme, box_scene)` | 静态 `Box` 场景的真实窗口入口；`.with_app_scale(f32)`、`.run() -> Result<(), UiError>` |
| `ViewHost::new(theme, state, view, update)` | 带消息的页面元素树入口；`with_app_scale`、`with_reduced_motion`、`with_clock`、`run` |
| `MessageSender::send(M)` | 入队并唤醒一帧；宿主结束后无操作 |
| `UiScale::new(effective)` / `UiScale::from_app_scale(system_dpi, app_scale)` / `UiScale::recompute(previous_system_dpi, new_system_dpi, app_scale_override)` | 有效缩放与 DPI/应用缩放变化后的纯数值重算；非法值返回 `UiError` |
| `TextInputState::single_line()` / `multiline()` | 父层持有的输入句柄；`text()`、`set_text()`、`replace_text_with_history()` 在父层读写，输入控件只绑定同一个句柄 |
| `ScrollState::new()`、`VirtualListState::new()`、`SplitState::new(SplitRatio)`、`ToastHostState::new()` | 父层持有的滚动、虚拟列表、分栏与 Toast 句柄；把 `Clone` 放进状态，跨重建保留 |
| `Element::validate()` / `Element::diagnostic(message)` | 纯静态校验与诊断节点；组件作者错误返回它，测试和 `ViewHost` 都靠它 |

视图、消息与重建的完整规则见 [component-runtime.md](../design/liyunian-gelv/component-runtime.md)；排版与文本输入见 [typography.md](../design/liyunian-gelv/typography.md) 与 [text-input.md](../design/liyunian-gelv/text-input.md)；焦点与键盘见 [focus-keyboard.md](../design/liyunian-gelv/focus-keyboard.md)；浮层关闭与焦点归还见 [overlays.md](../design/liyunian-gelv/overlays.md)。

## 常用命令与脚本

所有命令都在仓库根或你的 worktree 根执行；Windows 上优先用 PowerShell 形式。Cargo 命令始终是标准命令，治理脚本只负责串行化、捕获日志与统计，不替换构建语义（脚本细节见 [`scripts/dev/README.md`](../../scripts/dev/README.md)，测试层次与闸门口径见 [engineering-foundation.md](../design/liyunian-gelv/engineering-foundation.md)）。

### 四项标准检查与闸门

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo deny check
```

把快照的四项检查一次跑完并留下摘要用闸门脚本。它按顺序经 `gelv-dev.ps1 -Run` 执行 fmt、clippy、带 `--no-fail-fast` 的 workspace 测试与 deny，每步取构建锁并把完整日志复制到 `-OutDir`（默认 `<日志根>/gate-<shortsha>-<时间>/`），写 `summary.md`：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -DryRun -Snapshot <commit>
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -Snapshot <commit> -TimeoutSec 2400
```

退出码 0 全过、1 有失败、75 构建锁等待超时、64 参数/仓库/快照错误。真实窗口测试会启动 GPUI 应用（一个测试二进制只启动一次），在 `test-support` 构建下默认离屏静默；只有人需要看窗口时才设 `GELV_VISIBLE_WINDOWS=1`（可用 `1`、`true`、`yes` 或 `on`）。性能/基准窗口无条件离屏。

### 受治理运行、日志与锁

多条 lane 同时编译时，用包装器让构建串行、日志可查：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-cargo.ps1 `
  -GelvLane runtime-core -GelvTask task-76 `
  test -p gelv-ui --test api_surface --locked

powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 `
  -Run "cargo check -p gelv-components --all-targets --locked" `
  -Lane runtime-core -Task task-76 -Label check-components
```

包装器默认取构建锁 `.git/gelv-build.lock`（等待默认 900 秒，超时退出 75；`-GelvNoBuildLock`/`-NoBuildLock` 可跳过），子进程默认 `BelowNormal` 优先级、并发取 `-Jobs`/`GELV_JOBS`/已有 `CARGO_BUILD_JOBS`/4，输出写入每个 worktree 自己的 `target/`；`-SharedTarget` 或 `GELV_SHARED_TARGET=1` 时改用 `.git/gelv-shared-target`。`-TimeoutSec` 到期会杀进程树并退出 124。日志默认在 `D:/Project/Liyunian-logs`（`GELV_LOG_DIR` 覆盖），每次运行有 `runs/<run_id>/log.txt`、`stdout.out`、`stderr.err`、`meta.json`、`command.ps1`，索引是 `index.jsonl`。

日志查询用 `gelv-logs.ps1`：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -List -Limit 20
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Failures -Limit 5
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Lane runtime-core -Task task-76 -Tail 40
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Grep "error\[E" -Lane runtime-core
```

合并锁 `.git/integrate.lock` 只保护对 `integrate` 的短临界区，与构建锁分离；持锁期间不跑构建或测试。流程是：确认主工作树 `D:/Project/Liyunian` 干净且在 `integrate`，复核 HEAD，然后 `git -C D:/Project/Liyunian merge --no-ff task/<name> -m "merge: task/<name> …"`；若冲突，`git merge --abort`，立刻释放锁，回自己的 worktree 基于最新 `integrate` 解决后重试。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -Lock -Lane <lane> -Task <task> -Purpose "merge task/<name>"
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -Unlock -Lane <lane>
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -LockStatus
```

`-Unlock` 在另一存活持有者持锁时拒绝并退出 4（`-Force` 才强制）；陈旧锁（持有者进程已退出或超过默认 10 分钟）可用 `-CleanStaleLock` 检查清理。进程治理的 `gelv-dev.ps1 -List` 只列仓库相关进程，`-CleanStale` 只停超龄或孤儿进程；`-Clean` 会停掉所有匹配进程，确认没有其他 lane 在构建时再用。

### 陈列室（gallery）

陈列室是看组件真实样子、四主题与缩放矩阵、键盘路径最快的地方；它运行在 `ViewHost` 上，页面只用公开组件与原语构造：

```powershell
cargo run -p gelv-gallery -- --list
cargo run -p gelv-gallery -- --profile dark --scale 150 --section actions --reduced-motion reduced
cargo test -p gelv-gallery --test gallery_structure --test contrast --locked
cargo test -p gelv-gallery --test keyboard_light_100 --locked
cargo test -p gelv-gallery --test sections_light_100 --locked
cargo test -p gelv-gallery --test matrix_light_100 --locked
```

`--profile` 取 `light`、`dark`、`light-high`、`dark-high`；`--scale` 是应用缩放 `100|125|150|200`；`--section` 取 `overview`、`colors`、`typography`、`actions`、`display`、`inputs`、`collections`、`media`、`feedback`、`guide`、`pending`；`--reduced-motion` 取 `reduced|full`。在真实窗口里看时，`--scale 100` 是应用缩放，会再乘系统 DPI；测试里的 `GalleryScale` 直接作为有效 `UiScale`，所以同一目录名在 125% 显示的机器上对应不同物理像素，这是设计好的分层（见 [`gelv/gallery/README.md`](../../gelv/gallery/README.md)）。全部 16 个矩阵目标按 `matrix_<profile>_<scale>` 命名，例如 `matrix_dark_high_200`；它们各开一次真实窗口，一次只跑一个 cargo。

### 样例会怎么跑

`gelv-samples` 是库，五个样例模块由各自的真实窗口测试与 CPU 状态机测试驱动：

```powershell
cargo test -p gelv-samples --lib
cargo test -p gelv-samples --test mail
cargo test -p gelv-samples --test workspace
cargo test -p gelv-samples --test form
cargo test -p gelv-samples --test confirm -- --test-threads=1
cargo test -p gelv-samples --test editor
cargo test -p gelv-samples --test workspace_scale
cargo test -p gelv-samples --test workspace_compact
cargo test -p gelv-samples --test editor_zoom
```

样例页面定义在 `gelv/samples/src/samples/{mail,workspace,form,confirm,editor}.rs`，分别演示多栏虚拟列表、自适应工作区、表单校验与保存、删除确认的模态焦点陷阱与归还、大文本与中文编辑。读它们的 `State`/`Msg`/`update`/`view` 四段比从组件表拼页面更快；每个样例的验收意图、事件日志与限制在 [`gelv/samples/README.md`](../../gelv/samples/README.md)。

### 守卫、文档检查与单测入口

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/check-docs.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/check-docs.ps1 -RepoRoot D:/Project/Liyunian-worktrees/<name>
```

`check-docs.ps1` 只读仓库文本、不构建也不取锁：核对设计文档里的 106 个 token key、`gelv_ui`/`gelv_components` 的根导出名、26 个内核组件名与 `kernel-components.md` 的 `###` 小节；核对设计文档、根 `README.md`、`docs/README.md`、`docs/roadmap.md`、`docs/todo.md`、教程与过程记录及相关入口中的本地 Markdown 链接；核对设计入口、教程索引与过程记录索引是否覆盖各自全部文档，以及根 `README.md` 与 `docs/README.md` 是否链接设计、教程、过程记录三个入口与路线图、待办。新增公开导出或 token 角色时，先补设计文档，再同步守卫；新增教程或过程记录时在对应索引里补链接。

常用单跑目标：`cargo test -p gelv-ui --lib`（颜色、度量、文本、状态层、运行时核心等单元测试）、`cargo test -p gelv-ui --test api_surface --test compile_fail`（导出快照与 trybuild 守卫）、`cargo test -p gelv-components --test api_surface --test component_api_samples`（组件导出与错误表）、`cargo test -p gelv-gallery --test contrast --test gallery_structure`（主题对比度与陈列室 CPU 检查）。完整目标列表在 `gelv/ui/README.md` 的命令速查与 `gelv/components/README.md` 的命令一节。

### 性能基线

```powershell
pwsh -NoProfile -File gelv/ui/scripts/perf-baseline.ps1
pwsh -NoProfile -File gelv/ui/scripts/perf-baseline.ps1 -SkipBuild -Check
```

脚本构建 release 版的 `perf_baseline` 示例，按场景跑多遍并聚合，把基线与预算写进 `gelv/ui/perf/baseline.json`；`-Check` 按该文件里的冻结预算比较，超限或破坏硬约束就失败退出。`-Passes`、`-HoldSeconds`、`-ModeTimeoutSec` 可调遍数、驻留时长与单进程超时。性能窗口始终离屏，同机同省电模式下的比较才有效。

## 环境变量

测试窗口、基线更新、日志根与包装器行为都由这些变量调节；确定性测试窗口与基线口径的来由见 [engineering-foundation.md](../design/liyunian-gelv/engineering-foundation.md)。

| 变量 | 作用 |
| --- | --- |
| `GELV_VISIBLE_WINDOWS=1`（也接受 `true`/`yes`/`on`） | 让 `test-support` 构建的真实窗口出现在屏幕内并可激活；默认离屏、不抢焦点。只影响测试/示例构建，生产入口始终可见 |
| `GELV_UPDATE_BASELINES=1` | 更新 `gelv-ui` 的 Box 截图/几何基线与文本基线；更新后逐张审阅差异 |
| `GELV_UPDATE_ELEVATION_BASELINES=1` | 更新抬升截图基线（与 `GELV_UPDATE_BASELINES` 相互独立） |
| `GELV_ELEVATION_DEBUG=1` | 抬升测试打印阴影深度的调试信息 |
| `GELV_UPDATE_GALLERY_BASELINES=1` | 更新陈列室的截图、几何与语义基线；必须逐项审阅 |
| `TRYBUILD=overwrite` | 重新生成 trybuild 的 `tests/ui/*.stderr` 预期；只提交预期内的差异 |
| `INSTA_UPDATE=always` | 更新 `gelv-theme` 的黄金快照（`tests/snapshots/`） |
| `GELV_LOG_DIR` | 覆盖日志根（默认 `D:/Project/Liyunian-logs`） |
| `GELV_JOBS` | 包装器默认并发数；优先级低于显式 `-Jobs`/`-GelvJobs`，高于已有 `CARGO_BUILD_JOBS`，默认 4 |
| `GELV_SHARED_TARGET=1` | 让包装器把 `CARGO_TARGET_DIR` 指到 `.git/gelv-shared-target` |
| `GELV_LANE`、`GELV_TASK` | 包装器与日志里的 lane/task 标签，可被 `-Lane`/`-Task` 覆盖（脚本里是 `-GelvLane`/`-GelvTask`） |
| `GELV_EXTRA_ROOTS` | 分号分隔的额外目录前缀，用于进程归属匹配 |
| `GELV_REPO_ROOT` | 覆盖 `gelv-common.ps1` 定位到的仓库根 |
| `CARGO_BUILD_JOBS`、`CARGO_TARGET_DIR` | Cargo 自己的并发与目标目录变量；包装器按需设置并在运行结束后恢复 |
| `RUSTDOCFLAGS` | 例如 `$env:RUSTDOCFLAGS = '-D warnings'; cargo doc -p gelv-theme --no-deps --locked`，把文档警告当失败 |

## 基线与性能文件在哪里

| 文件 / 目录 | 内容与用途 |
| --- | --- |
| `gelv/ui/tests/baselines/screenshots/`、`geometry/`、`manifest.json` | Box 原语的 16 张截图与几何 JSON（四主题 × 四有效缩放）及清单；测试目标 `screenshots` |
| `gelv/ui/tests/baselines/text/` | 公开 `Text` 场景的 5 张文本基线图、`manifest.json` 与 `README.md`；测试目标 `text_draw` |
| `gelv/ui/tests/baselines/elevation/` | 16 张抬升截图与 `manifest.json`、`README.md`；测试目标 `elevation` |
| `gelv/ui/tests/ui/*.stderr` | trybuild 编译失败守卫的预期错误文本；测试目标 `compile_fail` |
| `gelv/ui/tests/baselines/README.md` | Box 基线的场景与更新口径 |
| `gelv/gallery/tests/baselines/screenshots/`、`geometry/`、`semantics/`、`manifest.json` | 陈列室的 16 个矩阵 cell 与 11 个分节用例的截图、几何与语义快照 |
| `gelv/theme/tests/snapshots/prepare__manifest_light.snap` | 浅色主题 token 清单的黄金快照（106 个 token、`pending` 为空、`complete: true`） |
| `gelv/ui/perf/baseline.json` | 性能基线：`schema_version`、场景指标的中位数/最大值、`budget`（状态、每指标 `baseline`/`max`/`threshold_pct`/`headroom_factor`、`hard_constraints`）与 `history` |
| `gelv/ui/scripts/perf-baseline.ps1` | 构建并运行 release 版性能场景，写回 `baseline.json`；`-SkipBuild -Check` 按冻结预算比较 |
| `gelv/ui/examples/perf_baseline.rs` | 性能场景实现：`startup`、`startup_view`、`switch`、`input`、`typing`、`typing_view`、`scroll`、`pages`、`overlay`、`reflow`、`hold` |
| `target/gelv-ui-failures/`、`target/gelv-gallery-failures/<case>/` | 截图/几何/语义比较失败时写出的实际图、差异图、几何与语义 JSON、报告文本 |

性能测量入口在 `gelv/ui/README.md` 的「性能基线、预算与回归检查」一节，指标口径与场景解释见 [engineering-foundation.md](../design/liyunian-gelv/engineering-foundation.md) 的性能预算部分。比较和更新不是同一件事：普通测试按基线逐像素、逐文本比较；更新基线必须逐项确认差异原因，不能整批覆盖掩盖回归。性能窗口和 `-Check` 永远离屏静默，同机省电模式一致时比较才有意义。

## 想查得更深时去哪里

| 想知道什么 | 先看哪里 |
| --- | --- |
| 一个名字为什么在/不在公开表面，怎样新增 | [`gelv/ui/src/lib.rs`](../../gelv/ui/src/lib.rs)、[`gelv/ui/tests/api_surface.rs`](../../gelv/ui/tests/api_surface.rs)、[`gelv/components/tests/api_surface.rs`](../../gelv/components/tests/api_surface.rs)、[engineering-foundation.md](../design/liyunian-gelv/engineering-foundation.md) 的 API 守卫 |
| 某组件的完整签名、默认值、诊断与键盘行为 | [kernel-components.md](../design/liyunian-gelv/kernel-components.md)、`gelv/components/src/` 对应文件、[`component_api_samples.rs`](../../gelv/components/tests/component_api_samples.rs) |
| 组件调用语法、状态与事件、关闭协议 | [component-api.md](../design/liyunian-gelv/component-api.md)、[kernel-components.md](../design/liyunian-gelv/kernel-components.md)、[overlays.md](../design/liyunian-gelv/overlays.md) |
| token key、主题写法、复合值、预热与错误 | [tokens.md](../design/liyunian-gelv/tokens.md)、[theme-metrics.md](../design/liyunian-gelv/theme-metrics.md)、[`gelv/theme/README.md`](../../gelv/theme/README.md) |
| 元素树、交互原语、消息队列、帧调度与接线 | [component-runtime.md](../design/liyunian-gelv/component-runtime.md)、[`gelv/ui/src/runtime.rs`](../../gelv/ui/src/runtime.rs) |
| 布局测量、尺寸规则、Fill 分配与文本测量 | [box-model.md](../design/liyunian-gelv/box-model.md)、[layout-responsive.md](../design/liyunian-gelv/layout-responsive.md)、[typography.md](../design/liyunian-gelv/typography.md) |
| 焦点、键盘、指针、浮层与焦点归还 | [focus-keyboard.md](../design/liyunian-gelv/focus-keyboard.md)、[overlays.md](../design/liyunian-gelv/overlays.md)、[accessibility.md](../design/liyunian-gelv/accessibility.md) |
| 滚动、虚拟列表与文本输入 | [scrolling.md](../design/liyunian-gelv/scrolling.md)、[text-input.md](../design/liyunian-gelv/text-input.md) |
| 图标、图像、字段框架、菜单/选择与 Toast 规格 | [icon-set.md](../design/liyunian-gelv/icon-set.md)、[image-assets.md](../design/liyunian-gelv/image-assets.md)、[field-framework.md](../design/liyunian-gelv/field-framework.md)、[listbox.md](../design/liyunian-gelv/listbox.md)、[toast.md](../design/liyunian-gelv/toast.md) |
| 真实页面如何组合公开 API | [`gelv/gallery/src/view.rs`](../../gelv/gallery/src/view.rs)、[`gelv/samples/src/samples/mail.rs`](../../gelv/samples/src/samples/mail.rs)、[`workspace.rs`](../../gelv/samples/src/samples/workspace.rs)、[`form.rs`](../../gelv/samples/src/samples/form.rs)、[`confirm.rs`](../../gelv/samples/src/samples/confirm.rs)、[`editor.rs`](../../gelv/samples/src/samples/editor.rs) |
| 测试层次、基线口径、陈列室与性能预算 | [engineering-foundation.md](../design/liyunian-gelv/engineering-foundation.md)、[`gelv/ui/README.md`](../../gelv/ui/README.md)、[`gelv/gallery/README.md`](../../gelv/gallery/README.md)、[`gelv/samples/README.md`](../../gelv/samples/README.md) |
| 全部设计文档的阅读顺序 | [设计文档索引](../design/liyunian-gelv/README.md)、[教程索引](README.md) |
