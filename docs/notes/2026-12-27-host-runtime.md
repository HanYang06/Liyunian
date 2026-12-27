# 视图宿主与运行时记录（2026-12-27）

任务：M4 视图宿主与运行时（task-44，Timeline tree=tree-d6410adbbe657be9；任务名 `m4-host-runtime`）。分支 `task/m4-host-runtime`，工作树 `D:/Project/Liyunian-worktrees/m4-host-runtime`，从 main `c1fba28` 切出；实现期间 main 前进到 `e16f4c6`（merge: task/m4-scroll 滚动与虚拟化纯模型），已按 `git rebase main`（不 merge main）同步并在 `lib.rs`/`api_surface.rs` 冲突中保留 scroll 与 runtime 全部条目（`PUBLIC_FILES` 19 项含 `runtime.rs` 与 `scroll.rs`，`expected_modules` 含 `runtime`/`scroll`）。实现期间 main 又前进到 `59cf4ef`（merge: task/m4-svg 受限静态 SVG 子集；`src/svg.rs` 为私有 `mod svg`，不改变公开模块清单，`PUBLIC_FILES` 仍 19 项含 `runtime.rs` 与 `scroll.rs`），再次 `git rebase main`：README 冲突按当前 main 重解，保留 SVG 的 image 交付描述/§14 相关条目/`image_svg` 测试与过程记录，同时保留 runtime 全部条目；随后重新跑四项检查（见 §3）。随后 main 再前进到 `75f5fe2`（merge: task/m4-layout 布局原语与 AccessibleName），再次 `git rebase main` 并解决 `api_surface.rs`/`compile_fail.rs`/`README.md` 冲突：保留 layout 的全部公开模块/导出/样式面词表与测试样例（`layout.rs`、`accessible_name.rs`、`pass_layout_public_api.rs`），同时保留 runtime 条目；`PUBLIC_FILES` 最终 21 项（含 `accessible_name.rs`、`layout.rs`、`runtime.rs`、`scroll.rs`），`expected_modules` 含 `layout`/`runtime`/`scroll`，`STYLE_SURFACE_FILES` 为 `[box_model.rs, layout.rs, typography.rs]`；README 保留 layout 的 §16，本任务运行时章节顺延为 §17 并同步本记录引用；`lib.rs`/`compile_fail.rs` 自动与冲突合并后核对。rebase 后分支为 docs 提交（本记录所在）→ `2de3210`（feat）→ `75f5fe2`（main），线性无 merge 节点；重新跑四项检查。写作用域：新增 `gelv/ui/src/runtime.rs`、`gelv/ui/src/adapter/view.rs`、`tests/runtime_core.rs`、`tests/runtime_window.rs`、`tests/runtime_window_text.rs`、`tests/ui/pass_runtime_public_api.rs`、`tests/ui/fail_runtime_update_shape.rs`、本记录；改 `adapter/mod.rs`、`adapter/app.rs`（仅 `render_text_scene` 可见性）、`adapter/test_support.rs`、`testing.rs`、`lib.rs`、`tests/api_surface.rs`、`tests/compile_fail.rs`、`README.md`、`gelv/ui/Cargo.toml`/`Cargo.lock`（`futures = "0.3"`，复用 Cargo.lock 中已有 0.3.34，无新包）。未改根 `Cargo.toml`、AGENTS/roadmap/todo、设计文档、既有基线。

## 1. 交付状态（最小垂直切片）

