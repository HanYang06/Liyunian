# 列表选择

相关文档：[kernel-components.md](kernel-components.md) · [overlays.md](overlays.md) · [focus-keyboard.md](focus-keyboard.md) · [scrolling.md](scrolling.md) · [accessibility.md](accessibility.md) · [color-surfaces.md](color-surfaces.md) · [icon-set.md](icon-set.md) · [radio-group.md](radio-group.md)

## 1. 它是什么

Listbox 是单选值选择浮层内部的列表契约：它定义选项的语义与状态、活动项与选中项的区别、列表内的键盘与指针操作、typeahead，以及它与滚动和虚拟化的分工。v0 的 `Select` 用它作为展开后的选项列表；Listbox 不是页面直接放置的独立内核组件，也不替代表单里的常驻列表。

它是单选列表：一次只允许一个已提交的值。v0 不提供分组、分段标题、多选、复选框式选项、筛选或搜索输入框、异步加载、逐项图标与说明、创建新选项、拖拽重排与嵌套浮层。这些不是实现细节，而是语义缺位：需要其中任何一项时由新组件或新协议承担，不往 Listbox 或 `Select` 的参数表里塞开关。

Listbox 不拥有 `Select` 的触发控件、字段框架、弹出位置、打开与关闭生命周期以及焦点归还；它也不实现虚拟化的测量与滚动机制。这些分别属于 `Select`、浮层与滚动子系统。

## 2. 解剖与选项

列表由 listbox 容器与若干 option 组成，对应 `Role::ListBox` 与 `Role::ListBoxOption`。每个选项由稳定的值、可见标签与可选禁用组成。值在列表内唯一，标签在去空白后比较也唯一：重复值会让选中指向不明，重复标签会让活动项、typeahead 与读屏结果产生歧义，两者都是调用方的数据错误。`Select` 的静态诊断按以下优先级返回第一条：空或仅空白字段标签为 `Select 缺少标签（可访问名称来源）`；空选项集为 `Select 缺少选项`；空或仅空白选项标签为 `Select 选项标签不能为空（可访问名称来源）`；按声明序号（从 1 起）先 `i` 后 `j` 的第一对重复值写作 `Select 选项值重复：第 i 项与第 j 项`；按去空白后文本分组的字典序最小重复标签对写作 `Select 选项标签重复：第 i 项与第 j 项（<去空白后的标签原文>）`。

列表契约本身允许零个选项：此时没有活动项，也没有可提交的值，Esc 与 Tab 仍关闭列表。`Select` 把空选项集当作作者错误（`Select 缺少选项`），因此页面通过 `Select` 不会呈现空列表；全禁用列表是有选项但没有活动项的到达形态，见第 4 节与第 10 节。

选项是单行条目：标签不换行，空间不足时以省略号（`TextOverflow::Ellipsis`、单行）截断，可访问名称始终保留完整标签；列表宽度由 `Select` 与浮层的视口约束决定，需要完整标签时由触发控件或周边内容承担，不在选项里折成多行。选项行高固定为触发控件对应尺寸的 `size.control.*`，命中区覆盖整行。选中标记是图标集中的 `check` 图标，位于行首固定的标记槽内；所有选项都预留这个槽位，选中与否不改变文字起始位置。标记槽边长取 `size.icon.*`（随 `ControlSize` 取 sm/md/lg），放入的 check 字形固定为 `IconSize::Sm`；标记图标对辅助技术隐藏，选中由 option 的 `selected` 状态表达。

选项行的内容是一个宽 Fill 的 `Frame` 行：高度固定 `size.control.*`、间距 `space.2`、水平内边距按档位取 `space.2`/`space.3`/`space.4`、圆角 `radius.2`、垂直居中；行首是边长 `size.icon.*` 的居中标记 `Frame`，其后是 `Text::body` 单行省略标签。背景按状态选择：禁用项只有在选中时铺 `color.state.selected` 底色；启用项按「按下 `color.state.pressed` 优先于悬停 `color.state.hover`，悬停优先于选中 `color.state.selected`」选底色；当前焦点项可见且未禁用时叠加 `border.1` 的 `color.accent.default` 轮廓（活动项）。标签与选中的 check 在常规状态为 primary tone，禁用项为 disabled tone；选中行的 check 图标是装饰性的 `IconGlyph::Check`（Sm，primary tone；禁用时为 disabled tone）。v0 选项只有标签、选中标记与禁用状态，不带图标、说明或任意内容槽。

