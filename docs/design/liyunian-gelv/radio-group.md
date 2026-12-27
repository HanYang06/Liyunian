# 单选组

相关文档：[kernel-components.md](kernel-components.md) · [field-framework.md](field-framework.md) · [accessibility.md](accessibility.md) · [focus-keyboard.md](focus-keyboard.md) · [color-surfaces.md](color-surfaces.md) · [component-api.md](component-api.md) · [listbox.md](listbox.md)

## 1. 它是什么

`RadioGroup` 让用户从一组互斥选项里选出一个值。组拥有当前值与变更事件，内部由多个 Radio 项组成；每个项由指示器和标签构成，带有值、标签与可选的禁用状态。公开的构造入口是组，Radio 项作为组的条目存在，不脱离组单独承担互斥选择。

单选一旦成立，交互本身不能把它清空：再点已选项、再按 Space 都不会取消；清空只由父层把受控值设为空来表达，属于上层单独处理。组也不替页面校验是否必选；它只显示父层给出的组级错误。

单选组不是复选框组、开关、标签页或下拉选择。它的选项通常很少并且全部可见；选项很多或空间受限时用 `Select`，见 [listbox.md](listbox.md)。

## 2. 公开形状与数据语义

公开类型是 `RadioGroup<V, M>`、`RadioOption<V>` 与 `RadioGroupDirection::{Vertical, Horizontal}`，其中 `V: Clone + PartialEq + 'static`、`M: Clone + 'static`；`V` 不要求 `Debug`。`RadioGroupDirection` 是闭集且 `#[non_exhaustive]`，默认 `Vertical`；`RadioOption<V>` 由 `RadioOption::new(value, label)` 构造并可 `.disabled(bool)`（默认 false）。`RadioGroup::new(label, value: Option<V>, options: impl IntoIterator<Item = RadioOption<V>>)` 接受组标签、父层受控值与选项集合，默认方向 Vertical、尺寸 Md、非必填、启用、无说明与错误；链式入口为 `.description(impl Into<String>)`、`.error(impl Into<Option<String>>)`、`.required(bool)`、`.disabled(bool)`、`.direction(RadioGroupDirection)`、`.size(ControlSize)`、`.on_change(impl Fn(V) -> M + 'static)`。组没有 `show_label`、`read_only` 或 `loading` 入口。

组的值是受控的、可空的稳定标识：`value` 为某个选项的值或没有选择。每个选项由稳定的值、可见标签与可选禁用组成；值在组内唯一，重复值、空组标签与空选项标签是调用方的数据错误。当前值不在选项集合时，组呈现为没有选中项，不报错，等待父层修正数据；重新渲染或选项重排后，选中状态仍按值绑定，不按数组下标。

值为空是合法状态：初始没有选择时不替用户预选任何一项，必填校验由父层在合适的时机把错误文字传给组。用户选择不同选项时，组发出一次 `on_change(下一个值)`；父层在下一次渲染把 `value` 设为该值（并重建组）后，组才显示新的选中项。属性变化与普通重渲染不触发 `on_change`；父层没有接受新值时，选中显示保持旧值，焦点移动按第 4 节的规则进行。选中项被点击或按 Space 不产生事件；没有取消选中的事件。组不在挂载时自动触发 `on_change`，也不因选项标签变化而改变值。

组对数据的局部静态校验按以下优先级返回第一条可读诊断：空或仅空白组标签为 `RadioGroup 缺少标签（可访问名称来源）`；没有选项为 `RadioGroup 缺少选项`；任一选项标签为空或仅空白为 `RadioGroup 选项标签不能为空（可访问名称来源）`；重复值按选项声明序号的组合先 `i` 后 `j` 找到第一对，返回 `RadioGroup 选项值重复：第 i 项与第 j 项`（从 1 起；因为 `V` 没有 `Debug` 约束，诊断用序号定位）。选项标签在组内没有唯一性检查；可访问名称由选项标签直接给出，页面让可见标签保持可区分。

## 3. 解剖与布局

组由三部分组成：组标签框架、选项集合、组消息区。组标签、可选说明与组级错误沿用 [field-framework.md](field-framework.md) 的纵向结构：字段根是宽 Fill 的 `VStack`（间距 `space.2`、语义作用域），标签在上，选项集合居中，说明或错误在下；消息区常驻一行 `type.caption` 行高，错误出现时取代说明而不改变组标签与选项集合的位置。与单值输入的区别在于关联对象：这些关系指向整个组，而不是某一个输入控件。组标签始终可见，由 `Text::label`（primary，禁用时 disabled）加 `semantic_id("label")` 构成，必填时在标签后追加 `4dp` 圆点（常规 `color.danger.default`，禁用 `color.border.subtle`）；组标签使用 `LabelFocus::None`，点击组标签不聚焦任何选项，也不会产生消息。

