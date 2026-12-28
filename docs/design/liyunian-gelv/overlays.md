# 浮层、锚定与层级

相关文档：[focus-keyboard.md](focus-keyboard.md) · [elevation.md](elevation.md) · [accessibility.md](accessibility.md) · [motion.md](motion.md)

## 1. 浮层子系统

浮层子系统管理一切脱离普通文档流的界面：菜单、下拉选择、提示、弹出面板、对话框、Toast，以及以后基于它们的命令面板。它属于原语层与运行契约，决定浮层在哪个宿主绘制、是否被父容器裁剪；相对锚点如何定位、避让、翻转与收缩；谁在上、谁接受输入、背景何时 inert；以及打开与关闭、焦点陷阱与归还、关闭原因与动画生命周期。

菜单项怎样排列、对话框按钮怎样布局、颜色与阴影外观由 [kernel-components.md](kernel-components.md)、[color-surfaces.md](color-surfaces.md) 与 [elevation.md](elevation.md) 定义。平台无关模型与公开原语位于 `gelv_ui::overlays`；运行时接线在 `overlays_wiring`、`runtime` 与 `adapter/overlays` 中完成，绘制、命中与语义始终以模型的可见性、输入资格与有效顺序为准。

## 2. 术语

- **锚点（anchor）**：触发或参考的界面元素。位置取它最终的 border box，换算到窗口坐标；运行时用 `AnchorProbe` 包装 `Popup`/`Tooltip` 的触发者并在布局后读回该矩形，命中测试使用同一矩形。嵌套浮层的锚点先取父内容 laid 树的局部矩形，再按父宿主矩形与表面内边距（`space.4`，基础主题 12dp）递归换算为窗口坐标。
- **浮层（overlay）**：被独立定位与层叠的界面子树。`Popup`/`Modal` 声明内容子树，`Tooltip` 只声明触发者与提示文本，`ToastHost` 声明窗口的 Toast 队列挂载点。
- **宿主（overlay host）**：每个窗口唯一的顶层浮层宿主，位于普通布局树之外，不被普通祖先的 clip 裁掉。`OverlayHost` 保存条目、层级、锚点、定位结果与生命周期；`effective_order` 是绘制与命中的权威顺序。
- **模态**：显示时遮住并使背景不可交互、对辅助技术不可达。模态对应 `OverlayLayer::Modal` 层，持有一个带 `trap(true)` 的焦点作用域。
- **作用域**：浮层不是新的进程或窗口；它在同一个 UI 树与窗口里，但拥有独立的焦点作用域与焦点规则。焦点作用域 id 缺省为 `overlay:<key>`，自定作用域与父作用域由 `OverlayFocusPolicy` 给出。
- **浮层键（`OverlayKey`）**：元素树路径形式的稳定键，例如 `root`、`root/3`、`root/3/0/0`。声明、宿主条目、内容 laid 树、语义 origin 与几何读回都按同一个键关联；嵌套浮层的键由 `nested_overlay_keys` 按整棵元素树路径换算。

## 3. 层级

### 3.1 层 token

浮层层级由语义 token 表达，页面不提供 z-index 数值：

~~~text
layer.base = 0
layer.popover = 100
layer.modal = 200
layer.toast = 300
~~~

`OverlayLayer` 是 `#[non_exhaustive]` 闭集，包含 `Base`、`Popover`、`Modal`、`Toast` 四个变体，分别映射 `layer.base`、`layer.popover`、`layer.modal`、`layer.toast`；`as_str` 给出 `base`/`popover`/`modal`/`toast`，`default_value` 给出 0/100/200/300，`Display` 输出同名文本。`LayerValues` 保存解析后的四个数值（`DEFAULT`、`new`、`from_theme`、`value(layer)` 与 `base()`/`popover()`/`modal()`/`toast()`）；非有限或负值回落到对应层的缺省值，因此 `value` 始终是有限非负数。

数值只决定层级的相对顺序，不是业务优先级。浮层的视觉阴影用 elevation 等级而不是 layer 数值，例如菜单的视觉抬升是 `elevation.overlay`，层级是 `layer.popover`。`Popup`/`Tooltip` 与 Toast 挂在浮层层，`Modal` 挂在模态层，Toast 宿主区域与每条可见 Toast 挂在 Toast 层。

### 3.2 有效排序

一个窗口的浮层全由窗口的浮层宿主承载。`OverlayHost::effective_layer_value` 对一个键沿父链取自身层值与全部祖先层值的最大值，`effective_order` 按 `(有效层值, 打开顺序)` 升序排列：层值小的在下、大的在上，同层按打开顺序后开在上；子浮层的有效层值不低于父链，因此父链上打开的浮层总排在父链之上，即使它自身的层 token 名义上更小。排序包含 Opening 与 Closing 条目，Closing 条目在 `finish_close` 移除前仍参与绘制与命中顺序。

父链来自声明键的路径前缀：`nearest_ancestor_key` 在全部声明键中寻找最长的真前缀，`sync_declarations` 为子浮层记录父键，`complete_open` 把父键写进 `OverlayOptions::parent`。`topmost` 是有效顺序的最后一项；`topmost_modal` 是有效顺序中最高且处于 Open 的模态；`background_inert` 等价于存在打开的模态。嵌套模态只有最上层模态的子树可访问，其余模态与后台一并隐藏或 inert。

Toast 一般独立于模态链：模态打开时非交互的信息型 Toast 仍语义可见并播报，可交互 Toast 由 Toast 宿主移出可见堆叠并暂缓；模态期间没有可交互 Toast 接收输入。只有最上层相关输入链可以接收输入：`top_input_key` 取有效顺序中最高且处于 Open、可交互、语义可见的非 Toast 浮层，非 Toast 条目的 `can_receive_input` 只在它自身或位于该键的父链上时为真；Toast 条目在 Open、可交互、语义可见时独立接收输入。模态打开时，它下面的所有层级（包括先前的非模态浮层）对指针、键盘与辅助技术都不可达，`inert_overlays` 列出全部语义不可见的条目。

## 4. 锚定与定位

定位由纯函数 `place_overlay` 完成，请求与结果分别是公开的 `PositionRequest` 与 `PositionResult`。锚点取最终布局矩形并换算到窗口坐标，与命中测试使用同一矩形。视口四周留 token 定义的安全边距：`OverlayInsets::from_theme` 四边都取 `space.5`（16dp），锚点间距取 `space.2`（4dp）；系统安全区由调用方并入 `insets`（dp）。`PositionRequest::new(anchor, overlay, viewport)` 给出零边距、零间距与默认位置 Bottom/Start，`.insets()`、`.gap()`、`.placement()` 覆盖这些值，`.with_theme(&Theme)` 从已预热主题快照读出安全边距与间距，`.place()` 等价于 `place_overlay`。

候选位置依次是首选边与对齐（不平移）、对边与对齐（不平移）、首选边交叉轴平移、对边交叉轴平移。第一个完整落在安全区内的候选胜出，判定容忍 1e-9 的浮点误差；四个候选都放不下时取与安全区可见交叠面积最大的候选，面积并列时按候选顺序取先者。最终矩形再与安全区求交：放得下的候选保留完整矩形，零尺寸候选保留自己的原点；与安全区无交集时给出位于安全区原点的零尺寸矩形。`PositionResult` 的字段是 `rect`、`side`、`align`、`flipped`、`shifted`、`max_size` 与 `visible_area`；`side` 是实际采用的主边，`align` 始终是请求的对齐（平移只改位置不改对齐），`shifted` 仅在平移确实改变交叉轴坐标时为真，`max_size` 是安全区尺寸，`visible_area` 是所选候选与安全区的交叠面积。

输入在计算前净化：视口宽高、浮层宽高、间距与四边安全边距中非有限或负值按 0；锚点坐标非有限按 0，宽高非有限或负按 0；锚点可以在视口外。边距之和超过视口时安全区退化为宽或高为 0 的空区域，结果仍然确定。算法只用 dp，DPI 与缩放不进入模型，由调用方把物理像素或窗口逻辑像素换算为 dp。

运行时按浮层类型选择定位方式：`Popup` 以触发者锚点调用 `place_overlay`，`Tooltip` 固定首选 Bottom/Center 再经同一避让算法定位，`Modal` 没有锚点，`center_in_safe_area` 把测得的宽高限制到安全区并在安全区内居中。浮层内容先按可用视口测量，不把普通父容器的裁剪当限制；内容测量约束为安全区减去表面内边距（`space.4`，12dp）后的尺寸，`inner_size = min(measured, max)`，总尺寸加上两侧内边距后再夹到安全区。`max_size` 作为测量上限，超出部分由内容内部的 ScrollArea 承担，内容不被挤压变形，也不画出窗口。Tooltip 等浮层不遮挡关键操作；需要避免覆盖锚点的组件可以设定偏好位置与间距。

锚点位置在窗口 resize、布局变化、滚动与 DPI 改变时重新计算，运行时调用 `OverlayHost::reposition` 写回锚点与定位结果；`reposition` 不改变状态、打开顺序、策略与焦点。定位模型不读时钟、不修改浮层内部状态，因此重新定位不会重置内容、滚动或焦点。锚点被卸载或隐藏时按关闭策略处理：`anchor_lost` 只在条目有锚点、处于 Opening/Open 且 `close_on_anchor_lost` 为真时请求以 AnchorLost 关闭，默认关闭；Tooltip 可在该策略下隐藏。运行时把节点声明消失视为锚点丢失的来源之一：节点已卸载时按 `anchor_lost` 请求关闭并立即移除条目，没有可用锚点意图时退回 Programmatic。

