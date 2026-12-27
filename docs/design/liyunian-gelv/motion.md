# 动效

相关文档：[elevation.md](elevation.md) · [overlays.md](overlays.md) · [accessibility.md](accessibility.md) · [theme-metrics.md](theme-metrics.md) · [scrolling.md](scrolling.md) · [toast.md](toast.md)

## 1. 它是什么

动效子系统定义基座里时间如何被命名、使用、打断与降级：时长与曲线 token、标准过渡目录、过渡运行器、进入与退场规则、中断重定向与减少动态效果。页面转场、弹簧编排与复杂视觉演出不属于基座。

它属于原语层的视觉基础，原则是：**动效用来表达状态变化，不用来延迟状态生效。** 输入、焦点、开关、打开与关闭的语义在操作发生的那一刻成立，动画只做视觉插值。

## 2. Token

### 2.1 时长

~~~text
motion.duration.instant = 0ms
motion.duration.fast = 90ms
motion.duration.normal = 150ms
motion.duration.slow = 240ms
motion.duration.deliberate = 320ms
~~~

五个时长角色是闭集（`DurationRole::{Instant, Fast, Normal, Slow, Deliberate}`），值来自 `themes/base.css` 的 `motion.duration.*` token；角色名稳定，数值可以在主题里调整而不改角色名与组件代码。惯例映射如下：

| 场景 | 时长 |
| --- | --- |
| hover、pressed 等即时反馈 | fast 或更短 |
| 小浮层、Tooltip 淡入 | normal |
| Dialog、Popover 出现与退场 | normal，退场用更短的一档（fast） |
| Toast 进与出 | normal 与 fast |
| 改变布局大小的连续动画 | 默认不用；确需时 deliberate 且可中断 |
| 页面转场、复杂编排 | 不在基座 |

`gelv_token::Duration` 只接受以 `ms` 结尾的非负十进制值（例如 `90ms`）；负值、非 `ms` 单位、非数字与非有限值在 token 转换时报错（「duration must use the `ms` unit (for example `90ms`), got ...」「duration must not be negative, got ...」）。运行器把解析出的毫秒换成 `std::time::Duration` 时再做防御性处理：零、负数、`NaN` 与无穷按零时长（立即完成），超出可表示范围的极大有限值饱和到 `Duration::MAX`，后续加法用饱和运算不 panic。

### 2.2 曲线

~~~text
motion.easing.standard = cubic-bezier(0.2, 0.0, 0.0, 1.0)
motion.easing.enter    = cubic-bezier(0.0, 0.0, 0.2, 1.0)
motion.easing.exit     = cubic-bezier(0.4, 0.0, 1.0, 1.0)
motion.easing.linear   = cubic-bezier(0.0, 0.0, 1.0, 1.0)
~~~

四条曲线对应 `EasingRole::{Standard, Enter, Exit, Linear}` 与 `motion.easing.*` token：standard 用于一般状态变化；enter 出现时减速进入；exit 离开时加速退出且时限通常更短；linear 用于进度、确定性进度与需要恒定速度的循环。基座默认不使用弹跳、回弹与过冲；强调性曲线、弹簧与编排曲线留给上层或极少数明确场景。

`gelv_token::Easing` 只接受恰好一个 `cubic-bezier(x1, y1, x2, y2)` 调用与四个有限十进制数，且 x 控制点 `x1`、`x2` 落在 `0..=1` 内（y 不设限，允许过冲），否则报错（如「easing must be written as cubic-bezier(x1, y1, x2, y2), got ...」「cubic-bezier needs exactly four numbers, got ...」「cubic-bezier x control points must be within 0..=1, got ...」）。运行时的 `EasingCurve` 由主题 token 构造，不公开构造函数，页面与组件不能自造贝塞尔。`EasingCurve::sample(progress)` 是纯函数：`progress <= 0`、`NaN` 与负无穷返回 `0.0`，`progress >= 1` 与正无穷返回 `1.0`（端点精确），`x1 = y1` 且 `x2 = y2` 的恒等曲线（`linear`）直接返回 `progress`，其余按 `x(t) = progress` 二分 64 次求参数 `t` 再取 `y(t)`；y 方向的结果不夹取，过冲曲线按原值返回。`control_points()` 返回 `[x1, y1, x2, y2]` 供诊断与 token 来源核对。

