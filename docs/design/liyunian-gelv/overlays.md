# 浮层、锚定与层级

相关文档：[focus-keyboard.md](focus-keyboard.md) · [elevation.md](elevation.md) · [accessibility.md](accessibility.md) · [motion.md](motion.md)

## 1. 它是什么

浮层子系统管理一切脱离普通文档流的界面：菜单、下拉选择、提示、弹出面板、对话框、Toast，以及以后基于它们的命令面板。

它属于原语层与运行契约。它决定：

- 浮层在哪个宿主绘制，是否被父容器裁剪；
- 相对锚点如何定位、避让、翻转、收缩；
- 谁在上、谁接受输入、背景是否 inert；
- 打开/关闭、焦点陷阱/归还、关闭原因与动画生命周期。

它**不负责**菜单项怎么排、对话框的按钮怎样布局、颜色与阴影外观。这些由 [kernel-components.md](kernel-components.md)、[color-surfaces.md](color-surfaces.md)、[elevation.md](elevation.md) 定义。

## 2. 术语

- **锚点（anchor）**：触发或参考的界面元素。位置取它最终的 border box，换算到窗口坐标。
- **浮层（overlay）**：被独立定位与层叠的界面子树。
- **宿主（overlay host）**：每个窗口唯一的顶层浮层宿主，位于普通布局树之外，不会被普通祖先的 clip 裁掉。
- **模态**：显示时遮住并使背景不可交互、对辅助技术不可达。
- **作用域**：浮层不是新的进程或窗口；它在同一个 UI 树/窗口里，但拥有独立的作用域与焦点规则。

## 3. 层级

### 3.1 层 token

使用语义层级 token，禁止页面写 z-index：

~~~text
layer.base = 0
layer.popover = 100
layer.modal = 200
layer.toast = 300
~~~

数值只决定层级的相对顺序，不是业务优先级。浮层的视觉阴影用 elevation 等级，不用 layer 数值。例如菜单：视觉值是 elevation.overlay，层级是 layer.popover。

### 3.2 有效排序

- 一个窗口的浮层全由窗口的浮层宿主承载。
- 顶层浮层之间：层级 token 小的在下，大的在上；同层按打开顺序，后开在上。
- 由浮层内部的元素再打开的浮层（例如 Dialog 里的 Select 打开菜单），**排在其打开链之上**，即使它的层 token 名义上更小。记录父子关系，先绘制父，再绘制它的子浮层。
- Toast 一般独立于模态链；模态打开时 Toast 仍显示，但不抢焦点。如果 Toast 自身可交互，其交互规则要在组件中明确。
- 只有最上层相关链可以接收输入。一个模态打开时，它下面的所有层级（包括以前的非模态浮层）对指针、键盘、辅助技术都不可达。

## 4. 锚定与定位

1. 锚点取最终布局矩形并换到窗口坐标；使用与命中测试相同的矩形。
2. 浮层先按可用视口测量，不把普通父容器的裁剪当限制；视口四周留 token 定义的安全边距。
3. 候选位置一般包括上/下/左/右的主边及 start/center/end 交叉对齐；组件给出首选顺序。
4. 对每个候选：放得下就用；放不下先尝试对侧；再尝试沿交叉轴平移（shift）让其留在视口内；都不行时选可见面积最大的方案。
5. 仍过大时限制最大宽高；浮层内容自身滚动（用 ScrollArea），不把内容挤压变形或画出窗口。
6. 锚点位置在窗口 resize、滚动、布局变化、DPI 改变时重新计算。重新定位不得改变浮层内部状态。
7. 锚点被卸载/隐藏时关闭浮层，原因 AnchorLost；是否需要保留最后一个位置由组件策略决定，默认关闭。
8. Tooltip 等不应遮住关键操作；需要避免覆盖锚点的组件可以设定偏好位置与间距。

浮层定位不是简单的“绝对定位放上去”；它必须遵守视口、避让、可滚动与重新定位这些规则。

## 5. 模态与非模态

### 5.1 模态

