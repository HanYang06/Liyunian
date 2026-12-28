# 滚动与虚拟化

相关文档：[layout-responsive.md](layout-responsive.md) · [box-model.md](box-model.md) · [focus-keyboard.md](focus-keyboard.md) · [accessibility.md](accessibility.md)

## 1. 滚动与虚拟化子系统

滚动与虚拟化子系统负责大内容在有限视口里的浏览：滚动容器、滚动条、滚动定位、滚动锚定，以及把大列表里真正需要绘制的项控制在视口附近的虚拟化契约。它属于原语层和运行契约，服务于页面里的 `ScrollArea`、`VirtualList` 以及以后复用同一契约的表格、树与看板等复杂组件。

它不定义页面级滚动布局，不定义表格、树与看板的业务行为，也不负责富文本或 HTML 渲染的内部排版。平台无关模型与公开句柄位于 `gelv_ui::scroll`，`VirtualList` 的公开构建器与运行时内核位于 `gelv_ui::virtual_list`（`gelv_components` 根重导出 `ScrollArea`、`VirtualList` 及相关共享类型）；运行时接线在 `runtime_scroll`、`scroll_wiring`、`runtime` 与 `adapter/scroll` 中完成。

## 2. ScrollArea

`ScrollArea` 是一个可滚动视口：同一时间可沿纵向、横向或两个方向滚动，应用中最常见的是纵向。视口盒开启裁剪（见 [box-model.md](box-model.md)），内容沿滚动轴使用无界或足够的可用空间测量，因此内容可以比视口大。内容尺寸与视口尺寸比较得到最大偏移；状态中的偏移始终夹在 0 到最大偏移之间，内容缩短导致偏移越界时按新的最大值收敛。滚动条属于 `ScrollArea`，不拥有独立布局行；绘制或隐藏滚动条不引起内容重排或横向抖动。每个实例有显式 `ScrollState` 句柄，记录偏移、方向、最大范围、是否正在拖动等；没有全局滚动状态。

`ScrollArea<M>` 的公开构造：`ScrollArea::new(state: ScrollState)`、`.axis(ScrollAxis)`（默认 `Vertical`；`ScrollAxis` 为 `Vertical`/`Horizontal`/`Both`）、`.scrollbar(ScrollBarVisibility)`（默认 `Auto`；`Auto`/`Always`/`Hidden`）、`.width(SizeRule)`/`.height(SizeRule)`（默认 `Fill(1)`）、`.on_scroll(M)`、`.child(impl Into<Element<M>>)`（内容槽必填，缺失时 `validate()` 返回「ScrollArea 缺少内容」）。`ScrollArea` 是一个 `Element<M>` 节点（`kind = "scroll"`，`children()` 返回内容元素，至多一个）。视口使用 `Fixed` 或 `Fill`；`Fill` 在无确定可用空间的父轴上报告布局溢出诊断 `Overflow.unbounded_fill`，`Hug` 对滚动视口按 Box 的零内容 Hug 规则取 0 尺寸并受父约束下限夹取，两种情形都不静默猜尺寸。滚动轴的可用空间为无界，非滚动轴固定为视口尺寸：`Vertical` 内容的宽度等于视口宽度、高度无界；`Horizontal` 内容的高度等于视口高度、宽度无界；`Both` 两轴都无界。

运行时把 `ScrollArea` 降为一个开启 `clip(true)` 的滚动占位盒，宽高规则取自节点，子项是内容 lowering 的结果（内容在 lowered 树中的路径是占位盒路径加 `[0]`）。占位盒的 `ChildLayout` 是 `runtime_scroll::ScrollViewportLayout`：`measure` 报空，占位盒尺寸只由自身宽高规则决定，滚动内容不参与外层 Box 的 Hug 或溢出诊断；`arrange` 是滚动布局的唯一入口，先写入轴与滚动条策略，再按内容约束排布内容、经 `set_metrics(viewport, content)` 把视口与内容尺寸写回共享 `ScrollState`（偏移由模型统一夹取），然后按 `content_box.origin - offset` 平移 laid 内容子树并把全部几何矩形、基线与命中矩形裁到视口和祖先裁剪的交集。内容尺寸等于滚动轴的自然尺寸乘非滚动轴的视口尺寸，`Both` 两轴都取自然尺寸。布局后运行时对每个挂载点解析 `ScrollAreaFrame`（共享句柄、本帧 `ScrollGeometry`、显隐策略、有效可见区域 `visible_rect`、占位盒 `box_path`、元素身份键、所属 laid 树）并生成 `ScrollBarLayer` 供适配层绘制滚动条 overlay；滚动条不进入内容布局或内容命中区。

### 2.1 偏移与滚动状态

`ScrollState` 是父层持有的共享句柄，内部用 `Arc<Mutex<ScrollInner>>` 保存全部状态，克隆共享同一份偏移、目标、视口、内容、最大范围、轴、动画、锁定、链参与、滚动条显隐策略、拖动与活动记录；互斥锁中毒时取回内部值（临界区不留下半改状态），没有全局滚动状态。偏移、视口、内容与几何都以逻辑单位 dp 表示：x 向右、y 向下，原点在内容左上角，视口从 `offset` 开始显示内容。

偏移始终夹在 `[0, max]`，`max = (content - viewport).max(0)` 按轴分别计算，非活动轴的偏移与最大范围恒为 0。`set_axis`、`set_metrics`、`set_viewport`、`set_content_size` 都经同一 `reconcile_bounds` 收敛：重算最大值、夹取偏移与目标、对进行中的动画终点重新夹取（终点与当前偏移重合时结束动画）。输入净化规则是：尺寸分量非有限或负按 0，偏移中的 NaN 按 0，无穷经夹取收敛到边界。`target()` 在有程序化动画时是动画终点，否则等于当前偏移。

程序化滚动（`scroll_to`、`scroll_to_top`、`scroll_to_bottom`、`scroll_to_animated`、`scroll_rect_into_view`、绝对命令，以及虚拟列表的按 key/index 定位）与用户滚动（`scroll_by`、`scroll_chain`、`scroll_by_key`、滚动条按下与拖动）都只走内部同一组偏移更新助手，没有第二份偏移。`scroll_locked` 只阻止用户发起的滚动（`scroll_by`、滚动链、键盘、滚动条按下与拖动）；程序化滚动（含焦点滚入与虚拟列表定位）不受锁影响。`chain_enabled` 为假时容器被 `scroll_chain` 与 `scroll_by_key` 跳过，直接 `scroll_by` 仍可用（锁定仍会阻止它）；这两项都是原语选项，页面不私自截断链。

`scroll_to` 立即落到目标并打断动画；`scroll_to_top` 与 `scroll_to_bottom` 只改纵向、保留横向偏移；`scroll_by` 返回未消费的剩余量，供滚动链传给外层。`scroll_rect_into_view(content_rect)` 把内容坐标中的矩形以最小必要滚动滚入视野：完全可见时不滚，否则只滚到刚好露出对应边缘、不居中；比视口大的矩形只露出顶部或左缘；非有限矩形忽略。它是程序化定位，会打断进行中的动画，不受锁影响。

