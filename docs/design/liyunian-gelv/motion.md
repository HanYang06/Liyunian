# 动效

相关文档：[elevation.md](elevation.md) · [overlays.md](overlays.md) · [accessibility.md](accessibility.md) · [theme-metrics.md](theme-metrics.md)

## 1. 它是什么

动效子系统定义基座里时间如何被命名、使用、打断与降级。它提供时长/曲线 token、标准状态过渡、进入/退场规则与运行机制。页面转场、弹簧编排、复杂视觉演出不属于基座。

它属于原语层的视觉基础。原则只有一句：**动效用来表达状态变化，不用来延迟状态生效。** 输入、焦点、开关、打开/关闭的语义在操作发生时就成立；动画只是视觉插值。

## 2. Token

### 2.1 时长

~~~text
motion.duration.instant = 0ms
motion.duration.fast = 90ms
motion.duration.normal = 150ms
motion.duration.slow = 240ms
motion.duration.deliberate = 320ms
~~~

初值可按视觉验收调整；角色名不变。使用约定：

| 场景 | 时长 |
| --- | --- |
| hover / pressed 等即时反馈 | fast 或更短 |
| 小浮层、Tooltip 淡入 | normal |
| Dialog / Popover 出现与退场 | normal，退场用更短的一档 |
| Toast 进/出 | normal / fast |
| 改变布局大小的连续动画 | 默认不用；确需时 deliberate 且可中断 |
| 页面转场、复杂编排 | 不在基座 |

### 2.2 曲线

~~~text
motion.easing.standard = cubic-bezier(0.2, 0.0, 0.0, 1.0)
motion.easing.enter    = cubic-bezier(0.0, 0.0, 0.2, 1.0)
motion.easing.exit     = cubic-bezier(0.4, 0.0, 1.0, 1.0)
motion.easing.linear   = cubic-bezier(0.0, 0.0, 1.0, 1.0)
~~~

- standard：一般状态变化；
- enter：出现时减速进入；
- exit：离开时加速退出，且时限通常更短；
- linear：进度条、确定性进度与需要恒定速度的循环。

不使用弹跳、回弹、过冲作为基座默认。强调性曲线、弹簧、编排曲线留待上层或未来极少数明确场景。

## 3. 标准过渡

所有组件使用同一组动效约定，不各自发明时长：

- **颜色/透明度：** hover、pressed、选中、禁用变化在 fast 内过渡；焦点环出现/消失可用很短的透明度变化，或直接显示。不能延迟焦点指示。
- **浮层：** 进入用 enter + normal（小范围位移或透明度），退场用 exit + fast。位移幅度小，低打扰；从锚点方向轻微进入可以，不要大幅缩放、弹跳。
- **Tooltip：** 延迟显示由浮层逻辑控制，动画本身用 normal 的透明度/极短位移；隐藏要即时或 fast。
- **Toast：** 进入用 normal，退场 fast；不无限停留，持续时间由组件定义；可交互的 Toast 要在停留期间足够可操作。
- **滚动：** 滚轮/触控板滚动不加缓动（直接跟手）；程序化 scroll-to 可用带缓动的过渡，其时长受距离限制并在 reduced-motion 下立即完成。
- **进度：** 确定性进度变化随数据更新；不定进度可线性循环。加载状态在启动时立刻被语义与视觉告知，不等动画“演完”。
- **尺寸/布局动画：** 原则上不做。SplitPane 拖拽是真实布局尺寸，不经缓动跟手；吸附等明确物交互可用短过渡，但最终值必须正确。

组件不应暴露任意 .duration() 让页面调动画。确有特殊时长的组件通过语义原语实现并在自己的设计文档说明。

## 4. 运行机制

