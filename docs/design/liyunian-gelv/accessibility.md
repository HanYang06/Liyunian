# 无障碍契约

相关文档：[focus-keyboard.md](focus-keyboard.md) · [color-surfaces.md](color-surfaces.md) · [typography.md](typography.md) · [overlays.md](overlays.md)

## 1. 它是什么

无障碍契约是格律对所有原语与组件的语义要求：界面向辅助技术、键盘用户以及不同视觉能力的用户提供可理解、可操作的信息。它不是美化后的可选项，也不在最后补一层 ARIA；语义从原语层的角色、名称、状态、动作和结构开始，由组件的语义树与平台适配器完成暴露。

这组要求覆盖键盘可达与焦点（细节在 [focus-keyboard.md](focus-keyboard.md)），语义树的角色、名称、描述、值、状态、动作与关系，对比度、非颜色依赖、缩放与减少动态效果，以及播报与虚拟列表的语义结构。它不覆盖 HTML 邮件正文的无障碍（那是上层独立渲染面，需要另行验证），不承诺所有屏幕阅读器组合的完整认证（平台验证以 Windows UI Automation 的语义树与代表性读屏冒烟为对象），也不包括富文本编辑器的完整无障碍。

## 2. 语义树模型

每个绘制出的 UI 元素如果对用户有意义，就产生一个语义节点；抽象容器不必都有节点，没有暴露语义的绘制内容视为装饰。节点形状是：

~~~text
SemanticNode
  role               角色
  name               名称
  description        可选描述
  value              值（文本、数值、范围等）
  states             状态集合
  actions            可执行动作集合
  bounds             屏幕/窗口坐标矩形（供辅助技术定位）
  children           逻辑子节点
~~~

角色用受控词汇，按行为而不是外观选择：`Window`、`Dialog`、`Pane`、`Group`、`Button`、`CheckBox`、`RadioButton`、`RadioGroup`、`Switch`、`ComboBox`、`TextInput`、`MultilineTextInput`、`List`、`ListItem`、`ListBox`、`ListBoxOption`、`Menu`、`MenuItem`、`TabList`、`Tab`、`TabPanel`、`Tooltip`、`Progress`、`Slider`、`Separator`、`Image`、`Text`、`Heading`、`ScrollView`。角色集合向标准无障碍词汇（ARIA 语义与 Windows UI Automation 控制模式）对齐；映射由适配层负责，平台桥以 AccessKit 作为语义桥。底座不提供的暴露由适配层自行接入，不把这个缺口留给页面。

树结构是逻辑阅读顺序，不是绘制顺序的简单转录。装饰性容器与视觉分组不产生噪声节点，真正的分组用有语义的组承载。树在布局、数据与焦点变化后保持一致；模态浮层打开时，后台语义子树对辅助技术不可达，表现为 `accessible=false` 或从树中隐藏。

## 3. 名称、描述与值

名称来自可见文本或显式标签；图标按钮、图像按钮与没有可见文字的控件提供可访问名称。缺失名称是组件实现的错误，由语义树校验拒绝，而不是由页面记得补。输入控件的标签关联通过 aria 风格的 label、description、error 关系指向输入：标签、帮助文字与错误信息是显式的静态文本节点，placeholder 不承担唯一标签。

装饰性图标与插图不暴露语义；信息性图像提供替代文本，纯图片文本也有替代文本。静态文本自然读出，不因视觉分行拆成多个噪声节点；空或仅空白的文本不产生节点。可编辑值暴露其值与只读、无效状态；选区在语义模型里没有独立字段，密码类输入另行设计。数值与进度控件暴露值、最小/最大值与是否不确定，不能只表现为一个旋转的图形：`Role::Progress` 使用 `range`，`value` 为 `None` 表示不确定态，`Spinner` 另写 `busy`。

## 4. 状态与动作