## 3. 标准过渡

所有组件共用一组标准过渡，不各自发明时长。`StandardTransition` 是 `#[non_exhaustive]` 的闭集目录，共 15 个条目，`ALL` 按固定顺序列出，每个条目有 `name()`（kebab-case 稳定名称）、`timing() -> TransitionTiming`、`spatial()`（是否涉及位置、尺寸或缩放等空间几何）与 `loops()`（是否连续循环）：

| 条目 | 时长 + 缓动 | spatial | loops | 用途与接线 |
| --- | --- | --- | --- | --- |
| `Hover`、`Pressed`、`Selected`、`Disabled` | fast + standard | 否 | 否 | 状态层 hover/pressed/selected/disabled 权重过渡（90ms） |
| `FocusRing` | instant + linear | 否 | 否 | 焦点环出现与消失立即生效，不延迟焦点、不跨控件滑动 |
| `OverlayEnter` | normal + enter | 是 | 否 | 浮层与 Tooltip 进场（透明度与 4dp 向下位移） |
| `OverlayExit` | fast + exit | 是 | 否 | 浮层退场（90ms，结束后从宿主移除） |
| `TooltipEnter` | normal + enter | 是 | 否 | Tooltip 显示动画条目（与浮层进场同一时长与曲线；延迟显示由浮层逻辑控制） |
| `TooltipHide` | fast + exit | 是 | 否 | Tooltip 隐藏条目；浮层逻辑也可以直接移除 Tooltip |
| `ToastEnter` | normal + enter | 是 | 否 | Toast 进场（透明度与 8dp 向下位移） |
| `ToastExit` | fast + exit | 是 | 否 | Toast 退场 |
| `ScrollbarFade` | fast + exit | 否 | 否 | 滚动条空闲淡出（空闲延迟属于滚动子系统） |
| `ScrollTo` | deliberate + standard | 是 | 否 | 程序化 scroll-to 的上界（按距离缩短，见下） |
| `ProgressLoop` | slow + linear | 是 | 是 | 不定进度循环（240ms 周期，线性） |
| `LayoutResize` | deliberate + standard | 是 | 否 | 确需的布局尺寸连续动画条目；拆分窗格拖拽不使用 |

`name()` 给出的稳定名称依次是 `hover`、`pressed`、`selected`、`disabled`、`focus-ring`、`overlay-enter`、`overlay-exit`、`tooltip-enter`、`tooltip-hide`、`toast-enter`、`toast-exit`、`scrollbar-fade`、`scroll-to`、`progress-loop`、`layout-resize`；`spatial()` 为假的是 `Hover`、`Pressed`、`Selected`、`Disabled`、`FocusRing` 与 `ScrollbarFade`，`loops()` 为真的只有 `ProgressLoop`。条目按类别使用如下：

