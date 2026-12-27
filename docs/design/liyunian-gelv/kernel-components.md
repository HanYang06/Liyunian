# 内核组件

内核组件是格律公开的基本组件词汇。它们由原语和 token 构成，产品无关，跨页面复用；页面只用它们与布局原语组合出具体界面。不属于内核组件的是邮件列表与阅读器、项目看板、时间线、命令面板、日历、数据表格、富文本编辑器、图表、设置页布局等产品组件或上层组合。

这套封闭集合由 26 个组件构成：`Text`、`Icon`、`Image`、`Surface`、`Divider`、`Button`、`IconButton`、`TextField`、`TextArea`、`Checkbox`、`RadioGroup`、`Switch`、`Select`、`Tabs`、`ListRow`、`ScrollArea`、`VirtualList`、`SplitPane`、`Tooltip`、`Menu`、`Popover`、`Dialog`、`Toast`、`Spinner`、`Progress`、`Badge`。页面不自造与它们重复的基础控件；新增内核组件同时进入组件 API 契约、实现与这组描述。各组件依赖的深层机制在 [typography.md](typography.md)、[field-framework.md](field-framework.md)、[radio-group.md](radio-group.md)、[listbox.md](listbox.md)、[scrolling.md](scrolling.md)、[overlays.md](overlays.md)、[toast.md](toast.md)、[layout-responsive.md](layout-responsive.md)、[image-assets.md](image-assets.md)、[icon-set.md](icon-set.md) 与 [component-api.md](component-api.md) 中展开；这里描述组件作为内核词汇的完整规格与共同约束。

## 1. 共同契约

### 1.1 组件形态与公开入口

所有内核组件最终都成为 `Element<M>`，与布局原语和自定义元素拼成一棵不可变的元素树。组件 crate `gelv_components` 是页面使用组件与组件级原语的统一入口：它在根上导出 26 个组件及共享类型（`ControlSize`、`IconName`、`IconSize`、`TextRole`、`TextTone`、`TextAlign`、`TextWrap`、`TextOverflow`、`ImageSource`、`ImageFit`、`RadioOption`、`RadioGroupDirection`、`TextAreaHeight`、`SelectOption`、`TabItem`、`DialogSize`、`MenuItem`、`MenuEntry`、`StatusTone`、`ToastTone`、`ToastHostState`、`ToastId`、`ToastEndReason`、`DismissReason`、`OverlayPlacement`、`OverlaySide`、`OverlayAlign`、`VirtualItemHeight`、`VirtualListState`、`ScrollState`、`ScrollAxis`、`ScrollBarVisibility`、`ScrollAlign`、`SplitState`、`SplitRatio`、`SplitDirection`），并重导出 `gelv_ui` 的页面可用原语与值类型（`tokens`、`box_model`、`Element`、`AccessibleName`、`UiError`、`Box`、`SizeRule`、`Text` 家族、`HStack`/`VStack`/`Grid`/`GridTrack`/`Spacer`/`Adaptive`、`ScrollArea`、`VirtualList`、`SplitPane`、`TextInputState` 与浮层共享类型）。`Frame`（从 `gelv_components` 根重导出属于已知缺口，见 [docs/todo.md](../../todo.md)）、`ViewHost`、`MessageSender`、`ViewSession`、`Pressable`/`FocusScope`、`RovingFocus` 等交互与焦点原语、`semantics`、测试用的 `testing`、`image` 解码模块等页面级或运行时原语仍以 `gelv_ui` 的公开路径提供，`gelv_components` 不重导出 `Frame`、`Popup`、`Modal`、低层 `gelv_ui::overlays::Tooltip` 与 `gelv_ui::overlays::ToastHost`：浮层原语与组件同名，组件 crate 以 `gelv_components::Tooltip`、`gelv_components::Popover`、`gelv_components::Menu`、`gelv_components::Dialog`、`gelv_components::ToastHost` 作为页面使用的名字。

组件名对应组件类型的公开构造入口，名称与根导出保持一致；`Text`、`ScrollArea`、`VirtualList`、`SplitPane` 与多个布局、文字、布局值类型直接重导出 `gelv_ui` 中的同一类型，组件 crate 不定义第二套原语或节点种类。组件的公开形状遵循 [component-api.md](component-api.md)：构造函数说明“它是什么”（变体与必需内容），链式方法说明“怎样”和“发生什么”（尺寸、状态、槽位、事件），可选槽位表达“里面有什么”。变体、尺寸、语义状态与对齐使用闭枚举与语义构造器；颜色只通过 `TextTone` 等语义 tone 或 token 句柄进入组件，尺寸只通过 `SizeRule`、长度 token 或 `ControlSize` 进入，页面无法传入裸颜色、裸字号、裸宽度、裸间距、裸圆角、裸阴影或字体族。`Progress::value(f64)` 是签名白名单显式豁免的归一化进度数据，因为进度值域是数据语义而不是样式量；其余数值参数都是计数（如行数）或闭集尺寸档。

组件只实现或转发 `Into<Element<M>>`，因为组件类型与 `Element` 分属两个 crate，孤儿规则不允许为所有组件实现 `From`；`gelv_ui` 中的 `Text`、`Box`、`VirtualList` 等类型另外实现 `From`。`Element<M>` 实现 `Clone`，克隆共享同一份不可变节点而不是深拷贝；运行时身份按元素访问路径、显式句柄或稳定 key 推导，不按节点指针推导。这样组件可以把槽位元素捕获进按交互状态重复求值的内容闭包，同时不改变同一节点的运行时身份。

公开 API 面被守卫冻结：`gelv_components` 的根导出为 80 个名字，全部模块保持私有，只经根 `pub use` 暴露；`api_surface` 守卫保存导出快照、`PUBLIC_FILES`（26 个公开源文件）与 `STYLE_SURFACE_FILES`（22 个样式面文件），禁止 `gpui`/`gpui_platform` 等底座标识符进入组件源码，签名中只允许 token 句柄、闭集、结构布尔、文本内容与子 `Element`；组件 crate 不依赖 `gpui`。trybuild 编译失败样例拒绝裸颜色、裸尺寸、裸间距、裸圆角、字符串 tone 与缺失的图标按钮名称，编译通过样例覆盖各组件的公开调用形状（`VirtualList<K, M>` 的 pass 样例尚缺，已登记在 [docs/todo.md](../../todo.md) 的已知缺口）。

### 1.2 尺寸、布局与字段框架

控件尺寸使用 `ControlSize`：`Sm`、`Md`、`Lg` 分别映射 `size.control.sm`、`size.control.md`、`size.control.lg`（初值 28/32/40dp），并唯一决定图标槽 `size.icon.sm`、`size.icon.md`、`size.icon.lg`（初值 16/20/24dp）；`ControlSize::ALL` 按从小到大列出三档。`IconSize` 使用同一组 `size.icon.*` token。任何可点击目标的命中区不小于 `size.hit.min`（初值 24dp），视觉图形可以更小，命中区不能更小；`IconButton` 在 Hug 时是边长为控件高度（且声明最小宽高为 `size.hit.min`）的正方形，复选框、单选项与开关的命中带高度不小于 `size.control.*`，字段标签点击区域不进入 Tab 顺序。

组件不自带未登记的固定宽度。输入字段、`Select`、`Tabs`、`ScrollArea`、`VirtualList` 与 `SplitPane` 的默认宽度为 `Fill(1)`，`Button` 默认 Hug，`Surface` 与 `Image` 默认 Hug，`IconButton` 默认 Hug（正方形），`Dialog` 的宽度由 `DialogSize` 的三/四/五格 `space.10` 决定。高度与内边距同样来自 token：按钮高度取控件尺寸档、水平内边距 `space.4`、图标与文字间距 `space.2`、圆角 `radius.3`；字段控件高度取控件尺寸档，水平内边距随档位取 `space.2`/`space.3`/`space.4`，圆角 `radius.3`；焦点环圆角与控件圆角同源（按钮、`Select` 触发控件、复选、单选、开关、标签页等为 `radius.3`，列表行、选项行与菜单项按各自的 `focus_radius`）；`TextField`/`TextArea` 的文本输入只有光标与选区、不绘制控件焦点环（见 [docs/todo.md](../../todo.md) 的已知缺口）。

输入字段（`TextField`、`TextArea`、`Select`、`RadioGroup`）共用字段框架。字段根是宽 Fill、结构为纵向 `VStack`、间距 `space.2` 并开启语义作用域的容器，自上而下是可选标签行、控件、消息区。标签是 `Text::label` 并带相对语义 id `label`，必填时标签后跟一个 4dp 圆点（`danger.default`，禁用时为 `border.subtle`），圆点不进入可访问名称或文本语义；标签行按组件把点击委托为无角色 `Pressable`：`TextField`/`TextArea` 经 `focus_text_input` 把焦点交给绑定输入，`Select` 经 `focus_next(true)` 把焦点移到同一容器内之后的启用可聚焦控件（触发控件）而不打开列表，`RadioGroup` 不委托；这些标签按压件设 `focusable(false)`，不进 Tab 顺序、不建语义节点、不产生消息。消息区常驻，最小高度为 `type.caption` 一行（由 `Text::caption(" ")` 占据一行行高；`Text` 空串高度为 0）；有错误时错误取代说明，错误清除后说明回到原位，错误与说明都按字段宽度换行且不截断。

字段的无效状态由非空的 `error` 文本触发（`None`、空串与仅空白都规范化为无错误），错误同时出现在消息区并成为控件 `invalid` 状态与错误描述关系的来源；禁用字段抑制错误（不显示错误行、不暴露 `invalid`，说明回到消息区）。错误行由装饰性 `IconGlyph::Error`（`IconSize::Sm`、`TextTone::Danger`）与 `Text::caption` danger 文本组成，错误文本带 `semantic_id("error")` 与 `semantic_live(Polite)`；说明行是 `Text::caption` secondary 文本，带 `semantic_id("description")`。字段控件的外框在禁用时取 `bg.disabled`/`border.subtle`，无效时取 `bg.surface`/`danger.default`，常规时取 `bg.surface`/`border.default`；校验状态只改变颜色、错误行与语义，不加粗边框、不改变内边距或控件几何。

可访问名称来自标签或显式 `AccessibleName`。`AccessibleName::new` 拒绝空串或仅空白并返回消息「可访问名称不能为空或仅空白」的 `UiError`，字面量 `From<&str>`/`From<String>` 在同样输入上 panic；`IconButton`、`Icon` 的信息性用法、`Image` 的 alt、`Spinner`、`Progress`、`SplitPane` 的分隔条名与 `Tabs::label` 使用 `AccessibleName`。`TextField`/`TextArea` 把标签写入 `TextInput::name(label)`，`show_label(true)` 时同时挂 `labelled_by("label")`，`show_label(false)` 时省略标签节点与关系但名称仍保留；placeholder 只是输入格式提示，从不充当名称或描述。字段消息区中当前呈现的说明或错误（不是被让位的那一个）作为控件的描述或错误关系。

### 1.3 状态、事件与激活

父层持有业务状态：`value`/`selected`、`disabled`、`loading`、`error`/`invalid`、`open`、`checked`、`readOnly` 等都由页面在下一次渲染传入，组件不自行修改业务状态、不清除错误、不执行异步。组件保留的只是短暂表现状态（悬停、按下、焦点可见、活动项）和显式交互句柄：`TextInputState` 承载编辑缓冲与撤销历史，`ScrollState` 承载视口/内容/偏移/滚动条状态，`SplitState` 携带初始比例、当前比例与第一窗格尺寸锚点，`VirtualListState` 承载虚拟化内核的滚动与活动/选中键，`ToastHostState` 承载 Toast 投递队列。交互组件通过 `Pressable` 的内容闭包按 `InteractionState` 重新求值视觉子树，状态变化不调用页面的 `view`/`update`。

交互组件覆盖其适用状态：default、hover、pressed、focus-visible、disabled、selected、loading、invalid。状态语义立即成立，颜色变化按 `motion.md` 的标准过渡（hover、pressed、selected、disabled 使用 fast 加 standard；焦点环即时；减少动态效果下立即跳到目标）。`loading` 阻止新的按下与激活、清除按下状态，但保持焦点、焦点环与悬停状态，并在语义节点暴露 `busy`；`disabled` 让目标不再是合法的焦点与 Tab 停靠点，清除悬停/按下/焦点可见状态，不产生事件；`invalid` 只作为属性与视觉/语义状态，不拦截交互，也不改变几何。

有底色的控件由运行时状态层按权重叠画状态颜色：中性表面（`bg.surface` 等）用共享 `color.state.hover`/`pressed`/`selected`/`disabled`，强调表面（`accent.default`）用 `accent.hover`/`accent.pressed` 并按权重混到 `bg.disabled`，危险表面（`danger.default`）用 `danger.hover`/`danger.pressed` 与 `bg.disabled`；叠层顺序为 selected → hover → pressed → disabled，按下时悬停层随按下升起而淡出（pressed 覆盖 hover），焦点环独立于背景层并由窗口级焦点层即时绘制，不被 hover/pressed 覆盖。内容闭包只选基础表面与语义 tone 的控件（`Button` 的 primary/danger/secondary、交互式 `ListRow`）使用运行时状态层；没有基础表面的控件（`quiet` 按钮、复选框、单选项、开关、标签页、列表选项与菜单项）在内容闭包里直接按 `InteractionState` 选择 `state.*` 或语义组 hover/pressed token，运行时不重复叠层；禁用不做整控件透明度，前景变为 `text.disabled`。