- 显示遮罩（color.bg.scrim），背景指针被遮罩拦截，后台不可交互。
- 背景的键盘可达性和无障碍语义都进入 inert/隐藏状态；不能“视觉挡住但 Tab 还能走过去”。
- 焦点进入模态内部的焦点作用域并循环；初始焦点由组件声明（通常第一个可交互项或指定的默认项）。
- Esc 关闭（除非组件明确禁用退出且提供等价的无障碍关闭方法）。
- 点击遮罩是否关闭由组件策略决定，例如删除确认框可禁止误点关闭。
- 关闭后焦点归还触发者；触发者已不存在时按焦点文档的回退规则。
- 模态可以嵌套；栈中只有最上层模态的子树可接受输入与辅助技术访问。

### 5.2 非模态

- 不设遮罩，不自动让背景 inert。菜单/选择等复合控件会为了键盘操作而把焦点移入浮层；普通 Popover 可以由组件选择是否把初始焦点放进去。
- 不建立焦点陷阱。Esc 关闭当前焦点所在的浮层；点击外部按策略关闭。
- 关闭后若此前焦点在浮层内，回到触发者。
- 菜单、Popover 可以与模态同时存在；其有效层级按 3.2 的父链规则处理。

## 6. 打开与关闭

### 6.1 生命周期

~~~text
Closed -> Opening（已测量定位，等待展示） -> Open -> Closing -> Closed
~~~

- 状态可由上层控制；组件发出打开/关闭意图与原因，不偷偷改业务状态。
- 打开时必须先测尺寸、定位置，再显示；不允许先闪到错误位置再跳。
- 进入 Open 后对应焦点/无障碍语义必须同步建立；动画只影响视觉，不影响是否可操作。
- 进入 Closing 后不再接受指针/键盘激活；焦点按规则归还或转移到下一个焦点目标；退场动画结束后从宿主移除。
- 关闭与再打开可中断退场；新打开从当前视觉状态继续，不能叠加多个浮层实例或泄漏监听器/定时器。

### 6.2 关闭原因

至少区分：Escape、OutsidePress、AnchorLost、TriggerActivated、CloseButton、Programmatic。组件在关闭回调中把原因给上层；业务逻辑按原因决定是否提交/取消。不要用单一的 on_close() 让上层猜。

关闭请求经动作事件表达：同一关闭请求只发一个关闭事件——组件设置了 on_dismiss 时只发 on_dismiss(reason)，否则发 on_open_change(false)；打开请求只走 on_open_change(true)。打开与关闭由动作事件报告请求，父层仍是打开状态（open 属性）的所有者，并在下一次渲染把它传回组件。

### 6.3 防误触

- 一次 pointer press 打开浮层，不能在同一 press 的 release 上被当作外部点击立刻关闭。
- 点击锚点触发打开后，再点击锚点一般切换为关闭；处理要避免双开。
- 模态/遮罩刚出现时，不应把打开它的那次点击转化为“点击外部关闭”。

## 7. 焦点与键盘约定（按浮层类型）

- **Tooltip**：不可聚焦、不可交互、不含按钮/链接。由 hover 或键盘焦点触发，延迟后显示，离开/失焦/Esc 立即隐藏；显示不能抢焦点；其文本作为触发者的描述语义。绝不放必须阅读才能完成任务的信息。
- **Menu**：由触发按钮打开后焦点进入菜单项；上下移动、Enter/Space 激活、Esc 关闭并归还焦点；首字符 typeahead；跳过禁用项。Tab 离开菜单视为关闭并继续到下一个焦点。子菜单 v0 不做。
- **Popover**：任意非模态内容；是否聚焦首项由内容决定。Esc 或点击外部关闭；有交互内容时焦点只能在它自身与外部正常移动，不做陷阱。
- **Select**：基于浮层列表；打开时焦点移到当前项/首项，方向键选择，Enter 确认，Esc 取消并归还。列表可使用虚拟化。
- **Dialog**：模态焦点陷阱；标题是必需的可访问名称；初始焦点进入内容或主操作；关闭归还；背景 inert。
- **Toast**：不抢焦点；通过 live region 播报；可交互的 Toast 要能通过键盘到达，具体组件约定。排队/堆叠上限由组件规则决定。

## 8. 视口、滚动与裁剪

- 浮层宿主不受普通页面容器的 scroll、overflow、radius clip 影响；这是它必须独立于内容树的原因。
- 浮层内部可独立滚动；内容超长时用 max-height + ScrollArea，而不是遮住标题或动作区。
- 父浮层滚动/尺寸改变导致锚点移出视口时，按组件策略关闭或跟随；默认关闭，Tooltip 可用隐藏。
- 浮层的遮挡不改变普通布局；它不能导致底层内容重新排布。

