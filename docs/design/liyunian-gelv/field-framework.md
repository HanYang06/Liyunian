# 字段框架

相关文档：[kernel-components.md](kernel-components.md) · [text-input.md](text-input.md) · [accessibility.md](accessibility.md) · [typography.md](typography.md) · [color-surfaces.md](color-surfaces.md) · [radio-group.md](radio-group.md) · [component-api.md](component-api.md)

## 1. 它是什么

字段框架是 TextField、TextArea、Select 等单值输入控件共用的外围结构与语义约定：可见标签、可选说明、错误信息、必填与只读与禁用状态、校验态的外观与无障碍关联，以及这些部分在纵向上的布局。它本身不是独立组件；每个输入组件在字段框架之内保留自己的输入、弹层与事件语义。

字段框架不承担业务校验规则、校验时机、错误文案、表单级布局、错误摘要、提交失败后的焦点移动与字数统计；这些属于页面与表单组合。字段框架只呈现父层传入的状态，不在内部校验、不修改值、不清除错误、不执行异步。

## 2. 结构与布局

字段固定为自上而下的单列结构，v0 没有左右标签、浮动标签或内嵌标签变体：

~~~text
label              标签，可换行
gap                space.2
control            输入控件本身
gap                space.2
message region     说明或错误，常驻至少一行高
~~~

字段根是 `VStack`：宽 `Fill`（权重 `ONE`）、纵向间距 `space.2`、开启 `semantic_scope()`，结构为 [可选标签行 → 控件 → 消息区]，相对语义 id 位于同一个作用域内（`label`、`input` 或 `trigger` 或 `group`、`description`、`error`）。字段根在父布局中始终占满父层分配的宽度，不按内容 Hug；标签、控件与消息区因此共享同一内容宽度，长标签、长说明与长错误都在这个宽度内换行，不使用省略号截断。标签与错误都完整可读，说明也完整呈现。

标签行是 `HStack`，间距 `space.1`、垂直居中：`Text::label`（常规 primary tone，禁用时 disabled tone）带 `semantic_id("label")`，必填时在标签文本之后追加一个 `4dp`（`space.2` 见方、`radius.full`）圆点，颜色在常规状态取 `color.danger.default`、禁用状态取 `color.border.subtle`。圆点由 `Box` 绘制，没有文字，不进入可访问名称或文本节点；必填状态由语义层的 required 状态承载（`TextInput` 与 `FocusScope` 的状态入口）。

标签的点击去向由字段根的标签焦点策略决定，取值为闭集：`LabelFocus::None` 不委托焦点；`LabelFocus::TextInput(TextInputState)` 把标签行包成无角色 `Pressable`（`focusable(false)` + `focus_text_input(state)`），按下并在标签内释放时只把焦点交给绑定的文本输入；`LabelFocus::NextControl` 把标签行包成无角色 `Pressable`（`focusable(false)` + `focus_next(true)`），激活时把焦点移到同一容器父前缀内之后最近的启用可聚焦目标。两种 `Pressable` 都不进入 Tab 顺序、不建立语义节点、不发送消息；第一种没有悬停或按下外观变更，第二种只移动焦点。`TextField` 与 `TextArea` 使用 `TextInput` 策略，`Select` 使用 `NextControl` 策略（目标即触发控件，点击标签不打开列表），`RadioGroup` 使用 `None`（点击组标签不聚焦任何选项）。`show_label(false)` 时标签行整体省略，对应控件仍以显式名称保留可访问名称，同时不建立 `labelled_by` 关系。

字段根默认包含 `show_label(true)` 的可见标签（`RadioGroup` 始终显示标签，没有隐藏标签入口）。可见标签可以隐藏，例如视觉标签已由外层表格列标题或分区标题提供；隐藏时仍由同一个 label 提供可访问名称，页面的可见标签与可访问名称保持一致。placeholder 是格式或输入提示，不能充当标签；没有可见标签、也没有显式 label 的字段没有合法名称。

## 3. 消息区与布局稳定

控件下方始终存在消息区，最小高度等于当前主题下 `type.caption` 的一行行高。说明与错误都不存在时，实现用 `Text::caption(" ")` 的空白文本（muted tone）撑起该行高度；`Text` 对空串的排版高度为 0，因此空白文本提供的是当前主题 `type.caption` 的行高 strut。消息区有说明时显示说明；校验失败时错误文字取代说明占据同一个位置，错误清除后说明回到原位。错误文案因此要自足，不能依赖被让位的说明才能理解。说明与错误不同时显示，语义上也只有当前呈现的那一个作为字段的描述。

