# 理与念 · 格律 UI 基座规格

相关文档：[foundation-scope.md](foundation-scope.md) · [component-api.md](component-api.md) · [component-runtime.md](component-runtime.md) · [engineering-foundation.md](engineering-foundation.md)

## 名称

- 产品：理与念（Liyunian）
- UI 系统：格律（Gelü，代码命名 gelv）
- 正式全称：理与念 · 格律；日常称“格律 UI”。
- 格：格子、格式、规格。律：规律、节律。念头可以自由，界面得有格律。
- 中文文档写“格律”，拉丁文写 Gelü，crate、模块、目录与代码标识符用小写 gelv。

## 0. 一句话

在 GPUI 0.3.0 这个原生 Rust 底座上，格律是只属于理与念的闭集 UI 基座：token 是句柄，不是值；KV 文件只供数，原 token 管文件访问，驻留对象管从加载到可用的整个过程。

格律不拥有窗口、GPU 渲染、平台文字系统、输入法、剪贴板与平台无障碍桥；它拥有格律的 token 对象模型、主题文件访问、原语、组件、陈列室与验收测试。

## 1. 分层与边界

~~~text
KV 源（CSS 规范方言 / JSON / TOML）
    │  KV adapter：把格式变成扁平的 key -> RawValue
    ▼
SourceToken（原 token）：一份源/文件的访问柄
    │
    ▼
TokenStore（驻留对象）：挂载、覆盖、索引、类型转换、缓存、预热
    │
    ▼
ThemeSnapshot / Theme（已预热、不可变的主题快照）
    │
    ▼
gelv_ui 原语：Box/布局、排版、文本输入、图像、图标、焦点、浮层、滚动、动效、语义、运行时
    │
    ▼
gelv_components 内核组件 -> 产品组件 -> 页面
~~~

只有一套原生 UI 底座，一个窗口里不同时嵌第二套 UI 框架。UI 与业务同进程、同语言、直接函数调用，命令与事件的边界仍然保留。窗口、GPU、文字塑形、输入法、剪贴板与平台无障碍桥交给 GPUI；格律是它上面的设计系统，不是另一个通用 GUI 框架。

crate 划分沿这条分层切开：`gelv-token` 是不依赖任何 UI 框架的独立层；`gelv-theme` 建立在 `gelv-token` 上，是主题语义层；`gelv-ui` 依赖 `gelv-token` 与 `gelv-theme`，在私有模块里持有 GPUI 0.3.0 适配层，并在同一 crate 中提供全部原语与视图运行时；`gelv-components` 只经 `gelv-ui` 的公开 API 构造内核组件，不依赖 GPUI，也不定义第二套原语类型；`gelv/gallery` 与 `gelv/samples` 只使用公开 API。公开 API 不出现 GPUI 类型、原始样式字段与绘制入口，这条边界由 `gelv_ui/tests/api_surface.rs` 的导出快照、源文件清单与 `compile_fail` 样例固定，细节见 [component-api.md](component-api.md) §8。

## 2. Token 对象模型

### 2.1 四种对象，四种职责

| 对象 | 是什么 | 知道 | 不关心 |
| --- | --- | --- | --- |
| `Token<T>`（句柄） | 带类型的轻对象：一个 key 加“期望类型 T” | 要哪个 token、想要什么类型 | 值是什么、存在哪、怎么读取 |
| `SourceToken`（原 token） | 一份 KV 源的访问柄 | 源的位置、用哪个 reader、挂载顺序 | 任何设计 token 的 key、类型、值 |
| KV adapter | 一种文件格式的归一化器 | 该格式如何解析 | 设计语义、主题、UI |
| `TokenStore`（驻留对象） | 一套主题从加载到可用状态的所有者 | 已挂载的源、索引、转换器、缓存 | 格式细节、页面、控件 |