## 9. 无障碍

- 触发者暴露展开状态（expanded）与它控制的浮层关系；关闭/打开后同步。
- 模态的语义范围仅限模态子树；关闭后恢复。Modal 需要可访问名称（通常来自标题）。
- 焦点移动必须与语义焦点同步；不能视觉焦点在菜单、无障碍焦点还在触发按钮。
- Tooltip 作为触发者的 description，而不是一个新的可聚焦按钮。
- Toast/错误使用 live-region 策略，见 [accessibility.md](accessibility.md)。

## 10. 不变量

- 浮层永远在窗口级宿主里，不被普通祖先裁剪；定位使用视口安全区。
- 模态时背景 pointer/inert/无障碍同时失效；关闭后焦点可预测归还。
- 有效层级由语义层、打开顺序与父链决定，页面不能塞 z 数字。
- 打开/关闭是显式生命周期；关闭中的浮层不接受交互，退场结束后彻底移除。
- 浮层出现不会触发布局树重排，不改变普通内容几何。

## 11. 验收

- 菜单、Select、Tooltip、Popover、Dialog、Toast 在窗口边缘/底边/小窗口里自动翻转、平移、限高与内部滚动。
- 嵌套浮层（Dialog 内 Select）显示在父层之上；模态打开时后台 Tab、快捷键、指针、语义树全部不可达。
- 打开/关闭/再打开中断、Esc、外部点击、锚点卸载、触发者卸载时焦点与原因正确；没有双开、误关、残留监听。
- 浮层在滚动容器中打开时不被裁剪；宿主 resize 或滚动时仍正确锚定/关闭。
- 在 100%–200% 缩放、亮/暗/高对比下定位一致、边缘不模糊、内容可滚动。
- 浮层退出动画期间不可点击，结束后从树中消失；语义树和焦点同步更新。

## 12. 交接

- 焦点规则：[focus-keyboard.md](focus-keyboard.md)
- 外观抬升：[elevation.md](elevation.md)
- 表面颜色：[color-surfaces.md](color-surfaces.md)
- 进入/退出动效：[motion.md](motion.md)
- 具体组件行为：[kernel-components.md](kernel-components.md)

## 13. 公开原语 API（冻结）

平台无关模型与公开原语位于 `gelv_ui::overlays`；共享闭集类型与四个原语从 crate 根重导出。实现与测试在 `gelv/ui/src/overlays.rs` 与 `gelv/ui/tests/overlays_*.rs`；M5 组件与运行时接线按这里的名字与语义组合。

### 13.1 共享类型

- `DismissReason`（`#[non_exhaustive]`）：`Escape` / `OutsidePress` / `TriggerActivated` / `AnchorLost` / `CloseButton` / `Programmatic`（`as_str`、`ALL`、`Display`）。
- `OverlaySide`：`Top` / `Bottom` / `Left` / `Right`（`opposite`、`is_vertical`、`ALL`）；`OverlayAlign`：`Start` / `Center` / `End`。
- `OverlayPlacement`：私有字段；`new(side, align)`、`side()`、`align()`；`Default` = Bottom/Start。
- `ToastEndReason`：`Timeout` / `Dismissed` / `ActionTriggered` / `HostCleared`；`ToastId`：宿主分配身份（`value()`、`new(u64)` 供对照/测试、`Display`、`Hash`/`Ord`）。

### 13.2 定位

- `PositionRequest { anchor: Rect, overlay: Size, viewport: Size, insets: OverlayInsets, gap: f64, placement: OverlayPlacement }`（字段公开）；`new(anchor, overlay, viewport)` 给出零边距、零间距与默认位置；`.insets()`、`.gap()`、`.placement()`、`.with_theme(&Theme)`、`.place()`。
- 安全边距与间距角色：视口安全边距 = `space.5`（16dp，四边），锚点间距 = `space.2`（4dp）；`OverlayInsets::from_theme(&Theme)` 与 `PositionRequest::with_theme` 从已预热主题快照读出；系统安全区由调用方并入 `insets`（dp）。
- `place_overlay(&PositionRequest) -> PositionResult`（纯函数）：候选顺序 = 首选边与对齐（不平移）→ 对侧（不平移）→ 首选边交叉轴平移 → 对侧平移；第一个完整落在安全区内的候选胜出；都不行取与安全区可见交叠面积最大者（并列取先者）。结果含 `rect`（与安全区求交；放得下的零尺寸候选保留自身原点）、`side`、`align`、`flipped`、`shifted`、`max_size`（安全区尺寸，运行时限宽限高、内容内部滚动交给 ScrollArea）、`visible_area`。
- 输入净化：视口/浮层宽高、间距、边距中非有限或负值按 0；锚点坐标非有限按 0、宽高按 0；锚点可在视口外。单位 dp，DPI/缩放不进入算法，由调用方换算。

