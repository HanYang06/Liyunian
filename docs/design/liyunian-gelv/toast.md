# Toast 宿主与队列

相关文档：[kernel-components.md](kernel-components.md) · [overlays.md](overlays.md) · [accessibility.md](accessibility.md) · [motion.md](motion.md) · [elevation.md](elevation.md) · [color-surfaces.md](color-surfaces.md) · [icon-set.md](icon-set.md) · [focus-keyboard.md](focus-keyboard.md)

## 1. 它是什么

Toast 是短暂通知系统级结果或背景消息的反馈组件。一个窗口的 Toast 宿主拥有位置、可见堆叠、等待队列、模态暂缓区、计时、live 播报与清理；Toast 表面只承载消息文本、可选的单个动作与可选的关闭按钮；设计上 tone 还决定一个装饰性状态图标，但当前实现未绘制（见 [docs/todo.md](../../todo.md) 的已知缺口）。页面向宿主投递通知，不把 Toast 放进普通布局，也不自行决定它的坐标、层级或时长。

Toast 不执行业务动作、不等待异步结果、不承载需要用户立即处理的持续错误。需要用户行动或确认的关键错误用 `Dialog` 或段落内的常驻提示承担，Toast 可以另作补充。富文本、多个动作、表单、输入控件、通知历史与操作系统通知都不属于 Toast。

## 2. 宿主、位置与层级

每个窗口的浮层宿主里有一个 Toast 区域，位于 `layer.toast`（300）层；表面、边界与阴影使用 `elevation.overlay` 的配对 token，不引入新的抬升等级。Toast 区域是浮层宿主的一部分，`ToastHost` 元素在基础布局里降为零尺寸出流占位，不占据流内空间、不参与内容尺寸或基线，不改变页面几何或滚动范围。

Toast 固定在视口的底部末端（bottom-end），由宿主统一选择，页面不能传入坐标。与视口边缘保持主题的安全区边距 `space.5`（16dp），堆叠相邻两条之间相距 `space.2`（4dp）。堆叠从锚角向远离锚角的方向增长：最新的一条最靠近底部锚角，较早的依次向上让位，因此自上而下的视觉阅读顺序是最早到最新；`ToastHostModel::visible_ids` 以最早到最新返回，焦点顺序与语义按钮顺序同样按此排列。`ViewGeometry::overlays()` 以 `toast-item:<id>` 报告可见与退场中 Toast 的堆叠矩形，`toast` 区域与交互镜像条目不重复报告。

Toast 表面使用 `elevation.overlay` 的配对表面、边界与阴影，背景取该抬升的表面色（`color.bg.overlay`），圆角 12dp，内边距 `space.4`（12dp）。消息使用 `Text::body`，按 `TextWrap::Word` 完整换行、不省略；动作标签使用 `Text::label`，位于条目内左下角 `64×28dp` 的命中矩形中（内边距内、距底 `space.4`、左侧距 `space.4`）；关闭按钮位于右上角 `24×24dp` 的命中矩形中（内边距内），字形是文字「×」。动作与关闭按钮的状态层与焦点环由适配层按统一口径绘制：状态层使用中性表面（`color.bg.overlay` 上加共享状态层）与 `color.text.primary`，焦点环取 `color.focus.ring`、宽 `border.2`、间隙 `space.1`、圆角 `radius.2`，在窗口级叠加绘制。

同一条 Toast 的宽度随内容 Hug，最小宽度为内边距两侧加 `48dp` 的最小文本宽，最大宽度是宿主策略的 420dp，并受视口安全区宽度约束；带关闭按钮时文本可用宽度再让出关闭按钮的 `24+4dp`。消息完整换行，不省略号截断；长度增加时高度增长，带动作时高度再加上动作行 `28+4dp`；单条高度受安全区约束。可见上限是 3 条；可用高度装不下三条时，堆叠布局从最新的一条向较早条目放置，只放置可用高度内能放下的条目：放不下的较早条目不出视口、不绘制、不命中、不进入语义与按钮，但仍留在可见集合中按可见条目计时，不回流到等待队列；窗口恢复后它们重新参与布局，直到因超时或其它原因结束。