## 3. 选中项与活动项

选中与活动是两个不同的状态，分别呈现、分别暴露：

- **选中项（selected）**是已提交给 `Select` 的值，由父层受控的 `value` 决定。列表内至多一个选中项；它不随活动项移动、悬停或 typeahead 改变，只在提交后随父层的新值改变。选中项以行首 check 标记、`color.state.selected` 底色（无悬停/按下覆盖时）与 option 的 `selected` 状态共同表达，不只靠颜色。选中项可以是禁用的：禁用选项仍显示原有选中值（保留选中底色、check 标记与 `selected` 语义），但不能再次成为活动项或被提交。
- **活动项（active）**是浮层打开期间键盘或指针停驻的待确认项。启用项存在时至多一个活动项；没有启用项时没有活动项。列表打开时，活动项初始化为当前选中且启用的项；当前选中项不存在或已禁用时，从第一个启用项开始。方向键、Home/End、typeahead 与指针悬停移动活动项；它不改变已提交的值。选中项与活动项可以重合，两项线索同时出现且彼此可辨：选中底色与 check 标记留在已选项，活动项额外有 `color.accent.default` 轮廓；活动项与选中项不同时，选中标记与选中底色留在原项，活动轮廓在另一项。

活动项是待确认的焦点位置，不是选择。方向键移动活动项只改变焦点与高亮；Enter、Space 或点击启用项才提交活动项并改变值。Esc、点击外部、再次点击触发按钮、Tab 离开都会取消并丢弃活动项；再次打开时活动项重新按当前选中值计算，不记忆上次取消的位置。活动项不进入业务值，也不作为 `selected` 暴露给辅助技术。

实际焦点停在活动选项自己的可聚焦目标上：列表作用域是一个 roving 的 `FocusScope`，活动选项是它的焦点成员；窗口 Tab 顺序中整张列表只占一个停靠点，选项不是独立 Tab 停靠点。列表容器通过容器焦点环标记焦点位置，活动项另有不依赖颜色的轮廓；活动项滚出视口时，容器焦点环仍完整可见，逻辑焦点、选中与集合信息仍准确。

## 4. 键盘与焦点

列表展开为一个 `FocusScope`（`Role::ListBox`，名称等于字段标签，`semantic_id("listbox")`）：roving 配置为 `RovingFocus::new(RovingAxis::Vertical, RovingActivation::OnConfirm).wrap(true).home_end(true).typeahead(true)`，`trap(false)`，带 `Collection::container(选项总数)` 与容器 `focus_ring`（`radius.3`）。列表打开时，逻辑焦点随初始活动项进入列表，初始活动项在显示前被最小必要地滚入视口；活动项通过虚拟列表的 `selected_key` 定位，焦点提示优先取活动项行根的可聚焦目标。没有启用项时，列表用一个零尺寸、无角色、可聚焦的 `Pressable` 焦点槽承接焦点，使焦点仍留在列表作用域内，Esc 与 Tab 仍由浮层关闭协议处理；这个槽不建语义节点、不可见、不进 Tab 顺序。

列表打开后的键位：

- Up 与 Down 把活动项移向前一个或后一个启用项，跳过禁用项，首尾环绕；按键被列表消费，不滚动页面；按住可以重复移动。列表内只有一个启用项时活动项不变，也不触发任何事件。
- Home 与 End 把活动项移到第一个或最后一个启用项。PageUp、PageDown 在 v0 不绑定为活动项移动键；长列表的翻页由滚轮、滚动条与程序化滚动承担。
- Enter 与 Space 确认活动项：活动项存在且启用时，若其值不同于当前选中值且设置了 `on_change`，发出一次 `on_change(新值)`，不另发关闭请求；页面在同一轮 `update` 中把 `open` 置为 false 时列表关闭并让焦点回到触发控件（与 `Menu` 的 `on_select` 同型）。若未设置 `on_change`，或提交值等于当前选中值，则只发一次 `on_open_change(false)` 请求关闭（设了回调时），焦点随关闭回到触发控件。没有活动项时 Enter 与 Space 不提交、不关闭。
- Esc 取消：发出一次 `on_open_change(false)`，关闭列表，丢弃活动项，不发出 `on_change`，焦点回到触发控件。
- Tab 与 Shift+Tab 取消并关闭：发出一次 `on_open_change(false)`，焦点按窗口正常 Tab 顺序移到触发控件的下一个或上一个目标，不先回到触发控件。焦点离开浮层即关闭，不留下后台陷阱。
- 首字符与连续输入走 typeahead，见下一节；它只移动活动项，不提交。