### 13.3 层级与宿主

- `OverlayLayer { Base, Popover, Modal, Toast }`；`LayerValues`（私有字段；`DEFAULT` 0/100/200/300、`from_theme`、`new`、`value(layer)` 与各层 getter；非有限/负值回落缺省）。
- `OverlayKey`（`new`、`as_str`、`From<&str>/From<String>`）；`OverlayState { Closed, Opening, Open, Closing }`；`OpenTrigger { Programmatic, Keyboard, Pointer { press_sequence } }`。
- `OverlayOptions`：`popover()` / `modal()` / `toast()` / `tooltip()` / `new(layer)` + `.parent()`、`.interactive()`、`.dismiss_on_escape()`、`.dismiss_on_outside_press()`、`.close_on_anchor_lost()`、`.focus(OverlayFocusPolicy)` 与 getters；模态性由层决定，须与 `focus.trap` 一致。
- `OverlayFocusPolicy`：`new()` + `.scope()`、`.parent_scope()`、`.trap()`、`.opener()`、`.initial()`、`.move_focus()`、`scope_for(&key)`（缺省 `overlay:<key>`）。
- `OverlayHost::new(LayerValues)`：`open(key, options, anchor, position, trigger) -> Result<bool, UiError>`、`show(&key, &mut FocusModel) -> bool`、`request_dismiss(&key, reason, &mut FocusModel) -> Option<DismissIntent>`、`request_dismiss_for_scope(&scope, reason, &mut FocusModel)`、`close_descendants(&key, &mut FocusModel) -> Vec<DismissIntent>`、`finish_close(&key) -> bool`、`outside_press(point, press_sequence, &mut FocusModel)`、`anchor_lost(&key, &mut FocusModel)`、`reposition(&key, anchor, position) -> bool`、`set_interactive(&key, bool) -> bool`；查询 `state`、`info`、`effective_order`、`topmost`、`topmost_modal`、`background_inert`、`chain`、`descendants`、`semantic_visible`/`accessible`、`inert_overlays`、`can_receive_input`、`interactive_overlays`、`pointer_target`、`scope_for`、`key_for_scope`。
- 排序：有效层 = max(自身层值, 父链层值)，按 (有效层值, 打开顺序) 升序；同层后开在上，子浮层总在父链之上；`effective_order` 含 Opening/Closing（绘制到 `finish_close`）。
- 可见性与输入：语义可见 = Open 且（无模态、或位于最上层 Open 模态子树、或 Toast 层非交互信息型）；输入资格 = Open、`interactive`、语义可见，且非 Toast 位于“最上层可输入非 Toast 浮层 + 祖先链”，Toast 独立（模态下仅非交互信息型可见而不可输入）。模态打开时 `background_inert` 为真，`inert_overlays` 列出不可达项。
- 生命周期：`open` 校验（空 key、模态与焦点陷阱一致、父存在且不成环）并登记 Opening；Opening/Open 再次 `open` 幂等（只写回锚点/定位，不改顺序/策略/触发来源）；Closing 再 `open` 中断退场（新打开顺序、清关闭原因、换触发来源、不叠加实例）；`show` 进入 Open 并建立焦点作用域；`request_dismiss` 仅对 Opening/Open 生效、按策略过滤 Escape/OutsidePress/AnchorLost、记录原因、关闭焦点作用域归还/回退、每个打开周期只返回一个意图；`close_descendants` 对 Opening/Open 子条目自上而下以 Programmatic 关闭；`finish_close` 移除 Closing；`reposition` 不改状态、顺序与焦点。
- 防误触：`outside_press(point, press_sequence)` 以最上层输入链为准——链上任一 Pointer 打开序列等于本次 press 序列返回 None（同一次 press 的按下/释放不触发外部关闭）；点在链顶层内容或任一可输入浮层/Toast 表面返回 None；点在链上非模态浮层锚点返回 TriggerActivated（模态锚点按遮罩处理）；否则最上层允许外部点击关闭时返回 OutsidePress。
- 焦点联动：模态 trap + opener + initial（缺省第一个启用成员）经 `FocusModel::open_scope`；非模态 `move_focus(true)` 同样进入内部，`move_focus(false)` 只登记作用域不移动焦点；Esc/Tab 离开由 `KeyDispatcher` 产生 `DismissOverlay { scope }`，运行时映射：Esc → Escape、Tab 离开非模态 → Programmatic；`request_dismiss_for_scope` 以当前焦点所在的最近浮层作用域解析（模态内嵌套 popover 先关嵌套层，再关模态）。