- **颜色与透明度**：hover、pressed、选中、禁用变化在 fast（90ms）内过渡。焦点环出现与消失立即显示（`FocusRing` 为 `instant`）；焦点指示不以任何过渡延迟。
- **浮层**：进入用 enter + normal，退场用 exit + fast。进入时进度从 0 到 1，表面整体透明度随进度从 0 到 1，同时从下方 4dp 处上移到位（进度 1 时偏移为 0）；退场时进度用 `retarget` 重定向到 0，透明度与位移反向回落，`Closing` 状态的浮层仍被绘制但不再接收输入，退场进度到点后从宿主移除并释放槽位。位移幅度小、方向从锚点一侧进入，不做大幅缩放与弹跳。浮层过渡有 8 个轨道槽位，超出槽位上限的浮层立即完成而不阻塞语义状态。
- **Tooltip**：显示延迟由浮层模型决定（`TooltipState` 的 hover 延迟默认 `TOOLTIP_SHOW_DELAY = 400ms`，可用 `with_delay` 覆盖；键盘焦点可立即显示）；显示动画走浮层进场（normal + enter、4dp 位移与透明度），离开、失焦或 Esc 时浮层模型立即隐藏并移除条目。
- **Toast**：进入用 normal，退场用 fast；停留与超时属于 Toast 模型（默认 4s，带动作的 8s，支持悬停与聚焦暂停，见 [toast.md](toast.md)），不是动效时长 token；进场与退场进度各占一个 8 槽轨道，退场用 `retarget` 从当前进度回落，进与退场同时给表面整体透明度与 8dp 向下偏移。Toast 的按钮状态层按 `fast` 过渡。
- **滚动**：滚轮与触控板滚动直接更新偏移，不加缓动；程序化 scroll-to 以 `StandardTransition::ScrollTo` 的 `deliberate` + `standard` 作为受距离限制的上界，并在同一组角色内按距离缩短：最短从 `fast` 起，位移距离（两轴绝对偏移的较大者）在 `SCROLL_TO_FULL_DISTANCE`（480dp）内线性增长到 `deliberate`，更远取 `deliberate` 为上限；新目标用 `retarget` 中断旧动画，减少动态效果下立即完成。滚动条在空闲 `SCROLLBAR_IDLE_DELAY`（1000ms，不是动效 token）后按 `ScrollbarFade` 的 `fast` + `exit` 从 1 淡出到 0；滚动、指针靠近或拖动时重新显示。
- **进度**：确定性进度随数据更新（直接显示填充段，不做值插值）；不定进度按 `ProgressLoop`（`slow` = 240ms、`linear`）循环。加载状态在启动时由语义与视觉（活动指示、忙碌文案或静态忙态）告知，不等动画演完。`Activity::{Spinner { color }, Indeterminate { fill }}` 是盒子上的活动指示声明：运行时以注入时钟对 `ProgressLoop` 周期取相位（线性即恒等），在盒子矩形与有效裁剪内绘制——Spinner 画内接圆上从 12 点方向起顺时针的 90° 圆头强调弧（弧宽取盒子边框线宽，不细于 1 物理像素；盒子自己画轨道环与中心点）；`Indeterminate` 用轨道自身背景色重绘圆角矩形轨道，再以 1/3 宽强调段按相位水平滑动（相位 0 停在左端，与静态降级分段一致）。
- **尺寸与布局动画**：原则上不做。SplitPane 拖拽是真实布局尺寸，直接跟手不经过缓动；吸附等明确物交互可以用短过渡，但最终值正确。`LayoutResize` 条目存在，默认不使用。

组件不暴露任意 `.duration()` 或自定义贝塞尔给页面；确有特殊时长的组件通过语义原语实现。程序化滚动是组合角色的例子：滚动子系统以 `TransitionTiming::new(更短时长角色, EasingRole::Standard)` 在同一目录角色内构造更短的时长；页面拿不到裸时长入口。

## 4. 运行机制

一个过渡由带身份的属性轨道（`Track`）、起始值、目标值、时长角色、缓动角色与起点组成。`Track(&'static str)` 是属性或视觉对象的稳定标识（如 `state.hover`、`gelv.overlay.0`、`gelv.toast.0`，用点分层级或前缀命名），同一 `Track` 同一时刻至多有一段过渡；不同组件各用自己的 track 名，不需要全局注册表，重建后同名轨道继续使用。运行时泛型 `TransitionRuntime<V: Interpolate = f64>` 只管时间与插值，不解释颜色、布局或状态语义；`Interpolate` trait 只有 `interpolate(from: &Self, to: &Self, progress: f64) -> Self`，为 `f32` 与 `f64` 内置实现，颜色、点位等由各自子系统用不透明新类型实现；`progress` 是缓动后的系数，曲线过冲时可以超出 `0..=1`，实现按线性外推处理。

