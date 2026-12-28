# 浮层接线记录（A 阶段：纯逻辑与绘制模块；运行时挂接待批次 2 后）

- 日期：2026-12-27
- 任务板：`task-53`「M4 浮层接线：适配层绘制、宿主提升与输入路由、Toast 区域」；Timeline `tree-d6410adbbe657be9 / m4-overlays`
- 分支 / worktree：`task/m4-overlays-wiring`（`D:/Project/Liyunian-worktrees/m4-overlays-wiring`），从 main `7b21a0d`（含 overlays 模型 `7b21a0d`/overlays.md 第 13 节）切出。按 lead 节奏：先做互不冲突的新文件 A（本轮），回报 intermediate；lead 放行且运行时交互批次（gpui-scout `m4-runtime-interaction` 的 LowerHook/命中/命令/焦点环）合入 main 后 `git rebase main` 再挂接 `runtime.rs`/`adapter/view.rs`（B/C/D），最终审查放行后 merge。
- 写作用域：新增 `src/adapter/overlays.rs`、`src/overlays_wiring.rs`、`tests/overlays_wiring*.rs`（真实窗口测试待 B）、README（新增 §19）、本记录；改 `adapter/mod.rs`、`lib.rs`（模块声明）。不改 testing.rs/adapter/test_support.rs/layout.rs/interaction.rs/scroll.rs/image.rs/overlays.rs 公开语义/根文件/基线。

## 1. A 阶段交付

### 1.1 `src/overlays_wiring.rs`（crate 私有纯逻辑，不引用 GPUI；`#[allow(dead_code)]` 待 B 消费）