关闭状态的触发控件是 `Role::ComboBox`：Enter、Space 与指针激活发出一次 `on_open_change(true)` 请求打开且不移动活动项；Up 与 Down 经焦点模型的 `Expand` 命令走同一打开请求，并在列表打开后从初始活动项前进一步（Up 向 Previous、Down 向 Next，跳过禁用项，按列表作用域的环绕配置环绕）。重复按下方向键不重复产生展开命令；任何新按键或指针按下作废未被消费的待展开步进。`read_only` 的触发控件可聚焦，但不注册打开请求，父层传入的 `open(true)` 也被强制为不展开；`disabled` 不聚焦、不请求打开、不产生事件。

活动项移动时，先确保目标选项被实现并最小必要地滚入视口，再更新高亮；滚动不无条件居中。用户手动滚动列表不改变活动项与选中项；活动项滚出视口后仍是虚拟列表的固定实现项，保留逻辑焦点与焦点目标，滚回时活动高亮恢复。大选项集的实现、回收与计数遵循 [scrolling.md](scrolling.md)。

## 5. Typeahead

Typeahead 按可见标签匹配，不匹配 value、内部键或隐藏文本。匹配是忽略大小写的前缀匹配：标签与输入缓冲都先经 Unicode 小写转换（`to_lowercase`），标签开头的空白被跳过（`trim_start`），再比较字符前缀。v0 不做拼音、首字母、音译、子串、模糊或正则匹配，也不提供输入框。禁用的选项不参与匹配；标签长度按字符序列比较，不按字节。

连续输入在 1 秒（`TYPEAHEAD_WINDOW`）内合并成一个缓冲区，规则如下：

- 首字符把活动项之后的第一个前缀匹配的启用项设为活动项，到末尾后环绕；没有活动项时从首个启用项开始查找。
- 缓冲区内追加字符时，当前活动项仍以完整缓冲区为前缀就保持不动；否则从活动项之后环绕查找第一个以完整缓冲区为前缀的启用项。
- 完整缓冲区没有任何匹配时，退回用最后输入的那个字符作为新的单字符搜索，同样从当前活动项之后环绕；这使连续按同一个字符能在多个同首字符选项之间循环。仍没有匹配时活动项不变。
- 缓冲区在 1 秒无字符输入后清空；任何非字符键（方向键、Home/End、Enter、Space、Esc、Tab）、指针按下或点击、列表关闭与再次打开都清空缓冲区。输入法组字期间不消费按键，只有提交后的文本才进入缓冲区；v0 的 `Select` 触发控件不是可编辑文本，这条规则为以后复用列表契约保留。
- Typeahead 只移动活动项，不提交选择，也不触发 `on_change`；随后 Enter、Space 或点击才提交。

虚拟列表的 typeahead 缓冲是运行时共享的独立缓冲：字符键在焦点模型分派之前被拦截，按惰性标签来源只收集可匹配（启用）选项的完整标签并交由同一匹配算法；命中的逻辑索引设为活动项，最小滚入并请求焦点，焦点落点仍由 roving 作用域保证。列表展开/关闭的转变、非字符键按下与指针按下同时清空键盘分发器的 typeahead 缓冲与虚拟列表缓冲，因此重新打开时不会继承上次的前缀。

## 6. 指针与滚动

指针进入启用项时该项成为活动项（焦点以键盘来源移入，活动轮廓与容器焦点环保持可见），高亮跟随；高亮项移出后活动项保留。在启用项上按下显示按下状态，命中区内释放提交该项并让页面关闭列表，拖出后释放取消，不提交。禁用项不接收活动、按下或提交；指针滑过禁用项不改变当前活动项。点击列表留白或滚动条不提交、不关闭；在列表外按下按 `Select` 的外部点击策略取消关闭。滚轮与滚动条只滚动内容，不移动活动项、不提交选择。悬停、按下与提交与键盘走同一条活动/提交逻辑。