激活由 `Pressable` 统一处理：指针在命中区内按下显示 pressed，在命中区内释放激活一次，按下后拖出或在外释放取消且拖回不恢复；键盘激活键按语义角色决定——`Button` 与 `ComboBox` 的 Enter 立即激活、Space 在内部释放时激活，`CheckBox`/`Switch`/`RadioButton` 由 Space 激活，`ListItem`/`MenuItem`/`ListBoxOption` 由 Enter 或 Space 激活。`disabled` 或 `loading` 下激活被拒绝且不产生消息；一次激活只产生一条消息，`on_press` 与 `on_press_with` 共享同一激活槽位、后设置者生效，`on_press_with` 只在激活被接受时同步调用一次，用于在返回消息前写入交互句柄。焦点可见来自键盘或辅助技术来源；指针聚焦不显示焦点环但保持逻辑焦点。

事件按动作命名：`on_press`、`on_change`、`on_submit`、`on_select`、`on_open_change`、`on_dismiss`、`on_remove`、`on_resize`、`on_reset`、`on_scroll`、`on_load`、`on_error`、`on_focus`、`on_blur`。消息类型是页面的 `M`，组件发送类型化消息而不执行异步业务；回调闭包 `Fn(...) -> M` 在构造时捕获，值映射只在同一事件内读取当前父层属性。浮层的打开请求只走 `on_open_change(true)` 或触发者自己的 `on_press`；关闭请求遵循同一协议：设置了 `on_dismiss` 时只发 `on_dismiss(reason)`（`DismissReason` 的六个变体是 `Escape`、`OutsidePress`、`TriggerActivated`、`AnchorLost`、`CloseButton`、`Programmatic`），否则发 `on_open_change(false)`。父层始终持有并写回 `open`，组件不偷偷改业务状态；关闭后的焦点归还与下一个焦点目标由浮层运行时按协议处理。

### 1.4 语义、无障碍与浮层约定

语义树是平台无关的闭集模型，由运行时从已挂载元素上的语义属性、交互原语与最终布局几何构建，再经适配层映射到 AccessKit/UIA。静态 `Text` 显式建立 `Role::Heading`（仅 `TextRole::Heading`）或 `Role::Text` 节点，名称是文本内容，空或仅空白的文本不建节点；交互原语 `Pressable` 按声明的角色建节点（`Button`、`CheckBox`、`Switch`、`RadioButton`、`RadioGroup`、`ComboBox`、`Tab`、`TabList`、`TabPanel`、`ListItem`、`ListBox`、`ListBoxOption`、`MenuItem`、`Menu`、`Progress`、`Dialog`、`Pane` 等）；`FocusScope` 承担组语义、roving 与模态陷阱。名称来自可见文本或显式名称；装饰性图标与装饰性分隔不建节点，信息性图标与信息性图像暴露 `Role::Image` 与显式名称，名称不从图标登记名或文件名推断。

语义状态与动作跟视觉状态同源：`disabled`、`invalid`、`busy`（`loading`）、`required`、`read_only`、`checked`（含 `Mixed`）、`selected`、`expanded`、`modal` 都按控件属性写入节点；`checked` 对复选框、开关与单选项总是暴露（默认 `Off`），`selected` 对列表项、标签与选项总是暴露；动作按角色与状态过滤，禁用或加载中的激活被语义层拒绝。`Role::allows` 决定每个角色允许的动作表：`Button` 为 Invoke（显式 checked 时加 Toggle）与 Focus，`ComboBox` 为 Expand/Collapse/Focus，`Dialog` 为 Dismiss，`Separator` 的动作表为空（不能聚焦），`Progress` 与 `Text`/`Image` 没有动作。静态文本不自动合并或重排；阅读顺序由元素声明与语义遍历顺序决定。

集合与范围通过语义附加信息表达：列表、菜单、标签栏、单选组与选项列表在容器节点写 `Collection::container(total)`，各项写 `Collection::item(total, index)`（总数是逻辑项数，虚拟化只实现部分项时总数与序号不丢）；`Progress` 写归一化值域 `RangeValue`（min 0、max 1、now 为值；不确定态用 `RangeValue::indeterminate`），`Spinner` 写 `range = indeterminate(0, 1)` 与 `busy`；滚动区域在 `Role::ScrollView` 节点上写竖直范围与当前偏移（最小 0、最大最大偏移、当前偏移），水平轴不建模（AccessKit 侧写 0 范围表示不可横向滚动）。字段错误是字段内唯一的 polite live 播报者；Toast 首次进入可见堆叠时以 `Role::Text` 节点与 `states.live` 播报（info/success/warning 为 Polite，danger 为 Assertive），同一消息保留最近一批，重显、暂停与移除不重复播报。

浮层由页面在触发者激活时写回 `open` 驱动，浮层原语与组件只报告关闭请求。非模态浮层（`Popover`、`Menu`、`Select` 的列表）没有遮罩与焦点陷阱，`focus_content(true)` 把初始焦点移入内容（`Menu` 与 `Select` 总是如此，`Popover` 默认不移入）；`Modal` 有遮罩、背景 inert、焦点陷阱与初始焦点，关闭后焦点归还打开者，`Tab`/`Shift+Tab` 在模态内循环。打开、关闭的视觉过渡只影响绘制与操作状态：进入 Closing 后内容不再接受指针与键盘激活，退场结束才从宿主、焦点与语义树移除；同一关闭请求只发一条消息。`Popup` 的触发者由运行时语义构建注入 `expanded`（按 `open` 且内容可见）与 `controls`（指向内容根的非静态文本语义节点，如 `Menu` 的 `semantic_id("menu")`、`Select` 的 `ListBox` 或 `Popover` 的 `Pane` 内容根）；闭合或内容隐藏时省略关系。`Tooltip` 不建可聚焦节点，文本并入触发者首个语义节点的 `description`（触发者已有描述时以「；」合并）。浮层内容支持常见节点：`Box`、`Text`、布局原语（含 `Frame`、`Adaptive`、`SplitPane`）、`Pressable`、`FocusScope`、语义包装、`TextInput`、`ImageView`/`Image`、`IconGlyph`、`ScrollArea`、`VirtualList` 与嵌套浮层；内容内焦点目标带浮层作用域并参与模态陷阱的 Tab 循环，内容内滚动、焦点最小滚入与几何读回走同一套布局/滚动管线。

### 1.5 诊断与作者错误

组件的静态诊断通过 `Element::diagnostic` 返回只携带一条可读中文消息的元素，`Element::validate()` 按前序深度优先（节点自身先于按声明顺序的子节点）返回第一条诊断；空或纯空白诊断仍算一条诊断，并以「元素校验失败：诊断消息为空」兜底。作者错误在组件构造时返回诊断元素而不是 panic，只有名称构造器（`AccessibleName` 的字面量 `From`）与 `SemanticId` 的字面量入口在非法输入上按 `track_caller` panic；动态文本走 `new` 拿到可读 `UiError`。运行时错误（例如布局、滚动、虚拟列表重复 key、`SplitPane` 溢出、语义构建校验、文本输入双绑定）以可读 `UiError` 结束挂载或挂载帧，不静默失败。`Toast` 不是元素节点，其空消息与空动作标签由 `Toast::validate()` 单独校验，不进入 `Element::validate()`。每个组件的精确诊断文本与顺序在下文各节列出。

## 2. 展示组件

### Text

`Text` 展示静态纯文本，由排版层排版；`gelv_components::Text` 原样重导出 `gelv_ui::Text`，是同一类型。构造器 `Text::heading`、`title`、`body`、`bodystrong`、`label`、`caption`、`code` 接收 `impl Into<String>`，分别对应 `type.heading`、`type.title`、`type.body`、`type.bodystrong`、`type.label`、`type.caption`、`type.code` 七个排版角色。默认 tone 为 `Primary`、对齐 `Start`、换行 `Word`、无行数上限、溢出 `Clip`。可调项只有语义 tone、对齐、换行、行数上限与溢出策略：`tone(TextTone)` 在 `Primary`、`Secondary`、`Muted`、`Disabled`、`Inverse`、`OnAccent`、`Danger` 中选择并映射到对应的 `color.text.*` token；`align(TextAlign)` 取 `Start`/`Center`/`End`；`wrap(TextWrap)` 取 `NoWrap`/`Word`/`Anywhere`（`NoWrap` 视为单行标签并不保留换行符，`Word`/`Anywhere` 保留硬换行）；`overflow(TextOverflow)` 取 `Clip`/`Ellipsis`；`max_lines(usize)` 限制行数。`max_lines(0)` 是作者错误：经 `Element::validate()` 报 `Text 的 max_lines 必须 ≥ 1`，而直接排版对 0 按 1 行夹取，不让非法值进入行截断算法。字体族、字号、字重、字距与颜色由主题 token 解析，组件不接受裸值。

`Text` 没有事件、不可聚焦、不接受编辑输入；需要可编辑使用 `TextField`/`TextArea`，需要可点击使用 `Button`/`IconButton` 或带 `on_press` 的行。作为 `ViewHost` 根时适配层按视口宽度排版与绘制；作为布局叶时运行时用 `TextMeasure` 排版并记录换行上界，绘制使用同一上界与 `f64` 应用缩放重新排版，保证测量与绘制一致（见 [typography.md](typography.md)）。空串的排版高度为 0，字段消息区用 `Text::caption(" ")` 预留一行高度。

无障碍语义方面，静态文本由运行时显式建立节点，因为绘制文字不会被底座自动暴露：`TextRole::Heading` 建 `Role::Heading`，其余角色建 `Role::Text`，名称是文本内容；空或仅空白文本不建节点。`Text` 原语不提供装饰性隐藏，需要装饰性隐藏的文字由组件不上语义节点或使用装饰图标；tone 不改变语义角色，`Disabled` tone 不能替代真正禁用的控件。需要富文本、行内链接或图标混排时由布局组合或上层产品组件表达，`Text` 只承载单一样式的纯文本。

### Icon

`Icon` 展示闭集矢量图标。`IconName` 是 `gelv_ui::Icon` 的别名，包含 14 个按登记表顺序排列的变体：`Check`、`Minus`、`Close`、`Search`、`Plus`、`MoreHorizontal`、`ChevronDown`、`ChevronUp`、`ChevronLeft`、`ChevronRight`、`Info`、`Success`、`Warning`、`Error`，`name()` 返回对应的连字符名字（如 `more-horizontal`）。组件 `Icon` 非泛型，提供 `Icon::Close` 等 14 个关联常量（类型为 `IconName`），`Icon::new(IconName)` 默认 `IconSize::Md`、`TextTone::Primary` 与装饰性；链式 `.size(IconSize)` 只接三档图标尺寸，`.tone(TextTone)` 只接语义 tone，`.accessible_name(impl Into<AccessibleName>)` 把图标变为信息性；`.into()` 对任意 `M` 展开为低层 `gelv_ui::icons::IconGlyph`，透传图标、尺寸、tone 与名称/装饰性，不建按钮或事件。

图标默认装饰性，对辅助技术隐藏；调用 `accessible_name` 后成为信息性图标（`Role::Image` 与显式名称，无动作、不可聚焦，bounds 取布局后的 border box）。图标登记名不会自动成为可访问名称。`IconGlyph::decorative(false)` 而未提供名称是静态诊断 `IconGlyph 声明为信息性图标，必须提供可访问名称（accessible_name）`；`Icon::accessible_name` 同时把装饰性置为 false。可点击图标只使用 `IconButton`，图标本身不是按钮；按钮、选项卡与菜单里的前置图标由控件按装饰性创建，颜色随控件状态。

图标绘制在统一的 24 单位网格上：内容区落在 2 到 22 单位之间、主描边宽 2 单位（居中于路径，圆头端点、圆角连接）、光学中心位于画布中心；各尺寸档按比例缩放同一矢量，不单独重画，不接收像素值，也不接受 SVG、路径数据、图片或运行时注册的新图标。图标颜色只来自 `TextTone`，随主题与控件状态改变；emoji 不作为系统图标使用，图标集是独立于图像资源管线的闭集（见 [icon-set.md](icon-set.md)）。信息性图标的语义由运行时读取图标节点的非装饰性与名称后建立，装饰性图标不产生语义节点。

### Image

`Image<M>` 显示位图或矢量图像，支持头像、插图与附件预览等。它是 `gelv_ui::image::ImageView<M>` 的一对一转发并重导出 `ImageSource`、`ImageFit`。构造入口二选一：`Image::new(source, alt: impl Into<AccessibleName>)` 创建信息性图像，alt 以非空为条件（空或仅空白的字面量按 `AccessibleName` 规则在构造处 panic，动态文本先用 `AccessibleName::new` 拿可读 `UiError`）；`Image::decorative(source)` 创建装饰性图像，不接收 alt。默认适合模式 `Cover`、圆角 `radius.3`、宽高 `Hug`；可调 `.fit(ImageFit)`（`Cover`/`Contain`/`Original`）、`.radius(Token<Length>)`、`.width(SizeRule)`/`.height(SizeRule)`、`.on_load(M)`/`.on_error(M)`。单侧 `Fixed` 或 `Fill`、另一侧 `Hug` 时，Hug 一侧按固有纵横比补齐。

布局盒子先于像素确定：来源句柄携带稳定 id、版本、可选固有逻辑尺寸与密度变体；盒子的每轴尺寸来自显式规则、来源逻辑尺寸或缓存元数据，无法确定时在 lowering/根挂载期返回可读 `UiError`「Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源」。盒子在 empty、loading、loaded、error 与来源切换之间保持不变，解码结果永不撑开布局，单侧 `Fixed`/`Fill` 与 `Hug` 纵横比补齐都基于同一份固有尺寸。