语义状态包括 `focused`、`disabled`、`checked`（三态）、`selected`、`expanded`、`pressed`、`required`、`invalid`、`modal`、`read_only`、`busy`、`multiselectable` 与 `live`；视觉、实际行为与语义三者保持一致。可选状态的 `None` 表示“不适用”，`Some(false)` 表示“适用且为假”，这一区别决定平台是否生成 SelectionItem 之类的模式。

动作只对可执行的节点暴露，动作行为与键盘、指针一致：`Invoke` 对应 Enter/Space 或点击，`Toggle` 对应切换，`Select` 对应选中项，`Expand`/`Collapse` 对应展开与折叠，`SetValue` 对应文本或数值设置，`Increment`/`Decrement` 对应步进，`Focus` 对应把焦点移入，`Dismiss` 对应 Esc 或关闭。禁用节点不接收焦点、指针或激活动作；加载节点暴露 `busy`，是否仍可操作由组件规则决定，节点名称不因加载图形而隐藏。

列表与虚拟列表暴露总项数以及项的逻辑索引；虚拟化不可见的项仍计入总数，不因未实现就假装不存在。模态在语义上标明 `modal` 并把可访问范围限制在模态子树内，返回焦点由焦点层同步处理。`error_message` 关联要求声明它的节点同时处于 `invalid`，错误消息与无效状态同时成立。

## 5. 播报与实时变化

Toast、异步成功与失败、字段校验结果、加载完成等需要播报的信息使用 live-region 语义：一般信息为 `Polite`，紧急且可能打断用户的信息为 `Assertive`。不是每个变更都播报，连续输入、滚动、悬停、每一帧加载都不制造无限通知。同一事件只由字段或 Toast 宿主之一播报，页面不重复包一层 live 区域。视觉出现不等于播报发生，验证以语义树变化为准而不只看截图。

闭集角色表没有独立的 LiveRegion、Status 或 Alert 角色，播报用 `Role::Text` 加 `States.live` 表达，平台桥映射到 AccessKit `set_live`。字段错误消息用 `semantic_live(Polite)`，错误文本进入消息区并以关系指向字段；Toast 公告的等级由 `ToastTone::live()` 决定，`Info`、`Success`、`Warning` 为 `Polite`，`Danger` 为 `Assertive`。语义树构建把公告作为 Window 根下的 `Role::Text` 节点（稳定 id `window/live-announcement-{id}`）保留最近一批，直到新公告到达；空文本或 `Live::Off` 的公告不进入树。方向键、悬停、滚动与每次加载帧不写 live 区域。

## 6. 视觉与缩放

文本与必要图形的对比度按 [color-surfaces.md](color-surfaces.md) 的标准；高对比主题是正式 profile。焦点、选中、错误、必填与禁用不只靠颜色表达，同时有形状、文本、图标或语义线索。界面支持至少 100%–200% 的统一 UI 缩放；缩放后文字可读、内容可滚到、不因重叠与裁切变得不可达，独立字号缩放不在范围内。最小命中区取 theme-metrics 的 `size.hit.min`，视觉图标可以更小，交互目标不缩小。

减少动态效果遵守宿主设置，按 [motion.md](motion.md) 减少位移、缩放与闪烁；重要状态信息不放在动画结束之后，状态在减少动态效果下立即可见。颜色不是焦点或选中的唯一线索，界面也不允许闪烁干扰。

## 7. 键盘、焦点、阅读顺序

所有可完成的任务都可以只用键盘完成，规则详见 [focus-keyboard.md](focus-keyboard.md)。界面没有键盘陷阱，模态的焦点循环是唯一例外，并且 Esc 可以退出（除非退出动作被明确禁用并有无障碍替代）。顺序按逻辑阅读顺序决定，视觉坐标数字不决定 Tab 顺序；只有可交互内容参与 Tab 序列，复合控件采用 roving focus，不把每个子项都做成独立停靠点。