Toast 不是模态：没有遮罩，不让背景 inert，不做焦点陷阱，出现时不抢焦点、不移动当前焦点。可交互 Toast 的条目表面与按钮接收指针，信息型 Toast（无动作且无关闭按钮）不建立可接收输入的浮层条目，指针事件不被其表面消费；所有 Toast 都不拦截表面之外的点击与滚动。进入、退场与移除沿用浮层的生命周期：进入 `Closing` 后立即退出可见集合，焦点目标与语义按钮同时移除，不再接受指针与键盘交互；退场的表面继续绘制到退场结束，随后从宿主与浮层条目移除（公告节点按播报规则保留到下一批公告到达），结束的 Toast 不能再被重新打开。不同窗口各有独立的宿主、队列、堆叠、计时与 live region。

## 3. 内容、公开类型与 API 语义

一条 Toast 的请求只有这些内容：必填的消息文本（纯文本）、四种语义 tone 之一的 info、success、warning、danger、可选的单个动作（可见标签与一个语义动作事件）、可选的关闭按钮。消息只有一段文本，不拆成标题与正文；没有任意内容槽、链接、图片或第二个动作。状态图标由 tone 唯一决定，取自图标集：info、success、warning、danger 分别用对应状态图标，作为装饰性图标展示；当前实现只绘制表面、消息、动作与关闭按钮，状态图标尚未绘制（见 [docs/todo.md](../../todo.md) 的已知缺口）；tone 同时唯一决定播报等级（info/success/warning 为 polite，danger 为 assertive）。

宿主为每条 Toast 分配身份并拥有生命周期；调用方不能指定任意时长，也不能指定位置与层级。宿主向应用报告两类事件：动作被触发（只触发一次，随后该 Toast 结束），以及该 Toast 结束时带原因的移除通知（`Timeout`/`Dismissed`/`ActionTriggered`/`HostCleared`）。关闭按钮是否存在属于请求的一部分；没有关闭按钮的 Toast 也能因超时或宿主清理结束。Toast 的内容不做原地更新，消息变化就是一条新 Toast；重复投递同一文案是各自独立的 Toast，宿主不自动合并或去重。

公开类型与常量：