一行以内的说明与错误互换不改变字段高度：标签与控件的纵向位置保持不动，相邻字段不跳动。错误超过一行时在消息区内换行并按整行增高，字段高度随行数增长，标签与控件的位置仍不变，字段下方内容才随正常文档流下移。错误不截断、不浮在内容上、不以遮挡其它控件换取固定高度。说明与错误都使用 `TextWrap::Word` 按字段宽度换行，不设 `max_lines` 或省略号。

校验不改变控件自身的几何。invalid 状态只改变颜色语义、无效状态与错误文本，不把边框加粗、不增加内边距、不插入会挤压内容的图标；错误图标位于消息区，随错误文字出现，是装饰性的 `IconGlyph::Error`（Sm、danger tone），不改变消息区高度。

错误行是 `HStack`（间距 `space.1`、垂直居中）：装饰性 `IconGlyph::Error`（Sm、danger）加 `Text::caption` danger（`TextWrap::Word`、`semantic_id("error")`、`semantic_live(Live::Polite)`）。说明行是 `Text::caption` secondary（`TextWrap::Word`、`semantic_id("description")`）。错误与说明共存时错误取代说明；空串或仅空白错误规范化为无错误；禁用时错误被抑制，说明回到消息区。状态切换不加高度或位置过渡动画；父层把错误设入下一次渲染后，错误文字、invalid 语义与布局变化立即成立。

字段组件的 `error` 接受 `Option<String>`（或可转换的同类值），`normalize_error` 把 `None`、空串与仅空白文本视为无错误；有效错误的定义是「规范化后的错误存在且字段未禁用」。有效说明的定义是「有效错误不存在时的说明」。控件 invalid 状态由有效错误是否存在决定，字段框架没有独立的 invalid 布尔值：错误文字就是 invalid 的唯一来源，不存在显示危险边框却没有错误文字的默认形态。错误给的是纯文本，不放链接、富文本或任意子树。校验由父层在 `on_change`、`on_submit` 等消息处理中完成，结果通过下一次渲染的 error 属性回来；字段不因输入而自行清错，也不拦截下一次输入。

必填字段在标签之后带可见标记：标签后的 4dp 圆点是图形式的视觉提示，不进入可访问名称或文本节点；必填状态由语义层的 required 状态暴露。可选字段不加标记，v0 不提供整表改标可选的策略。标签被隐藏时，必填标记的位置由外层可见标签承担，字段本身不再显示标记。

## 4. 属性、状态与校验

字段框架的外围属性有闭集语义：

| 属性 | 含义 | 字段框架中的行为 |
| --- | --- | --- |
| label | 必填的可访问名称来源，也是默认可视标签文本 | 所有字段都要求非空、非仅空白；空标签是静态诊断；标签可隐藏但名称保留 |
| description | 可选的说明文本 | 无有效错误时显示在消息区并作为控件描述；错误存在时被取代 |
| error | 可选的错误文本 | 非空（去空白后）且未禁用即 invalid，同时作为错误描述与播报来源；禁用时抑制 |
| required | 必填语义 | 显示标签后的圆点标记并暴露 required 状态；不是交互状态，可与其他状态叠加 |
| readOnly | 只读 | 可聚焦、可选择、可复制，不可修改；不请求业务变更，仍可显示校验错误 |
| disabled | 禁用 | 不可聚焦、不可编辑、不进入校验；错误被抑制，说明仍可读 |
| show_label | 是否绘制可见标签行 | 默认 true；`false` 时省略标签节点与 `labelled_by` 关系，名称仍由 label 提供 |
| size | `ControlSize` 的 Sm、Md、Lg | 只影响控件高度、内边距、图标槽、选项行高与指示器/命中带等度量，不改变排版角色 |

`size` 不改变 `type.label`、`type.body` 或 `type.caption` 的排版角色，字号不随控件大小缩小。`TextField` 与 `Select` 的控件高度取 `size.control.*`，水平内边距按档位取 `space.2`（Sm）、`space.3`（Md）、`space.4`（Lg），`TextField` 的前置/后置图标槽取 `size.icon.*`；`TextArea` 的高度由行数与 `type.body` 行高决定，`size` 只改变水平内边距；`RadioGroup` 的指示器边长取 `size.icon.*`、选项行最小高度取 `size.control.*`，标签字号不变。

