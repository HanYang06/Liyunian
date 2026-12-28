# 格律 · 基座边界与优先级

相关文档：[ui-foundation.md](ui-foundation.md) · [component-api.md](component-api.md) · [engineering-foundation.md](engineering-foundation.md)

## 1. 判定标准

基座不是“第一版先凑合能跑的东西”，也不是“以后可能会用到的功能清单”。一个能力属于基座，当它至少满足下面一项设计性质：

1. **普遍依赖**：几乎所有界面都会用到；若不由基座提供，每个页面都会各自造一个，界面的一致性与可维护性随之分裂。
2. **契约性**：它的形状决定其余组件怎么写；晚于使用它的组件出现，就得回头修改所有已写组件。
3. **底座依赖**：它需要渲染器、事件、输入法、文本排版等底层能力的配合；基座不先设计，事后补不进去。
4. **一致性闸门**：它一旦被绕过，样式与交互的一致化就会漏；基座是让一致化可验证的位置。

反过来，能用基座已有原语拼出来、只服务一类页面、产品规则还没定的能力，属于上层的组件或业务，不进入基座。边界判断先看是否所有页面都会依赖、是否决定其他组件的形状、是否依赖底座机制、是否是一致性闸门，再看它是否只是一项未定形的产品能力。

## 2. 基座包含的能力

### 2.1 Token 与主题 runtime

Token 运行时是基座中不依赖任何 UI 框架的一层。`Token<T>` 是带期望类型的轻量句柄，`SourceToken` 是 KV 源的访问柄，KV adapter 把一种文件格式归一化为扁平键值，`TokenStore` 负责挂载、覆盖、索引、类型转换、缓存与预热，产出不可变的 `ThemeSnapshot`。主题语义层维护 106 个必需语义角色与 `Light`、`Dark`、`LightHigh`、`DarkHigh` 四个 `ThemeProfile`，检查角色一一对应、未登记角色、语义规则与对比度，并导出 token 清单。角色族覆盖颜色、间距、尺寸、圆角、线宽、透明度、动效时长与曲线、层级、断点、字体、排版与抬升。主题源是受限的 CSS 自定义属性方言；JSON 与 TOML 是适配器可读的兼容源格式。

页面拿不到裸样式入口，缺少设计值时补的是主题源里的角色与代码里的句柄，而不是页面里的魔法数字。缺失 key、格式错误、类型不符、复合字段错误与循环引用都在预热时报告，主题不进入半可用状态。切换主题是切换到另一份已预热快照，不设全局可变当前主题。统一 UI 缩放是系统 DPI 与应用缩放的乘积；逻辑单位到物理像素的换算、hairline 与亚像素取整归这一层。主题文件、adapter 与 store 的机制见 [tokens.md](tokens.md)，度量、缩放与 profile 见 [theme-metrics.md](theme-metrics.md)，颜色角色与状态层见 [color-surfaces.md](color-surfaces.md)，对象模型见 [ui-foundation.md](ui-foundation.md) §2。

### 2.2 度量、Box 模型、布局与响应式

统一盒模型按 content → padding → border 排列，外边距规则明确；不存在 CSS 的 margin collapse，布局优先用 gap；v0 没有负 margin 之类会搅乱布局的暗规则。尺寸模式是 Hug 内容、Fill 可用空间与 Fixed 固定：`SizeRule::{fixed(Token<Length>), fill(FillWeight), hug()}` 表达三种模式，`FillWeight` 是空间分配权重；min/max、grow/shrink、空间分配优先级由 `Box` 协议承载，`LeafMeasure` 是叶测量扩展点，文本测量参与布局。布局原语是 `HStack`、`VStack`、`Grid`、`Spacer`、`Adaptive`、`SplitPane`、滚动视口，以及低层带样式容器 `Frame`；gap、对齐、换行、基线对齐与约束传递、测量共用一套几何结果，滚动、裁剪、浮层避让与命中测试也使用同一套几何。基线对齐只在 `HStack` 成立，`VStack` 的基线对齐是静态诊断「VStack 不支持基线对齐（只有 HStack 支持）」。

