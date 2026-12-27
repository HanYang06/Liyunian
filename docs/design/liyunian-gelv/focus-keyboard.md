# 焦点、键盘与交互

相关文档：[accessibility.md](accessibility.md) · [component-api.md](component-api.md) · [overlays.md](overlays.md) · [text-input.md](text-input.md)

## 1. 它是什么

焦点、键盘与交互是格律里“用户操作如何落到控件上”的基础规则。它属于原语层和运行契约，被所有交互组件复用。

这组规则描述谁可以获得焦点，焦点如何移动、保存、归还和限制在模态作用域内；键盘如何激活按钮、切换选项、操作列表与菜单；指针按下、释放、拖拽与捕获的公共语义；快捷键如何按上下文分发，以及输入法组字和文本编辑在分发顺序中的位置；焦点可见性的绘制要求与无障碍映射入口。

具体业务命令（例如“发送邮件”是什么）不属于这一层，各控件的完整外观也不在这里。组件级键盘行为在 [kernel-components.md](kernel-components.md) 中列明。

## 2. 焦点模型

### 2.1 基本对象

焦点是窗口级状态。每个窗口同一时刻至多有一个当前焦点控件，状态由窗口持有的 `FocusModel` 保存，不放进某个组件的私有全局。`FocusModel` 是纯值对象，由调用方显式持有并以 `&mut self` 修改；修改方法返回可能发生的 `FocusChange`，不改业务状态，也不调用回调。焦点身份是稳定 key `FocusId`，不是坐标、数组下标或语义节点 id；作用域身份是 `ScopeId`。

一个目标由 `FocusTarget` 描述：角色 `FocusRole`、可见标签、父子关系（`parent` 是最近的可聚焦祖先目标，用于焦点回退；它不是几何父容器）、所属作用域 `scope`、`tab_stop`、`enabled`、`focusable`、父层受控的 `selected` 与 `scrollable`。`FocusTarget::new` 的默认值是启用、可聚焦、参与 Tab 顺序、未选中、没有滚动上下文，角色为 `FocusRole::Other`。只有启用且可聚焦的目标能接收焦点；禁用目标不参与 Tab 与 roving，也不接收指针。只读文本输入仍是 `FocusRole::TextInput`，保持可聚焦。

`FocusRole` 是决定 Enter/Space 通用激活规则与文本输入语义的闭集：`Button`、`Link`、`CheckBox`、`Switch`、`RadioButton`、`Tab`、`ListItem`、`MenuItem`、`ComboBox`、`Option`、`TextInput`、`Other`。`enter_activates()` 对 `Button`、`Link`、`ListItem`、`MenuItem`、`Option`、`ComboBox` 为真；`space_activates()` 另外包含 `CheckBox`、`Switch` 与 `RadioButton`；`is_text_input()` 只对 `TextInput` 为真。组件的语义角色经运行时映射到焦点角色：`Button` 与 `ComboBox` 分别使用 `FocusRole::Button` 与 `FocusRole::ComboBox`，`CheckBox`、`Switch`、`RadioButton`、`Tab`、`ListItem`、`MenuItem` 使用同名角色，`ListBoxOption` 使用 `Option`；其余角色与未设角色的 `Pressable` 使用 `Other`，不绑定激活键。

焦点变化的来源是 `FocusCause`：`Pointer`、`Keyboard`、`AssistiveTech`、`Programmatic`。只有指针来源的 `shows_focus_ring()` 为假，其余来源都要求完整焦点环。显式聚焦 `FocusModel::focus(id, cause)` 对未注册目标返回 `FocusError::UnknownTarget`，对禁用、不可聚焦或 inert 目标返回 `FocusError::Unavailable`；两种错误的中文消息分别是「焦点目标 `{id}` 未注册」和「焦点目标 `{id}` 当前不可聚焦（禁用/不可聚焦/inert）」。同一目标以同一来源重复聚焦不产生变化；同一目标换来源只更新 focus-visible，并返回一次来源变化。