## 5. 模态与非模态

### 5.1 模态

模态使用 Modal 层与 `trap(true)` 的焦点策略。显示遮罩 `color.bg.scrim` 覆盖整个视口，绘制在对应模态内容之下；指针拦截由运行时按 `background_inert` 与 `pointer_target` 路由，不依赖绘制层的命中。遮罩与背景的指针、键盘可达性与无障碍语义同时失效：焦点模型的陷阱使后台目标不可停留，语义构建把后台标为不可达并拒绝后台动作，指针命中在后台返回 Background 而不路由给基础树。

焦点进入模态内部的焦点作用域并循环。打开时运行时的 `overlay_focus_hint` 给出 `opener` 与 `initial`：`opener` 取触发者子树里首个焦点目标，模态没有触发者时回退为打开瞬间的当前焦点目标；`initial` 取内容里 lowering 顺序最靠前的启用可聚焦目标（`Pressable` 目标与文本输入按 lowering 顺序比较；内容含虚拟列表时优先取该列表当前活动项的行根目标），之后才回退到 `FocusModel::open_scope` 的首个启用成员。`OverlayFocusPolicy::initial` 可以显式指定初始目标。Tab 与 Shift+Tab 在陷阱内循环，内容内 `ScrollArea` 的 `scroll:<handle>` 与可拖拽 `SplitPane` 分隔条目标同属浮层作用域并列在停靠点序列中。Dialog 的关闭按钮显示在标题行时位于 body 与 actions 之前，按 lowering 顺序成为初始焦点。

Esc 关闭当前焦点所在的模态：`KeyDispatcher` 产生 `KeyCommand::DismissOverlay { scope }`，运行时映射为 Escape 并经 `dismiss_scope` 关闭该作用域对应条目；焦点不在浮层作用域内时，运行时兜底关闭最上层模态，且仅在该条目的 `dismiss_on_escape` 为真时发出关闭请求。模态禁用 Esc 时 Esc 被消费而不产生关闭意图，`request_dismiss(Escape)` 返回 `None`；程序化关闭仍可进行。组件禁用 Esc 退出时提供等价的无障碍关闭方式（如可见的关闭按钮）。点击遮罩按 `dismiss_on_outside_press` 决定是否以 OutsidePress 关闭，删除确认框一类场景可让该策略为假。

关闭进入 Closing 后不再接受指针或键盘激活，`close_scope` 把焦点归还 `opener`，触发者已不存在或在陷阱之外时按焦点模型的对象回退规则落点。退场过渡结束后 `finish_close` 从宿主移除条目。模态可以嵌套：只有最上层 Open 模态的子树处于语义可见范围，`topmost_modal`、`background_inert`、`inert_overlays` 与 `can_receive_input` 共同定义可达集合；关闭最上层模态后，下层模态重新成为可访问的顶层模态。

### 5.2 非模态

非模态浮层不设遮罩，不自动让背景 inert。菜单、选择等复合控件通过 `focus_content(true)` 把初始焦点移入内容，运行时用 `move_focus(true)` 在 `FocusModel::open_scope` 内进入该作用域，`trap` 保持 false；普通 Popover 的 `focus_content` 默认为 false，`move_focus(false)` 只登记焦点作用域而不移动焦点。Tooltip 同样不移动焦点，也不设置 opener，因此焦点层不把它当作浮层内导航目标。

Esc 在当前焦点位于某个非模态浮层作用域内时关闭该作用域对应的条目。嵌套情况下 `request_dismiss_for_scope` 按当前焦点所在的最近浮层作用域解析：Dialog 内打开 Select 时，第一次 Esc 关闭菜单并把焦点归还菜单在对话框内的触发者，第二次 Esc 才关闭对话框。焦点在触发者而不在浮层内时，焦点层不拦截 Esc；没有其他关闭意图时，运行时把 Esc 交给 Tooltip 的隐藏路径。非模态浮层内的 Tab 离开产生 `DismissOverlay` 并以 Programmatic 发出唯一关闭请求，焦点继续到窗口的下一个 Tab 停靠点。点击外部由 `outside_press` 按策略关闭；关闭后若此前焦点在浮层内，焦点回到触发者。

菜单、Popover、Select 与模态可以同时存在，其有效层级按父子链规则处理；模态打开期间不位于该模态子树内的非模态浮层语义不可见、不可接收输入。

## 6. 打开与关闭

### 6.1 生命周期

条目的生命周期是 `Closed -> Opening -> Open -> Closing -> Closed`。`OverlayState` 的四个变体都带稳定的 `as_str` 名字；查询不存在的键得到 Closed。`OverlayHost::open` 登记条目进入 Opening 并返回 `Result<bool, UiError>`：返回 `Ok(true)` 表示开始新的打开周期（新插入，或在 Closing 中中断退场重新打开），`Ok(false)` 表示该键已处于 Opening/Open，调用幂等，只写回最新锚点与定位结果，不改变打开顺序、策略与触发来源。Closing 中的条目再次 `open` 会取新的打开顺序、清空关闭原因、替换选项与触发来源，条目不叠加实例。

`open` 先校验参数，错误以可读中文 `UiError` 返回且不改变宿主：键为空或纯空白返回「浮层 key 不能为空」；模态选项与层级不一致返回「浮层「{key}」的模态选项与层级不一致：模态浮层必须使用 layer.modal 层」；模态性与焦点陷阱不一致返回「浮层「{key}」的模态性必须与焦点陷阱一致：模态浮层启用 trap，非模态浮层不启用 trap」；父浮层不存在返回「浮层「{key}」的父浮层「{parent}」不存在」；把自身设为父浮层返回「浮层「{key}」不能把自己设为父浮层」；父链成环返回「浮层「{key}」的父链成环：父浮层「{parent}」位于它的子树中」。

`OverlayHost::show` 把 Opening 转为 Open，并按焦点策略建立焦点作用域：`trap(true)` 或 `move_focus(true)` 经 `FocusModel::open_scope` 进入内部，`trap(false)` 且 `move_focus(false)` 经 `register_scope` 只登记作用域；父作用域缺省取父浮层的作用域，嵌套浮层的焦点作用域随之嵌套。运行时在测量与定位完成后于同一帧调用 `open` 与 `show`，因此浮层第一次被绘制时处于 Open 状态，焦点与语义同步建立；Opening 是模型里的测量与等待阶段。

运行时每帧从元素树收集声明并调用 `sync_declarations`：声明按元素树路径登记到槽位，父层把 `open` 由真改为假时对应条目进入 Closing 并开始退场，父浮层不代发关闭消息，子浮层的关闭由 `close_descendants` 各自以 Programmatic 产生消息；声明从元素树消失时按上一节的锚点丢失路径关闭并立即移除条目与槽位；`ToastHost` 首次出现时建立 `ToastHostModel`，消失时丢弃模型与 Toast 区域；`open_requests` 列出声明为打开、未处于重开抑制且宿主状态为 Closed/Closing 的 `Popup`/`Modal`，以及状态为 Visible 的 `Tooltip`。

关闭由 `request_dismiss(key, reason, focus)` 启动：它只对 Opening/Open 生效，按策略过滤 `Escape`、`OutsidePress` 与 `AnchorLost`（`TriggerActivated`、`CloseButton`、`Programmatic` 总是允许），把状态改为 Closing、记录关闭原因，并调用 `FocusModel::close_scope` 删除作用域并在焦点位于其中时归还或回退；同一打开周期最多返回一个 `DismissIntent`，重复请求、Closing 中或不存在的键返回 `None`。`close_descendants` 对某键的全部后代（含孙层，按有效顺序自上而下）以 Programmatic 逐个请求关闭，返回它们的意图；运行时在关闭父浮层之前先关闭并分发子浮层，每个浮层在同一打开周期只收到一次关闭消息。

进入 Closing 后条目不再接受指针或键盘激活，也不再进入语义树与内容登记；焦点按规则归还或转移。退场过渡使用 `StandardTransition::OverlayExit`（`fast` + `exit`）；进度由固定槽位的过渡运行时给出，浮层与 Toast 各 8 个槽位，槽位用尽或减少动态效果时退化为立即完成。`tick` 在退场完成后调用 `finish_close` 移除条目并释放槽位；`finish_close` 只移除 Closing 条目并返回是否移除。关闭与再打开可以中断退场；新的打开从当前视觉状态继续，不叠加多个浮层实例，也不泄漏监听器与定时器。

声明关闭后仍保持 `open=true` 的父层不会立刻把浮层重新打开：`sync_declarations` 在条目因关闭意图离开后记录 `awaiting_reopen`，只有父层先把 `open` 写回假再写回真才重新打开；该抑制避免页面未处理关闭消息时形成重开循环。打开请求只由页面或组件在用户激活触发者时发出，接线与运行时不以 `open` 声明代发打开消息。

### 6.2 关闭原因与消息归属

关闭原因由 `DismissReason` 的六个变体表达，它是 `#[non_exhaustive]` 闭集：`Escape`（Esc）、`OutsidePress`（点击外部或模态遮罩）、`TriggerActivated`（非模态浮层再次点击锚点切换关闭；模态下的锚点按遮罩点击处理）、`AnchorLost`（锚点卸载或隐藏，按策略默认关闭）、`CloseButton`（组件自己的关闭按钮，如 Dialog 的标题行关闭按钮）、`Programmatic`（父层状态变化、父浮层连带关闭子浮层、Tab 离开非模态浮层、Tooltip 隐藏等）。`ALL` 按该顺序给出六个值，`as_str` 给出 `escape`/`outside-press`/`trigger-activated`/`anchor-lost`/`close-button`/`programmatic`，`Display` 输出同名文本。