`TokenStore` 准备完成后产出不可变的 `ThemeSnapshot`；`gelv_ui::theme::Theme` 是它面向页面的封口包装，按主题 profile 准备并显式传入。原 token 不是设计 token，也不持有颜色或字号：它是访问一份 KV 源的入口，业务代码不能自己打开 token 文件。adapter 的合约是读一个源、输出扁平的 key → `RawValue`，adapter 之外没有格式分支。

### 2.2 “定义”就是代码里的 Token 变量

~~~rust
// gelv/ui/src/tokens.rs：不是注册表，只是有名字的 token 对象
pub const BG_CANVAS: Token<Color>  = Token::new("color.bg.canvas");
pub const SPACE_3:   Token<Length> = Token::new("space.3");

// 使用处；theme 是已预热通过的主题，值从它的快照读取
let color: Color = theme.snapshot().get(tokens::BG_CANVAS);
let space: Length = theme.snapshot().get(tokens::SPACE_3);
~~~

一个声明同时服务两边：写给工具看，rust-analyzer 能看到常量名、类型、文档、跳转与重命名，写 `tokens::` 后有补全，传错类型直接报错；写给运行时看，对象带着 key 与期望类型 `T`，`theme.snapshot().get(...)` 从驻留对象的缓存里取出对应的 `T`。`gelv_ui::tokens` 中的 106 个常量与 `gelv-theme` 的 `RoleInventory::standard()` 一一对应，单元测试核对数量与 key。

Rust 没有隐式求值，`BG_CANVAS` 不会自己变成 `Color`；取值要写 `theme.snapshot().get(BG_CANVAS)`，把主题快照显式交进去。这不是多一层映射，而是 Rust 的语法；对象模型没有变。系统不需要一份中央定义表，也不需要提前知道一共有多少 token；运行时只认 key，`Token::new(key)` 可以构造任意句柄，只是 LSP 与角色清单只认识在 `tokens` 模块里声明了常量的角色。常量是声明，不是第二套注册表：加一个设计 token 是在主题源里加值、在角色清单里登记、在 `tokens` 里声明名字，不存在重复的枚举、映射或生成文件。

`Token<T>` 是强类型句柄，不是裸 `Any`；它知道“要哪个、期望什么类型”。值在驻留对象里查找、转换、缓存，`ThemeSnapshot::get` 在 key 与类型都成立时返回 `T`，`try_get` 以 `Result` 暴露失败。

### 2.3 文件只要满足 KV

KV adapter 的合约是：读一个源，输出扁平的 key → `RawValue`。嵌套结构由 adapter 展平成点分路径；带类型标签的复合值保持为整个值，不展平（JSON 与 TOML 写作 `$type`）。

主题规范文件是受限的 CSS 自定义属性方言：一个 `:root` 规则、扁平的 `--token-name: value;` 声明、`var(--token-name)` 引用、注释、方括号列表与带类型的复合值函数（`text-style(...)`、`shadow-layer(...)`、`elevation(...)`）。声明名的连字符对应 key 的句点（`--color-bg-canvas` 对应 `color.bg.canvas`）。这套方言不借用选择器、级联、继承、`calc()` 与 `var()` 回退；完整规则与正反例见 [tokens.md](tokens.md) §3.4。CSS（规范格式）、JSON 与 TOML 内置；JSON 与 TOML 是兼容与内嵌源格式，用 `$ref` 与 `$type` 表达引用和复合值。其他格式只有在提供 adapter 后才可读：格式差异只存在于 adapter 里，不侵入 token 语义或 UI。

同一个 key 出现在多个源中时，按原 token 的挂载顺序后者覆盖前者，没有选择器、specificity 或 `!important`。每个值最终由类型转换器变成对象：`Color`、`Length`、`SignedLength`、`Number`、`Duration`、`Easing`、`FontWeight`、`FontFamily`、`FontStack`、`TextStyle`、`ShadowLayer`、`Elevation` 等。格式错误、类型不符、字段缺失或未知、缺 key、循环引用都是错误，不静默 fallback；复合值字段错误带 key 与字段路径。

