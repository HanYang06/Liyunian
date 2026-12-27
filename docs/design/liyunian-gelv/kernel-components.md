# 内核组件

相关文档：[component-api.md](component-api.md) · [foundation-scope.md](foundation-scope.md) · 各子系统设计文档

## 1. 它是什么

内核组件是格律公开的基本组件词汇。它们由原语和 token 构成，产品无关，跨页面复用；页面只用它们与布局原语组合出具体界面。

不属于内核组件：邮件列表/阅读器、项目看板、时间线、命令面板、日历、数据表格、富文本编辑器、图表、设置页布局等。那些是产品组件或上层组合。

本文覆盖 v0 内核组件全集。新增内核组件要更新本文档与系列索引；页面不能自造与它们重复的基础控件。

## 2. 共同契约

### 2.1 API 形状

所有组件遵守 [component-api.md](component-api.md)：

- 构造函数表达“它是什么”；链式方法表达“怎样”和“发生什么”；槽位表达“里面有什么”。
- 变体、尺寸、语义状态用闭枚举/语义构造器；不接收裸颜色、裸字号、裸宽度、裸阴影。
- 事件按动作命名：on_press、on_change、on_submit、on_select、on_dismiss、on_open_change。组件发类型化事件，不执行异步业务。浮层的关闭请求遵循 [overlays.md](overlays.md) §6.2：组件设置了 on_dismiss 时只发 on_dismiss(reason)，否则发 on_open_change(false)；打开请求只走 on_open_change(true)。
- 父层控制业务状态（value、selected、disabled、loading、error）；组件只保留短暂表现状态和显式交互句柄（TextInputState、ScrollState、SplitState、VirtualListState、浮层打开状态等）。
- `Element<M>` 实现 `Clone`（共享同一份不可变节点）供组件把槽位捕获进 `Fn` 内容闭包；运行时身份按 access 路径/句柄/稳定 key 推导，不按节点指针。组件名与公开入口以 `gelv_components` 根导出为准；`gelv_components` 不定义第二套原语类型，节点种类仍只属于 `gelv_ui`。

### 2.2 尺寸

- 控件尺寸使用 ControlSize：sm、md、lg，对应 size.control.sm/md/lg 的高度 token。
- 图标尺寸使用 size.icon.sm/md/lg。
- 任何可点击目标不得小于 size.hit.min；视觉图形可以更小，命中区不能小。
- 组件不得自带未登记的固定宽度；宽度由父布局的 Fill/Hug、约束与属性决定。输入类默认可在表单中 Fill，按钮默认 Hug。

### 2.3 标签、帮助与错误

- TextField、TextArea、Select 等输入组件带统一的字段框架：可见标签、可选说明、错误文字。标签、说明、错误必须与其控件建立无障碍语义关联。
- 如果调用方选择不显示标签，仍必须提供可访问名称；placeholder 不能代替标签。
- 错误用颜色之外还提供文字与语义（aria-invalid/描述）；字段布局在错误出现时尽量不使相邻控件大幅跳动。
- IconButton 与无可见文本的控件必须传入可访问名称。实现上 `AccessibleName` 对空/仅空白在构造期拒绝（`new` 返回 `Result`，字面量 `From<&str>` 非法 panic）；`TextField`/`TextArea` 的标签行点击把焦点交给绑定输入（无角色 `Pressable` + `focus_text_input`，不进 Tab 顺序、不建语义节点、不发消息），`Select` 与 `RadioGroup` 的字段标签不委托输入句柄。
- 字段消息区固定使用 `type.caption` 一行高；实现用空文本占位（`Text::caption(" ")`）维持高度（`Text` 空串高度为 0）。错误行由装饰 `IconGlyph::Error`（Sm/Danger）+ `Text::caption` danger（`semantic_id("error")`、`semantic_live(Polite)`）组成；说明行是 `Text::caption` secondary（`semantic_id("description")`），标签是 `Text::label`（`semantic_id("label")`），必填标记是标签后的 4dp 圆点（danger；禁用时 border.subtle，不进入可访问名称/文本节点）。

### 2.4 状态

每个交互组件完整覆盖其适用状态：

~~~text
default / hover / pressed / focus-visible / disabled / selected / loading / invalid
~~~

状态值与绘制来自 token；不靠页面来补 hover 色。loading 与 disabled 要阻止重复激活。焦点环完整可见，见 [focus-keyboard.md](focus-keyboard.md)。所有事件在 disabled 下不触发。

### 2.5 语义

每个组件生成正确的无障碍角色、名称、状态与动作，见 [accessibility.md](accessibility.md)。视觉文本与语义名称一致；装饰图标隐藏；信息图标提供名称或替代文字。

## 3. 展示组件

### Text

- 作用：展示静态纯文本；由排版层排版，`gelv_components` 原样重导出 `gelv_ui::Text`。
- 构造：`Text::heading/title/body/bodystrong/label/caption/code(impl Into<String>)`，对应七种 `type.*` 角色。
- 可调：tone（`TextTone`：primary、secondary、muted、disabled、onAccent、inverse、danger 等语义色；`onAccent` 取 `color.text.onaccent`）、align（Start/Center/End）、wrap（NoWrap/Word/Anywhere）、`max_lines`（`max_lines(0)` 是非法值：经 `Element::validate()` 报「Text 的 max_lines 必须 ≥ 1」；直接排版对 0 按 1 行夹取）、overflow（Clip/Ellipsis）。
- 事件：无；不可聚焦；不接受编辑输入。需要可编辑用文本输入组件，需要可点击用 Button。
- 无障碍：静态文本由运行时显式建立 `Text`/`Heading` 语义节点（GPUI 不自动暴露绘制文字）；`Text` 原语不提供装饰性隐藏，需要装饰性隐藏的文字由组件不上语义节点或使用装饰图标。Tone 不改变语义角色，disabled tone 不能替代真正禁用控件。
- 布局与绘制：`Text` 作为 `ViewHost` 根由适配层按视口宽绘制；布局内的 `Text` 叶由运行时 `TextMeasure` 排版并记录换行上界，绘制使用同一上界与 f64 应用缩放重排（见 typography.md §5）。

### Icon

- 作用：展示矢量图标；`gelv_components::Icon`（非泛型）展开为 `gelv_ui::icons::IconGlyph`，图标名闭集是 `gelv_ui::Icon` 并重导出为 `IconName`。
- 构造：`Icon::new(IconName)`（14 个 v0 名字的关联常量如 `Icon::Close`/`Icon::Warning`），`.size(IconSize)`（Sm/Md/Lg，映射 `size.icon.*`）、`.tone(TextTone)`、`.accessible_name(impl Into<AccessibleName>)`。
- 颜色：由 `TextTone` 选 `color.text.*`；缺省继承所在控件内容闭包的 tone；控件内容闭包可随 `InteractionState` 改 tone。
- 事件：无；不可聚焦。可点击图标必须用 IconButton。
- 无障碍：默认装饰性（对辅助技术隐藏）；设置 `accessible_name` 后成为信息性图标（`Role::Image` + 显式名称，无动作、不可聚焦，bounds 为最终 border box 物理像素）；`IconGlyph::decorative(false)` 而无名称是静态诊断。图标登记名不会自动成为可访问名称。图标不是按钮。
- 约束：一套统一的网格、描边与光学对齐规则（见 icon-set.md）；不得把 emoji 当系统图标使用；图标集可以按需扩充，但大小、对齐与语义命名统一。