### 13.4 Tooltip 显示模型

`TooltipState::new()` / `with_delay`；`hover_enter(now)`（延迟 400ms = `TOOLTIP_SHOW_DELAY`，重复进入不重置）、`hover_leave`、`focus_enter`（立即 Visible）、`focus_leave`、`escape`、`anchor_lost`（均立即隐藏）、`tick(now)`、`phase`、`next_deadline`。同一时间最多一个 Tooltip 由运行时协调。

### 13.5 Toast 宿主模型

- `ToastTone { Info, Success, Warning, Danger }`（`live()`：前三个 Polite、Danger Assertive；`ALL`）；`ToastAction<M>`；`ToastSpec<M>`（`info/success/warning/danger(message)`、`new(tone, message)`、`.action(label, message)` 单槽后设覆盖、`.dismissible(bool)`，getter `tone`/`message`/`action_spec`/`action_label`/`is_dismissible`/`is_interactive`）；`IntoToastSpec<M>` trait（M5 `Toast<M>` 以本地类型实现，`ToastSpec` 提供恒等实现）。
- `ToastHostState<M>`（Clone、共享窗口队列）：`new()`、`push(impl IntoToastSpec<M>)`、`clear()`；只入队操作，宿主在下一次 `tick` 按顺序处理（有待处理操作时 `next_deadline` 返回当前时刻）。
- `ToastHostConfig`：`default_timeout` 4s、`action_timeout` 8s、`exit_duration` 缺省 90ms（motion.duration.fast，运行时可用主题值覆盖）、`reduced_motion`；`effective_exit` 在减少动态效果时为 0。只有动作延长到 8s，只有关闭按钮不延长。
- `ToastHostModel<M: Clone>::new(state, config)`：`tick(now) -> Vec<ToastHostEvent<M>>`、`next_deadline()`、`set_hovered`、`set_focused`、`set_window_active`、`set_modal_open -> Vec<Event>`、`activate_action`、`dismiss`；查询 `visible_ids`（最早→最新）、`waiting_ids`、`deferred_ids`、`closing_ids`、`toast(id) -> ToastInfo`、`is_paused`、`config`、`is_modal_open`。
- 常量 `TOAST_MAX_VISIBLE = 3`、`TOAST_WAITING_CAPACITY = 16`、`TOAST_MAX_DEFERRED = 3`、`TOAST_CLOSE_LABEL = "关闭通知"`。
- 规则：可见 ≤3，等待 FIFO ≤16，满时在补位后丢弃最早等待项（HostCleared、不播报、不触发动作）；模态期间只有无动作且无关闭按钮的信息型可显示/播报/计时，交互式等待项被跳过不阻塞信息型；可见可交互 Toast 在模态打开时冻结剩余时长进入暂缓区（≤3，不占 16 队列），模态全关后优先于等待队列恢复、不重播；悬停/焦点/窗口失活暂停，全部解除后从剩余继续；等待/暂缓不计时；动作只发一次 Action 并以 ActionTriggered 结束（同次移除不另发关闭事件）；关闭按钮/Esc → Dismissed；宿主清理对所有条目（已 Closing 按原原因，其余 HostCleared）；结束立即 Closing、不可交互并立即腾出可见名额补位，退场结束才移除（减少动态效果立即移除）；首次进入可见时 Announce 一次（live 由 tone 唯一决定），等待/暂缓/重显/丢弃/移除都不播报。
- 事件顺序（同一 tick）：上一 tick 的 Closing 到点 Removed → 可见超时（进入 Closing；退场为 0 时同 tick Removed）→ 按调用顺序消费投递句柄的 Push/Clear → 补位（暂缓项优先，再等待队列第一个可显示项；首次进入可见发 Announce）→ 等待队列超过 16 时丢弃最早等待项。`dismiss`/`activate_action` 结束后立即补位。
- 运行时顺序：每帧先 `tick(now)` 推进时间，再调用状态变化方法（悬停/焦点/窗口/模态/投递）；`next_deadline` 参与调度。Esc 仅在焦点位于 Toast 内时由运行时映射为该条的 `dismiss`。