程序化动画由 `scroll_to_animated(target, tokens, reduced_motion, now)` 启动：距离取两轴位移绝对值的最大值，时长从 `StandardTransition::ScrollTo` 的 `fast` 起步、在 `SCROLL_TO_FULL_DISTANCE`（480dp）内按距离线性增长到 `deliberate` 上界（基础主题 `fast` 90ms、`deliberate` 320ms），缓动取该过渡的 `standard` 曲线。目标等于当前偏移、减少动态效果或时长为 0 时立即落到目标并返回 `false`。`advance(now)` 用注入时钟推进：progress 为 elapsed/duration 经曲线采样后插值并夹取，到达或超过终点落到目标并结束动画，时钟倒退按进度 0，无动画返回 `false`。新的 `scroll_to_animated` 从当前偏移续接并打断旧动画；`scroll_to`、`scroll_rect_into_view`、`scroll_by` 与滚动条按下都打断动画；`cancel_scroll_animation` 停在当前位置并把目标对齐到当前偏移。动画结束时刻通过 crate 内的 `animation_end` 并入运行时下一帧截止时间。

### 2.2 公开句柄与滚动模型 API

`gelv_ui::scroll` 的公开入口（`ScrollArea`、`ScrollState`、`ScrollAxis`、`ScrollBarVisibility`、`ScrollAlign`、`VirtualItemHeight`、`VirtualListState` 从 crate 根重导出并进入 `gelv_components`；其余模型类型位于 `gelv_ui::scroll` 模块路径）如下。

- 常量：`SCROLLBAR_IDLE_DELAY` = 1000ms（滚动条空闲淡出延迟）、`STICK_TO_BOTTOM_TOLERANCE` = 0.5dp（贴底容差）、`SCROLL_TO_FULL_DISTANCE` = 480dp（ScrollTo 满时长距离）。
- `ScrollAxis`（`#[non_exhaustive]`）：`Vertical`、`Horizontal`、`Both`，`scrolls_vertical()` 与 `scrolls_horizontal()`。`ScrollBarVisibility`（`#[non_exhaustive]`）：`Auto`、`Always`、`Hidden`。`ScrollAlign`（`#[non_exhaustive]`）：`Start`、`Center`、`End`、`Nearest`；`Nearest` 是最小必要滚动，已完全可见时不滚。`VirtualItemHeight`（`#[non_exhaustive]`）：`Fixed(Token<Length>)` 与 `Estimated(Token<Length>)`，`fixed`/`estimated` 构造。
- `ScrollState`（`Clone`、`Default`、`Debug`）：`new`；查询 `offset`、`target`、`max_offset`、`viewport`、`content_size`、`axis`；尺寸与轴 `set_axis`、`set_metrics`、`set_viewport`、`set_content_size`；滚动 `scroll_to`、`scroll_to_top`、`scroll_to_bottom`、`scroll_by`、`apply_command`、`scroll_rect_into_view`、`scroll_to_animated`、`advance`、`is_animating`、`cancel_scroll_animation`；锁定与链 `set_scroll_locked`、`is_scroll_locked`、`set_chain_enabled`、`is_chain_enabled`；滚动条 `scrollbar_geometry`、`scrollbar_press`、`scrollbar_drag_to`、`scrollbar_release`、`is_dragging_scrollbar`、`set_scrollbar_visibility`、`scrollbar_visibility`、`note_scrollbar_activity`、`set_scrollbar_pointer_near`、`scrollbar_presence`。
- 命令与键：`ScrollCommand::{By, To, ToTop, ToBottom, LineUp, LineDown, LineLeft, LineRight, PageUp, PageDown, Home, End}`（`#[non_exhaustive]`）；`ScrollCommandOutcome { changed, leftover }`；`ScrollKey::{ArrowUp, ArrowDown, ArrowLeft, ArrowRight, PageUp, PageDown, Home, End}` 的 `command()` 映射到对应命令。`By`/`Line*`/`Page*` 是相对量（行步长净化为非负有限，Page 使用容器视口高度），`To*`/`Home`/`End` 是绝对量（`Home`/`End` 只作用于纵向并保留横向偏移，leftover 为 `(0, 0)`）；锁定、到边界或轴不活动时 `changed = false`。
- 滚动条模型：`ScrollBarOrientation::{Vertical, Horizontal}`、`ScrollBarPart::{Thumb, Track}`、`ScrollBarPressOutcome::{ThumbDragStarted, TrackPage { changed }, Outside, Ignored}`（`consumes_pointer()` 仅在 `Outside` 时为假）；`ScrollBarGeometry { orientation, track, thumb, track_length, thumb_length, min_thumb_length }` 与 `hit_test(point) -> Option<ScrollBarPart>`（先 thumb 后轨道）；`ScrollBarPresence { visible, opacity, fading }`。
- 链与键盘：`scroll_chain(states: &[ScrollState], delta: Point) -> Point` 返回未消费剩余量；`scroll_by_key(states: &[ScrollState], key: ScrollKey, line_step: f64) -> Option<usize>` 返回消费该键的容器下标或 `None`。
- 虚拟列表模型：`ScrollRequestStatus::{Idle, PendingCorrection, Completed, CancelledMissingKey, CancelledOutOfRange, Cancelled}`（`Default` 为 `Idle`）；`FixedItemKind::{Focus, Ime, OverlayAnchor}`；`ScrollError::{DuplicateKey { first, second }, UnknownKey, IndexOutOfRange { index, count }}`（`Display` 文本分别是「VirtualList key 重复：index {first} 与 index {second}」「VirtualList 中不存在该 key」「VirtualList index {index} 越界（共 {count} 项）」，并实现 `std::error::Error`）；`VirtualAnchor<K> { key, viewport_offset }`；`RealizedItems`（`range()`、`fixed()`、`contains(index)`、`count()`、`is_empty()`、`iter()`、`indices()`）；`VirtualListSemantics { total, active_index, selected_index, realized }`（`container()`、`item(index)`、`active()`、`selected()` 返回 `semantics::Collection`）。

### 2.3 布局、挂载与运行接线

运行时按 lowering 预序登记每个 `ScrollArea` 的 `ScrollMount`：共享句柄、显隐策略、`on_scroll` 消息模板、占位盒的 `box_path`、元素身份键 `key`、所属 laid 树 `tree`、滚动区域焦点目标所属作用域 `scope` 与最近可聚焦祖先 `parent_focus`；外层先于内层登记，嵌套滚动的链与通知下标依赖此序。`ScrollAreaFrame` 每帧由挂载点与占位盒布局结果构造，`visible_rect` 是视口与祖先滚动区域可见区域的交集，预序排列（外层在前、内层在后）。`ScrollAreaFrame` 的 `overlay` 标记与 `box_path` 用于区分基础树与浮层内容的 laid 树。

一帧内的运行顺序是：重建后布局前 `note_programmatic` 观察 `update` 或父层对共享句柄的直接修改（偏移变化记滚动条活动与 `on_scroll` 变化，首次遇到的句柄以变化前的偏移为基线）→ `advance_animations` 推进程序化动画 → 布局（占位盒排布写回视口、内容与偏移；布局夹取后的 `sync_areas` 刷新 pending/基线，纯布局夹取不产生 `on_scroll`）→ 输入处理（滚轮、键盘、滚动条按下/拖动/释放、焦点滚入）→ 帧末 `take_scroll_messages` 对每个区域 `flush_frame` 按挂载点的 `on_scroll` 模板克隆消息，并在 `end_frame()` 之后经 `MessageSender` 入队以触发下一帧唤醒。