列表内容由 `VirtualList` 承载：滚动占位、共享 `ScrollState` 与 `Auto` 滚动条由虚拟列表提供，不外包一层 `ScrollArea`。列表只实现视口可见范围与 overscan 附近的选项，外加始终实现的活动项；滚动或回收不改变活动索引、选中值或集合计数。悬停、按下与容器的几何/焦点规则在浮层内容内与基础树一致，滚动偏移变化只影响绘制与命中，不重建页面。关闭列表的请求来自浮层协议：外部点击经 `Popup` 的 `dismiss_on_outside_press(true)` 发一次 `on_open_change(false)`；再次点击触发按钮由浮层触发者关闭动作发一次 `on_open_change(false)`；Esc、Tab 与 Shift+Tab 各发一次 `on_open_change(false)`。关闭后焦点归还触发控件；Tab 与 Shift+Tab 把焦点继续到窗口里的相邻目标。

## 7. 状态与外观

列表覆盖选中、活动、悬停、按下、禁用与空列表状态；loading、readOnly 与 invalid 不挂在下拉列表上：`Select` 的必填、只读、禁用与错误属于触发控件与字段框架，列表只负责打开后的选项。空列表没有选项也没有活动项；移动与提交键无效，Esc 与 Tab 仍关闭。没有启用项的列表（全部选项禁用）同样没有活动项，焦点由无角色焦点槽承接，Enter 与 Space 没有可提交目标，Esc 与 Tab 仍关闭。

默认、悬停、按下、选中与禁用按 [color-surfaces.md](color-surfaces.md) 的语义色与状态 token 绘制：普通行在悬停/按下时底色切到 `color.state.hover`/`color.state.pressed`，选中行在无悬停/按下覆盖时显示 `color.state.selected` 底色、行首 check 与 `selected` 语义；悬停与按下优先于选中底色，选中线索仍由 check 标记与语义状态保留。按下优先于悬停。禁用项不绘制悬停、按下与活动高亮，文字与标记用禁用语义色，仍清楚可辨；禁用的选中项保留 `color.state.selected` 底色。活动项有焦点可见时的 `color.accent.default` 轮廓（`border.1`），选中项有对勾，列表容器有 `radius.3` 焦点环；三种线索独立且可叠加。焦点环在列表容器边缘完整绘制，不被滚动区或圆角裁剪吞掉，也不随活动项滚出而消失。选中、活动、悬停与按下的改变即时成立，不做跨行动画或移动过渡，也不使用颜色过渡；减少动态效果下高亮与选中同样立即出现。必要图形对比度按颜色文档：对勾、活动轮廓、焦点环与禁用状态在四个主题与高对比下达标。

## 8. 无障碍与语义

列表暴露 `ListBox` 角色，名称与字段的可见标签一致（由 `Select` 的字段标签作为显式名称给出，不依赖跨树关系），不暴露 multiselectable；每个选项暴露 `ListBoxOption` 角色，名称来自完整可见标签。触发控件暴露 `ComboBox` 角色、`expanded` 状态、受控列表关系与当前值文本；列表打开期间焦点在活动选项上，该选项以焦点状态暴露，与视觉活动轮廓同步。选项的 `selected` 状态只给已提交的选中项，禁用项暴露 `disabled`；活动项不被读成 `selected`。

选项总数与序号按逻辑选项完整暴露：列表容器带 `Collection::container(选项总数)`，每个实现项带 `Collection::item(总项数, 逻辑索引)`（索引从 0 起，按逻辑选项而非已实现顺序）；虚拟化只实现视口附近选项时，总数、序号、选中与活动状态不因未实现或回收而丢失。未实现项不建语义节点；活动项始终是实现集合中的固定项，因此活动项的焦点节点始终存在。