- `Toast<M>`（`M: Clone + 'static`）：`Toast::info/success/warning/danger(message)` 构造纯文本通知，`.action(label, message)` 设置单个动作（单槽位，后设覆盖先设），`.dismissible(bool)` 设置是否带关闭按钮（默认 false），`.validate() -> Result<(), UiError>` 校验消息与动作标签；`Toast<M>` 实现本地 `IntoToastSpec<M>`，可转成 `ToastSpec<M>` 投递给 `ToastHostState::push`。`Toast` 不是元素节点，`Element::validate()` 不检查其内容；空消息或空动作标签只有经 `Toast::validate()` 才得到静态诊断：空或仅空白消息为 `Toast 消息不能为空`，空或仅空白动作标签为 `Toast 动作标签不能为空（可访问名称来源）`。
- `ToastSpec<M>`：`ToastSpec::new(tone, message)`、`info/success/warning/danger(message)`、`.action(label, message)`（单槽位后设覆盖）、`.dismissible(bool)`（默认 false）；读取入口 `tone()`、`message()`、`action_spec()`、`action_label()`、`is_dismissible()`、`is_interactive()`（有动作或有关闭按钮）。`ToastSpec<M>` 自身也实现 `IntoToastSpec<M>`；`ToastAction<M>` 由 `new(label, message)` 构造，提供 `label()` 与 `message()`。
- `ToastHostState<M>`：可克隆的共享投递句柄（内部为 `Rc<RefCell<…>>` 的待处理操作队列，因而不是 `Send`）；`new()`/`Default`、`push(impl IntoToastSpec<M>)`、`clear()` 只把操作入队，不直接修改宿主状态；宿主在下一次 `tick` 按调用顺序消费。`ToastHostState::clear` 之后、同一批操作中后续的 `push` 仍会生成新 Toast；`push` 之后同批的 `clear` 会一并清掉这一批已入队的条目。
- `ToastHostConfig`：默认时长 `DEFAULT_TIMEOUT = 4s`、带动作时长 `ACTION_TIMEOUT = 8s`、退场 `DEFAULT_EXIT = 90ms`、减少动态效果 false；`new()`/`Default`、`.with_default_timeout(Duration)`、`.with_action_timeout(Duration)`、`.with_exit_duration(Duration)`、`.with_reduced_motion(bool)`，读取入口 `default_timeout()`、`action_timeout()`、`exit_duration()`、`is_reduced_motion()` 与 `effective_exit()`（减少动态效果时返回 0，否则返回配置的退场时长）。运行时用主题解析的 `motion.duration.fast` 时长与运行时的减少动态效果标志构造宿主配置。
- `ToastHost<M>`：`ToastHost::new(state: ToastHostState<M>)` 创建宿主挂载点，`.on_remove(impl Fn(ToastId, ToastEndReason) -> M + 'static)` 把每条 Toast 结束（含动作触发）映射成一条消息；`ToastHost` 持有 `Rc` 闭包而不是 `Send`，要求状态可跨线程的 `ViewSession` 不能直接承载带 `ToastHost` 的页面，这类页面用非 `Send` 的生产 `ViewHost` 或受限测试路径，并把投递句柄放在 UI 线程本地。
- `ToastId`：宿主分配的单调整数身份（从 1 起，同窗口不重用；可用 `ToastId::new(u64)`/`value()` 构造与读取，`Display` 为 `toast#<n>`）。`ToastTone` 是 `Info`/`Success`/`Warning`/`Danger` 闭集（`#[non_exhaustive]`），`ALL` 给出全部四种，`as_str()` 给稳定名，`live()` 给出 `Live::Polite`/`Live::Assertive`。`ToastEndReason` 是 `Timeout`/`Dismissed`/`ActionTriggered`/`HostCleared` 闭集（`#[non_exhaustive]`），`ALL`、`as_str()` 给 `timeout`/`dismissed`/`action-triggered`/`host-cleared`，`Display` 输出同样的字符串。
- `ToastStatus`：`Waiting`/`Deferred`/`Visible`/`Closing`（`as_str()` 对应 waiting/deferred/visible/closing）。`ToastInfo` 是只读快照：`id`、`tone`、`message`、`action_label`、`dismissible`、`status`、`remaining`（等待时为完整时长、暂缓时为冻结的剩余时长、`Closing` 为 0）、`paused`（仅 `Visible` 可能为 true）、`announced`、`interactive`。`ToastHostEvent<M>` 为 `Announce { id, tone, live, message }`、`Action { id, message }`、`Removed { id, reason }` 三种。`gelv_ui::overlays` 导出常量 `TOAST_MAX_VISIBLE = 3`、`TOAST_WAITING_CAPACITY = 16`、`TOAST_MAX_DEFERRED = 3`、`TOAST_CLOSE_LABEL = "关闭通知"`；`gelv_ui` 根重导出 `ToastEndReason`、`ToastHost`、`ToastHostState`、`ToastId`、`ToastSpec`、`ToastTone`，`gelv_ui::overlays` 模块另外公开 `ToastHostConfig`、`ToastHostModel`、`ToastStatus`、`ToastInfo`、`ToastHostEvent`、`ToastAction`、`IntoToastSpec`。
- `ToastHostModel<M>`（`gelv_ui::overlays`）：`new(state, config)`、`config()`、`is_modal_open()`、`tick(now: Duration) -> Vec<ToastHostEvent<M>>`、`next_deadline() -> Option<Duration>`、`set_hovered(id, bool) -> bool`、`set_focused(id, bool) -> bool`、`set_window_active(bool)`、`set_modal_open(bool) -> Vec<ToastHostEvent<M>>`、`activate_action(id) -> Vec<ToastHostEvent<M>>`、`dismiss(id) -> Vec<ToastHostEvent<M>>`、`visible_ids()`、`waiting_ids()`、`deferred_ids()`、`closing_ids()`、`toast(id) -> Option<ToastInfo>`、`is_paused(id) -> bool`。模型只读取 `tick` 传入的单调时刻，不读系统时钟、不创建线程或定时器，也不调用闭包；事件由运行时分发。