时钟由底座或适配层提供并可注入：`Clock` trait 的 `now()` 是唯一时间来源，生产用 `SystemClock`，测试用 `ManualClock`；`TransitionRuntime::new(theme: &Theme, clock: Arc<dyn Clock + Send + Sync>, reduced_motion: ReducedMotion)` 保存注入时钟，内部不 `sleep`、不读系统时间，也没有全局可变时钟或全局主题。`track(from, to, timing)` 以注入时钟的当前时间为起点，`retarget(track, to, timing)`、`cancel(track)`、`remove(track)` 与 `set_reduced_motion(reduced_motion)` 同样用注入时钟的当前时间处理当前值与即时完成，`tick(now)` 显式接收时间戳；多个运行器各自持有不同时钟时互不影响。窗口的运行核心持有一份注入时钟并把它交给状态层、浮层接线与滚动子系统；运行器不创建时钟。

时长与曲线只从主题 token 解析：`TransitionTokens::from_theme(theme: &Theme) -> Self` 一次性读出五个时长与四条曲线，之后通过 `duration(role: DurationRole) -> Duration`、`easing(role: EasingRole) -> EasingCurve` 与 `sample(role: EasingRole, progress: f64) -> f64` 求值，不再访问快照、不做字符串查找；`DurationRole::token()` 与 `EasingRole::token()` 返回对应的 `Token<Duration>` 或 `Token<Easing>` 句柄，`DurationRole::ALL` 与 `EasingRole::ALL` 给出闭集顺序。`TransitionTiming::new(duration: DurationRole, easing: EasingRole) -> Self` 只组合两个角色（`duration()`、`easing()` 读取），不出现裸毫秒或自定义贝塞尔；`TransitionTiming`、`DurationRole`、`EasingRole` 实现 `Eq`、`Hash` 或 `Ord` 供轨道与目录使用。主题在 `gelv-theme` 里已保证九个动效角色齐全，因此解析没有失败路径也不回退到硬编码值；主题切换是整快照替换，切换后新建运行器（运行器创建时捕获 `TransitionTokens`，不在两套 token 之间插值）。

过渡的状态机是 `TransitionStatus::{Running, Completed, Cancelled}`（`name()` 为 `running`/`completed`/`cancelled`，`is_running()` 与 `is_finished()` 给出判定）。每段过渡记录 `from`、`to`、当前 `value`、起始时间 `start`、计划时长 `duration`、曲线、`progress`、`eased`、请求的 `timing` 与状态；`TransitionView` 提供这些字段的只读快照（`from`、`to`、`value`、`start`、`duration`、`progress`、`eased`、`timing`、`status`），`CompletedTransition<V> { track, value }` 是一次完成事件。运行器的公开方法是：

- `new(theme, clock, reduced_motion)`、`tokens() -> &TransitionTokens`、`reduced_motion() -> ReducedMotion`、`set_reduced_motion(ReducedMotion)`；
- `track(&mut self, track: Track, from: V, to: V, timing: TransitionTiming)`；
- `retarget(&mut self, track: Track, to: V, timing: TransitionTiming) -> bool`；
- `cancel(&mut self, track: Track) -> bool`、`remove(&mut self, track: Track) -> Option<V>`、`clear(&mut self)`；
- `tick(&mut self, now: Duration)`、`poll_completed(&mut self) -> Vec<CompletedTransition<V>>`；
- `status(&self, track) -> Option<TransitionStatus>`、`value(&self, track) -> Option<&V>`、`transition(&self, track) -> Option<TransitionView<'_, V>>`；
- `active_count(&self) -> usize`、`track_count(&self) -> usize`、`pending_completion_count(&self) -> usize`、`is_idle(&self) -> bool`、`next_deadline(&self) -> Option<Duration>`。