关闭请求经动作事件表达：同一关闭请求只发一个关闭事件——组件设置了 `on_dismiss` 时只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`；打开请求只走 `on_open_change(true)`。原语只报告关闭请求，打开只由页面或组件在用户激活触发者时发出 `on_open_change(true)`；原语不修改业务状态，`open` 属性由父层持有并在下一次渲染传回组件。`PopupNode`/`ModalNode` 的 `open_message` 给出 `on_open_change(true)` 消息，`dismiss_message(reason)` 按上述优先级给出唯一关闭消息；运行时只在模型返回关闭意图时调用它一次。

Toast 的消息由 `ToastHostEvent` 表达：`Announce` 进入 live 播报通道，`Action` 直接发送动作消息，`Removed` 触发 `on_remove(id, reason)` 映射；`ToastEndReason` 包含 `Timeout`、`Dismissed`、`ActionTriggered` 与 `HostCleared`。动作激活时 `Action` 消息先于退场结束的 `Removed(ActionTriggered)`；终态与原因见 §13.5。

### 6.3 防误触

防止一次按下的释放或刚出现的遮罩把打开动作误判为外部点击，依靠 `OpenTrigger` 与按下的序列号。`OpenTrigger` 有三个值：`Programmatic`（缺省）、`Keyboard`（没有指针序列，可被后续任意点击外部关闭）与 `Pointer { press_sequence }`（记录打开那次按下的序列号）。适配层为每次按下递增序列并在同一次按下的释放沿用同一序列，`outside_press(point, press_sequence, focus)` 以最上层相关输入链为准：链上任一条目的 `OpenTrigger::Pointer` 序列等于本次 press 序列时返回 `None`，同一次按下的按下或释放不触发外部关闭，锚点同理；点在链顶层浮层的内容矩形内，或点在任一可输入浮层、Toast 表面（`pointer_target` 命中）时返回 `None`；点在链上某条非模态浮层的锚点矩形内时，该浮层以 `TriggerActivated` 请求关闭（再次点击锚点切换关闭；模态锚点按遮罩处理）；否则最上层输入链条目允许外部点击关闭时返回 `OutsidePress`，不允许时返回 `None`。运行时的 `outside_press` 在返回意图时消费本次按下并分发子浮层与目标浮层的唯一关闭消息，否则把按下继续交给 `pointer_target` 与基础树路由。模态打开时后台按下返回 Background，不会转给后台触发者。

## 7. 焦点与键盘约定（按浮层类型）

### 7.1 Tooltip

Tooltip 的可见性是瞬态，由 `TooltipState` 驱动：hover 进入后等待 `TOOLTIP_SHOW_DELAY`（400ms，可用 `with_delay` 覆盖）再显示，重复 `hover_enter` 不重置截止时间；键盘焦点进入立即显示为 Visible，悬停延迟中途焦点进入也立即显示并取消截止；离开、失焦、Esc 与锚点丢失都立即隐藏，隐藏期间不自动重新显示，Esc 之后要下一次 hover 或 focus 进入才重新显示。运行时用单个悬停键与焦点键协调，同一时间最多一条 Tooltip 处于可见或等待状态；有模态时悬停只识别落在可交互浮层内容或 Toast 表面上的触发者。显示用 `StandardTransition::OverlayEnter` 轨道，隐藏立即从宿主移除条目，不进入退场状态；`StandardTransition::TooltipEnter` 与 `TooltipHide` 角色未被运行时消费，是模型与接入之间的边界。

Tooltip 不可聚焦、不可交互、不含按钮或链接，指针命中不选择它，显示不抢焦点。它的文本作为触发者的可访问描述：`emit_tooltip` 把文本放入待附着描述，触发者子树里首个语义节点消费并以 `；` 与已有描述合并，未消费的描述不泄漏给内容或兄弟节点；Tooltip 自身不建独立节点。不需要阅读才能完成任务的信息不放进 Tooltip。Esc 在没有其他浮层关闭意图时由运行时隐藏当前悬停或聚焦的 Tooltip，并抑制该触发者上的再次显示直到指针或焦点离开。

### 7.2 Menu

Menu 是 `Popup` 的组件壳：触发者由页面提供并带自己的 `on_press`，页面按 `on_open_change`/`on_dismiss` 切换 `open` 并在下一次渲染传回。内容放在 `focus_content(true)` 的 `Popup` 中：`FocusScope` 角色 `Role::Menu`、`semantic_id("menu")`、roving 纵向 `OnConfirm` 并启用 `wrap`、`home_end` 与 `typeahead`，`trap(false)`，集合容器带 `Collection::container(总项数)`。每个菜单项是 `Pressable`，角色 `Role::MenuItem`、名称取可见标签、带 `Collection::item(总项数, 序号)`，禁用项不聚焦、不激活、不产生选择消息；`MenuEntry::Separator` 是装饰分隔，不聚焦、不参与计数。

焦点由触发按钮打开后进入菜单项，上下移动与 Home/End 在焦点模型的 roving 内移动，首字符 typeahead 匹配可见标签，Enter/Space 经 `OnConfirm` 调用当前项自己的 `on_press` 并映射到 `on_select(key)`；禁用项被跳过。Esc 关闭并把焦点归还触发者；Tab 离开菜单视为关闭并继续到窗口的下一个焦点目标；外部点击按策略关闭。子菜单不在 v0 范围内。触发器 `expanded`/`controls` 由运行时语义构建自动注入：`expanded` 跟随 `open` 且内容可见，`controls` 指向内容根 `Role::Menu` 节点。

### 7.3 Popover

Popover 一一对应 `Popup` 原语，是非模态的任意内容容器：无遮罩、无焦点陷阱，默认 `dismiss_on_outside_press(true)`、`focus_content(false)`、位置 Bottom/Start。内容根包一层 `FocusScope`（`Role::Pane`，无陷阱、无 roving）作为稳定内容根，内部交互节点由运行时内容 lowering 挂载；触发者的 `controls` 关系因此指向该非静态内容根。Esc 或点击外部按策略关闭，关闭后若焦点在内容内则回到触发者。`focus_content(false)` 不把焦点移入内容，焦点仍可在内容与外部之间正常移动；调用方可以设 `focus_content(true)` 让打开时焦点进入内容。

### 7.4 Select

Select 的触发控件是 `Pressable`（`Role::ComboBox`，焦点角色 `FocusRole::ComboBox`），暴露 `expanded`/`required`/`read_only`/`disabled`/`invalid` 与当前值；展开时追加 `controls("listbox")`，关闭时内容按浮层可见性隐藏出语义树，因此关闭态不挂悬空关系。关闭态的 Enter、Space 与点击请求打开（`on_open_change(true)`），方向键 Up/Down 经 `FocusRole::ComboBox` 与 `KeyCommand::Expand` 走同一打开请求，并在列表打开后由 `pending_expand` 从初始活动项前进一步（跳过禁用项，按作用域 roving 的环绕配置）；新的按键或指针按下作废旧记录。

展开内容是 `Popup`（默认 Bottom/Start、外部点击关闭、`focus_content(true)`）内的 `FocusScope`：`Role::ListBox`、名称取字段标签、`semantic_id("listbox")`、roving 纵向 `OnConfirm` 且启用 `wrap`/`home_end`/`typeahead`、`trap(false)`、容器焦点环 `radius.3`。其中 `VirtualList` 以 `auto_scope(false)` 把作用域交给 ListBox，固定行高 `size.control.*`，高度 `Hug` 按内容收缩并受浮层安全区约束，`overscan` 默认 4，`typeahead` 按逻辑索引给完整可见标签（禁用项返回 `None`），`selected_key` 取选中且启用项否则首个启用项，`reveal_initial_active(true)`；全部选项禁用时追加一个零尺寸、无角色、可聚焦的焦点槽承接焦点。每个选项是 `Pressable`（`Role::ListBoxOption`、名称取完整标签、`selected` 取父层值、`disabled`、仅启用项可聚焦），行根带 `Collection::item(总项数, 逻辑索引)`。

打开时初始焦点取虚拟列表当前活动项的行根目标；方向键/Home/End 在 ListBox 的全量逻辑项上环绕移动活动项并跳过禁用项，PageUp/PageDown 在 ListBox 内不绑定；字符键先于焦点模型被拦截为 1 秒缓冲的 typeahead（忽略大小写前缀、跳过标签开头空白、当前活动项仍为前缀时保持、否则从活动项之后环绕、完整缓冲无匹配退回最后字符、只移动不提交），非字符键、指针按下与浮层开关清空缓冲。`Role::ListBox` roving 作用域内指针悬停把启用项设为活动项，指针移出后保留；点击行或行内子元素后活动项同步到焦点所在项。

提交与关闭保持单消息：激活的选项与当前值不同且设了 `on_change` 时只发 `on_change(V)`（页面同时把 `open` 置 false）；未设 `on_change` 或提交同值时只发 `on_open_change(false)`；Esc、外部点击、再次点击触发控件、Tab 与 Shift+Tab 各由浮层运行时发一次 `on_open_change(false)`。标签行是无角色的 `Pressable(focusable(false))` 加 `focus_next(true)`，点击只把焦点移到同容器内之后的触发控件，不打开列表、不产生消息。

### 7.5 Dialog

Dialog 是 `Modal` 的组件壳：标题是必需的可见文本与可访问名称，空或纯空白标题产生静态诊断「Dialog 标题不能为空（可访问名称来源）」；`description` 是可选的可见说明与可访问描述；`body` 与 `actions` 合成内容，`actions` 是左对齐的 `HStack`，破坏性动作排在最后。宽度档 `DialogSize` 的 `Sm`/`Md`/`Lg` 以 3/4/5 个 `space.10` 宽标尺撑开内容，受安全区与视口约束；`show_close_button(true)` 在标题行渲染名称为「关闭」的按钮，点击按 `on_dismiss(CloseButton)` 或 `on_open_change(false)` 发唯一关闭消息。

模态的遮罩、焦点陷阱、初始焦点、归还与关闭原因由 `Modal` 原语与运行时接线处理：初始焦点按内容 lowering 顺序取首个启用可聚焦目标（关闭按钮显示时位于标题行，因而成为首个目标；否则来自 body/actions 顺序），也可由 `OverlayFocusPolicy::initial` 指定；Tab 与 Shift+Tab 在陷阱内循环；Esc 默认关闭，点击遮罩默认按 `dismiss_on_outside_press` 关闭；关闭按钮与外部点击各产生对应原因的唯一关闭消息；关闭后焦点归还打开它的触发者。语义构建为 Modal 合成 `Role::Dialog` 节点：名称取标题、描述取可选 `description`、`states.modal = true`、动作 `Dismiss`；Dialog 节点 bounds 取宿主表面矩形；背景对辅助技术不可达。打开期间修改关闭策略不改变已打开条目的策略。

### 7.6 Toast

Toast 不抢焦点。每条 Toast 由 `ToastHostState::push` 投递到窗口队列，`ToastHost` 挂载点声明宿主；可见 Toast 以 `toast-item:<id>` 条目进入宿主并按 §8.2 的堆叠布局显示。非交互的纯文本 Toast 只通过 live region 播报，不产生焦点目标；可交互 Toast 的动作按钮（若有）与关闭按钮（`dismissible` 时）登记为窗口焦点目标并追加在基础树与浮层内容目标之后，因此在 Tab 顺序末尾可达。焦点落在按钮上期间该条暂停计时；Enter/Space 经 `KeyCommand::Activate` 进入同一激活入口，焦点在 Toast 按钮上按 Esc 以 `Dismissed` 关闭该条。

按钮的指针激活在命中区内释放时发生：按下显示 pressed，移动到按钮命中区之外清 pressed 且在回到按钮后不恢复，需要重新按下；在命中区内释放时激活一次，动作消息先于 `Removed(ActionTriggered)`，关闭按钮以 `Dismissed` 结束。按钮保留独立的状态层权重并按 `motion.duration.fast` + `standard` 过渡着色，焦点环即时绘制在窗口焦点层；指针离开、窗口失焦清除悬停与按下。Toast 按钮没有禁用或加载状态。

## 8. 视口、滚动与裁剪

浮层宿主不受普通页面容器的 scroll、overflow 与 radius clip 影响，这是它独立于内容树的原因：`Popup`/`Modal` 的内容 laid 树由运行时单独记录并按宿主层序绘制与命中，坐标从内容局部矩形经宿主表面矩形与内边距换算为窗口坐标；基础树与浮层内容树各自独立，祖先的裁剪不作用于宿主层。浮层内部可独立滚动，内容超长时由内容内的 `ScrollArea`（或 `VirtualList`）承担，标题或动作区不被遮住；内容内 `ScrollArea` 的滚动帧与滚动条换算到窗口坐标并并入全局滚动运行时，滚轮、滚动条拖动、`on_scroll` 与内容内焦点滚入走与基础树相同的协议，内容内 `SplitPane` 以同一 `SplitNode` 纯模型支持拖拽、键盘步进与双击复位。内容内目标与媒体只在浮层内容 live（声明 `open=true` 或宿主处于 Opening/Open）时注册、解析、命中与绘制，Closing 不再交互，内容图像仍随宿主矩形绘制到宿主移除。

父浮层滚动、尺寸改变、宿主 resize 或 DPI 改变导致锚点移动时，运行时重新测量并调用 `reposition`；锚点移出视口时按组件策略关闭或跟随，默认关闭，Tooltip 以隐藏处理。浮层的遮挡不改变普通布局，打开浮层不触发页面重排，也不改变底层内容的几何。

### 8.1 表面与绘制

适配层按运行时给出的 `effective_order` 顺序绘制浮层项（`paint_overlay_layer`）。模态条目前的 `scrim` 为真时先绘制全视口 `color.bg.scrim`，透明度随该项的过渡进度变化；内容按定位结果绝对定位到窗口坐标，不被普通祖先裁剪。表面外观走 `elevation::resolve` 的配对背景、边框、圆角与外阴影：`Popup`/`Tooltip`/`Toast` 用 overlay 等级，`Modal` 用 modal 等级；Popup、Modal 与 Toast 的圆角为 `radius.5`（基础主题 12dp），Tooltip 为 `radius.3`（6dp）；Popup、Modal 与 Toast 的表面内边距为 `space.4`（12dp），Tooltip 为 `space.3`（8dp）。Tooltip 文本按 caption 在 320dp 最大宽度内换行；Toast 消息按 body 完整换行、不使用省略号，表面最大宽度 420dp。

Popup 与 Modal 的内容场景直接来自运行时：内容 laid 树、状态层叠画、文本项、图标、图像、文本输入、滚动条与内容内焦点环都按与基础树同一管线生成，裁剪为内容自身有效裁剪与内容内矩形；滚动条在内容与文字之上绘制，然后绘制内容内焦点环。浮层过渡进度来自过渡运行时并作用于整个 wrapper 的透明度与向下位移（最多 4dp），Toast 的进入/退场位移最多 8dp；减少动态效果或槽位用尽时进度立即到达终值。Closing 期间的条目仍按该项进度绘制，但运行时不把命中或输入交给它。

### 8.2 Toast 宿主布局

存在 `ToastHost` 时运行时维护一个保留键 `toast` 的区域条目，矩形取视口安全区，层为 Toast、不可交互、作为所有 Toast 项的父键；每个可见 Toast 镜像为子条目 `toast-item:<id>`，矩形取本帧堆叠布局结果，可交互性取该条规格的 `is_interactive` 且当前无模态（模态打开时可交互 Toast 已由模型暂缓，信息型条目的可交互性为 false）。离开可见堆叠的 Toast 项立即以 Programmatic 移除并把焦点作用域归还；Closing 条目保留上一帧矩形用于退场绘制，直到模型移除。

`layout_toast_stack` 以安全区右下角为锚角：最新一条最靠近锚角，较早的依次向上，视觉自上而下为最早到最新（与焦点顺序一致）；宽度取 Hug 并受 `TOAST_MAX_WIDTH_DP`（420dp）与安全区宽度约束，高度受安全区约束，相邻间距 `TOAST_STACK_GAP_DP`（4dp）；可用高度装不下时从最新一条起只放置能放下的条目，减少可见条数而不越出安全区。动作按钮命中矩形位于表面内左下、尺寸 64×28dp，关闭按钮位于右上、24dp 方形，命中区与绘制使用同一内边距 12dp；`toast_hit` 先判关闭按钮，再判动作按钮，最后判表面。表面上的指针悬停暂停计时，按钮命中区内的按下/释放与移动按上一节处理。

## 9. 无障碍

触发者通过语义树暴露展开状态与它控制的浮层关系，运行时语义构建统一注入这些属性：`Popup` 触发者子树里首个支持 `expanded` 的角色（`Button`/`ComboBox`/`Menu`/`ListBox`）写入 `states.expanded`，取值是节点 `open` 为真且内容未隐藏；内容关闭时隐藏的内容子树使 `expanded` 为假。`controls` 在内容根产生可承载关系的非静态文本语义节点时自动指向该节点（`Menu` 的 `FocusScope` `semantic_id("menu")`、`Select` 的 `Role::ListBox` 因此得到关系；纯静态文本内容或无标记容器省略该关系），内容隐藏时关系目标不存在，因此也不挂接。`Select` 触发控件以 `Role::ComboBox` 暴露 `expanded`/`required`/`read_only`/`disabled`/`invalid` 与当前值，展开时另写 `controls("listbox")`（关闭的列表不在语义树中，关闭时不挂悬空关系）；`Menu`/`Popover` 触发者同样由 `emit_popup` 自动注入 `expanded`/`controls`。触发者子树里未消费的 `expanded` 待写值不泄漏到内容或后续兄弟节点。

模态的语义范围仅限模态子树，关闭后恢复。`Modal` 合成 `Role::Dialog` 节点（名称取标题、描述取可选 `description`、`states.modal = true`、动作 `Dismiss`），`Dismiss` 动作经运行时 `OverlayWiring::dismiss_scope` 走与 Esc 相同的关闭路径；`Popup` 内容中的 `Menu`/`ListBox` 等由内容内 `FocusScope`/`Pressable` 的语义角色产生。模态打开时后台节点不可达，语义动作被拒绝；非语义可见的模态整节点隐藏，非语义可见的 Popup 只隐藏内容子树而保留触发者。

焦点移动与语义焦点保持同步：视觉焦点在菜单项或模态内容上时，语义快照的焦点也在对应节点上；浮层内容里的 `Pressable`/`FocusScope`/文本输入/滚动区域记录经 `OverlayOrigin` 从 `overlay:<key>/…` 映射到元素身份路径（Popup 内容子项下标 1、Modal 为 0，嵌套按最长声明键匹配），窗口几何由宿主表面矩形、表面内边距与内容 laid 盒合成并按有效裁剪裁掉；`ViewGeometry::overlays()` 报告宿主条目、Toast 条目与已定位浮层内容的元素几何，`ViewGeometry::nodes` 不包含内容内通用 Box 与布局节点。

Tooltip 不建独立可聚焦节点，文本并入触发者子树首个语义节点的 description（已有描述以 `；` 合并）。Toast 的公告以 Window 根下的 `Role::Text` 节点进入语义树，稳定 id 为 `window/live-announcement-{id}`（与作者显式 id 冲突时追加序号）：名称是公告文本，`states.live` 由语气决定（`Info`/`Success`/`Warning` 为 `Polite`，`Danger` 为 `Assertive`），空或纯空白以及 `Live::Off` 的公告跳过；运行时消费公告后保留最近一批公告作为 live 节点，空帧不删除已有 live 节点，新公告到达才替换。可交互 Toast 的动作与关闭按钮合成 Window 根下的 `Role::Button` 节点（稳定 id `window/toast-action-{id}` 与 `window/toast-close-{id}`，名称分别为动作标签与「关闭通知」，动作 `Invoke`/`Focus`，bounds 取 Toast 条目内按钮命中矩形），焦点落在按钮上时报告对应节点的 `focused` 状态；Toast 自身没有独立的文本容器节点。

浮层内容内未选中的 `Adaptive` 方案、被模态遮挡的浮层、关闭与退场中的浮层内容不进入语义树；语义可见性由运行时接口 `overlay_visibility()` 按宿主有效顺序给出的 `OverlayVisibility { key, parent, modal, semantic_visible, can_receive_input, state }` 决定，入口见 §13.7。

真实平台的 UIA/AccessKit 读回、Narrator 与中文输入法的核验属于 [accessibility.md](accessibility.md) 的人工范围，过程记录见 [2026-12-27-a11y-gate.md](../../notes/2026-12-27/2026-12-27-a11y-gate.md) 与 [2026-12-27-uia-overlay.md](../../notes/2026-12-27/2026-12-27-uia-overlay.md)；自动语义快照与 AccessKit 映射由 `uia_overlay.rs`、`semantics_runtime` 单测与 `fixtures_runtime.rs` 覆盖。

## 10. 不变量

- 浮层始终位于窗口级宿主，不被普通祖先裁剪；定位使用视口安全区，锚点矩形与命中测试同源。
- 浮层出现不触发布局树重排，不改变普通内容几何；内容超出安全区时以 `max_size` 限宽限高并由内部滚动承担。
- 有效层级由层值、打开顺序与父链决定，页面不提供 z 数字；子浮层总在父链之上，Closing 条目保留到 `finish_close`。
- 模态打开时背景的指针、键盘与无障碍语义同时失效，只有最上层模态的子树可达；关闭后焦点可预测地归还 `opener` 或按焦点模型回退。
- 打开与关闭是显式生命周期：Closing 不接受交互，退场结束后从宿主移除；中断退场重新打开不产生重复实例、监听器或定时器。
- 一个打开周期最多产生一个 `DismissIntent` 与一个关闭消息；原因取六个 `DismissReason` 之一；打开消息只由页面或组件在触发者激活时发出。
- 内容内节点只在浮层 live 时注册、解析、命中与绘制；内容内滚动、焦点陷阱、滚入与几何使用与基础树相同的协议。
- Toast 可见堆叠不超过 3 条、等待队列不超过 16 条、模态暂缓区不超过 3 条；等待、暂缓与暂停期间不计时；同一 Toast 只在首次进入可见时播报一次；每条以唯一原因结束，动作只触发一次。

## 11. 测试与守卫

平台无关模型由纯 CPU 测试覆盖：`gelv/ui/tests/overlays_position.rs` 验证四边三对齐、翻转、交叉轴平移、面积最大兜底与并列取先、限宽限高、锚点视口外、非有限与负输入净化、空安全区、分数 dp 与主题 token（`space.5`/`space.2`/`layer.*`）以及闭集默认值；`overlays_host.rs` 覆盖有效顺序与父链、模态/ inert / 输入链、嵌套模态、Toast 独立、生命周期与校验错误、全部 `DismissReason` 的唯一意图、防误触与锚点切换、锚点丢失/重定位/`set_interactive`、焦点联动与嵌套 Esc、Tooltip 状态机；`overlays_toast.rs` 覆盖可见 3、等待 16、溢出丢最早等待、模态暂缓与优先恢复、4s/8s 时长、暂停与恢复、减少动态效果、Closing/动作一次/关闭/清理、Announce 一次与语气到 live 的映射、`next_deadline`；`overlays_elements.rs` 覆盖四个原语的转换、静态诊断与共享 `ToastHostState` 的投递和清理。

真实窗口测试覆盖接线与绘制：`overlays_wiring.rs` 覆盖打开/测量/外部点击/防误触/Modal 遮罩与焦点/工具提示时间/Toast；`overlays_wiring_reduced.rs` 覆盖减少动态效果的立即完成；`overlays_wiring_content.rs`、`_content_text.rs`、`_content_media.rs`、`_content_toast.rs`、`_content_toast_visual.rs`、`_content_gaps.rs`、`_content_nested.rs` 覆盖内容 Pressable/文本输入/图标/图像/内容 ScrollArea/内容分栏、Modal 初始焦点与 Tab 陷阱、嵌套浮层锚点与层序及连带关闭、Toast 按钮焦点/暂停/状态层/焦点环、首帧挂载与内容几何；`uia_overlay.rs` 与 `fixtures_runtime.rs` 覆盖浮层语义可见性、Modal 隐藏、Tooltip 描述、公告与 Toast 按钮。

公开面与文档由守卫固定：`gelv/ui/tests/api_surface.rs` 固定 `overlays` 的公开项清单、根重导出与私有节点边界；`gelv/ui/tests/compile_fail.rs` 含公开调用形状的 pass 样例 `pass_overlays_public_api.rs` 与私有节点导入失败的 fail 样例 `fail_overlays_private_node.rs`；`scripts/dev/check-docs.ps1` 交叉核对设计文档中的 106 个 token key、`gelv_ui`/`gelv_components` 根导出、26 个内核组件标题，以及设计文档、入口、教程与过程记录中的本地链接、三个索引的覆盖和入口链接。

## 12. 相关文档

- 焦点规则：[focus-keyboard.md](focus-keyboard.md)
- 外观抬升：[elevation.md](elevation.md)
- 表面颜色：[color-surfaces.md](color-surfaces.md)
- 进入/退出动效：[motion.md](motion.md)
- 具体组件行为：[kernel-components.md](kernel-components.md)

## 13. 公开原语 API

平台无关模型与公开原语位于 `gelv_ui::overlays`；共享闭集类型与四个原语从 crate 根重导出（`DismissReason`、`OverlaySide`、`OverlayAlign`、`OverlayPlacement`、`Popup`、`Modal`、`Tooltip`、`ToastHost`、`ToastHostState`、`ToastSpec`、`ToastTone`、`ToastId`、`ToastEndReason`）。`gelv_components` 只重导出共享类型（`DismissReason`、`OverlayPlacement`、`OverlaySide`、`OverlayAlign`、`ToastEndReason`、`ToastId`、`ToastHostState`、`ToastTone`），`ToastHost`/`Tooltip`/`Popup`/`Modal` 等与组件同名的类型由页面经 `gelv_ui` 使用。模型实现与测试在 `gelv/ui/src/overlays.rs` 与 `gelv/ui/tests/overlays_*.rs`，运行时接线在 `overlays_wiring.rs`、`runtime.rs`、`adapter/overlays.rs` 与 `gelv/ui/tests/overlays_wiring*.rs`。

### 13.1 共享类型与定位值

- `DismissReason`（`#[non_exhaustive]`）：`Escape`、`OutsidePress`、`TriggerActivated`、`AnchorLost`、`CloseButton`、`Programmatic`；`ALL` 按此顺序给出六个值，`as_str` 给出 `escape`/`outside-press`/`trigger-activated`/`anchor-lost`/`close-button`/`programmatic`，并实现 `Display`。
- `OverlaySide`（`#[non_exhaustive]`）：`Top`、`Bottom`、`Left`、`Right`；`ALL`、`opposite`、`as_str`、`is_vertical` 与 `Display`。`OverlayAlign`（`#[non_exhaustive]`）：`Start`、`Center`、`End`；`ALL`、`as_str` 与 `Display`。
- `OverlayPlacement`：私有字段；`new(side, align)`、`side()`、`align()`；`Default` 为 Bottom/Start，`Display` 输出 `side/align`。
- `OverlayInsets`：公开字段 `top`、`right`、`bottom`、`left`；`new`、`all`、`from_theme`、`sanitized`；`Default` 为全 0。
- `PositionRequest`：公开字段 `anchor: Rect`、`overlay: Size`、`viewport: Size`、`insets: OverlayInsets`、`gap: f64`、`placement: OverlayPlacement`；`new(anchor, overlay, viewport)` 给出零边距、零间距与 Bottom/Start；`.insets()`、`.gap()`、`.placement()`、`.with_theme(&Theme)`、`.place()`。`PositionResult`：公开字段 `rect`、`side`、`align`、`flipped`、`shifted`、`max_size`、`visible_area`。`place_overlay(&PositionRequest) -> PositionResult` 是纯函数，算法与净化规则见 §4。
- `OverlayLayer`（`#[non_exhaustive]`）：`Base`、`Popover`、`Modal`、`Toast`；`ALL`、`as_str`、`default_value`、`Display`。`LayerValues`：私有字段；`DEFAULT`（0/100/200/300）、`new`、`from_theme`、`value(layer)` 与 `base()`/`popover()`/`modal()`/`toast()` getter；`Default`。
- `OverlayKey`：私有字段；`new`、`as_str`、`Display`、`From<&str>`、`From<String>`、`AsRef<str>`，可按值比较/排序/哈希。`OverlayState`（`#[non_exhaustive]`）：`Closed`、`Opening`、`Open`、`Closing`；`as_str`、`Display`。`OpenTrigger`：`Programmatic`（缺省）、`Keyboard`、`Pointer { press_sequence: u64 }`。
- `DismissIntent`：公开字段 `overlay: OverlayKey`、`reason: DismissReason`。`OverlayInfo`：公开字段 `key`、`layer`、`parent`、`state`、`order`、`effective_layer`、`anchor`、`position`、`open_trigger`、`dismiss_reason`、`modal`、`interactive`、`focus_scope`、`dismiss_on_escape`、`dismiss_on_outside_press`、`close_on_anchor_lost`、`semantic_visible`、`can_receive_input`。