运行时按挂载树同步目标：`Pressable` 注册为角色对应的目标，标签取可访问名称，`enabled` 取父层未禁用，`focusable` 与 `tab_stop` 取原语的 `focusable` 声明，`selected` 取父层受控选中（虚拟列表活动行或选中行的行根也标为选中）；`TextInput` 注册为 `FocusRole::TextInput`，禁用时不可聚焦也不进 Tab 顺序；`SplitPane` 的可用分隔条注册为 `FocusRole::Other` 的可聚焦停靠点，名称取分隔条的可访问名称；滚动区域注册为标签「滚动区域」、`scrollable(true)` 的停靠点。`FocusScope` 本身不是焦点目标，它提供 roving、浮层或模态作用域。每帧按 lowering 得到的逻辑顺序，运行时用 `FocusModel::reorder_targets` 重排已注册目标，使目标卸载再挂载（虚拟列表回收或条件分支）后仍回到逻辑位置。

### 2.2 焦点顺序

Tab 与 Shift+Tab 按逻辑阅读顺序在停靠点之间移动，默认与视觉阅读顺序一致，不按绝对 z 坐标或屏幕坐标排序。顺序由目标的注册顺序决定，可查 `FocusModel::targets` 与 `FocusModel::tab_stops`：没有焦点时 Tab 到首个停靠点、Shift+Tab 到最后一个停靠点；当前焦点不在停靠点上时，从它逻辑位置之后或之前的第一个停靠点继续。非模态到边界不移动，焦点保持；只有存在顶层 `trap` 作用域时，首尾才环绕。

运行时的目标顺序由分段注册与逐帧重排构成：`Pressable` 目标按其 lowering 顺序在前，文本输入目标随后，滚动区域目标再后（外层在前、内层在后），可见 Toast 的动作与关闭按钮追加在窗口焦点顺序末尾；未选中的 `Adaptive` 方案与不存在的分支不注册目标。虚拟列表的每个已实现行根、`TextInput`、滚动区域与分隔条都使用与元素身份路径同一编码的稳定 key，因此目标回收再出现时身份不变。非模态浮层内的目标不进入窗口 Tab 序列，Tab 由分发器先关闭浮层再从打开者继续。

复合控件是一个焦点作用域。`FocusScope` 通过 `RovingFocus::new(axis, activation)` 声明 roving 配置，`RovingAxis` 取 `Vertical`、`Horizontal` 或 `Both`（`Both` 按线性顺序处理：Up/Left 上一个，Down/Right 下一个，不做二维网格），`RovingActivation` 取 `FollowFocus` 或 `OnConfirm`。配置默认环绕（`wrap` 为真）、绑定 Home/End（`home_end` 为真）、不启用 typeahead（`typeahead` 为假）；`RadioGroup` 使用 `Both`、`FollowFocus` 并把 `home_end` 设为假，`Tabs` 使用 `Horizontal`、`FollowFocus` 并绑定 Home/End，`Menu` 与 `Select` 的 Listbox 使用 `Vertical`、`OnConfirm`、环绕、Home/End 与 typeahead，`VirtualList` 使用 `Vertical`、`OnConfirm`、不环绕且不绑定 Home/End。

roving 组只贡献一个 Tab 停靠点：焦点在组内且合法时用当前项；否则用“选中且启用”的项，再否则用首个启用可聚焦项；组内没有启用项时整组没有停靠点。实际焦点停在组内的活动成员目标上，模型没有活动后代（active descendant）关系；组的语义容器是另一个独立概念，列表的 `Role::List`/`ListBox` 节点由 `FocusScope` 产生。`FollowFocus` 组（RadioGroup、Tabs）在方向键或 Home/End 移动焦点时产生 `KeyCommand::RovingSelect { scope, target }`，Space 选中当前项；`OnConfirm` 组（Menu、Listbox）的方向键、Home/End 与 typeahead 只移动活动项，不产生命令，Enter 按下或 Space 释放产生 `KeyCommand::RovingConfirm { scope, target }`。`FollowFocus` 组的 Enter 不绑定，继续参与祖先作用域或全局快捷键分发。组的选中状态由父层受控，`FocusModel` 不修改 `selected`。

typeahead 按可见 `label` 做忽略大小写的前缀匹配：跳过开头空白，使用 `to_lowercase` 做 Unicode 大小写映射，不做完整 case folding、拼音、子串或模糊匹配；当前项仍以完整缓冲为前缀时保持不动，否则从当前项之后环绕寻找首个匹配，完整缓冲无匹配时退回最后输入的单字符继续循环，仍无匹配则不动。缓冲在 `TYPEAHEAD_WINDOW`（1 秒）没有字符输入后按注入时钟清空；任何非字符键、指针按下、浮层打开或关闭，以及键盘分发中的 Tab 与 roving 移动都会清空缓冲；调用方也可用 `KeyDispatcher::reset_typeahead` 清空。输入法组字期间不进入 typeahead，组字未消费的键才进入分发。typeahead 只移动活动项，从不提交。

