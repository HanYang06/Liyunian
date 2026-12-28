# 浮层平台无关模型与公开原语记录（overlays）

- 日期：2026-12-27
- 任务板：`task-45`「M4 浮层平台无关模型与公开原语：定位/层级/模态/生命周期/Toast 宿主」；Timeline `tree-d6410adbbe657be9 / m4-overlays-model`
- 分支 / worktree：`task/m4-overlays-model`（`D:/Project/Liyunian-worktrees/m4-overlays-model`），从 main `96f19bb` 切出。按 lead 节奏调整：实现与测试/自测完成后先回报，lead 快速审 diff 放行后再 `git rebase main` 并 `git merge --no-ff` 合入；本分支不中途 merge main。
- 性质：浮层子系统的**平台无关模型与公开原语**。不做 GPUI 绘制/事件、不做运行时挂载/宿主提升/输入路由（由 m4-overlays 接线与运行时任务消费本模型）；不新增 GPUI 依赖；不改 adapter/contract/paint/layout/interaction/focus/scroll/semantics 既有语义、根文件、任何基线。

## 1. 交付

- 新增 `gelv/ui/src/overlays.rs`（公开 `pub mod overlays` + 根重导出共享类型与四个原语；含模块文档、冻结 API、内部单元测试 8 个）。
- 新增纯 CPU 集成测试：
  - `tests/overlays_position.rs`（15）：四边/三对齐、翻转、交叉轴平移、面积最大兜底与并列取先、限宽限高与 `max_size`、锚点视口外/负/非有限/空安全区、分数 dp 与等比缩放、主题 token（`space.5` 16dp / `space.2` 4dp / `layer.*` 0/100/200/300）。
  - `tests/overlays_host.rs`（18）：有效排序与父链、模态/inert/输入链、嵌套模态、Toast 独立、生命周期（Opening/Open/Closing/finish/幂等/中断重开）、校验错误、策略与全部 DismissReason 唯一意图、防误触/锚点切换/遮罩、锚点丢失/重定位/`set_interactive`、焦点联动（trap/initial/归还/Esc/Tab 双向/嵌套/无 opener 回退/禁用 Esc）、Tooltip 状态。
  - `tests/overlays_toast.rs`（16）：可见 3/等待 16/溢出丢最早等待、模态规则与暂缓冻结/优先恢复不重播、4s/8s、暂停与恢复、减少动态效果、Closing/动作一次/关闭/清理、Announce 一次与 tone→live、重复文案独立、`next_deadline`。
  - `tests/overlays_elements.rs`（5）：公开调用形状与静态诊断（Popup 缺内容、Modal 空标题、Tooltip 空文本）、ToastHostState 句柄共享/清理、根重导出与非穷尽匹配。
- `tests/ui/pass_overlays_public_api.rs`（调用形状 pass 样例）与 `tests/ui/fail_overlays_private_node.rs` + `.stderr`（页面不能导入四个私有节点）；接入 `tests/compile_fail.rs`。
- `src/lib.rs`：`pub mod overlays`；根重导出 `DismissReason, Modal, OverlayAlign, OverlayPlacement, OverlaySide, Popup, ToastEndReason, ToastHost, ToastHostState, ToastId, ToastSpec, ToastTone, Tooltip`；模块文档条目。
- `tests/api_surface.rs`：`PUBLIC_FILES` 18 项（加 `overlays.rs`）、导出模块/根重导出快照、新增 `overlays_module_keeps_nodes_private_and_public_surface_frozen`（公开项冻结清单 + 节点/协议保持 `pub(crate)`）。
- 文档：[overlays.md](../../design/liyunian-gelv/overlays.md) 新增「13. 公开原语 API（冻结）」（共享类型、定位、层级/宿主、Tooltip、Toast 宿主、builder 表与 M5 映射、回调组合、运行时接线顺序）；`gelv/ui/README.md`（§1 交付/未做、§3 模块地图与计划清单、§10 限制与遗留、§11 根重导出与 `pub mod overlays`、§12 命令）；本记录。

## 2. 冻结的公开 API（详见 overlays.md §13）