打开模态时焦点进入模态并显示，关闭时回到触发者；触发者丢失时按焦点规则回退。语义树的节点顺序与 `children` 是逻辑前序，Tab 顺序由焦点模型的目标顺序给出，两者都来自元素树的逻辑顺序而不是绘制顺序。文本、代码中的时间与状态信息按可理解的顺序提供，不依赖视觉位置。

## 8. 实现机制

**语义模型。** 平台无关语义模型在 `gelv_ui::semantics`。`NodeId` 包装调用方提供的稳定 key（重排、插入与虚拟列表回收不改变已有节点 id，空或纯空白 id 与重复 id 在构建时被拒）；`SemanticId` 是组件在自身作用域内声明的相对标识，校验拒绝空或仅空白、包含 `/`、包含空白或控制字符的值，错误是中文 `UiError`（「语义 id 不能为空或仅空白」「语义 id `{id}` 是相对标识，不得包含 '/'」「语义 id `{id}` 不得包含空白或控制字符（发现 U+{:04X}）」），`From<&str>`/`From<String>` 是带调用位置 panic 的字面量入口。

`Role` 是 29 个角色的闭集（上列 `Window` 到 `ScrollView`），每个角色带有允许的状态与动作表：`Button` 允许 Invoke/Toggle/Focus，`CheckBox` 与 `Switch` 允许 Toggle/Focus，`RadioButton`、`Tab`、`ListBoxOption` 允许 Select/Focus，`ListItem` 允许 Select/Invoke/Focus，`MenuItem` 允许 Invoke/Focus，`ComboBox` 允许 Expand/Collapse/Focus，`TextInput` 与 `MultilineTextInput` 允许 SetValue/Focus，`Slider` 允许 SetValue/Increment/Decrement/Focus，`Dialog` 允许 Dismiss，`Menu` 与 `ListBox` 允许 Focus/Dismiss，`RadioGroup`、`List`、`TabList` 与 `ScrollView` 允许 Focus，其余容器与内容角色不允许动作；要求非空名称的角色包括全部交互控件、内容、进度、滑块、工具提示、对话框、单选组与选项列表，`Window`、`Pane`、`Group`、`List`、`Menu`、`TabList`、`TabPanel` 与 `Separator` 可以匿名。

`Action` 是 10 个动作的闭集：`Invoke`、`Toggle`、`Select`、`Expand`、`Collapse`、`SetValue`、`Increment`、`Decrement`、`Focus`、`Dismiss`；快照中的动作按 `Action::ALL` 顺序排列并去重。`States` 有 13 个键：`focused`、`disabled`、`selected`（`Option<bool>`）、`checked`（`Option<ToggleState>`）、`pressed`（`Option<ToggleState>`）、`expanded`（`Option<bool>`）、`required`、`invalid`、`modal`、`read_only`、`busy`、`multiselectable`、`live`（`Live::{Off, Polite, Assertive}`）；`ToggleState` 为 `Off`/`On`/`Mixed`。`focused` 不出现在节点输入里，只由 `TreeBuilder::focus` 派生；`read_only` 只用于文本输入与只读组合框，`modal` 只用于 `Dialog`，`multiselectable` 只用于 `List`/`ListBox`，可选项的 `selected` 在未选中时也写 `Some(false)` 以生成 SelectionItem 模式。

`Relation` 有 `Label`、`Description`、`Error`、`Controls` 四类，对应 `labelled_by`、`described_by`、`error_message`、`controls`；关系目标存在于树内且不指向自身，声明 `error_message` 的节点同时处于 `invalid`。`Collection` 用 `container(total)` 表示容器总数、`item(total, index)` 表示项的位置，`index` 从 0 起且小于 `total`，平台桥转成 UIA 时由 `accesskit_windows` 加一。`RangeValue` 要求有限、`min ≤ max`、`value ∈ [min, max]`、`step > 0`，`value=None` 是不确定态。`PixelBounds` 以物理像素表示窗口客户区坐标（y 向下），`PixelBounds::from_dp` 对 x、y、右、下分别 `round(dp × scale)` 后求宽高，与绘制同一取整口径。`level` 只用于 `Heading`，取值 1–6，桥接时映射到 AccessKit 的 0 起级别。