`on_scroll` 由每个滚动区域一个 `ScrollNotifier` 节流：只在该句柄的偏移相对上次已通知值实际变化时记 pending，回到已通知值则撤销 pending；纯布局导致的偏移收敛不调用 `note_change`，不触发通知；已有 pending 时布局后的 `sync` 与 `flush` 把待通知偏移刷新为布局后的最终偏移。每帧末 `flush` 至多返回一条通知（一帧至多一条），通知的 `offset` 始终等于发出时 `state.offset()`，因此最后一次触发后 `state.offset()` 等于最终偏移；`final_offset = !state.is_animating()` 表示发出时是否没有进行中的程序化动画。节流状态机支持可选的时间窗（距上次发出不足窗口时保留 pending 并由 `next_deadline` 给出窗口到期时刻），运行时以帧节流方式调用（窗口为 `None`），帧末至多一条消息。节流状态按 `ScrollState::handle_id`（`Arc` 数据指针）跨重建绑定到父层持有的句柄，挂载树消失后的记录在 `prune` 中清理。

`next_deadline` 取状态层过渡截止与滚动运行时（滚动条淡出、程序化动画结束、`on_scroll` 时间窗到期）的较早者；空闲为 `None`。适配层只对晚于当前时刻的截止时间预约定时刷新，`deadline == now` 的淡出结束当刻由推进时钟的一侧或当帧负责，避免自重绘循环。

## 3. 输入与滚动链

鼠标滚轮、触控板、拖动滚动条、键盘（方向键、PageUp/PageDown、Home/End，按焦点上下文）以及程序化滚动都驱动同一个偏移。在嵌套滚动里，方向键等键先由当前焦点控件消费；未被消费的键才沿焦点/祖先关系交给滚动，一次操作不会同时滚两个父容器。

### 3.1 滚轮、触控板与滚动链

滚轮与触控板增量由适配层归一化为逻辑像素，按指针位置进入滚动链。`wheel_delta_dp` 把逻辑像素除以有效 app 缩放得到 dp（缩放非法按 1，非有限分量按 0，+y 向下、+x 向右）；`apply_wheel` 把 dp 交给 `scroll_chain`，每个真正消费了偏移的容器由 `ScrollState::note_scrollbar_activity(now)` 记一次活动，运行时再对偏移变化的句柄调用 `note_change`。

指针下存在多行文本输入且该输入持有内部 `ScrollState` 时，滚轮先滚输入内部：内部消费后的剩余 dp 按缩放还原为逻辑像素，再交给外层滚动链，与嵌套 `ScrollArea` 共用「到边界把剩余量传给外层」的规则。

指针下的滚动链由 `scroll_chain_for_point` 给出：所有 `visible_rect` 包含指针的区域按预序倒序排列，即最内层最先、依次到外层；没有区域包含指针时链为空，滚轮不滚动任何容器。`scroll_chain` 对每层按轴独立消费：某轴到达边界后的剩余量继续传给外层，横向与纵向分别判断，一个轴不能滚不妨碍另一个轴；锁定或不参与链的容器被跳过，剩余量原样传给下一层；全部耗尽后返回剩余量，不反弹、不发散，v0 没有弹性回弹。

### 3.2 键盘滚动

滚动区域本身是焦点目标：`sync_focus` 为每个活跃滚动区域注册 `FocusTarget`，焦点 id 为 `scroll:<handle>`，标签「滚动区域」，`scrollable(true)`，默认 `focusable` 与 `tab_stop` 为真；注册顺序在 `Pressable` 目标之后、文本输入之后、外层区域在内层区域之前。焦点在该目标上时，焦点模型把 Plain 方向键、PageUp/PageDown、Home/End 作为 `KeyCommand::Scroll` 消费而不用于焦点或 roving 移动；运行时把该命令送入 `scroll_key_command`：按滚动目标找到区域，`scroll_chain_for_area` 给出该区域自身与视口包含其原点的祖先（最内层在前），`key_scroll_in_chain` 只让链上第一个能真正改变偏移的容器消费一次（到边界、轴不活动、锁定或不参与链的容器被跳过）。方向键按行步长滚动，行步长取 `resolve_text_style(theme, Body, Primary).line_height`；PageUp/PageDown 使用各容器自己的视口高度；Home/End 到纵向首尾并保留横向偏移。链上没有容器能改变偏移时该命令不产生滚动，也不产生额外的帧请求。

### 3.3 焦点与编辑器滚入

焦点进入被遮挡的控件或键盘移动活动项时，让该控件或项以最小必要滚动进入视野，已完全可见时不滚，不做无条件居中。运行时只在焦点目标变化的那一帧触发一次（`last_focus_reveal` 记录上次处理的目标）：`reveal_focused_target` 取当前焦点对应的活动 `Pressable` 目标，基础树目标用最终 laid 树的 `border_box`，浮层内容目标用内容 laid 树的 `border_box` 加宿主表面矩形与 `space.4` 内边距换算为窗口坐标（宿主处于 Opening/Open 时才滚入）；再按共享句柄把滚动帧对回挂载点，占位盒路径是目标路径前缀、且属于同一 laid 树（`mount.tree` 相等）的滚动区域构成祖先链，链按路径长度从长到短排列（最内层在前）。`ScrollRuntime::reveal_rect` 对链上每个区域把目标矩形换算为内容坐标（`点 - 视口原点 + 当前偏移`）并调用 `scroll_rect_into_view` 做最小必要滚入；内层滚动后目标在屏幕上的位置随偏移反向移动，换算给外层前先调整矩形，因此外层只滚让目标可见所需的最小量。偏移改变的容器记录滚动条活动与 `on_scroll` 变化，`layout_frame` 据此在本帧内再跑一轮「求值 → lowering → 布局」收敛（总轮数受 `MAX_MOUNT_PASSES` = 4 限制）。

文本输入的光标滚入由文本输入运行时按同一协议处理：`reveal_focused_text_input` 用当帧塑形环境取光标矩形（窗口坐标），用输入自身内容盒裁剪（被 `max_rows` 上限裁掉的光标不滚）；祖先滚动链按「同一 laid 树且占位盒内容路径 `box_path + [0]` 是文本输入盒路径前缀」筛选并按深度排序，再调用 `ScrollRuntime::reveal_rect`。多行文本输入超出最大行数的内部滚动由文本输入运行时按 owner 的 `ScrollState` 维护（光标跟随、内容与宽度变化时更新），本协议只处理外层 `ScrollArea` 链。浮层内容内的 `ScrollArea` 帧在宿主定位后换算为窗口坐标并追加到 `scroll_frames`（排在基础树帧之后），其焦点目标 `scroll:<handle>` 带浮层或非 roving 组作用域与可聚焦祖先，因此 Modal 陷阱的 Tab 循环包含内容滚动目标，内容内 `Pressable`、`TextInput` 与滚动目标也按同一 `reveal_rect` 协议滚入。

## 4. 滚动条

### 4.1 模型与外观

滚动条是 overlay：几何由调用方给定的轨道矩形（通常贴视口右缘或下缘、不占内容布局）与最小可拖动长度算出，显隐、拖动与滚动都不改变视口、内容、最大范围或内容宽度。轨道矩形、内缩与厚度来自布局与主题：`ScrollBarOverlaySpec::from_theme` 取厚度 `space.3`（基础主题 8dp）、内缩 `space.1`（2dp）与最小可拖动 thumb 长度 `size.hit.min`（24dp）；纵向轨道贴视口右缘内侧，横向轨道贴视口下缘内侧。