已实现并测试：
- 公开入口 `ViewHost<S, M>`：`new`/`with_app_scale`（非法值 `run` 返回错误不 panic）/`with_reduced_motion`/`with_clock`/`run`；初始视图在开窗前校验（`validate()` + 可挂载检查；失败返回 `Err` 不挂载窗口）；窗口关闭返回 `Ok(())`；后续重建/渲染失败写回结果并 `cx.quit()` 返回 `Err`。
- `MessageSender<M>: Clone`：`send` 入队并唤醒（不直接调用 `update`）；`M: Send` 时 `Send + Sync`（`Mutex` 邮箱 + 无界唤醒通道）；宿主结束后关闭邮箱、清空队列与唤醒回调，之后 `send` 是 no-op；`Host` 静态入口 `Host::new(theme, Box)` 语义不变。
- 消息 FIFO 批处理：每批逐条 `update`（批内新投递进入下一批，不同步递归），每批结束一次 `view(&S)` + `validate()` + 可挂载检查 + 替换根元素，每帧最多 256 条（`MAX_MESSAGES_PER_FRAME`）、超限留在队列并在帧末 `window.refresh()` 预约下一帧；同一帧多批只在 `ViewRoot::render` 末尾布局/绘制一次。
- 帧调度基础：注入 `Clock`（默认 `SystemClock`，测试 `ManualClock`）；`ReducedMotion` 由宿主保存（当前无状态层消费者）；`next_deadline` 预留恒 `None`；空闲不请求帧；真实窗口根视图把 GPUI 键盘按下/释放、指针移动/按下/释放与窗口失焦归一化进 `KeyDispatcher`/`FocusModel`/`PointerModel`；滚轮事件预留为空操作。
- 挂载/绘制最小切片：`check_mountable` 只接受 `Box`/`Text` 根（其它节点类别返回含 `kind` 的可读 `UiError`）；Box 根复用 `RenderContext::layout` + `paint_scene`；Text 根复用 `TextScene`/`Node::Text`（`app::render_text_scene`，从 (0,0) 以视口宽度为可用宽度、首次需要时惰性建 `FontCatalog`）；`adapter/view.rs` 的 `ViewRoot` 在每个 `render` 开头调用 `RuntimeCore::step(clock.now())` 处理消息/重建，再画一次。
- 测试：`runtime::tests` 10 项（消息/批/上限/重建诊断/未知节点/发送句柄/焦点/指针/ReducedMotion/身份路径）、`runtime_core` 4 项（开窗前错误路径、发送句柄类型）、`runtime_window`（Box 根真实窗口：消息/跨线程/同帧多批/空闲 0 帧/背景色截图/关闭取回状态）、`runtime_window_text`（Text 根真实窗口：墨迹与换文案重建）、`api_surface` 11 项、`run_view_script` 最小测试驱动。

尚未接入（随并行子系统合入后扩展，接口见 `README.md` §17 与 §10 运行时条目）：
- 布局原语节点（`HStack`/`VStack`/`Grid`/`Spacer`/`Adaptive`/`SplitPane`）与 `ChildLayout`/`allocate_fill` 挂载、未选分支不挂载、`Adaptive` 重选。
- 交互原语 `Pressable`/`FocusScope`：焦点目标/作用域注册、`PointerHit` 命中（当前恒 `None`）、`Activate`/`FocusRequest`/`KeyCommand` → 状态层与 `on_press`/`on_press_with` 消息、焦点环窗口级绘制、disabled 不命中。
- 滚动/虚拟化节点：`Scroll`/`VirtualList` 节点挂载、滚轮/键盘 `ScrollCommand`/滚动条拖拽路由、滚动条绘制、焦点滚入与滚动条淡出的 `next_deadline`。
- 文本输入：`TextInput` 节点、`KeyCommand::TextInput` → `TextInputModel`、`TextInputState` 按句柄身份对齐、IME 归一化（`ImeDisposition` 当前恒 `Inactive`）。
- 浮层/Toast：节点收集与窗口级层、`DismissOverlay`、模态 inert/焦点归还、Toast 计时。
- 语义/UIA：语义骨架与 `TreeBuilder`、`ActionHandler` 同命令路径。
- 状态层/过渡/计时器：`FocusChange`/`PointerOutcome` → `InteractionEvent` → `StateLayer` tick（`ReducedMotion` 传入）、`TransitionRuntime` 的 `is_idle`/`next_deadline`/`poll_completed` 接入帧调度；当前核心无过渡轨道与计时器。
- `Host` 与 `ViewHost` 共用窗口运行循环：当前 `ViewHost::run` 走 `adapter::view::run_view_window`（独立根视图），与 `Host` 只共用字体注册/窗口选项与 Box/Text 绘制函数。
- 完整 `ViewSession`/`ViewCapture`/`ViewGeometry`/`InputStep` 扩展属 `m4-testing-extension`；本任务只提供最小脚本驱动 `testing::run_view_script`（`ViewRunStep`/`ViewRunCapture`/`ViewRunStepReport`/`ViewRunReport`），不与契约冻结名冲突。

## 2. 关键决定

### 2.1 分层：公开平台无关核心 + 私有 GPUI 根视图
`src/runtime.rs` 不引用 GPUI：公开 `ViewHost`/`MessageSender`，crate 私有 `ViewHostParts`/`RuntimeCore`/`FRAME` 常量、`check_mountable`、`identity_path`。GPUI 全部在 `src/adapter/view.rs`（`ViewRoot<S, M>`、事件归一化、绘制、唤醒泵）与既有 `adapter/{paint,text,app}`。`ViewHost::run` 在开窗前调用一次 `view` 做校验并把初始 `Element` 交给 `RuntimeCore`（不再调用第二次），经 `adapter::view::run_view_window(parts)` 打开窗口。`ViewRoot::render` 每帧顺序：`begin_frame()` → `step(clock.now())`（消息批 + 重建）→ 取当前根元素（Box 或 Text）→ 布局/绘制一次 → `end_frame()` 若仍有消息则 `window.refresh()`。