`FocusModel::move_roving` 与 `FocusModel::move_roving_to` 实现组内移动；成员被禁用或移除时，焦点回退到选中且启用的成员，再否则首个启用成员，整组禁用后不再有停靠点。`FocusScope::focus_ring` 把焦点环画在容器边缘，此时域内组成员的自身焦点环不重复绘制。`Pressable::focus_next` 用于字段标签一类只移交焦点的可点区域：激活后把焦点移到同一容器内之后的下一个启用、非加载、可聚焦的 `Pressable` 目标；`Pressable::focus_text_input` 把焦点交给绑定的 `TextInputState`；两种移交都不产生消息、不改业务值，焦点来源记为 `Pointer`。

浮层与模态作用域由 `FocusScope` 声明：`trap(true)` 表示模态焦点陷阱，`opener` 是打开者，`parent` 是外层作用域，`initial` 是声明的初始焦点，`dismiss_on_escape` 默认允许 Esc 关闭。`register_scope` 只更新拓扑；`open_scope` 打开作用域并把焦点移入，顺序是声明的 `initial`（须是启用、可聚焦、可访问且位于本作用域或其后代非模态作用域内的成员）、roving 入口、首个合法成员；只有 `trap` 作用域在没有成员时才取首个可达停靠点，非模态浮层没有合法成员时保持当前焦点不动。`open_scope` 产生的焦点变化来源为 `Keyboard`。`FocusModel` 以最后声明或打开的 `trap` 作用域为顶层模态：只有它的作用域链（含 `parent` 祖先）可达，后台与更外层模态的目标在 `is_inert`、`inert_targets` 与 `FocusSnapshot.inert` 中为 inert，Tab 停靠点只取可达集合。嵌套模态关闭后外层模态自动成为顶层。

`close_scope` 同时关闭该作用域及全部后代作用域。焦点在被关闭作用域内时，先归还 `opener`（合法时），否则沿 `opener.parent` 找最近合法祖先，再回退到窗口默认焦点位置（`window_default` 合法时），最后回退到首个停靠点；关闭时焦点不在被关闭作用域内则不改焦点。焦点不回到已关闭浮层里的旧项，`restore_target` 只使用旧焦点的祖先前缀。目标被禁用或移除时的回退顺序由 `fallback_after_loss` 固定为：所在 roving 组的入口、最近合法祖先、所在作用域链上浮层的打开者及其祖先前缀、顶层模态内的首个合法停靠点、窗口默认焦点位置、窗口首个停靠点；都没有时清空焦点，不会留下指向失效目标的焦点。`set_window_default` 声明窗口默认焦点位置，运行时没有配置默认目标时回退从模态首项或首个停靠点继续。模态打开期间 `clear_focus` 返回 `None`，避免指针点击空白处误清模态内必要的焦点。

### 2.3 焦点可见性

focus-visible 表示键盘或辅助技术用户现在需要看到焦点在哪。指针点击普通按钮可以聚焦但不显示焦点环；键盘移动到按钮上时显示。文本输入的可见焦点是光标或焦点表达：`FocusModel::caret_visible()` 在焦点目标是启用的 `FocusRole::TextInput` 时恒为真，因此指针聚焦不显示环时仍保留明显的光标；键盘进入显示完整焦点环、指针进入至少保持光标明显。聚焦控件收到键盘输入（非输入法消费）时，`note_key_input()` 把 focus-visible 提升为真。`FocusSnapshot` 同时带 `focused`、`focus_visible`、`caret_visible`、`modal` 与 `inert`。

焦点环使用 `color.focus.ring` 与 `color.focus.ringoffset`，与周围区域至少保持 3:1 对比度；描边宽度取 `border.2`，与控件之间的间隔取 `space.1`，间隔用 `color.focus.ringoffset` 填充，使环在相邻表面上仍清晰分离。环的形状跟随控件圆角：`Pressable::focus_radius` 声明控件圆角 token，未设时跟随内容盒圆角；分隔条的环为直角，画在分隔条命中区外沿；容器焦点环由 `FocusScope::focus_ring` 指定圆角。焦点环画在控件边界之外，外扩宽度为环宽加间隔，不改变布局尺寸，也不参与命中测试。

