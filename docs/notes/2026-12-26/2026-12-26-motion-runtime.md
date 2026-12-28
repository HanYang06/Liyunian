# 动效运行时（M4 第 7 步）过程记录（2026-12-26 起，2026-12-27 收尾）

任务：M4 第 7 步「状态层与动效运行时」中的动效运行时（task-30，Timeline tree=tree-d6410adbbe657be9，tasks=m4-motion）。分支 `task/m4-motion`，worktree `D:/Project/Liyunian-worktrees/m4-motion`，从 main `868556c` 切出。写作用域：`gelv/ui/src/motion.rs`、`gelv/ui/tests/motion.rs`、`gelv/ui/src/lib.rs`、`gelv/ui/tests/api_surface.rs`、`gelv/ui/README.md`、`docs/notes/`。

本记录是过程记录：记下设计依据、取舍与证据；当前事实以 `gelv/ui/README.md` §7/§9/§10 与 `gelv/ui/src/motion.rs` 的文档为准。

## 1. 依据与起点

设计依据是 `docs/design/liyunian-gelv/motion.md`（§2 token、§3 标准过渡、§4 运行机制、§5 中断重定向、§6 减少动态效果、§7 与主题/抬升/浮层的关系），以及 roadmap M4 第 7 步「动效运行时（时长与曲线求值、过渡运行器、中断重定向、减少动态效果、可控时钟）在底座与度量之后尽早建立」。

起点上已经有：`gelv/ui/src/time.rs` 的 `Clock` / `SystemClock` / `ManualClock`（可注入、可作 trait object、没有全局时钟）；`gelv/ui/src/tokens.rs` 的 5 个 `DURATION_*` 与 4 个 `EASING_*` 句柄；`themes/base.css` 的 `--motion-duration-*`（0/90/150/240/320ms）与 `--motion-easing-*`（standard / enter / exit / linear 四条 cubic-bezier）；`gelv_token::Easing` 的四个控制参数访问器（`x1()`、`y1()`、`x2()`、`y2()`）与 `gelv_token::Duration::ms()`。`gelv/ui` 的 API 守卫（`tests/api_surface.rs`）要求公共文件不得出现 GPUI 类型/底座标识符，公共 `fn` 签名不得暴露裸 `Easing` 等值类型，新公开模块必须进入 `PUBLIC_FILES` 与导出快照。

需要新起 `src/motion.rs`，且不能依赖尚未存在的颜色/状态/浮层/滚动子系统：运行时以 `Interpolate` trait 泛型化，颜色与几何值类型由各自 owner 实现；标准过渡目录只定义时间与动效性质，不消费颜色或状态。

## 2. 决定

### 2.1 时间与运行器状态模型