主题语义层在通用 token 运行时之上运行：它核对 106 个角色的声明作用域（颜色角色在每个 profile 源里各自完整声明，其余共享角色由 base、共享源或任一 profile 声明），拒绝未登记角色与改名残留，检查抬升的 surface 配对、阴影颜色角色、层数、`type.*` 的 `font_family` 引用，并以 WCAG 2.x sRGB 对比度矩阵验收四个 profile（高对比 profile 使用更高门槛）。`ThemeBundle::from_theme_dir` 按 `themes/base.css` 加 `themes/<profile>.css` 的约定装配真实主题；`prepare_all` 产出 `ThemeCatalog` 与可导出的 `TokenManifest`。

### 2.4 原 token 就是文件控制口

宿主按顺序挂载原 token：base → 可选的共享源 → profile 源 → 可选的用户覆盖源，后挂载的覆盖前面的同名 key。原 token 只控制“访问哪一份源、用什么 reader、处在什么顺序”，不解析 token 语义。`SourceToken::css_file`/`json_file`/`toml_file` 指向文件，`css_inline`/`json_inline`/`toml_inline` 指向内嵌内容；`gelv-theme` 的 `ThemeSource` 为 profile 与共享源提供同样的构造入口。

业务页面、组件与脚本不直接读 token 文件，只持有代码里声明的 Token 句柄，运行时由驻留对象解析。加一套用户主题就是再挂一份原 token；控制层不关心里面有哪些 key，也不需要认识 `Token` 类型。

### 2.5 从加载、读取到可用化

1. **挂载**：宿主创建原 token，交给 `TokenStore`。
2. **读取**：每个源通过自己的 adapter 变成 KV 表；`TokenStore` 按挂载顺序合并，建立索引。
3. **声明需求**：这次主题会用到的句柄经 `require`/`with_demands`/`DemandSet` 声明；`gelv-theme` 的 106 个标准角色全部成为类型化 demand。
4. **预热（prepare）**：`TokenStore::prepare` 对需求做一次性解析、类型转换与缓存。任何缺失、坏格式、类型不符或循环引用都在这里失败，主题拒绝启用；`ThemeBundle::prepare` 在预热成功后继续做语义规则与对比度检查。
5. **锁定**：产出的 `ThemeSnapshot` 不可变。渲染只读缓存，不读文件、不做字符串查找、不临时转换；`gelv_ui::Theme` 持有它并提供 `snapshot()`、`profile()` 与显式传入的入口。
6. **切换**：切主题等于切到另一份已预热的 `Theme` 或快照，不设全局“当前主题”可变变量；旧快照的句柄不会偷偷读到新主题的值，渲染拿到哪个快照就只读哪个快照。

预热是“从加载读取到可用化”的控制点。没有全量表，编译期无法拦截所有文件值，所以把本主题需要的 token 全部在可启用之前验证完。

### 2.6 从 CSS 借什么，不借什么

借的是：可 diff、可审阅的纯文本主题文件（受限 CSS 自定义属性方言）；CSS 自定义属性式的变量与引用，用来做别名与语义层；带类型标签的复合值来表达需要结构化字段的值；有序覆盖来做主题；以及一套生命周期处理所有 token，不按 token 写特殊加载逻辑。

不借的是：选择器、specificity、`!important`、按 UI 树级联或隐式继承；CSS 的计算与动态能力——`calc()`、at-rule（`@import`、`@media` 等）、`var()` 回退、`env()`/`attr()`/`url()` 与原生颜色函数，token 值只有字面量、列表、带类型复合值与引用；静默 fallback 与拖到运行时才炸的未知变量；渲染时按字符串找 token 或把全部值永远当字符串；运行时全局可变主题。主题是显式传入的、已准备的快照。