### 13.2 定位

`PositionRequest` 的公开字段、`new`、链式设置与 `place` 见 §13.1；`OverlayInsets::from_theme` 与 `PositionRequest::with_theme` 从已预热主题快照读出 `space.5`（16dp）安全边距与 `space.2`（4dp）间距；系统安全区由调用方并入 `insets`（dp）。安全区由 `safe_area` 计算：视口尺寸净化为非负有限值，四边边距先净化为非负再依次夹到剩余空间；边距之和超过视口时安全区退化为空的零宽或零高区域。候选顺序与胜出规则、并列取先者、最终矩形与安全区求交、零尺寸候选原点保留、无交集时的零尺寸安全区原点矩形、`max_size` 与 `visible_area`、`shifted` 的判定和输入净化都在 §4 描述。单位是 dp，DPI 与缩放不进入算法。

### 13.3 层级与宿主

`OverlayFocusPolicy`：私有字段；`new()` 给出无自定作用域、`trap=false`、`move_focus=true`、无 opener/initial；`.scope()`、`.parent_scope()`、`.trap()`、`.opener()`、`.initial()`、`.move_focus()` 与 getter `scope_id`、`parent_scope_id`、`is_trap`、`opener_id`、`initial_id`、`moves_focus`、`scope_for(&key)`（缺省 `overlay:<key>`）。