运行时在窗口级焦点层绘制焦点环：基础树的焦点环在基础场景与文本之后、所有裁剪之外绘制；浮层内容目标的焦点环由内容局部坐标平移到窗口坐标后在窗口级叠加；Toast 动作与关闭按钮的环同样在窗口级绘制。因此滚动容器、圆角裁剪与相邻表面不会吞掉环。当焦点在配置了 `focus_ring` 的作用域链内且焦点可见时，环画在该作用域的边界盒上，聚焦成员自身不重复绘制。环即时呈现，不做跨控件滑动，也不依赖状态层过渡；焦点环不是 hover 状态，框内文字的蓝色或仅有 hover 变化都不能代替它。不能只靠颜色辨识焦点：轮廓与粗细变化同时提供线索，高对比主题下环与间隔的对比更强。

`Role::ListBox` 作用域内的活动项由指针聚焦时，运行时的 `pointer_focus_cause` 把来源记为 `Keyboard`，使指针悬停与按下不吞掉列表的焦点可见与容器焦点环；其余指针聚焦使用 `Pointer`。

### 2.4 焦点与无障碍

焦点与无障碍树的 focused 状态、键盘操作保持一致。每个可聚焦节点有语义角色、名称与可执行动作，详见 [accessibility.md](accessibility.md)。语义树通过 `TreeBuilder::focus` 接收唯一焦点，运行时的 `resolve_focus_state` 把 `FocusSnapshot` 的 `FocusId` 与 `ScopeId` 映射为语义 `NodeId`，`focused` 节点的 `states.focused` 由树级焦点派生。`Role::Separator` 在闭集动作表里没有 `Focus` 动作，焦点在分隔条上时语义快照的 `focus` 为 `None`，平台桥也不把焦点报告在分隔条上。语义状态只暴露 `focused`，focus-visible 的区分保留在焦点层、状态层与焦点环绘制中；辅助技术驱动的 `Action::Focus` 以 `FocusCause::AssistiveTech` 进入同一 `FocusModel`。

## 3. 键盘激活与导航

可执行的控件可经键盘到达与操作。Enter 或 Space 是标准激活键，具体由焦点角色决定：`Button` 与 `Link` 在 Enter 按下时立即激活，Space 按下挂起、释放且焦点仍在同一启用目标时激活；`CheckBox`、`Switch`、`RadioButton` 由 Space 按下挂起、释放激活，Enter 不绑定；`ListItem`、`MenuItem`、`Option` 在 Enter 按下立即激活、Space 释放激活；`ComboBox` 的 Enter 与 Space 都产生打开请求；`Tab` 没有自身激活键。按住重复的 Enter 或 Space 不重复激活，挂起的 Space 在焦点变化、目标禁用或移除后清除，旧目标的释放不会激活新目标。

组件层的键位与上述角色规则一致。复选框与开关用 Space 切换；单选组用方向键移动并选中，Space 也可选中当前项；Tabs 用左右方向键在标签间移动并自动激活，Home/End 到首尾，Tab 移入或移出整组；Menu 用上下方向键移动，Enter/Space 确认，Esc 关闭并把焦点归还触发者，首字符 typeahead 按标签前缀移动并跳过禁用项。Select 的触发控件使用 `Role::ComboBox`：关闭态 Enter、Space 或指针激活产生打开请求并聚焦选项（`focus_content(true)`），方向键 Up/Down 经 `FocusRole::ComboBox` 产生 `KeyCommand::Expand`，打开后从初始活动项前进一步或后退一步；打开态方向键、Home/End 与 typeahead 移动活动项但不提交，Enter、Space 或点击启用项提交并关闭，Esc 取消，Tab 或 Shift+Tab 关闭浮层并继续到窗口的下一个或上一个停靠点；提交、取消与外部关闭的焦点归还规则见 [overlays.md](overlays.md) 与 [listbox.md](listbox.md)。

列表与虚拟列表在一个焦点作用域内用方向键、Home/End 与 PageUp/PageDown 移动活动项，活动项按稳定 key 保存在 `VirtualListState`；Select 的 Listbox 不把 PageUp/PageDown 绑定为活动项移动键。运行时在焦点模型分派之前拦截虚拟列表的移动键：活动项在逻辑项之间移动，可跨越只实现的窗口，遇到只实现窗口内的禁用行或带标签来源中的无标签项时跳过，不环绕、不发送消息，并做最小滚入；下一帧把焦点落到新活动行的行根 `Pressable`，Enter 与 Space 则仍由 `RovingConfirm` 调用该行自己的 `on_press`。普通列表的 roving 组以 `RovingFocus` 的 `FollowFocus` 或 `OnConfirm` 规则工作。