### 2.7 取舍与代价

系统不做“全量定义层 + 编译生成所有 Theme 字段”：那是静态登记表，会让新增 token 变重，也不符合对象模型。保持的分工是：文件控制不认 token 语义；token 不直接碰文件；调用侧只拿 token 对象或语义组件。代价是类型检查主要发生在预热与主题切换时，而不是 Rust 编译器里；补偿手段是预热失败的主题不可启用、测试覆盖主题、句柄保持强类型。

## 3. 调用侧的边界

页面和业务层拿不到原始样式入口：不接收裸颜色、裸字号、裸 padding、裸圆角。公开签名只接受产品语义变体、闭集枚举与 token 类型；`Color`、`Length`、`SignedLength`、`Number`、`Easing`、`FontStack`、`TextStyle`、`Elevation`、`ShadowLayer` 这些值类型只作为 `Token<T>` 的泛型实参出现。

页面不打开 token 文件，不解析 KV，也不写 key 字符串去查值；它们引用 `tokens` 模块里声明的 Token 对象，或者使用组件。例如页面写 `Button::primary("记下念头").size(ControlSize::Md)`，布局写 `VStack::new().gap(tokens::SPACE_3)`；页面写不出 `Button` 上的 `.padding(13.0)` 或 `.color("#4f6bed")`，因为不存在这些方法，也没有裸值类型的入口；布局原语的 `.gap(...)` 只接 `Token<Length>`。

组件覆盖 default、hover、pressed、focus-visible、disabled、selected、loading、invalid 等适用状态；状态视觉由语义角色与共享状态层给出，hover 与 pressed 不交给页面补色。缺一个设计值时，正确的做法是向主题源里加值并在 `tokens` 里拿一个新句柄，而不是在页面里写魔法数字；原始样式逃生口只存在于实验分支与陈列室，不存在于业务代码。

状态专用 token 显式命名并成组声明，例如强调按钮的 hover 与 pressed 用 `color.accent.hover`、`color.accent.pressed`，中性表面叠层用 `color.state.hover`、`color.state.pressed`、`color.state.selected`、`color.state.disabled`；组件按语义角色选 key，不靠选择器推导。焦点、hover、pressed、roving 活动项与拖拽过程由运行时原语管理，页面看到的是只读 `InteractionState` 与属性，不写裸样式，也不持有焦点句柄。主题由 `Theme`/`ThemeSnapshot` 显式传入视图，没有全局当前主题；组件把业务状态当属性接收，把交互变成消息，结构细节见 [component-api.md](component-api.md) 与 [component-runtime.md](component-runtime.md)。

## 4. 原语与公开模块

原语是组件与页面共同的地基，全部在 `gelv_ui` 内以平台无关类型实现，经 `ViewHost` 挂载为 `Element<M>`：