列表打开时读屏随焦点进入活动项，方向键移动时读取新的活动项名称、位置与选中状态，不通过 live 区域播报每次移动；typeahead 不产生额外播报。提交后列表关闭、焦点回到触发控件，触发控件以新值文本被读出；取消不改变值。触发控件暴露 `Role::ComboBox`、`expanded`、`required`/`read_only`/`disabled`/`invalid`、当前值文本（只在存在选中选项时设置，placeholder 不进入值）与指向列表的 `controls("listbox")` 关系；列表节点只在展开时进入语义树，关闭时不挂悬空关系。触发控件的语义动作按角色给出 `Expand`（关闭）或 `Collapse`（展开），可聚焦时加 `Focus`。

选项的语义动作表按角色给出 `Select`，可聚焦时再加 `Focus`。禁用节点在快照中仍由角色得到动作表，但语义派发层按 `disabled` 拒绝执行，因此禁用项在选择与提交上不可操作；启用项的选择动作与 Enter、Space、指针点击使用同一 `Pressable` 激活入口；列表本身只暴露 `Focus`，不暴露多选或取消选择动作。长标签被省略号截断时，可访问名称仍是完整标签；省略号不改变语义文本。

全禁用列表的焦点槽零尺寸、无角色，不建语义节点，因此此时语义树的焦点项为 `None`；实际焦点仍由槽承接，Esc 与 Tab 照常关闭。列表关闭后，列表与选项节点整体隐藏出语义树；重新打开时以新的活动项重新建树。

## 9. 与 Select、Menu、VirtualList、ListRow、RadioGroup 的边界

- **`Select`**：拥有触发控件、字段框架、当前 `value`、打开与关闭的意图、浮层定位与生命周期、`on_open_change` 与最终 `on_change`、提交后焦点归还。Listbox 只在已打开的浮层里提供选项、活动项、列表内键盘与 typeahead，并把提交意图交回 `Select`。关闭原因沿用浮层定义；提交产生的新值由 `Select` 发出。触发控件在关闭状态下 Enter 与 Space 打开且不移动活动项，Up 与 Down 打开并从初始活动项前进一步；其余键位属于列表内的契约。
- **`Menu`**：菜单是一组可执行动作，激活项直接执行并关闭，没有持久的已提交值，也没有选中标记的语义；菜单可以有分隔线、图标与快捷键提示，v0 只有单层。Listbox 是选值，激活提交一个值，选中项持久存在，没有分隔线、快捷键提示与动作副作用。两者共享方向键、typeahead 与 Esc 的交互惯例，但角色、事件与状态不能互换。
- **`VirtualList` 与 `ScrollArea`**：`VirtualList` 负责选项的实现、回收、可变高度测量、滚动锚定、逻辑焦点保持、总数与 `Auto` 滚动条（与 `ScrollArea` 同构的滚动占位和共享 `ScrollState`）；`ScrollArea` 是一般滚动容器的视口与滚动条。Listbox 在其上提供列表语义、选中与活动、禁用、typeahead 与提交/取消。大选项集（包括一万项级以上）只实现视口与 overscan 附近选项，每帧工作不随总选项数线性增长；方向的 Home/End 与 typeahead 在逻辑索引上按需读取标签，不物化全量元素。
- **`ListRow`**：`ListRow` 是集合里用于排版与展示的行，可带说明、元信息与前后槽位，不提供 option 的选中语义；Listbox 选项不是 `ListRow`，不继承它的多槽结构，也不因为外观像列表行就复用它的语义。
- **`RadioGroup`**：常驻的单选组方向键直接选中，无待确认项，也不能取消；Listbox 在可取消的浮层里用活动项等待确认，方向键只移动活动项，Enter、Space 或点击才提交。两者的值模型与事件时机不同，不共享「方向键即选中」的实现约定。
- **`Tabs`**：标签页切换并列视图，不选择表单值，不使用 listbox 角色。
- **不包含**：分组与标题、多选、筛选搜索与异步结果、选项图标与说明、创建新选项、自由文本、拖拽、子菜单或嵌套浮层，以及作为页面常驻组件使用的独立 Listbox 或通用 List。

## 10. Select 内的 Listbox 组成