消息文本自足可读，不依赖颜色或图标才能理解；动作标签使用短动词或动词加对象。动作是一次性的选择，不在 Toast 里展示执行中、失败或禁用状态，也不等待异步结果；执行结果通过下一次渲染的新状态或新 Toast 回来。需要确认、不可撤销或需要用户处理的动作不放在 Toast 动作里；动作按钮与关闭按钮分别遵循 Button 与 IconButton 的状态、键盘与命中区契约，动作只有一次激活。

## 4. 队列、堆叠与模态规则

可见堆叠至多 3 条；其余进入等待队列。等待队列按到达顺序先进先出，容量为 16 条，包含模态期间新投递而暂缓显示的可交互 Toast。等待中的 Toast 不占可见名额，也不计时；有可见位置空出时，从队首扫描第一个当前可显示的等待项。可见的 Toast 不为给新项腾位置而被丢弃；等待队列超过 16 条时丢弃最早的等待项，被丢弃的项不显示、不播报、不触发动作，按 `HostCleared` 原因结束。可见堆叠内的 Toast 不被后来者抢占，tone 不改变排队次序，danger 也不会插队；等待顺序就是到达顺序。

模态规则与浮层的模态链配合：

- 窗口中没有任何模态时，所有等待项都可显示，按到达顺序补入空位。带动作或带关闭按钮的 Toast 是可交互 Toast，两者都使控件可被焦点到达。
- 窗口中存在任一模态时，只有无动作且无关闭按钮的信息型 Toast 可以显示。它们位于 `layer.toast`，在模态之上出现并被播报，不进入模态的焦点范围，也不改变模态对后台的 inert 处理。可交互的等待项被跳过，不阻塞排在后面的信息型 Toast；它们保持原有相对顺序，等全部模态关闭后重新可显示。动作或关闭按钮在模态期间不可达，因此交互式 Toast 在模态期间不显示，不出现看得见却够不着的控件。
- 模态打开时若已有可交互 Toast 可见，它立即退出可见堆叠，不触发动作，以冻结的剩余时长按原到达顺序进入暂缓区；暂缓区不占 16 条等待队列，全部模态关闭后优先于等待队列重新显示，暂缓项不超过 3 条（来源是至多 3 条的可见可交互集合）。它已经播报过，重新显示时不再次播报。信息型 Toast 在模态打开时照常显示、播报与计时。
- 模态期间需要用户处理的关键错误属于模态或页面内的常驻提示；等待模态结束的 Toast 动作不能承担需要立即完成的确认。

宿主清理（例如退出登录或窗口关闭前）会移除当前所有可见、等待、暂缓与退场中的条目：已处于 `Closing` 的条目保留原结束原因，其余以 `HostCleared` 结束；不播报、不触发动作。

`ToastHostModel` 的事件顺序（同一 `tick` 内确定）：先处理上一 tick 已进入 `Closing` 的退场（到点发 `Removed`，退场计时不受暂停影响）→ 可见且未暂停条目计时（到点进入 `Closing`；退场时长为 0 时同 tick 发 `Removed`）→ 按调用顺序消费投递句柄的 `Push`/`Clear`（`Clear` 按到达顺序移除当前全部条目；`Push` 把新条目放入等待队列）→ 补位（先取暂缓项，再取等待队列里第一个当前可显示项；首次进入可见堆叠的条目置 `announced` 并发一次 `Announce`，多条按到达顺序）→ 等待队列超过 16 时丢弃最早等待项并逐条发 `Removed { reason: HostCleared }`。`dismiss`、`activate_action` 结束后立即补位；`set_modal_open` 改变模态状态后也立即补位并返回由此产生的 `Announce`；它们的补位与 `tick` 使用同一规则。