`SplitPane` 的可拖拽分隔条是焦点目标，焦点在其上时，无主修饰与 Alt 的左右方向键（横向分隔）或上下方向键（纵向分隔）按方向调整比例，Home/End 到最小或最大，实际变化发一次 `on_resize`；指针双击分隔条在 500 毫秒、4dp 的判定窗内复位并发送 `on_reset`。TextInput 的字符、编辑与导航键按 [text-input.md](text-input.md) 的编辑命令处理；单行 Enter 提交、多行 Enter 换行的差异由组件决定，多行输入的主修饰键加 Enter 显式提交。Tooltip 不可聚焦、不可交互，只由悬停或焦点触发展示描述，提示文本并入触发者的语义描述。

键盘行为的通用限制是设计性质：界面不设键盘陷阱，唯一例外是模态浮层内部的焦点循环，且 Esc 产生关闭请求（除非退出动作被明确禁用并有无障碍替代）；被禁用的 Esc 仍由模态消费，不落到后台。任何快捷键都在输入法组字期间退让，输入法未消费的键才进入编辑命令或快捷键分发。方向键、Home/End、PageUp/PageDown 在有可滚动父子上下文时由当前焦点控件优先消费，滚动链只让第一个能改变偏移的容器消费，页面不会同时滚到两处。按住方向键可重复移动或滚动；破坏性命令不因按键重复多次执行，重复的 Enter/Space 激活与快捷键动作在消费后不产生命令。适配层同时分发按下与释放事件；释放事件里只有 Space 参与激活，其余释放不消费。

## 4. 快捷键分发

快捷键由应用注册为“上下文 + 键组合 + 动作”。格律提供分发、冲突检测与焦点上下文，不内置业务快捷键。组合键以平台无关的主修饰符表达（Windows/Linux 为 Ctrl，macOS 为 Cmd），事件进入格律前由适配层归一化到 `Modifiers::PRIMARY`；匹配是逻辑键与修饰键的精确相等，例如 Ctrl+S 不匹配 Ctrl+Shift+S 或单独的 S。

分发优先级从高到低是：输入法组字会话消费的键、最顶层模态或浮层的局部键（Esc 关闭与 Tab 离开非模态浮层）、Tab/Shift+Tab 焦点导航、当前焦点控件的编辑与本地键（roving、激活、文本输入、滚动上下文）、最近的作用域上下文快捷键、窗口或应用全局快捷键。已被更高层消费的键立即返回，不再冒泡；模态层打开时，后台的上下文作用域与全局快捷键全部失效，只有顶层模态作用域链内仍有效。默认不占用系统保留键（如 Alt+F4 与 Win 键）：模型不拦截它们，平台适配层也不把它们作为普通按键发送。

`ShortcutRegistry` 以 `(ShortcutScope, KeyChord)` 为键，作用域是 `Global` 或具名 `Scope(ScopeId)`，动作是 `ActionId`。同一动作重复注册是幂等的；同一作用域同一组合注册不同动作时返回 `Err(ShortcutConflict { scope, chord, existing, requested })` 并把冲突追加到 `conflicts()`，该组合保留全部动作。冲突组合在分发时对任何注册顺序都返回 `KeySource::Conflict`、消费该键且不产生命令，不靠注册顺序选边，也不回落成默认动作。不同作用域注册同一组合不冲突，由更内层的上下文先命中。

`KeyDispatcher::dispatch(&mut FocusModel, KeyEvent, &KeyEnvironment)` 是平台无关的分发入口，事件带 `KeyPhase`（Press/Release）与 `repeat` 标记，环境 `KeyEnvironment` 给出 `ImeDisposition` 与注入时钟。`KeyDispatcher::push_context` 与 `pop_context` 维护后进先出的作用域上下文栈，`dispatch` 依次处理：`ImeDisposition::Consumed` 立即返回 `KeySource::Ime`，不移动焦点、不触发快捷键、不提升 focus-visible；`Composing` 表示输入法未消费该键，继续按普通键分发。最顶层浮层或模态的局部键由 `dispatch_overlay_keys` 处理：Esc 对最近可关闭的浮层作用域产生 `KeyCommand::DismissOverlay { scope }`，不允许 Esc 的模态不产生命令但仍消费该键，非模态浮层不消费时继续下落；非模态浮层内的 Tab 直接关闭作用域并产生 `DismissOverlay`，再按窗口顺序移动焦点。随后是 Tab 焦点导航、焦点控件的本地键（roving、激活键、文本输入编辑键、滚动命令）、上下文作用域快捷键与全局快捷键。