响应式以容器或窗口可用空间为触发条件：`SizeClass` 与 `Adaptive` 的 Compact、Medium、Expanded 三套方案按 effective dp 的比较选择，断点来自 `layout.breakpoint.compact` 与 `layout.breakpoint.expanded`；`SplitPane` 可拖拽并复位。页面不手算像素，具体页面的适应性版式属于上层。基座不追求完整 CSS：没有按页面铺满的任意 absolute，没有 calc，也没有按控件树级联的样式继承。机制见 [box-model.md](box-model.md) 与 [layout-responsive.md](layout-responsive.md)。

### 2.3 排版与文本输入基础

文本样式角色（标题、小标题、正文、正文强、标签、说明、等宽）由 `type.*` token 定义字体族、字重、字号、行高与字距，`Text` 的语义构造器与 `TextRole`、`TextTone`、`TextAlign`、`TextWrap`、`TextOverflow` 表达角色、色调、对齐、换行、最大行数与溢出策略。字体目录以打包字体作为主字体，按脚本与字形覆盖在 `FontStack` 中分段选择；系统字体只作为最终缺字兜底。DirectWrite 承担字形塑形，ICU 分段提供断行边界，格律的排版层承担字体注册与家族/字重索引、运行计划、断行、测量、省略、最大行数、基线与光标命中。emoji 呈现序列整体路由到 `font.emoji`，无法绘制的彩色字形格式回退到可实际绘制的单色来源，任何 emoji 都不出现空白或缺字方框。

可编辑文本内核独立于具体控件：grapheme 边界、选区、编辑命令、撤销重做、事务、输入法组字与剪贴板语义由 `TextInputModel` 承担；`TextInputState` 是父层共享的单行/多行句柄，`TextInput` 是输入原语，文本输入接线留在 `gelv_ui` 的私有模块里。`TextField`、`TextArea` 与 `Select` 等输入组件共用这套内核与字段框架。富文本编辑、HTML 渲染与 Markdown 渲染不在基座，它们建立在文本内核之上。机制见 [typography.md](typography.md) 与 [text-input.md](text-input.md)。

### 2.4 颜色、表面与状态层

语义化颜色由 42 个 `color.*` 角色表达：背景（canvas、surface、subtle、raised、overlay、modal、scrim、disabled）、文本、边框、焦点环、强调、危险、警告、成功、信息、选区、共享状态层与阴影颜色。表面角色与抬升等级配对，暗色主题下也成立。状态约定覆盖 default 与 hover、pressed、focus-visible、disabled、selected、loading、invalid；状态值在 token 文件里：中性表面使用共享 `color.state.*`，强调与危险表面使用各自语义组的 hover/pressed 角色，disabled 使用 `color.bg.disabled` 与 `color.text.disabled`，不把整个控件乘以 opacity。交互状态机把输入事件映射到七种状态并立即成立，`StateLayer` 用标准过渡把状态权重过渡到绘制值，sRGB source-over 合成封在私有颜色层。焦点环与关键文本对比度纳入主题的对比度矩阵（`ContrastReport`）并可测。切换主题是切换已预热快照，不重启进程。机制见 [color-surfaces.md](color-surfaces.md) 与 [theme-metrics.md](theme-metrics.md)。

### 2.5 阴影与 Elevation 系统

阴影与表面层级同属基座：抬升使用四个语义等级 flat、raised、overlay、modal，不按组件随手写阴影；每个等级由复合 `Elevation` token 描述多层阴影的偏移、模糊（高斯 sigma）、扩展（正负 spread）、颜色，以及配对表面与可选边框。flat 的阴影层数为 0，raised、overlay、modal 至少 2 层；主题检查确认等级与 `color.bg.*` 的配对，`shadow[].color` 引用已登记的颜色角色，`type.*` 的 `font_family` 引用 `font.*` 角色。深度不只靠阴影：表面色调与细边线同时定义，暗色下不只依赖一团黑影分离层次。渲染契约要求圆角矩形阴影、裁剪与缩放下的稳定绘制；GPUI 0.3.0 的 `ContentMask` 只有矩形边界，圆角只属于背景、边框、阴影与自担圆角的内容，需要圆角的内层内容由内容自己按减去边框与内边距的内圆角绘制或裁剪。elevation 描述“看起来抬多高”，`layer.base`、`layer.popover`、`layer.modal`、`layer.toast` 决定“谁盖住谁”，两者分开。机制见 [elevation.md](elevation.md)。