`OverlayOptions`：`new(layer)` 的缺省值按层给定——`Modal` 层为模态且 `trap=true`、其余关闭策略取通用缺省（运行时对没有锚点的 Modal 把 `close_on_anchor_lost` 设为假）；`Toast` 层为 `move_focus=false` 且 `dismiss_on_escape`/`dismiss_on_outside_press`/`close_on_anchor_lost` 为假；其余层为非模态、`trap=false`、`move_focus=true`、`interactive=true`、三项关闭策略为真。`popover()`、`modal()`、`toast()`、`tooltip()` 分别给出对应缺省（`tooltip()` 为 Popover 层、不可交互、不响应外部点击、锚点丢失关闭、`move_focus=false`，Esc 仍留在策略中但运行时由显示模型处理）。链式方法 `.parent()`、`.interactive()`、`.dismiss_on_escape()`、`.dismiss_on_outside_press()`、`.close_on_anchor_lost()`、`.focus()` 与 getter `layer`、`parent_key`、`is_modal`、`is_interactive`、`dismisses_on_escape`、`dismisses_on_outside_press`、`closes_on_anchor_lost`、`focus_policy`。模态性由层决定；`open` 校验模态性与层、模态性与 `focus.trap` 的一致性，错误文本见 §6.1。

`OverlayHost::new(LayerValues)` 创建空宿主，`layers()` 返回当前层值。变更方法：`open(key, options, anchor, position, trigger) -> Result<bool, UiError>`、`show(&key, &mut FocusModel) -> bool`、`request_dismiss(&key, reason, &mut FocusModel) -> Option<DismissIntent>`、`request_dismiss_for_scope(&scope, reason, &mut FocusModel) -> Option<DismissIntent>`、`close_descendants(&key, &mut FocusModel) -> Vec<DismissIntent>`、`finish_close(&key) -> bool`、`outside_press(point, press_sequence, &mut FocusModel) -> Option<DismissIntent>`、`anchor_lost(&key, &mut FocusModel) -> Option<DismissIntent>`、`reposition(&key, anchor, position) -> bool`、`set_interactive(&key, bool) -> bool`。查询：`state`、`info`、`effective_order`、`topmost`、`topmost_modal`、`background_inert`、`chain`、`descendants`、`semantic_visible`、`accessible`、`inert_overlays`、`can_receive_input`、`interactive_overlays`、`pointer_target`、`scope_for`、`key_for_scope`。