图像状态是 empty、loading、loaded、error，不适用 hover、pressed、focus-visible、selected 或 disabled：`Image` 不可聚焦、不进入 Tab 顺序、不接收激活、没有悬停或按压反馈，放在按钮或列表行内时交互状态属于外层控件。empty 表示没有来源，保留声明的盒子但不画占位也不建语义节点；`Image` 组件不提供空来源构造器，业务回退（如头像首字母）由上层在盒内组合。loading 在像素未就绪时绘制 `bg.subtle` 中性占位表面，不猜测内容、不加位移、闪烁或渐变动画；缓存命中或足够快的解码可以直接从 empty 到 loaded。loaded 按适合模式绘制：`Cover` 填满盒子并裁剪超出部分，`Contain` 完整放入并居中，`Original` 在 `Contain` 的基础上不放大超过固有尺寸；圆角同时裁剪图像内容与占位表面，图像像素不随主题改变。error 在同一盒子内绘制失败占位：表面为 `bg.subtle` 加 1dp `danger.default` 边框，盒内叠加 `error` 图标（`danger.default`）与空间允许时的「无法加载图片」短文案；短边小于 `space.4`（12dp）不画图标与文案，否则内边距取 `space.3`（短边不足图标与两倍内边距时取 `space.2`），图标边长取 `size.icon.md` 与「短边减两倍内边距」的较小值、小于 `space.3` 时不画图标；宽不小于 `space.10`（96dp）且高不小于 `space.8`（48dp）时显示短文案（`Text::caption`、`TextTone::Primary`，图标在上、文案在下），否则只保留居中图标；所有 chrome 都在既有盒子内，盒子尺寸与相邻布局不变。错误占位 chrome 由 `ViewHost` 适配层绘制（独立图像脚本根路径只画表面与边框）。

解码在 UI 线程之外异步进行：请求按来源标识与版本、目标像素尺寸/密度与选项合并去重，同窗口相同键共享结果并引用计数；卸载、来源切换、虚拟化回收或隐藏时取消，取消尽力而为，但旧来源的像素与回调绝不落到新状态；每个来源请求至多交付一次 `on_load` 或 `on_error`（缓存命中直接 loaded 也交付一次，重建或普通重渲染不重复），来源切换立即回到 loading 且旧事件不交付。失败按来源标识记录，同一坏来源不反复解码，换成新来源标识或宿主清理失败记录后才重新请求；不自动重试、不联网、不访问文件，远程获取与缓存策略属于上层；主题切换只影响占位表面、错误边框与文字颜色，不重新解码。光栅支持 PNG、JPEG、静态 WebP 与 GIF 首帧，矢量支持受限的静态 SVG 子集；不支持的格式与违规来源进入 error。

无障碍上，信息性图像在 loading、loaded 与 error 全部状态保留 `Role::Image` 与 alt 名称，装饰性图像在所有状态从语义树隐藏（包括占位与错误占位）；加载与失败不触发 live 播报、不建 live 区域，加载失败不把名称替换成错误文案。失败状态的语义节点带非 live 的可读描述「无法加载图片」（由运行时按失败来源集合写入，失败清除后描述消失），错误图标对辅助技术隐藏、错误文案使用 `Text::caption` 与 `TextTone::Primary` 满足对比度。图像不提供点击动作或快捷键，打开附件等动作由外层按钮或列表行承载，alt 不替代外层动作名称。

### Surface

`Surface<M>` 是统一背景、边界、圆角与抬升的容器，是所有面板、卡片与浮层表面的基础。构造器 `Surface::flat()`、`raised()`、`overlay()`、`modal()` 只选择语义抬升等级（`elevation.flat`、`elevation.raised`、`elevation.overlay`、`elevation.modal`），配对表面、可选边界与外阴影由 `Box::elevation` 从主题解析，组件不单独拼背景色与阴影。链式 `.padding(Token<Length>)` 设置四边等宽内边距（默认无），`.clip(bool)` 控制是否矩形裁剪到 padding box（默认 false，圆角内内容自担内圆角），`.width(SizeRule)`/`.height(SizeRule)` 默认 Hug，`.child(impl Into<Element<M>>)` 可累加多个子项，未设子项时是合法空表面。

`Surface` 展开为纵向 `Frame`，没有交互事件、不可点击、不可聚焦，也没有独立语义角色；它作为容器被语义构建透明穿过，带语义标题的组合由上层声明为组或其它角色。需要点击的卡片由上层在 `Surface` 内组合 `Pressable`/`Button` 或交互元素，`Surface` 不因有背景就成为按钮。

### Divider

`Divider` 分隔视觉区域，构造器 `horizontal()`（默认）与 `vertical()`，链式 `.inset(Token<Length>)` 设置两端内缩，`.decorative(bool)` 默认 false。水平分隔线沿宽度 `Fill(1)`、高为 `border.1`（1dp）；垂直分隔线高为 `Fill(1)`、宽为 `border.1`；线色取 `border.default`。`inset` 是水平线的左右或垂直线的上下外边距，另一轴为 `space.0`。

默认（`decorative(false)`）时，线盒外包一层只声明 `Role::Separator` 的 `FocusScope` 语义载体，不参与焦点顺序、动作表为空、可匿名；`decorative(true)` 时直接输出线盒，不建语义节点。分隔线不可聚焦、不承载文字，不能单独承载需要阅读的信息；带名称的分隔条由 `SplitPane` 的 `divider_name` 提供，`Divider` 自身不接收名称参数。

## 3. 操作组件

### Button

`Button<M>` 触发一次动作。构造器 `Button::primary`、`secondary`、`quiet`、`danger` 接收标签文本 `impl Into<String>`；链式 `.size(ControlSize)` 默认 `Md`，`.disabled(bool)`/`.loading(bool)` 默认 false，`.leading_icon(IconName)`/`.trailing_icon(IconName)`，`.width(SizeRule)` 默认 Hug，`.on_press(M)` 可选。`on_press` 未设置时按钮仍可按压与聚焦，但激活不产生消息。空或仅空白标签是静态诊断 `Button 标签不能为空（可访问名称来源）；无文字按钮请用 IconButton`。

按钮内容是一个居中的行：高 `size.control.*`、水平内边距 `space.4`、间距 `space.2`、圆角 `radius.3`，文本用 `Text::label`，图标槽使用 `size.icon.*` 的装饰性 `IconGlyph`，图标与文字 tone 随状态取同一语义色。变体配色只选基础表面与文字 tone：`primary` 为 `accent.default` 表面配 `OnAccent` 文字，`danger` 为 `danger.default` 配 `OnAccent`，`secondary` 为 `bg.surface` 加 `border.default`/`border.1` 边框配 `Primary`（禁用时边框 `border.subtle`），`quiet` 无默认表面与边框，直接用 `state.hover`/`state.pressed`（按下优先于悬停；禁用或 loading 不铺背景）并配 `Primary` 文字；禁用时文字一律 `Disabled`。loading 时前置图标槽显示 8dp 静态忙态圆点（占据图标槽的居中盒子、`radius.full`、不加旋转），后置图标不显示；按钮保持尺寸与焦点、暴露忙态状态并阻止激活，加载中清除按下状态、保留悬停与焦点权重（`quiet` 无悬停/按下背景；有底色的变体保持基础表面，运行时状态层按保留的权重着色）。有底色的三种变体由运行时状态层叠画 hover/pressed/disabled（强调组、危险组与中性表面分别取各自语义 token），`quiet` 由内容闭包自己取状态 token，运行时不重复叠层。

交互上按钮是 `Pressable`（`Role::Button`、名称=标签、disabled/loading、`focus_radius(radius.3)`），按 Tab 到达，Enter 立即激活，Space 按下显示 pressed 并在内部释放时激活，指针在命中区内按下、内部释放激活，拖出取消；一次激活只产生一条 `on_press`，disabled 或 loading 时不产生消息。按钮标签只是纯文本，不接受任意 UI 子树；没有 toggle 语义，需要切换使用 `Checkbox`/`Switch`；需要更复杂内容时由布局组合或上层产品组件承担。语义上按钮暴露 `Role::Button`、名称、disabled 与 busy 状态、Invoke 与 Focus 动作；图标装饰隐藏，焦点环由窗口级焦点层按 `radius.3` 绘制且不被父裁剪吞掉。

### IconButton

`IconButton<M>` 是无可见文本的图标动作按钮。构造器 `IconButton::new`、`primary`、`secondary`、`quiet`、`danger` 接收 `icon: IconName` 与 `name: impl Into<AccessibleName>`，其中 `new` 等价于 `quiet`；名称必填且非空，空或仅空白在构造时被 `AccessibleName` 拒绝（字面量 panic，动态名称先用 `AccessibleName::new`）。链式 `.size(ControlSize)` 默认 `Md`，`.disabled(bool)`/`.loading(bool)` 默认 false，`.tooltip(impl Into<String>)` 只把补充提示文本记录在组件上（crate 内的 `tooltip_text()` 可读，不生成 Tooltip 浮层，也不替代名称），`.width(SizeRule)`，`.on_press(M)`。

命中区在默认 Hug 时是边长为 `size.control.*` 的正方形，同时声明最小宽高为 `size.hit.min`；显式宽度规则只改变宽度，高度仍为控件高度。内容居中放置装饰性图标或 loading 的静态忙态圆点，图标尺寸取 `ControlSize::icon_size()`，圆角与焦点环圆角为 `radius.3`。变体配色、状态层规则、loading 表达（替换图标并阻止激活、保持尺寸与焦点）与 `Button` 相同；键盘、指针与焦点行为与 `Button` 共用 `Pressable` 角色与激活键。空名称不进入可访问树，名称是唯一名称来源；语义为 `Role::Button`、显式名称、`Invoke`/`Focus` 动作、busy/disabled 状态，图标装饰隐藏。`tooltip` 记录的文本当前只作为组件属性存在，页面可把需要显示的提示放到明确的 `Tooltip` 触发者外层或由页面组合说明。

## 4. 输入组件

### TextField

`TextField<M>` 是单行纯文本输入，位于字段框架之内。`TextField::new(label, state: TextInputState)` 要求绑定 `TextInputState::single_line()`；链式 `.description(impl Into<String>)`、`.error(impl Into<Option<String>>)`、`.placeholder(impl Into<String>)`、`.required(bool)`、`.read_only(bool)`、`.disabled(bool)`、`.size(ControlSize)`（默认 Md）、`.show_label(bool)`（默认 true）、`.leading_icon(IconName)`、`.trailing_icon(IconName)`、`.clearable(bool)`、`.on_change(M)`、`.on_submit(M)`、`.on_focus(M)`、`.on_blur(M)`。宽默认 Fill。空标签诊断 `TextField 缺少标签（可访问名称来源）`，绑定多行句柄诊断 `TextField 需要 TextInputState::single_line()，收到多行状态`。

字段结构按 1.2 节：标签行、控件行与消息区，字段根带语义作用域。控件行是宽 Fill、高固定为 `size.control.*` 的 `Frame` 行：水平内边距随尺寸档，间距 `space.2`，对齐居中，圆角 `radius.3`，背景与边框按 disabled/invalid/常规取字段配色并在 invalid 时用 `danger.default` 边框。前导与后置图标是装饰性 `IconGlyph`，尺寸取控件尺寸档的图标槽、tone 为 Secondary（禁用时 Disabled）。中间是 `TextInput` 叶：`Role::TextInput`、名称来自 label、`semantic_id("input")`；可见标签存在时挂 `labelled_by("label")`；有效说明存在时挂 `described_by("description")`；错误且未禁用时挂 `error_message("error")` 且 `invalid` 为真；禁用、只读、必填、placeholder、tone、已提交文本值以及 `on_change`/`on_submit`/`on_focus`/`on_blur` 转发给文本输入原语。消息区常驻并保持一行高度，错误存在时取代说明。

单行行为的规则来自文本输入内核：Enter 提交 `on_submit` 一次（不插入换行、不改变文本）；Tab 离开输入且不清除文本；单行输入在归一化时把 CRLF/CR 换行转为 LF 并把换行与制表符转成空格（多行输入只把 CRLF/CR 归一为 LF）。`on_change` 只在已提交文本实际变化时发出，`on_focus`/`on_blur` 各至多一次。`clearable(true)` 时，只有控件未禁用、未只读、当前文本非空且设置了 `on_change` 才显示清除按钮；清除按钮在输入与后置图标之间，是 `Pressable`（`Role::Button`、名称「清除输入」、`semantic_id("clear")`、`focus_radius(radius.3)`、边长 `size.hit.min` 的居中方框，内含装饰性 `IconGlyph::Close` Sm/Secondary），激活时调用 `replace_text_with_history("")` 清空共享句柄并返回一次 `on_change`，可经撤销恢复；清除按钮可聚焦，点击会把焦点从输入移到按钮，输入因此发出一次 `on_blur`。标签点击把焦点交给绑定输入（无角色 `Pressable` + `focus_text_input`，不进 Tab 顺序、不建语义节点、不发消息）。

`show_label(false)` 时省略可见标签行，名称仍来自 `label`，且不挂指向不存在标签节点的 `labelled_by`；placeholder 不进入名称或描述关系。错误被禁用抑制时说明回到消息区，控件不暴露 invalid；`read_only` 可聚焦、选择与复制，不改文本、不发 `on_change`，仍可显示错误。字段错误消息是唯一的 polite live 播报者，错误图标、必填标记与装饰图标对辅助技术隐藏。

### TextArea