各状态的行为：

- **default**：标签、控件、说明按语义角色呈现；消息区保留一行高度。
- **hover、pressed、focus-visible**：属于控件自身的状态，字段框架不单独绘制；焦点环属于控件并完整可见，由窗口级焦点层绘制、不被父级裁剪，标签与消息区不参与悬停或按压；`TextField`/`TextArea` 的文本输入目前只有光标与选区、不绘制控件焦点环（见 [focus-keyboard.md](focus-keyboard.md) 与 [docs/todo.md](../../todo.md) 的已知缺口），`Select` 触发控件与 `RadioGroup` 选项正常绘制焦点环。
- **readOnly**：`TextField` 与 `TextArea` 的输入仍可获得焦点，可选择、复制、读出当前值，但不接受编辑，不触发 `on_change`，清除按钮不出现；`Select` 的触发控件可获得焦点，但不注册打开请求，浮层被强制保持关闭（父层传入 `open` 也不展开）；只读字段仍可校验，错误可以显示；只读与必填可以并存。
- **disabled**：控件、标签与说明仍可见并带禁用语义；字段不获得焦点、不接收指针与键盘、不产生事件；清除动作不出现；禁用字段不参与校验，即使父层同时传入 error 也不显示错误、不暴露 invalid；说明在禁用时仍可读并作为描述；重新启用后按当时的属性恢复。
- **invalid**：由有效错误触发；控件暴露 invalid 并关联错误文本；错误用 `color.text.danger` 语义色与文字表达，配错误图标，不只靠颜色；错误出现与变化的播报规则见下一节。`RadioGroup` 的 invalid 挂在组作用域上并显示在组消息区，不改变选项指示器或选项标签的外观与尺寸。
- **required**：不是交互状态，可与上述状态叠加；必填指示始终可见（标签隐藏时由外层可见标签承担），语义层始终暴露 required。

点击标签把焦点移到控件，不提交、不打开 `Select` 的列表。`TextField`/`TextArea` 的标签点击通过无角色 `Pressable::focus_text_input` 委托给绑定输入，不产生消息、不进 Tab 顺序；`Select` 的字段标签经 `LabelFocus::NextControl`（`Pressable::focus_next(true)`）把焦点移到同一容器内之后的触发控件而不打开列表；`RadioGroup` 组标签点击不聚焦任何选项。展开与选择属于 Select 自己的键盘行为和浮层生命周期。字段框架没有自己的输入键位与手势：文本编辑、Enter 提交、选择展开与指针选择都属于控件，框架只负责标签点击聚焦与消息区的呈现；焦点环由控件经窗口级焦点层绘制，`TextField`/`TextArea` 的文本输入只有光标与选区、不绘制控件焦点环，不抢占键。

## 5. 控件外框与颜色

`TextField`、`TextArea` 与 `Select` 的触发控件共用同一字段外框配色：常规状态背景取 `color.bg.surface`、边框取 `color.border.default`；无效状态背景仍为 `color.bg.surface`、边框改为 `color.danger.default`；禁用状态背景取 `color.bg.disabled`、边框取 `color.border.subtle`。边框宽度固定为 `border.1`，无效与禁用都不改变边框宽度、圆角（`radius.3`）、内边距或高度；invalid 在颜色之外由错误文字、错误图标与语义 invalid 共同表达。字段内图标槽（前置、后置、`Select` 的 chevron）的 tone 只区分常规 secondary 与禁用 disabled，无效状态不把图标染红；错误图标只出现在消息区。

`TextField` 的控件是单行 `Frame` 行：宽 `Fill`、高 `size.control.*`、水平内边距按档位、间距 `space.2`、垂直居中、圆角 `radius.3`、边框 `border.1`。内部依次是可选前置图标、绑定 `TextInputState` 的 `TextInput`、满足条件时的清除按钮、可选后置图标。前置与后置图标是装饰性 `IconGlyph`，尺寸取 `size.icon.*`，tone 为 secondary（禁用时 disabled）。清除按钮是 `24×24`（`size.hit.min`）的 `Pressable`（`Role::Button`、名称「清除输入」、`semantic_id("clear")`、圆角 `radius.3`，内容为装饰性 `Icon::Close` Sm、secondary），只在 `clearable(true)`、未禁用、未只读、当前文本非空且设置了 `on_change` 时出现；激活时调用 `replace_text_with_history("")` 清空绑定文本并发一次 `on_change`。清除按钮可聚焦，点击会把焦点从输入移到按钮并触发一次 `on_blur`。