`next_deadline` 返回下一次需要 `tick` 的单调时刻：投递句柄存在待处理操作时为当前 `last_now`；否则取可见未暂停条目的剩余时长与 `Closing` 条目的退场剩余时长中的最早者；等待、暂缓与暂停中的条目不计入；都没有时为 `None`。

## 5. 时长、暂停与关闭

自动消失的时长是宿主的闭集规则，页面不能为单条 Toast 传任意时长：不带动作的 Toast 默认显示 4 秒；带动作的 Toast 显示 8 秒，让键盘与指针用户在停留期内有足够操作时间；只有关闭按钮不延长 4 秒的默认值。宿主配置可统一覆盖默认时长、带动作时长与退场时长，组件层不暴露这些参数。退场缺省 90ms（`motion.duration.fast`，运行时取主题解析值），减少动态效果下退场立即完成（`ToastHostConfig::effective_exit() == 0`），计时与暂停规则不变。

计时从 Toast 首次进入可见堆叠时开始；等待与暂缓期间不计时，已可见的信息型 Toast 在模态期间照常计时，入场动画不延后语义状态（`Announce` 在进入可见时发出，入场进度只驱动绘制）。暂停条件是：指针位于该 Toast 表面内；键盘焦点位于该 Toast 的控件内；窗口失活或最小化。任一条件成立时计时暂停，全部解除后从剩余时长继续，不重新计时；焦点停在 Toast 内时暂停可以无限持续。悬停、聚焦、暂停与恢复不产生播报，也不改变内容。减少动态效果不改变计时与暂停规则。时间来自注入的时钟，测试以确定时间推进。`set_hovered` 与 `set_focused` 只对 `Visible` 条目生效（其他阶段或不存在返回 false）；窗口激活状态在 `set_window_active` 中切换。

自动超时以 `Timeout` 原因结束；关闭按钮激活以 `Dismissed` 原因结束；动作激活只发一次 `Action` 事件并以 `ActionTriggered` 原因结束，同一次移除不再另发一条 `Dismissed` 事件；宿主清理以 `HostCleared` 原因结束，等待队列溢出被丢弃的条目也以 `HostCleared` 结束。结束立即进入 `Closing`，不再接受指针与键盘激活，退场使用 motion 的 Toast 退场规则，结束后才从宿主移除；减少动态效果使退场时长为 0 时，`Removed` 在触发结束的同一次调用或同一 `tick` 内发出。若焦点正在被移除 Toast 的控件内，焦点回到进入该 Toast 前最后一个有效焦点控件；它已不存在时按焦点规则回到最近合法祖先或窗口默认焦点，不留在已移除节点上。

`Removed` 事件经运行时分发时，若 `ToastHost` 设置了 `on_remove` 映射，运行时会发出一条 `map(id, reason)` 消息；动作的 `Action` 消息先于该条移除消息入队。未设置 `on_remove` 时移除事件不转换成页面消息，但宿主状态与语义仍按规则清理。

## 6. 可交互规则与键盘

Toast 作为一个整体不可聚焦，也不是按钮；可聚焦的只有它的动作按钮与可选的关闭按钮。两个控件都遵循 Button 与 IconButton 的完整契约：可见焦点环、Enter 与 Space 激活、按下/释放语义、不少于 `size.hit.min` 的命中区（动作 `64×28dp`、关闭 `24×24dp`），没有只靠悬停才出现的控件，也没有仅靠滑动手势才能完成的动作。Toast 表面除这两个按钮外没有点击行为，点击消息或留白不会关闭 Toast。

窗口没有模态时，可交互 Toast 的控件追加在窗口普通焦点顺序的末尾，位于普通内容之后（焦点目标 id 为 `toast-action:<id>` 与 `toast-close:<id>`，`Role::Button`、Tab 停靠点，名称分别为动作标签与「关闭通知」）；堆叠内顺序按视觉自上而下（最早到最新），每条内先动作后关闭。它们出现时不移动当前焦点；焦点目标只对 `Visible` 且可交互的条目存在，进入 `Closing`、被暂缓或不可交互时即移除，移除时焦点离开该目标。