`TextArea<M>` 是多行纯文本输入。`TextArea::new(label, state: TextInputState)` 要求 `TextInputState::multiline()`；链式 `.description`、`.error(impl Into<Option<String>>)`、`.placeholder`、`.height(TextAreaHeight)`（默认 `rows(3)`）、`.required`、`.read_only`、`.disabled`、`.size(ControlSize)`、`.show_label`、`.on_change(M)`、`.on_submit(M)`、`.on_focus(M)`、`.on_blur(M)`。宽默认 Fill。`TextAreaHeight` 是 `#[non_exhaustive]` 闭枚举：`FixedRows(u8)` 与 `AutoGrow { min_rows, max_rows }`，构造器 `rows(n)`（0 归一为 1）和 `auto_grow(min_rows, max_rows)`（最小 1、最大不小于最小，越界夹取）。空标签诊断 `TextArea 缺少标签（可访问名称来源）`，绑定单行句柄诊断 `TextArea 需要 TextInputState::multiline()，收到单行状态`。

布局由字段根包一个多行外框 `Frame::column`（宽 Fill、水平内边距随档位、上下内边距 `space.2`、间距 `space.2`、沿起始边对齐、圆角 `radius.3`，背景与边框同字段配色），外框内只有 `TextInput` 叶：`Role::MultilineTextInput`、名称=label、`semantic_id("input")`、`labelled_by`/`described_by`/`error_message`/`required`/`read_only`/`disabled`/`invalid` 与单行字段相同，并设置 `min_rows`/`max_rows`。运行时按真实主题的 `type.body` 行高与 `space.2` 上下内边距换算输入叶的最小/最大高度：固定行数恰为 n 行高加内边距，自动增高把内容行数夹在 [min, max]；外框再叠加不可见的上下 `border.1`（真实主题 3 行固定高度为叶 74dp、外框 76dp）。输入叶与外框高度始终由行数范围决定，不随内容增长；没有手工拖拽改大小的入口。

Enter 插入换行；主修饰键（Ctrl/Cmd）+Enter 在设置了 `on_submit` 且不处于组字时发出一次 `on_submit`，不插入换行、不改变文本、不发 `on_change`。当内容超过可见行上限（固定行数或 AutoGrow 超过 `max_rows`）时，输入叶由内部纵向 `ScrollState` 承载滚动：滚轮指针在输入内容区内先滚输入，到达边界后的剩余量换算为父级滚动量交给外层滚动链；键盘移动与编辑后光标以最小必要量滚入内部视口（不居中）；用户把内容滚出可见区时不强制回滚；外层 `ScrollArea` 的焦点/光标滚入按可见光标矩形计算。Tab 按窗口焦点顺序离开，标签点击聚焦绑定输入；`on_change`/`on_submit`/`on_focus`/`on_blur` 与单行字段共用文本输入内核的事件规则（已提交文本变化、组字不触发 `on_change`、失焦提交组字后再发 `on_blur`）。

### Checkbox

`Checkbox<M>` 选择或取消一个独立选项。`Checkbox::new(label: impl Into<String>)` 接收可见标签，标签同时是该项可访问名称；链式 `.checked(bool)`（默认 false）、`.indeterminate(bool)`（默认 false）、`.disabled(bool)`、`.invalid(bool)`、`.size(ControlSize)`（默认 `Md`）、`.on_change(impl Fn(bool) -> M + 'static)`。空或仅空白标签是静态诊断 `Checkbox 缺少标签（可访问名称来源）`。混合态优先于 `checked` 呈现为 `ToggleState::Mixed`；下一次值为 `indeterminate` 时的 `true`，否则为 `!checked`；没有 `on_change` 时不注册激活消息，激活不改变值（受控组件不自行改业务状态）。

激活控件是 `Pressable`（`Role::CheckBox`、名称=标签、`checked` 为 On/Off/Mixed、`disabled`、`invalid`、`focus_radius(radius.3)`），Space 与指针点击标签或指示器切换，指针按下显示 pressed、命中区内释放激活、拖出取消；禁用项不可聚焦、不可切换并清除悬停/按下。内容是一行：最小高度 `size.control.*`、间距 `space.3`、对齐居中，指示器边长 `size.icon.*`、圆角 `radius.2`、边框 `border.1`，选中时中心放 4dp 圆点（`space.2`、`radius.1`），混合时放 `space.3`×`border.2` 的横条（`radius.1`），标记色为 `text.onaccent`（禁用时 `text.disabled`）；填充在禁用时 `bg.disabled`，选中/混合时按悬停/按下/默认取 `accent.hover`/`accent.pressed`/`accent.default`，未选时按悬停/按下/默认取 `state.hover`/`state.pressed`/`bg.surface`；边框在禁用时 `border.subtle`、invalid 时 `danger.default`、选中/混合时 `accent.default`、其余 `border.default`。标签用 `Text::body`，禁用时 tone 为 `Disabled`。指示器用 `Box`/`Frame` 几何绘制，不使用 `IconGlyph`；invalid 只换边框色与语义，不改变尺寸或字重，也不加粗标签。

语义上 `Role::CheckBox` 的名称来自标签，`checked` 准确暴露三态，invalid/disabled 与焦点状态来自控件；`Pressable` 是原子语义节点，其内容子树不逐项建语义节点，因此可见标签文本不会重复产生文本节点。`Checkbox` 用于表单中可延后提交的选择；立即生效的设置使用 `Switch`。

### RadioGroup

`RadioGroup<V, M>` 是一组互斥选项中选择一个的控件，公开类型是 `RadioGroup<V, M>`、`RadioOption<V>` 与 `RadioGroupDirection::{Vertical, Horizontal}`，约束 `V: Clone + PartialEq + 'static`（不要求 `Debug` 或 `Display`）。`RadioGroup::new(label, value: Option<V>, options: impl IntoIterator<Item = RadioOption<V>>)` 接收组标签、受控值（可为空）与选项集；链式 `.description(impl Into<String>)`、`.error(impl Into<Option<String>>)`、`.required(bool)`、`.disabled(bool)`、`.direction(RadioGroupDirection)`（默认 Vertical）、`.size(ControlSize)`（默认 Md）、`.on_change(impl Fn(V) -> M + 'static)`。`RadioOption::new(value, label)` 创建选项并可链式 `.disabled(bool)`。当前值不在选项集合中时呈无选中；选中项被点击、按 Space 或方向键落到已选项都不发事件，也不会取消选中；未选中的启用项才注册激活消息，发一次 `on_change(该值)`；整组或某项禁用不产生事件。组本身不执行校验，错误由父层传入。

组是一个 `FocusScope`（`Role::RadioGroup`、名称=组标签、`semantic_id("group")`、`RovingFocus::new(RovingAxis::Both, RovingActivation::FollowFocus).wrap(true).home_end(false).typeahead(false)`、`trap(false)`、`required`/`invalid`/`disabled` 状态、`Collection::container(选项数)`；有有效说明时设置 `description` 与 `described_by("description")`，有有效错误时设置 `error_message("error")`）。Tab 进入组时停在当前选中且启用的项，没有选中则停在首个启用项；两种方向下方向键（上/下/左/右）都可用，按线性顺序移动并同时选择（FollowFocus），跳过禁用项并在首尾环绕；Space 选中焦点项；Home/End 与 typeahead 在组上不绑定；Enter 不选择也不取消。指针在启用项命中区内按下/释放选择，与当前值不同才发 `on_change`，拖出取消；已选项只聚焦不发消息；禁用项不接收。组标签点击不把焦点委托给任何选项。

视觉上每个选项行最小高度 `size.control.*`、间距 `space.3`、对齐居中，纵向时行宽 `Fill(1)`、纵向堆叠间距 `space.3`，横向时行 Hug、横向堆叠间距 `space.5` 且不自动折行。指示器边长 `size.icon.*`、圆形、未选时 1dp 边框、选中时 2dp 边框；选中内点为 `space.3`（8dp）圆形，颜色随强调状态（悬停 `accent.hover`、按下 `accent.pressed`、默认 `accent.default`，禁用 `border.subtle`）；未选外圈取 `border.default`，选中外圈取对应的 accent 色，禁用外圈 `border.subtle`；填充在禁用时 `bg.disabled`，未选时按悬停/按下/默认取 `state.hover`/`state.pressed`/`bg.surface`，选中时保持 `bg.surface`；标签用 `Text::body`。指示器由 `Box`/`Frame` 绘制，选中与混合线索不只靠颜色；错误与说明由字段框架消息区显示，错误存在时 invalid 不加粗边框、不改变几何，禁用组抑制错误并回到说明。

每个选项是 `Pressable`（`Role::RadioButton`、名称=选项标签、`checked` 与 `selected` 都由受控 value 决定、`disabled` 为组禁用或选项禁用、`focusable(!item_disabled)`、`Collection::item(总数, 索引)`、`focus_radius(radius.3)`）；`selected` 为真或禁用的选项不挂 `on_press_with`。组的 `Role::RadioGroup` 节点名称=标签、状态与关系来自组属性，选项的 `Role::RadioButton` 名称=选项标签；组的 `Collection` 给出总数，选项给出序号；组错误消息是唯一的 live 播报来源。诊断按以下顺序检查并返回第一条：空组标签为 `RadioGroup 缺少标签（可访问名称来源）`，无选项为 `RadioGroup 缺少选项`，任一空选项标签为 `RadioGroup 选项标签不能为空（可访问名称来源）`，重复值为 `RadioGroup 选项值重复：第 i 项与第 j 项`（从 1 起，按选项声明序号；因 `V` 无 `Debug` 约束不打印值）。

### Switch

`Switch<M>` 表达立即生效的布尔设置。`Switch::new(label)` 接收可见标签（同时是可访问名称），链式 `.checked(bool)`（默认 false）、`.disabled(bool)`、`.invalid(bool)`、`.size(ControlSize)`（默认 Md）、`.on_change(impl Fn(bool) -> M + 'static)`；空或仅空白标签是静态诊断 `Switch 缺少标签（可访问名称来源）`。下一次值为 `!checked`；未设 `on_change` 时不注册激活消息。

控件是 `Pressable`（`Role::Switch`、名称=标签、`checked` 为 On/Off、`disabled`、`invalid`、`focus_radius(radius.3)`），Space 与指针点击标签或轨道切换，指针在命中区内按下显示 pressed、内部释放激活、拖出取消；禁用项不可聚焦、不切换、不显示悬停/按下。轨道宽在 Sm 为 `space.7`（32dp）、在 Md/Lg 为 `space.8`（48dp），高取 `size.icon.*`，左右内边距 `space.1`，圆角 `radius.full`，边框 `border.1`；滑块边长在 Sm 为 `space.4`（12dp）、在 Md/Lg 为 `space.5`（16dp），圆形，选中居右（`MainAxis::End`）、未选居左，滑块填充选中为 `text.onaccent`、未选为 `bg.surface`、禁用为 `border.subtle`，边框选中 `accent.default`、未选 `border.default`、禁用 `border.subtle`；轨道填充禁用为 `bg.disabled`，选中时按悬停/按下/默认取 `accent.hover`/`accent.pressed`/`accent.default`，未选时按悬停/按下/默认取 `state.hover`/`state.pressed`/`bg.subtle`；轨道边框禁用 `border.subtle`、invalid `danger.default`、选中 `accent.default`、其余 `border.default`。标签用 `Text::body`，禁用 tone 为 `Disabled`；行最小高度 `size.control.*`、间距 `space.3`、对齐居中。轨道与滑块用 `Frame`/`Box` 几何绘制，invalid 只改变边框与语义、不改变尺寸。

语义为 `Role::Switch`、名称=标签、checked 两态、invalid/disabled 与焦点状态；`Pressable` 的原子语义不重复生成可见标签文本节点。立即生效的设置使用 `Switch`；需要随表单提交的选择使用 `Checkbox`。

### Select

`Select<V, M>` 从一组选项中选择一个值，公开类型是 `Select<V, M>` 与 `SelectOption<V>`（`V: Clone + PartialEq + 'static`），内部列表契约由 `Select` 持有，`Listbox` 不是公开组件。`Select::new(label, value: Option<V>, options)` 接收字段标签、父层当前值与选项集；链式 `.placeholder(impl Into<String>)`、`.description(impl Into<String>)`、`.error(impl Into<Option<String>>)`、`.required(bool)`、`.read_only(bool)`、`.disabled(bool)`、`.size(ControlSize)`（默认 Md）、`.show_label(bool)`（默认 true）、`.open(bool)`（默认 false）、`.on_change(impl Fn(V) -> M + 'static)`、`.on_open_change(impl Fn(bool) -> M + 'static)`。`SelectOption::new(value, label)` 创建选项并可链式 `.disabled(bool)`。父层持有 `value` 与 `open`；当前值不在选项集合时显示 placeholder（无选中），placeholder 从不充当名称；`on_change` 只在提交与当前值不同的选项时发一次，同值提交、取消、外部关闭与 Tab 离开都不发。`on_open_change` 接收触发控件的打开请求 `true` 与关闭请求 `false`；`Select` 不提供 `on_dismiss`。

字段布局是字段根包 `Popup`：标签行经无角色 `Pressable`（`focusable(false)` + `focus_next(true)`）把点击委托给同一容器内之后的启用可聚焦控件，不打开列表、不产生消息；控件行的触发控件是 `Pressable`（`Role::ComboBox`、名称=字段标签、`semantic_id("trigger")`、`expanded(open)`、`required`、`read_only`、`disabled`、`invalid`、`value(选中标签)`（有选中时）、可见标签时 `labelled_by("label")`、有效说明时 `described_by("description")`、错误且未禁用时 `error_message("error")`、展开时 `controls("listbox")`、`focus_radius(radius.3)`）。触发控件内容是字段控件外框（宽 Fill、高 `size.control.*`、水平内边距随尺寸档、间距 `space.2`、圆角 `radius.3`、背景与边框按字段配色）：有显示文本时用 `Text::body`（禁用 tone、placeholder 为 `Muted`、正常为 `Primary`；`NoWrap`、`Ellipsis`、`max_lines(1)`），随后是 `Spacer` 与装饰性 `IconGlyph::ChevronDown`（Sm、Secondary/Disabled）。触发控件只在 `!disabled && !read_only && !open` 时挂接打开消息 `on_open_change(true)`：Enter、Space、指针点击与关闭态的 Up/Down（由焦点模型 `KeyCommand::Expand` 走同一打开请求，打开后在列表里从初始活动项前进一步或后退一步）都产生一次打开请求；`open` 时再次点击触发按钮由浮层以 `TriggerActivated` 走关闭请求；`disabled` 不聚焦、不展开、不产生事件，`read_only` 可聚焦但同样强制 `open=false`、不挂打开消息、不展开、不改值，禁用时错误被字段框架抑制。

