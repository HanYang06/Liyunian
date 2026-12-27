# 字段框架

相关文档：[kernel-components.md](kernel-components.md) · [text-input.md](text-input.md) · [accessibility.md](accessibility.md) · [typography.md](typography.md) · [color-surfaces.md](color-surfaces.md) · [radio-group.md](radio-group.md) · [component-api.md](component-api.md)

## 1. 它是什么

字段框架是 TextField、TextArea、Select 等单值输入控件共用的外围结构与语义约定：可见标签、可选说明、错误信息、必填与只读与禁用状态、校验态的外观与无障碍关联，以及这些部分在纵向上的布局。它本身不是独立组件；每个输入组件在字段框架之内保留自己的输入、弹层和事件语义。

字段框架不负责业务校验规则、校验时机、错误文案、表单级布局、错误摘要、提交失败后的焦点移动与字数统计。这些属于页面与表单组合。字段框架只呈现父层传入的状态，不在内部校验、不修改值、不清除错误、不执行异步。

## 2. 解剖与布局

字段固定为自上而下的单列结构，v0 不提供左右标签、浮动标签或内嵌标签变体：

~~~text
label              标签，可换行
gap                space.2
control            输入控件本身
gap                space.2
message region     说明或错误，常驻至少一行高
~~~

标签在上，与控件起始边对齐，文字使用 `type.label` 角色；说明与错误在控件下方，使用 `type.caption` 角色。实现上字段根是 `VStack`（宽 Fill、gap `space.2`、`semantic_scope()`），结构为 [可选标签行（`Text::label`，`semantic_id("label")`，必填时为标签后 4dp 圆点：danger，禁用时 border.subtle）→ 控件 → 消息区]；标签行在 `TextField`/`TextArea` 中包成无角色 `Pressable`（`focusable(false)` + `focus_text_input(state)`），点击只把焦点交给绑定输入，不进 Tab 顺序、不建语义节点、不发消息；`Select` 的字段标签也是无角色 `Pressable`（`focusable(false)` + `focus_next(true)`）：点击只把焦点移到同一容器内之后的启用可聚焦控件（触发控件），不打开列表、不产生消息；`RadioGroup` 的字段标签不委托焦点（`LabelFocus::None`）。控件占据字段的内容宽度，字段根默认随父布局 Fill 或 Hug；标签、控件与消息区共享同一内容宽度，长标签、长说明与长错误都在这个宽度内换行，不使用省略号截断。标签与错误是必须完整可读的信息，说明也完整呈现。

## 3. 消息区与布局稳定

控件下方始终存在消息区，最小高度等于当前主题下 `type.caption` 的一行行高（实现用 `Text::caption(" ")` 空白文本撑起该行高度；`Text` 空串高度为 0）。消息区有说明时显示说明；校验失败时错误文字取代说明占据同一个位置，错误清除后说明回到原位。错误文案因此要自足，不能依赖被让位的说明才能理解。说明与错误不同时显示，语义上也只有当前呈现的那一个作为字段的描述。

一行以内的说明与错误互换不改变字段高度：标签与控件的纵向位置保持不动，相邻字段不跳动。错误超过一行时在消息区内换行并按整行增高，字段高度随行数增长，标签与控件的位置仍不变，字段下方内容才随正常文档流下移。错误永远不截断、不浮在内容上、不以遮挡其它控件换取固定高度。

校验不改变控件自身的几何。invalid 状态只改变颜色语义、状态层与错误文本，不把边框加粗、不增加内边距、不插入会挤压内容的图标；错误图标位于消息区，随错误文字出现，是装饰性的 `IconGlyph::Error`（Sm/Danger），不改变消息区高度。错误行是 [装饰 `IconGlyph::Error` + `Text::caption` danger（`semantic_id("error")`、`semantic_live(Polite)`）]，错误与说明均按字段宽度换行、不设 `max_lines`/省略号；说明行是 `Text::caption` secondary（`semantic_id("description")`）。错误与说明共存时错误取代说明；空/仅空白错误规范化为无错误；禁用时抑制错误、说明回到消息区。状态切换不加高度或位置过渡动画；一旦父层把错误设入下一次渲染，错误文字、invalid 语义与布局变化立刻成立。

标签默认可见。调用方可以隐藏可见标签，例如视觉标签已由外层表格列标题或分区标题提供；隐藏时仍必须由同一个 label 提供可访问名称，且页面的可见标签与可访问名称保持一致。placeholder 是格式或输入提示，不能充当标签；没有可见标签、也没有显式 label 的字段没有合法名称，不能成立。

必填字段在标签之后带可见标记：实现是标签后的 4dp 圆点（danger；禁用时 border.subtle），是图形式的视觉提示，不进入可访问名称/文本节点；必填状态由语义层的 required 暴露（`TextInput`/`FocusScope` 的状态入口）。可选字段不加标记，v0 不提供整表改标可选的策略。标签被隐藏时，必填标记的位置由外层可见标签承担。

## 4. 属性、状态与校验

字段框架的外围属性有闭集语义：