### 2.6 焦点、键盘、交互与无障碍基础

交互基础提供悬停/按下/激活、指针捕获、命中测试、焦点可见性、Tab 顺序、焦点作用域与焦点归还：`FocusModel` 管理窗口级焦点顺序、roving 焦点、模态陷阱与归还回退；`KeyDispatcher` 按上下文分发快捷键；`PointerModel` 管理指针捕获与拖拽状态机；`RovingFocus` 配置 roving 容器。文本输入与中文输入法组字期间不抢键。`InteractionState` 是组件内容闭包看到的只读状态快照，`Pressable` 负责可激活语义与状态，`FocusScope` 负责 roving、焦点陷阱、组语义与焦点环 token。禁用、只读与加载使用统一约定：禁用和加载阻止激活，加载保持尺寸与焦点并暴露忙态。

无障碍语义从原语开始暴露：`semantics` 模块定义稳定节点 ID、闭集角色/状态/动作、关系、模态与 inert、动作分发与确定性快照；运行时把静态文本、标题、字段关系、文本输入值、图像与图标、集合、浮层可见性与 Toast 公告显式建成语义节点，再由私有适配层经 AccessKit 映射到 Windows UI Automation；Dialog 以带名称的顶层窗口语义暴露。真实 UIA/Narrator 与中文输入法属于里程碑的人工门禁，清单与记录在过程记录中维护。指针捕获与命中测试在基座；拖拽排序、跨面板拖放等交互模式在基座上组合。机制见 [focus-keyboard.md](focus-keyboard.md)、[accessibility.md](accessibility.md) 与 [component-runtime.md](component-runtime.md)。

### 2.7 浮层、锚定与层级

层级 token 与窗口级浮层宿主使浮层不被普通容器的裁剪与滚动截断。锚定定位、边界避让、翻转/平移与视口约束由 `place_overlay` 与 `OverlayPlacement` 的闭集表达；模态遮罩、焦点陷阱与归还、Esc 与点击外部关闭的边界约定、`DismissReason` 的关闭原因构成浮层协议。打开请求与关闭请求分别经 `on_open_change` 与 `on_dismiss` 上报，父层持有打开状态。浮层内容子树同样承载交互节点：`TextInput`、`ImageView`、`IconGlyph`、`ScrollArea`、`VirtualList`、`SplitPane` 与嵌套浮层进入焦点顺序、语义树、绘制与命中。`Popup`、`Modal`、`Tooltip` 与低层 `ToastHost` 是浮层原语，`Tooltip`、`Menu`、`Popover`、`Dialog`、`Select` 与 `Toast` 建立在这一层上。机制见 [overlays.md](overlays.md) 与 [toast.md](toast.md)。

### 2.8 滚动与虚拟化契约

滚动容器负责滚轮/触控板、键盘滚动、焦点自动最小滚入视野、滚动条外观与显隐、粘性标题的位置约定、滚动链策略与滚动锁定；`ScrollState` 记录偏移、目标偏移、滚动锁定与滚动条交互，`ScrollArea` 把滚动节点接入布局、输入、绘制与语义，`Role::ScrollView` 携带竖直范围与偏移。虚拟化契约由 `VirtualList<K, M>`、`VirtualListState<K>` 与 `VirtualItemHeight` 承载：稳定的 item key（`K: Clone + Eq + 'static`）、固定或估算的可变高度、滚动锚定、按键与下标定位、回收复用，以及焦点与选中状态在滚出屏幕再回来后保持；实现只创建可见范围与 overscan 附近的行，一万项列表每帧的工作量由可见行数决定。收件箱、聊天记录与项目列表都依赖这个契约，表格、时间线等复杂数据视图在它之上。机制见 [scrolling.md](scrolling.md)。