`Select<V, M>` 是 `gelv_components` 中承载这组列表契约的实现：`SelectOption<V>::new(value, label)` 可 `.disabled(bool)`；`Select::new(label, value: Option<V>, options)` 链式 `.placeholder`、`.description`、`.error`、`.required`、`.read_only`、`.disabled`、`.size`、`.show_label`、`.open`、`.on_change`、`.on_open_change`。字段根、标签与消息区使用 [field-framework.md](field-framework.md) 的共享构造；标签行包成无角色 `Pressable`（`focusable(false)` + `focus_next(true)`）：点击只把焦点移到同一容器内之后的启用可聚焦目标（触发控件），不打开列表、不产生消息。`V: Clone + PartialEq + 'static`，重复值与重复标签诊断用序号与标签文本定位，不要求 `V: Debug`。

触发控件是 `Pressable`（`Role::ComboBox` → `FocusRole::ComboBox`，`semantic_id("trigger")`、`focusable(!disabled)`、`focus_radius(radius.3)`）：带 `expanded(展开态)`、`required`、`read_only`、`disabled`、`invalid`（字段有效错误）、当前选中标签的 `value`、可见标签存在时的 `labelled_by("label")`、有效说明存在时的 `described_by("description")`、无效时的 `error_message("error")`，展开时再挂 `controls("listbox")`。内容是一个字段外框 `Frame`：宽 Fill、高 `size.control.*`、水平内边距按档位、间距 `space.2`、垂直居中、圆角 `radius.3`、边框 `border.1`，颜色按字段外框规则（常规 `color.bg.surface`/`color.border.default`，无效 `color.danger.default`，禁用 `color.bg.disabled`/`color.border.subtle`）。有当前值或 placeholder 时显示 `Text::body` 单行省略文本（当前值为 primary tone，placeholder 为 muted tone，禁用为 disabled tone）；其后是弹性 `Spacer` 与装饰性 `IconGlyph::ChevronDown`（Sm、secondary；禁用时 disabled）。关闭状态下只在未禁用、未只读且设了 `on_open_change` 时绑定激活回调 `on_open_change(true)`；展开时触发控件不再绑定打开请求，再次点击由浮层触发者关闭动作发 `on_open_change(false)`。

展开状态由 `open`（默认 false）与字段属性共同决定：有效展开为 `open && !disabled && !read_only`，字段禁用或只读时连父层传入的 `open(true)` 也被强制为不展开。弹出层是 `Popup`：`open(有效展开)`、`content(listbox)`、`placement(Bottom, Start)`、`dismiss_on_outside_press(true)`、`focus_content(true)`、`on_open_change` 转发到页面；`Popup` 没有单独的 `on_dismiss` 回调入口，所有关闭请求都走 `on_open_change(false)`。弹出层属于浮层，字段高度不因展开改变。

列表内容是宽 Fill 的列（`Frame::column`）：`VirtualList::<String, M>` 以完整标签作为稳定 key，`item_height(VirtualItemHeight::fixed(size.control.*))`、`height(SizeRule::Hug)`（按内容总高度收缩并夹到浮层安全区）、默认 `overscan` 为 4、`auto_scope(false)`、`width(Fill)`、`reveal_initial_active(true)`；`typeahead` 标签来源按逻辑索引返回完整可见标签，禁用索引返回 `None`；`selected_key` 取初始活动项（当前选中且启用项优先，否则首个启用项的标签）。全部选项禁用时在列尾追加一个零尺寸、无角色、可聚焦的 `Pressable` 焦点槽，承接列表作用域的焦点。`FocusScope` 包装这一列：`Role::ListBox`、名称等于字段标签、`semantic_id("listbox")`、roving 配置如上、`trap(false)`、`Collection::container(选项总数)`、`focus_ring(radius.3)`。每个选项是 `Pressable`：`Role::ListBoxOption`、名称等于完整标签、`selected` 只给父层当前值对应的选项、`disabled`、`focusable(!disabled)`、`Collection::item(总项数, 逻辑索引)`、`focus_radius(radius.2)`，行内容与视觉按第 2 节构造。