- 声明收集：`collect_overlay_declarations(root)` 按元素树路径 DFS 收集 `PopupNode`/`ModalNode`/`TooltipNode`/`ToastHostNode`（键 `"root"`、`"root/0"`、`"root/1/0"`…；覆盖浮层内容子树里的嵌套浮层）；`overlay_content(root, key)` 按声明键取 Popup/Modal 内容元素；`OverlayKind<M>` 是节点字段与回调 `Rc` 的克隆快照（`Element` 不可 Clone，内容每帧从当前树取）。
- `OverlayWiring<M>`：
  - `new(theme, clock, reduced_motion)`：`LayerValues/OverlayInsets` 与锚点间距从主题 token（space.5=16dp、space.2=4dp）；Toast 退场时长取 `motion.duration.fast`（90ms），减少动态效果同步给 `ToastHostConfig` 与 `TransitionRuntime`。
  - `sync_declarations(decls, anchors, focus)`：登记/更新 Popup/Modal/Tooltip 槽位与锚点；父层 `open=false` → 静默进入 Closing（子浮层先以 Programmatic 发消息，父浮层不代发）；声明消失（节点卸载）→ 先按 `anchor_lost`（默认策略，有回调则发 AnchorLost 唯一消息）再立即移除条目并清理 Tooltip/过渡槽位；ToastHost 首次出现时建立 `ToastHostModel`、消失时丢弃；返回 AnchorLost 等消息。**防重开**：按关闭意图离开但父层 open 仍为 true 时置 `awaiting_reopen`，直到父层把 open 置 false 再置 true 才重新打开。
  - `open_requests()`：Popup/Modal 的 open=true 且条目 Closed/Closing（且未等待重开）或 Tooltip Visible 的键；运行时对每个键求内容自然尺寸→`position_for`→`complete_open`。
  - `position_for(key, content_size, viewport)`：Popup 用 `place_overlay`（首选位置/避让/翻转/平移）且需锚点；Modal 用 `center_in_safe_area`（安全区内居中、宽高先限制到安全区）；Tooltip 固定 Bottom/Center 避让（`TOOLTIP_SHOW_DELAY` 400ms 等显示模型复用 overlays 的 `TooltipState`）；缺锚点的 Popup/Tooltip 返回 None（等布局给出触发者 border box）。
  - `complete_open(key, position, trigger, focus, now)`：按声明构造选项与焦点策略（Popup：`move_focus(focus_content)` + opener/initial 提示；Modal：trap + dismiss_on_escape/outside_press + opener/initial；Tooltip：`OverlayOptions::tooltip`）；`host.open != host.show`（已测量定位后首帧即 Open，建立焦点作用域/归还规则），并开始 `OverlayEnter` 过渡。
  - `dismiss_scope(scope, reason, focus, now)`：运行时把 `KeyCommand::DismissOverlay { scope }` 映射到此（Esc → Escape；非模态 Tab 离开 → Programmatic）；关闭该浮层及全部子浮层并返回唯一消息（`on_dismiss(reason)` 优先，否则 `on_open_change(false)`）；焦点归还由 `FocusModel::close_scope` 完成。
  - `outside_press(point, press_sequence, focus, now)`：先走 `OverlayHost::outside_press`（同一次 press 序列防误触、锚点切换 TriggerActivated、模态遮罩 OutsidePress、策略禁用）；返回 `PointerRoute`：`consumed` 为真时运行时消费本次 press，消息为唯一关闭消息（子浮层先 Programmatic）；否则继续 `pointer_target`/基础树路由。
  - `escape_tooltip(focus)`：Esc 在无浮层关闭意图时隐藏悬停/焦点所在的 Tooltip（立即从宿主移除、无消息），并抑制到指针/焦点离开该触发者（防止同一焦点立刻重弹）。
  - `tick(now, focus)`：推进过渡（`TransitionRuntime<f64>`，轨道槽位每类 8 个：`gelv.overlay.N`/`gelv.toast.N`；槽位用尽/减少动态效果退化立即完成）；Closing 条目在 `OverlayExit` 完成（或 Cancelled/无槽位）时 `finish_close` 并释放槽位；Tooltip 边沿处理（hover 延迟 400ms、键盘焦点立即 Visible、离开/失焦立即 Hidden 并立即移除宿主条目）；Toast：把 `host.background_inert()` 同步给 `ToastHostModel::set_modal_open`、`tick(now)`，事件映射为：Announce → `ToastAnnouncement`（id/tone/live/message，供 live region 接线）、Action → 动作消息、Removed → `on_remove` 消息；同时维护 Toast 进/退场轨道。`activate_toast_action(id, now)`/`dismiss_toast(id, now)` 处理适配层按钮/Esc 触发（动作只发一次并按 ActionTriggered 结束；Dismissed 不触发动作）。
  - `ensure_toast_region(viewport, focus)`/`sync_toast_items(rects, focus)`：把 Toast 区域登记为 `toast` 条目（Toast 层、非交互、父级），把当前 Visible Toast 镜像为 `toast-item:<id>` 条目（父键 `toast`、可交互 = spec 可交互且无模态；模态打开时一律非交互；离开可见立即移除并归还焦点作用域）；`layout_toasts` 用纯函数布局。
  - `next_deadline()`：过渡运行器 `next_deadline`、各 Tooltip 的 Pending 截止、Toast 模型 `next_deadline`（含待处理投递的 `last_now`）的最小值。
  - 绘制数据：`overlay_progress/overlay_offset`（进度 0..=1、位移最多 4dp）、`toast_progress/toast_offset`（最多 8dp）。
  - 纯函数：`layout_toast_stack(visible, sizes, viewport, insets)`（bottom-end 堆叠；最新一条最靠近锚角、视觉自上而下最早→最新；宽 Hug 受 `TOAST_MAX_WIDTH_DP=420dp` 与安全区限制；高受安全区限制；间距 4dp；装不下从最新一条起只放能放下的）；`center_in_safe_area`；`toast_action_rect`/`toast_close_rect`（动作 64×28dp 位于左下，关闭 24dp 方形位于右上；与绘制同口径）。

### 1.2 `src/adapter/overlays.rs`（GPUI 绘制；`#[allow(dead_code)]` 待 B 调用）

- `paint_scrim(render, opacity)`：`color.bg.scrim` 全视口遮罩，透明度随模态进度；指针拦截由运行时按 `background_inert`/`pointer_target` 路由（不依赖 GPUI 命中）。
- `paint_overlay_content(window, render, theme, catalog, content, rect, surface, progress, offset)`：内容 lowering（`layout::lower_element`；根宽高未指定时按 Hug）→ `box_model::layout`（视口=内容内框）→ `paint_scene` + `render_text_scene`（文本叶与 ViewRoot 同一管线，clip 用 laid 有效裁剪）；表面用 `elevation::resolve` 的配对背景/边框（border.1 线宽）/圆角/外阴影（overlay→ELEVATION_OVERLAY、modal→ELEVATION_MODAL；圆角 12dp、内边距 12dp）；绝对定位到窗口坐标（不被普通祖先裁剪）。
- `measure_overlay_content`：按最大安全区约束测 Popup/Modal 内容自然尺寸（含内边距）；`measure_tooltip`/`paint_tooltip`：caption 换行在 320dp 内、overlay 表面、圆角 6dp、内边距 8dp；`measure_toast`/`paint_toast`：消息正文完整换行（无省略号）、Hug 宽 ≤420dp、可选动作标签与关闭「×」。
- `paint_overlay_layer(window, render, theme, catalog, items)`：按运行时给的 `OverlayPaintItem` 顺序绘制（`scrim` 为真时先画遮罩）；`OverlayPaintKind::{Content, Tooltip, Toast}`、`OverlaySurface::{Overlay, Modal}`；进/退场用 wrapper 的 GPUI `opacity` 与向下位移（`offset`）驱动，减少动态效果/槽位用尽立即完成。