`TextArea` 的控件是纵向 `Frame`：宽 `Fill`、水平内边距按档位、上下内边距各 `space.2`、间距 `space.2`、顶部对齐、圆角 `radius.3`、边框 `border.1`，内部只有绑定的 `TextInput`。它没有前置/后置图标与清除按钮。

`Select` 的字段控件是 `Popup` 组合（触发控件加展开内容）；触发控件自身使用上述字段外框，见 [listbox.md](listbox.md)。`RadioGroup` 没有独立外框：它的「控件」是选项集合所在的 `FocusScope`，组级无效状态只体现在消息区与组语义状态上。

## 6. 与 TextField、TextArea、RadioGroup、Select 的共同约定

`TextField<M>`、`TextArea<M>`、`Select<V, M>` 三个输入组件共用同一字段框架：相同的纵向结构、标签与消息角色、最小消息行、错误让位规则、必填标记、状态叠加与无障碍关系。三者都以非空 error 文本作为 invalid 的唯一来源，都在 disabled 时抑制错误、在 readOnly 时保留可读与校验，都把 label 当作可访问名称来源。`RadioGroup<V, M>` 复用标签与消息布局约定，但不属于这三个单值输入控件，组语义与值规则见 [radio-group.md](radio-group.md)。

`TextField<M>` 用 `TextField::new(label, state)` 构造，`state` 取 `TextInputState::single_line()`；绑定多行句柄得到「TextField 需要 TextInputState::single_line()，收到多行状态」诊断。链式入口为 `.description(impl Into<String>)`、`.error(impl Into<Option<String>>)`、`.placeholder(impl Into<String>)`、`.required(bool)`、`.read_only(bool)`、`.disabled(bool)`、`.size(ControlSize)`（默认 Md）、`.show_label(bool)`（默认 true）、`.leading_icon(IconName)`、`.trailing_icon(IconName)`、`.clearable(bool)`（默认 false）、`.on_change(M)`、`.on_submit(M)`、`.on_focus(M)`、`.on_blur(M)`。单行 Enter 提交 `on_submit`，不插入换行；剪贴板换行与制表符归约为空格；Tab 离开不清除文本；清除按钮的激活与撤销历史见上一节。

`TextArea<M>` 用 `TextArea::new(label, state)` 构造，`state` 取 `TextInputState::multiline()`；绑定单行句柄得到「TextArea 需要 TextInputState::multiline()，收到单行状态」诊断。链式入口为 `.description`、`.error`、`.placeholder`、`.height(TextAreaHeight)`（默认 `TextAreaHeight::rows(3)`）、`.required`、`.read_only`、`.disabled`、`.size(ControlSize)`（默认 Md）、`.show_label`、`.on_change(M)`、`.on_submit(M)`、`.on_focus(M)`、`.on_blur(M)`。`TextAreaHeight` 是闭集：`rows(n)` 固定可见行数（0 归一为 1）；`auto_grow(min_rows, max_rows)` 自动增高（最小 1、最大不小于最小，越界被夹取）。行数范围交给 `TextInput::min_rows/max_rows`，运行时按真实主题 `type.body` 行高换算输入叶的最小与最大高度；外框高度等于输入叶高度加上下 `space.2` 与上下 `border.1`（仓库主题下 3 行输入叶 66dp、外框 76dp）。Enter 插入换行；设置了 `on_submit` 时，主修饰键（Windows 为 Ctrl）+Enter 在非组字状态发一次 `on_submit`，不插入换行、不改文本、不发 `on_change`。内容超过可见行上限（`AutoGrow` 超过 `max_rows` 或固定 `rows`）后由输入内部的纵向 `ScrollState` 承载滚动：滚轮指针在输入内容区内时先滚动输入，到边界后的剩余量交给外层滚动链；键盘移动或编辑后光标最小必要地滚入内部视口，不居中；用户把内容上滚出可见区时不强制回滚；外层 `ScrollArea` 的光标滚入按可见光标矩形计算。输入叶与外框高度始终由行数范围决定，不随内容增长，也不在控件外继续增长；消息区始终跟随在控件下方；v0 没有手工拖拽改大小，Tab 走焦点顺序，标签点击聚焦绑定输入。