展开内容是 `Popup`（`open = open && !disabled && !read_only`、默认 `Bottom`/`Start`、`dismiss_on_outside_press(true)`、`focus_content(true)`、转发 `on_open_change`）内的列表：外层列宽 `Fill(1)`，主体是 `VirtualList`（`auto_scope(false)`、`item_height = Fixed(size.control.*)`、`height(Hug)` 按内容总高度并受浮层安全区约束、`overscan` 默认 4、`width(Fill(1))`、`selected_key` 为初始活动项的标签、`reveal_initial_active(true)`，`typeahead` 按逻辑索引返回启用项的完整标签、禁用项返回 `None`），全部选项禁用时在列尾追加一个零尺寸无角色可聚焦槽承接触发后的进入焦点。列表的 `FocusScope` 是 `Role::ListBox`（名称=字段标签、`semantic_id("listbox")`、`roving(RovingFocus::new(RovingAxis::Vertical, RovingActivation::OnConfirm).wrap(true).home_end(true).typeahead(true))`、`trap(false)`、`Collection::container(选项数)`、`focus_ring(radius.3)` 容器焦点环）；初始活动项是当前选中且启用的项，否则首个启用项，打开前已最小滚入视野。每个选项是 `Pressable`（`Role::ListBoxOption`、名称=完整标签、`selected` 为已提交值、`disabled`、`focusable(!disabled)`、`Collection::item(总数, 逻辑索引)`、`focus_radius(radius.2)`）：行宽 Fill、高 `size.control.*`、间距 `space.2`、水平内边距随尺寸档、圆角 `radius.2`，行首是与该尺寸档图标槽等大的标记槽（选中时放装饰性 `IconGlyph::Check` Sm、Primary/Disabled，未选留空），随后是 `Text::body` 单行 `NoWrap` + `Ellipsis` + `max_lines(1)`（可访问名称保留完整标签）；选中行用 `state.selected` 底色（禁用时保留），启用行按悬停/按下取 `state.hover`/`state.pressed`，活动项（聚焦成员）叠加 `accent.default` 的 `border.1` 轮廓，禁用项不画悬停、按下与活动高亮并用禁用语义色。

键盘与指针由列表、焦点模型与虚拟列表运行时共同承担：打开后焦点进入列表并落在初始活动项；方向键、Home/End 按 roving 配置在全部逻辑项上移动活动项、跳过禁用项并首尾环绕，PageUp/PageDown 在 `ListBox` 中不绑定；typeahead 以 1 秒缓冲、忽略大小写的前缀匹配完整可见标签（跳过禁用项、同字符循环、环绕），只移动活动项不提交，非字符键、指针按下、浮层关闭与再次打开都清空缓冲；Enter、Space 或点击启用项提交，指针悬停把启用项设为活动项并在移出后保留，按下/释放提交、拖出取消。提交激活最多产生一条页面消息：提交与当前值不同的启用项且设置了 `on_change` 时只发 `on_change(V)`，页面在 `update` 中同时把 `open` 置 false（与 `Menu` 的 `on_select` 同型，否则列表保持打开）；未设置 `on_change` 或提交当前同值时只发 `on_open_change(false)` 请求关闭。Esc、外部点击、再次点击触发控件、Tab 与 Shift+Tab 离开各由浮层发一次 `on_open_change(false)`；除 Tab/Shift+Tab 继续到窗口的下一个/上一个 Tab 目标外，其余关闭把焦点归还触发控件。全部禁用时没有活动项，焦点槽承接焦点，Enter/Space 无效，Esc/Tab 仍按关闭协议处理。

语义上触发控件是 `Role::ComboBox`（名称=标签，`expanded`、`required`/`read_only`/`disabled`/`invalid`、当前值文本，展开时 `controls` 指向列表）；列表是 `Role::ListBox`（名称=字段标签、`Collection::container(选项数)`、容器焦点环），选项是 `Role::ListBoxOption`（完整标签、`selected`/`disabled`、`Collection::item(总数, 逻辑索引)`，虚拟化下只实现视口附近项但总数与序号不丢）；活动项是聚焦的选项目标，读屏随焦点读取名称、位置与选中状态，不产生 live 播报。每次构建新建 `VirtualListState`（内含共享 `ScrollState`），页面重建或重开时列表从选中项（否则首个启用项）重新开始并滚入视野，打开期间的滚动、键盘与悬停不重建页面所以状态保持。诊断按以下顺序返回第一条：空标签为 `Select 缺少标签（可访问名称来源）`，无选项为 `Select 缺少选项`，空选项标签为 `Select 选项标签不能为空（可访问名称来源）`，重复值为 `Select 选项值重复：第 i 项与第 j 项`（从 1 起、按声明序号），重复标签为 `Select 选项标签重复：第 i 项与第 j 项（标签）`（按去首尾空白后的文本分组比较，取字典序最小的索引对，括号内是去空白后的标签）。列表不提供分组、多选、筛选搜索、选项图标或说明、嵌套与展开位置参数；全部禁用列表的焦点槽无角色不建语义节点，此时语义树的焦点目标为空而实际焦点在槽上，是记录在案的实现边界。

## 5. 组织与集合组件

### Tabs

`Tabs<K, M>` 在同一上下文切换并列内容视图，`K: Clone + Eq + 'static`。`Tabs::new(selected: K, tabs: impl IntoIterator<Item = TabItem<K, M>>)` 接收父层持有的选中 key 与标签项；链式 `.label(impl Into<AccessibleName>)`（可选的 tablist 名称）、`.size(ControlSize)`（默认 Md）、`.width(SizeRule)`/`.height(SizeRule)`（默认 `Fill(1)`）、`.on_change(impl Fn(K) -> M + 'static)`。`TabItem::new(key, label)` 接收稳定 key 与可见标签（标签同时是可访问名称），链式 `.icon(IconName)`（装饰性小图标）、`.disabled(bool)`、`.panel(impl Into<Element<M>>)`。标签条是 `FocusScope`（`Role::TabList`、可选名称、`Collection::container(标签数)`、横向 `RovingFocus::new(RovingAxis::Horizontal, RovingActivation::FollowFocus)`，默认环绕、绑定 Home/End、不启用 typeahead），只挂载选中标签的面板；激活另一个启用标签时才发一次 `on_change(key)`，选中标签与禁用标签不挂激活消息。

根是 `VStack`（宽高默认 `Fill(1)`、间距 `space.3`、开语义作用域），包含标签条与唯一面板。标签条是 `HStack`（宽 Fill、间距 `space.1`、对齐居中、标签 Hug）。每个标签是 `Pressable`（`Role::Tab`、名称=label、`selected` 为 key 等于选中 key、`disabled`、`Collection::item(标签数, 索引)`、`semantic_id("tab-{index}")`、`focus_radius(radius.3)`）；选中的标签挂 `controls("panel-{index}")` 指向唯一面板。标签内容是一个宽 Hug 的列：高固定为 `size.control.*`、水平居中、圆角 `radius.3`；标签行高 `Fill(1)`、水平内边距 `space.3`、间距 `space.2`、内容居中，含可选装饰图标（`size.icon.*`、tone 随状态）与 `Text::label` 单行标签（`NoWrap`、`max_lines(1)`、`Ellipsis`；选中 Primary、未选 Secondary、禁用 Disabled），底部是指示线（宽 `space.7` 即 32dp、高 `border.2` 即 2dp，选中时背景 `accent.default`，未选无色但保留占位）；未禁用标签在悬停/按下时以 `state.hover`/`state.pressed` 铺底，标签没有基础表面，运行时不重复叠状态层。面板是 `FocusScope`（`Role::TabPanel`、`semantic_id("panel-{index}")`，不设 roving 与焦点陷阱），未选中的面板在构建时被丢弃，不进入元素树、不占布局、不绑定句柄、不参与命中与语义；面板的短暂状态不跨切换保留，需要保留的业务状态由页面句柄持有。

键盘在标签条内遵循 roving：Tab 进入标签组时停在选中标签（选中标签被禁用时按焦点规则落到可聚焦标签），左右方向键在启用标签间移动并即时激活（FollowFocus），Home/End 跳到首个/最后一个启用标签并环绕，禁用标签被跳过、不可聚焦；标签点击与指针按下/释放激活走同一路径；没有鼠标专属操作。标签面板与标签关联是单向的：选中标签的 `controls` 指向面板，反向的 `labelled_by` 不成立，因为语义关系目标只能是静态文本节点而标签是 `tab` 节点；标签与面板的相对语义 id 在 Tabs 根的语义作用域内唯一，多个 Tabs 并存不冲突。诊断按顺序返回第一条：无标签为 `Tabs 至少需要一个标签`，任一空标签（含未选中标签）为 `TabItem 标签不能为空（可访问名称来源）`，重复 key 为 `Tabs 标签 key 重复`，选中 key 不在标签集合为 `Tabs 选中 key 不在标签集合`，选中标签缺面板为 `Tabs 选中标签缺少面板`；key 的相等性由 `Eq` 判定，诊断不打印 key 值；空 key 诊断尚未实现（`K` 约束不足，已登记在 [docs/todo.md](../../todo.md) 的已知缺口）。

### ListRow

`ListRow<M>` 是列表与集合中的一行，用来排版条目内容并表达选中、激活。`ListRow::new(title: impl Into<String>)` 要求非空标题（标题是行名称来源），链式 `.leading(impl Into<Element<M>>)`、`.description(impl Into<String>)`、`.meta(impl Into<String>)`、`.trailing(impl Into<Element<M>>)`、`.selected(bool)`、`.disabled(bool)`、`.fixed_height(Token<Length>)`、`.on_press(M)`。空或仅空白标题是静态诊断 `ListRow 标题不能为空（可访问名称来源）`。`title` 是 `Text::body`、`description` 与 `meta` 是 `Text::caption`，三者均为单行 `NoWrap` + `max_lines(1)` + `Ellipsis`；`leading` 与 `trailing` 是任意 `Element<M>` 槽位（头像、图标、行内动作如 `IconButton`），可随 `Element` 的共享克隆在状态闭包重求值时保留。

行根是宽 `Fill(1)` 的 `Frame` 行：最小高度 `space.8`（48dp）、水平内边距 `space.4`、垂直内边距 `space.3`、间距 `space.3`、对齐居中、圆角 `radius.2`，`fixed_height` 时改用固定高度规则；顺序是可选 leading、宽 `Fill(1)` 的文本列（纵向、间距 `space.1`，含标题与可选摘要，吃掉剩余水平空间从而把 meta 与 trailing 推到行尾）、可选 meta、可选 trailing。禁用时标题 tone 为 `Disabled`、摘要与 meta 为 `Disabled`；未禁用时标题 `Primary`、摘要与 meta `Secondary`。有 `on_press` 时整行是 `Pressable`（`Role::ListItem`、名称=title、`selected`/`disabled`、`focus_radius(radius.2)`），基础表面 `bg.surface`，hover/pressed/selected/disabled 由运行时状态层叠画；Enter/Space 或指针单击激活发一次 `on_press`，禁用时不发；行内 trailing 中的 `Pressable`（例如 `IconButton`）拥有自己的命中区，点击命中其自身，不触发行激活。没有 `on_press` 时是静态 `Frame` 行：不显示按压反馈、不建立 `ListItem` 语义节点，`selected` 直接以 `state.selected` 铺底、`disabled` 只改变文字 tone，只有行内文本产生语义节点。

在 `VirtualList` 中，交互行的 Tab 停靠点由列表的 roving 作用域抑制，列表只保留一个 roving 焦点作用域；行需要自身可聚焦（通常带 `on_press`）才能成为活动焦点落点，静态行不能成为活动项。静态行的 `selected` 视觉没有对应的列表项语义角色与选中状态，需要读屏表达选中状态的行提供 `on_press`。

### ScrollArea

`ScrollArea<M>` 是滚动视口组件，`gelv_components` 根重导出 `ScrollArea`、`ScrollState`、`ScrollAxis`、`ScrollBarVisibility`、`ScrollAlign`（与 `gelv_ui` 中同一类型）。`ScrollArea::new(state: ScrollState)` 绑定父层持有的滚动句柄，链式 `.axis(ScrollAxis)`（默认 `Vertical`，另有 `Horizontal`、`Both`）、`.scrollbar(ScrollBarVisibility)`（默认 `Auto`，另有 `Always`、`Hidden`；`Hidden` 只隐藏视觉滚动条，滚轮、键盘、辅助技术与程序化滚动仍有效）、`.width(SizeRule)`/`.height(SizeRule)`（默认 `Fill(1)`）、`.on_scroll(M)`、`.child(impl Into<Element<M>>)`（内容必填）。缺内容时 `Element::validate()` 返回 `ScrollArea 缺少内容`；在无界轴声明 `Fill` 由布局报告 `Overflow.unbounded_fill` 诊断；`Hug` 对滚动视口按零内容 Hug 规则得到 0 并被父约束下限夹取，可滚动视口的尺寸因此来自 `Fixed` 或 `Fill` 声明。