`tick(now)` 把所有运行中的轨道推进到 `now`：早于起点的 `now` 按进度 0；`elapsed = now - start`，到点（`elapsed >= duration`）时精确落到 `to`、`progress = eased = 1`、标记 `Completed` 并入队一次完成事件；未到点时 `progress = elapsed / duration`、`eased = curve.sample(progress)`、`value = interpolate(from, to, eased)`。`next_deadline()` 返回运行中过渡最早结束的绝对时间（`start + duration`，饱和加法），`is_idle()` 等价于没有运行中的过渡。完成事件是拉取式的：`poll_completed()` 取出并清空自上次拉取以来按完成顺序排列的事件（`BTreeMap` 的轨道键序让顺序稳定），每段完成的过渡至多出现一次，运行器不持有组件引用，因此不会对已卸载对象回调。

动画只在有活动过渡时请求帧：运行器不自己安排定时器，调用方用 `is_idle()` 与 `next_deadline()` 决定是否继续 `tick` 与请求帧。窗口运行时的 `next_deadline(now)` 汇总各状态层（含 Toast 按钮状态层）、浮层接线（浮层过渡、Tooltip 延迟、Toast 计时）与滚动子系统（滚动条淡出、程序化滚动结束、`on_scroll` 时间窗）截止时间的较早者。存在连续动画时——活动指示（`Activity`）、任一状态层权重过渡、浮层过渡、程序化滚动动画——运行核心把下一帧压在 `ANIMATION_FRAME_INTERVAL`（16ms）之内，并且只预约未来时刻；16ms 是显示刷新的调度量子，不是用户可见的动效时长，相位与时长仍只来自 `motion.*` token。纯等待类计时器（Toast 超时、Tooltip 延迟、滚动条淡出）只触发到期刷新、不触发中间帧；没有活动动画且没有到期计时器时 `next_deadline` 返回 `None`，空闲不渲染。视图根按该截止时间预约唤醒，对注入时钟以不超过 8ms 的步长检查剩余时间，在时钟推进到截止点时刷新一帧。

只改变绘制属性的过渡不触发布局：状态层只插值颜色权重（`StatePaint` 只有颜色字段，没有长度、字体或布局输入）；浮层进退场只改整体透明度与向下位移；活动指示只叠加绘制弧段或进度段；这些时长与相位都不参与正确布局、命中或焦点计算。改变布局的尺寸变化按离散布局状态处理，动画不参与测量正确性。组件卸载、过渡完成或取消时清理对应轨道：`remove(track)` 先按注入时钟刷新当前值、移除条目并丢弃该轨道未拉取的完成事件；`clear()` 清空全部轨道与待取事件；交互目标卸载时状态层移除五个状态轨道，权重立即归零。动画期间输入照常响应：状态语义立即更新，权重与视觉以最新目标为准。

## 5. 中断与重定向

新目标在中途到来时，从当前插值值重新开始，不先跳回起点再走：`retarget(track, to, timing) -> bool` 要求轨道已存在（否则返回 `false`，调用方先用 `track` 给出起点），先按注入时钟把旧过渡推进到当前时刻取得当前值（若旧过渡其实已经到点，它会先正常完成并入队一次完成事件，再以最终值为新起点），再以该当前值为 `from`、新目标为 `to` 建立过渡；仍在运行的旧过渡被替换、不产生完成事件。同一轨道只保留一段活动过渡，后到的目标覆盖前一个；方向反转或快速开合最终准确到达最新目标。`track` 在已有轨道上建立新过渡时替换旧条目：运行中的旧过渡被静默取消、不产生完成事件，已完成且未拉取的完成事件保留（它确实完成过）。`cancel(track)` 先按当前时钟刷新值，只有仍在运行的过渡会转为 `Cancelled` 并冻结当前值（返回 `true`），已到点的过渡先按完成处理（入队事件并返回 `false`）；取消的过渡不再产生完成事件，之后可以 `retarget` 从冻结值续接。`remove` 与 `clear` 的清理语义见 §4。状态层的权重同步沿用同一规则：目标未变的轨道跳过；当前值已经等于新目标时取消为静止；已有条目时从当前权重续接；不存在时从 0.0 建立；卸载时移除全部轨道。