排序与可见性规则：有效层值是自身层值与父链层值的最大值，`effective_order` 按 `(有效层值, 打开顺序)` 升序并包含 Opening/Closing；`effective_order` 的末项是 `topmost`，最高 Open 模态是 `topmost_modal`，存在 Open 模态时 `background_inert` 为真。语义可见要求状态为 Open 且满足以下之一：没有打开模态；位于最上层 Open 模态子树；或条目是 Toast 层的非交互条目。输入资格要求状态为 Open、`interactive` 为真、语义可见；Toast 条目满足这三项即可接收输入，其余条目的可接收性要求它位于最上层可输入非 Toast 浮层及其祖先链上。`inert_overlays` 按有效顺序列出所有不满足语义可见的条目；`interactive_overlays` 列出所有可接收输入的条目；`pointer_target(point)` 在可接收输入的条目中按有效顺序自上而下取第一个矩形包含该点的条目，Closing/Opening、不可交互或不可接收输入的条目不会被命中。

生命周期与关闭语义：`open` 的校验、幂等与中断重开见 §6.1；`show` 仅对 Opening 生效并建立焦点作用域，作用域的 `trap`、`opener`、`initial`、父作用域与 `dismiss_on_escape` 来自选项；`request_dismiss` 仅对 Opening/Open 生效并按原因过滤策略，每个打开周期只返回一个意图，随后进入 Closing 并 `close_scope`；`close_descendants` 对全部后代按有效顺序自上而下以 Programmatic 请求关闭，已 Closing 的条目不产生意图；`finish_close` 仅移除 Closing；`reposition` 不改变状态、顺序、焦点与策略；`set_interactive` 只改输入开关；`anchor_lost` 只对具备锚点、处于 Opening/Open 且策略允许的条目请求 AnchorLost；`outside_press` 的规则见 §6.3。

焦点联动：模态策略以 `trap(true)` 加 `opener`/`initial` 经 `FocusModel::open_scope` 进入陷阱；`move_focus(true)` 的非模态策略同样进入内部，`move_focus(false)` 只经 `register_scope` 登记不移动焦点；Tooltip 不设 opener。`KeyDispatcher` 为 Esc 与非模态 Tab 离开产生 `KeyCommand::DismissOverlay { scope }`，运行时把 Esc 映射为 Escape、Tab 离开映射为 Programmatic；`request_dismiss_for_scope` 按当前焦点所在的最近浮层作用域解析目标，嵌套浮层先关内层再关外层。

### 13.4 Tooltip 显示模型

`TOOLTIP_SHOW_DELAY` 为 400ms（`Duration::from_millis(400)`）。`TooltipPhase` 为 `Hidden`、`Pending`、`Visible`。`TooltipState::new()`、`with_delay(Duration)`、`delay()`、`phase()`、`is_pending()`、`is_visible()`、`next_deadline()`、`hover_enter(now)`（进入 Pending，截止为 `now + delay`，重复进入不重置）、`hover_leave()`、`focus_enter()`（立即 Visible，延迟中途进入也取消截止）、`focus_leave()`、`escape()`、`anchor_lost()`（均立即 Hidden）、`tick(now)`（返回当前阶段，Pending 到点转 Visible）。模型不读时钟、不创建定时器；时间来自调用方传入的单调时刻。

同一时间最多一条 Tooltip 由运行时协调：运行时保存单一的悬停键与焦点键，`hovered_tooltip_at` 根据当前指针点与触发者锚点选出键，有模态时只识别指针落在可交互浮层内容或 Toast 表面上的触发者；Tooltip 不可见时立即以 Programmatic 移除宿主条目，不进入 Closing；显示通过 `open_requests` 与 `complete_open` 走 `OverlayEnter`。

### 13.5 Toast 宿主模型