## 2. 本轮自测（A 阶段）

- `cargo fmt --all -- --check`：通过。
- `cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings`：通过（新模块用 `#[allow(dead_code)]` 标为待挂接；测试模块局部允许 assert_is_empty 等风格 lint）。
- `cargo test -p gelv-ui --lib overlays`：17/17（overlays.rs 8 + overlays_wiring.rs 9：声明收集/内容查找、打开-测量-定位-关闭防误触与唯一消息、锚点切换回退 on_open_change(false)、focus_content/焦点归还、Modal 居中/trap/on_dismiss/关闭策略、声明移除 AnchorLost、Toast 公告/动作/关闭/宿主项镜像、模态暂缓交互 Toast、Tooltip 延迟/焦点立即/Esc 抑制、减少动态效果、Toast 堆叠纯函数）；`cargo test -p gelv-ui --test api_surface`：14/14。既有 overlays_* 与 runtime_* 测试未受影响（未改运行时文件）。
- 全量 workspace 检查与真实窗口验收留给 B 阶段/lead 成批统一跑。

## 3. 待做（B/C/D，批次 2 合入并获 lead 放行后）

1. `git rebase main`（含 gpui-scout 的 `runtime.rs`/`adapter/view.rs` 批次 2 与 `layout.rs` 的 `LowerHook`/`lower_element_with_hook`）。
2. `runtime.rs`/`adapter/view.rs` 挂接：挂载/重建时 `collect_overlay_declarations`、为每键记录触发者锚点（触发者最终 border box 的窗口坐标；需把 LowerHook lowering 时的元素身份↔Box 路径 side table 与声明键对齐：Popup 降为 trigger、Modal/Tooltip/ToastHost 降为零尺寸出流占位；nested overlay 的内容子树用同一 hook）、弹层内容 lowering 改用 `lower_element_with_hook` 并把运行时 hook 传进 adapter/overlays（当前 A 用默认 `lower_element`，含 `Pressable`/`FocusScope` 的内容待 B 接管）；`Context`/`RuntimeCore` 持有 `OverlayWiring`（用宿主注入时钟与 `ReducedMotion` 创建）、把 `wiring.tick` 的返回消息经 `MessageSender` 入队、把 `open_requests` 逐键测量→定位→`complete_open`、把 Toast 事件里的动作/移除消息入队。
3. 输入路由：指针按下先 `wiring.outside_press(point, press_sequence, focus, now)`（本轮 press 序列由适配层递增分配、按下/释放共用），`consumed` 为真即消费并发送返回消息；否则若 `host.pointer_target(point)` 命中浮层/Toast 条目，则按该条目内容（当前浮层内容子树的交互目标，或 Toast 动作/关闭按钮命中矩形 `toast_action_rect`/`toast_close_rect`、Toast 表面 hover 暂停 `set_hovered`）路由；模态打开时（`background_inert`）基础树不接收指针（scrim 拦截）。键盘：`KeyCommand::DismissOverlay { scope }` → `wiring.dismiss_scope(scope, reason, focus, now)`（按原按键 Esc→Escape、Tab→Programmatic）；无浮层意图且 Tooltip 可见时 `escape_tooltip` 消费 Esc；焦点仍在触发者时 Tooltip 的 hover/focus 输入经 `set_tooltip_inputs` 传入（hover 用指针位置 vs 触发者锚点；focus 用焦点目标身份映射）。模态打开时后台焦点/快捷键由 `FocusModel` trap 失效（已有）。
4. 帧调度/绘制：每帧 `now=clock.now()`；`wiring.tick`→`ensure_toast_region`→测 Toast 尺寸（`measure_toast`）→`layout_toasts`→`sync_toast_items`；绘制基础层后按 `host.effective_order()` 组装 `OverlayPaintItem`（跳过 `toast` 区域占位；Popup/Modal 用 `overlay_content` + `overlay_progress/offset` + `scrim` = info.modal 且状态非 Closed；Tooltip 用 `tooltip_text`；Toast 用模型 visible+closing 与 `layout_toasts` 矩形 + `toast_progress/offset` + `toast_info`）交给 `paint_overlay_layer`；`next_deadline` 与 `sender.pending()` 共同决定 `window.refresh()` 预约。
5. 焦点/语义：模态弹出时按模态内容注册的交互目标给 `OverlayFocusHint { opener, initial }`（opener=触发者 FocusId；initial=内容首个可启用可聚焦目标准确计算；当前默认 FocusModel 首成员），Toast 可交互按钮追加在窗口焦点顺序末尾（每条先动作后关闭；模态时无），触发者 expanded/controls 语义属性留给语义/UIA 接线（本记录 §5 接点）；live region：`take_announcements` 的 announcements 交语义树（polite/assertive 预建区域 + 消息子节点；按钮同名组）。
6. 测试（真实窗口/CPU）：`tests/overlays_wiring*.rs` 按任务 D 清单（Popup 打开/翻转平移/外部点击唯一消息/防误触/Esc/退场不可点/中断重开；Modal scrim 覆盖与后台不可达/Tab 循环/初始焦点/归还/配置/后台快捷键失效；Tooltip hover 延迟/立即隐藏/不抢焦点；Toast push→显示→超时 on_remove(Timeout)/动作一次 ActionTriggered/关闭 Dismissed/暂停恢复/模态暂缓/HostCleared/堆叠排队/布尔 live 属性；嵌套浮层父链之上；既有 runtime_layout/runtime_interaction 测试保持）。真实窗口驱动可用 `testing::run_view_script`（不改 testing.rs/test_support.rs）或自建小入口。