- 一个动画是一个带属性/视觉对象、起始值、目标值、时长、曲线和起点的过渡。
- 时钟由底座/适配层提供，**可注入测试时钟**；测试用确定时间推进，不依赖真实 sleep。
- 动画只在有活动过渡时请求帧；静止后不再 tick，不用常驻定时器空转。幂等更新、一个全局时钟驱动。
- 只改变绘制属性（透明度、位移、缩放、颜色等）的过渡不触发布局；不要用动画每帧重排文字/列表。必须改变布局时只把它当离散状态变化，动画不参与测量正确性。
- 资源与监听在组件卸载、过渡完成或取消时清理；不能对已卸载对象回调。
- 过渡期间输入照常响应。状态语义立即更新，动画以最新目标为准。

## 5. 中断与重定向

- 新目标在中途到来时（例如菜单打开到一半又被要求关闭），从当前插值值重新开始，不能先跳回起点再走。
- 同一属性只保留一个活动过渡；后到的目标覆盖前一个。方向反转、快速开合时最终必须准确到达最新目标。
- 进入 Closing 的浮层不可交互；如重新打开，从当前视觉继续进入 Open，不能同时出现两层内容。
- 入场动画期间若用户进行滚动/点击等操作，不应用动画阻挡输入或撤销已成立的状态。
- 被取消的过渡不再产生完成回调；完成回调至多一次。

## 6. 减少动态效果

- 适配层向组件暴露“是否减少动态效果”，来源可以是系统设置或应用显式偏好；基座以它为统一决策输入，不各组件自己读系统。
- 减少时：所有非必要空间位移、缩放、弹跳、连续闪烁与装饰性循环直接取消；可用极短透明度变化或立即切换。
- 必要进度反馈（Spinner/Progress）仍要能表达“正在忙”；使用低干扰、不依赖大幅运动的表现，不能因为关闭动效就藏起 loading。
- 减少动态效果不改变状态语义、焦点可见性、点击区域与超时逻辑。
- 无障碍验收按 [accessibility.md](accessibility.md) 执行。

## 7. 与主题、抬升、浮层的关系

- 主题切换是快照切换，默认即时完成；不在两套 token 之间插值，避免中间出现未经对比度验收的颜色。
- 抬升等级变化若需要过渡，按本文时长与曲线；阴影不做弹跳或高频重算。静态抬升大多不需要动画。
- 浮层的打开/关闭状态、焦点与语义在进入时已经成立，退场动画结束后才从宿主移除；详见 [overlays.md](overlays.md)。
- 焦点环不做跨控件滑动动画；键盘焦点应立即准确指向新控件。

## 8. 不变量

- 动效不延迟真实状态；无阻断输入的入场动画。
- 所有时长、曲线来自 token；页面不写裸毫秒或自定义贝塞尔。
- 动画只做视觉插值，不参与正确布局/命中/焦点计算。
- 活动动画才有帧请求；卸载/取消后无回调、无泄漏。
- reduced-motion 下不丢失状态反馈，也不强制空间动画。
- 快速反转与中断后目标值准确，不叠加多个过渡。

## 9. 验收

- 在不同动画中途反转、快速连续开关，最终视觉与语义状态一致，无跳回、卡住或重复浮层。
- 动画期间悬停、点击、键盘、滚动都即时响应；焦点环即时可见。
- reduced-motion 下无位移/缩放/弹跳，loading 与错误状态仍明确。
- 测试时钟下过渡可预测、可结束、可取消；没有对已卸载对象的回调。
- 空闲时不请求动画帧；滚动长列表时无因动画导致的掉帧或重复布局。
- 弹层 enter/exit、Toast、hover/pressed、选中、进度指示均使用对应语义 token，比例与时间一致。

## 10. 交接

- 浮层生命周期：[overlays.md](overlays.md)
- 高对比/减少动态效果的无障碍要求：[accessibility.md](accessibility.md)
- 抬升变化的限制：[elevation.md](elevation.md)
- 时间 token 与度量体系：[theme-metrics.md](theme-metrics.md)

## 11. 实现形态与当前边界