`Select<V, M>` 用 `Select::new(label, value: Option<V>, options)` 构造，链式入口为 `.placeholder`、`.description`、`.error`、`.required`、`.read_only`、`.disabled`、`.size`、`.show_label`、`.open(bool)`（父层持有，默认 false）、`.on_change(impl Fn(V) -> M + 'static)`、`.on_open_change(impl Fn(bool) -> M + 'static)`。字段标签使用 `LabelFocus::NextControl`；`show_label(false)` 省略标签节点与 `labelled_by` 关系但触发控件名称仍为 label。`read_only` 可聚焦、不请求打开，连父层传入的 `open(true)` 也被强制为不展开；`disabled` 不聚焦、不打开、不产生事件并抑制错误。当前值不在选项集合时触发控件显示 placeholder（placeholder 不充当可访问名称或值）；展开的列表属于浮层，不改变字段高度；列表、键盘、指针与提交规则见 [listbox.md](listbox.md)。

`RadioGroup<V, M>` 用 `RadioGroup::new(label, value: Option<V>, options)` 构造，`show_label` 固定为 true，标签焦点策略为 `None`；选项集合、组语义和诊断见 [radio-group.md](radio-group.md)。

字段诊断文本按组件局部静态校验的优先级给出：空或仅空白标签在最前，其后按组件检查其余作者数据。实际文本为：

- `TextField`：`TextField 缺少标签（可访问名称来源）`、`TextField 需要 TextInputState::single_line()，收到多行状态`。
- `TextArea`：`TextArea 缺少标签（可访问名称来源）`、`TextArea 需要 TextInputState::multiline()，收到单行状态`。
- `Select`：`Select 缺少标签（可访问名称来源）`、`Select 缺少选项`、`Select 选项标签不能为空（可访问名称来源）`、`Select 选项值重复：第 i 项与第 j 项`、`Select 选项标签重复：第 i 项与第 j 项（<去空白后的标签原文>）`。重复值按选项声明序号（从 1 起）定位，重复标签按去空白后比较并取字典序最小的 `(i, j)` 对。
- `RadioGroup`：`RadioGroup 缺少标签（可访问名称来源）`、`RadioGroup 缺少选项`、`RadioGroup 选项标签不能为空（可访问名称来源）`、`RadioGroup 选项值重复：第 i 项与第 j 项`。

空/仅空白标签即使配合 `show_label(false)` 仍是静态诊断；`Element::validate()` 按视图树深度优先返回第一条局部诊断。表单与组件的作者数据错误通过只带诊断的元素呈现，运行时不把页面渲染成不完整的字段。

## 7. 无障碍关联与播报

控件的可访问名称来自 label；invalid、required、readOnly 与 disabled 状态直接暴露在控件节点上。说明文本在无有效错误时作为控件的描述；错误模式下说明让位，错误文本成为控件的错误描述，同时控件带 invalid 状态。名称、控件值与状态来自控件本身，字段框架只建立关系。

`TextField`/`TextArea` 把 label 写入 `TextInput::name(label)`，`show_label(true)` 时同时设 `labelled_by("label")`，`show_label(false)` 时省略标签节点且不设悬空关系但名称仍保留；`TextInput` 暴露 `Role::TextInput`（单行）或 `Role::MultilineTextInput`（多行）、`required`/`read_only`/`invalid`/`disabled` 状态、已提交文本值与 `SetValue`/`Focus` 动作，有效说明存在时设 `described_by("description")`，无效时设 `error_message("error")`；`semantic_id("input")` 是字段作用域内输入节点的相对 id。值为已提交文本（不含输入法组字中的 preedit）。`SetValue` 与 `Focus` 在语义派发层按状态校验：只读或禁用的输入拒绝 `SetValue`，禁用输入拒绝焦点与激活。