### 2.2 消息、批处理与唤醒（含实测修正）
邮箱：`Mutex<MailboxState<M>>`（`VecDeque`、`closed`、`frame_active`、`wake: Option<Arc<dyn Fn()+Send+Sync>>`）。`push` 在锁内入队并读 `wake`，锁外调用（避免回调重入死锁）；`closed` 后丢弃。`close()` 置关闭、清队列与唤醒回调。`take_batch(max)` 取至多 `max` 条作为一批。
批处理：`step(now)` 循环：预算 = 256 − 本帧已处理；取批次；逐条 `update`；批末 `rebuild()`（`view` → `validate` → `check_mountable` → 替换 `current`）；直到预算用尽或队列为空。因此一批内多条消息合并为一次重建，`update` 内新投递进入下一批（同帧继续直到预算）；实测 3→2→1→0 的链式自投递为 4 批、1 次 `step`、1 次帧绘制。
唤醒：`MessageSender::send` → 唤醒回调向 `futures::channel::mpsc::unbounded::<()>()` 发信号；`ViewHost` 打开窗口后在前景任务里循环 `recv().await` 并调 `AsyncApp` 的 `refresh_windows()`。初版实现中 `update` 自投递也触发唤醒，导致同帧多批后多出一个空帧（真实窗口测试实测 delta=2）；修正为 `MailboxState.frame_active`：帧内 `push` 不唤醒，帧末 `end_frame()` 返回是否仍有队列并要求适配层 `window.refresh()`。真实窗口测试断言 `Send`/`SendFromThread` 各 1 帧、链式自投递 1 帧、`WaitIdle`/`AdvanceClock` 0 帧。

### 2.3 帧调度与时间
当前只由消息、输入导致的状态变化（`cx.notify()`）与 `window.refresh()` 请求帧；没有到期过渡/计时器，`next_deadline(now)` 恒 `None`（接口预留：状态层/过渡/计时器的绝对 `Duration` 截止时间汇总后由适配层预约定时帧；`Clock` 只通过注入对象读取，`step(now)` 显式接收当前时刻）。`ReducedMotion` 默认 `Full`（尚未读取系统设置），`with_reduced_motion` 显式注入；保存于核心待状态层/过渡接入后使用。

### 2.4 挂载与绘制边界
`check_mountable` 只接受 `as_box()`/`as_text()`；其它节点类别挂载期返回 `Err(UiError)` 含 `kind`（不静默、不画空白）。Box 根：`RenderContext::layout(&scene)` → `paint::paint_scene`（背景/边框/圆角/裁剪/阴影既有路径）。Text 根：`TextScene { items: [TextSceneItem { text, origin: (0,0), max_width: Some(viewport_dp.width), clip: None }] }` → `app::render_text_scene`（公开 `Text` → `TextMeasure`/`TextLayout` → `Node::Text` → 逐簇绘制，字体目录首次需要时由 `assets/fonts/` 构建一次；`render_text_scene` 的可见性从 `fn` 改为 `pub(crate)`）。没有把 `Text` 塞进 Box 子项或新造挂载树：Box 的子项当前只能是 Box，Text 根是独立单项。身份：`identity_path(parent, index)` 预留「父身份 + 声明顺序」；本切片无短暂状态/句柄/焦点目标可对齐；`FocusModel`/`KeyDispatcher`/`PointerModel` 归 `RuntimeCore` 所有，重建不会重置焦点模型（CPU 单测验证焦点保持与目标移除回退）。

### 2.5 事件归一化
`KeyDownEvent`/`KeyUpEvent`：`keystroke.key` → `focus::Key`（tab/enter/space/escape/backspace/delete/up/down/left/right/home/end/pageup/pagedown/单字符；其余返回 `None` 不分发）；`Modifiers{control,platform,shift,alt}` → `FocusModifiers`（control 或 platform → 主修饰键，Windows-first 下即 Ctrl）；`is_held` → `repeat`；`phase` 由事件类型决定。经 `RuntimeCore::handle_key` → `KeyDispatcher::dispatch(&mut FocusModel, KeyEvent, KeyEnvironment { ime: Inactive, now: clock.now() })`；返回值只在 `focus_change` 或 `command` 存在时为 true（`cx.notify()`）。指针：`MouseDown/MouseUp/MouseMove` 的位置按 `UiScale` 的应用缩放换算回 dp，命中恒 `None`（无交互目标），交 `PointerModel::handle`；窗口失焦经 `cx.observe_window_activation` + `!window.is_window_active()` → `PointerEvent::WindowBlur`；滚轮事件空操作待 `Scroll` 节点。真实窗口测试观察到 GPUI 本身在按键分发时可能调度一帧（即使运行时没有 `notify`），因此测试对按键步不断言帧数不变，而断言其后的 `WaitIdle` 为 0 帧与 CPU 单测断言未消费字符键不请求帧。