分发的产物是闭集 `KeyCommand`：`Activate { target, key }`、`RovingSelect { scope, target }`、`RovingConfirm { scope, target }`、`TextInput(KeyEvent)`、`Scroll(ScrollCommand)`、`Expand { target, step }`、`DismissOverlay { scope }` 与 `Shortcut { scope, action }`；被消费的层记入 `KeyOutcome::source`（`Ime`、`Overlay`、`Focus`、`Control`、`TextInput`、`Scroll`、`Scope`、`Global` 或 `Conflict`）。未被消费的事件 `allows_default()` 为真，可由运行时作为默认动作处理。`KeyDispatcher::register_shortcut` 是模型层的注册入口；运行时把 `KeyCommand::Shortcut` 记入待处理命令表，`ViewHost` 没有公开的应用快捷键注册入口，应用快捷键的注册与动作映射留在模型之外的调用方。

运行时消费这些命令时保持“一次用户动作至多一条命令”：`Activate`、`RovingSelect`、`RovingConfirm` 走与指针相同的挂载目标激活入口；`TextInput` 交给聚焦输入；`Scroll` 交给滚动链接线；`DismissOverlay` 以 `DismissReason::Escape` 或 `Programmatic` 关闭浮层作用域；`Expand` 激活触发控件并在其打开后登记一步前进。虚拟列表的移动键与分隔条的调整键在运行时先于或紧接模型分派处理，保证列表与分隔条获得语义一致的键盘行为。

## 5. 指针与指针捕获

命中测试使用最终布局矩形与有效裁剪结果，与绘制一致：重叠时命中最后绘制的最深子项，根盒空白处命中根盒，盒外无命中；圆角不缩小命中区，margin 不属于命中区域，阴影与抬升不参与命中，焦点环不参与命中。运行时先由 `LaidOutBox::hit_test` 求出命中，再把结果映射为 `PointerHit`。

`PointerHit` 描述目标身份 `PointerTargetId`、`accepts_pointer`、`focusable`、指针样式 `PointerStyle`、`draggable` 与 `activation`；`PointerHit::new` 给出可交互可激活目标的默认值，`PointerHit::disabled` 给出 `accepts_pointer=false`、样式 `Disabled` 的未命中结果。禁用与加载中的 `Pressable` 在运行时映射为未命中；模态宿主使背景 inert 时基础树不产生命中，指针落在可接收输入的浮层内也不穿透到其下的基础目标。

`PointerModel` 由 `PointerEvent::{Move, Down, Up, Leave, WindowBlur, Cancel, CaptureLost}` 驱动，事件带窗口 dp 坐标与命中；输出 `PointerOutcome { events, pointer_style }`，事件闭集包括 `HoverEnter`、`HoverLeave`、`Press`、`Release`、`CancelInteraction`、`Activate`、`FocusRequest`、`CaptureAcquired`、`CaptureReleased`、`DragStart`、`DragMove`、`DragEnd` 与 `StyleChanged`。模型不另算命中盒，也不直接调用消息回调；运行时把输出事件映射到状态层、焦点与消息。

hover 只在指针确实位于有效目标上时存在：无捕获时 `Leave` 只清 hover；窗口失焦、指针离开、控件禁用或卸载清除 hover。pressed 与 hover 独立：`pressed()` 仅在捕获目标仍是当前 hover 时返回它，捕获中指针移到别的目标时 hover 跟随命中而 `pressed()` 为空，捕获仍是原目标。按下有效的可交互目标进入同一交互事务并取得指针捕获，发 `Press`；命中可聚焦目标时发 `FocusRequest`，运行时以 `FocusCause::Pointer` 调 `FocusModel::focus`。已有捕获时的再次按下被忽略，非捕获按键的释放被忽略。