- **盒模型与布局**：`Box` 与 `SizeRule`（Hug/Fill/Fixed、min/max、margin、裁剪、基线、`LeafMeasure`）、`Frame`（带表面样式的行/列容器）、`HStack`、`VStack`、`Grid`/`GridTrack`、`Spacer`、`Adaptive`/`SizeClass`、`SplitPane`/`SplitState`/`SplitRatio`；几何值 `Point`/`Size`/`Rect` 在 `geometry`，缩放 `UiScale` 在 `metrics`。
- **排版**：`Text`、`TextRole`、`TextTone`、`TextAlign`、`TextWrap`、`TextOverflow`、`FontCatalog`、`TextMeasure` 与断行/测量/省略算法。`Text` 作为页面根由适配层按视口宽绘制，作为布局叶由运行时测量并共用换行上界。
- **文本输入**：`TextInputModel` 编辑内核、`TextInputState` 共享句柄、`TextInput` 输入原语；字段框架由 `gelv_components` 的私有模块承载，供 `TextField`/`TextArea`/`Select`/`RadioGroup` 共用。
- **交互、焦点与指针**：`InteractionState`、`Pressable`、`FocusScope`、`RovingFocus`/`RovingAxis`/`RovingActivation`、`FocusModel`、`KeyDispatcher`、`PointerModel` 与元素上的语义附着方法。
- **浮层**：`Popup`、`Modal`、`Tooltip`、低层 `ToastHost`、`OverlayPlacement`/`OverlaySide`/`OverlayAlign`、`DismissReason`、`place_overlay` 的定位数学；`Select`、`Menu`、`Popover`、`Dialog` 与 `Toast` 组件建立在这一层上。
- **滚动与集合**：`ScrollArea`、`ScrollState`、`VirtualList`、`VirtualListState`、`VirtualItemHeight`、`ScrollAxis`、`ScrollBarVisibility`、`ScrollAlign`。
- **图像与图标**：`ImageSource`、`ImageState`、`fit_image`、`ImageView` 与图像运行时；`Icon`（14 个 v0 名字）、`IconSize`、`IconGlyph` 与构建期生成的图标几何。
- **动效与时间**：`TransitionRuntime`、`StandardTransition`、`ReducedMotion`、`Activity`、`Clock`、`ManualClock`、`SystemClock`。
- **语义与宿主**：`semantics` 模块的角色/状态/动作/关系/快照模型、`ViewHost`/`MessageSender` 视图宿主，以及 `test-support` 下的 `testing` 模块。

每类原语都有自己的子系统文档：盒模型与布局见 [box-model.md](box-model.md) 与 [layout-responsive.md](layout-responsive.md)，排版与输入见 [typography.md](typography.md) 与 [text-input.md](text-input.md)，交互与语义见 [focus-keyboard.md](focus-keyboard.md) 与 [accessibility.md](accessibility.md)，浮层与滚动见 [overlays.md](overlays.md) 与 [scrolling.md](scrolling.md)，动效见 [motion.md](motion.md)，图像与图标见 [image-assets.md](image-assets.md) 与 [icon-set.md](icon-set.md)。每个原语都向运行时暴露状态与无障碍语义。

`gelv_components` 在这些原语上提供 26 个内核组件：展示 `Text`、`Icon`、`Image`、`Surface`、`Divider`；操作 `Button`、`IconButton`；输入 `TextField`、`TextArea`、`Checkbox`、`RadioGroup`（含 `RadioOption`）、`Switch`、`Select`（含 `SelectOption`）；组织与集合 `Tabs`、`ListRow`、`ScrollArea`、`VirtualList`、`SplitPane`；浮层与反馈 `Tooltip`、`Menu`、`Popover`、`Dialog`、`Toast`、`Spinner`、`Progress`、`Badge`。逐项规格见 [kernel-components.md](kernel-components.md)，调用语法见 [component-api.md](component-api.md)。

## 5. UI 底座：GPUI 0.3.0 与应对

格律的界面底座是 GPUI 0.3.0（Apache-2.0）。`gelv/ui/Cargo.toml` 以 `gpui = "=0.3.0"` 与 `gpui_platform = "=0.3.0"` 精确锁定版本，Windows 平台后端由后者选择 `gpui_platform_windows 0.3.0` 与 `gpui_renderer_d3d11 0.3.0`（D3D11 渲染器）；仓库工具链固定为 Rust 1.101.0。底座版本不跟随未审阅的更新，锁定的理由是 GPUI 0.3.0 较年轻，版本变动会同时影响适配层、截图基线与平台行为。