| 语义 | 含义 |
| --- | --- |
| label | 必填的可访问名称来源，也是默认可视标签文本 |
| description | 可选的说明文本，无错误时显示并作为控件描述 |
| error | 可选的错误文本；非空即 invalid，同时作为错误描述与播报来源 |
| required | 必填语义；显示必填标记并暴露 required 状态 |
| readOnly | 只读；可聚焦、可选择、可复制，不可修改 |
| disabled | 禁用；不可聚焦、不可编辑、不进入校验 |
| size | ControlSize 的 sm、md、lg，只影响控件高度与内边距 |

没有独立的 invalid 布尔值：错误文字就是 invalid 的唯一来源，不存在“显示红色边框却没有错误文字”的默认形态。错误给的是纯文本，不放链接、富文本或任意子树。校验由父层在 `on_change`、`on_submit` 等消息处理中完成，结果通过下一次渲染的 error 属性回来；字段不因输入而自行清错，也不拦截下一次输入。

各状态的行为：

- **default**：标签、控件、说明按语义角色呈现；消息区保留一行高度。
- **hover、pressed、focus-visible**：属于控件自身的状态，字段框架不单独绘制；焦点环属于控件，完整可见，标签与消息不参与悬停或按压。
- **readOnly**：控件仍可获得焦点，可选择、复制、读出当前值，但不接受编辑，不触发 `on_change`；只读字段仍可校验，错误可以显示；只读与必填可以并存。
- **disabled**：控件、标签与说明仍可见并带禁用语义；字段不获得焦点、不接收指针与键盘、不产生事件；禁用字段不参与校验，即使父层同时传入 error 也不显示错误、不暴露 invalid，重新启用后按当时的属性恢复。说明在禁用时仍可读。
- **invalid**：由非空 error 触发；控件暴露 invalid 并关联错误文本；错误用 danger 语义色与文字表达，配错误图标与状态层，不只靠颜色；错误出现与变化的播报规则见下一节。
- **required**：不是交互状态，可与上述状态叠加；必填指示始终可见（标签隐藏时由外层可见标签承担），语义层始终暴露 required。

点击标签把焦点移到控件，不提交、不打开 Select 的列表。`TextField`/`TextArea` 的标签点击通过无角色 `Pressable::focus_text_input` 委托给绑定输入，不产生消息、不进 Tab 顺序；`Select` 的字段标签经 `LabelFocus::NextControl`（`Pressable::focus_next(true)`）把焦点移到触发控件而不打开列表；`RadioGroup` 组标签点击不聚焦任何选项（与 radio-group.md 一致）。展开与选择属于 Select 自己的键盘行为和浮层生命周期。字段框架没有自己的输入键位与手势：文本编辑、Enter 提交、选择展开与指针选择都属于控件，框架只负责标签点击聚焦、焦点环与消息区的呈现，不抢占键。

## 5. 无障碍关联与播报

控件的可访问名称来自 label；invalid、required、readOnly 与 disabled 状态直接暴露在控件节点上。说明文本在无错误时作为控件的描述；错误模式下说明让位，错误文本成为控件的错误描述，同时控件带 invalid 状态。名称、控件值与状态来自控件本身，字段框架只建立关系。实现上：`TextField`/`TextArea` 把 label 写入 `TextInput::name(label)`；`show_label(true)` 时同时设 `labelled_by("label")`，`show_label(false)` 时省略标签节点且不设悬空关系但名称仍保留；`TextInput` 暴露 `Role::TextInput`/`Role::MultilineTextInput`、`required`/`read_only`/`invalid`/`disabled` 状态、已提交文本值、`SetValue`/`Focus` 动作与 `error_message("error")`（错误且未禁用时）；`Select` 触发控件以 `Role::ComboBox` 暴露 `required`/`read_only`/`disabled`/`invalid`、`expanded`、当前值文本、`error_message` 与展开时指向 listbox 的 `controls`；`RadioGroup` 以组级 `FocusScope` 状态暴露 `required`/`invalid`/`disabled`、`error_message("error")` 与 `description`；关系目标缺失/自指或 `error_message` 目标未 invalid 是挂载期诊断。控件值与状态来自控件本身，字段框架只建立关系。

错误消息是校验结果唯一的 live 播报者，使用 polite 的 live 语义，在错误文字首次出现或文本实际变化时播报一次；同一文案的重复渲染、属性对象重建、悬停或焦点变化都不重复播报；错误清除不播报。控件从有效变为 invalid 的状态变化不额外触发第二条播报，避免同一错误被读两遍。错误出现在焦点之外时由错误消息播报；用户重新聚焦控件时，读屏通过名称、角色、值、invalid 状态与错误描述读出完整结果。

字段框架不移动焦点。提交失败后是否把焦点移到首个无效字段、是否显示错误摘要、是否在摘要里再次列出错误，由表单或页面决定；同一错误不能在摘要与字段消息之外再被第三个 live 区域重复播报。错误图标与必填标记对辅助技术隐藏；说明与错误不是 placeholder 的替代，占位提示不进入名称或描述关系。读屏在错误或禁用状态下仍能读到标签，不会因为状态变化丢失名称。