### 13.6 公开原语（builder 名称冻结）

| 原语 | 构造与链式调用 | 节点 kind / children | 静态诊断 | M5 映射 |
| --- | --- | --- | --- | --- |
| `Popup<M>` | `Popup::new(trigger)` + `.open(bool)`（默认 false）、`.content(impl Into<Element<M>>)`（必填）、`.placement(OverlayPlacement)`、`.dismiss_on_outside_press(bool)`（默认 true）、`.focus_content(bool)`（默认 false）、`.on_open_change(impl Fn(bool) -> M + 'static)`、`.on_dismiss(impl Fn(DismissReason) -> M + 'static)` | `"popup"` / [trigger, content?] | 缺 content：「Popup 缺少内容」 | Popover 一一对应；Menu/Select 用 `focus_content(true)`（激活、roving、typeahead 由 M5 内容节点负责） |
| `Modal<M>` | `Modal::new(title, content)` + `.open(bool)`（默认 false）、`.description(impl Into<String>)`、`.show_close_button(bool)`（默认 false）、`.dismiss_on_escape(bool)`（默认 true）、`.dismiss_on_outside_press(bool)`（默认 true）、`.on_open_change(...)`、`.on_dismiss(...)` | `"modal"` / [content] | 空/空白标题：「Modal 标题不能为空（可访问名称来源）」 | Dialog：title 为可见标题兼可访问名称；可缺省的 body/actions 合成 content；关闭按钮名称「关闭」由 M5 渲染；初始焦点取 content 中首个可交互项（actions 顺序决定、破坏性动作放最后），也可用 `OverlayFocusPolicy::initial` 指定 |
| `Tooltip<M>` | `Tooltip::new(trigger, text)` | `"tooltip"` / [trigger] | 空/空白文本：「Tooltip 提示文本不能为空」 | M5 Tooltip 是同一原语的组件壳；可见性瞬态由 `TooltipState` 驱动；文本作为触发者 description，不抢焦点、不可交互、不拦截 Esc |
| `ToastHost<M>` | `ToastHost::new(state)` + `.on_remove(impl Fn(ToastId, ToastEndReason) -> M + 'static)` | `"toast-host"` / 无 | 无 | M5 ToastHost 是同一原语（可重导出/包装）；`Toast<M>` 转为 `ToastSpec<M>` 投递；Removed 事件映射 `on_remove` 消息，Action 事件直接发动作消息，Announce 映射 live region 子节点 |

- 所有原语对任意 `M: Clone + 'static` 实现 `From<...> for Element<M>`（`.into()`）；节点类型保持 `pub(crate)`，运行时用 `element.node().as_any().downcast_ref::<PopupNode<M>>()` 等分派。
- 回调组合：打开只发 `on_open_change(true)`（节点 `open_message`）；关闭请求由运行时凭 `DismissIntent` 调用节点 `dismiss_message(reason)`——设了 `on_dismiss` 只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`；原语不改业务 `open`，父层持有并在下一次渲染传回。
- `show` 只在首帧展示后调用（Opening → Open 同步建立焦点/语义）；`open` 后的布局测量 → `place_overlay` → 写回定位；锚点卸载调 `anchor_lost`；滚动、resize、布局变化、DPI 改变调 `reposition`。
- Toast 区域在 `OverlayHost` 中作为 `OverlayOptions::toast()` 条目：模态打开时运行时把 `interactive` 设为 false（信息型在模态下仍语义可见），无模态且存在可交互 Toast 时设回 true；可交互 Toast 的控件追加在窗口焦点顺序末尾（`visible_ids` 顺序，每条内先动作后「关闭通知」）。