### 2.9 动效基础

`motion.duration.*` 与 `motion.easing.*` 定义时长与曲线角色；`TransitionRuntime` 使用注入的 `Clock`、主题 token 与 `StandardTransition` 目录推进过渡，支持中断重定向、完成事件拉取与 `ReducedMotion`；状态反馈、浮层开关、Toast 状态层、焦点切换与滚动条显隐共享标准过渡。需要持续动画的活动（`Activity`，如 `Spinner` 旋转与 `Progress` 不定段）才请求后续帧，空闲时不持续渲染；减少动态效果开启后动画退化为静态可辨状态，反馈仍然可辨。页面转场、编排与复杂弹簧动画属于动效之上的一层。机制见 [motion.md](motion.md)。

### 2.10 图像与图标资源管线

图像资源子系统把来源、解码、取消、缓存与拟合几何放在基座：`ImageSource` 是不透明的来源句柄，`ImageRuntime` 在 UI 线程之外的有界工作池中解码 PNG、JPEG、静态 WebP、GIF 首帧与受限静态 SVG 子集，按每窗口内存缓存与失败记录管理请求；请求合并与取消、`ImageState` 与 `fit_image` 拟合几何供图像原语与展示组件使用。图标管线以 14 个 v0 图标名的闭集 `Icon` 与 `IconSize` 为核心，几何在构建期从受限 SVG 源生成并校验，运行时矢量重画而不解析 SVG；`IconGlyph` 是低层图标原语。资源格式边界、错误占位与来源策略见 [image-assets.md](image-assets.md) 与 [icon-set.md](icon-set.md)。

### 2.11 内核组件

内核组件是基座的组件层：它们由原语与 token 构成，产品无关、跨页面复用，并覆盖各自适用的交互状态。展示组件是 `Text`、`Icon`、`Image`、`Surface`、`Divider`；操作组件是 `Button`、`IconButton`；输入组件是 `TextField`、`TextArea`、`Checkbox`、`RadioGroup`（含 `RadioOption`）、`Switch`、`Select`（含 `SelectOption`）；组织与集合组件是 `Tabs`、`ListRow`、`ScrollArea`、`VirtualList`、`SplitPane`；浮层与反馈组件是 `Tooltip`、`Menu`、`Popover`、`Dialog`、`Toast`、`Spinner`、`Progress`、`Badge`。低层原语（`Frame`、`ImageView`、`IconGlyph`、`Pressable`、`FocusScope`、`Popup`、`Modal`、低层 `Tooltip`/`ToastHost`）是组件构造面，页面通常使用内核组件与布局原语。组件的调用语法、错误与封口见 [component-api.md](component-api.md)，逐项规格见 [kernel-components.md](kernel-components.md)。大组件与复杂数据视图不进入内核。

### 2.12 工程基座

工程基座是让基座“按设计成立、改动后不退化”的开发期基础设施：陈列室 `gelv/gallery` 展示每个内核组件的变体、尺寸、状态、槽位、四个主题与 100/125/150/200% 缩放；`gelv/samples` 的五个薄样例（`mail`、`form`、`editor`、`workspace`、`confirm`）验证原语组合与 API 成立；真实窗口截图与几何基线、统一输入脚本、可注入时钟、语义树快照、对比度检查、性能基线与预算、API 封口守卫与文档交叉核对共同判断一个组件是否完成，它们不向应用用户展示功能。真实 UIA/Narrator 与中文输入法属于人工门禁，清单与记录在过程记录中维护。工程基座的结构与机制见 [engineering-foundation.md](engineering-foundation.md)。

### 2.13 底座与适配