浮层进入 `Closing` 后不再接收输入；重新打开时从当前视觉继续进入 `Open`，不跳回起点，也不同时出现两层内容。入场动画期间用户进行滚动、点击等操作不会被动画阻挡或撤销已成立的状态；动画不拦截输入。被取消或被替换的过渡不再产生完成事件，完成事件至多一次。

## 6. 减少动态效果

`ReducedMotion` 是宿主或系统决定后显式注入运行器与状态层的两值枚举（`Full` 与 `Reduced`），组件与运行器不读取系统设置；`ReducedMotion::from_flag(bool)` 把布尔偏好换成枚举，`is_reduced()` 与 `name()`（`full`/`reduced`）给出判定与稳定名称。`ViewHost::with_reduced_motion(ReducedMotion)` 把偏好交给窗口（默认 `Full`；测试 `ViewSession` 接收同样的偏好）；`TransitionRuntime::set_reduced_motion` 与 `StateLayer::set_reduced_motion` 在设置变化时更新运行中的过渡与状态层。

减少动态效果采用立即切换：`Reduced` 下所有过渡立即到达目标（等价于 `motion.duration.instant` 的零时长语义），不产生活动帧。新建的过渡直接是 `Completed`，`duration` 记为零、`value = to`、`progress = eased = 1`，入队一次完成事件，不设 deadline；运行中途切到 `Reduced` 时所有 `Running` 条目立即落到各自目标、标记 `Completed` 并按轨道键序各入队一次完成事件（保留原 `start`、`duration` 与 `timing` 供诊断），已完成与已取消的条目不变，重复 `tick` 不再入队；切回 `Full` 只影响之后新建的过渡，不恢复已完成的过渡。状态层权重与焦点环在 `Reduced` 下立即落在目标值；浮层的进场不播过渡（进度直接为 1），退场也不播过渡（进度直接为 0 后移除）；滚动条淡出时长为零；程序化滚动立即到达终点。`Reduced` 下空间位移、缩放、弹跳、连续闪烁与装饰性循环都不发生；立即切换统一使用零时长语义，不发明没有 token 的「最短过渡」。

必要的进度反馈仍表达忙碌：`Activity` 的相位在 `Reduced` 下固定为 0——Spinner 保留相位 0 的强调弧（与轨道环、中心点一起仍可辨），不定进度停在左端 1/3 段的静态位置，与静态降级分段一致；运行时不把活动指示计入连续帧请求，切回 `Full` 后从当前时钟相位继续。减少动态效果不改变状态语义、焦点可见性、点击区域与超时逻辑：Toast 的 4s 与 8s 超时、Tooltip 的显示延迟仍在，`Reduced` 只改变过渡与活动指示的运动。无障碍要求按 [accessibility.md](accessibility.md) 执行。

## 7. 与主题、抬升、浮层的关系

主题切换是整快照替换，默认即时完成，不在两套 token 之间插值，因此不会出现中间态未经对比度检查的颜色；运行器与状态层在创建时从主题读出 token，主题切换后由宿主重建它们。抬升等级变化若需要过渡，按本子系统的时长与曲线；阴影不做弹跳或高频重算，大多数静态抬升不需要动画。浮层的打开与关闭状态、焦点与语义在进入时已经成立，退场动画结束后才从宿主移除；`Closing` 期间不接收输入（见 [overlays.md](overlays.md)）。焦点环不做跨控件滑动动画，键盘焦点立即指向新控件并立即显示焦点环。

## 8. 不变量

- 动效不延迟真实状态；没有阻断输入的入场动画。
- 所有时长与曲线只来自 `motion.*` token 或它们的角色组合；页面不写裸毫秒或自定义贝塞尔，组件不暴露任意时长的动画入口。
- 动画只做视觉插值，不参与布局、命中、焦点或测量正确性。
- 活动动画才有帧请求；空闲不请求帧；卸载、移除或取消后没有回调与泄漏，完成事件至多一次。
- 减少动态效果下不丢失状态反馈，也不发生空间动画；必要进度仍能表达忙碌。
- 快速反转与中断后最终值准确，同一轨道不叠加多个过渡，最终视觉与语义状态一致。