### Image

- 作用：显示位图或矢量图像，支持头像、插图、附件预览等；`gelv_components::Image<M>` 一对一转发 `gelv_ui::image::ImageView<M>`。
- 构造：`Image::new(ImageSource, alt: impl Into<AccessibleName>)`（信息性，alt 非空）或 `Image::decorative(ImageSource)`；链式 `.fit(ImageFit)`（Cover/Contain/Original；默认 Cover）、`.radius(Token<Length>)`（默认 `radius.3`）、`.width(SizeRule)`/`.height(SizeRule)`（默认 Hug）、`.on_load(M)`/`.on_error(M)`。
- 尺寸：布局盒子先于像素确定（显式规则/来源逻辑尺寸/已缓存元数据）；无法确定时挂载期返回可读 `UiError`「Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源」。盒子在 empty/loading/loaded/error 与来源切换之间不变。
- 状态：empty（无来源，不画占位）、loading（语义中性表面，不闪烁）、loaded（按适合模式绘制）、error（同一盒子内的失败占位：`error` 图标与空间允许时的「无法加载图片」短文案；极小盒只保留图标）。error 占位由适配层绘制，盒子不随状态改变。
- 事件：无业务事件；`on_load`/`on_error` 每个来源请求至多一次（缓存命中直接 loaded 也可能发一次 on_load；卸载/切源后不交付旧事件）。不可聚焦、无点击、不进入 Tab 顺序。
- 约束：解码异步、不阻塞 UI；卸载/切源取消；大图/远程图策略在上层；图像只接受语义色/样式，不因主题改变内容；`Image` 组件不提供空来源构造器（空状态由运行时/上层组合）。
- 无障碍：信息性图像以 `Role::Image` + alt 名称在全部状态保留；装饰性（或空 alt）隐藏；加载与失败不触发 live 播报。当前 error 态没有额外的「加载失败」非 live 描述（语义缺口，见 image-assets.md §8）。

### Surface

- 作用：统一背景、边界、圆角与抬升的容器，是所有面板/卡片/浮层表面的基础。
- 构造：`Surface<M>::flat()/raised()/overlay()/modal()`，链式 `.padding(Token<Length>)`、`.clip(bool)`、`.width(SizeRule)`、`.height(SizeRule)`、`.child(impl Into<Element<M>>)`。
- 变体：按 elevation 等级选择（flat、raised、overlay、modal），同时应用配对 surface 与 border token（经 `Box::elevation` 解析）；不单独拼背景色与阴影。
- 子项：任意内容；可按圆角裁剪。事件：无交互事件；不可点击。需要点击的卡片由上层组合交互元素。
- 无障碍：无独立角色，除非带语义标题成为 Group；不因有背景就成为按钮。

### Divider

- 作用：分隔视觉区域。
- 构造：`Divider::horizontal()/vertical()`（线宽/颜色取语义 token）、`.inset(Token<Length>)`、`.decorative(bool)`（默认 false：以 `FocusScope` + `Role::Separator` 暴露分隔语义；`decorative(true)` 时隐藏语义）。
- 属性：水平/垂直、线宽/颜色语义角色、可选 inset。不可聚焦，不承载文字（带标签的分隔不是 v0 内核）。
- 无障碍：有分隔语义时暴露 `Role::Separator`（名称可来自 `divider_name` 等上层）；纯装饰可隐藏；`Role::Separator` 的动作表为空（没有 Focus 动作）。

## 4. 操作组件

### Button

- 作用：触发一次动作。
- 构造：`Button<M>::primary/secondary/quiet/danger(label: impl Into<String>)`；链式 `.size(ControlSize)`（默认 Md）、`.disabled(bool)`、`.loading(bool)`、`.leading_icon(IconName)`、`.trailing_icon(IconName)`、`.width(SizeRule)`（默认 Hug）、`.on_press(M)`。
- 变体/尺寸：primary、secondary、quiet、danger；sm、md、lg（高度 `size.control.*`，内边距/半径/图标槽由 `ControlSize` 映射）。
- 解剖：文本 label（`Text::label`）；可选前置/后置图标槽（装饰性 `IconGlyph`）；loading 时保持稳定尺寸与焦点、暴露忙态状态（`busy`）、显示静态忙态圆点（不旋转），阻止激活。
- 状态：default、hover、pressed、focus-visible、disabled、loading。状态层由运行时对 primary/danger/secondary 的底色表面叠画（hover/pressed 语义组状态色或共享状态层，disabled 到 `bg.disabled`）；quiet 无底色，由内容闭包直接按 `InteractionState` 选 `state.hover`/`state.pressed`。
- 事件：`on_press` 每次激活恰好一次；loading 或 disabled 时不触发、不产生消息；按下时焦点不丢失。
- 键盘：Tab 可聚焦；Enter 立即激活；Space 按下显示 pressed，在按钮内释放才激活。
- 约束：标签是文本，不接受任意 UI 子树；需要复杂内容用布局组合或上层产品组件。没有 toggle 语义。空标签是静态诊断「Button 标签不能为空（可访问名称来源）；无文字按钮请用 IconButton」。
- 无障碍：`Role::Button`；名称来自 label；loading 时暴露 busy；图标装饰隐藏。

### IconButton

- 作用：无文本的图标动作按钮。
- 构造：`IconButton<M>::new/primary/secondary/quiet/danger(icon: IconName, name: impl Into<AccessibleName>)`；链式 `.size(ControlSize)`、`.disabled(bool)`、`.loading(bool)`、`.tooltip(impl Into<String>)`、`.width(SizeRule)`、`.on_press(M)`。
- 变体、尺寸、状态、事件、键盘：与 Button 相同；图标尺寸由 `ControlSize` 映射到 `size.icon.*`，loading 使用与 Button 相同的忙态表达。
- 约束：必须提供非空名称（`AccessibleName` 对空/空白在构造期拒绝）；tooltip 只记录文本（`tooltip_text()`），不替代名称；命中区是边长为 `size.control.*` 的正方形且不小于 `size.hit.min`；没有可见名称时不能静默发布。
- 无障碍：`Role::Button`；可访问名称显式给出；图标本身装饰隐藏。

## 5. 输入组件

所有输入组件共用字段框架与 `TextInputState`/受控值模型，遵守 [text-input.md](text-input.md)。组件局部静态诊断统一用可读中文；空标签为「<组件> 缺少标签（可访问名称来源）」。

### TextField