`Select` 的触发控件以 `Pressable(Role::ComboBox)` 暴露 `required`/`read_only`/`disabled`/`invalid`、`expanded`、当前选中文本作为 `value`、在有效说明存在时的 `described_by("description")`、无效时的 `error_message("error")`，以及展开时指向列表的 `controls("listbox")`；`value` 只在存在选中选项时设置，placeholder 从不进入 `value`；关闭的浮层内容不进入语义树，因此关闭状态不挂 `controls` 关系。展开时列表节点使用 `semantic_id("listbox")`，名称等于字段标签。

`RadioGroup` 以组级 `FocusScope` 暴露 `required`/`invalid`/`disabled` 状态、`error_message("error")`（有效错误存在时）、说明文本节点关系 `described_by("description")`（有效说明存在时）以及节点自身的 `description`；该 `description` 与说明文本节点一致，错误存在时说明被让位。选项的 `checked` 状态由受控 value 决定。

语义构建对关系做完整性校验：`labelled_by`、`described_by`、`error_message` 与 `controls` 的目标存在且不自指是关系成立的前提；`error_message` 要求目标节点处于 invalid 状态；关系目标缺失、自指或错误关系目标未处于 invalid 时，语义构建返回挂载期的可读诊断，不生成带悬空关系的语义树。

错误消息是校验结果唯一的 live 播报者，使用 polite 的 live 语义，在错误文字首次出现或文本实际变化时播报一次；同一文案的重复渲染、属性对象重建、悬停或焦点变化都不重复播报；错误清除不播报。控件从有效变为 invalid 的状态变化不额外触发第二条播报，以免同一错误被读两遍。错误出现在焦点之外时由错误消息节点播报；用户重新聚焦控件时，读屏通过名称、角色、值、invalid 状态与错误描述读出完整结果。

字段框架不移动焦点。提交失败后是否把焦点移到首个无效字段、是否显示错误摘要、是否在摘要里再次列出错误，由表单或页面决定；同一错误不在摘要与字段消息之外再被第三个 live 区域重复播报。错误图标与必填标记对辅助技术隐藏；说明与错误不是 placeholder 的替代，占位提示不进入名称或描述关系。读屏在错误或禁用状态下仍能读到标签，不会因为状态变化丢失名称。

## 8. 边界

表单布局、字段之间的间距、提交按钮与操作区不属于字段框架。校验时机与异步校验结果由应用决定；字段本身没有 validating、loading 或 success 状态。字符计数、剩余字数、格式示例等辅助内容不属于 v0 字段框架，需要时由页面放在字段之外，不插入消息区。错误摘要、滚动到错误、聚焦首个无效字段是表单级行为。错误与说明只接受纯文本，不包含链接、按钮或富文本。Tooltip 不能替代说明文字；placeholder 不能替代标签。字段框架不定义成组选择的组语义，也不定义数据表格内的行编辑布局。

`Checkbox` 与 `Switch` 是独立的布尔控件：它们只有标签、checked 状态与一个 `invalid` 属性，没有字段框架的说明、消息区与错误文本关系；错误文字由页面在控件旁给出，页面同时把 `invalid(true)` 传给控件。`RadioGroup` 复用字段标签与消息布局，但其组语义、受控值、roving 焦点与集合语义由自己的规格定义。`Select` 的列表契约与浮层边界见 [listbox.md](listbox.md)。

## 9. 不变量

- 错误文字非空与 invalid 状态、错误描述关系三者同源：有有效错误必有文字，有文字必暴露 invalid，清除文字或禁用字段同时清除状态与描述；禁用时说明回到消息区。
- 标签与控件的 border box 不因错误、悬停、焦点、只读或禁用改变；消息区为一行说明或错误预留固定高度，超过一行才按行增高；TextArea 的自动增高与标签换行只由内容与可用宽度决定。
- 说明与错误不同时显示、不同时作为描述；错误取代说明，清除或禁用后说明回来。
- 名称只来自 label；placeholder 从不充当名称；必填、只读、禁用、无效语义与视觉状态一致；必填标记与错误图标不进入语义名称或文本。
- 字段不校验、不修改文本、不清错、不移焦；事件与反馈来自父层的下一次渲染；Label 点击只聚焦控件且不产生消息。
- 错误只播报一次；同一错误不在控件状态变化与错误消息节点之间重复播报；页面不在字段之外为同一错误再建 live 播报。
- 字段组件不含裸颜色、裸字号、裸间距与裸时长入口；尺寸、颜色、圆角与间距只通过语义 token、`ControlSize` 与闭集属性选择。