滚动区域由共享 `ScrollState` 承载视口尺寸、内容尺寸、最大偏移、当前偏移与目标偏移，布局时写回轴与尺寸；滚轮、键盘滚动命令（焦点目标 `scroll:<handle>` 标签「滚动区域」、`scrollable(true)`、默认参与 Tab 顺序）、滚动条按下/拖动/释放、程序化滚动与动画步进都作用于同一份状态。滚动条绘制在视口 overlay 上，不占普通布局；`Auto` 由运行时按活动与 `ScrollbarFade` 显示/淡出，指针拖动经 `PointerModel` 捕获并在指针离开窗口时继续，释放结束。嵌套滚动链最内层先消费，到达边界后的剩余量传给外层，轴独立、不反弹；纯布局夹取不触发 `on_scroll`。`on_scroll` 只在偏移实际变化时触发，每帧末至多入队一次，叠加可选时间窗口，最后一次通知时的偏移等于最终偏移；程序化滚动与滚动动画的截止时间并入运行时帧调度。焦点目标变化时运行时对由内到外的滚动链做最小必要滚入并触发一轮布局收敛；文本输入的光标/选区滚入使用可见光标矩形沿同一滚动链执行。

语义上 `ScrollArea` 建 `Role::ScrollView` 节点（名称缺省为「滚动区域」，动作 `Focus`），内容作为其子节点；运行时的滚动状态在节点上写入竖直范围与当前偏移（当前偏移、最小 0、最大最大偏移），AccessKit 映射为 `scroll_y`/`scroll_y_min`/`scroll_y_max`，水平轴不建模（`scroll_x` 系列写 0 范围）；焦点目标 `scroll:<handle>` 映射到该语义节点。在浮层内容中滚动区域目标带所属浮层/组作用域与可聚焦祖先，进入模态焦点陷阱的 Tab 循环；滚动目标本身不是 `Pressable`，没有状态层与自身焦点环，焦点环绘制与焦点顺序由所属作用域处理。

### VirtualList

`VirtualList<K, M>` 是大列表的虚拟化容器（`K: Clone + Eq + 'static`、`M: Clone + 'static`），定义在 `gelv_ui` 并由 `gelv_components` 根重导出同一类型，同时重导出 `VirtualListState` 与 `VirtualItemHeight`。`VirtualList::new(count, key_at: impl Fn(usize) -> K + 'static)` 给出逻辑项数与按需稳定 key；链式 `.item(build: impl Fn(usize) -> Element<M> + 'static)`（必填）、`.state(VirtualListState<K>)`（必填，与列表共享同一份 `ScrollState`）、`.item_height(VirtualItemHeight)`（默认 `Estimated(tokens::SPACE_10)` 即 96dp 估计）、`.selected_key(Option<K>)`（父层业务选择，只用于 roving 初始落点与集合语义，不发消息）、`.overscan(usize)`（默认 4）、`.width(SizeRule)`/`.height(SizeRule)`（默认 `Fill(1)`；`height(Hug)` 按内容总高度收缩并夹到可用高度）、`.auto_scope(bool)`（默认 true，自动包 `FocusScope(Role::List)`；false 时不包，由调用方自带作用域，如 `Select` 的 `ListBox`）、`.typeahead(impl Fn(usize) -> Option<String> + 'static)`（按逻辑索引提供惰性可见标签，`None` 表示禁用/跳过，只对实现索引调用）、`.reveal_initial_active(bool)`（默认 false，`selected_key` 作为初始活动项时首帧最小滚入视野）。缺少 item 构建器诊断 `VirtualList 缺少 item 构建器`，缺少状态诊断 `VirtualList 缺少 VirtualListState`，按 item → state 的顺序报告第一条；同一 key 出现在两个同时实现的索引时，运行时以可读 `UiError` 结束挂载，文本为 `VirtualList key 重复：index i 与 index j`（不在全量逻辑数据上扫描，错误文本不含 key 值）。

运行时只实现视口可见区加减 `overscan` 以及固定项（活动项、焦点/IME 目标、锚点/固定键）；未实现项只保留逻辑计数与高度估计，不构建元素子树、目标或语义节点。每帧只对实现索引各调用一次 `key_at` 与 `item`，本帧缓存被 lowering、几何、语义与定位复用；`key_at` 对同一逻辑项始终返回同一 key，这是数据侧的约定。`VirtualItemHeight::Estimated` 按实测高度回填并在需要修正时调整一次布局，`Fixed` 忽略回填。项的身份路径含稳定数字段 `/@<id>`，在回收与重建之间保持同一逻辑索引与 key 的身份；实现项按模型的前缀偏移定位并裁剪到占位盒可见区域。`selected_key` 解析成逻辑索引只在它变化时做一次 `key_at` 扫描，活动/选中状态按稳定 key 保存在 `VirtualListState` 中，滚动回收不丢失，滚出视口的活动项仍保持实现；列表只支持纵向虚拟化，没有滚动条构建器（滚动条固定 `Auto`），也没有列表级事件，激活来自行的 `on_press`，项需自身可聚焦才能成为活动焦点落点。

焦点与键盘上，默认 `auto_scope(true)` 产出 `FocusScope(Role::List)`（纵向、`RovingActivation::OnConfirm`、关闭模型环绕与 Home/End，避免模型跨回收项移动），列表只占一个 roving 停靠点，行的 Tab 停靠点被组抑制；方向键、Home/End、PageUp/PageDown 由运行时在焦点模型分派前拦截，只移动列表内部的活动项（默认首尾夹取、Page 按可见行数、跳过本帧实现窗口内的禁用行、以最小必要量滚入、不发消息），Enter/Space 经 `OnConfirm` 调用聚焦行的 `Pressable` 激活（行自身的 `on_press`），指针单击同样激活行；`selected_key` 决定初始活动落点。设置 `typeahead` 后，字符键在列表项聚焦时以 1 秒缓冲按完整可见标签做忽略大小写的前缀匹配（`None` 索引不可匹配；同字符循环、环绕、只移动活动项不提交），方向键与 Home/End 也在全量逻辑项上跳过 `None`；非字符键、指针按下、浮层开启/关闭转变时清空缓冲。处于 `ListBox` roving 作用域（`Select`）时，PageUp/PageDown 不绑定活动项移动，方向键按该 roving 配置环绕，指针悬停把启用项设为活动项并在移出后保留；浮层内容的初始焦点优先取虚拟列表活动项的行根。

语义上，虚拟列表节点自身创建一个 `Role::ScrollView` 节点（与运行时滚动区域一致）承载本帧实现项，外层 `FocusScope` 是 `Role::List`（`auto_scope(true)`）或调用方的 `ListBox` 等作用域；集合容器 `Collection::container(total)` 落在最近的带有集合信息的作用域节点上，每个实现项以 `Collection::item(total, 逻辑索引)` 暴露完整总数与序号，未实现项不建节点但计入总数；活动项是聚焦的行根 `Pressable`，选中状态由行自身的 `selected` 表达，`selected_key` 只影响初始活动落点与集合语义索引。浮层内容内的虚拟列表走同一惰性实现、回收、滚入与集合语义管线，身份键带浮层前缀。

### SplitPane

`SplitPane<M>` 是带可拖拽分隔条的双窗格布局（`gelv_components` 根重导出 `SplitPane`、`SplitDirection`、`SplitRatio`、`SplitState`）。`SplitPane::new(direction: SplitDirection, state: SplitState)` 接收方向与共享状态；`SplitDirection::Horizontal` 表示左右两窗格与竖直分隔条、按宽度分割，`Vertical` 表示上下两窗格与水平分隔条、按高度分割。`SplitRatio::percent(n)` 把第一窗格百分比夹到 `1..=99`（0 归一为 1，不小于 100 归一为 99），`HALF` 为 50%。`SplitState::new(initial)` 持有初始比例、当前比例与可选的第一窗格尺寸锚点，`Clone` 共享同一份状态；拖拽或键盘调整后第一窗格尺寸被锚定，容器 resize 时先保持锚定尺寸、不足时按最小尺寸压缩，`reset()` 回到初始比例并清除锚点。链式 `.first(impl Into<Element<M>>)`/`.second(impl Into<Element<M>>)`（两者必填，缺第一窗格诊断 `SplitPane 缺少第一窗格`，缺第二窗格诊断 `SplitPane 缺少第二窗格`）、`.min_first(Token<Length>)`/`.min_second(Token<Length>)`（默认 `space.7` 即 32dp）、`.draggable(bool)`（默认 true）、`.divider_name(impl Into<AccessibleName>)`（默认「调整窗格大小」）、`.width(SizeRule)`/`.height(SizeRule)`（默认 `Fill(1)`）、`.on_resize(M)`、`.on_reset(M)`。

两个窗格之间是分隔条：视觉宽度 `border.1`（1dp），命中区至少 `space.3`（8dp）并在视觉线两侧扩展，命中优先于窗格内容；窗格最小尺寸之和超过可用内联尺寸时保留最小尺寸并报告可读诊断 `SplitPane 溢出：min_first + min_second > 可用宽度`（不产生负尺寸），容器变成更窄时先保持窗格尺寸，再按 min 压缩，不会擅自折叠窗格，是否折叠为单栏由上层 `Adaptive` 决定。分隔条由独立焦点目标承载，参与 Tab 顺序与方向键调整；焦点在分隔条上时方向键按方向调整（左右方向对应横向分栏、上下对应纵向分栏），Home/End 移到受最小尺寸约束的边界，双击分隔条复位到初始比例；`draggable(false)` 时是只读分隔条，不响应拖拽与键盘调整。指针按下/拖动/释放经 `PointerModel` 捕获，从按下到释放即使离开分隔条或窗口也由同一次拖拽追踪，拖拽期间显示对应方向的调整光标。`on_resize` 只在比例实际变化时入队，每帧每个分隔条至多一条消息，最终值以 `SplitState` 为准；`on_reset` 在双击或运行时复位成功时入队一次；页面直接调用 `SplitState::reset()` 不发消息。两个窗格各自可以包含独立的 `ScrollArea`，分隔条不属于任何一侧的滚动内容；`SplitPane` 在浮层内容中同样受支持，窗格、分隔条与命中矩形按内容 laid 树求解并换算为窗口坐标，内容内分隔条几何读回为 `<SplitPane 路径>#divider`。

语义上，两个窗格按逻辑顺序遍历，两者之间暴露分隔条 `Role::Separator` 节点（名称来自 `divider_name`，动作表为空、没有 `Focus` 动作）；焦点在分隔条上时语义树不把焦点映射到该节点（实际焦点目标仍参与键盘 Tab 与方向键调整，焦点环绘制在分隔条命中区）。`SplitPane` 带语义附着时先合成一个 `Role::Group` 作为关系与作用域宿主；在浮层内容中分隔条目标带浮层作用域并参与模态陷阱的 Tab 循环。

## 6. 浮层与反馈组件

### Tooltip

`Tooltip<M>` 为触发元素提供简短的补充描述，`Tooltip::new(trigger: impl Into<Element<M>>, text: impl Into<String>)` 接收触发者与提示文本，映射到低层 `gelv_ui::Tooltip` 原语；空或仅空白文本是静态诊断 `Tooltip 提示文本不能为空`。它没有打开状态与回调：可见性由 `TooltipState` 的瞬态模型驱动，悬停触发后延迟显示（缺省 400ms，`TooltipState::with_delay` 可构造自定义延迟；`Tooltip` 组件与运行时接线没有单条延迟参数），键盘焦点进入立即显示；指针离开、失焦、按 Esc 或锚点卸载/隐藏立即隐藏并取消延迟，Esc 之后不自动重显，需要下一次悬停/焦点进入；同一时间最多显示一个 Tooltip，由运行时协调。

Tooltip 不抢焦点、不可交互、不可聚焦，不包含按钮、链接或完成任务所依赖的信息；内容只放短纯文本。触发者的可访问名称来自触发者自身的控件，组件不能从通用 `Element<M>` 读取名称，因此静态校验不检查这条；提示文本作为触发者首个语义节点的 `description` 附着（已有描述以「；」合并），Tooltip 自身不建独立节点，也不进入焦点顺序。触屏或没有 hover 的场景不能依赖 Tooltip 存在，需要阅读的信息由页面文字或说明承担。

### Menu

`Menu<K, M>` 是一组可执行动作的弹出列表（`K: Clone + Eq + 'static`、`M: Clone + 'static`）。`MenuItem::new(key, label)` 创建动作项并可链式 `.icon(IconName)`（装饰性，Sm、Secondary/Disabled）、`.shortcut(impl Into<String>)`（仅显示，不注册键处理）、`.disabled(bool)`；`MenuEntry<K>` 是 `#[non_exhaustive]` 闭枚举，含 `Item(MenuItem<K>)` 与 `Separator`，通过 `MenuEntry::item(menu_item)`、`MenuEntry::separator()` 或 `From<MenuItem<K>>` 构造。`Menu::new(trigger)` 接收触发者；链式 `.open(bool)`（默认 false，父层持有）、`.items(impl IntoIterator<Item = MenuEntry<K>>)`、`.placement(OverlayPlacement)`（缺省按原语 `Bottom`/`Start`）、`.on_select(impl Fn(K) -> M + 'static)`、`.on_open_change(impl Fn(bool) -> M + 'static)`、`.on_dismiss(impl Fn(DismissReason) -> M + 'static)`。打开由页面在触发者激活时发起并写回 `open`，`Menu` 只报告关闭请求。