1. **时钟只通过注入的 trait object 进入**：`TransitionRuntime::new(theme, clock: Arc<dyn Clock + Send + Sync>, reduced_motion)` 保存 `Arc<dyn Clock + Send + Sync>`，不读系统时间、不 `sleep`、无 `static`/全局可变时钟。`tick(now)` 仍显式接收时间戳（测试可以传入任意确定时间），`track` / `retarget` / `cancel` / `remove` / `set_reduced_motion` 用注入时钟的 `now()` 处理起始时间、当前值与立即完成。多个运行器各自持有不同时钟，互不影响（测试覆盖）。
2. **每个 track 是稳定标识 `Track(&'static str)`，同一时刻只有一段过渡**；条目保留 `from`、`to`、`value`、`start`、`duration`、`curve`、`timing`、`progress`、`eased`、`status`。状态为 `Running` / `Completed` / `Cancelled`；完成与取消的条目保留在表里供 `status`/`value`/`transition` 查询，直到被替换或 `remove`/`clear`。
3. **完成通知选择 poll 而非回调**：完成事件进 `VecDeque`，由 `poll_completed()` 拉取并清空，每段完成的过渡至多出现一次。运行器不持有组件引用，卸载后不存在悬挂回调；`remove(track)` 会先按当前时钟刷新值，再移除条目并丢弃该 track 尚未拉取的完成事件。
4. **替换与重定向语义**：同一 track 再次 `track(from, to)` 时直接把旧条目替换为新过渡，运行中的旧过渡被静默取消（不产生完成事件）；旧条目已完成且事件未拉取时，其完成事件保留（它确实完成过）。`retarget(to)` 要求 track 已存在（否则返回 `false`，调用方需先用 `track` 给起点）：先把旧过渡按当前时钟推进到当前值（若其实已到点则先正常完成并入队一次事件），再以该当前值为新 `from`、新目标为 `to` 建立过渡——不跳回起点、不叠加第二段过渡。`cancel(track)` 同样先按当前时钟刷新值，只有仍在运行的过渡会变为 `Cancelled` 并冻结（返回 `true`）；到点的过渡先按完成处理并返回 `false`；取消的过渡不再产生完成事件；之后可以 `retarget` 从冻结值续接。
5. **`tick(now)` 是唯一批量推进入口**：只处理 `Running` 条目；早于起点的 `now` 按进度 0；到点时精确落到 `to`（`progress = eased = 1`），避免浮点误差残留；`BTreeMap` 的键序让完成事件顺序稳定。`next_deadline()` 返回运行中过渡最早结束的绝对时间（`start.saturating_add(duration)`），`is_idle()` 等价于 `active_count() == 0`；静止后没有待办帧或定时器，运行器不自己调度任何东西。
6. **泛型值类型**：`TransitionRuntime<V: Interpolate = f64>`；`Interpolate` 只要求 `Clone` 与 `interpolate(from, to, progress)`，为 `f64`、`f32` 内置实现；颜色、点位等以不透明新类型自行实现。运行器不解释颜色、布局或状态任何语义。

### 2.2 时长与缓动只来自主题 token

1. `DurationRole`（instant / fast / normal / slow / deliberate）与 `EasingRole`（standard / enter / exit / linear）是 `motion.*` 九个 token 的闭集角色；`DurationRole::token()` / `EasingRole::token()` 返回标准 `Token<...>` 句柄。公共的过渡配置是 `TransitionTiming { duration: DurationRole, easing: EasingRole }`，不出现裸毫秒或 `f64` 时长；唯一的 `f64` 进度出现在曲线求值与插值系数上。
2. `TransitionTokens::from_theme(&Theme)` 一次性从已预热快照读出五个时长（`Duration::ms()` → `std::time::Duration`）与四条曲线（四个控制参数 → `EasingCurve`）；之后求值不再访问快照、不做字符串查找。主题在 `gelv-theme` 已保证九个角色齐全且类型正确，因此解析无失败路径、无硬编码回退。
3. 防御性时长换算：零、负数、`NaN`、正负无穷按零时长处理（立即完成）；超出 `std::time::Duration` 可表示范围的极大有限值饱和到 `Duration::MAX`，后续 `start + duration` 用饱和加法，不 panic。主题 token 层本来就拒绝负值/非 `ms`/非有限值，这里只是让运行器对任何 `f64` 输入不崩。

### 2.3 缓动求值

1. `EasingCurve` 的四个控制参数来自主题 `Easing` token，构造函数不公开，页面不能自造贝塞尔；`sample(progress)` 是纯函数：`progress <= 0` / `NaN` → `0.0`，`progress >= 1`（含正无穷）→ `1.0`，端点精确；`x1 = y1` 且 `x2 = y2` 时曲线是恒等（`linear` token），直接返回 `progress`；其余情况按 `x(t) = progress` 二分 64 次（`x(t)` 在 `x1, x2 ∈ [0,1]` 时单调不减，token 转换器已按契约校验）再求 `y(t)`。
2. 不夹取 `y` 方向：`y1/y2` 允许过冲的曲线会被忠实求值（基座四曲线不过冲，但类型层不禁止，测试用 `(0.2, 1.6, 0.8, -0.6)` 验证不夹取）；`Interpolate` 的线性公式因此要在 `progress ≥ 0` 或过冲时都成立。
3. 测试锁定主题三条非恒等曲线在 0.1/0.25/0.5/0.75/0.9 的参考采样值（由独立二分脚本给出）、端点逐位精确、1000 点采样单调不减、重复采样逐位一致，以及方向语义（enter 中点高于线性、exit 中点低于线性、standard 高于线性）。