`TreeBuilder::build` 的校验顺序固定：节点 id 非空且唯一；父节点存在且父链无环；空树或恰好一个根；关系目标存在且不自指；逐节点检查手写 `focused`、`modal` 只用于 `Dialog`、状态与角色兼容、动作与角色兼容、名称要求、标题级别、bounds、集合、数值范围，以及错误关联与 `invalid` 同时成立；`inert` 目标存在；计算活动模态与可访问范围并校验焦点目标存在、未禁用、声明 `Focus` 动作且可达；最后生成快照。`SemanticErrorKind` 覆盖这些情况（`EmptyId`、`DuplicateId`、`DanglingParent`、`ParentCycle`、`MultipleRoots`、`MissingName`、`FocusInInput`、`InvalidModal`、`UnsupportedState`、`UnsupportedAction`、`InvalidLevel`、`InvalidBounds`、`InvalidCollection`、`InvalidRange`、`DanglingRelation`、`SelfRelation`、`ErrorWithoutInvalid`、`InertTargetNotFound`、`FocusTargetNotFound`、`FocusTargetDisabled`、`FocusTargetNotFocusable`、`FocusTargetInaccessible`、`ActionTargetNotFound`、`ActionTargetInaccessible`、`ActionTargetDisabled`、`ActionNotDeclared`、`ActionTargetReadOnly`、`InvalidActionValue`、`UnexpectedActionValue`），`SemanticError::kind()` 给出结构化类别，`Display` 与 `message()` 给出带 id、角色、关系与目标的中文可读消息。

可访问范围由活动模态与显式 inert 决定：前序遍历里最后一个 `modal` 节点是活动模态，可访问范围是它的子树加上祖先链（祖先链保持可访问，便于平台桥把模态挂到窗口根下），其余节点 `accessible=false`；`TreeBuilder::inert` 把目标子树标为不可达。`Snapshot` 保留全部结构节点并带 `accessible` 标记，`accessible_nodes()` 只返回可达节点；桥接层只输出可达节点，并按可达集合过滤 `children` 与关系目标。`SNAPSHOT_SCHEMA` 为 `gelv-ui.semantics.v1`；快照顶层字段固定为 `schema`、`root`、`focus`、`modal`、`nodes`，节点有 19 个固定字段（`id`、`role`、`parent`、`name`、`description`、`help`、`value`、`states`、`actions`、`bounds`、`collection`、`range`、`level`、`labelled_by`、`described_by`、`error_message`、`controls`、`children`、`accessible`），`states` 的 13 个键总是出现；`to_json_string()` 用固定字段顺序输出逐字节稳定的文本，`to_json_value()` 给出等值的 serde JSON。

`SemanticTree::dispatch` 先校验目标存在、可达、未禁用、已声明该动作、只读节点拒绝 `SetValue`、`SetValue` 的值类型（文本角色接受 `ActionValue::Text`，滑块接受有限的 `ActionValue::Number`，其他动作不接受附加值），全部通过后才调用 `ActionHandler::perform` 并返回 `ActionOutcome::{Handled, Rejected}`；校验失败时处理器不被调用。

**运行时语义构建。** 平台无关运行时构建在 `semantics_runtime`，运行时帧输入在 `runtime_semantics`。语义树的根是合成的 `Role::Window` 节点，id 固定为 `window`，默认可访问名称是「格律应用」；顶层语义作用域前缀也是 `window`，显式 `semantic_id("save")` 的全局 id 是 `window/save`，带 `semantic_scope()` 的节点成为作用域根，其后代的相对 id 以它的全局 id 为前缀。没有显式 id 的节点按角色自动生成 `{role-kebab}-{n}`（同一作用域内该角色出现序号，1 起，跳过已占用 id）；同一作用域内显式 id 重复是挂载期诊断「语义节点 id 重复：…」。关系目标只在声明节点的最近作用域内解析，不跨作用域；目标不存在、自指、类型不符（`labelled_by`、`described_by`、`error_message` 指向 `Text`/`Heading`，`controls` 指向非静态文本）与 `error_message` 缺少 `invalid` 都产生可读中文 `UiError`。