- 作用：单行纯文本输入。
- 构造：`TextField<M>::new(label: impl Into<String>, state: TextInputState)`；链式 `.description(impl Into<String>)`、`.error(impl Into<Option<String>>)`、`.placeholder(impl Into<String>)`、`.required(bool)`、`.read_only(bool)`、`.disabled(bool)`、`.size(ControlSize)`（默认 Md）、`.show_label(bool)`（默认 true）、`.leading_icon(IconName)`、`.trailing_icon(IconName)`、`.clearable(bool)`、`.on_change(M)`（无载荷，已提交文本变化）、`.on_submit(M)`、`.on_focus(M)`、`.on_blur(M)`。
- 状态：default、hover、focus-visible、disabled、readOnly、invalid；字段框架提供标签/说明/错误与 invalid/required 语义，`TextInput` 提供编辑、光标/选区、IME、只读/禁用。
- 行为：单行 Enter 提交 `on_submit`，Tab 离开，不清除文本；剪贴板换行与制表符归约为空格；`clearable` 仅在未禁用、未只读、当前文本非空且已设 `on_change` 时显示清除按钮（`Role::Button`、名称「清除输入」、`semantic_id("clear")`），激活调用 `replace_text_with_history("")` 并发一次 `on_change`（不重复发）；清除按钮可聚焦，点击会把焦点从输入移到按钮（`on_blur` 一次）。标签点击把焦点交给绑定输入（`Pressable` + `focus_text_input`，不进 Tab 顺序、不发消息）；`show_label(false)` 时省略标签节点但名称仍由 `label` 提供（`TextInput::name`），不设 `labelled_by`。
- 诊断：`TextField 缺少标签（可访问名称来源）`、`TextField 需要 TextInputState::single_line()，收到多行状态`。
- 无障碍：`Role::TextInput`（单行）；名称来自 label；invalid/readOnly/required/disabled 状态与错误关系；清除按钮有名称；placeholder 不进入名称。

### TextArea

- 作用：多行纯文本输入。
- 构造：`TextArea<M>::new(label, state)`；链式 `.description`、`.error`、`.placeholder`、`.height(TextAreaHeight)`（默认 `rows(3)`）、`.required`、`.read_only`、`.disabled`、`.size(ControlSize)`、`.show_label`、`.on_change(M)`、`.on_submit(M)`、`.on_focus(M)`、`.on_blur(M)`。
- `TextAreaHeight`：`rows(n)`（0 归一为 1）固定可见行数；`auto_grow(min_rows, max_rows)`（min≥1、max≥min 夹取）自动增高到最大行数。组件把行数范围交给 `TextInput::min_rows/max_rows`，运行时按真实主题 `type.body` 行高换算输入叶 min/max 高度；外框高度 = 输入叶高度 + 上下 `space.2` + 上下 `border.1`（真实主题 3 行 = 66dp 叶、76dp 外框）。
 - 行为：Enter 插入换行；主修饰键（Ctrl/Cmd）+Enter 在设了 `on_submit` 且非组字时发出一次 `on_submit`（不插入换行、不改文本、不发 on_change）；内容超过可见行上限（AutoGrow 超 `max_rows` 或固定 `rows`）后由输入内部纵向 `ScrollState` 承载滚动：滚轮指针在输入内容区内先滚输入、到边界后的剩余量交给外层滚动链；键盘移动/编辑后光标最小必要滚入内部视口（不居中）；向上/或聚焦时内容被用户滚出可见区时不强制回滚；外层 `ScrollArea` 的焦点/光标滚入按可见光标矩形计算；输入叶与外框高度始终由行数范围决定，不随内容增长。v0 不提供手工拖拽改大小；Tab 走焦点顺序；标签点击同样聚焦绑定输入。
- 事件：`on_change`（已提交文本变化）、`on_submit`、`on_focus`、`on_blur`。
- 诊断：`TextArea 缺少标签（可访问名称来源）`、`TextArea 需要 TextInputState::multiline()，收到单行状态`。
- 无障碍：`Role::MultilineTextInput`；其余同 TextField（名称、值、选区平台桥接点、只读/无效/必填/禁用状态与关系）。

### Checkbox

- 作用：选择一个或多个独立选项。
- 构造：`Checkbox<M>::new(label: impl Into<String>)`；链式 `.checked(bool)`、`.indeterminate(bool)`、`.disabled(bool)`、`.invalid(bool)`、`.size(ControlSize)`、`.on_change(impl Fn(bool) -> M + 'static)`。
- 事件：`on_change(next: bool)`；indeterminate（优先于 checked 呈 `ToggleState::Mixed`）激活时下一次值为 `true`（即使当时 `checked=true`）；没有绑 `on_change` 时不注册激活，组件不自行改值。点击标签/控件与 Space 切换；指针按下显示 pressed、命中区内释放激活、拖出取消。
- 视觉：指示器用 Box 几何自绘（选中圆点/混合横条，不依赖 `IconGlyph` 绘制）；`size.icon.*` 边长、命中带高度 ≥ `size.control.*`；invalid 边框 `danger.default`；状态色按 accent/state 语义组。
- 无障碍：`Role::CheckBox`；名称来自 label；`checked` 三态准确（`checked`/`mixed`）；`invalid`/`disabled` 状态；标签可见文本不重复产生语义节点。
- 诊断：`Checkbox 缺少标签（可访问名称来源）`。

### RadioGroup

- 作用：一组互斥选项中选择一个。公开名是 `RadioGroup<V, M>`、`RadioOption<V>` 与 `RadioGroupDirection::{Vertical, Horizontal}`（`V: Clone + PartialEq + 'static`，不要求 `Debug`）。
- 构造：`RadioGroup::new(label, value: Option<V>, options: impl IntoIterator<Item = RadioOption<V>>)`；链式 `.description(impl Into<String>)`、`.error(impl Into<Option<String>>)`、`.required(bool)`、`.disabled(bool)`、`.direction(RadioGroupDirection)`（默认 Vertical）、`.size(ControlSize)`、`.on_change(impl Fn(V) -> M + 'static)`。`RadioOption::new(value, label)` + `.disabled(bool)`。
- 绑定与事件：组是受控的，`value` 可为空；属性变化与重渲染不触发 `on_change`；选中项被点击/Space/方向键落到已选项都不发事件也不取消选中；未选中项才有激活（发一次 `on_change(该值)`）；整组或项禁用不产生事件。当前值不在选项集合时呈无选中。
- 键盘：组是一个 `FocusScope`（`Role::RadioGroup`、名称=label、`RovingFocus::new(RovingAxis::Both, RovingActivation::FollowFocus).wrap(true).home_end(false).typeahead(false)`、`trap(false)`）；Tab 进入组停在选中且启用项（无选中则首个启用项），方向键（上下左右）移动并同时选择（`FollowFocus`）、跳过禁用项、首尾环绕；Space 选中焦点项；Home/End/typeahead 不绑定；Enter 不选择不取消。
- 指针：命中区内按下/释放选择（与当前值不同才发 `on_change`），拖出取消；已选项只聚焦不发消息；禁用项不接收；指针聚焦按焦点可见性规则决定焦点环。
- 视觉：选项行 min-height `size.control.*`、gap `space.3`；指示器边长 `size.icon.*`、外圈 1dp（选中 `accent.*` 2dp）、选中内点 8dp；纵向 `VStack` gap `space.3` 且行 Fill(1)，横向 `HStack` gap `space.5` 且行 Hug 不折行；默认/悬停/按下/选中/禁用/焦点环状态与 invalid 错误行由字段框架 + 状态层提供。
- 无障碍：组 `Role::RadioGroup` 带名称、描述、`required`/`invalid`/`disabled` 状态（`FocusScope` 状态入口）；每项 `Role::RadioButton` 带名称、`checked`/`selected`（两者都由受控 value 决定）、`disabled`、焦点状态；组错误消息是唯一 polite live 播报者；`options` 的“第几项/共几项”集合语义尚未接线（当前语义快照只含角色/名称/状态/动作）。
- 诊断：`RadioGroup 缺少标签（可访问名称来源）`、`RadioGroup 缺少选项`、`RadioGroup 选项标签不能为空（可访问名称来源）`、重复值 `RadioGroup 选项值重复：第 i 项与第 j 项`（从 1 起，按选项声明序号；因 `V` 无 `Debug` 约束不使用值的 Debug 摘要）。