选项集合位于组级 `FocusScope` 内。每个选项是一个 `Pressable`，其内容是一个 `Frame` 行：最小高度取 `size.control.*`、间距 `space.3`、垂直居中；纵向组里行宽 Fill，纵向 `VStack` 的项间距为 `space.3`；横向组里行按内容 Hug，横向 `HStack` 的项间距为 `space.5`，不自动换行。竖向与横向的阅读顺序都是选项声明顺序；横向排列不改变屏幕阅读器的位置计数与 roving 顺序。选项的命中带是整行：在纵向组中撑满字段内容宽度，在横向组中包住指示器、间距与标签；指示器本身不是独立命中目标，点标签与点指示器等价。选项只接受纯文本标签，没有逐项说明、图标或任意子树；大组选项不虚拟化，选项很多时改用 `Select`。

每个选项的指示器是固定边长的 `Frame`：边长取 `size.icon.*`（Sm 16dp、Md 20dp、Lg 24dp），圆角 `radius.full`，垂直居中于整行（长标签换行时指示器对齐整行的垂直中心，不单独对齐首行）。常规未选中项背景取 `color.bg.surface`、外圈为 `border.1` 的 `color.border.default`；选中项背景仍为 `color.bg.surface`、外圈改为 `border.2` 的 `color.accent.default`，并在中心放一个 `8dp`（`space.3`）的 `radius.full` 内点，颜色取 `color.accent.default`。悬停或按下时指示器背景分别取 `color.state.hover`/`color.state.pressed`；选中项的悬停/按下把外圈与内点的强调色改为 `color.accent.hover`/`color.accent.pressed`。禁用项背景取 `color.bg.disabled`、外圈取 `color.border.subtle`，选中时的内点也取 `color.border.subtle`。标签使用 `Text::body`，常规为 primary tone，禁用为 disabled tone，长标签按行宽换行。

选项的命中带高度不小于对应尺寸的 `size.control.*`，这些尺寸档都大于 `size.hit.min`；尺寸档改变指示器边长与行最小高度，标签字号不随尺寸档缩小。组根宽度占满父布局分配的宽度（字段根 Fill），选项集合在纵向时逐行撑满、横向时由 `HStack` 按内容排布；组不设私有固定宽度。

## 4. 键盘与焦点

组的键盘中心是一个 `FocusScope`（`Role::RadioGroup`、名称等于组标签、`semantic_id("group")`），roving 配置为 `RovingFocus::new(RovingAxis::Both, RovingActivation::FollowFocus).wrap(true).home_end(false).typeahead(false)`，不设焦点陷阱（`trap(false)`）。roving 作用域把整组暴露为窗口 Tab 顺序中的一个停靠点：焦点进入组时停在当前选中且启用的项；没有选中项或选中项已禁用时停在第一个启用项；组内没有任何启用项时组没有停靠点，Tab 直接越过。Tab 与 Shift+Tab 正常进入和离开组，没有焦点陷阱。

组内只有焦点所在项属于 Tab 顺序，其余项不在 Tab 顺序里；方向键移动焦点。焦点离开后再进入时，停靠点重新按当前选中且启用的项计算；没有选中则取第一个启用项。父层在某次方向键后没有接受新值时，焦点仍留在移动到的项上继续操作，但离开后再次进入会回到选中项。

方向键的行为：

- Up 与 Left 移向前一个启用项；Down 与 Right 移向后一个启用项；`RovingAxis::Both` 让两种方向键在纵向与横向布局下都可用，不因方向改变键义。到达首尾时环绕到另一端；禁用项不可聚焦，因此被跳过；组内只有一个启用项时移动不产生变化；按住方向键会重复移动。
- 移动焦点与选择同时发生（`FollowFocus`）：焦点落到目标项时产生一次 `RovingSelect` 命令并激活目标项的 `Pressable`。目标项未选中且启用了 `on_change` 时发出一次 `on_change(目标值)`；目标已选中时不发消息；父层接受后选中显示随焦点一起移动，父层拒绝时焦点停在目标项，选中显示停在旧值。
- 方向键被组消费，不让页面滚动；按键产生的命令与辅助技术、指针激活走同一条 `Pressable` 激活入口。
- Home、End、PageUp、PageDown 与首字符 typeahead 在 v0 不作为单选组键位：`home_end(false)` 与 `typeahead(false)` 让这些键不进入组的内部分配。Enter 不选择也不取消（`RadioButton` 的 Enter 激活规则为空，`FollowFocus` 组也不在 Enter 上确认）；选择键只有方向键与 Space。