捕获后即使指针离开控件或窗口，move 与 up 仍送给原目标；`Leave` 保留捕获与事务，`WindowBlur`、`Cancel`、`CaptureLost` 或目标失效按取消处理：发 `CancelInteraction`、清 pressed 视觉、不补发 `Activate`，拖拽中则发 `DragEnd { cancelled: true }`，随后 `CaptureReleased`。释放（捕获按键）时发 `Release`；已开始拖拽则发 `DragEnd { cancelled: false }` 且不产生激活；否则释放仍在捕获目标内且命中可激活时发 `Activate`，在控件外释放取消激活；最后释放捕获。捕获中重新进入原捕获目标时补发 `Press` 以恢复 pressed 视觉。

`PointerOptions::drag_threshold` 设置拖拽阈值，默认 `DRAG_THRESHOLD_DEFAULT` 为 4.0 dp，非有限或负值按 0 处理。`draggable` 目标在按下后移动距离达到阈值时发 `DragStart`，之后每次移动发 `DragMove { origin, position, delta }`，离开控件或窗口后继续；非拖拽目标只做按压事务。`SplitPane` 分隔条以 `draggable=true`、`activation=false` 进入模型，拖动经 `SplitNode::apply_drag` 改写比例并发送 `on_resize`；滚动条 thumb 使用同一拖拽语义。

`PointerStyle` 是闭集结果：拖拽中为 `Drag`，否则取 hover 命中的样式，无 hover 为 `Default`。适配层把它映射为系统光标：`Clickable` 对应手形，`TextInput` 对应文本光标，`Drag` 对应抓取手形，`Default` 与 `Disabled` 对应箭头。指针样式只是辅助信号，不是唯一可交互信号；禁用控件不接收指针事件也不被命中，只读文本仍可定位与选择。鼠标不是触发关键信息的唯一途径，Tooltip 也能由焦点触发。

## 6. 状态变化与焦点保持

禁用当前焦点控件前，设计先确定焦点去向：`set_enabled(false)`、`register_target` 更新为不可聚焦或 `remove_target` 会立即按回退规则转移焦点并返回 `FocusChange`。重新布局、主题切换、DPI 改变与虚拟滚动不无故丢失逻辑焦点：焦点身份按元素身份路径或稳定 key 推导，虚拟列表项路径带 `/@<id>`，回收后以同一 key 重建目标；`Adaptive` 只切换选中方案时，共享的句柄与同一句柄的控件保持身份，未选方案不绑定句柄也不注册目标。`TextInput` 的焦点身份按缓冲区 owner 推导，同一句柄跨重建与 `Adaptive` 方案保持同一焦点目标，新句柄不继承旧焦点。

浮层打开时，焦点按组件规则进入其内：`open_scope` 从声明的初始项、roving 入口或首个合法成员中选一个；关闭时 `close_scope` 归还打开者，触发者已被移除时按回退规则继续。异步操作与状态更新（加载、错误、值变化）不改变键盘焦点与选区。指针点击非焦点容器的空白处可按平台惯例清除焦点，`clear_focus` 提供这一入口，模态打开时拒绝清除；运行时不调用该入口。

浮层内容与嵌套作用域的目标身份带 `overlay:<key>` 前缀映射回元素身份路径；模态打开时，背景目标在 `FocusModel` 中 inert，在语义树中不可达，语义动作也被拒绝。`SplitPane` 分隔条在浮层内容内同样有焦点目标与键盘调整，但 `Role::Separator` 没有 `Focus` 动作，语义快照焦点为 `None`，平台桥跳过它。浮层内容内的 `ScrollArea` 焦点目标 `scroll:<handle>` 带所在浮层或非 roving 组的作用域与可聚焦祖先，进入模态陷阱的 Tab 循环；内容内 `Pressable` 的焦点环在窗口级叠加绘制。

焦点滚入沿包含目标的最小滚动链进行：焦点目标变化时，运行时对 `Pressable`、roving 成员、分隔条等目标用其 border box 调用 `ScrollRuntime::reveal_rect`；文本输入的光标在布局收敛时用光标矩形（按输入自身内容盒裁剪后）走同一条 `reveal_rect`。链从最内层滚动区域开始，只滚让目标可见所需的最小量，已完全可见不滚动、不居中；内层滚动改变偏移后，外层按更新后的目标位置继续。浮层内容目标按所属内容的 laid 树与滚动链计算，窗口坐标由宿主表面矩形与表面内边距换算。焦点环在窗口级焦点层绘制，使用 `color.focus.ring` 与 `color.focus.ringoffset`、`border.2` 宽度、`space.1` 间隔，圆角取 `focus_radius` 或内容圆角；Toast 动作与关闭按钮同样绘制焦点环。