- 共享类型：`DismissReason`（6 变体）、`OverlaySide`、`OverlayAlign`、`OverlayPlacement`（`new/side/align`，Default Bottom/Start）、`ToastEndReason`（4 变体）、`ToastId`（`value`/`new`）。
- 定位：`OverlayInsets`（`new/all/from_theme/sanitized`）、`PositionRequest`（公开字段 + `new/insets/gap/placement/with_theme/place`）、`PositionResult`（公开字段）、`place_overlay`。
- 宿主：`OverlayLayer`、`LayerValues`（`DEFAULT/from_theme/new/value` 与 getter）、`OverlayKey`、`OverlayState`、`OpenTrigger`、`OverlayFocusPolicy`（`new/scope/parent_scope/trap/opener/initial/move_focus/scope_for` + getter）、`OverlayOptions`（`popover/modal/toast/tooltip/new` + `parent/interactive/dismiss_on_escape/dismiss_on_outside_press/close_on_anchor_lost/focus` + getter）、`DismissIntent`、`OverlayInfo`、`OverlayHost`（`open/show/request_dismiss/request_dismiss_for_scope/close_descendants/finish_close/outside_press/anchor_lost/reposition/set_interactive`；`state/info/effective_order/topmost/topmost_modal/background_inert/chain/descendants/semantic_visible/accessible/inert_overlays/can_receive_input/interactive_overlays/pointer_target/scope_for/key_for_scope/layers`）。
- Tooltip：`TOOLTIP_SHOW_DELAY`（400ms）、`TooltipPhase`、`TooltipState`（`new/with_delay/hover_enter/hover_leave/focus_enter/focus_leave/escape/anchor_lost/tick/phase/next_deadline`）。
- Toast：`ToastTone`（`live`/`ALL`）、`ToastAction<M>`、`ToastSpec<M>`（`info/success/warning/danger/new` + `action/dismissible` + getter）、`IntoToastSpec<M>`、`ToastHostState<M>`（`new/push/clear` + Clone）、`ToastHostConfig`（4s/8s/90ms/reduced_motion；`with_*` 与 getter、`effective_exit`）、`ToastStatus`、`ToastInfo`、`ToastHostEvent<M>`（`Announce/Action/Removed`）、`ToastHostModel<M>`（`new/tick/next_deadline/set_hovered/set_focused/set_window_active/set_modal_open/activate_action/dismiss`；`visible_ids/waiting_ids/deferred_ids/closing_ids/toast/is_paused/config/is_modal_open`）、常量 `TOAST_MAX_VISIBLE=3`/`TOAST_WAITING_CAPACITY=16`/`TOAST_MAX_DEFERRED=3`/`TOAST_CLOSE_LABEL="关闭通知"`。
- 原语（`From<...> for Element<M>`，节点 `pub(crate)`）：
  - `Popup::new(trigger)` + `.open(bool)`、`.content(impl Into<Element<M>>)`、`.placement(OverlayPlacement)`、`.dismiss_on_outside_press(bool)`、`.focus_content(bool)`、`.on_open_change(impl Fn(bool)->M + 'static)`、`.on_dismiss(impl Fn(DismissReason)->M + 'static)`；节点 `PopupNode`（kind `"popup"`，children [trigger, content?]；缺内容诊断「Popup 缺少内容」）。
  - `Modal::new(title, content)` + `.open(bool)`、`.description(impl Into<String>)`、`.show_close_button(bool)`、`.dismiss_on_escape(bool)`、`.dismiss_on_outside_press(bool)`、`.on_open_change`、`.on_dismiss`；节点 `ModalNode`（kind `"modal"`，children [content]；空/空白标题诊断「Modal 标题不能为空（可访问名称来源）」）。
  - `Tooltip::new(trigger, text)`；节点 `TooltipNode`（kind `"tooltip"`，children [trigger]；空/空白文本诊断「Tooltip 提示文本不能为空」）。
  - `ToastHost::new(state)` + `.on_remove(impl Fn(ToastId, ToastEndReason)->M + 'static)`；节点 `ToastHostNode`（kind `"toast-host"`，无 children，无诊断）。
  - 节点上的 crate 内只读字段/访问器（`open/placement/dismiss_on_outside_press/focus_content/trigger/content/open_message/dismiss_message` 等）供运行时接线分派；回调规则：打开只发 `on_open_change(true)`；关闭请求设了 `on_dismiss` 只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`（每个关闭请求只发一个事件）。

## 3. 关键决定

- **定位安全区/间距 token：** 视口四周安全边距取 `space.5`（base.css 16dp）、锚点间距取 `space.2`（4dp）；`OverlayInsets::from_theme` 与 `PositionRequest::with_theme` 从已预热快照读取，系统安全区由调用方并入 `insets`（dp）。候选顺序：首选(side,align) 不平移 → 对侧不平移 → 首选交叉轴平移 → 对侧平移；"放得下"=完整落在安全区（含 EPS 1e-9）；都不行取与安全区可见交叠面积最大（并列取先）；放得下的候选直接采用（保留零尺寸候选原点），否则与安全区求交、无交集时给安全区原点零尺寸矩形。`max_size` = 安全区尺寸（限宽限高、内容内部滚动由 ScrollArea 承担）；非有限/负值统一归零；锚点允许在视口外；算法只用 dp，DPI/缩放由调用方换算。
- **有效排序：** 有效层 = max(自身层值, 父链层值)，按 (有效层值, 打开顺序) 升序；同层后开在上；子浮层总在父链之上（即使层 token 更小）；`effective_order` 含 Opening/Closing（绘制到 `finish_close`）。`topmost_modal` 取 Open 模态中有效顺序最高者。
- **语义可见与输入资格：** 语义可见 = Open 且（无模态 / 在最上层 Open 模态子树内 / Toast 层非交互信息型）；输入资格 = Open、`interactive`、语义可见，且非 Toast 位于"最上层可输入非 Toast 浮层 + 祖先链"（点击祖先内容区返回祖先）；Toast 独立于模态链，有模态时只有非交互信息型可见而不可输入；`background_inert` = 存在 Open 模态；`inert_overlays` 列出所有不在语义可见范围的条目（含 Opening/Closing/被模态阻挡/模态下的可交互 Toast）。Toast 区域是否可交互由 `set_interactive` 动态切换（模态打开时运行时设 false，信息型仍语义可见；模态关闭且存在可交互 Toast 时设回 true）。
- **生命周期：** `open` 校验 key/模态与 trap 一致性/父存在不成环（可读中文 UiError，不改宿主）并登记 Opening；Opening/Open 再 `open` 幂等（只写回锚点/定位，不改顺序/策略/触发来源）；Closing 再 `open` 中断退场（新打开顺序、清原因、换触发来源、不叠加实例）；`show` 在首帧展示后进入 Open 并建立焦点作用域；`request_dismiss` 仅对 Opening/Open 生效、按策略过滤 Escape/OutsidePress/AnchorLost（TriggerActivated/CloseButton/Programmatic 总是允许）、记录原因、`close_scope` 归还/回退、每个打开周期只返回一个意图；Closing 不可输入/不可语义可见；`finish_close` 移除；`reposition` 不改状态/顺序/焦点（Closing 也可更新定位）。
- **子浮层关闭：** `request_dismiss` 只关指定浮层；`close_descendants` 对 Opening/Open 子条目（含孙层）自上而下以 Programmatic 生成意图；运行时先取子意图再关父，每个浮层只收到一次关闭事件。焦点作用域父链缺省取父浮层作用域（嵌套浮层的焦点作用域随之嵌套）。
- **防误触：** `outside_press(point, press_sequence)` 以最上层输入链为准：链上任一 Pointer 打开序列等于本次 press 序列 → None（同一次 press 的按下/释放不触发外部关闭，锚点同理）；点在链顶层内容或任一可输入浮层/Toast 表面 → None；点在链上非模态浮层锚点 → TriggerActivated（模态锚点按遮罩处理，避免把背景触发者当切换关闭）；否则最上层允许外部点击关闭 → OutsidePress（模态即遮罩点击），禁止时 None。点锚点切换关闭由 `TriggerActivated` 表达；打开那次 press 的 release 与后续新 sequence 的 press 由运行时递增序列区分。
- **焦点联动（与 focus.rs 的实际接点）：** 模态 `trap(true)` + opener + initial（缺省首成员）经 `FocusModel::open_scope`；非模态 `move_focus(true)`（Menu/Select/`focus_content(true)`）同样进入内部，`move_focus(false)`（Popover 默认/Tooltip）只 `register_scope` 不移动焦点；Tooltip 不设 opener，因此 Esc 不被 Tooltip 拦截。`KeyDispatcher` 对模态内焦点返回顶层模态作用域（`overlay_scope_for_focus` 既有语义），对非模态浮层内焦点返回该浮层作用域；为满足 overlays.md §5.2，`request_dismiss_for_scope` 再按当前焦点所在**最近浮层作用域**解析：Dialog 内 Select 打开时第一次 Esc 关闭菜单（归还菜单 opener，仍在对话框内），第二次 Esc 关闭对话框（归还页面触发者）；未改 focus.rs。Esc → `DismissReason::Escape`；非模态 Tab 离开 → `DismissReason::Programmatic`（DismissReason 无 TabOut 变体）。模态禁用 Esc：KeyDispatcher 仍消费 Esc 但无命令，`request_dismiss(Escape)` 返回 None。无 opener/opener 失效时走 FocusModel 回退（窗口默认/最近合法祖先）。
- **Tooltip：** hover 延迟 400ms（设计未给数值，本任务冻结为 `TOOLTIP_SHOW_DELAY`，可 `with_delay` 覆盖）；重复 hover_enter 不重置；键盘焦点立即显示（延迟中途焦点进入立即显示并取消截止）；离开/失焦/Esc/锚点丢失立即隐藏；Esc 后不自动重显（下一次进入事件重新触发）；同一时间最多一个 Tooltip 由运行时协调。Tooltip 原语没有 open 属性/回调；条目的隐藏由运行时按 TooltipState 程序化关闭（Esc 在 Tooltip 条目上不走 DismissIntent）。
- **Toast 宿主模型：** 投递句柄入队 `Push/clear` 操作（保持调用顺序），宿主在 `tick` 消费；时间只在 `tick(now)` 推进。`tick` 事件顺序：上一 tick 的 Closing 退场到点 Removed → 可见未暂停条目超时（进入 Closing；退场为 0 同 tick Removed）→ 按调用顺序消费投递操作（Clear 移除全部：已 Closing 按原原因、其余 HostCleared；不播报/不动作）→ 补位（暂缓项优先仅无模态时，再等待队列第一个可显示项；首次可见发 Announce）→ 等待队列超过 16 时才丢弃最早等待项（补位之后约束，避免同 tick 连续投递时误丢本应先显示的项）。`dismiss`/`activate_action` 结束后立即补位。暂停（悬停/焦点/窗口失活）在 `tick` 计算 elapsed 时生效，全部解除后从剩余继续；等待/暂缓/暂停不计时；减少动态效果只把有效退场时长置 0，不改计时与暂停。动作只发一次 `Action` 并以 ActionTriggered 结束（退场结束的 Removed 带 ActionTriggered，不另发用户关闭事件）；关闭按钮/Esc → Dismissed；等待/暂缓不可关闭，Esc 只在焦点位于 Toast 内时由运行时映射为该条 `dismiss`。`next_deadline` 取可见未暂停条目的剩余、Closing 退场剩余与（有待处理投递操作时的）当前时刻中的最早者。可见堆叠/等待/暂缓按到达序号排序（视觉自上而下=最早→最新=焦点顺序）。
- **Toast 与 M5 映射：** M5 `Toast<M>` 是内容壳，转成 `ToastSpec<M>` 后投递；契约 `ToastHostState::push(&self, toast: Toast<M>)` 因跨 crate 孤儿规则不能由 M5 为 `From<Toast<M>> for ToastSpec<M>`（`ToastSpec` 为外部类型且类型参数未覆盖），本模块提供本地 trait `IntoToastSpec<M>`（`ToastSpec` 恒等实现；M5 在自己 crate 为 `Toast<M>` 实现后可直接 `state.push(toast)`，或组件内转成 spec 再投递）。M5 `ToastHost<M>` 与 M4 `ToastHost<M>` 同名但分属不同 crate，可重导出/包装；`on_remove`、动作消息、live 播报由运行时按 `ToastHostEvent` 分发（Announce → 预建 polite/assertive live region 子节点；Action → 动作消息；Removed → `map(id, reason)` 消息）。Toast 区域在 `OverlayHost` 中作为 `OverlayOptions::toast()` 条目；可交互 Toast 控件追加在窗口焦点顺序末尾（`visible_ids` 顺序，每条内先动作后「关闭通知」）；`TOAST_CLOSE_LABEL` 固定为「关闭通知」。
- **Modal 初始焦点：** `Modal` 只携带标题/内容/关闭策略/回调；初始焦点由运行时按 content/actions 的首个可交互项（`OverlayFocusPolicy::initial` 可指定，缺省首成员）交给 FocusModel；M5 Dialog 负责可见标题、关闭按钮「关闭」、body/actions 合成 content。
- **AccessibleName 接点：** m4-layout 的 `src/accessible_name.rs` 尚未合入 main；本模块标题/提示文本参数用 `impl Into<String>`（Popup 无文本；Modal title/description、Tooltip text），合入后由 M5 转换或在接线任务改为 `impl Into<AccessibleName>`，`modal` 的诊断文案保持「Modal 标题不能为空（可访问名称来源）」。

## 4. 测试与自测结果

- `cargo fmt --all -- --check`：通过（最终树复跑）。
- `cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings`：通过。
- `cargo test -p gelv-ui --lib overlay`：8/8 通过（节点诊断/回调优先级/kind/children/Toast tone/spec/常量名）。
- `cargo test -p gelv-ui --test overlays_position`：15/15；`overlays_host`：18/18；`overlays_toast`：16/16；`overlays_elements`：5/5；`api_surface`：12/12；`compile_fail`：全部样例通过（新增 `fail_overlays_private_node` 4 个 E0603 + `pass_overlays_public_api`，`.stderr` 已审阅）。
- 全量 `cargo test --workspace --locked` / workspace clippy / `cargo deny check` 由 lead 在成批合并后统一运行（按 lead 节奏调整）；未改任何基线，未改根 Cargo.toml/Cargo.lock。

## 5. 与运行时接线任务的交接

- 运行时（同 crate）遍历元素树：`element.node().kind()` 为 `"popup"/"modal"/"tooltip"/"toast-host"`，用 `as_any().downcast_ref::<PopupNode<M>>()` 等取节点；节点字段/访问器 `pub(crate)`（`children()`：Popup [trigger, content]；Modal [content]；Tooltip [trigger]；ToastHost 无）。节点约二十个字段/方法标了 `#[allow(dead_code)]` 等待接线消费。
- 每窗口持有 `OverlayHost`、`FocusModel`、`ToastHostModel`（由元素树中的 `ToastHostState` 构造）与 `TooltipState` 表；渲染按 `effective_order` 自下而上绘制；按 `info()` 的定位矩形布局；按 `semantic_visible/inert_overlays/can_receive_input` 同步语义树。
- 指针：先 `outside_press(point, press_sequence)`（适配层按下/释放共用同一序列，跨 press 递增）；返回 Some 意图时消费本次 press，否则按 `pointer_target(point)` 路由；`background_inert()` 时不把点击交给页面。键盘：`KeyDispatcher::dispatch` 的 `KeyCommand::DismissOverlay { scope }` → `request_dismiss_for_scope`（Esc/非模态 Tab 离开）；关闭父浮层前先 `close_descendants`；焦点归还由 FocusModel 完成。
- 生命周期：`open` 后测量（按 `PositionRequest::with_theme/place_overlay`，把 `max_size` 作为测量上限）→ 首帧展示后 `show`；退场动效结束 `finish_close`；锚点卸载 `anchor_lost`；滚动/resize/布局/DPI 变化 `reposition`（不改状态/焦点）。模态/非模态的 OverlayOptions 与 `OverlayFocusPolicy`（opener 指向触发者 FocusId、initial 可选、move_focus/focus_content）由运行时映射。
- Toast：每帧先 `tick(now)` 再处理输入/投递；`next_deadline` 参与调度；`set_hovered/set_focused` 由指针命中/焦点变化驱动；`set_window_active` 由窗口失活/最小化驱动；`set_modal_open` 由 `OverlayHost::background_inert()` 驱动，并相应 `set_interactive` Toast 区域；事件映射：Announce → live region 子节点（消息是唯一文本；tone 决定 polite/assertive）、Action → 动作消息、Removed → 节点 `on_remove_message` 的 `map(id, reason)` 消息；可交互 Toast 的控件追加在窗口焦点顺序末尾（每条先动作后关闭），模态期间不存在可交互 Toast；Esc 在焦点位于 Toast 内时映射为该条 `dismiss`。Toast 的视觉效果（elevation.overlay、角位 bottom-end、最大宽度、可见条数按可用高度减少、进入/退场用 `StandardTransition::ToastEnter/ToastExit`）由接线任务与 M5 完成。
- 语义/无障碍：语义附着（触发者 expanded/controls、Tooltip 作为 description、Modal 名称与描述、Toast live region 预建与消息子节点、Toast 组 name=消息文本、图标隐藏、按钮名「动作 label」/「关闭通知」）随触点/语义任务接线；本模块只提供可见性/输入资格与消息事件。