GPUI 提供窗口生命周期、GPU 绘制、DirectWrite 字形塑形、Win32 输入法、剪贴板、PerMonitorV2 DPI、taffy 布局引擎、高斯 sigma 与正负 spread 的多层阴影、真实窗口 `render_to_image` 读回，以及 AccessKit/UI Automation 平台桥；它不是组件库。格律建在自己一侧的是：私有适配层 `adapter`/`contract`（公共 API 不出现任何 GPUI 类型）、Box 协议与布局、排版层（字体目录与覆盖、按脚本选择主字体、emoji 呈现路由、省略与最大行数、基线与测量）、带撤销重做与事务的文本编辑内核、焦点与键盘分发、浮层宿主与模态、滚动与虚拟化、动效运行时、语义树与 AccessKit 映射、图像资源核心、图标矢量管线以及全部内核组件。

底座的具体短板以设计应对的方式落在格律自己的层里：

- **圆角裁剪**：GPUI 0.3.0 的 `ContentMask` 只有矩形 `bounds`，`rounded()` 只作用于元素自身的背景、边框与阴影。Box 的裁剪沿 padding box 的矩形边界；圆角只属于背景、边框、阴影与自担圆角的内容；需要圆角的内层内容按减去 border 与 padding 的内圆角自绘或裁剪，不依赖父级圆角裁剪。详见 [box-model.md](box-model.md) §5 与 [elevation.md](elevation.md) §5。
- **字体与 emoji**：DirectWrite 的系统回退集合不包含运行时注册的打包字体，因此排版层按脚本与字形覆盖在 `FontStack` 中定位打包字体，把它作为该文本段的主字体分段塑形，系统字体只作缺字兜底；呈现序列整体路由到 `font.emoji`，无法绘制的彩色字形格式（例如 CBDT）被跳过并回退到可实绘制的单色来源，任何 emoji 都不出现空白或缺字。详见 [typography.md](typography.md)。
- **无障碍**：GPUI 不会自动把静态文本放进 UIA 树，Dialog 在 UIA 中表现为顶层窗口。语义层为标题、正文、说明、状态消息等静态内容显式建立节点，按受支持的角色、名称、描述与动作映射平台差异，语义快照从格律自己的语义构造层导出。详见 [accessibility.md](accessibility.md)。
- **缩放与减少动态效果**：GPUI 不读取 Windows 的减少动态效果，也没有应用级 UI 缩放钩子。系统 DPI 由 GPUI 的缩放因子与 `WM_DPICHANGED` 承担；应用缩放由宿主提供，合成为单一有效 `UiScale`（系统 DPI × 应用缩放），在 token 的长度、字号、圆角、阴影与线宽换算处统一乘入，布局断点用 effective dp 比较；`ReducedMotion` 由宿主合成后注入，测试与截图固定注入值。详见 [theme-metrics.md](theme-metrics.md)、[motion.md](motion.md) 与 [engineering-foundation.md](engineering-foundation.md)。
- **截图与测试**：GPUI 在 Windows 上没有无头渲染器，也没有 `VisualTestAppContext`；截图由真实窗口的 `Window::render_to_image` 读回，测试构建启用 `test-support` 特性，使用离屏静默工具窗口（不在任务栏与 Alt-Tab 中出现，`GELV_VISIBLE_WINDOWS=1` 时可见）和固定的 Windows 配置；同一机器、同一配置下的截图是逐字节基准，跨机器或跨 GPU/驱动时在固定 runner 上复现或重建基准。`test-support` 的 `testing` 模块提供 `ViewSession`、`ViewCapture`、`ViewGeometry`、`InputScript` 与 `ManualClock`。详见 [engineering-foundation.md](engineering-foundation.md) §3。
- **文本编辑历史**：GPUI 不提供撤销/重做；文本编辑内核按 [text-input.md](text-input.md) 自建 grapheme 边界、事务、历史分组、IME 提交边界与重做清空规则，适配层只承担 GPUI 的输入处理器接线。