菜单面板是 `Popup` 的内容（`focus_content(true)`、`dismiss_on_outside_press(true)`、可设置位置）：`FocusScope`（`Role::Menu`、`semantic_id("menu")`、`RovingFocus::new(RovingAxis::Vertical, RovingActivation::OnConfirm).wrap(true).home_end(true).typeahead(true)`、`trap(false)`、`Collection::container(动作项数)`）包一个纵向 `Frame`（间距 `space.1`）。动作项是 `Pressable`（`Role::MenuItem`、名称=标签、`disabled`、`focusable(!disabled)`、`Collection::item(动作项总数, 动作项索引)`、`focus_radius(radius.3)`），只在启用且设置了 `on_select` 时挂接 `on_press_with` 发一次 `on_select(key.clone())`。项内容行最小高度固定为 `size.control.md`（32dp）、间距 `space.3`、水平内边距 `space.2`、圆角 `radius.2`；启用项在悬停/按下时铺 `state.hover`/`state.pressed`，禁用项不铺底；可选装饰图标（Sm，禁用 Disabled、否则 Secondary）、`Text::body` 标签（禁用 Disabled）与可选 `Text::caption` 快捷键（Muted，空白快捷键视为未设）。`Separator` 是 1dp 高、`space.8` 宽、`border.subtle` 的装饰横线，不聚焦、不计入动作项集合总数与索引。

键盘与焦点：打开后焦点进入菜单并落在首个可聚焦动作项；上下方向键按 roving 配置环绕移动并跳过禁用项，Home/End 到首尾，Enter/Space 经 `OnConfirm` 激活聚焦项，Esc 关闭并把焦点归还触发者，首字符与连续输入进入 1 秒缓冲的 typeahead（忽略大小写前缀、同字符循环、环绕、只移动不激活）；Tab/Shift+Tab 离开菜单视为关闭并继续到窗口的下一个/上一个焦点目标；指针在启用项命中区内按下/释放激活，拖出取消，悬停把启用项设为活动项。菜单只有单层，不含子菜单；快捷键文本只是提示。触发者的 `expanded`（按 `open` 且内容可见）与 `controls`（指向菜单 `semantic_id("menu")` 节点）由运行时 `Popup` 语义注入，打开/关闭同步，关闭或内容隐藏时省略关系。

诊断顺序：先对每个 `MenuEntry::Item` 按声明顺序检查标签与 key——空或仅空白标签为 `MenuItem 缺少标签（可访问名称来源）`，空 key 为 `Menu 菜单项 key 不能为空`（仅对 `&'static str` 与 `String` 类型的 key 去空白后可判定，其它 key 类型由数据侧保证）；随后没有任何动作项（包括只有分隔线的情况）时返回 `Menu 缺少菜单项`；最后检查重复 key，返回 `Menu 菜单项 key 重复：第 i 项与第 j 项`（序号按动作项计数，分隔线不计入）。`Menu` 只放可执行动作，不放任意表单、长内容或嵌套子菜单；需要任意内容使用 `Popover`。

### Popover

`Popover<M>` 是锚定在触发元素旁的非模态浮层容器，承载任意内容。`Popover::new(trigger: impl Into<Element<M>>)` 后链式 `.open(bool)`（默认 false）、`.content(impl Into<Element<M>>)`（必填，缺失时静态诊断 `Popover 缺少内容`）、`.placement(OverlayPlacement)`（缺省 `Bottom`/`Start`）、`.dismiss_on_outside_press(bool)`（默认 true）、`.focus_content(bool)`（默认 false）、`.on_open_change(impl Fn(bool) -> M + 'static)`、`.on_dismiss(impl Fn(DismissReason) -> M + 'static)`。它映射到 `Popup` 原语，不拥有独立表面或阴影（由浮层宿主按 `elevation.overlay` 绘制），内容外包一层 `FocusScope(Role::Pane)` 作为稳定的语义内容根，不改变内容布局与位置。

行为上它是非模态、无遮罩、无焦点陷阱的浮层：`focus_content(false)` 只登记浮层焦点作用域而不移动焦点，`focus_content(true)` 在打开后把初始焦点放入内容的首个可聚焦目标；Esc 与外部点击（按 `dismiss_on_outside_press`）只产生一次关闭请求（设置了 `on_dismiss` 时 `on_dismiss(reason)`，否则 `on_open_change(false)`）；关闭后的焦点归还触发者（若此前在浮层内），非模态下 Tab 离开浮层按离开即关闭并继续到下一个焦点目标。关闭中的浮层仍绘制退场但不再接受交互，退场结束后从宿主、焦点与语义树移除；打开由页面/触发者消息写回 `open`，组件不代发打开消息。触发者的 `expanded` 按 `open` 且内容可见由运行时注入，`controls` 在展开时指向 `Pane` 内容根语义节点，内容隐藏时省略。内容支持交互节点、文本、布局、图像、文本输入、滚动、虚拟列表、分栏与嵌套浮层；`Popover` 不用于需要模态确认的操作，需要独占上下文时使用 `Dialog`。

### Dialog

`Dialog<M>` 是模态确认、设置或需要独占上下文的短任务对话框。`Dialog::new(title: impl Into<String>)` 的标题可见且是必需的可访问名称，空或仅空白标题是静态诊断 `Dialog 标题不能为空（可访问名称来源）`；链式 `.open(bool)`（默认 false）、`.description(impl Into<String>)`（可见描述，同时是可访问描述）、`.body(impl Into<Element<M>>)`、`.actions(impl IntoIterator<Item = impl Into<Element<M>>>)`、`.size(DialogSize)`（`Sm`/`Md`/`Lg`，默认 `Md`）、`.show_close_button(bool)`（默认 false）、`.dismiss_on_escape(bool)`（默认 true）、`.dismiss_on_outside_press(bool)`（默认 true）、`.on_open_change`、`.on_dismiss`。`Dialog` 映射到 `Modal` 原语并转发这些属性与回调；`Modal::show_close_button` 保留为请求的一部分，关闭按钮由组件壳渲染。

尺寸上 `DialogSize` 的 `Sm`/`Md`/`Lg` 分别是 `space.10`（96dp）的 3、4、5 倍（内容宽 288/384/480dp），浮层表面内边距 `space.4` 叠加后宿主矩形宽 312/408/504dp，受视口安全区约束并居中；没有专用 `dialog.width` token。内容根是纵向 `Frame`（间距 `space.3`）：零高宽度标尺（`cells` 个 `space.10` 宽、0 高的 `Box` 组成的 `HStack`）、标题行（`Text::title` 加可选关闭按钮，间距 `space.2`、对齐居中）、可选描述（`Text::body`、Secondary、`Word` 换行）、可选 body、可选 actions 行（`HStack`、间距 `space.2`、对齐居中、Hug 左对齐，不加 Fill）。关闭按钮是 `Pressable`（`Role::Button`、名称「关闭」、`semantic_id("close")`、边长 `size.hit.min` 的居中方形、圆角 `radius.3`、装饰性 `IconGlyph::Close` Sm/Secondary、`focus_radius(radius.3)`）；其消息在组件构建时按关闭协议预先计算：设置 `on_dismiss` 时为 `on_dismiss(CloseButton)`，否则在有 `on_open_change` 时为 `on_open_change(false)`。actions 中的按钮各自发送消息，`Dialog` 不拦截也不重复发消息。

行为上它是模态：遮罩、焦点陷阱、背景 inert、Esc 按 `dismiss_on_escape` 关闭、点击遮罩按 `dismiss_on_outside_press` 关闭，关闭后焦点归还打开者（触发者或打开瞬间的焦点目标）；初始焦点取内容 lowering 顺序中第一个启用的可聚焦目标，`show_close_button(true)` 时标题行关闭按钮先于 body 与 actions，因此它是初始焦点，否则是 body/actions 中的首个可交互项（actions 顺序决定，破坏性动作放最后）。打开期间父层修改 `dismiss_on_escape` 或 `dismiss_on_outside_press` 不改变已打开浮层的策略，需关闭后重新打开才生效。`Dialog` 不持有触发者槽位，打开消息由页面在自身触发控件激活时发 `on_open_change(true)`；`opener` 由运行时取打开瞬间的焦点目标，`Dialog` 不在自身元素内注入触发者关系；加载中禁止重复提交由页面通过按钮的 `disabled`/`loading` 表达，焦点不因加载被销毁。语义上 `Modal` 合成 `Role::Dialog` 节点（名称=标题、描述=description、`states.modal=true`、动作 `Dismiss`、bounds 为宿主表面矩形，内容子树在 Dialog 作用域内），背景在模态期间从语义与焦点中隐藏/失效；焦点在模态内循环。`Dialog` 不用于简单轻量提示，不塞完整页面，嵌套模态遵循浮层栈规则。

### Toast

`Toast<M>` 表达短暂通知，`ToastHost<M>` 是宿主挂载点，两者映射到 `ToastSpec<M>`、`ToastHostState<M>` 与 `gelv_ui::overlays::ToastHost` 原语。`Toast::info`/`success`/`warning`/`danger(message: impl Into<String>)` 构造纯文本通知（`ToastTone` 为 `Info`/`Success`/`Warning`/`Danger`），链式 `.action(label, message)`（单槽位，后设覆盖先设）、`.dismissible(bool)`（默认 false，关闭按钮名称固定为「关闭通知」）；`Toast::validate() -> Result<(), UiError>` 校验空或仅空白消息（`Toast 消息不能为空`）与空动作标签（`Toast 动作标签不能为空（可访问名称来源）`），`Toast` 实现 `IntoToastSpec<M>` 供 `ToastHostState::push` 投递。`Toast` 不是元素节点，`Element::validate()` 不覆盖其内容，页面投递前调用 `Toast::validate()` 或保证入参合法；也可直接投递 `ToastSpec`。`ToastHost::new(state: ToastHostState<M>)` 链式 `.on_remove(impl Fn(ToastId, ToastEndReason) -> M + 'static)`，宿主节点在视图树中被运行时提升到 `layer.toast` 区域，不占普通布局。

队列与模态规则：可见堆叠至多 3 条，其余按到达顺序进入先进先出等待队列，容量 16 条（包含模态期间新投递而暂缓显示的可交互 Toast）；可见的 Toast 不会被后来者抢占，tone 不改变顺序，danger 也不插队；有可见位置空出时先补暂缓项（无模态时）再取等待队列中第一个当前可显示的项，补位后仍超过 16 条的等待队列丢弃最早的等待项（以宿主清理结束，不显示、不播报、不触发动作）。窗口中没有任何模态时所有等待项可显示；存在模态时只有无动作且无关闭按钮的信息型 Toast 可显示（位于 `layer.toast`、在模态之上出现并被播报、不进入模态焦点范围、不改变模态对后台的 inert），可交互等待项被跳过且保持相对顺序，等全部模态关闭后重新可显示。模态打开时已可见的可交互 Toast 立即退出可见堆叠，不触发动作，以冻结的剩余时长按原相对顺序进入暂缓区（至多 3 条，不占 16 条等待队列），全部模态关闭后优先于等待队列重新显示且不重播；已可见的信息型 Toast 在模态期间照常显示、播报与计时。`ToastHostState` 是可克隆共享的 `Rc<RefCell>` 句柄，`push` 与 `clear` 只入队，宿主在下一次 `tick` 按调用顺序消费（先处理上一 tick 进入 Closing 的条目退场，再处理可见条目超时，随后消费投递/清理操作，最后补位与容量裁剪）；有等待操作时 `next_deadline` 返回当前时刻以要求立即 tick。

时长与结束：无动作 Toast 默认 4 秒，带动作 Toast 8 秒，只有关闭按钮不延长默认时长；退场缺省 90ms（`motion.duration.fast`，运行时以主题值覆盖），减少动态效果下退场立即完成而不改计时与暂停规则。计时从首次进入可见堆叠开始，等待与暂缓期间不计时；指针在该 Toast 表面内、键盘焦点在该 Toast 的任一控件内或窗口失活/最小化时暂停，全部解除后从剩余时长继续。结束原因 `ToastEndReason` 为 `Timeout`（自动超时）、`Dismissed`（关闭按钮，或焦点在 Toast 控件内按 Esc）、`ActionTriggered`（动作激活，动作消息先发送一次再按此原因结束，不再另发用户关闭）、`HostCleared`（宿主清理 `clear()` 移除当前可见、等待、暂缓与退场项；等待队列满丢弃最早等待项）；`on_remove(id, reason)` 在每条 Toast 结束（含动作触发）时映射一次消息。结束立即进入 Closing，不再接受指针与键盘激活；退场结束才从宿主与语义树移除。

交互与焦点：Toast 整体不可聚焦、不是按钮、不抢焦点、不移动当前焦点、没有焦点陷阱；可交互 Toast 的动作按钮与关闭按钮（若有）是窗口焦点目标（焦点 id `toast-action:<id>`、`toast-close:<id>`，角色 `Button`，名称分别为动作标签与「关闭通知」），追加在窗口普通焦点顺序末尾，堆叠内按视觉从早到晚、每条内先动作后关闭；控件出现时不移动当前焦点，焦点进入该条时计时暂停并显示窗口级焦点环。按钮悬停/按下使用与控件相同的状态层与权重过渡（`motion.duration.fast` 加 standard，非二值，背景着色由状态层权重驱动）；指针在命中区内按下显示 pressed，在命中区内释放才激活一次（动作消息先于按 `ActionTriggered` 的移除，关闭按 `Dismissed`），按下后在按钮外释放或拖出取消且回到按钮不恢复，指针离开或窗口失焦清除悬停/按下；键盘 Enter/Space 与指针走同一 Toast 激活入口，Space 按住期间显示 pressed 且只激活一次；焦点在该条 Toast 内时 Esc 关闭这一条（不触发动作）。指针在 Toast 表面的消息或留白处按下不关闭 Toast。Toast 按钮没有 disabled/loading 状态入口，始终按启用处理；模态期间可交互 Toast 不显示，因此不会出现看得见却不可达的按钮。