Space 采用按下挂起、释放激活：按下时组消费按键并记录当前焦点项，释放时若焦点未变则产生 `RovingSelect` 并激活当前项。焦点项已选中时该项没有绑定激活回调，不产生事件也不取消；焦点项未选中且设了 `on_change` 时发出一次 `on_change(焦点项值)`；按住重复按下不会重复激活。Space 被组消费，不让页面滚动。

当前焦点项被禁用、从选项集合移除或整个组被禁用时，焦点按 roving 组的回退规则转移：优先当前选中且启用的项；没有则取第一个启用项；仍没有则组失去停靠点，由窗口焦点规则决定下一个合法焦点。焦点不会留在已禁用或不存在的项上。组被禁用时没有 Tab 停靠点，Tab 跳过整组，指针也不接收任何项。

## 5. 指针操作

在启用项的命中区内按下，项获得指针焦点并显示按下状态；在命中区内释放则激活该项（与当前值不同且设了 `on_change` 时发一次 `on_change`），拖出命中区后释放取消。点击已选中的项只把焦点移到该项，不产生事件，也不取消选中；禁用项不接收命中、悬停或按下。指针点击可以聚焦而不强制显示焦点环（焦点来源为 Pointer，焦点可见性不成立）；随后用方向键移动焦点时焦点来源为 Keyboard，焦点环显示；规则见 [focus-keyboard.md](focus-keyboard.md)。指示器本身不是独立命中目标，点标签与点指示器等价。

## 6. 状态与外观

单选组覆盖 default、hover、pressed、focus-visible、selected、disabled 与 invalid；required 是语义属性，可与这些状态叠加。loading 与 readOnly 不适用于单选组：选项集合暂不可操作时用 disabled 并在组外说明原因；只需要展示不可编辑的固定值时用静态文本或禁用组，不提供半可用的只读单选状态。

- **default**：未选中的启用项显示空指示器（`color.bg.surface` 底、`border.1` 的 `color.border.default` 外圈）与 primary 标签。
- **hover、pressed**：只作用于启用的项；指示器底色切到 `color.state.hover`/`color.state.pressed`；选中项的外圈与内点同时切到 `color.accent.hover`/`color.accent.pressed`；标签保持 primary tone。
- **selected**：指示器显示 8dp 内点与 2dp 的 `color.accent.default` 外圈，并带 `checked` 语义状态；选中同时有点形与边框线索，不只靠颜色。
- **focus-visible**：焦点环跟随当前焦点项绘制在该项命中区的边框盒上（`focus_radius` 取 `radius.3`），不改变布局、不被父级裁剪；指针按下时不显示焦点环，方向键、Tab 与辅助技术来源显示焦点环。
- **disabled**：项或整组的指示器与标签使用禁用语义色（`color.bg.disabled`、`color.border.subtle`、disabled tone），不绘制悬停、按下与焦点环，不接收指针与键盘；禁用形态仍清楚可辨。
- **invalid**：由组级有效错误文字触发，与字段框架一致。错误在消息区表现为装饰性 `IconGlyph::Error`（Sm、danger）加 `Text::caption` danger（`semantic_id("error")`、`semantic_live(Live::Polite)`），组作用域带 invalid 状态与 `error_message("error")` 关系；禁用时错误被抑制、说明回到消息区。组级无效不改变任何选项的指示器、标签、命中带或布局。

选中内点随受控值即时出现或消失，没有跨项移动、弹跳或颜色过渡动画；悬停与按下的颜色按逻辑状态即时切换；减少动态效果下状态仍立即成立。必要的图形对比度按 [color-surfaces.md](color-surfaces.md)：指示器外圈与内点对背景至少 3:1，高对比主题至少 4.5:1；禁用态可低于门槛但保留禁用形态；焦点环至少 3:1。

## 7. 无障碍与播报

组暴露 `RadioGroup` 角色，名称来自组标签（显式 `name(label)`）；说明、错误、required、invalid 与 disabled 状态挂在组上：组作用域带 `required`、`invalid`、`disabled` 状态，有效说明存在时同时写入节点 `description` 与 `described_by("description")` 关系（指向消息区的说明文本节点），有效错误存在时写 `error_message("error")` 关系（指向错误文本节点）。组的语义动作只有 `Focus`（`Role::RadioGroup` 的角色动作表）。