- 语气与动作：`ToastTone`（`#[non_exhaustive]`）为 `Info`、`Success`、`Warning`、`Danger`，`ALL` 按此顺序，`as_str` 与 `Display`，`live()` 给出 `Polite`（前三个）或 `Assertive`（`Danger`）。`ToastAction<M>` 有 `new(label, message)`、`label()`、`message()`。`ToastSpec<M>` 有 `new(tone, message)`、`info`/`success`/`warning`/`danger(message)`、`.action(label, message)`（单槽位，后设覆盖先设）、`.dismissible(bool)`（默认 false）与 getter `tone`、`message`、`action_spec`、`action_label`、`is_dismissible`、`is_interactive`（带动作或关闭按钮）。`IntoToastSpec<M>` 提供 `into_toast_spec(self) -> ToastSpec<M>`，`ToastSpec` 是恒等实现。
- 投递句柄：`ToastHostState<M>`（`Clone`、`Default`、`Debug`，内部用 `Rc<RefCell<…>>` 共享窗口队列，因此不跨线程）提供 `new()`、`push(impl IntoToastSpec<M>)`、`clear()`；`push` 与 `clear` 只按调用顺序入队，由宿主在下一次 `tick` 消费；有等待操作时 `next_deadline` 返回当前时刻（`last_now`）。重复文案是各自独立的 Toast；页面不指定位置、层级、时长或优先级。`clear` 移除全部条目：已处于 Closing 的按原原因，其余按 `HostCleared`，不播报、不触发动作，随后投递的条目正常处理。
- 配置：`ToastHostConfig` 为 `Copy`，常量 `DEFAULT_TIMEOUT = 4s`、`ACTION_TIMEOUT = 8s`、`DEFAULT_EXIT = 90ms`（`motion.duration.fast`），字段 `default_timeout`、`action_timeout`、`exit`、`reduced_motion`；`new()` 给出 4s/8s/90ms 且未开启减少动态效果；`with_default_timeout`、`with_action_timeout`、`with_exit_duration`、`with_reduced_motion` 与 getter `default_timeout`、`action_timeout`、`exit_duration`、`is_reduced_motion`、`effective_exit`（减少动态效果时为 0，否则为配置退场时长）。只有动作把时长延长到 8s，只有关闭按钮不延长。无动作 Toast 使用 4s，带动作 Toast 使用 8s。
- 状态：`ToastStatus`（`#[non_exhaustive]`）为 `Waiting`、`Deferred`、`Visible`、`Closing`，带 `as_str`/`Display`。`ToastInfo` 的公开字段为 `id`、`tone`、`message`、`action_label`、`dismissible`、`status`、`remaining`、`paused`、`announced`、`interactive`；`remaining` 对 Waiting 是完整时长、对 Deferred 是保持不变的剩余时长、对 Closing 是 0。`ToastHostEvent<M>` 为 `Announce { id, tone, live, message }`、`Action { id, message }`、`Removed { id, reason }`。
- 宿主模型：`ToastHostModel<M: Clone>::new(state, config)` 提供 `tick(now) -> Vec<ToastHostEvent<M>>`、`next_deadline()`、`set_hovered(id, bool) -> bool`、`set_focused(id, bool) -> bool`、`set_window_active(bool)`、`set_modal_open(bool) -> Vec<ToastHostEvent<M>>`、`activate_action(id)`、`dismiss(id)`；查询 `visible_ids()`（到达顺序，最早到最新）、`waiting_ids()`、`deferred_ids()`、`closing_ids()`、`toast(id) -> Option<ToastInfo>`、`is_paused(id)`、`config()`、`is_modal_open()`。常量 `TOAST_MAX_VISIBLE = 3`、`TOAST_WAITING_CAPACITY = 16`、`TOAST_MAX_DEFERRED = 3`、`TOAST_CLOSE_LABEL = "关闭通知"`。
- 容量与显示规则：可见堆叠最多 3 条；等待队列 FIFO 最多 16 条，超过时在补位之后丢弃最早的等待项（以 `HostCleared` 移除，不播报、不触发动作）；模态暂缓区最多 3 条且不占 16 条等待容量。模态打开时，可见的可交互 Toast 退出可见堆叠、保持剩余时长不变并按到达顺序进入暂缓区（不产生事件、不触发动作），空出的名额只补入无动作且无关闭按钮的信息型等待项，交互式等待项被跳过但不阻塞后面的信息型且保持相对顺序；模态全关后暂缓项优先于等待队列恢复显示（不重播），再按到达顺序补入等待项。可见条目在悬停、焦点或窗口失活时暂停，全部解除后从剩余时长继续；等待、暂缓与暂停期间不计时。动作激活只发一次 `Action` 并以 `ActionTriggered` 结束（同一返回里退场为 0 时直接带 `Removed`，不另发用户关闭事件）；`dismiss` 只关闭 Visible 条目并以 `Dismissed` 结束，不触发动作；等待/暂缓不可关闭，模态期间信息型条目可继续计时。减少动态效果只把 `effective_exit` 置 0，不改计时与暂停规则。每条 Toast 只在首次进入可见堆叠时发一次 `Announce`，等待、暂缓、重新显示、丢弃与移除都不播报；`Announce.live` 由 `tone` 唯一决定。
- 事件顺序：同一 `tick` 内先处理上一 tick 已处于 Closing 的条目（退场到点则 `Removed`）→ 处理可见且未暂停条目的超时（进入 Closing；退场为 0 时同 tick `Removed`）→ 按调用顺序消费投递句柄的 `Push`/`Clear` 操作 → 补位（暂缓项优先，再等待队列里第一个当前可显示的条目；首次进入可见发 `Announce`，多条按到达顺序）→ 等待队列超过 16 条时丢弃最早等待项。`activate_action`、`dismiss` 与 `set_modal_open` 结束后立即补位；`set_modal_open` 状态未变时返回空事件。`next_deadline` 取可见未暂停条目的超时、Closing 条目的退场剩余与待处理投递操作（返回当前时刻）中的最早者。时间只在 `tick(now)` 推进，模型不读系统时钟、不创建线程或定时器；线程外调用 `set_hovered`/`set_focused` 只对 Visible 条目生效。
- 运行时顺序：适配层每帧先推进浮层与 Toast 的 tick（含模态状态同步与过渡推进），再按需要调用悬停、焦点、窗口激活、模态与投递相关方法；`next_deadline` 与过渡、Tooltip 截止一起参与帧调度。Toast 层的事件映射见 §13.7：`Announce` 进入公告队列，`Action` 发送动作消息，`Removed` 调用 `on_remove(id, reason)` 映射。

### 13.6 公开原语

| 原语 | 构造与链式调用 | 节点 kind / children | 静态诊断 | 组件映射 |
| --- | --- | --- | --- | --- |
| `Popup<M>` | `Popup::new(trigger)` + `.open(bool)`（默认 false）、`.content(impl Into<Element<M>>)`（必填）、`.placement(OverlayPlacement)`（默认 Bottom/Start）、`.dismiss_on_outside_press(bool)`（默认 true）、`.focus_content(bool)`（默认 false）、`.on_open_change(impl Fn(bool) -> M + 'static)`、`.on_dismiss(impl Fn(DismissReason) -> M + 'static)` | `"popup"` / [trigger, content?] | 缺 content：「Popup 缺少内容」 | Popover 一一对应；Popover 的内容根包一层 `FocusScope(Role::Pane)`；Menu/Select 用 `focus_content(true)`，激活、roving 与 typeahead 由组件内容节点负责 |
| `Modal<M>` | `Modal::new(title, content)` + `.open(bool)`（默认 false）、`.description(impl Into<String>)`、`.show_close_button(bool)`（默认 false）、`.dismiss_on_escape(bool)`（默认 true）、`.dismiss_on_outside_press(bool)`（默认 true）、`.on_open_change(...)`、`.on_dismiss(...)` | `"modal"` / [content] | 空或纯空白标题：「Modal 标题不能为空（可访问名称来源）」 | Dialog：title 为可见标题兼可访问名称；description、可缺省的 body/actions 合成 content；关闭按钮名称「关闭」由组件渲染；初始焦点取内容 lowering 顺序首个可交互项（actions 顺序决定、破坏性动作放最后；关闭按钮显示时位于标题行而先取得初始焦点），也可由 `OverlayFocusPolicy::initial` 指定 |
| `Tooltip<M>` | `Tooltip::new(trigger, text)` | `"tooltip"` / [trigger] | 空或纯空白文本：「Tooltip 提示文本不能为空」 | 组件 Tooltip 是同一原语的组件壳；可见性瞬态由 `TooltipState` 驱动；文本作为触发者 description，不抢焦点、不可交互、不进入焦点顺序 |
| `ToastHost<M>` | `ToastHost::new(state)` + `.on_remove(impl Fn(ToastId, ToastEndReason) -> M + 'static)` | `"toast-host"` / 无 | 无 | 组件 ToastHost 是同一原语的包装；`Toast<M>` 经 `IntoToastSpec<M>` 转为 `ToastSpec<M>` 投递，`Toast::validate()` 对空消息与空动作标签给出可读错误；Removed 事件映射 `on_remove` 消息，Action 事件直接发动作消息，Announce 映射 live region 子节点 |