### 2.4 减少动态效果

1. 宿主/系统把结果构造成 `ReducedMotion::{Full, Reduced}`（`from_flag(bool)`）在创建运行器时注入，或用 `set_reduced_motion` 更新；运行器不读取系统设置。
2. 选择 `Reduced` 时，所有过渡立即到达目标：`track` / `retarget` 新建的过渡直接是 `Completed`，`duration` 记为零（等价 `instant`），`value = to`，`progress = eased = 1`，同时入队一次完成事件，不产生活动帧、不设置 deadline。视图仍保留请求的 `timing` 角色以便诊断。
3. 运行中途切到 `Reduced`：所有 `Running` 条目立即落到各自 `to`、标记 `Completed` 并按 track 顺序各入队一次完成事件（保留原 `start`/`duration` 字段）；已完成/已取消的条目不变；再次 `tick` 不会重复入队。切回 `Full` 只影响之后新建的过渡，不恢复已立即完成的过渡。
4. 取舍：motion.md §6 写「可用极短透明度变化或立即切换」，本实现统一选**立即切换**。原因是没有专门的 reduced-motion 时长 token，发明一个「最短过渡」会违反「所有时长来自 token」；立即切换只用 `motion.duration.instant` 的零时长语义，对所有标准条目一致且可测试。减少动态效果不改变状态语义、焦点可见性、点击区域与超时逻辑——这些由各自子系统保持；必要的忙碌反馈（不定进度等）由组件保留静态表达，而不是靠运行器继续运动。

### 2.5 标准过渡目录

`StandardTransition` 共 15 项，只带时长/缓动角色与 `spatial()` / `loops()` 两个性质标记；不消费颜色、状态层或任何组件类型。

| 条目 | 时长 + 缓动 | spatial | loops | 说明 |
| --- | --- | --- | --- | --- |
| `Hover` / `Pressed` / `Selected` / `Disabled` | fast + standard | 否 | 否 | 状态层/颜色反馈，motion.md §3「fast 内过渡」 |
| `FocusRing` | instant + linear | 否 | 否 | 立即显示；不延迟焦点、不做跨控件滑动（motion.md §3、§7） |
| `OverlayEnter` | normal + enter | 是 | 否 | 浮层进入（小范围位移或透明度） |
| `OverlayExit` | fast + exit | 是 | 否 | 浮层退场；结束后才从宿主移除 |
| `TooltipEnter` | normal + enter | 是 | 否 | 延迟显示由浮层逻辑控制；动画用 normal |
| `TooltipHide` | fast + exit | 是 | 否 | 文档允许「即时或 fast」，统一走 exit 的 fast |
| `ToastEnter` | normal + enter | 是 | 否 | Toast 进入 normal |
| `ToastExit` | fast + exit | 是 | 否 | Toast 退场 fast |
| `ScrollbarFade` | fast + exit | 否 | 否 | 滚动条空闲淡出（scrolling.md §4 + motion.md「按动效 token 淡出」） |
| `ScrollTo` | deliberate + standard | 是 | 否 | 程序化 scroll-to 的上界（320ms）；滚动子系统按距离用同一组角色构造更短的 `TransitionTiming`；滚轮/触控板滚动不加缓动 |
| `ProgressLoop` | slow + linear | 是 | 是 | 不定进度线性循环；减少动态效果下停止运动，组件保留静态忙碌表达 |
| `LayoutResize` | deliberate + standard | 是 | 否 | 「原则上不做」；确需时必须可中断、可 retarget |

备注：`ScrollTo` 的具体上界时长文档只规定「受距离限制」，这里选 `deliberate` + `standard` 作为统一上界并写进目录与文档；滚动子系统可以要求更紧的上界，届时只改目录一项。`TooltipHide` 文档允许「即时或 fast」，选择 fast + exit 以便与其它退场一致；需要即时隐藏的组件可直接不经过渡或使用 `track` 后立即 `remove`。

### 2.6 公开 API 与封口守卫