节点来源按元素类别区分：带角色的 `Pressable` 按 `InteractiveSemantics` 建原子节点（角色、名称、描述、值、状态、动作），内容子树不再产生子语义节点；无角色 `Pressable` 透传内容（带语义标记时合成 `Group`）。带角色的 `FocusScope` 建组节点并遍历内容，`trap(true)` 只允许 `Dialog`；无角色作用域透传。`Text` 按 `TextRole::Heading` 成为 `Heading`、其余成为 `Text`，名称是文本内容，空或仅空白不建节点。其余容器自身不建节点，带任何语义标记（id、作用域、关系、live）时合成 `Role::Group` 承载这些属性。`TextInput` 按单行/多行成为 `TextInput` 或 `MultilineTextInput`，状态含只读、禁用、无效、必填，动作是 `SetValue` 与 `Focus`，名称取显式名称或 `labelled_by` 指向的标签文本，值由运行时经 `SemanticNodeExtras::value` 提供（已提交文本，不含组字 preedit）。

`SplitPane` 按逻辑顺序遍历两个窗格，并在两者之间产生 `Role::Separator` 节点（名称取分隔条的可访问名称，没有动作，身份段为 `#divider`）。`ScrollArea` 产生 `Role::ScrollView` 节点（默认名称「滚动区域」，可被外层语义附着覆盖，动作 `Focus`，内容作为子节点）；`VirtualList` 在其列表项之上产生同类 `ScrollView` 节点，已实现项作为子节点，未实现项不建节点。逻辑列表容器（默认自动作用域的 `VirtualList` 的 `Role::List`，或 `Select` 的 `Role::ListBox`）带 `Collection::container(total)`，每个实现项带 `Collection::item(total, index)`，总数是逻辑项数。滚动区域的竖直滚动范围与偏移由运行时写入 `range`（`value` 为滚动偏移、`min` 为 0、`max` 为最大偏移），水平滚动偏移不在模型内建模。

信息性 `IconGlyph` 与 `Image` 产生 `Role::Image` 节点，名称分别取显式可访问名称或替代文本；装饰性图标与图像不建节点；图像加载失败时节点的描述为「无法加载图片」，名称仍保留替代文本。`Popup` 的触发者子树中首个支持展开语义的节点（`Button`、`ComboBox`、`Menu` 或 `ListBox`）按浮层是否打开且内容可见写入 `expanded`，内容可见时触发者的 `controls` 指向内容子树中首个非静态文本节点；纯文本内容只报告展开。`Popover` 的内容根包一层 `Role::Pane` 的 `FocusScope` 作为稳定的可控制目标。`Modal` 产生 `Role::Dialog` 节点，名称取标题、描述取可选 description、`states.modal=true`，动作是 `Dismiss`，内容在 Dialog 作用域下遍历；不可见或已关闭的浮层内容由 `hidden_origins` 从语义树隐藏（`Modal` 隐藏整个声明节点，`Popup` 只隐藏内容子树）。`Tooltip` 不产生独立节点，提示文本并入触发者子树首个语义节点的 `description`（已有描述以 `；` 合并）。`Toast` 公告进入 live 节点，可见且可交互的 Toast 动作按钮与关闭按钮产生 `Role::Button` 节点（名称取动作标签或「关闭通知」，动作 `Invoke`/`Focus`），稳定 id 为 `window/toast-action-{id}` 与 `window/toast-close-{id}`，按钮默认启用且不暴露禁用或加载状态。