### Switch

- 作用：立即生效的布尔设置。
- 构造：`Switch<M>::new(label: impl Into<String>)`；链式 `.checked(bool)`、`.disabled(bool)`、`.invalid(bool)`、`.size(ControlSize)`、`.on_change(impl Fn(bool) -> M + 'static)`。
- 事件：`on_change(next)`；点击/标签与 Space 切换；无 `on_change` 时不注册激活。轨道与滑块用 Box/Frame 几何绘制（轨道宽 Sm 32dp / Md·Lg 48dp、高 `size.icon.*`，滑块 12/16dp）；状态色按 accent/state/disabled 语义组，invalid 轨道边框 danger。
- 诊断：`Switch 缺少标签（可访问名称来源）`。
- 无障碍：`Role::Switch`；名称来自 label；`checked`/`invalid`/`disabled` 状态准确。用于立即生效的设置；需要提交的表单选择用 Checkbox。

### Select

- 作用：从一组选项选一个值。公开名是 `Select<V, M>` 与 `SelectOption<V>`（`V: Clone + PartialEq + 'static`）。
- 构造：`Select::new(label, value: Option<V>, options: impl IntoIterator<Item = SelectOption<V>>)`；链式 `.placeholder(impl Into<String>)`、`.description`、`.error(impl Into<Option<String>>)`、`.required(bool)`、`.read_only(bool)`、`.disabled(bool)`、`.size(ControlSize)`、`.show_label(bool)`、`.open(bool)`（默认 false）、`.on_change(impl Fn(V) -> M + 'static)`、`.on_open_change(impl Fn(bool) -> M + 'static)`。`SelectOption::new(value, label)` + `.disabled(bool)`。
- 触发控件：`Pressable`（`Role::ComboBox` → `FocusRole::ComboBox`、`expanded(open)`、`required`/`read_only`/`disabled`/`invalid`、`value(选中标签)`、`semantic_id("trigger")`、`labelled_by("label")`、有效说明时 `described_by("description")`、错误时 `error_message("error")`、展开时 `controls("listbox")`、`focusable(!disabled)`、`focus_radius(radius.3)`）；内容是字段外框（高 `size.control.*`、内边距随档位、`radius.3`、`bg.surface`/`border.default`，invalid `danger.default`，禁用 `bg.disabled`/`border.subtle`）+ 当前值标签或 placeholder（`Text::body` NoWrap + Ellipsis + `max_lines(1)`）+ `Spacer` + 装饰 `IconGlyph::ChevronDown`（Sm、Secondary/Disabled）。闭合时 Enter/Space/指针激活触发控件 → `on_open_change(true)`；关闭态 Up/Down 由 `FocusModel` 的 `KeyCommand::Expand` 走同一打开请求并在列表打开后从初始活动项前进一步（↑ 后退）一步；`disabled`/`read_only` 强制不展开、不注册打开请求、不产生事件；`open` 时点击触发按钮由浮层 `TriggerActivated` 发 `on_open_change(false)`。字段标签行是无角色 `Pressable`（`focusable(false)` + `focus_next(true)`）：点击标签只把焦点移到同一容器内之后的启用可聚焦控件（触发控件），不打开列表、不产生消息。
- 展开内容：`Popup`（`open(open && !disabled && !read_only)`、默认 Bottom/Start、外部点击关闭、`focus_content(true)`）；列表是 `FocusScope`（`Role::ListBox`、名称=label、`semantic_id("listbox")`、`roving(RovingFocus::new(Vertical, OnConfirm).wrap(true).home_end(true).typeahead(true))`、`trap(false)`、`focus_ring(radius.3)` 容器焦点环）包一列（`Frame::column` 宽 Fill）：`VirtualList`（`auto_scope(false)`、`item_height(VirtualItemHeight::fixed(size.control.*))`、`height(SizeRule::Hug)` 按内容总高度收缩并夹到浮层安全区、默认 overscan 4、`typeahead` 按逻辑索引给完整可见标签且禁用索引返回 `None`、`selected_key` 为选中且启用项优先否则首个启用项的标签、`reveal_initial_active(true)`）+（全部选项禁用时）一个零尺寸无角色可聚焦焦点槽；每项 `Pressable`（`Role::ListBoxOption`、名称=完整标签、`selected`=已提交值、`disabled`、`focusable(!disabled)`、`focus_radius(radius.2)`），行高 `size.control.*`、宽 Fill（命中区覆盖整行），行首固定 `size.icon.sm` 标记槽（选中放装饰 `IconGlyph::Check`，未选中留空）、单行省略标签；选中底色 `state.selected`（禁用保留），悬停/按下共享状态层，活动项（焦点成员）额外 `accent.default` 轮廓；焦点环画在列表容器边缘（`FocusScope::focus_ring`，域内成员不再重复画环，不被滚动裁剪吞掉）。
- 键盘/指针与提交/关闭协议（单次激活只产生一条页面消息）：打开时焦点进入列表并落在初始活动项（当前选中且启用项，否则首个启用项）且打开前已最小滚入视野；方向键/Home/End 按 roving 配置环绕、跨全量逻辑项跳过禁用项、只移动活动项不提交（PageUp/PageDown 在 Listbox 不绑定）；typeahead 按完整可见标签前缀匹配（1 秒缓冲、忽略大小写、同字符循环、禁用跳过、环绕、只移动不提交），非字符键/指针按下/浮层关闭与再次打开清空缓冲；指针悬停把启用项设为活动项（移出后保留），按下/释放提交、拖出取消；Enter/Space 或点击启用项激活选项：若值不同于当前值且设了 `on_change`，只发 `on_change(V)`（页面 `update` 应同时把 `open` 置 false，与 Menu `on_select` 同型）；若未设 `on_change` 或提交当前同值，只发 `on_open_change(false)` 关闭；Esc/外部点击/Tab 离开/再次点击触发控件由浮层运行时各发一次 `on_open_change(false)`；Tab/Shift+Tab 离开把焦点继续到触发控件的下一个/上一个窗口 Tab 目标，其余关闭把焦点归还触发控件。禁用项不成为活动项、不参与 typeahead、不可提交；全部禁用时没有活动项（焦点槽承接焦点：Enter/Space 无效，Esc/Tab 仍关闭）。
- 诊断：`Select 缺少标签（可访问名称来源）`、`Select 缺少选项`、`Select 选项标签不能为空（可访问名称来源）`、`Select 选项值重复：第 i 项与第 j 项`、`Select 选项标签重复：第 i 项与第 j 项（<label>）`（重复标签按去空白后比较，诊断带标签原文）。当前值不在选项集合时显示 placeholder（不报错）；空选项集是作者错误。`read_only` 可聚焦但不可修改/不展开；`disabled` 抑制错误并显示说明。
- 当前实现边界（列于 listbox.md §11 与过程记录）：`Select` 每次构建新建 `VirtualListState`（内含共享 `ScrollState`）：页面重建或重开时列表从选中项（否则首个启用项）重新开始并滚入视野，打开期间滚动/键盘/悬停不重建页面所以状态保持；全部禁用列表的焦点槽无角色不建语义节点，语义树 `focus` 此时为 `None`（实际焦点在焦点槽上）；`controls("listbox")` 只在展开时挂（关闭的浮层内容按可见性隐藏出语义树，关系不能指向隐藏节点）；提交异值仍只发 `on_change(V)`（页面同时关闭，见上）；列表不提供分组、多选、筛选搜索、图标/说明、嵌套。
- 无障碍：触发者 `Role::ComboBox`（`expanded`、值、必填/只读/禁用/无效状态、展开时 `controls` 指向 listbox）；列表 `Role::ListBox`（名称=字段标签、`Collection::container(选项数)`），选项 `Role::ListBoxOption`（完整标签、`selected`、`disabled`、`Collection::item(总数, 逻辑索引)`；虚拟化下只实现视口 ± overscan 附近项但总数/序号不丢）；活动项是聚焦的选项目标，读屏随焦点读取其名称/位置/选中状态，不产生 live 播报。