`ScrollState::scrollbar_geometry(orientation, track, min_thumb_length)` 在该轴不可滚动（最大偏移不大于 0）或轨道主轴长度非正时返回 `None`；否则 `thumb_len = clamp(track_len × viewport / (viewport + max), min_thumb, track_len)`，thumb 起点是轨道起点加 `offset / max × (track_len - thumb_len)`（可移动余量为 0 时停在轨道起点）。`ScrollBarGeometry::hit_test` 先 thumb 后轨道。`scrollbar_press(geometry, point)`：按在 thumb 上开始拖动，记录抓取点、方向、轨道与 thumb 长度并打断进行中的程序化动画，本次按下不滚动；按在轨道上朝按下点方向按一页（视口主轴长度，视口为 0 时用最大偏移）滚动；按在轨道外返回 `Outside`；滚动被锁定返回 `Ignored`（不滚动但仍消费指针）。`ScrollBarPressOutcome::consumes_pointer()` 对非 `Outside` 结果为真，指针接线层不把滚动条上的按下传给内容选择或文本选中。

`scrollbar_drag_to(point)` 按按下时的抓取点把指针位置线性映射到该轴偏移并夹到 `[0, max]`；指针离开轨道或窗口仍继续映射，离开轨道后夹到端点；只改拖动轴；锁定时不移动但保留拖动状态；非有限坐标返回 `false`。`scrollbar_release()` 释放拖动并返回之前是否在拖动；`is_dragging_scrollbar()` 查询拖动状态。指针捕获由运行时与指针模型持有，窗口级捕获保证拖出窗口后仍收到移动与释放事件。

外观完全来自语义 token：轨道为 `color.border.subtle` 乘 `opacity.4` 的透明度系数（基础主题 0.5）作半透明底，thumb 为 `color.border.strong`，圆角取 `radius.full` 并夹到 `min(宽, 高) / 2` 形成胶囊；轨道与 thumb 的 alpha 再乘当前 `ScrollBarPresence.opacity`。矩形按物理像素网格吸附（四边分别取整）并裁到滚动区域的有效可见区域；`Hidden`、不可见、透明度不大于 0 或没有滚动条几何时不生成层。滚动条可以视觉隐藏，但不让鼠标用户无法发现内容可滚动；`Hidden` 仍保留滚轮与键盘滚动，必要时滚动条保持轻微可见。滚动条在内容、文字与焦点环之后绘制，不随内容滚动；嵌套滚动条层按内层在前、外层在后的顺序绘制。`ViewGeometry::scrollbars()` 以 `ViewScrollbarGeometry` 报告基础树滚动区域的滚动条条目：路径 `<area>#scrollbar-v` 或 `<area>#scrollbar-h`，字段 `area`、`orientation`、`track`、`thumb`、`clip_rect`、`visible`、`opacity`；纵向在前、横向在后，不可滚动轴没有条目，浮层内容内滚动条不在此列（由 `overlays()` 与内容场景几何报告）。

### 4.2 显隐、淡出与帧调度

`scrollbar_presence(now, tokens, reduced_motion)` 是纯查询：`Always` 恒显示，`Hidden` 恒隐藏，`Auto` 在拖动中或指针靠近时完全显示；否则从最后一次活动起空闲 `SCROLLBAR_IDLE_DELAY`（1000ms）后按 `StandardTransition::ScrollbarFade`（`fast` + `exit`，基础主题 90ms）把 progress 映射为 `opacity = 1 - eased`；没有活动记录时隐藏，减少动态效果或淡出时长为 0 时空闲结束即隐藏，时钟倒退按空闲 0 处理。滚动输入本身不带时间，运行时在每次滚动输入或观察到偏移变化后调用 `note_scrollbar_activity(now)`；指针靠近或离开用 `set_scrollbar_pointer_near(near, now)` 重置空闲计时；拖动期间恒显示，松开时记一次活动。`Auto` 滚动条的指针靠近按几何轨道或 thumb 判定（即使未显示也算靠近），指针离开窗口或窗口失焦时清除靠近状态并结束拖动。

`scrollbar_next_deadline(now, tokens, reduced_motion)` 是 crate 内的纯查询：`Always`/`Hidden`、拖动中、指针靠近或没有活动记录返回 `None`；空闲期返回空闲结束时刻；淡出期返回淡出结束时刻（结束当刻仍返回一次，使结束帧重绘隐藏态），之后返回 `None`。运行时把它与程序化动画结束、`on_scroll` 时间窗到期一起并入下一帧截止时间，空闲时不请求帧。

### 4.3 指针、命中与捕获

滚动条命中优先于内容：运行时在指针按下时先调用 `scroll_pointer_down`，命中滚动条的按下被消费（thumb 开始拖动、轨道按页滚动、锁定返回 `Ignored` 并消费），不交给内容选择、文本选中或点击命中；未命中滚动条才继续 `pointer_hit_at` 与基础树。命中规则是：`Hidden` 滚动条不命中，`Auto` 只在 `presence.visible` 为真时命中，不可滚动轴没有几何；按压与悬停都先 thumb 后轨道。指针移动在拖动中交给 `scroll_pointer_move`（离开轨道或视口继续按几何映射并夹取），否则调用 `scroll_hover` 更新靠近状态再交给内容命中；窗口失焦与指针离开窗口调用 `scroll_blur`，清除悬停状态并结束拖动。适配层在每帧绘制期注册窗口级鼠标移动与释放监听（捕获阶段），指针逻辑位置在视口外时把事件转发给视图根，因此滚动条 thumb 拖出窗口后继续映射偏移、窗外松手结束拖动，拖出窗口的按钮或行取消激活且不产生消息，分隔条拖动与文本输入选区拖动同样继续并在捕获释放时结束。

滚动条四主题（light、dark、light high、dark high）乘 100/125/150/200% 有效缩放的像素场景覆盖 16 个入口 `tests/scroll_bar_<profile>_<scale>.rs`：断言按 `ScrollState::scrollbar_geometry` 与主题几何复算的轨道与 thumb 矩形、thumb 中心颜色等于 `color.border.strong`、轨道颜色等于 `color.border.subtle` 乘 `opacity.4` 叠在画布上、thumb 与画布对比度（常规不低于 4.5:1，高对比不低于 7:1），以及缩放后的物理像素宽度与 dp 几何不随缩放改变。

## 5. 滚动锚定

滚动锚定解决阅读中内容在视口上方变化导致跳动的问题：内容在可见区域上方插入、删除或改变高度时，优先保持当前第一个可见项的屏幕位置不变，通过调整偏移抵消变化。锚点以稳定 key 的可见项或可测锚点为依据，没有 key 的普通容器可用测量的边界矩形作锚点，不以“现在滚动条在多少”作为锚点。锚定模型位于 `VirtualListState`（按稳定 key 与项顶部偏移补偿）；`ScrollState` 不持有锚点，普通容器没有基于测量边界矩形的通用锚定实现。