按钮的 hover/pressed 状态层与窗口级焦点环由适配层绘制：状态层使用与控件相同的权重过渡（`motion.duration.fast` + `standard`，过渡期间按权重在 `color.bg.overlay` 上着色，不是二值跳变），窗口级焦点环即时显示。指针在命中区内按下显示 pressed，在命中区内释放才激活一次（动作消息先于 `ActionTriggered` 移除；关闭按 `Dismissed`）；按下后在按钮外释放或拖出取消，拖出后回到按钮也不恢复（需重新按下）；指针离开或窗口失焦清除悬停/按下。键盘 Enter/Space 与指针走同一 Toast 激活入口，Space 按住期间显示 pressed，重复按下只激活一次。按钮没有 disabled/loading 状态入口，语义节点也固定为启用。Tab 从最后一个普通控件继续进入最早 Toast 的控件，再依次经过其余 Toast；到达末尾后按窗口规则循环或进入下一个焦点区域，Shift+Tab 反向经过。焦点进入 Toast 时计时暂停，离开后按暂停规则恢复；指针可到达的控件与键盘可到达的控件一致。

焦点在该 Toast 内时，Esc 关闭这一条 Toast（按 `Dismissed` 处理，不触发动作）；焦点不在其中时，Toast 不消费 Esc，模态与当前浮层继续处理各自的关闭。动作与关闭按钮激活后，Toast 立即进入 `Closing`，重复按键或再次点击不会触发第二次；新的按键或指针按下作废未完成的 Space 按压候选。若模态打开，可交互 Toast 不显示（见上一节），因此不会出现控件存在却不在任何焦点路径里的情况。

## 7. 无障碍与播报

播报等级由 tone 唯一决定：info、success 与 warning 为 polite，danger 为 assertive；不为单条通知另设或覆盖播报等级。闭集语义角色没有独立的 LiveRegion 容器，Toast 公告由 `ToastHostEvent::Announce` 交给语义树构建：每条首次进入可见堆叠的公告成为 Window 根下一个 `Role::Text` 节点，稳定 id 为 `window/live-announcement-{id}`（与既有节点 id 冲突时追加序号），名称取公告文本的去空白形式，`states.live` 为 Polite 或 Assertive，并映射到 AccessKit 的 live 设置；空/仅空白文本与 `Live::Off` 的公告跳过。语义树保留最近一批公告直到下一批公告到达，空帧不丢 live 节点，多个公告作为各自独立的节点并存。

Toast 首次进入可见堆叠时，它的消息文本作为公告节点插入语义树并播报一次。等待、因模态暂缓、队列满被丢弃的文本从未进入公告，不播报；因模态暂缓后重新显示的 Toast 不再播报（已播报标记保留）；重渲染、悬停、聚焦、暂停与恢复都不重复播报；移除也不播报。多条 Toast 同时进入时按到达顺序作为各自 `Role::Text` 节点插入，不把文本替换进同一个节点，避免后一条覆盖前一条的播报。消息是唯一被插入公告的文本；状态图标对辅助技术隐藏；动作与关闭按钮不属于 live 内容，而是合成的 `Role::Button` 节点（`window/toast-action-{id}` 与 `window/toast-close-{id}`，动作 `Invoke` 与 `Focus`，bounds 取 Toast 条目内的动作/关闭命中矩形，只有可见、可交互且 `can_receive_input` 的条目出现），按钮名称分别是动作的可见标签与固定的「关闭通知」。焦点落在动作/关闭按钮上时对应的合成节点报告 `focused`；合成按钮的状态固定为启用。Toast 自身没有独立的文本容器节点；同一个消息不再被页面或宿主在别处包一层 live region；字段校验等其它来源各自负责自己的播报。