## 4. 限制与观察
- 目前 `overlays_wiring.rs` 的 `overlays_wiring` 模块与 `adapter/overlays.rs` 模块在 `lib.rs`/`adapter/mod.rs` 用 `#[allow(dead_code)]` 暂挂：B 挂接消费后移除豁免。
- 浮层内容测量/绘制在 A 阶段使用 `layout::lower_element`（无 hook）：A 只做 CPU 纯逻辑测试；内容含交互/包装节点需等 B 用 `LowerHook` 接管。`overlays_wiring.rs` 的 `Opened/...` 打开消息不由接线代发：`on_open_change(true)` 由 M5 组件/页面在触发器激活时调用节点 `open_message()` 产生。
- Toast 视觉为接线层 v0 近似：表面用 elevation.overlay 配对 + 12dp 圆角/内边距；动作按钮 64×28dp 左下、关闭按钮 24dp 右上「×」；按钮文字样式用 `Text::label`（白/主题文本色），未引入 M5 按钮状态层/焦点环绘制（随 M5 与交互接线完善）；消息用 `Text::body` 完整换行不省略；Toast 高度不足时 `layout_toast_stack` 从最新一条起减少绘制条数（模型层可见 3/等待 16 不变；后续可给模型加可见高度约束）。
- 过渡轨道固定槽位（每类 8 个，`Track` 需 `'static` 名称）；超过并发或减少动态效果时立即完成（语义立即成立，视觉不滞后）；`OverlayPaintItem` 的进度同时驱动 wrapper `opacity` 与向下位移（4dp 浮层 / 8dp Toast）。
- 记录键按元素树路径；打开期间内容子树形状改变会导致键变化（旧键按声明移除关闭、新键重新打开，状态不保留）——M5 应保持节点结构稳定；如需更强身份后续可加显式 id。



## 5. B 阶段（运行时挂载、输入路由与真实窗口闭环；已 rebase 到 runtime interaction + image-runtime）