`VirtualAnchor<K> { key, viewport_offset }` 记录当前第一个可见项的稳定 key 与它顶部相对视口顶边的偏移（dp，可为负，表示项顶部在视口上方、部分可见）。虚拟列表按 `item_top(anchor_index) - viewport_offset` 计算期望偏移并夹到 `[0, max]`，锚点项的屏幕位置保持不变；锚点被删除时改选旧锚点位置最近的存活项（同下标的新项，越界取最后一项），不跳到顶部；列表清空时锚点变为 `None` 且偏移归 0；首次有内容（此前没有锚点）不调整偏移，不会把新列表当作贴底。eager 模式在数据变化时按稳定 key 在旧键序列中重新定位锚点（上方插入或删除后按新索引计算偏移）；惰性模式不按 key 扫描全部项，沿用缓存的锚点索引。

贴底判定要求变化前偏移在最大偏移的 `STICK_TO_BOTTOM_TOLERANCE`（0.5dp）内且内容本来可滚动（`max.y > 0`）。满足贴底时，`set_keys` 的任意数据变化与实测高度回填继续保持贴底（偏移设为新最大纵向偏移）；用户已向上阅读（超过容差）时追加内容不改变阅读位置；初始在顶部（即使内容未溢出）追加时不被拉到底。样式或失效类变化（`set_item_height`、`invalidate_measured_heights`）不贴底，只按锚点保持阅读位置。`set_item_height` 切到 `Fixed` 时清空已测高度，`Estimated` 保留既有实测；宽度、字体、样式或 UI 缩放变化时，已测高度失效并重新测量，滚动锚点与焦点保留；`invalidate_measured_heights()` 是这一失效的公开入口（丢弃全部实测高度、回到估计高度，`Fixed` 模式或没有实测时无操作，不读取字体），重测由接线层在新布局下回填；运行时不在布局环境变化时自动调用该入口。

锚定在三种情况下暂停：`anchoring_enabled` 为假、正在拖动滚动条、或共享 `ScrollState` 有进行中的外部程序化动画。暂停期间内容与高度变化只刷新边界并夹取偏移，不按锚点补偿也不贴底，锚点按当前位置重取。每次列表操作前 `observe_external` 观察共享 `ScrollState`：外部偏移变化时取消未完成的待修正请求（状态变为 `Cancelled`）并按新位置重取锚点；外部程序化动画进行中压过锚定与待修正请求（锚点清空），动画完成后按最终位置重取锚点。程序化按 key/index 定位的待修正请求压过锚定，直到该请求完成。锚定只使用当前锚点索引与前缀和，不做全量测量，也不为每个项目做额外测量。

## 6. 虚拟化

### 6.1 职责

虚拟化让包含大量逻辑项的列表只实际测量、绘制并绑定事件视口附近的项目；邮件列表、消息列表、搜索结果与长文档索引都使用同一契约。`VirtualList` 的输入契约是：逻辑项数量与每项稳定 key；每项内容的构建方式；固定高度或估计高度（可变高度时由实际测量回填）；overscan（视口外额外实现的项数）；滚动位置查询与滚动到 index/key；选择、焦点与活动项按 key 记录。

### 6.2 内容与测量

实现集合 `RealizedItems` 是可见项（与视口相交的逻辑项）向两侧扩 overscan（默认 4）的连续区间，加上区间外的固定项：活动项与显式 pin 的焦点、IME 组字、浮层锚点项。固定项在区间外时保持实现、不被回收；区间内不重复计入固定项。`realized()` 给出该集合，`visible_range()` 给出不含 overscan 与固定项的可见区间。其余项只保留逻辑元数据与估计尺寸，被回收的绘制单元由接线层释放元素、回调与短暂状态；本模型保留逻辑 key、实测高度与按 key 的选中、活动、展开与固定状态。

高度配置是 `VirtualItemHeight::Fixed` 或 `Estimated`，默认 `Estimated(tokens::SPACE_10)`（96dp）且 `set_item_height` 首次配置前按 0dp 计算。`Fixed` 模式下所有项同一高度，不测量、不修正，忽略 `report_item_height`/`report_item_height_at` 回填；`Estimated` 模式下未测项使用估计高度，回填实测高度（非有限或负值按 0，重复值无操作，未知 key 返回 `UnknownKey`，越界索引返回 `IndexOutOfRange`）。总高度等于已测高度与未测估计之和，由 Fenwick 前缀和维护：总高度 O(1)，点更新、前缀定位与可见定位 O(log n)，不做全量求和或全量测量。

稳定 key 在数据里唯一；重复或缺失 key 是错误：`set_keys` 校验重复并返回 `ScrollError::DuplicateKey { first, second }`（失败不改变状态），大列表或调用方保证唯一时 `set_keys_unchecked` 跳过 O(n²) 最坏情况的重复检查，运行时的实现窗口诊断见 §6.5。选择、焦点、活动与展开状态按 key 记录，不绑定临时数组下标。同步逻辑数据时，顺序相同走 O(n) 相等快速路径，单段插入、删除或替换按公共前缀与后缀 O(n) 保留按 key 的实测高度，任意重排按 key 匹配（`K` 只有 `Eq`，最坏 O(n·m)）。插入、删除或重排后逻辑数据先变，虚拟化层按 key 保留状态与实测高度，待修正的按 key 请求在 key 仍存在时继续指向同一项，正在阅读的位置按锚定规则保持。

正在读取或编辑的项通过活动项或显式固定保持实现，回收不会丢失其输入状态：模型提供 `pin_key(key, FixedItemKind)` 的三类显式固定（`Focus`、`Ime`、`OverlayAnchor`）、`unpin_key` 取消与 `is_pinned` 查询，活动项始终是固定项，虚拟化只回收真正不必要且无状态依附的绘制单元。运行时内核自动固定的是活动项并为可聚焦行保留行根目标；焦点、IME 组字与浮层锚点项的显式固定由调用方经 `pin_key` 登记。

### 6.3 焦点

列表有一个逻辑焦点作用域。方向键移动活动项时，活动项被实现并滚入视野；用户手动滚动使活动项滚出视口时，逻辑焦点与活动项保留，可访问的集合信息仍准确。虚拟列表的活动项始终作为固定项被实现，不因滚出视口被回收，因此活动行的焦点目标与其 `Pressable` 行根在滚动中保持；纯静态项不建焦点目标，列表 roving 仍把焦点停在活动键上，语义集合索引仍然正确。焦点滚入使用最小必要滚动，不做无条件居中；虚拟列表自己的活动项移动经 `reveal_active` 做一次最小必要滚入，通用焦点变化再由运行时的 `reveal_rect` 协议按所在滚动链补足。打开浮层后焦点由浮层接管，关闭后回到同一逻辑项（需要时先滚回视野）。

### 6.4 滚动到目标

列表支持按 key 与按 index 滚动到可见。`scroll_to_key(key)` 等价于 `ScrollAlign::Nearest`（最小必要滚动，已完全可见时不动）；`scroll_to_index(index, align)` 取 `Start`/`Center`/`End`/`Nearest`。定位先按当前高度（已测或估计）落点：目标在 `Estimated` 模式下未实测时进入 `PendingCorrection`，待目标项实测回填后按真实高度修正一次并变为 `Completed`，不反复抖动。待修正期间其他项的测量不移动偏移（程序化请求压过锚定）；`Nearest` 的修正以请求发起时的偏移 `origin_y` 为基准判断目标是否已可见。目标已实测或处于 `Fixed` 模式时直接 `Completed`。目标 key 缺失或被删除时请求取消为 `CancelledMissingKey`，不误滚到别的项；index 越界时取消为 `CancelledOutOfRange`；新请求替换旧请求，用户滚动、外部滚动或外部动画取消旧请求（`Cancelled`），`cancel_scroll_request()` 取消未完成的待修正请求。请求状态由 `scroll_request_status()` 读取。`reveal_active()` 把活动项以 `Nearest` 滚入视野并发出按 key 的滚动请求；请求作用于列表的共享 `ScrollState`，不创建独立滚动实例。