## 6. 组织与集合组件

### Tabs

- 作用：在同一上下文切换并列内容视图。
- 构造：`Tabs<K, M>::new(selected: K, tabs: impl IntoIterator<Item = TabItem<K, M>>)`；链式 `.label(impl Into<AccessibleName>)`、`.size(ControlSize)`、`.width(SizeRule)`、`.height(SizeRule)`、`.on_change(impl Fn(K) -> M + 'static)`。`TabItem<K, M>::new(key, label)` + `.icon(IconName)` + `.disabled(bool)` + `.panel(impl Into<Element<M>>)`。
- 行为：选中 key 由父层持有；标签条是 `FocusScope`（`Role::TabList`，可选名称）+ 横向 `FollowFocus` roving（Tab 进入选中标签、左右方向键移动并自动激活、Home/End 到首尾、`wrap(true)`、`home_end(true)`、`typeahead(false)`）；每个标签是 `Pressable`（`Role::Tab`、名称=label、`selected`、`disabled`、`focusable(!disabled)`、`focus_radius(radius.3)`）；标签激活发 `on_change(key)` 一次（只在激活另一个启用标签时）；只挂载选中标签的面板，未选面板不布局、不绑定句柄、不参与命中与语义；面板的短暂状态不跨切换保留（需要保留的业务状态由页面句柄持有）。
- 诊断（按优先级）：`Tabs 至少需要一个标签`、`TabItem 标签不能为空（可访问名称来源）`、`Tabs 标签 key 重复`、`Tabs 选中 key 不在标签集合`、`Tabs 选中标签缺少面板`。
- 无障碍：`tablist`/`tab`/`tabpanel` 角色、`selected` 状态、标签与面板关联（面板语义 id 为 `tab-panel-{i}`）；没有鼠标专属操作。

### ListRow

- 作用：列表/集合中的一行，用来排版条目内容并表达选中、激活。
- 构造：`ListRow<M>::new(title: impl Into<String>)`；链式 `.leading(impl Into<Element<M>>)`、`.description(impl Into<String>)`、`.meta(impl Into<String>)`、`.trailing(impl Into<Element<M>>)`、`.selected(bool)`、`.disabled(bool)`、`.fixed_height(Token<Length>)`、`.on_press(M)`。
- 解剖：`title`/`description`/`meta` 是纯文本字段（title 必需且是行名称来源，全部单行省略：`TextWrap::NoWrap` + `max_lines(1)` + `Ellipsis`）；`leading`/`trailing` 是命名槽位，可放头像、图标或行内动作；行根基础高度 `space.8`（48dp）、`padding_x space.4`、`padding_y space.3`、gap `space.3`、圆角 `radius.2`；文本列以 `Fill(1)` 吃掉剩余水平空间，把 `meta`/`trailing` 推到行尾；`fixed_height` 覆盖高度规则。
- 行为：有 `on_press` 时是 `Pressable`（`Role::ListItem`、名称=title、`selected`/`disabled`、`focusable(!disabled)`），Enter/Space 或指针激活发一次 `on_press`（disabled/无 on_press 不激活）；无 `on_press` 时是静态 `Frame` 行，不显示可按压反馈。disabled 时文本 tone Disabled。
- 无障碍：交互行是 `ListItem`（可按压时由 `Pressable` 提供角色、名称、选中/禁用状态与焦点）；静态行不产生交互语义，只有文本节点；在 `VirtualList` 中由列表的 roving 托管，行不各自成为额外的 Tab 停靠点。
- 诊断：`ListRow 标题不能为空（可访问名称来源）`。

### ScrollArea

- 作用：滚动视口组件，机制见 [scrolling.md](scrolling.md)。
- 构造：`ScrollArea<M>::new(ScrollState)` + `.axis(ScrollAxis)`（默认 `Vertical`）、`.scrollbar(ScrollBarVisibility)`（默认 `Auto`）、`.width(SizeRule)`/`.height(SizeRule)`（默认 `Fill(1)`）、`.on_scroll(M)`、`.child(impl Into<Element<M>>)`；`gelv_components` 根重导出 `ScrollArea`/`ScrollState`/`ScrollAxis`/`ScrollBarVisibility`/`ScrollAlign`。
- 诊断：缺内容时 `validate()` 返回「ScrollArea 缺少内容」；在无界轴声明 Fill 报告布局溢出诊断（`Overflow.unbounded_fill`）。
- 无障碍与限制：滚动条 overlay 不占布局；滚轮/键盘/滚动条拖动/程序化滚动共用同一 `ScrollState`；`on_scroll` 帧末入队；焦点目标 `scroll:<handle>` 尚无独立语义节点（可滚动范围/偏移 UIA 未接）。

### VirtualList