## 9. 边界

- 时长是闭集（`instant`、`fast`、`normal`、`slow`、`deliberate`），曲线是闭集（`standard`、`enter`、`exit`、`linear`）；没有页面级自定义时长或贝塞尔入口。
- 确定性进度值不做插值，随数据更新直接显示；`ProgressLoop` 只驱动不定进度与 Spinner 的循环相位；减少动态效果下相位为 0。
- `LayoutResize` 条目存在但默认不使用；SplitPane 拖拽直接跟手，尺寸变化是离散布局状态。
- 帧节奏的 16ms 调度量子、滚动条的 1000ms 空闲延迟与 Tooltip 的 400ms 显示延迟都不是动效时长 token；它们分别属于调度、滚动交互与浮层显示模型，不进入 `motion.duration.*`。
- 运行器在创建时捕获主题 token；主题切换后新建运行器，不在两套 token 之间插值。
- 抬升等级过渡没有单独的运行时轨道；Toast 停留时长与队列由 [toast.md](toast.md) 管理，浮层层级由 [overlays.md](overlays.md) 管理。
- `TooltipEnter`、`TooltipHide` 存在于目录；Tooltip 显示走浮层进场同一组时长与曲线，隐藏由浮层模型立即移除。

## 10. 相关契约

- 浮层生命周期：[overlays.md](overlays.md)
- 高对比与减少动态效果的无障碍要求：[accessibility.md](accessibility.md)
- 抬升变化的限制：[elevation.md](elevation.md)
- 时间 token 与度量体系：[theme-metrics.md](theme-metrics.md)
- 滚动条淡出与程序化滚动：[scrolling.md](scrolling.md)
- Toast 停留与计时：[toast.md](toast.md)

## 11. 实现形态

Token 与句柄：`themes/base.css` 落盘 `motion.duration.{instant,fast,normal,slow,deliberate}`（0/90/150/240/320ms）与 `motion.easing.{standard,enter,exit,linear}` 四条 cubic-bezier；`gelv_ui::tokens` 以 `DURATION_INSTANT`、`DURATION_FAST`、`DURATION_NORMAL`、`DURATION_SLOW`、`DURATION_DELIBERATE` 与 `EASING_STANDARD`、`EASING_ENTER`、`EASING_EXIT`、`EASING_LINEAR` 公开类型化句柄；`DurationRole::token()` 与 `EasingRole::token()` 返回对应句柄，`DurationRole::ALL` 与 `EasingRole::ALL` 给出闭集顺序，`name()` 给出 `instant`/`fast`/`normal`/`slow`/`deliberate` 与 `standard`/`enter`/`exit`/`linear` 的稳定名称。

公开模块：`gelv_ui::motion` 是公开模块，根重导出 `Activity`、`CompletedTransition`、`DurationRole`、`EasingCurve`、`EasingRole`、`Interpolate`、`ReducedMotion`、`StandardTransition`、`Track`、`TransitionRuntime`、`TransitionStatus`、`TransitionTiming`、`TransitionTokens` 与 `TransitionView`。公开签名只出现角色、闭集类型与 `Token<...>` 句柄，不出现裸 `Easing`、裸 `Color`、裸毫秒或 GPUI 类型；`tests/api_surface.rs` 的导出快照、公共签名与样式面守卫固定这一点。`Activity`（`#[non_exhaustive]`）只有 `Spinner { color: Token<Color> }` 与 `Indeterminate { fill: Token<Color> }` 两个变体，由 `Box::activity(Activity)` 与 `Frame::activity(Activity)` 声明，只接受闭集类型与语义色 token，不改变布局、命中、语义或滚动范围。