### 6.5 VirtualList 组件与运行时实现

`VirtualList<K, M>`（定义在私有模块 `gelv_ui::virtual_list`，经 `gelv_ui` 与 `gelv_components` 根重导出；`K: Clone + Eq + 'static`，`M: Clone + 'static`）的公开构造：`VirtualList::new(count, key_at: impl Fn(usize) -> K + 'static)`、`.item(build: impl Fn(usize) -> Element<M> + 'static)`、`.state(VirtualListState<K>)`、`.item_height(VirtualItemHeight)`（默认 `Estimated(tokens::SPACE_10)` = 96dp）、`.selected_key(Option<K>)`、`.overscan(usize)`（默认 4）、`.width(SizeRule)`/`.height(SizeRule)`（默认 `Fill(1)`；`height(Hug)` 取内容总高度并夹到可用高度）、`.auto_scope(bool)`（默认 true：自动包 `FocusScope(Role::List)`；false 时不包、由调用方自带作用域，如 Select 的 ListBox）、`.typeahead(impl Fn(usize) -> Option<String> + 'static)`（惰性可见标签来源：`Some` 可匹配或跳转、`None` 禁用或跳过）、`.reveal_initial_active(bool)`（默认 false：`selected_key` 作初始活动项时首帧最小滚入视野）。静态校验按 item → state 顺序报「VirtualList 缺少 item 构建器」「VirtualList 缺少 VirtualListState」。默认元素树形状是 `FocusScope`（`Role::List`，roving 纵向 `OnConfirm`、`wrap=false`、`home_end=false`、`typeahead=false`）包 `VirtualListNode`（`kind = "virtual_list"`，`children()` 为空；实现项是运行时产物）；`auto_scope(false)` 时直接是 `VirtualListNode`。

- 运行时为每个列表身份路径保留一个类型擦除内核（跨帧保留活动/选中 key 与稳定 id 映射）；每帧 `evaluate_live` 只对实现集合 `realized()` 调用 `key_at` 与 `item` 闭包一次并把实现元素缓存在节点上，lowering、几何、语义与定位复用同一份缓存（同帧不重复调用 `item`）。未实现项只保留逻辑计数与估计高度。
- 布局把节点降为与 `ScrollArea` 同构的裁剪占位盒（`VirtualListLayout: ChildLayout` 与 `ScrollMount`，复用列表的 `ScrollState`，滚动条固定 `Auto`，无列表级 `on_scroll`）；子项只含本帧实现项，`VirtualListLayout::arrange` 按内容坐标的前缀顶部 `tops` 与偏移 `offset_y` 平移并裁到占位盒的可见区域；`measure` 在 `height(Hug)` 时返回内容总高度夹到可用高度，其余情况报空。视口尺寸先按宽高规则估计（`Fixed` 取 token，`Fill`/`Hug` 首帧取传入视口），布局后 `finish_layout` 回填实测视口并把 `viewport_measured` 置真，此后 `Fill` 使用实测视口估计实现集合，避免与整窗视口互相覆盖导致收敛循环。布局后按实测 border box 回填项高度（`report_item_height_at`），`Fixed` 模式忽略回填；总高度、偏移、视口变化或 `PendingCorrection` 刚完成时在 `MAX_MOUNT_PASSES` 内再跑一轮「求值 → 布局」；`reveal_initial_active` 的首次滚入在首次布局回填实测视口后执行。
- 稳定 key 身份段：每项在身份路径里占 `/@<id>` 段（如 `/0/c/@7`、根列表 `/c/@0`）；id 是单调递增数字，按「逻辑索引 + 同一 key」复用（滚动回收再回来身份路径不变；同一索引 key 变化或越界清理后分配新 id）。`ViewGeometry`、语义节点、交互目标与焦点 id 使用同一路径。实现项之外不构建元素、交互目标、语义节点或几何；回收项在滚回时重建并复用原 id。
- 键盘与焦点：焦点位于列表项内时，运行时在 `KeyDispatcher` 之前拦截 Plain 方向键、Home、End、PageUp、PageDown：只移动活动项（默认首尾夹取、Page 按可见行数 `visible_rows()`、跳过当前实现窗口内已实现且行根目标禁用的行；在 `Role::ListBox` roving 作用域内 PageUp/PageDown 不绑定、按 roving 的 `wrap` 配置环绕、带 `typeahead` 标签来源时跨全量逻辑项跳过 `None` 项），随后 `reveal_active()` 以 `Nearest` 最小滚入并 `request_focus()` 请求下一帧把焦点落到新活动行的 `Pressable`。Enter/Space 仍走 `FocusModel` 的 `RovingConfirm` 激活行自身的 `Pressable`（行的 `on_press`，不是列表级事件）。设置 `typeahead` 后，焦点在列表项内的字符键先于焦点模型被拦截：共享 1 秒缓冲 `TYPEAHEAD_WINDOW`、忽略大小写前缀、跳过标签开头空白、当前活动项仍为前缀时保持、否则从活动项之后环绕、完整缓冲无匹配退回最后字符、只移动不提交；非字符键、指针按下、浮层打开/关闭/再次打开清空缓冲（`sync_overlay_transitions` 比较宿主 Opening/Open 键集合时同时清空焦点模型与虚拟列表的 typeahead 缓冲）。`Role::ListBox` roving 作用域内指针悬停把启用项设为活动项，指针移出后保留；指针点击行或行内子元素后活动项同步到焦点所在项。`selected_key` 用于 roving 初始落点（无活动项时以选中项为活动项；`reveal_initial_active(true)` 时首帧滚入视野）与集合语义索引；惰性模式下 `selected_key` 未变化时是 no-op，变化时做一次 O(n) `key_at` 扫描（不设置或不变时 0 次，不在每帧或滚动路径）。
- 集合语义：`semantic_frame` 把内核的 `collection_extras()` 填入 `SemanticNodeExtras.collection`：容器信息 `Collection::container(total)` 落在最近的活动 `FocusScope` 语义节点（默认自动作用域 `Role::List`；`auto_scope(false)` 时是外层作用域，如 Select 的 `Role::ListBox`），每个实现项 `{list}/@{id}` 带 `Collection::item(total, 逻辑索引)`；总数是逻辑项数，未实现项照常计数；浮层内容内的虚拟列表键经 `OverlayOrigin` 映射回元素身份路径。语义树在虚拟列表节点路径上建立 `ScrollView` 节点（见 §8），实现项缓存作为其子节点遍历。
- 重复 key 诊断：实现窗口内发现同一 key 两个索引时记 `UiError`「VirtualList key 重复：index i 与 index j」（在下一轮布局以可读 `UiError` 结束宿主并记入诊断）；不做全量 `key_at` 扫描，只有两个重复项同时落入实现窗口时才被诊断；错误文本不含 key 值，因为 `K` 只有 `Eq`。
- 滚动到目标：`scroll_to_index`/`scroll_to_key` 在模型里以当前或估计高度先落点，目标未实测且为 `Estimated` 时进入 `PendingCorrection`，实测回填后按真实高度修正一次并完成，不反复抖动；目标 key 缺失、越界、用户滚动、外部滚动、外部动画、新请求替换或取消请求时按 `Cancelled*` 或替换处理。布局使用占位盒 lowering 时的 `tops`/偏移快照；父层直接对共享 `ScrollState` 做程序化动画时，占位盒位置在下一帧收敛。滚轮、滚动条、键盘滚动与程序化定位复用同一份 `ScrollState` 与滚动接线（`ScrollMount`）。
- 惰性 key 源：运行时通过 `configure_lazy(count, key_at, height, theme)` 为每个列表配置逻辑项数、按需 key 来源与高度配置，不物化全量 key；相同 count 只替换 key 来源并（如变化）更新高度配置，count 变化重建估计高度表（`O(n)` 数值数组，不调用 `key_at`）并按 key 解析活动/选中索引各一次。惰性闭包按线程登记在 `LAZY_KEY_SOURCES` 线程局部表，`LazyVirtual` 只保存数字句柄与缓存的 `active_index`/`selected_index`，因此惰性接线不经 `Rc` 闭包给状态造成 `!Send` 约束；页面与运行时在 UI 线程配置与解析，跨线程解析或丢弃惰性 key 源不受支持（在别的线程 drop 时登记线程的表项保留到进程结束）。显式 `set_keys` 切回 eager 模式。
- 边界：v0 只支持纵向虚拟化，没有横向虚拟化；滚动条固定 `Auto`，没有滚动条 builder；没有列表级 `on_scroll` 或列表级激活事件（行的 `on_press` 是消息来源）；行内/逻辑项 typeahead 只在设置 `typeahead` 标签来源时可用（按逻辑索引惰性取标签，不物化全量元素）；项自身可聚焦（如带 `on_press` 的 `ListRow`）才能成为活动焦点落点，纯静态项不建焦点目标；未设置标签来源时禁用行跳过只对当前实现窗口内已实现的行生效（窗口外未实现的行按启用处理，移动后下一帧实现，若届时禁用则焦点停留原处、活动项不回退）；`Fixed` 模式忽略高度回填；`set_keys` 的重复校验最坏 O(n²)，大列表用 `set_keys_unchecked`；`K` 只有 `Eq` 使按 key 查找为线性扫描，任意重排的实测高度保留最坏 O(n·m)；`selected_key` 变化的一次 O(n) 扫描与惰性模式下按缓存索引重定位锚点是权衡。