- 新公开模块 `pub mod motion`；根重导出 13 个名字：`TransitionRuntime`、`TransitionTokens`、`TransitionTiming`、`TransitionStatus`、`TransitionView`、`CompletedTransition`、`EasingCurve`、`DurationRole`、`EasingRole`、`ReducedMotion`、`StandardTransition`、`Track`、`Interpolate`。
- 命名避开 `Motion*` 前缀，避免 clippy `module_name_repetitions`（模块名 `motion`）并让根重导出读起来是过渡/时间概念。
- 签名只出现 `Token<Easing>` / `Token<gelv_token::Duration>`（在 `Token<...>` 泛型内，守卫的 `strip_token_generics` 会剥掉），没有裸 `Easing`、`Color` 等值类型，也没有 GPUI 类型、裸样式或裸时长。`motion.rs` 只加入 `PUBLIC_FILES`（不是样式面文件，不加入 `STYLE_SURFACE_FILES`）；导出快照的 `expected_modules` / `expected_uses` 同步更新。
- 未新增依赖；`Cargo.toml` 未改，`Cargo.lock` 未变。

## 3. 与状态层、浮层、滚动条、进度的接点

- **状态层**：`Hover` / `Pressed` / `Selected` / `Disabled` 条目用于状态层透明度或前景/背景分量的插值；每个状态属性一个 `Track`（例如 `state.hover.overlay`），`from`/`to` 由状态层决定；状态语义在输入发生时立即成立，动画只影响绘制值。焦点环用 `FocusRing`（立即显示），不延迟、不跨控件滑动。
- **浮层**：打开时 `track("overlay.opacity", 0.0, 1.0, OverlayEnter.timing())`（位移/透明度同理）；关闭时 `retarget(..., OverlayExit.timing())` 从当前值回落；关闭中的浮层不可交互，`poll_completed()` 收到该 track 的 `CompletedTransition` 后才从宿主移除。退场中重新打开时用 `OverlayEnter.timing()` 再次 `retarget`，从当前值续接回 Open，不跳回起点、不叠加第二段。Tooltip 用 `TooltipEnter` / `TooltipHide`，Toast 用 `ToastEnter` / `ToastExit`；`remove(track)` 在浮层真正卸载时清理，丢弃未拉取的完成事件。
- **滚动条**：`ScrollbarFade` 用于空闲淡出；滚轮/触控板滚动直接更新偏移，不经过渡；程序化 scroll-to 用 `ScrollTo` 作为上界并由滚动子系统按距离组合 `TransitionTiming::new(更短时长角色, EasingRole::Standard)`，新目标用 `retarget` 中断旧滚动；减少动态效果下运行器立即完成。
- **进度**：`ProgressLoop` 的 `slow + linear` 与 `loops()` 供进度组件驱动不定进度；减少动态效果下运行器立即完成（不循环），组件必须保留静态忙碌表达与可访问值（motion.md §6）。确定性进度随数据更新，不经过渡。
- **宿主/适配层**：宿主读取系统「减少动态效果」并构造 `ReducedMotion`，在每帧或状态更新后调用 `tick(now)` 与 `poll_completed()`；只在 `!is_idle()` 时请求动画帧，必要时以 `next_deadline()` 安排收尾。主题切换是整快照替换：换主题后新建运行器（或至少重新 `TransitionTokens::from_theme`），不在两套 token 之间插值。

## 4. 证据