## 6. 与 TextField、TextArea、Select 的共同约定

三个输入组件共用同一字段框架：相同的纵向结构、标签与消息角色、最小消息行、错误让位规则、必填标记、状态叠加与无障碍关系。它们都以非空 error 文本作为 invalid 的唯一来源，都在 disabled 时抑制错误、在 readOnly 时保留可读与校验，都把 label 当作可访问名称来源。诊断文本：空标签为「<组件> 缺少标签（可访问名称来源）」；`TextField 需要 TextInputState::single_line()，收到多行状态`；`TextArea 需要 TextInputState::multiline()，收到单行状态`；`RadioGroup 缺少选项`（`RadioGroup` 复用标签与消息布局约定但不属于三个单值输入控件）。`Select` 的 `read_only` 仍可聚焦但触发控件不请求打开、列表强制不展开。

 控件自身的高度、内边距与尺寸档来自各自的组件规则与 `size.control.*`；尺寸档不改变 `type.label`、`type.body` 或 `type.caption` 的排版角色，字号不随控件大小缩小。TextArea 的自动增高只改变控件高度（行数经 `TextInput::min_rows/max_rows` 按真实主题 `type.body` 行高换算；超过最大行数后由输入内部纵向滚动承载，外框高度保持在上限行数，不在控件外继续增长；内部滚动支持滚轮、键盘光标跟随与外部 `ScrollArea` 焦点滚入），消息区始终跟随在控件下方；Select 的展开不会改变字段高度，弹出列表属于浮层。placeholder、前置与后置图标、清除动作、字数等能力属于各组件或页面组合，字段框架只约束它们不得破坏标签名称、消息区位置与布局稳定。

单选组等成组控件复用字段框架的标签与消息布局约定，但组有自己的组语义与值规则，见 [radio-group.md](radio-group.md)。

## 7. 不变量

- 错误文字非空与 invalid 状态、错误描述关系三者同源：有错误必有文字，有文字必暴露 invalid，清除文字同时清除状态与描述。
- 标签与控件的 border box 不因错误、悬停、焦点、只读或禁用改变；消息区为一行说明或错误预留固定高度，超过一行才按行增高；TextArea 的自动增高与标签换行由内容与可用宽度决定。
- 说明与错误不同时显示、不同时作为描述；错误取代说明，清除后说明回来。
- 名称只来自 label；placeholder 从不充当名称；必填、只读、禁用、无效语义与视觉状态一致。
- 字段不校验、不修改文本、不清错、不移焦；事件与反馈来自父层的下一次渲染。
- 错误只播报一次；错误图标、必填标记不进入语义；同一错误不被重复播报。

## 8. 边界

表单布局、字段之间的间距、提交按钮与操作区不属于字段框架。校验时机与异步校验结果由应用决定；字段本身没有 validating、loading 或 success 状态。字符计数、剩余字数、格式示例等辅助内容不属于 v0 字段框架，需要时由页面放在字段之外，不插入消息区。错误摘要、滚动到错误、聚焦首个无效字段是表单级行为。错误与说明只接受纯文本，不包含链接、按钮或富文本。Tooltip 不能替代说明文字；placeholder 不能替代标签。字段框架不定义成组选择的组语义，也不定义数据表格内的行编辑布局。

- 当前实现边界：`Select` 标签点击聚焦触发控件、标签/列表关系、`controls` 关系与 `RadioGroup` 的位置计数语义已接线（`m5-select-polish`、`m4-uia-semantics`）；`TextArea` 自动增高超过最大行数后的内部滚动已接（`m5-motion-feedback`）；`Progress` 等非字段控件的值/范围语义不在字段框架范围。

## 9. 验收

- TextField、TextArea、Select 在同一主题下呈现一致的标签、控件与消息区结构；切换 default 与 invalid、互换说明与错误、清除错误时，标签与控件的几何位置不变，一行错误不改变字段高度，多行错误按行增高且完整可读。
- 窄容器、长中文与长英文、200% 缩放与四档缩放下，标签、说明与错误在字段宽度内换行不被截断，错误图标不改变消息区高度。
- 错误在首次出现与变化时只播报一次；重复渲染、悬停、暂停与重新聚焦不重复播报；完成语义树快照核对 invalid、required、readOnly、disabled、名称、描述与错误关系，字段内没有匿名控件；label 点击只聚焦控件。
- disabled 字段不可聚焦、不接收指针与键盘、不触发事件、不显示错误且不暴露 invalid；readOnly 字段可聚焦、可复制、不触发 `on_change`、仍可显示错误；必填标记对辅助技术隐藏而 required 状态存在；placeholder 不进入名称。
- 仅边框颜色变化不构成错误表达：错误同时有文字、图标与 invalid 语义；四个主题与高对比下说明、错误、禁用状态的对比度与状态线索通过检查。
- 字段在无效时不移交焦点；页面没有在字段之外再为同一错误建立重复 live 播报；字段组件不含裸颜色、裸字号、裸间距与裸时长入口。