### 6.6 VirtualListState 公开 API

`VirtualListState<K: Clone + Eq + 'static>`（`Clone`、`Default`、`Debug`，内部共享句柄，`Send` 随 `K` 与共享状态成立）的公开方法：`new()`（空列表、零视口、默认 `Estimated(tokens::SPACE_10)` 未解析为 0dp、overscan 4、锚定启用、无活动/选中/展开/固定项）；`scroll_state()`（返回同一份 `ScrollState` 的克隆）；`offset()`；`scroll_to_key(key)`、`scroll_to_index(index, align)`；`set_keys(keys) -> Result<(), ScrollError>`、`set_keys_unchecked(keys)`；`item_count()`、`key_at(index)`、`index_of(key)`；`set_item_height(height, &Theme)`、`item_height()`；`set_overscan`、`overscan`；`set_viewport(viewport)`、`viewport()`；`total_height()`、`item_top(index)`、`item_height_at(index)`；`report_item_height(&key, height) -> Result<(), ScrollError>`、`report_item_height_at(index, height)`、`invalidate_measured_heights()`；`realized() -> RealizedItems`、`visible_range()`；`set_active_key(Option<K>)`、`active_key()`、`reveal_active() -> bool`；`set_selected_key(Option<K>)`、`selected_key()`；`set_expanded_keys`、`expanded_keys`、`is_expanded`；`pin_key(key, kind) -> bool`、`unpin_key(&key, kind) -> bool`、`is_pinned(&key)`；`anchor() -> Option<VirtualAnchor<K>>`、`set_anchoring_enabled(bool)`、`anchoring_enabled()`；`scroll_request_status() -> ScrollRequestStatus`、`cancel_scroll_request() -> bool`；`semantics() -> VirtualListSemantics`。crate 内还有运行时使用的惰性配置与索引访问器 `configure_lazy`、`set_active_index`、`active_index`、`selected_index`。

状态按 key 保留：`selected` 由父层受控设置，按原样保留，数据中不存在时语义 `selected_index` 为 `None` 而不报错；`active` 的 key 不在数据中时视为清除，同步时清除已删除 key；`expanded` 同步时移除缺失 key 并保留设置顺序；pins 同步时移除缺失 key。活动项属于组件上下文短暂状态，活动/选中按稳定 key 记在状态里，不随回收丢失。

## 7. 性能与数量边界

每帧工作量由「视口可见数 + overscan + 固定项」决定，而不是逻辑项总数；模型不每帧对全量数据做 O(n) 布局、绑定或求和。Fenwick 前缀和让总高度、前缀定位、点更新与可见定位处于 O(1) 或 O(log n)，键查找因 `K: Clone + Eq` 只有线性扫描，按 key 操作发生在数据变化或显式定位等非每帧路径。高度估计偏差只造成一次修正（`PendingCorrection`），不形成重新滚动的循环；快速甩动不因测量排队而卡顿。不可见项不创建昂贵资源（图片解码、富文本布局、事件对象），内容构建闭包只对实现索引调用。

压力测试 `gelv/ui/tests/scroll_stress.rs` 在 10,000 项（走 `set_keys` 校验路径）上滚动 5,000 帧、在 100,000 项（走 `set_keys_unchecked`）上滚动 10,000 帧，视口 50 项可见、overscan 4，断言每帧实现区间长度不超过 `50 + 2 * 4 + 1`（含浮点边界项）、总高度精确、按 index/key 定位后可见区间与实现区间正确，并要求所有帧在一个 10 秒的宽松墙钟上界内完成（本机实际远低于此）；100,000 项还覆盖一次可变高度回填与切回 `Estimated`。真实窗口组件测试 `gelv/components/tests/virtual_list_behavior.rs` 在 10,000 项列表上断言一帧的 `item` 调用不超过 120、`key_at` 不超过 160、实现区间从顶部起、滚到中段旧项被回收而重新实现时稳定 id 复用、活动项滚出视口仍保留实现与焦点并可激活、语义集合总数与逻辑索引正确；`gelv/components/tests/component_behavior_select_virtual.rs` 对 10,000 项 Select 断言只实现可见与 overscan 附近的选项、语义节点数受控与初始活动项可见。

性能基线的滚动场景以 10,000 行 `ScrollArea` 等价负载测滚动延迟、帧时间、内存与空闲稳态帧数，并保留 `VirtualListState` 实现集合不随总项数增长的硬约束（同视口下 total 10,000 与 total 200 的 `realized` 数量相等，指标 `scroll.vlist_bounded_independent_of_total`）。

## 8. 无障碍