基座运行在唯一的原生底座 GPUI 0.3.0 之上：窗口、GPU 绘制、平台文本系统、输入法与剪贴板接线、布局引擎的底层能力以及平台无障碍桥由底座承担。`gelv_ui` 的私有适配层 `adapter` 与 `contract` 封装这些能力，公开 API 只暴露平台无关的类型、token 句柄、已预热主题与测试环境。格律在底座之上建立 Box 协议、排版层、文本编辑内核、焦点与键盘、浮层宿主、滚动与虚拟化、动效运行时、语义树与全部内核组件。底座的能力边界、版本锁定与各项短板的应对见 [ui-foundation.md](ui-foundation.md) §5；底座选择与擂台证据是过程记录，见[选型记录](../../notes/2026-12-26/2026-12-26-base-selection.md)。

## 3. 不属于基座的部分

以下能力在基座之上或旁边生长，它们的规则属于产品、领域或独立高风险子系统：

- **复杂组件**：DataGrid/Table、Tree、Calendar、Kanban、Timeline、Chart、日期时间选择器、颜色选择器、命令面板、富文本与 Markdown 编辑器、代码与差异查看器、图片查看器、HTML 邮件阅读器。
- **交互模式**：拖拽排序、跨面板拖放、框选多选、复杂的批量操作模式。
- **高层表现**：页面转场、共享元素动画、弹簧编排、毛玻璃、复杂渐变、手绘插画、空状态插图。
- **产品外壳**：主导航、工作台布局、邮件列表与阅读页、想法卡、项目页、设置页的具体布局。
- **领域运行时**：存储、同步、邮件协议、OAuth、搜索、AI/Agent、脚本与插件系统。
- **平台能力**：多窗口、托盘、全局快捷键、系统通知、自动更新、自定义标题栏。
- **HTML 邮件正文渲染**：独立的高风险子系统，既不在基座内，也不塞进格律凑数；它需要单独验证，路线见 [ui-foundation.md](ui-foundation.md) §7。

这些能力并非永远不做；它们是格律之上或旁边的东西。基座让它们能做、能一致地做，不替它们提前写死。

## 4. 边界的设计后果

页面绕开 token 与基座原语写裸样式，会让同一个视觉决定出现第二处来源，主题切换、对比度检查与缩放换算随即失效；因此页面只能用语义角色与 token 句柄表达样式，原始样式入口不在公开面里。

页面需要某个基础能力时先写临时版本，这条临时路径会被后续页面继承，清理成本回流到每个调用点；基础能力缺口回到基座补，产品能力在基座上正经组合。逃生口只存在于陈列室与实验分支，不进入发布页面，否则公开面会在不被注意的地方扩大。

token、elevation 与 z 层的值不散落在组件里，组件只选语义角色；值一旦散落，主题、对比度与缩放检查就失去单一来源。缺失的基础能力也不被包装成“第一版已经够用”的托管对象，可验证的一致性才是验收标准。

## 5. 优先级：依赖深度先于功能热度

基座的优先级由依赖深度与返工代价决定，而不由功能的热度决定。Token 核不依赖 UI 底座，也不依赖任何页面，独立成层；度量与 Box 模型、排版与文本输入、颜色与状态层、焦点与键盘、elevation、浮层与层级、滚动与虚拟化、动效、语义树属于契约层，它们的形状决定其余组件怎么写，所以位于内核组件与页面之前；内核组件、陈列室与测试基座建立在这些契约之上；业务页面只在基座上组合。

这层依赖顺序同时给出两种扩展节奏：原语、布局、状态、焦点、elevation 这类“绕不开”的契约先立，具体修饰词与变体则随真实组件需要在闭集内生长。两者不矛盾，因为它们处于不同层。具体的开发顺序与行动记录在 [路线图](../../roadmap.md) 与 [todo.md](../../todo.md)；底座选择与擂台实测、文档核对与缺口清单是过程记录，分别见[选型记录](../../notes/2026-12-26/2026-12-26-base-selection.md)、[文档守卫核对记录](../../notes/2026-12-27/2026-12-27-docs-guard.md) 与 [API 核对记录](../../notes/2026-12-27/2026-12-27-api-audit.md)。