- Token：`themes/base.css` 落盘 `motion.duration.{instant,fast,normal,slow,deliberate}` = 0/90/150/240/320ms 与 `motion.easing.{standard,enter,exit,linear}` 的四条 cubic-bezier；公开句柄在 `gelv_ui::tokens`（`DURATION_*`/`EASING_*`）。
 - 运行时：公开 `TransitionRuntime<V: Interpolate>`（`new(&Theme, Arc<dyn Clock + Send + Sync>, ReducedMotion)`、`track(Track, from, to, TransitionTiming)`、`retarget(Track, to, timing)`、`tick(now)`、`poll_completed() -> Vec<CompletedTransition<V>>`、`is_idle()`、`next_deadline()`、`track_count()`、`set_reduced_motion`），公开 `Track`（身份 + 属性键）、`StandardTransition`（15 个标准条目，`ALL` 与 `timing()`：`Hover`/`Pressed`/`Selected`/`Disabled`/`FocusRing`/`OverlayEnter`/`OverlayExit`/`TooltipEnter`/`TooltipHide`/`ToastEnter`/`ToastExit`/`ScrollbarFade`/`ScrollTo`/`ProgressLoop`/`LayoutResize`）、`DurationRole`/`EasingRole`/`EasingCurve`/`TransitionTokens`/`TransitionTiming`/`TransitionStatus`/`TransitionView`/`Interpolate`/`CompletedTransition`。时长与曲线只从主题 token 解析；`Track` 按“身份 + 属性”命名，重建后同一轨道继续、`retarget` 从当前值续接；完成事件至多一次，取消/卸载不再产生。
- 活动指示：公开 `Activity`（`Spinner { color }` / `Indeterminate { fill }`，语义色只接受 `Token<Color>`）声明在 `Box::activity` / `Frame::activity` 上；运行时在布局后收集带声明的盒子为绘制项，以注入时钟对 `ProgressLoop` 的 `slow` 周期（线性缓动）取相位，适配层在盒子矩形内按有效裁剪叠加绘制——Spinner 画内接圆上的旋转强调弧（弧宽取盒子边框线宽），不定进度用轨道底色重绘轨道并滑动 1/3 宽强调段。组件不读时钟、不排帧；确定进度随数据更新直接显示填充段，不做值插值。
- 减少动态效果：`ReducedMotion::Full`/`Reduced`（`from_flag`/`is_reduced`/`name`）；`Reduced` 下运行中的过渡立即到达目标并各入队一次完成事件、不产生过渡帧；之后新建的过渡也立即完成；切回 `Full` 不恢复已完成的过渡。状态、焦点、命中与计时不受影响。
- 减少动态效果下的活动指示：相位固定为 0（Spinner 静态弧与中心点、不定进度静态左端 1/3 段仍清晰表达忙碌），运行时不把活动指示计入连续帧请求；切回 `Full` 后从当前时钟相位继续。
- 接线：运行时每窗口持有一份 `TransitionRuntime`；`next_deadline` 合并状态层（含 Toast 按钮状态层）过渡、浮层过渡、程序化滚动动画的截止时间与连续动画帧节奏（16ms 调度量子，在活动动画期间只预约未来时刻）；无活动动画且无到期计时器时返回 `None`，纯等待计时器（Toast 超时、Tooltip 延迟、滚动条淡出）不触发中间帧。状态层（`StateLayer` + `paint_state`）使用 Hover/Pressed/Selected/Disabled/FocusRing 过渡与权重插值；Toast 动作/关闭按钮各持状态层（权重驱动背景着色，过渡非二值）；浮层进退场、Toast/Tooltip、滚动条淡出与 scroll-to 使用对应 `StandardTransition`；减少动态效果下状态立即成立。状态层颜色在 sRGB 编码值上 source-over 合成。
- 当前边界：确定进度变化不做值插值（按 motion.md §3 随数据更新）；`LayoutResize` 默认不使用（SplitPane 拖拽跟手真实布局）；真实窗口在 100%–200% 与减少动态效果下的动效端点由截图/像素测试与 lead 统一验证覆盖，真实 UIA 等人工门禁见 accessibility.md。