初始活动项、键盘、typeahead 与指针的接线按以下方式成立：初始活动项取当前选中且启用项，否则首个启用项，虚拟列表打开前的 `reveal_active` 让它最小滚入视野；初始焦点提示优先取虚拟列表活动项的行根目标。关闭态 Enter/Space/指针激活触发控件打开且不移动活动项；关闭态 Up/Down 经 `FocusModel` 的 `KeyCommand::Expand` 走同一打开请求并在打开后的下一帧从初始活动项前进一步（跳过禁用、按列表作用域环绕）。列表内方向键/Home/End 由运行时虚拟列表接线跨全量逻辑项移动活动项（跳过禁用、首尾环绕、最小滚入、请求落焦点），PageUp/PageDown 在 Listbox 不绑定；Enter/Space 由 roving 的 `OnConfirm` 产生确认命令并激活活动选项。字符键由运行时虚拟列表 typeahead 拦截并只移动活动项；非字符键、指针按下、浮层关闭与再次打开清空缓冲。`Role::ListBox` 作用域内启用选项的悬停把焦点以键盘来源移到悬停项（活动项与容器焦点环保持；移出后保留），按下/释放与键盘提交共用 `Pressable` 激活路径，拖出取消。外部点击与再次点击触发按钮各经浮层协议发一次 `on_open_change(false)`。

提交、取消与重建策略：一次激活最多产生一条页面消息——异值提交且设了 `on_change` 时只发 `on_change(V)`，页面在同一轮 `update` 中把 `open` 置为 false（与 `Menu` 的 `on_select` 同型；页面不接受时列表保持打开、值保持旧值）；未设 `on_change` 或提交当前同值时只发 `on_open_change(false)`；Esc、外部点击、Tab/Shift+Tab 与触发按钮关闭各发一次 `on_open_change(false)`。Tab/Shift+Tab 离开把焦点继续到触发控件的下一个/上一个窗口 Tab 目标，其余关闭把焦点归还触发控件。`Select` 每次构建新建 `VirtualListState`（内含共享 `ScrollState`）：页面重建或重开时，列表按当前选中项（否则首个启用项）重新计算初始活动项并滚入视野；打开期间的滚动、键盘与悬停不触发页面重建，滚动位置与活动项保持。活动项是 `VirtualListState` 中的逻辑索引，不是按稳定值保存的独立游标；选中项由父层 `value` 与 `selected_key` 按稳定标签映射。因此滚动与回收不改变活动项，页面重建（包括选项重排）会按新的选中项重新初始化活动项。

语义关系与焦点：触发控件只在展开时挂 `controls("listbox")`，列表节点与选项只在展开时进入语义树；列表节点名称等于字段标签，带 `Collection::container`，每个实现项带 `Collection::item`、`selected` 与 `disabled`。活动项是聚焦的选项语义节点，读屏随焦点读取名称、位置与选中状态；方向键与 typeahead 不产生 live 播报；提交后焦点回到触发控件并读出新的值文本。全禁用列表的焦点槽不建语义节点，此时语义焦点为空；列表之外的 `Select` 字段标签、描述与错误关系仍由触发控件承接。

## 11. 不变量

- 单选：至多一个选中项、至多一个活动项；活动项不改变选中值，方向键、Home/End、typeahead 与悬停都不提交；提交只由 Enter、Space 或点击启用项触发。
- 提交时只有值实际改变才发一次 `on_change`；提交已选值、取消、外部关闭、触发按钮关闭与 Tab 离开都不发 `on_change`。取消不改变已提交值。异值提交不会同时发出 `on_change` 与 `on_open_change(false)`；设了 `on_change` 的异值提交由页面在同一次更新中把 `open` 置为 false 完成关闭，未设 `on_change` 或同值提交只发关闭请求。
- 禁用项永远不能成为活动项、不能被提交、不参与 typeahead；它仍可保留当前选中值。没有启用项时没有活动项，焦点由无角色焦点槽承接，Enter 与 Space 无提交目标。
- 焦点始终属于列表焦点作用域；选项不是独立的 Tab 停靠点，窗口 Tab 停靠点只有一个；活动项是固定实现项，滚出视口时不被回收，逻辑焦点、选中、计数与位置信息不丢失。
- Typeahead 只看可见标签前缀，只移动活动项，缓冲区按 1 秒窗口、非字符键、指针按下与列表开关清空；禁用项跳过。
- 列表不拥有触发控件、浮层定位、字段错误与虚拟化机制；不提供分组、多选、搜索、图标、说明与嵌套；列表宽度随浮层内容区 Fill、由视口约束，选项单行省略而语义名称完整。