- 四个原语对任意 `M: Clone + 'static` 实现 `From<...> for Element<M>`；节点类型保持 `pub(crate)`，运行时用 `element.node().as_any().downcast_ref::<PopupNode<M>>()` 等分派，节点字段与访问器只在 crate 内可读。
- 回调组合：打开只发 `on_open_change(true)`（`PopupNode::open_message`/`ModalNode::open_message`）；关闭请求由运行时凭 `DismissIntent` 调用节点的 `dismiss_message(reason)`——设了 `on_dismiss` 时只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`；原语不修改业务 `open`，父层持有它并在下一次渲染传回。
- 运行时的打开顺序：`open_requests` 逐键测量内容（`measure_overlay_content`/`measure_tooltip` 等）→ `position_for`（Popup 用 `place_overlay`，Modal 用 `center_in_safe_area`，Tooltip 用 Bottom/Center 的 `place_overlay`）→ `complete_open` 构造选项与焦点策略并调用 `open` 与 `show`，随后开始进场过渡。`show` 建立焦点作用域与无障碍同步点；内容布局与内容图像、滚动帧在同一 render 的补跑布局中挂载。锚点卸载调用 `anchor_lost`；滚动、resize、布局变化与 DPI 改变调用 `reposition`。

### 13.7 运行时接线：内容子树、焦点、嵌套与语义

- **内容子树 RuntimeHook**：`Popup` 与 `Modal` 的内容（必填；`Tooltip` 只有触发者）由运行时以与基础树同一份 `RuntimeHook` lowering，`target_prefix` 为 `overlay:<key>`：内容内交互目标与焦点键是 `focus:`/`pointer:` 加 `overlay:<key>/<内容内元素路径>`，内容内 `FocusScope` 作用域是 `scope:` 加同一路径，内容根焦点作用域 id 是 `overlay:<key>`（与 `OverlayFocusPolicy::scope_for` 一致）。内容树在基础树之外独立记录文本、图像、图标、文本输入、滚动、分栏与语义，按宿主层序绘制与命中；命中先按宿主 `effective_order` 自上而下在内容 laid 树内测试（内容内可拖拽 `SplitPane` 分隔条优先于窗格内容），再做模态与背景守卫与基础树命中。内容内支持的节点：`Box`、`Text`、布局原语（含 `Adaptive`、`Frame`、`SplitPane`）、`Pressable`、`FocusScope`、语义包装、`TextInput`、`ImageView`/`Image`、`IconGlyph`、`ScrollArea`、`VirtualList`（与基础树同一惰性实现、回收、滚入与集合语义）与嵌套浮层节点。`SplitPane` 在内容内以 `overlay:<key>/…` 身份键登记分隔条目标与焦点目标，窗格、分隔条与命中矩形按内容 laid 树求解后再按宿主表面矩形与 `space.4` 内边距平移为窗口坐标，键盘步进、拖拽、双击复位与 `on_resize`/`on_reset` 走与基础树同一 `SplitNode` 纯模型；内容内分隔条几何读回为 `<SplitPane 元素路径>#divider`（内容局部命中矩形）。
- **内容内交互与绘制**：`TextInput` 在内容内可聚焦、编辑、接收 IME、绘制光标与选区并把光标滚入可见；`ImageView` 解码、绘制并至多一次发出 `on_load`/`on_error`；`IconGlyph` 按 tone 矢量绘制并产生信息性语义记录；`ScrollArea` 的内容滚动帧换算到窗口坐标并入全局滚动运行时（滚轮、滚动条拖动、`on_scroll` 帧末入队、滚动条绘制），其窗口级焦点目标 `scroll:<handle>` 归属所在浮层或非 roving 组作用域并带最近可聚焦祖先，因此 Modal 陷阱的 Tab 循环包含它；注册顺序为内容 `Pressable` 先、文本输入后、滚动目标最后。焦点目标变化时 `ScrollRuntime::reveal_rect` 对浮层内容 laid 树内的目标（含内容内 `TextInput` 的光标）按同一最小必要滚入协议滚动所属内容滚动链；内容 `Adaptive` 只布局选中方案。内容内目标与媒体只在浮层内容 live（声明 `open=true` 或宿主 Opening/Open）时注册、解析、命中与绘制，Closing 不再交互，内容图像仍随宿主矩形绘制到宿主移除。宿主定位与内容图像、滚动帧挂载在同一渲染帧内完成：适配层在浮层宿主同步与打开后补跑一轮运行时布局并对账图像阶段，因此浮层打开首帧定位时内容图像（窗口坐标 Stage 项）、内容滚动帧、滚动条与焦点状态已挂载并绘制，图像像素在异步解码完成后出现。
- **Modal 与 Popup 的焦点和归还**：Modal 打开时 `trap=true`，`opener` 取触发者子树首个焦点目标（无触发者时回退为打开瞬间的当前焦点目标），`initial` 取内容 lowering 顺序最靠前的启用可聚焦目标（`Pressable` 与 `TextInput` 按 lowering 顺序比较；`FocusModel::open_scope` 的 `initial` 可以是打开作用域的直接成员，也可以是位于其内嵌套非模态作用域中的目标，按作用域祖先链判断归属）；内容含虚拟列表时 `initial` 优先取该列表当前活动项的行根目标，使 Select 的初始活动项为选中且启用项或首个启用项。Tab 与 Shift+Tab 在陷阱内循环（内容内 `ScrollArea` 的 `scroll:<handle>` 与可拖拽 `SplitPane` 分隔条目标同属浮层作用域并列入停靠点序列），Esc、关闭按钮、遮罩或外部点击（按策略）产生唯一关闭消息并经 `close_scope` 把焦点归还 `opener`（仍存在时）。Popup 的 `focus_content(true)`（Menu/Select）打开时把初始焦点移入内容（`trap=false`），含虚拟列表时同样优先取活动项行根目标；`focus_content(false)` 只登记作用域、不移动焦点。Tab 离开非模态浮层由 `KeyDispatcher` 产生 `DismissOverlay`，运行时以 Programmatic 发出唯一关闭请求并继续到窗口下一个 Tab 停靠点。焦点目标在每帧 `sync_focus` 中按 lowering 逻辑顺序调用 `FocusModel::reorder_targets`，虚拟列表回收重建或条件分支重挂后 Tab 顺序不漂移。触发器在 lowering 中以 `/c` 槽位参与焦点与语义（与 `TriggerActivated` 关闭同源）；打开请求只由触发者激活发 `on_open_change(true)`。
- **嵌套浮层**：浮层键是整棵元素树路径（嵌套如 `root/3/0/0`）；父内容里的嵌套浮层声明键由 `nested_overlay_keys` 换算，锚点取父内容局部矩形，再由适配层按父宿主窗口矩形与表面内边距（`space.4` = 12dp）递归换算为窗口坐标；子浮层以 `parent` 挂到父声明键，`effective_layer`/`effective_order` 使子浮层总在父链之上（绘制与命中同序）。父浮层关闭时先以 Programmatic 关闭全部后代（各自唯一关闭消息），再关父浮层；子浮层的外部点击只关闭子浮层并把焦点归还它在父内容里的触发者。嵌套内容自身由运行时 `RuntimeHook` 挂载，内容内按钮可点击、可键盘激活，焦点作用域为 `overlay:<嵌套键>`，opener 为父内容里的触发者。
- **Toast 交互**：每条可见且可交互的 Toast 把动作按钮（若有）与关闭按钮（`dismissible` 时）登记为 `FocusTarget`（焦点 id `toast-action:<id>` 与 `toast-close:<id>`，`Role::Button`、Tab 停靠点，名称分别为动作标签与「关闭通知」，追加在基础树与浮层内容目标之后）；焦点同步只处理可见条目，焦点在按钮上时设置该条的 `focused` 并暂停计时。键盘 Enter/Space 经 `KeyCommand::Activate` 进入同一激活入口；焦点在 Toast 按钮上按 Esc 以 `Dismissed` 关闭该条；指针在按钮命中区内按下显示 pressed，命中区内释放激活一次（动作消息先于 `Removed(ActionTriggered)`；关闭按 `Dismissed`），按钮外释放或拖出取消且回到按钮不恢复（需重新按下），窗口失焦与指针离开清除悬停与按下。按钮各持状态层，hover/pressed 权重按 `motion.duration.fast` + `standard` 过渡并驱动背景着色（非二值），焦点环即时；Toast 按钮没有禁用或加载态。可交互 Toast 在模态打开时被模型暂缓，信息型 Toast 仍显示并播报但不可交互；`toast` 区域条目不可交互，`toast-item:<id>` 的可交互性由规格与模态状态决定。
- **公告与语义**：`overlay_visibility() -> Vec<OverlayVisibility { key, parent, modal, semantic_visible, can_receive_input, state }>` 按宿主有效顺序给出可见性与输入资格，语义树据此隐藏浮层内容与后台 inert；`topmost_modal` 与 `background_inert` 定义模态范围。`ToastHostEvent::Announce` 进入 `overlay_announcements`，语义树构建每帧消费为 `Role::Text` + `states.live` 节点并保留最近一批（空帧不丢 live 节点）；`Action` 与 `Removed` 映射动作消息与 `on_remove` 消息。Tooltip 文本作为触发者 description 合并；未可见的 Modal 隐藏整个 Dialog 节点，未可见的 Popup 只隐藏内容子树；内容语义记录键 `overlay:<key>/…` 经 `OverlayOrigin` 映射为元素树 origin（内容子项下标 Popup=1、Modal=0，嵌套按最长声明键匹配），内容记录窗口几何由宿主表面矩形、表面内边距与内容 laid 盒合成并按有效裁剪裁掉。
- **几何读回与边界**：`ViewGeometry::overlays()` 以 `ViewOverlayGeometry { path, rect }` 报告宿主条目（Popup/Modal/Tooltip 的声明键，排除 `toast` 区域与 `toast-item:*`）、Toast 条目（可见与 Closing 的 `toast-item:<id>` 及其旧矩形）与已定位浮层内容的元素几何（元素树路径如 `/3/1/...`、`/3/0/...`；包含内容根、活动 `Pressable` 目标、活动作用域、活动 `TextInput`、内容图标、图像、文本、`ScrollArea` 视口与内容内 `SplitPane` 分隔条，仅宿主 Opening/Open/Closing 且已定位时出现）；`ViewGeometry::nodes` 不包含内容内通用 Box 与布局节点。`Popup` 触发者的 `expanded` 与 `controls` 关系由运行时语义构建注入：`expanded` 跟随 `open` 且内容未隐藏，`controls` 只在内容根产生非静态文本语义节点时设置，纯静态文本内容因此不产生 `controls` 关系；内容隐藏时省略关系。浮层键按元素树路径记录，打开期间内容子树形状改变会使声明键改变：旧键按声明移除关闭，新键重新打开，内部状态不跨键保留；组件保持节点结构稳定时键稳定。真实平台的 UIA/AccessKit 读回与 Narrator、中文输入法的核验记录在 [accessibility.md](accessibility.md) 与过程记录 [2026-12-27-a11y-gate.md](../../notes/2026-12-27/2026-12-27-a11y-gate.md)、[2026-12-27-uia-overlay.md](../../notes/2026-12-27/2026-12-27-uia-overlay.md)。