- 作用：大列表的虚拟化容器，机制见 [scrolling.md](scrolling.md)。
- 构造：`VirtualList<K, M>::new(count, key_at: impl Fn(usize) -> K + 'static)` + `.item(build: impl Fn(usize) -> Element<M> + 'static)` + `.state(VirtualListState<K>)` + `.item_height(VirtualItemHeight)`（默认 `Estimated(tokens::SPACE_10)` = 96dp）+ `.selected_key(Option<K>)` + `.overscan(usize)`（默认 4）+ `.width(SizeRule)`/`.height(SizeRule)`（默认 `Fill(1)`；`height(Hug)` 按内容总高度并夹到可用高度）+ `.auto_scope(bool)`（默认 true：自动包 `FocusScope(Role::List)`；false 时不包，由调用方自带作用域，如 Select 的 ListBox）+ `.typeahead(impl Fn(usize) -> Option<String> + 'static)`（惰性可见标签来源：`Some` 可匹配、`None` 跳过，按逻辑索引调用）+ `.reveal_initial_active(bool)`（默认 false：`selected_key` 作为初始活动项时首帧最小滚入视野）；`gelv_components` 根重导出 `VirtualList` 与 `VirtualListState`/`VirtualItemHeight`。
- 诊断（按 item → state 顺序报第一条）：`VirtualList 缺少 item 构建器`、`VirtualList 缺少 VirtualListState`；运行期实现窗口内重复 key 报 `VirtualList key 重复：index i 与 index j`。
- 行为：只实现视口可见 ± overscan 与固定项（活动/焦点/IME/锚点）；未实现项只保留计数与估计高度（`Collection` 总数仍为逻辑项数）；`Estimated` 按实测回填并在 `PendingCorrection` 时修正一次，`Fixed` 忽略回填；稳定 key 身份段 `/@<id>` 使回收重实现后身份不变；默认 `FocusScope(Role::List)` 承载 roving，方向键/Home/End/PageUp/PageDown 只移动活动项并最小必要滚入（默认首尾夹取、Page 按可见行数、跳过当前实现窗口内禁用行），Enter/Space 或指针激活行的 `Pressable::on_press`（行自身 `on_press` 是消息来源，无列表级事件）；`selected_key` 用于 roving 初始落点与集合语义；集合容器 `Collection` 落在最近的活动 `FocusScope` 语义节点（`auto_scope(false)` 时是外层作用域，如 ListBox）；支持在浮层内容（Popup/Modal 内容树）内使用（与基础树同一惰性实现/回收/滚入/集合语义）；只支持纵向虚拟化，无滚动条 builder（固定 `Auto`）。设置 `typeahead` 后，列表项聚焦时字符键进入 1 秒缓冲 typeahead（匹配完整可见标签、忽略大小写前缀、环绕、同字符循环、跳过 `None` 项），方向键/Home/End 也跨全量逻辑项跳过 `None` 项；处于 `Role::ListBox` roving 作用域内时 PageUp/PageDown 不绑定活动项移动、按 roving 配置环绕、指针悬停把启用项设为活动项（指针移出保留）。项需自身可聚焦才能成为活动焦点落点。
- 无障碍：`List`/`ListBox` 容器与实现项带 `Collection`（总数/逻辑索引）；未实现项不建节点但计数不丢；roving 活动项通过行根 `Pressable` 焦点/选中暴露。

### SplitPane

- 作用：带可拖拽分隔条的双窗格布局，机制见 [layout-responsive.md](layout-responsive.md)。
- 构造：`SplitPane<M>::new(direction: SplitDirection, state: SplitState)`；链式 `.first(impl Into<Element<M>>)`、`.second(impl Into<Element<M>>)`、`.min_first(Token<Length>)`、`.min_second(Token<Length>)`、`.draggable(bool)`（默认 true）、`.divider_name(impl Into<AccessibleName>)`、`.width(SizeRule)`/`.height(SizeRule)`、`.on_resize(M)`、`.on_reset(M)`；`gelv_components` 根重导出 `SplitPane`/`SplitState` 等。
- 行为：分隔条命中优先于窗格内容（可命中区宽于视觉线，至少 8dp）；指针按下/拖动/释放经 `PointerModel` 捕获（捕获到释放，拖出窗格/窗口继续，`draggable=false` 不响应）；键盘焦点在分隔条时方向键调整、Home/End 到 min 约束边界；双击复位；`on_resize` 仅在比例实际变化时发出（最终值准确）、`on_reset` 复位时发出；最小尺寸之和超过可用宽度时报告诊断 `SplitPane 溢出：min_first + min_second > 可用宽度`，不产生负尺寸；窗格各自可含 `ScrollArea`。
- 无障碍：分隔条以 `Role::Separator` 暴露名称（`divider_name`）与命中区；`Role::Separator` 当前没有 `Focus` 动作（焦点在分隔条时语义 `focus` 为 `None`，是模型限制）；焦点目标仍参与键盘 Tab/方向键调整。

## 7. 浮层与反馈组件

具体层叠、锚定、模态与关闭原因见 [overlays.md](overlays.md)；实现接线与限制见 overlays.md §13.7。

### Tooltip

- 作用：为触发元素提供简短的补充描述。`Tooltip<M>::new(trigger, text)`；空/空白文本是静态诊断「Tooltip 提示文本不能为空」。
- 行为：hover 延迟出现（`TooltipState` 缺省延迟 400ms，可 `with_delay` 覆盖）、键盘焦点触发立即出现；Esc/离开/失焦/锚点丢失隐藏；不抢焦点、不可交互、不能包含按钮或必需信息；同一时间最多显示一个 Tooltip。
- 无障碍：文本作为触发者 `description`（已有描述以 `；` 合并），触发者本身必须有名称；Tooltip 自身不建立焦点节点、不作为独立节点被朗读。
- 约束：内容只放短文本；触屏/无 hover 场景不能依赖它存在。

### Menu

- 作用：一组可执行动作的弹出列表。
- 构造：`MenuItem<K>::new(key, label)` + `.icon(IconName)`、`.shortcut(impl Into<String>)`、`.disabled(bool)`；`MenuEntry<K>`（`#[non_exhaustive]`）由 `MenuEntry::item(menu_item)`/`MenuEntry::separator()`/`From<MenuItem<K>>` 构造；`Menu<K, M>::new(trigger: impl Into<Element<M>>)` + `.open(bool)`、`.items(impl IntoIterator<Item = MenuEntry<K>>)`、`.placement(OverlayPlacement)`、`.on_select(impl Fn(K) -> M + 'static)`、`.on_open_change(...)`、`.on_dismiss(...)`（`K: Clone + Eq + 'static`）。
- 解剖：面板是 `FocusScope`（`Role::Menu`、`semantic_id("menu")`、`roving(RovingFocus::new(Vertical, OnConfirm).wrap(true).home_end(true).typeahead(true))`、`trap(false)`）；项是 `Pressable`（`Role::MenuItem`、名称=标签、`disabled`、`focusable(!disabled)`、`on_press_with` 仅在启用且设 `on_select` 时发一次 `on_select(key.clone())`）；`Separator` 是 1dp 装饰线（宽 `space.8`、色 `border.subtle`、不聚焦）；项行 min-height `size.control.*`、gap `space.3`、`padding_x space.2`、`radius.3`，悬停/按下用状态层语义色，可选装饰 `IconGlyph`（Sm、Secondary/Disabled）、`Text::body` 标签、可选 `Text::caption` 快捷键（Muted）。
- 键盘：打开后焦点进入菜单项（`focus_content(true)`），上下移动（wrap）、Home/End、Enter/Space 激活、Esc 关闭并归还；首字符 typeahead；跳过禁用项；Tab 离开菜单视为关闭并继续到下一个焦点。v0 只有单层菜单。
- 诊断：`Menu 缺少菜单项`、`MenuItem 缺少标签（可访问名称来源）`、`Menu 菜单项 key 不能为空`（仅 `&'static str`/`String` 可静态判定）、`Menu 菜单项 key 重复：第 i 项与第 j 项`（按 Item 声明序号）。
- 打开/关闭：打开由页面在触发者激活时发 `on_open_change(true)` 并写回 `open`；原语只报告关闭请求（`on_dismiss` 优先，否则 `on_open_change(false)`）。触发者的 `expanded`（按 `open`）与 `controls`（指向内容根 Menu 语义节点 `menu`）关系由运行时语义构建注入，打开/关闭同步；内容隐藏时 `controls` 省略。
- 约束：仅动作，不放任意表单/大段内容（用 Popover）；不嵌套子菜单。