- 日期：2026-12-27（与 A 同一任务 task-53）。
- 分支 / worktree：`task/m4-overlays-wiring-b`（`D:/Project/Liyunian-worktrees/m4-overlays-wiring-b`），从 A 合并后的 `d7bbc25` 切出；先实现于旧运行时（`runtime.rs`/旧 `adapter/view.rs`），main 合入 runtime interaction（`3757d1c`）、image-runtime（`9bd3b9c`）与 M5 批 1（`dc98ba9`）后 **git rebase main**（冲突文件 `runtime.rs`/`adapter/view.rs`/`adapter/view_session.rs`/`layout.rs`：保留 main 新架构版本，手工把浮层挂接移植到新运行时；`overlays_wiring.rs` 保留 A 的纯逻辑并新增 B 辅助）。
- 改动文件：`gelv/ui/src/overlays_wiring.rs`（B 辅助：`base_overlay_keys`/`wrap_overlay_anchor`/`collect_overlay_anchors`/`overlay_placeholder_box`、`OverlayLowerHook` 改用新 `LowerHook` 签名与 `lower_element_at`、`pointer_hover_at`/`set_window_active_at` 带时钟结清计时、`safe_size`/`toast_rect`/`toast_hit`/`hovered_tooltip_at`/`pointer_hover`、Toast 命中矩形 `toast_action_rect`/`toast_close_rect`、嵌套父链 `parent` 与 `complete_open` 的 `.parent()`）、`gelv/ui/src/runtime.rs`（`RuntimeCore` 持 `OverlayWiring` 与 `overlay_anchors`；`RuntimeHook` 浮层四分支 + 布局后收集探针锚点；`MountCheckHook` 接管四类浮层节点；`next_deadline` 并入浮层截止时间；`handle_overlay_pointer_down/move`、`handle_window_activation`、`handle_key` 的 `DismissOverlay` 与 Esc 兜底；`pointer_hit_at` 的模态/浮层遮挡守卫）、`gelv/ui/src/adapter/view.rs`（`press_sequence`、指针/激活/悬停路由、`render` 中 `has_overlay_decls` 的 catalog 准备与绘制后运行 `overlay_elements_for_frame`（原模块顶层自由函数：同步→tick→测量/定位/complete_open→Toast 布局/镜像→绘制项→`paint_overlay_layer`）、`more` 用 main 的 `frame_wake`）、`gelv/ui/src/adapter/view_session.rs`（`ViewGeometry::overlays` 报告宿主条目与 Toast 可见/关闭中矩形）、`gelv/ui/src/adapter/overlays.rs`（`lower_content` 改 `lower_element_with_hook` + `OverlayLowerHook::permissive`）、`gelv/ui/tests/overlays_wiring.rs` 与 `gelv/ui/tests/overlays_wiring_reduced.rs`（真实窗口）、README §22 与命令、本记录。
- **与 A 记录待做项的落地差异：** (1) 锚点记录不在 `layout.rs` 加默认兜底，而是在运行时 `RuntimeHook::lower` 的浮层分支里 `wrap_overlay_anchor`（`AnchorProbe` 包装触发者，布局后 `collect_overlay_anchors`）——`layout.rs` 完全未改，避免与交互核心冲突；(2) `OverlayWiring` 的同步/测量/打开/Toast 布局/绘制项组装放在适配层 `render`（测量浮层内容/Toast 需要窗口与字体目录），运行时只需提供最近布局的锚点与 `next_deadline`、处理输入路由与命令；(3) 帧调度复用 main 的 `ViewRoot::schedule_deadline`（8ms 上限轮询注入时钟，到达截止才 `refresh_windows`），不再自建定时任务；(4) 帧内 tick 发出的消息（Toast Removed/关闭消息）由 main image-runtime 新增的 `MessageSender::frame_wake` 经 `more` 预约下一帧；(5) 悬停/窗口激活的暂停语义：切换前先用旧状态 `tick(now)` 结清经过时长（`pointer_hover_at`/`set_window_active_at`），否则冻结时钟下长时间悬停后离开会把停驻时长算进倒计时；(6) Modal Esc 在内容里尚无可聚焦目标时由运行时兜底关闭最上层可 Esc 关闭的模态（有 `DismissOverlay` 命令时仍走 `FocusModel` 作用域）。
- **自测（本分支，最终 rebase 到 main `dc98ba9`（M5 批 1）后；此前 9bd3b9c 上已验同一套）：** `cargo fmt --all -- --check`；`cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings`；`cargo test -p gelv-ui --lib overlays`（17，含 wiring 9）；`cargo test -p gelv-ui --lib runtime`（38）；`overlays_position/host/toast/elements`（54）、`api_surface`（19）、`runtime_core`（4）、`runtime_layout`、`runtime_window`、`runtime_window_text`、`view_session`、`view_session_text` 通过；`tests/overlays_wiring.rs`（1，约 36s）与 `tests/overlays_wiring_reduced.rs`（1，约 8s）通过。`tests/runtime_interaction.rs` 在本机真实鼠标/窗口环境下偶发失败（释放后 hover 像素或焦点环像素与期望不符；同一测试在无本次改动的 main `9bd3b9c` 工作树也复现，3 次中 1 次失败），非本次改动引入；单独通过一次。
- **遗留（详见 README §22 B 阶段限制）：** 浮层内容子树里的运行时交互节点（Pressable/FocusScope/TextInput/Scroll/Image）需内容 lowering 走 `RuntimeHook`（需把 `RuntimeHook` 或其等价的“内容 hook”暴露给适配层/共享 Box 槽位与身份路径）；模态初始焦点/opener 归还与 `on_open_change(true)` 打开消息待 M5/交互节点；嵌套在内容里的浮层缺锚点暂不打开；Adaptive 未选中方案内浮层声明顺序限制；Toast 按钮状态层/焦点环/键盘顺序未接。