- 单元测试（`gelv/ui/src/motion.rs` 的 `mod tests`，12 项）：线性曲线恒等与越界/NaN 夹取；standard/enter/exit 参考采样值；曲线方向语义；1000 点单调与逐位确定性；过冲不夹取；`duration_from_ms` 对零/负/NaN/无穷/普通值/`f64::MAX` 的换算；九角色名称与 token key 对应；15 项目录的 timing/spatial/loops/名称唯一；`ReducedMotion`/`TransitionStatus`/`Track` 名称与标志；`f64`/`f32` 插值端点与过冲外推；零时长（`[Duration::ZERO; 5]`）立即完成且无活动帧、完成事件只一次；`Duration::MAX` 时长下 `next_deadline` 饱和且 `tick(Duration::MAX)` 精确完成。
- 集成测试（`gelv/ui/tests/motion.rs`，14 项）：真实仓库主题（`testing::repository_theme(ThemeProfile::Light)`）解析九个 token 并与句柄/控制参数逐项对照；主题四曲线端点/越界/NaN/单调/逐位确定性/方向；`ManualClock` 推进 `Hover` 过渡到完成（tick 前值不变、tick 后按主题曲线采样、到点精确为 `to`、完成事件仅一次、静止后 `next_deadline = None`）；早于起点按进度 0 与到点完成；`retarget` 中途反向不跳变（`from = 当前值`、9ms 后 45/50、连续改目标只产生最后一次完成事件、未知 track 返回 `false`）；替换 track 静默取消旧过渡、取消冻结值且无完成事件、取消后 `retarget` 从冻结值续接；`remove` 丢弃已完成待取事件并返回运行中当前值、`clear` 清空；`ReducedMotion::Reduced` 立即完成与 `retarget` 立即落点；中途切到 `Reduced` 时多个运行中过渡立即落点并按 track 顺序入队、切回 `Full` 后新过渡恢复按主题时长运行；`FocusRing` 即时完成且 `OverlayEnter` 四分之一处与主题 `enter` 曲线采样一致、`OverlayExit` 用 `fast` 并从当前值退场、只有退场产生一次完成事件；`next_deadline` 取最早结束的过渡；两个运行器（两个 `ManualClock`/`dyn Clock` trait object）互不影响且可分别完成；自定义值类型 `Offset` 实现 `Interpolate`；目录条目在真实主题上解析为 token 时长与曲线。
- API 守卫：`cargo test -p gelv-ui --test api_surface --locked` 5 项通过（`motion.rs` 已登记进 `PUBLIC_FILES`；`motion` 模块与三条 `pub use motion::...` 进入导出快照；GPUI 标识符扫描、裸值类型扫描均通过）。
- 命令（worktree 根目录）：`cargo test -p gelv-ui --lib --locked`（23 passed，含现有 11 项与新增 12 项）、`cargo test -p gelv-ui --test motion --test api_surface --locked`（14 + 5 passed）、`cargo clippy -p gelv-ui --all-targets --all-features --locked -- -D warnings` 通过；全量 workspace 四项检查在本任务合并 main 后运行，结果见提交报告。

## 5. 遗留与后续

1. **宿主与适配层接线未做**（不在本任务）：宿主读取系统减少动态效果并注入 `ReducedMotion`；适配层按 `is_idle` / `next_deadline` 申请帧并在每帧 `tick(now)` / `poll_completed()`；`Host` 目前只运行静态 Box 场景。
2. **消费方未接入**：状态层（`src/state.rs`）、浮层（`src/overlays.rs`）、滚动（`src/scroll.rs`）与进度组件尚未存在/尚未调用运行器；它们接入时按第 3 节的接点使用，不需要改本模块。
3. **值类型**：`Interpolate` 目前只内置 `f32` / `f64`；颜色（sRGB 合成插值或分段）与 `Point` / 尺寸等由对应子系统实现，避免把颜色语义塞进动效运行时。
4. **`ScrollTo` 与 `ProgressLoop`**：距离限制的时长组合与循环节奏由滚动/进度子系统驱动；运行器只提供角色组合与 `retarget`。
5. **减少动态效果策略**：统一为立即切换；若以后视觉验收需要「极短透明度」，应先在 motion.md/token 增加相应角色（例如专门的 reduced-motion 时长或条目策略），再在此扩展，而不是在组件里写裸毫秒。
6. **主题切换**：运行器持有创建时解析出的 `TransitionTokens`；主题切换（整快照替换）后需要新建运行器。若宿主希望同一运行器跨主题重用，可以后续增加 `reload_tokens(&Theme)`（会保留 track 与当前值；本次未做，避免在主题切换路径上隐藏状态迁移）。
7. **合并 main**：多个任务并行改 `gelv/ui/src/lib.rs`、`tests/api_surface.rs`、`README.md` 与 `Cargo.lock`，提交前按 `git merge main` 解决冲突并保留双方改动；合并结果与冲突处理记录在提交报告中。