焦点、模态与 inert 由 `FocusSnapshot` 经 `resolve_focus_state` 映射成 `SemanticFocusState`：运行时把 `FocusId` 与 `ScopeId` 映射为语义 `NodeId`（只映射带语义节点的 `Pressable`、文本输入、滚动区域与 `Dialog` 作用域；分隔条不映射）。聚焦节点存在于树内、处于启用状态、声明 `Focus` 动作且可达，模态映射指向 `Dialog`，inert 目标存在于树内，否则语义构建失败为可读 `UiError`。`hidden`、`hidden_origins` 与 `Adaptive` 未选方案（按元素身份子路径隐藏整棵子树）不进入语义树；根被隐藏时产生合法的空树。

bounds 由运行时按最终布局填写为物理像素：`Pressable` 取 lowered 内容根 border box，`FocusScope` 与带语义标记的容器取最终布局节点 border box，`Text` 取 content box，分隔条取已按祖先裁剪的分隔条命中矩形，根 Window 取视口，`Dialog` 取宿主表面矩形，Toast 按钮取 Toast 条目内命中矩形并裁剪到视口；所有矩形先按节点有效裁剪再按视口裁剪，空或非正面积的节点不写 bounds 但仍留在语义树里。`SemanticNodeExtras` 可补充 `value`、`description`、`help`、`collection`、`range` 与 `level`，组件也可以在 `Pressable`/`FocusScope` 上声明 `collection` 与 `range`，运行时 extras 覆盖同一字段。

**动作桥。** 语义动作由 `SemanticDispatcher` 校验后经 `SemanticCommandSink` 派发到与指针、键盘相同的挂载路径，运行时实现是 `RuntimeCommandSink`。`Invoke`、`Toggle`、`Select`、`Expand`、`Collapse` 统一映射为激活对应挂载目标（`Pressable::activate`，禁用或加载时拒绝，消息入队）；Toast 合成按钮走 Toast 模型的激活与关闭入口；`Focus` 以 `FocusCause::AssistiveTech` 调用 `FocusModel::focus` 并同步状态层与文本输入焦点事件；`Dismiss` 沿语义节点的元素身份路径向上匹配浮层声明键，经 `OverlayWiring::dismiss_scope(scope, DismissReason::Escape, …)` 走与键盘 Esc 相同的路径，独立 `FocusScope` 陷阱或不经浮层宿主时返回 `Rejected` 且无副作用；`SetValue` 文本经 `set_text_input_value` 走 `apply_set_value`（只读或禁用拒绝，值确实变化才发一次 `on_change`）；`SetValueNumber`、`Increment` 与 `Decrement` 面向滑块，内核组件清单没有滑块组件，运行时 sink 对这些命令一律返回 `Rejected`。浮层内容目标的激活与聚焦还要通过 `overlay_can_receive` 的资格判断。校验失败或 sink 拒绝时返回 `Rejected`，不产生消息、焦点或状态变化。

**AccessKit 与 Windows UI Automation 桥。** 平台桥在适配层的 `adapter/a11y.rs`，GPUI 类型只出现在适配层。桥直接构造完整的 AccessKit 节点，经 `A11ySubtreeBuilder::push_child` 作为合成节点挂到 GPUI 树的根 div 下；根 div 自身承担 `Role::Window` 语义，写入根名称，并通过 `a11y_synthetic_children` 把语义树根的可达子节点设为它的 children，`push_synthetic_children` 不重复推送根节点。AccessKit 节点 id 是 `0x8000_0000_0000_0000` 域标记加语义 `NodeId` 的 FNV-1a 64 位哈希，跨运行确定且避开 GPUI 自身的哈希 id 域。桥只输出 `accessible=true` 的节点，`children` 与关系目标都过滤到可达集合。