适配层是唯一允许出现 GPUI 类型的位置：`adapter` 与 `contract` 是 `gelv_ui` 的私有模块，`gelv-ui` 的 `unsafe_code = deny`，只有测试支持下的离屏窗口摆放与释放系统鼠标捕获各有一处局部 `#[allow(unsafe_code)]` 的 Win32 调用。底座选择与擂台实测的证据是过程记录，见[选型记录](../../notes/2026-12-26/2026-12-26-base-selection.md)；底座各项短板在主题、盒模型、排版、无障碍与工程文档中都有对应的落点。

## 6. 工程结构

仓库是标准 Cargo workspace，根 `Cargo.toml` 保留 `Liyunian` 入口包，成员为 `gelv/*` 与 `gelv-devtools/*`，resolver 3、edition 2024；`rust-toolchain.toml` 固定 Rust 1.101.0；workspace lint 为 `unsafe_code = "forbid"`、`missing_docs = "warn"`、`unreachable_pub = "warn"`，clippy all 与 pedantic 开启。

各 crate 的分工如下：

- `gelv/token`（`gelv-token`）：token 运行时，不依赖 UI 框架。提供 `Token`、`SourceToken`、`TokenStore`、`DemandSet`、`ThemeSnapshot`，`KvAdapter` 与 `CssAdapter`/`JsonAdapter`/`TomlAdapter`，以及 `Color`、`Length`、`SignedLength`、`Number`、`Duration`、`Easing`、`FontWeight`、`FontFamily`、`FontStack`、`TextStyle`、`ShadowLayer`、`Elevation` 等值类型。
- `gelv/theme`（`gelv-theme`）：主题语义层。包含 106 个角色的 `RoleInventory`、`ThemeProfile::{Light, Dark, LightHigh, DarkHigh}`、按目录装配的 `ThemeBundle`、`ThemeSource`、语义规则报告、对比度报告与 `TokenManifest`/`ThemeCatalog` 导出。
- `themes/`：`base.css` 与四个 profile 源 `light.css`、`dark.css`、`light-high.css`、`dark-high.css`；颜色角色在各 profile 源里逐一声明。
- `gelv/ui`（`gelv-ui`）：原语与运行时。公开模块为 `box_model`、`element`、`focus`、`geometry`、`icons`、`image`、`interaction`、`layout`、`metrics`、`motion`、`overlays`、`runtime`、`scroll`、`semantics`、`text_input`、`theme`、`time`、`tokens`、`typography`，以及只在 `test-support` 下开启的 `testing`；根导出 79 个名字。`adapter`、`contract`、`color`、`elevation`、`state`、`svg`、`scroll_wiring`、`virtual_list`、`text_input_wiring`、`semantics_runtime` 等是私有模块。`test-support` 特性同时打开 GPUI 的测试支持；`build.rs` 与 `icon_gen.rs` 在构建期从 `assets/icons` 生成并校验图标几何。
- `gelv/components`（`gelv-components`）：26 个内核组件，模块全部私有，只经根 `pub use` 暴露 80 个名字；依赖 `gelv-ui` 的公开 API，不依赖 `gpui`/`gpui_platform`。
- `gelv/gallery`（`gelv-gallery`）：陈列室二进制，按 `--profile light|dark|light-high|dark-high`、`--scale 100|125|150|200`、`--section <id>`、`--reduced-motion full|reduced` 启动，包含概览、颜色、排版、操作、展示、输入、集合、媒体、反馈、指南、待补等分节，4×4 主题×缩放矩阵与 Light@100 全分节基线，以及键盘/指针脚本与四 profile 对比度检查。
- `gelv/samples`（`gelv-samples`）：五个薄样例 `mail`、`form`、`editor`、`workspace`、`confirm`，只验证原语组合与 API 成立，不引入业务存储、网络或真实邮件协议。
- `gelv-devtools/`：独立于 UI 基座的开发工具包分组（例如 `p99`）。
- `assets/`：`assets/fonts` 存放随仓库打包的 OFL 字体家族（Inter、JetBrains Mono、Noto Sans SC、Noto Emoji、Noto Sans Math、Noto Sans Symbols 2 与 Twemoji Mozilla），`assets/icons` 存放 14 个受限 SVG 图标源与 `registry.json`。
- `scripts/dev/`：开发治理脚本。`check-docs.ps1` 交叉核对设计文档的 token key、根导出名、26 个内核组件，以及设计文档与入口、教程、过程记录中的本地链接、设计/教程/过程记录索引的覆盖和入口链接；`gelv-gate.ps1` 运行 fmt、clippy workspace、test workspace 与 deny 四项标准检查；`gelv-dev.ps1` 与 `gelv-cargo.ps1` 提供构建锁、合并锁 `git/integrate.lock`、日志捕获与包装执行；`gelv-logs.ps1` 查询运行日志；`gelv-common.ps1` 放共享函数。这些脚本执行标准 Cargo 命令，不用自写的构建逻辑替换它们。
- `docs/`：`docs/design/liyunian-gelv` 是格律设计文档系列；`docs/notes` 是过程记录（包括底座选择与擂台实测、组件 API 契约记录、运行时契约记录、各次核对与缺口清单）；`docs/roadmap.md` 与 `docs/todo.md` 记录开发顺序与当前行动。