### Popover

- 作用：锚定在触发元素旁的非模态浮层容器，承载任意内容。
- 构造：`Popover<M>::new(trigger)` + `.open(bool)`（默认 false）、`.content(impl Into<Element<M>>)`（必填；缺 content 静态诊断「Popover 缺少内容」）、`.placement(OverlayPlacement)`、`.dismiss_on_outside_press(bool)`（默认 true）、`.focus_content(bool)`（默认 false）、`.on_open_change(...)`、`.on_dismiss(...)`。映射到 `Popup` 原语，无独立表面/阴影（运行时按 `elevation.overlay` 绘制）。
- 行为：`focus_content(false)` 不移动焦点；`true` 时打开焦点进入内容首个可聚焦项（`Menu`/`Select` 语义用）；Esc/外部点击按策略关闭（唯一关闭消息）；非模态、无遮罩、无焦点陷阱；关闭后焦点归还触发者（若此前在浮层内）。
- 无障碍：触发者由运行时语义构建注入 `expanded`（按 `open`）与 `controls`（内容根产生非静态文本语义节点时指向它；纯静态文本内容省略）；内容有语义；不以 Popover 代替必须模态的操作。

### Dialog

- 作用：模态确认、设置或需要独占上下文的短任务。
- 构造：`Dialog<M>::new(title: impl Into<String>)` + `.open(bool)`（默认 false）、`.description(impl Into<String>)`、`.body(impl Into<Element<M>>)`、`.actions(impl IntoIterator<Item = impl Into<Element<M>>>)`、`.size(DialogSize)`（默认 Md）、`.show_close_button(bool)`（默认 false）、`.dismiss_on_escape(bool)`（默认 true）、`.dismiss_on_outside_press(bool)`（默认 true，危险确认建议 false）、`.on_open_change(...)`、`.on_dismiss(...)`。映射 `Modal` 原语；空/空白标题是静态诊断「Dialog 标题不能为空（可访问名称来源）」。
- 尺寸：`DialogSize`（`#[non_exhaustive]`，Sm/Md/Lg）宽度 = 3/4/5 × `space.10`（96dp）= 288/384/480dp，加浮层表面内边距 `space.4`（12dp×2）后宿主矩形宽 312/408/504dp，受安全区约束并居中；无专用 `dialog.width` token。
- 布局：内容 `Frame::column` gap `space.3`：零高宽度标尺（cells × `space.10` 的 Box 行）+ 标题行（`Text::title` + 可选关闭 `Pressable`：名称「关闭」、`size.hit.min` 方形、`IconGlyph::Close` Sm Secondary、`radius.3`、`semantic_id("close")`）+ 可选 description（`Text::body` Secondary、Word 换行）+ 可选 body + 可选 actions 行（`HStack` gap `space.2`、`CrossAxis::Center`、Hug 左对齐，不加 Fill）。
- 关闭按钮：点击消息在组件展开时按关闭协议预先计算——设了 `on_dismiss` 发 `on_dismiss(CloseButton)`，否则发 `on_open_change(false)`；`show_close_button` 同时透传给 `Modal`（原语保留该字段，不自行渲染按钮）。
- 行为：模态（遮罩、焦点陷阱、背景 inert、Esc 按策略关闭），初始焦点取内容里 lowering 顺序最靠前的启用可聚焦目标——`show_close_button(true)` 时标题行关闭按钮在内容中先于 body/actions，因此它是初始焦点，否则是 body/actions 中的首个可交互项（actions 顺序决定、破坏性动作放最后）；关闭后焦点归还打开者（触发者或打开瞬间的焦点目标）。打开期间修改 `dismiss_on_escape`/`dismiss_on_outside_press` 不热更新宿主策略，需关闭重开后生效。
- 事件：`on_open_change`/`on_dismiss`（关闭请求协议）；actions 中的按钮各自发消息，Dialog 不拦截/不重复发。加载中禁止重复提交但不要销毁焦点。
- 无障碍：`Modal` 合成 `Role::Dialog` 节点，名称=标题、描述=description、`states.modal=true`、动作 `Dismiss`、bounds=宿主表面矩形；焦点循环正确。
- 触发者关系：Dialog 不持有触发者槽位，打开由页面/组件在自身触发控件激活时发 `on_open_change(true)`；`opener` 由运行时取打开瞬间的当前焦点目标，因此无需在 Dialog 内注入 `expanded`/`controls`（页面可在自己的触发控件上声明所需语义状态）。
- 约束：不用于简单轻量提示；不在 Dialog 里塞完整页面；嵌套模态谨慎并遵守栈规则。

### Toast

- 作用：短暂通知系统级结果或背景消息；由 `Toast<M>`（内容）与 `ToastHost<M>`（宿主挂载点）组成，映射到 `ToastSpec<M>`/`ToastHostState<M>`/`ToastHost` 原语。
- 构造：`Toast<M>::info/success/warning/danger(message: impl Into<String>)` + `.action(label, message)`（单槽位，后设覆盖先设）+ `.dismissible(bool)`（默认 false）；`Toast::validate() -> Result<(), UiError>`（空/空白消息「Toast 消息不能为空」，空动作标签「Toast 动作标签不能为空（可访问名称来源）」；`Toast` 不是元素节点，`Element::validate()` 不覆盖其内容，页面投递前须自行调用 `Toast::validate()` 或保证入参合法）；`ToastHost<M>::new(state: ToastHostState<M>)` + `.on_remove(impl Fn(ToastId, ToastEndReason) -> M + 'static)`。`Toast<M>` 实现 `IntoToastSpec<M>`；页面也可直接投递 `ToastSpec`。
- 队列/时长/暂停：可见堆叠 ≤3；等待队列 FIFO ≤16；模态暂缓区 ≤3；无动作 4 秒、带动作 8 秒（仅关闭按钮不延长），退场 90ms（`motion.duration.fast`，减少动态效果为 0）；悬停、焦点在按钮上、窗口失活暂停并从剩余时长继续；等待/暂缓不计时；模态期间只有无动作且无关闭按钮的信息型可显示/播报/计时，交互式等待项跳过且保持相对顺序；可见可交互 Toast 在模态打开时以冻结剩余时长进入暂缓区、全部模态关闭后优先于等待队列恢复且不重播；`push`/`clear` 只入队，宿主下一次 `tick` 按顺序消费，有待处理操作时 `next_deadline` 返回当前时刻。
- 结束原因与消息：`on_remove(id, reason)` 的 `ToastEndReason` 为 `Timeout`/`Dismissed`/`ActionTriggered`/`HostCleared`；动作激活只发一次动作消息并以 `ActionTriggered` 结束（不再另发用户关闭）；关闭按钮或焦点在 Toast 内按 Esc → `Dismissed`；宿主清理/等待队列溢出丢弃 → `HostCleared`（不显示、不播报、不触发动作）。
 - 交互与焦点：不抢焦点、不移动当前焦点、无焦点陷阱；每条可见可交互 Toast 的动作按钮与关闭按钮是焦点目标（先动作后「关闭通知」，追加在普通焦点顺序末尾），焦点进入暂停计时并显示窗口级焦点环；按钮悬停/按下使用与控件相同的状态层（权重按 `motion.duration.fast` + `standard` 过渡，非二值，背景着色由状态层权重驱动）。指针在命中区内按下显示 pressed，在命中区内释放才激活一次（动作消息先于按 `ActionTriggered` 的移除；关闭按 `Dismissed`）；按下后在按钮外释放或拖出即取消，拖出后回到按钮也不恢复（需重新按下）。键盘 Enter/Space 与指针走同一 Toast 激活入口，Space 按住期间显示 pressed，只激活一次；指针按在 Toast 表面的其它区域不关闭。焦点在 Toast 按钮上按 Esc 关闭该条。Toast 按钮没有 disabled/loading 状态入口（模型未提供），始终按启用处理。