每个选项暴露 `RadioButton` 角色，名称来自其可见标签；`checked` 由受控值决定（选中为 `On`，未选中为 `Off`），`disabled` 与焦点状态准确。选项在内部同时设置 `selected(selected)`，这个标志供 roving 入口挑选「当前选中且启用的项」；语义模型不允许 `RadioButton` 携带 `selected` 状态，选项快照因此只有 `checked`，没有 `selected`。选项按声明顺序相对于组内计数：组带 `Collection::container(选项总数)`，每个选项带 `Collection::item(总项数, 零基索引)`；禁用项仍计入总数与序号，跳过禁用项不改变计数。选项的 `Pressable` 用 `focusable(!禁用)` 控制是否可进入焦点，禁用项仍在语义树与几何树里，只是不可聚焦；选项不设显式 `semantic_id`，语义节点 id 由语义构建按作用域与顺序分配。

语义动作表按角色给出：每个 `RadioButton` 节点列出 `Select`，可聚焦时再加 `Focus`。禁用节点在快照中仍由角色得到动作表，但语义派发层检查 `disabled` 状态并拒绝执行，因此禁用项在选择与聚焦上不可操作。启用选项的 `Select` 与方向键、Space 和指针点击走同一条 `Pressable` 激活入口；已选项没有绑定激活回调，对其 `Select` 不产生消息。组本身不暴露选择或取消动作。

所有项都留在语义树中，不因为不在 Tab 顺序而隐藏；语义树顺序等于选项声明顺序，也等于纵向或横向布局下的逻辑阅读顺序。读屏的虚拟光标可以逐项阅读，roving 只决定键盘 Tab 停靠点与当前焦点项。

组内选中的变化通过 `checked` 状态与焦点项的朗读体现，不额外建立 live 播报；方向键连续移动时不向 live 区域写入内容，避免逐项刷屏。组错误消息是唯一的校验播报者，按字段框架在首次出现或变化时以 polite 播报一次；错误清除不播报；控件状态变化不重复播报。用户用指针选择后，语义树中的 `checked` 同步更新，辅助技术读到的选中项与视觉一致。

## 8. 边界

- 与 `Checkbox`：复选框彼此独立、可选多个并支持 indeterminate；单选组恰好选一个，不提供部分选中。
- 与 `Switch`：开关立即生效的布尔设置；单选组是用于表单提交的互斥值选择。
- 与 `Select`：两者都是单选值入口。选项少且需要一眼看全时用单选组；选项多、需要滚动或虚拟化时用 `Select`。`Select` 的浮层列表见 [listbox.md](listbox.md)，其活动项在确认前不提交；单选组的方向键直接选择，不设待确认项。
- 与 `Tabs`：标签页切换并列视图，不表达表单值；单选组没有对应面板。
- 与分段控件：v0 不提供分段样式或工具条变体；需要时是以后的新组件，不是 `RadioGroup` 的变体参数。
- 选项集合在组内是平的：不嵌套单选组、不提供分组标题、不提供多列排布；长选项集用 `Select`。选项没有说明、图标与任意内容槽。
- 点击已选项不能清空；需要「无偏好」或「不选」时，调用方把它作为显式选项提供，语义由页面决定；必填校验不通过时只显示组错误，不自动改值。
- 组不执行校验、异步加载、读业务数据；没有 loading、readOnly 或可搜索状态；组不发出 `on_focus`、`on_blur` 或触摸类事件，roving 的活动焦点是组内部的短暂表现状态，不是业务值，不暴露给页面。

## 9. 不变量

- 组未被禁用且组内有启用项时恰有一个 Tab 停靠点（选中且启用项优先，否则首个启用项）；方向键移动焦点与选择，Space 选中焦点项，二者都不取消选中。
- 选中值只由父层受控的 value 决定；用户交互只通过 `on_change` 表达选择不同值的意图，属性变化与重渲染不发事件，重复选择已选值不发事件，点击已选值与按 Space 都不取消。
- 选择按稳定值绑定，不按下标；重复值与空标签是数据错误；当前值不存在时呈现无选中。
- 禁用项不可聚焦、不可点击、不参与方向键、不产生事件；整组禁用时没有停靠点；指针、键盘与语义派发都拒绝禁用项上的操作。
- 错误与 invalid 同源且挂在组上，错误文案在消息区承载校验结果；选中、焦点、禁用、错误都不只靠颜色。
- 组标签、选项集合与消息区沿用字段框架的纵向结构与布局稳定规则；`RadioGroup` 与 `RadioButton` 角色共同成立，`checked` 只由受控值决定，`selected` 不作为语义状态暴露。