工程基座的结构与验证层次（陈列室、确定性测试、截图与几何回归、语义快照、性能预算、API 封口守卫、组件完成定义）见 [engineering-foundation.md](engineering-foundation.md)；性能预算保存在 `gelv/ui/perf/baseline.json`，包含冻结的预算与硬约束。设计文档与公开名字的交叉核对由 `scripts/dev/check-docs.ps1` 执行：106 个必需 token key 以完整 key 出现，`gelv_ui` 与 `gelv_components` 的根导出名以反引号标识符出现，26 个内核组件在 [kernel-components.md](kernel-components.md) 有对应小节，设计文档与入口、教程、过程记录中的本地链接可解析，设计、教程、过程记录三个索引各自覆盖全部文档，根 `README.md` 与 `docs/README.md` 链接主要入口与路线图、待办。

## 7. 邮件正文

邮件正文是带历史包袱的 HTML/CSS，比普通控件更硬。Windows 上 GPUI 0.3.0 的 D3D11 渲染器忽略原生视图，平台后端没有原生视图挂载，GPUI 本身也不渲染 HTML，原生嵌入不成立。

v0 明确接受早期降级：邮件阅读器用格律自己的文本排版呈现纯文本与受限内容（段落、引用块、代码块、长 URL 折行；远端图片按 [image-assets.md](image-assets.md) 的边界由上层决定是否加载），不承诺渲染任意 HTML/CSS。富 HTML 的交互式渲染是上层独立的高风险子系统，放在业务期：可选路线是 WebView2 子窗口叠加（自管几何、DPI、层级、焦点与滚动，并处理它盖在 GPU 内容之上的浮层关系），或把 HTML 离屏渲染成位图/受限内容再显示（选区、链接、图片、无障碍与缩放重排都要另建）。这些路线不属于 v0 基座能力，也不作为进入组件层的前置条件；证据见[选型记录](../../notes/2026-12-26/2026-12-26-base-selection.md) §5.8。

## 8. 参考

数值表与组件设计由系列中的专门文档承载，入口见 [README.md](README.md)；底座选择与擂台证据、文档核对与缺口清单、组件 API 与运行时契约的核对记录都保存在 `docs/notes` 的过程记录中，对应的记录有 [选型记录](../../notes/2026-12-26/2026-12-26-base-selection.md)、[组件 API 契约记录](../../notes/2026-12-26/2026-12-26-component-api-contract.md)、[运行时契约记录](../../notes/2026-12-27/2026-12-27-element-runtime-contract.md)、[API 核对记录](../../notes/2026-12-27/2026-12-27-api-audit.md) 与 [文档守卫核对记录](../../notes/2026-12-27/2026-12-27-docs-guard.md)。