## 7. 不变量

同一窗口只有一个活动焦点，焦点始终落在一个启用、存在且语义可见的控件上。可交互的内容同时可键盘操作，键盘操作路径与无障碍动作走同一命令路径。键盘焦点可见，模态内焦点不逃逸，关闭浮层后焦点可预期归还。输入法组字优先于编辑键和快捷键，模态层优先于后台快捷键。指针捕获期间事件只归原目标，取消不产生激活。焦点变化不改变布局，也不依赖颜色作为唯一表达。

## 8. 检查与守卫

焦点与键盘的模型性质由纯 CPU 测试覆盖。`gelv/ui/tests/focus.rs` 检查逻辑顺序与跳过规则、无焦点时的首尾、focus-visible 来源、键盘输入提升、文本光标、roving 单停靠点与两种激活方式、typeahead 规则、模态陷阱与 inert、嵌套模态、Esc 策略、禁用与移除回退、roving 成员丢失、非模态浮层归还与 Tab 离开、模态内拒绝清除焦点，以及打开作用域进入嵌套非模态作用域成员。`gelv/ui/tests/focus_keyboard.rs` 检查分发优先级、输入法 `Consumed` 与 `Composing`、各角色的 Enter/Space 激活与重复及焦点变化、文本输入编辑键与 Tab 和快捷键的关系、滚动上下文导航键优先、冲突与顺序无关、模态屏蔽后台快捷键、`ComboBox` 的 Enter 与方向键 `Expand`。

指针状态机由 `gelv/ui/tests/focus_pointer.rs` 覆盖内外释放、拖出取消、重新进入恢复、捕获跨 `Leave` 与窗口外释放、取消与捕获丢失不补发激活、禁用命中忽略、hover 与 pressed 独立、拖拽阈值与事件、样式与目标失效清理、事务中再次按下与非捕获释放忽略；`gelv/ui/tests/focus_pointer_box.rs` 对照真实主题布局的 `Box::layout` 与命中，验证重叠子项、空白根、圆角、margin、阴影与裁剪。运行时层的真实窗口测试（`runtime_interaction`、`view_geometry_interaction`、`fixtures_app`、`overlays_wiring_content*` 等）断言键盘 Tab 与 Enter 激活、焦点环像素（`border.2` 外环加 `space.1` 间隔）、模态陷阱与归还，以及浮层内容与 Toast 的窗口级焦点环；Toast 按钮的键盘焦点与暂停计时由 `overlays_wiring_content_toast.rs` 的 `toast_buttons_are_keyboard_focus_targets_and_pause_timer` 覆盖；`runtime::tests` 与滚动测试的 CPU 用例断言焦点变化时滚动区域的最小滚入与已完全可见时不滚动。

公开面的守卫由 `gelv/ui/tests/api_surface.rs` 与 `compile_fail` 承担：焦点模块只暴露模型类型，页面不接触焦点句柄、裸样式或 GPUI 类型；样式面与公开签名检查约束所有构造函数。`scripts/dev/check-docs.ps1` 核对设计文档中必需的 token key、根导出名、内核组件标题，以及设计文档、入口、教程与过程记录中的本地链接、三个索引的覆盖和入口链接。

设计条款与运行时接线之间存在几处边界，属于设计的组成部分：运行时的目标按 `Pressable`、文本输入、滚动区域、Toast 按钮分段注册后重排，混合页面里文本输入排在可点控件之后，完整逻辑阅读顺序要求跨类别交错时并不成立；文本输入的可见焦点只有光标与选区，不绘制控件焦点环；应用快捷键只在模型层注册，`ViewHost` 不暴露注册入口，作用域上下文的 `push_context`/`pop_context` 在模型层可用而运行时没有压栈路径；`set_window_default` 与 `clear_focus` 在模型层可用，运行时没有配置窗口默认目标，也不在空白点击时清除焦点；typeahead 大小写匹配采用 `to_lowercase` 而不是完整 Unicode case folding；非模态浮层内的 Tab 一律关闭浮层并从打开者继续，内容自身不形成可遍历的内部 Tab 序列。

## 9. 相关文档

- 无障碍语义如何表达：[accessibility.md](accessibility.md)
- 浮层的焦点陷阱与归还：[overlays.md](overlays.md)
- 文本输入键位与输入法：[text-input.md](text-input.md)
- 控件逐项键盘行为：[kernel-components.md](kernel-components.md)