- 无障碍与播报：公告首次进入可见堆叠时以 `Role::Text` + `states.live` 节点进入语义树（info/success/warning → Polite，danger → Assertive），保留最近一批；等待、暂缓、重显、丢弃、移除都不再播报；动作/关闭按钮合成 `Role::Button`（`Invoke`/`Focus`，bounds 取 Toast 条目内的命中矩形），不在 live 内容里；Toast 自身没有独立的文本容器节点；图标对辅助技术隐藏。
- 诊断/安全：Toast 内容不能为空（`Toast::validate()`），`ToastHost` 自身无静态诊断；`ToastHostState` 是 `Clone` 共享句柄；`ToastHost` 元素非 `Send`（含 `Rc` 闭包），`ViewSession` 的 `M: Send` 约束下含 ToastHost 的页面在真实窗口测试中使用非 Send 生产 `ViewHost` 或受限路径（见 README 限制）。

### Spinner

- 作用：表示正在进行的非定量等待。
 - 构造：`Spinner::new(name: impl Into<AccessibleName>)`（名称必填，空/空白 panic）+ `.size(ControlSize)`（默认 Md；直径 = `size.icon.*` = 16/20/24dp）+ `.tone(StatusTone)`（`Neutral`/`Accent`(默认)/`Success`/`Warning`/`Danger`）；展开为 `FocusScope`（`Role::Progress`、名称、`busy(true)`、`trap(false)`）包裹的圆环 `Frame`（固定边长、居中、`radius.full`、`border(border.subtle, border.2)`、`activity(Activity::Spinner { color: 语气色 })`）与中心点 `Box`（`space.2` 4dp 圆点，语气色）。
 - 行为：圆环是低干扰的静态轨道，运行时在环内接圆上按 `StandardTransition::ProgressLoop`（`slow` + `linear`）相位叠加旋转强调弧（弧宽 = 边框线宽、颜色 = 语气色）；中心点固定居中。活动期间由运行时连续帧节奏驱动，空闲不请求帧；减少动态效果下相位固定为 0（右上象限静态弧 + 中心点仍清晰表达忙碌）且不请求动画帧；不抢焦点，不响应点击。
 - 无障碍：`Role::Progress` + 名称 + `busy` 状态；当前未写入 range/value 语义（`min`/`max`/`now` 待语义树运行时接 Progress 的 `RangeValue`）。

### Progress

- 作用：表示 0–100% 的确定性或不确定性进度。
- 构造：`Progress::new(name: impl Into<AccessibleName>)`（名称必填）+ `.value(f64)`（0.0..=1.0 归一化：NaN→0、越界夹取）+ `.indeterminate(bool)` + `.label(impl Into<String>)`（可见 `Text::label` Secondary，同时覆盖可访问名称）+ `.size(ControlSize)`（轨道厚 Sm/Md/Lg = `space.1/space.2/space.3` = 2/4/8dp）+ `.tone(StatusTone)`；展开为 `FocusScope`（`Role::Progress`、名称、`trap(false)`）包裹 `Frame::column` gap `space.1`：可选标签 + 轨道 `Frame` 行（宽 `Fill(1)`、高尺寸 token、`radius.full`、`bg.subtle`）+ 进度段 `Box`。
 - 分段：确定模式 0 无填充段，≥100% 单段 (1)，其它 (filled, 100−filled) 两段按水平 FillWeight 分配、高 Fill(1)、`radius.full`，填充段用语气色；确定模式随数据更新直接显示（不做值插值，motion.md §3「进度」）。不确定模式：组件静态兜底分段为 (1, true)/(2, false) 两段（约 1/3 强调段），不伪造百分比，并在轨道 `Frame` 声明 `Activity::Indeterminate { fill: 语气色 }`：运行时用轨道底色重绘轨道并按 `ProgressLoop`（`slow` + `linear`）相位在轨道内滑动 1/3 宽强调段（覆盖静态分段）；减少动态效果下相位固定为 0（与静态分段一致）且不请求帧；确定与不确定不自动回退到 0。
- 无障碍：`Role::Progress` + 名称；值/最小/最大/now 的 `RangeValue` 语义尚未接（`FocusScope` 无值/范围入口），为当前缺口；减少动态效果下静态分段仍可辨。

### Badge

- 作用：展示简短计数、状态或标签。
- 构造：`Badge::neutral/accent/success/warning/danger(text: impl Into<String>)` + `.dot(bool)`；全圆角胶囊 + 可选装饰点；空/仅空白文本是静态诊断「Badge 文本不能为空（含义由文本表达）」。
- 变体：neutral（`bg.subtle`/`text.secondary`）、accent（`accent.default`/`text.onaccent`）、success、warning、danger（各自 `color.<tone>.default`/`.on`）；尺寸随文字角色（`Text::caption`）。
- 事件：无；不可聚焦；可放在其他组件 trailing 槽，但不改变它们的行为。
- 无障碍：作为文本/状态的一部分可读；纯装饰点隐藏；计数 badge 给出完整含义（如「3 个未读」）而非孤立读数字；颜色之外还要有文字或图标。

## 8. 组件共同的不变量

- 所有内核组件只使用 token、原语和公开组件；不读业务状态、文件、网络，不执行异步。
- 每个适用状态与无障碍语义都被测试；没有“先实现默认态，其他以后说”。
- 同一语义事件只发出一次；disabled、loading 下不产生激活。
- 所有可交互控件有完整键盘路径与可见焦点；焦点环不被裁剪。
- 图标/图片/纯色不能是唯一状态线索。
- 组件的尺寸不因加载态、错误态或 hover 而意外跳动；需要变化时由布局层明确决定。
- 不在内核组件里塞产品业务规则；产品行为由页面组合这些词实现。

## 9. 验收

- 全组件陈列室覆盖：状态、尺寸、主题 profile、长中文/英文、100%–200% 缩放、弹层定位、键盘操作。
- 每个组件有：API 示例、事件记录、无障碍树快照、截图基线、失败/禁用/加载等负向测试。
- 所有组件没有裸样式参数；从页面无法传入任意颜色、阴影、字体、间距；缺词通过组约定补，不在页面拼。
- 事件无泄漏/重复，焦点与浮层关闭可预测；禁用/加载时不产生激活，业务反馈只来自下一次渲染的属性。
- 基础表单可由 TextField/TextArea/Checkbox/Radio/Switch/Select + Button + Dialog 完整键盘操作完成。
- 长列表/虚拟列表配合下，焦点、选中、滚动锚点与浮层关闭后的光标归还正确。