运行时接线：窗口运行时持有一份注入时钟、`TransitionTokens` 与 `ReducedMotion`；状态层每个交互目标一份并带五个权重轨道，Toast 的动作与关闭按钮各一份；`OverlayWiring` 持有一个 `TransitionRuntime<f64>` 与 8 个浮层轨道、8 个 Toast 轨道，浮层进场 `track(0→1, OverlayEnter)`、退场 `retarget(0, OverlayExit)`，Toast 进场 `track(0→1, ToastEnter)`、退场 `retarget(0, ToastExit)`；滚动子系统的程序化滚动按距离组合 `DurationRole::Fast` 与 `StandardTransition::ScrollTo` 的缓动，滚动条存在度用 `ScrollbarFade` 的时长与曲线；活动指示的相位取自 `StandardTransition::ProgressLoop` 的时长（240ms）与注入时钟绝对时间取模，`collect_motion_items` 从布局树收集声明了 `Activity` 的盒子矩形、有效裁剪、圆角与边框线宽交给适配层的 `paint_motion_items`，适配层在状态层之后、图标与文本之前绘制。`RuntimeCore::next_deadline(now)` 按 §4 汇总所有截止时间并施加 16ms 动画帧量子，`RuntimeCore::tick_layers(now)` 推进各状态层，`ViewRoot` 按截止时间安排窗口唤醒。状态层相关接线在 [color-surfaces.md](color-surfaces.md) §5 描述。

验证：`gelv/ui/src/motion.rs` 的 12 个单元测试覆盖曲线端点、恒等、参考采样、单调与过冲不夹取，时长换算边界，九个角色的名称与 token 对应，15 项目录的 timing/spatial/loops/名称唯一，`ReducedMotion`、`TransitionStatus` 与 `Track` 的名称与标志，`f64`/`f32` 插值与过冲外推，零时长立即完成且无活动帧，极大时长饱和与收尾。`tests/motion.rs` 的 14 个集成测试用仓库真实主题与 `ManualClock` 覆盖九个 token 解析、四条曲线采样、过渡完成与早于起点/到点、`retarget` 不跳变、替换与取消无旧回调、`remove` 丢弃待取事件与 `clear`、`Reduced` 立即完成与中途切换及回切、焦点环即时与浮层进出场角色、`next_deadline` 取最早结束、两个运行器互不影响与自定义 `Interpolate` 值类型。状态层的 40 个单元测试覆盖状态机、着色与权重过渡；`tests/overlays_wiring_reduced.rs` 与 `tests/runtime_polish.rs` 覆盖减少动态效果下的浮层即时完成与 `Full` 下的状态层定时帧（30ms 中间帧、90ms 终值、静止后空闲不重绘）；`gelv/components/tests/component_motion_feedback.rs` 与 `component_motion_feedback_reduced.rs` 覆盖 Spinner 与 Progress 的周期相位（60ms 为 240ms 周期的 1/4、满周期回到相位 0）、减少动态效果下的静态忙碌表达以及 Toast 按钮状态层按 `fast` 过渡；`src/runtime.rs` 的单元测试覆盖活动指示相位驱动帧、`next_deadline` 只预约未来帧、空闲与减少动态效果返回 `None`。

实现的边界：确定进度不做值插值；`LayoutResize` 没有接线使用点；阴影与抬升等级不建立过渡轨道；`TooltipEnter` 与 `TooltipHide` 存在于目录，Tooltip 的显示走浮层进场同一组时长与曲线，隐藏由浮层模型直接移除；减少动态效果的偏好由宿主经 `ViewHost::with_reduced_motion` 注入（默认 `Full`），运行器与组件不查询系统设置，宿主侧读取系统设置属于宿主接入；真实窗口的动效端点测试覆盖状态层定时帧、活动指示相位、浮层进退场与减少动态效果下的静态忙碌表达；100%–200% 多缩放的动效端点不在固定的动效测试矩阵里，跨缩放验证与 UIA 等人工门禁见 [engineering-foundation.md](engineering-foundation.md) 与 [accessibility.md](accessibility.md)。