角色映射中 `Text` 变为 AccessKit `Label`（`accesskit_windows` 从 `value` 读取可访问名，因此同时写 label 与 value），`Heading` 保持 `Heading`，`Progress` 变为 `ProgressIndicator`，`Separator` 变为 `Splitter`，`ScrollView` 保持 `ScrollView`，其余角色同名。状态映射为 disabled、selected、checked 或 pressed 到 toggled、expanded、required、invalid、modal、read_only、busy、multiselectable 与 live；`focused` 由 `TreeUpdate.focus` 表达。bounds 映射为 AccessKit 矩形；集合总数与 0 起索引映射为 `size_of_set` 与 `position_in_set`；范围映射为数值、最小、最大与步长，`ScrollView` 另写竖直的 `scroll_y`、`scroll_y_min`、`scroll_y_max` 与零的水平滚动范围；标题 `level` 直接写入；`help` 在缺少 description 时回退为 description。关系的 AccessKit 属性直接写入并过滤到可达目标。动作映射为 Invoke/Toggle/Select → `Click`、Expand/Collapse、SetValue、Increment/Decrement、Focus，`Dismiss` 没有对应 AccessKit 动作；收到 `Click` 时按节点已声明动作与角色还原语义动作，顺序是 Invoke、Toggle、Select，最后按展开状态在 Collapse 与 Expand 中选择：展开状态为真时优先 Collapse，否则优先 Expand。独立的 `accesskit_tree_update` 以语义根为树根、以快照焦点为 `TreeUpdate.focus`（不可达或缺失时退回根）。每帧渲染时，只有 `window.is_a11y_active()` 为真才注册动作监听器，监听回调把还原后的 `ActionRequest` 交给运行时派发并在接受时请求下一帧；GPUI 在每帧开始清空动作监听表，未激活时不清理，因此注册与渲染同帧进行以避免重复累积。

GPUI 0.3.0 的平台限制构成桥的边界：AccessKit/UIA 树只在 `window.is_a11y_active()`（有 UIA 客户端或读屏连接）时构建并发送，没有强制激活或注入自持 `TreeUpdate` 的公开接口，所以没有客户端的测试无法读回真实平台树；`TreeUpdate.focus` 只跟随 GPUI 根节点，经合成子节点挂入的语义节点不能成为 GPUI 的 `FocusedElement`，UIA `SetFocus` 会回调格律焦点监听并更新 `FocusModel` 与快照，但 UIA 读回的 `HasKeyboardFocus` 不保证指向合成按钮；UIA 侧没有独立的 `Dismiss`、`Increment`、`Decrement` 模式动作；`Dialog` 经 `accesskit_windows` 映射后在 UIA 中表现为顶层 Window。

**语义刷新与读回。** 运行时的语义树按需重建：布局帧、视图重建、键盘或指针输入、焦点与失焦变化、浮层可见性变化与图像失败集合变化都把语义缓存标记为 dirty，`refresh_semantics` 在 dirty 或尚无缓存时重建，一帧至多一次；无变化帧不重复构建。语义构建失败在渲染路径作为 `UiError` 结束宿主并返回。`ViewCapture.semantics` 从运行时语义快照读回，`ViewSession::dispatch_action` 与真实窗口的 AccessKit 动作走同一个 `dispatch_semantic_action` 入口，`ViewSession::capture()` 因此能断言与真实窗口相同的语义树；快照由格律自己的语义构造层导出，不依赖 GPUI 测试平台。

## 9. 不变量

每个交互控件有角色、名称、当前状态与可执行动作，不可交互的装饰不污染语义树。语义树的可访问范围跟随模态与浮层状态，不把后台暴露给辅助技术。所有键盘可达的可操作内容都可由语义动作完成，反之亦然。视觉状态、真实行为和语义状态三者一致。对比度、高对比、缩放与减少动态效果是基座验收的一部分，不被美观覆盖。

## 10. 检查与人工边界