`VirtualList` 的语义由运行时语义树构建：虚拟列表节点自身不建列表容器节点，外层 `FocusScope` 是 `Role::List`（默认自动作用域）或组件自带的作用域（如 `Select` 的 `Role::ListBox`），容器带 `Collection::container(逻辑总数)`；每个实现项的行根 `Pressable` 由其自身角色产生语义节点（如 `ListRow` 的 `ListItem` 或 `ListBoxOption`），并带 `Collection::item(总项数, 逻辑索引)`。未实现项不建语义节点但计入总数；选中与活动状态按稳定 key 保留；roving 活动项通过行根 `Pressable` 的选中与焦点状态暴露。列表项可由 `Select` 的 `ListBox`/`ListBoxOption` 或 `ListItem` 动作访问；方向键移动活动项不产生 live 播报；Enter/Space 激活行自身 `on_press`，与指针走同一入口。

`ScrollArea` 与 `VirtualList` 都在各自元素身份路径上建立 `Role::ScrollView` 语义节点：名称默认「滚动区域」，外层语义附着的 `name` 可覆盖；动作是 `Focus`；`ScrollArea` 的内容元素是子节点（路径 `{path}/0`），`VirtualList` 的实现项是其子节点（路径 `{path}/@{id}`，与 lowering 身份一致），外层 `List` 或 `ListBox` 容器节点仍是父节点并保留 `Collection` 集合信息。滚动区域的焦点目标 `scroll:<handle>` 经运行时 `focus_origins` 映射到该 `ScrollView` 节点，因此焦点落在滚动目标时语义快照的焦点指向它；竖直可滚动（最大纵向偏移大于 0）时运行时把 `SemanticNodeExtras.range` 写为 `RangeValue { value: Some(offset.y), min: 0.0, max: max.y, step: None }`，当前偏移与可滚动范围随滚动更新。

AccessKit 桥把 `Role::ScrollView` 映射为 `AkRole::ScrollView`；对 `ScrollView` 节点，`range` 除通用数值属性外还写成 `scroll_y`（当前偏移）、`scroll_y_min`/`scroll_y_max`、`scroll_x = 0`、`scroll_x_min`/`scroll_x_max = 0`。水平滚动偏移没有在语义模型里建模，只建模竖直滚动范围；纯横向滚动区域有 `ScrollView` 节点与 `Focus` 动作而没有非平凡的范围值，这是当前语义边界的明确部分。

滚动区域焦点目标 `scroll:<handle>`（标签「滚动区域」，`scrollable(true)`，默认参与 Tab 顺序）在基础树中位于 `Pressable` 目标与文本输入目标之后；浮层内容内同一目标带浮层作用域并进入 Modal 陷阱的 Tab 循环。滚动条不是唯一可操作性来源：键盘滚动、滚动条拖动、滚轮与程序化滚动驱动同一 `ScrollState`。焦点跟随逻辑项：活动项滚出视口仍保留逻辑焦点与焦点目标，重新实现时恢复；焦点环由窗口级焦点层绘制，不被滚动区或圆角裁剪吞掉；获得焦点的项以最小必要量滚入视野，已可见时不产生滚动。

真实平台的 UIA/AccessKit 读回与 Narrator、中文输入法的核验属于 [accessibility.md](accessibility.md) 的人工范围，过程记录见 [2026-12-27-a11y-gate.md](../../notes/2026-12-27/2026-12-27-a11y-gate.md)；自动语义快照、AccessKit 映射与滚动范围由 `semantics_runtime`、`adapter/a11y` 单测、`runtime.rs` 的滚动语义测试与 `uia_overlay.rs` 覆盖。

## 9. 测试与守卫

纯 CPU 模型与协议测试覆盖：`gelv/ui/tests/scroll.rs`（状态克隆共享、夹取与内容/视口变化收敛、轴切换、锁定与程序化滚动、最小滚入、统一命令、ScrollTo 动画与减少动态效果、打断与取消）；`scroll_chain.rs`（嵌套链最内层先滚与剩余量传外层、轴独立、锁定与不参与链跳过、不回弹、键盘单容器消费、Page 与 Home/End 使用各自视口）；`scroll_bar.rs`（纵向与横向几何、最小 thumb、轨道按页与边界、thumb 拖动抓取与离开轨道继续、锁定消费指针不滚动、显隐/活动不改变布局、Auto 显隐与 `ScrollbarFade`、减少动态效果、Always/Hidden、拖动期间恒显示与打断动画）；`scroll_list.rs`（重复与未知 key 错误、`Fixed`/`Estimated` 实现区间与回收、可变高度实测锚定、顶部插入与删除保持阅读位置、贴底追加与上翻不拉到底、对齐与按 key 定位、待修正一次与取消、活动项与固定项、选中/展开/活动重排保留、失效重测、语义集合、`reveal_active`、外部动画压过锚定）；`scroll_stress.rs`（10,000 与 100,000 项压力上界）。模块内单测还覆盖 `scroll.rs` 的 Fenwick 与清洗夹取、`scroll_wiring.rs` 的布局、几何、滚轮、键盘、滚动条输入、淡出截止、`on_scroll` 节流与时间窗、虚拟化实现/回收/定位/语义与共享状态，以及 `runtime_scroll.rs` 的嵌套链、焦点最小滚入、动画推进与帧截止。

真实窗口与组件测试覆盖：`gelv/ui/tests/scroll_area.rs`（公开构造器默认值、链式调用、诊断与内容槽）、`scroll_wiring.rs`、`scroll_wiring_pointer.rs`、`scroll_wiring_nested.rs`、`scroll_wiring_interaction.rs`（裁剪绘制、滚轮与键盘、指针与滚动条、嵌套滚动、内容内 Pressable 命中与焦点）、`scroll_pointer_capture.rs`（拖出窗口仍捕获、窗外松手结束）、16 个 `scroll_bar_<profile>_<scale>.rs`（四主题四缩放像素矩阵与对比度）；组件侧 `gelv/components/tests/virtual_list_behavior.rs`、`component_behavior_select_virtual.rs` 与 `component_api_samples.rs` 的错误表。

公开面与文档守卫：`gelv/ui/tests/api_surface.rs` 固定 `ScrollArea` 构造器白名单（只允许 `new`/`axis`/`scrollbar`/`width`/`height`/`on_scroll`/`child`）、根重导出快照，并断言 `ScrollNode` 与 `scroll_wiring` 保持 crate 私有；`gelv/ui/tests/compile_fail.rs` 含 `pass_scroll_area_public_api.rs`、`fail_scroll_area_raw_size.rs` 与 `fail_scroll_area_non_clone_message.rs`；`scripts/dev/check-docs.ps1` 交叉核对设计文档中的 106 个 token key、`gelv_ui`/`gelv_components` 根导出、26 个内核组件标题，以及设计文档、入口、教程与过程记录中的本地链接、三个索引的覆盖和入口链接。

## 10. 相关文档

- 布局约束与 Fill 在滚动中的限制：[layout-responsive.md](layout-responsive.md)
- 裁剪与 Box：[box-model.md](box-model.md)
- 焦点滚入与键盘上下移动：[focus-keyboard.md](focus-keyboard.md)
- 动效与减少动态效果：[motion.md](motion.md)
- ListRow、ScrollArea、VirtualList 组件：[kernel-components.md](kernel-components.md)