无障碍与播报：播报等级由 tone 唯一决定，`Info`/`Success`/`Warning` 为 Polite，`Danger` 为 Assertive。每条 Toast 首次进入可见堆叠时，消息文本作为 Window 根下的 `Role::Text` 节点插入语义树（稳定 id `window/live-announcement-{id}`，名称=消息，`states.live` 为对应等级），同一批公告保留到新公告到达；等待、模态暂缓、队列满丢弃、暂缓后重新显示、移除都不播报，重渲染、悬停、聚焦、暂停与恢复也不重复播报；多条同时进入时各自成为独立节点，不把文本替换进同一节点。动作与关闭按钮合成 `Role::Button` 节点（`window/toast-action-{id}`、`window/toast-close-{id}`，动作 `Invoke`/`Focus`，bounds 取该条 Toast 内对应命中矩形，只对可见、可交互且可接收输入的条目生成），不属于 live 内容；Toast 自身没有独立的文本容器节点，状态图标对辅助技术隐藏。`ToastHostState<M>` 与 `ToastHost` 元素含 `Rc` 闭包，非 `Send`；`ViewSession` 要求状态与消息 `Send`，含 `ToastHostState` 的页面在真实窗口测试与样例中把宿主状态放在线程本地或使用受限路径，这是其类型边界。

### Spinner

`Spinner` 表示正在进行的非定量等待。`Spinner::new(name: impl Into<AccessibleName>)` 的名称必填，空或仅空白按 `AccessibleName` 规则在构造处 panic；链式 `.size(ControlSize)`（默认 `Md`，直径取 `size.icon.sm/md/lg` 即 16/20/24dp）、`.tone(StatusTone)`（`Neutral`、`Accent`（默认）、`Success`、`Warning`、`Danger`；`Neutral` 映射 `text.secondary`，其余映射对应语气 `*.default`）。它不泛型，展开为 `FocusScope`（`Role::Progress`、名称、`range = RangeValue::indeterminate(0.0, 1.0)`、`busy(true)`、`trap(false)`）包裹的圆环 `Frame`：边长固定为直径、居中、圆角 `radius.full`、边框 `border.subtle` / `border.2`、声明 `Activity::Spinner { color: 语气色 }`，中心是 `space.2`（4dp）的圆形 `Box`（语气色）。

圆环是低干扰的静态轨道，运行时以 `StandardTransition::ProgressLoop`（`slow` 加 `linear`，240ms 周期）的相位在内接圆上叠加约 90° 的旋转强调弧（弧宽等于边框线宽、不细于 1 物理像素、颜色为语气色，相位 0 从 12 点方向起顺时针）；中心点固定居中。活动期间由运行时连续帧节奏（16ms 调度量子）驱动，空闲与减少动态效果下不请求动画帧；减少动态效果下相位恒为 0（右上象限静态弧加中心点仍清晰表达忙碌），不旋转。`Spinner` 不抢焦点、不响应点击、不产生消息，也没有悬停或按压状态。

语义为 `Role::Progress`、名称、`busy` 状态与不确定范围（0..1 无当前值）；它不写入确定值，不参与 live 播报，也没有动作。读屏因此读到有名称的忙碌进度指示，而不是一个无名的转动图形。

### Progress

`Progress` 表示 0–100% 的确定或不确定进度。`Progress::new(name: impl Into<AccessibleName>)` 的名称必填（空或仅空白按 `AccessibleName` 规则 panic）；链式 `.value(f64)`（归一化到 `0.0..=1.0`，NaN 归 0、越界夹取）、`.indeterminate(bool)`（默认 false，忽略 value）、`.label(impl Into<String>)`（可选可见标签，位于轨道上方，`Text::label` Secondary，同时覆盖可访问名称）、`.size(ControlSize)`（默认 `Md`；轨道厚度 `Sm`/`Md`/`Lg` 为 `space.1`/`space.2`/`space.3` 即 2/4/8dp）、`.tone(StatusTone)`（默认 `Accent`，色彩映射与 `Spinner` 相同）。不设置 `.label` 时名称为 `new` 给出的名称；设置标签时标签文本是名称来源并覆盖原名称，因此标签是非空文本，空或仅空白标签会替代掉 `new` 的名称并让语义校验报告缺少可访问名称。

结构是 `FocusScope`（`Role::Progress`、名称、`trap(false)`）包裹纵向 `Frame`（间距 `space.1`、宽 `Fill(1)`）：可选标签与轨道行（`Frame`，宽 `Fill(1)`、高为尺寸 token、圆角 `radius.full`、背景 `bg.subtle`，内含进度段 `Box`）。确定模式按 `round(value × 100)` 得到 0–100 的整数：0 无填充段；不小于 100 为单段 `(1, true)`；其余为 `(filled, true)` 与 `(100 - filled, false)` 两段，宽度用水平 `FillWeight` 分配、高 `Fill(1)`、圆角 `radius.full`，填充段用语气色。确定模式随数据更新直接显示，不做值插值。

不确定模式静态兜底分段为 `(1, true)` / `(2, false)`（约 1/3 强调段），并在轨道 `Frame` 声明 `Activity::Indeterminate { fill: 语气色 }`：运行时以轨道底色重绘轨道并按 `ProgressLoop` 相位在轨道内滑动 1/3 宽的强调段（相位 0 停在左端，与静态分段一致）；减少动态效果下相位固定为 0 且不请求帧。确定与不确定模式都不自动回退到 0，也不转入动画的百分比伪造。

语义为 `Role::Progress`、名称、确定值范围（`RangeValue::new(value, 0.0, 1.0)`，即 now=归一化 value、min 0、max 1）或不确定范围（`RangeValue::indeterminate(0.0, 1.0)`）；没有动作、不进入 Tab 顺序、不产生 live 播报，`Progress` 不设置 `busy`（确定进度不是等待态，`Spinner` 才表达忙碌）。

### Badge

`Badge` 展示简短计数、状态或标签。构造器 `Badge::neutral`/`accent`/`success`/`warning`/`danger(text: impl Into<String>)` 选择变体，链式 `.dot(bool)` 添加可选的装饰性状态点（默认 false）；空或仅空白文本是静态诊断 `Badge 文本不能为空（含义由文本表达）`。它不泛型，展开为一行 `Frame`：间距 `space.1`、水平内边距 `space.3`、垂直内边距 `space.1`、圆角 `radius.full`、背景按变体选择，先放可选状态点（`space.2` 即 4dp 圆形，颜色与文字 tone 相同，装饰性隐藏），再接 `Text::caption` 文本并设相同 tone。变体配色为：`neutral` 用 `bg.subtle` 与 `Secondary`，`accent` 用 `accent.default` 与 `OnAccent`，`success`、`warning`、`danger` 分别用 `success.default`、`warning.default`、`danger.default` 与 `OnAccent`。

`Badge` 没有事件、不可聚焦，可以放在其他组件的 `trailing` 等槽位中而不改变它们的行为。作为纯文本与状态展示，其文本子节点进入语义树可读，装饰点不建节点；颜色之外由文字承担含义，计数徽标给出完整含义（如「3 个未读」）而不是孤立数字，状态徽标不能只靠点与颜色区分。

## 7. 组件共同的不变量

组件只使用 token、原语和公开组件，不读业务状态、文件与网络，不执行异步业务；图像解码、Toast 计时、滚动动画与活动指示相位由运行时承担，组件不持有定时器、不自行排帧。输入字段不校验、不修改文本、不清错、不移焦；字段错误只来自非空错误文本，错误出现时 invalid、错误描述与错误消息同源，禁用字段抑制错误并恢复说明。

几何在状态切换之间保持稳定：错误、校验、悬停、焦点、只读与禁用不改变标签与控件的 border box，字段消息区常驻并预留一行，错误超过一行才按行增高；图像盒子先于像素确定且在 empty/loading/loaded/error 与来源切换间不变；按钮、图标按钮、开关、复选框与单选项在 loading/invalid/disabled 下保持尺寸；`Dialog` 宽度由尺寸档固定；`Tabs` 只挂载选中面板，未选面板不占布局。

每一类语义事件只发出一次：一次激活一条消息，一次选择一次 `on_change`，一次提交一次 `on_submit`，一次关闭请求一条关闭消息，一条 Toast 结束一次 `on_remove`；disabled 与 loading 下不产生激活消息；焦点在 loading 中保持、在 disabled 中不被保留为可聚焦目标。所有可交互控件有完整键盘路径与可见焦点：焦点环由窗口级焦点层绘制且不被父裁剪吞掉，`Select` 的列表容器焦点环不被滚动区吞掉，roving 组只提供一个 Tab 停靠点，禁用项不参与 Tab 与 roving，模态内 Tab 循环、背景 inert。

状态不能只靠颜色表达：错误有文字与错误图标，复选框有选中圆点/混合横条，单选项有内点与外圈加粗，开关有滑块位置，进度有填充段与值域语义，徽标有文本，Toast 有文字与 live 播报，列表有选中标记与活动轮廓；装饰图标、装饰分隔与装饰点对辅助技术隐藏，信息性图标与图像有显式名称，装饰性文字由组件不上语义节点，或改用装饰图标承载。每个可交互语义节点都有非空名称，名称来源是可见标签或显式 `AccessibleName`，placeholder 不充当名称；语义关系（标签、描述、错误、控制、集合、范围、live）与当前呈现一致，不指向隐藏或缺失节点。

组件不承载产品业务规则：业务状态由页面持有与更新，反馈来自下一次渲染的属性或一条消息；组件没有测试暗门、没有绕过设计约束的特殊入口，页面不能通过组件传入任意颜色、尺寸、字体、间距、阴影或非语义参数。

## 8. 守卫与验证面

组件公开面由 `gelv_components/tests/api_surface.rs` 守卫：根导出快照固定为 80 个名字，全部模块私有，`PUBLIC_FILES` 为 26 个公开源文件，`STYLE_SURFACE_FILES` 为 22 个样式面文件，`FORBIDDEN_BASE_IDENTIFIERS` 列出 27 个禁止进入组件源码的底座标识符（公共源码中不出现 `gpui`、`gpui_platform`、`ElementId`、`IntoElement`、`AnyElement`、`Styled`、`Stateful` 等），签名白名单只允许 token 句柄、闭集、结构布尔、文本内容、子 `Element`、`Result`/`UiError` 与 `Progress::value` 的 `f64` 归一化进度值；README 的根导出清单由测试直接遍历 `src/lib.rs` 核对，清单与实现绑在同一来源。

编译期样例 `compile_fail` 与 `tests/ui/` 的 13 个 trybuild 用例中，7 个拒绝裸颜色、裸尺寸、裸间距、裸圆角、字符串 tone、不存在的样式入口与缺失名称的 `IconButton`，6 个覆盖各组件的公开调用形状（`VirtualList<K, M>` 的 pass 样例尚缺，见 [docs/todo.md](../../todo.md) 的已知缺口）。纯 CPU 的 `component_api_samples` 覆盖各组件完整调用形状、合法边界与错误文本表（包含 `Select` 重复标签的精确文本、`Tabs` 的五类诊断、`Menu` 空 key/重复 key，以及五个端到端组合样例：邮件列表、写邮件表单、删除确认框、三栏工作台与设置页）；`component_tokens` 在四个主题 profile 下构造全部组件并核对 `ControlSize`/`IconSize`/`ControlSize::icon_size` 与变体/尺寸/圆角/状态色 token 的解析和 `TextAreaHeight` 行高公式。

真实窗口行为测试按组件分组覆盖交互、焦点、指针与像素：按钮、图标按钮、列表行、标签页、复选框、开关、单选组、字段、文本输入、图像与虚拟列表（含 10,000 项惰性实现与回收）、`Select` 闭合与展开（含 10,000 项虚拟选项）、`Dialog`/`Popover`/`Menu`/`Tooltip`/`Toast` 的打开关闭协议与焦点归还，以及 `Spinner`/`Progress`/`Toast` 在完整动效与减少动态效果下的受控时钟帧与像素断言。`component_semantics` 在真实窗口的 `ViewSession` 中核对全部内核组件的角色、名称、值、状态、动作、关系、集合、范围与 bounds、焦点顺序，包括 `Select` 闭合态、`Menu`/`Popover` 的触发者 `expanded`/`controls`、`Dialog` 的模态与 `Dismiss`、`Toast` 的 live 公告与按钮、`Spinner`/`Progress` 的范围语义以及图像失败描述。`gelv_ui` 侧的 `focus`、`interaction`、`semantics`、`overlays`、`scroll`、`virtual_list`、`image`、`typography` 等测试与上述组件测试共同支撑交互原语、浮层运行时、滚动链、虚拟化与排版行为。

设计文档层由 `scripts/dev/check-docs.ps1` 交叉核对：脚本检查全部设计文档中的 106 个 token 完整 key、`gelv_ui` 与 `gelv_components` 根导出名是否以反引号出现、26 个内核组件在 `kernel-components.md` 中是否各有一个 `### 组件名` 小节且没有额外组件标题；本地 Markdown 链接的核对覆盖全部设计文档、根 `README.md`、`docs/README.md`、`docs/roadmap.md`、`docs/todo.md`、教程与过程记录（跳过代码围栏、外链与纯锚点，相对路径目标必须存在）；设计入口 README、教程索引与过程记录索引分别指向全部设计文档、全部教程与全部过程记录，根 `README.md` 与 `docs/README.md` 指向设计、教程、过程记录三个入口以及路线图与待办。