语义模型由纯 CPU 测试覆盖：`gelv/ui/tests/semantics.rs` 检查空树、前序与重排稳定 id、重复与空 id、悬空父与环、多根、关系与类型规则、名称要求、状态与动作兼容、bounds/集合/范围/级别、模态与 inert、嵌套与同级模态、焦点错误、动作分发（值、只读、禁用、不可达、未声明、拒绝）以及重建树后的分发与快照变化；`semantics_snapshot.rs` 冻结角色、动作与状态字符串、固定字段顺序的 JSON 文本、虚拟列表 10,000 项只实现少量行时的总数与索引，以及模态、inert 与关闭转换的确定性。运行时构建与派发由 `semantics_runtime`、`runtime_semantics` 的单元测试和 `runtime::tests` 的语义用例覆盖；适配层的映射、动作还原、节点 id 与 `TreeUpdate` 结构由 `adapter/a11y.rs` 的单元测试覆盖；交互语义附着由 `gelv/ui/tests/interaction.rs` 覆盖。

真实窗口的语义快照由 `uia_runtime`（静态文本与标题、按钮与复选框、`TextInput`、分隔条、模态与 inert、`Invoke`/`Focus`/`Toggle` 回写、禁用与不可达拒绝、最小根树）与 `uia_overlay`（`Popup` 内容与 bounds、`Modal` 与背景隐藏、`Tooltip` 描述、Toast 公告与按钮、`Dismiss` 经浮层宿主关闭）断言；内核组件的语义快照由 `gelv/components/tests/component_semantics.rs` 覆盖 26 个内核组件的正常与关键状态、名称、值、状态、动作、关系、集合、范围与 bounds，展开态的 Select 语义由 `component_behavior_select.rs` 覆盖。`scripts/dev/check-docs.ps1` 核对设计文档中的必需 token key、根导出名、内核组件标题，以及设计文档、入口、教程与过程记录中的本地链接、三个索引的覆盖和入口链接，`gelv/ui/tests/api_surface.rs` 与组件侧的 `api_surface`、编译失败样例守卫公开面不泄漏 GPUI 类型与裸样式。

真实 UIA 树与 Narrator 的核对、中文输入法的组字、候选、提交与取消属于人工门禁范围，自动化快照与映射单测不替代它们。`scripts/uia/uia_readback.ps1` 按进程 id 读取 UIA 树并支持按名称执行 Focus、Invoke、Toggle 与 SetValue，输出 JSON 报告；`gelv/ui/tests/uia_gate.rs` 是带 `#[ignore]` 的真实窗口冒烟，在桌面 Windows 上驱动该脚本并断言节点、状态与动作结果。Narrator 与中文输入法的人工清单和记录模板保存在 `docs/notes/2026-12-27/2026-12-27-a11y-gate.md`；平台焦点限制与 UIA 读回的预期差异记录在 `docs/notes/2026-12-27/2026-12-27-uia-overlay.md` 与 `docs/notes/2026-12-27/2026-12-27-runtime-uia.md`。

以下边界是设计的组成部分：滑块只存在于语义模型，内核组件清单没有滑块组件，运行时的数值设置与步进命令一律拒绝；文本输入语义没有选区字段，值只包含已提交文本；`Heading` 的级别在模型中可写，运行时不为标题写入级别；`SplitPane` 分隔条是 `Separator`，没有 `Focus` 动作，焦点在分隔条上时语义快照的 `focus` 为 `None`；`Toast` 按钮只有默认启用状态与焦点状态，不暴露禁用或加载；`ScrollView` 只建模竖直滚动范围与偏移；焦点可见性不进入语义状态，语义模型也没有活动后代关系，roving 焦点通过把焦点放在活动成员上表达；`Popup` 触发者的 `expanded` 与 `controls` 由运行时按可见性注入，关闭或内容隐藏时不产生悬空关系；静态 `ListRow` 不建 `ListItem` 节点，其文本仍进入语义树；`Tooltip` 没有独立节点。