Toast 不抢焦点、不移动焦点、不设焦点陷阱，也不拦截页面滚动。模态打开时，信息型 Toast 的公告节点仍暴露在独立于模态的 Toast 层下，可被播报，但不可聚焦，不进入模态的焦点循环，也不改变模态作用域对后台的隐藏。危险不只靠 assertive 播报与文字和图标表达，不只靠红色；文本、图标与关闭控件在四个主题与高对比下满足相应对比度。200% 缩放与窄窗口下消息换行完整可读，堆叠装不下时按第 2 节只放置能放下的条目，不溢出视口。减少动态效果下取消位移与缩放，退场立即不可交互，语义在进入时即成立，计时不变。

## 8. 边界

- 不是 `Tooltip`：Tooltip 是触发元素的描述，随悬停或焦点出现、不可交互；Toast 是独立通知，可带控件、有自己的时长与队列。
- 不是 `Dialog`：Toast 不模态、不设遮罩、不抢焦点、不做焦点陷阱；需要确认或需要处理的事情用 `Dialog` 或常驻提示。
- 不是字段错误或段落内提示：校验错误由字段框架播报与显示；Toast 不与字段的一一对应关系混用，也不重复播报同一错误。
- 不是通知中心：Toast 结束即消失，不保留历史列表，不提供重新打开入口；持久信息与未读状态由产品界面承担。
- 不是系统通知：它只在应用窗口内显示；操作系统通知、托盘与多窗口协调不在基座。
- 内容只限消息（以及设计上由 tone 决定、当前尚未绘制的状态图标）、单个动作与关闭按钮；没有富文本、标题正文分离、多个动作、链接、输入、图片、嵌套组件、进度条或执行中状态。
- 页面不能控制 Toast 位置、层级、时长、队列优先级或合并；这些由宿主与窗口策略统一决定。
- `ToastHost` 持有 `Rc` 闭包而非 `Send`，`ToastHostState` 内部使用 `Rc<RefCell<…>>` 也非 `Send`；`ViewSession` 的状态与消息要求 `Send`，包含 `ToastHost` 的页面在测试会话中通过线程本地投递句柄与非 `Send` 生产 `ViewHost` 或受限测试路径承载。`Toast` 不是元素节点，`Element::validate()` 不覆盖其内容，空消息与空动作标签的静态诊断来自显式调用 `Toast::validate()`。
- 不执行异步业务，不等待动作的处理结果；动作事件只是把意图交给应用。

## 9. 不变量

- 可见堆叠不超过 3 条，等待队列不超过 16 条，因模态打开从可见退回的暂缓项不超过 3 条；等待项按到达顺序先进先出，可显示项才补入空位；暂缓项在模态全部关闭后优先于等待队列补入；可见项不被抢占或丢弃（宿主清理除外）；等待溢出被丢弃的项不显示、不播报、不触发动作。
- 计时只在可见且未被悬停、聚焦、窗口失活暂停时进行；等待与暂缓不计时；默认时长只由有无动作决定；减少动态效果不改变计时与暂停，只让退场立即完成。
- 每条 Toast 的消息在首次进入可见堆叠时恰好播报一次；播报等级由 tone 决定；等待、暂缓、重新显示、丢弃与移除都不播报；宿主是 Toast 消息唯一的播报者。
- Toast 从不抢焦点、移动焦点或设焦点陷阱；控件可被键盘到达且与指针可达一致；模态存在时没有可交互 Toast 可见，信息型 Toast 仍可显示、播报与计时。
- 进入 `Closing` 后不可交互，按钮语义与焦点目标立即移除，浮层条目在退场结束才从宿主移除（公告节点按播报规则保留到下一批公告）；`Removed` 由 `tick` 的退场完成或清理/丢弃动作产生，动作消息先于 `ActionTriggered` 移除消息；结束的 Toast 不重新打开。
- `layer.toast` 与 `elevation.overlay` 是层级与外观的唯一来源；不同窗口的宿主、队列、暂缓区、计时与 live region 相互独立；存在待处理投递操作时 `next_deadline` 要求立即 tick，空闲且无可见/退场计时时为 `None`。