### 2.6 作者错误与运行时错误
初始视图：`validate()`（`diagnostic` 元素、空/空白消息兜底「元素校验失败：诊断消息为空」）与 `check_mountable` 都在 `ViewHost::run` 开窗前执行，失败返回 `Err(UiError)` 不打开窗口（`tests/runtime_core.rs` 覆盖非法缩放 0/NaN/-1、初始诊断、空白诊断）。后续重建失败：`step` 返回 `Err`，`ViewRoot::fail` 写回 `outcome`、`end_frame()`、`cx.quit()`；CPU 单测断言旧树不被替换（事务边界）；真实窗口错误路径的返回由 `runtime_error`/`outcome` 机制承接（本次真实窗口测试未触发重建错误；`ViewRoot::fail` 代码路径与 CPU 重建错误单测覆盖核心逻辑）。

## 3. 测试证据（本机 Windows 11、显示 125%）
- `cargo test -p gelv-ui --lib runtime::tests`：10 passed（FIFO/批/上限/重建诊断/未知节点/发送句柄/焦点/指针/ReducedMotion/身份路径）。
- `cargo test -p gelv-ui --test runtime_core`：4 passed（发送句柄 Clone+Send+Sync、非法缩放、初始诊断、builder 链）。
- `cargo test -p gelv-ui --test runtime_window`：1 passed（真实窗口 Box 根：消息/跨线程唤醒/同帧多批 1 帧/空闲与时钟 0 帧/背景色截图闭环/关闭取回状态 `count=5, log=[1,2,3,4,5]`）。
- `cargo test -p gelv-ui --test runtime_window_text`：1 passed（真实窗口 Text 根：初始与换文案后墨迹 >100 像素、两帧差异 >30 像素、空闲与时钟 0 帧）。
- `cargo test -p gelv-ui --test api_surface`：11 passed（`PUBLIC_FILES` 19 项含 `runtime.rs` 与 `scroll.rs`、`expected_modules` 含 `runtime`/`scroll`、根重导出含 `ViewHost`/`MessageSender`；`ViewHost`/`MessageSender` 未触发底座禁用词，`runtime.rs` 不引用 GPUI）。
- `TRYBUILD=overwrite cargo test -p gelv-ui --test compile_fail` 生成 `tests/ui/fail_runtime_update_shape.stderr`（update 返回非 `()` 的 E0271，已审阅），随后不带 overwrite 重跑 compile_fail 通过；`pass_runtime_public_api.rs` 通过。
- 全量标准检查（worktree 根目录）：`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 通过（0 warning/0 error；修了 `type_complexity`/`too_many_arguments`/`too_many_lines`（新测试模块允许）、`redundant_closure`（`App::refresh_windows` 直接作函数指针、`PoisonError::into_inner`）、`unused_self`、`needless_pass_by_value`、测试里的 cast/assert lint）；`cargo test --workspace --locked` 全部通过（72 条 `test result: ok` 含 Doc-tests，0 FAILED；runtime 单元 10、runtime_core 4、runtime_window 1、runtime_window_text 1、api_surface 11；compile_fail 20 fail + 4 pass；scroll/focus/image/typography 与既有基线测试全过）；`cargo deny check` 通过（advisories/bans/licenses/sources ok）。

## 4. 遗留与交接
见 `README.md` §17 的「分批与预留接口」「明确不在最小切片内」与 §10 运行时条目；要点：布局/交互/滚动/文本输入/浮层/语义节点与命中/焦点环/命令消费/状态层与过渡计时器/系统减少动态效果读取/`Host` 与 `ViewHost` 共用运行循环/完整 `ViewSession` 均未接入。后续任务合入后：在 `runtime.rs` 的 `check_mountable`/`RuntimeCore` 加 `as_any().downcast_ref` 分派与挂载逻辑、身份表/命令消费、`next_deadline` 汇总；在 `adapter/view.rs` 把命中（`LaidOutBox::hit_test` + 元素身份 → `PointerHit`）、滚轮/IME、焦点环层与光标接入。

## 5. 与设计/契约的一致性
按 component-runtime.md §4–§7 与 element-runtime-contract §3.3/§3.4/§6.1 实现：`ViewHost`/`MessageSender` 形状与命名、`Host` 不增加 view/update、每帧 256 条上限、每批一次重建、同帧一次布局绘制、初始错误开窗前返回、固定主题单窗口、`MessageSender` 关闭后 no-op 均符合。已知与设计稿的差异/延迟项：默认减少动态效果未读取系统设置（显式注入仍可用）；`Host`/`ViewHost` 未共用窗口运行循环（分别 `adapter::app::run_host_window` 与 `adapter::view::run_view_window`）；`ViewSession` 完整 API 延后由测试扩展任务冻结（本任务最小脚本驱动命名不同避免抢占）。未改设计文档。
