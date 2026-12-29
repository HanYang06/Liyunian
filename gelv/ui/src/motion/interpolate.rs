//! motion 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 插值值类型：动效运行器只做线性插值，不解释颜色、布局或状态语义。
///
/// 运行器对 `f32` / `f64` 内置实现；颜色、点位等子系统可以各自实现本 trait（通常以不透明新类型包装），
/// 把插值规则留在自己的值类型里。`progress` 是缓动曲线输出；基座默认曲线不会过冲，但曲线允许过冲时
/// `progress` 可以超出 `0..=1`，实现应按线性外推处理。
pub trait Interpolate: Clone {
    /// 在 `from` 与 `to` 之间按 `progress` 线性插值。
    #[must_use]
    fn interpolate(from: &Self, to: &Self, progress: f64) -> Self;
}

/// 一条已解析的 cubic-bezier 缓动曲线。
///
/// 控制参数取自主题的 `motion.easing.*` token（`gelv_token::Easing` 已校验四个有限数且 `x1`、`x2` 在 `0..=1`）。
/// 曲线端点固定为 `(0, 0)` 与 `(1, 1)`；构造函数不公开，页面不能自造贝塞尔，只能通过 [`TransitionTokens`] 取主题曲线。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EasingCurve {
    // 第一个控制点的 x（时间方向），已由 token 校验在 0..=1。
    pub(super) x1: f64,
    // 第一个控制点的 y（进度方向）。
    pub(super) y1: f64,
    // 第二个控制点的 x，已由 token 校验在 0..=1。
    pub(super) x2: f64,
    // 第二个控制点的 y。
    pub(super) y2: f64,
}

impl EasingCurve {
    /// 在时间进度 `progress` 处采样曲线，返回进度方向的插值系数 `y`。
    ///
    /// - `progress <= 0`、`NaN` 与负无穷返回 `0.0`，`progress >= 1` 与正无穷返回 `1.0`（端点精确）；
    /// - `0 < progress < 1` 时按 `x(t) = progress` 二分求解参数 `t`（`x(t)` 因 `x1, x2 ∈ [0,1]` 单调不减），
    ///   再返回 `y(t)`；`y1, y2` 允许超出 `0..=1`（过冲）且不做夹取，结果只由曲线与 `progress` 决定；
    /// - 控制点满足 `x1 = y1` 且 `x2 = y2` 时曲线就是恒等（`linear` token），直接返回 `progress`。
    ///
    /// 求值纯函数、无状态、确定性；同一输入总得到同一输出。
    #[must_use]
    pub fn sample(self, progress: f64) -> f64 {
        // NaN 与所有不大于 0 的值都落在起点，避免二分区间被非有限值污染。
        if progress.is_nan() || progress <= 0.0 {
            return 0.0;
        }
        if progress >= 1.0 {
            return 1.0;
        }
        // 恒等曲线（linear）直接返回，保证严格单调与逐位精确。
        if (self.x1 - self.y1).abs() <= f64::EPSILON && (self.x2 - self.y2).abs() <= f64::EPSILON {
            return progress;
        }
        // x(t) 单调不减：二分 64 次把 t 夹到约 2^-65 的精度，再求 y(t)。
        let mut low = 0.0_f64;
        let mut high = 1.0_f64;
        for _ in 0..64 {
            let mid = f64::midpoint(low, high);
            if bezier(mid, self.x1, self.x2) < progress {
                low = mid;
            } else {
                high = mid;
            }
        }
        bezier(f64::midpoint(low, high), self.y1, self.y2)
    }

    /// 返回四个控制参数 `[x1, y1, x2, y2]`（用于诊断与测试核对 token 来源）。
    #[must_use]
    pub const fn control_points(self) -> [f64; 4] {
        [self.x1, self.y1, self.x2, self.y2]
    }
}

/// 动效时长角色：`motion.duration.*` 五个 token 的闭集名字。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DurationRole {
    /// `motion.duration.instant`（即时，0ms）。
    Instant,
    /// `motion.duration.fast`（即时反馈，90ms）。
    Fast,
    /// `motion.duration.normal`（小浮层、Toast 进等，150ms）。
    Normal,
    /// `motion.duration.slow`（240ms）。
    Slow,
    /// `motion.duration.deliberate`（320ms，确需的可中断连续动画）。
    Deliberate,
}

impl DurationRole {
    /// 五个时长角色，顺序与 [`TransitionTokens`] 内数组一致。
    pub const ALL: [Self; 5] = [
        Self::Instant,
        Self::Fast,
        Self::Normal,
        Self::Slow,
        Self::Deliberate,
    ];

    /// 稳定的 kebab-case 名称。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Instant => "instant",
            Self::Fast => "fast",
            Self::Normal => "normal",
            Self::Slow => "slow",
            Self::Deliberate => "deliberate",
        }
    }

    /// 对应的标准 token 句柄。
    #[must_use]
    pub const fn token(self) -> Token<gelv_token::Duration> {
        match self {
            Self::Instant => tokens::DURATION_INSTANT,
            Self::Fast => tokens::DURATION_FAST,
            Self::Normal => tokens::DURATION_NORMAL,
            Self::Slow => tokens::DURATION_SLOW,
            Self::Deliberate => tokens::DURATION_DELIBERATE,
        }
    }

    /// 在 [`Self::ALL`] 里的下标，用于查 [`TransitionTokens`] 的数组。
    pub(super) const fn index(self) -> usize {
        match self {
            Self::Instant => 0,
            Self::Fast => 1,
            Self::Normal => 2,
            Self::Slow => 3,
            Self::Deliberate => 4,
        }
    }
}

/// 缓动角色：`motion.easing.*` 四个 token 的闭集名字。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EasingRole {
    /// `motion.easing.standard`（一般状态变化）。
    Standard,
    /// `motion.easing.enter`（出现时减速进入）。
    Enter,
    /// `motion.easing.exit`（离开时加速退出）。
    Exit,
    /// `motion.easing.linear`（进度、循环）。
    Linear,
}

impl EasingRole {
    /// 四个缓动角色，顺序与 [`TransitionTokens`] 内数组一致。
    pub const ALL: [Self; 4] = [Self::Standard, Self::Enter, Self::Exit, Self::Linear];

    /// 稳定的 kebab-case 名称。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Enter => "enter",
            Self::Exit => "exit",
            Self::Linear => "linear",
        }
    }

    /// 对应的标准 token 句柄。
    #[must_use]
    pub const fn token(self) -> Token<gelv_token::Easing> {
        match self {
            Self::Standard => tokens::EASING_STANDARD,
            Self::Enter => tokens::EASING_ENTER,
            Self::Exit => tokens::EASING_EXIT,
            Self::Linear => tokens::EASING_LINEAR,
        }
    }

    /// 在 [`Self::ALL`] 里的下标，用于查 [`TransitionTokens`] 的数组。
    pub(super) const fn index(self) -> usize {
        match self {
            Self::Standard => 0,
            Self::Enter => 1,
            Self::Exit => 2,
            Self::Linear => 3,
        }
    }
}

/// 一次过渡的时长与缓动角色（不是裸毫秒或自定义曲线）。
///
/// 标准场景用 [`StandardTransition::timing`] 取目录条目；只有“时长受距离限制的程序化滚动”这类在组件文档里
/// 明确说明的例外才由对应子系统用 [`TransitionTiming::new`] 组合两个角色，页面仍拿不到裸时长入口。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TransitionTiming {
    // 时长角色。
    pub(super) duration: DurationRole,
    // 缓动角色。
    pub(super) easing: EasingRole,
}

impl TransitionTiming {
    /// 用时长角色与缓动角色组合一个过渡配置。
    #[must_use]
    pub const fn new(duration: DurationRole, easing: EasingRole) -> Self {
        Self { duration, easing }
    }

    /// 时长角色。
    #[must_use]
    pub const fn duration(self) -> DurationRole {
        self.duration
    }

    /// 缓动角色。
    #[must_use]
    pub const fn easing(self) -> EasingRole {
        self.easing
    }
}

/// 减少动态效果开关：由宿主/系统决定后显式注入，组件和运行器不读取系统设置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReducedMotion {
    /// 不减少动态效果：按过渡自身的时长与曲线运行。
    Full,
    /// 减少动态效果：所有过渡立即到达目标（等价 `instant`），不产生活动帧。
    Reduced,
}

impl ReducedMotion {
    /// 由宿主/系统给出的布尔开关构造：`true` 对应 [`Self::Reduced`]。
    #[must_use]
    pub const fn from_flag(reduced: bool) -> Self {
        if reduced { Self::Reduced } else { Self::Full }
    }

    /// 是否开启减少动态效果。
    #[must_use]
    pub const fn is_reduced(self) -> bool {
        matches!(self, Self::Reduced)
    }

    /// 稳定的小写名称（`full` / `reduced`）。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Reduced => "reduced",
        }
    }
}

/// 标准过渡目录条目（见 motion.md §2–§3）。
///
/// 目录只规定每条标准过渡的时长/缓动角色与动效性质（是否涉及空间几何、是否循环），不消费颜色、状态层或
/// 组件类型。组件使用语义条目，不自行发明时长；确需目录外时长时按 motion.md 在组件设计文档里说明。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum StandardTransition {
    /// hover 的视觉反馈（颜色/状态层）：`fast` + `standard`。
    Hover,
    /// pressed 的视觉反馈：`fast` + `standard`。
    Pressed,
    /// selected 持久状态的视觉反馈：`fast` + `standard`。
    Selected,
    /// disabled 变化的视觉反馈：`fast` + `standard`。
    Disabled,
    /// 焦点环出现/消失：`instant` + `linear`，立即显示，不延迟焦点、不做跨控件滑动。
    FocusRing,
    /// 浮层（Menu/Popover/Select/Dialog 等）进入：`normal` + `enter`，小范围位移或透明度。
    OverlayEnter,
    /// 浮层退出：`fast` + `exit`，退场结束后才从宿主移除。
    OverlayExit,
    /// Tooltip 显示动画：`normal` + `enter`（延迟显示由浮层逻辑控制）。
    TooltipEnter,
    /// Tooltip 隐藏：`fast` + `exit`（或由浮层逻辑直接移除）。
    TooltipHide,
    /// Toast 进入：`normal` + `enter`。
    ToastEnter,
    /// Toast 退出：`fast` + `exit`。
    ToastExit,
    /// 滚动条空闲自动淡出：`fast` + `exit`。
    ScrollbarFade,
    /// 程序化 scroll-to：`deliberate` + `standard` 作为受距离限制的上界；滚轮/触控板滚动不使用者。
    ScrollTo,
    /// 不定进度循环：`slow` + `linear`；减少动态效果下停止运动，组件保留静态忙碌表达。
    ProgressLoop,
    /// 确需的布局尺寸连续动画：`deliberate` + `standard`，默认可不用、必须可中断且可被 retarget。
    LayoutResize,
}

impl StandardTransition {
    /// 全部标准条目，顺序与文档一致。
    pub const ALL: [Self; 15] = [
        Self::Hover,
        Self::Pressed,
        Self::Selected,
        Self::Disabled,
        Self::FocusRing,
        Self::OverlayEnter,
        Self::OverlayExit,
        Self::TooltipEnter,
        Self::TooltipHide,
        Self::ToastEnter,
        Self::ToastExit,
        Self::ScrollbarFade,
        Self::ScrollTo,
        Self::ProgressLoop,
        Self::LayoutResize,
    ];

    /// 稳定的 kebab-case 名称（用于诊断、测试与文档对照）。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Hover => "hover",
            Self::Pressed => "pressed",
            Self::Selected => "selected",
            Self::Disabled => "disabled",
            Self::FocusRing => "focus-ring",
            Self::OverlayEnter => "overlay-enter",
            Self::OverlayExit => "overlay-exit",
            Self::TooltipEnter => "tooltip-enter",
            Self::TooltipHide => "tooltip-hide",
            Self::ToastEnter => "toast-enter",
            Self::ToastExit => "toast-exit",
            Self::ScrollbarFade => "scrollbar-fade",
            Self::ScrollTo => "scroll-to",
            Self::ProgressLoop => "progress-loop",
            Self::LayoutResize => "layout-resize",
        }
    }

    /// 该条目的时长与缓动角色。
    #[must_use]
    pub const fn timing(self) -> TransitionTiming {
        match self {
            Self::Hover | Self::Pressed | Self::Selected | Self::Disabled => {
                TransitionTiming::new(DurationRole::Fast, EasingRole::Standard)
            }
            Self::FocusRing => TransitionTiming::new(DurationRole::Instant, EasingRole::Linear),
            Self::OverlayEnter | Self::TooltipEnter | Self::ToastEnter => {
                TransitionTiming::new(DurationRole::Normal, EasingRole::Enter)
            }
            Self::OverlayExit | Self::TooltipHide | Self::ToastExit | Self::ScrollbarFade => {
                TransitionTiming::new(DurationRole::Fast, EasingRole::Exit)
            }
            Self::ScrollTo | Self::LayoutResize => {
                TransitionTiming::new(DurationRole::Deliberate, EasingRole::Standard)
            }
            Self::ProgressLoop => TransitionTiming::new(DurationRole::Slow, EasingRole::Linear),
        }
    }

    /// 该条目是否涉及位置、尺寸或缩放等空间几何变化。
    ///
    /// 减少动态效果下运行器让所有过渡立即完成；这个标记供组件判断哪些反馈原本依赖空间运动，
    /// 需要静态替代线索（例如加载文案）而不是只靠动画表达。
    #[must_use]
    pub const fn spatial(self) -> bool {
        !matches!(
            self,
            Self::Hover
                | Self::Pressed
                | Self::Selected
                | Self::Disabled
                | Self::FocusRing
                | Self::ScrollbarFade
        )
    }

    /// 该条目是否为连续循环（只有 `ProgressLoop`）。
    #[must_use]
    pub const fn loops(self) -> bool {
        matches!(self, Self::ProgressLoop)
    }
}

impl fmt::Display for StandardTransition {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// 运行时驱动的活动指示动画角色（封闭枚举）：原语声明动画类型与语义色 token，相位由运行时按注入时钟与
/// [`StandardTransition::ProgressLoop`]（`slow` + `linear`，见 motion.md §3「进度」）计算；组件不读时钟、
/// 不自己排帧，也不写裸毫秒。减少动态效果下相位固定为 0（静态忙碌表达），不请求动画帧。
///
/// - `Spinner`：在所在盒子的内接圆上画一段绕中心旋转的强调弧；盒本身负责静态轨道环与中心点。
/// - `Indeterminate`：把所在盒子当进度轨道矩形，用轨道自身背景色重绘并在其上滑动一段强调色，覆盖组件
///   绘制的静态分段；减少动态效果时停在静态起点，与静态分段一致。
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    /// Spinner 旋转弧段：弧色为给出的语义色 token；弧宽与圆角取所在盒子的边框参数。
    Spinner {
        /// 强调弧的语义颜色 token（例如 `tokens::ACCENT_DEFAULT`）。
        color: Token<Color>,
    },
    /// Progress 不定进度：填充段颜色为给定 token；轨道底色取所在盒子的背景色。
    Indeterminate {
        /// 不定进度段的语义颜色 token（例如 `tokens::ACCENT_DEFAULT`）。
        fill: Token<Color>,
    },
}

/// 过渡所作用的属性/视觉对象的稳定标识（例如 `overlay.opacity`、`state.hover.background`）。
///
/// 同一 [`Track`] 同一时刻至多有一段过渡；不同组件各用自己的 track 名字，不需要全局注册表。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Track(pub(super) &'static str);

impl Track {
    /// 用稳定的 `'static` 名称创建 track 标识；名称不得为空，建议用点分层级的语义名。
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    /// 创建时给出的名称。
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for Track {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

/// 一段过渡的生命周期状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransitionStatus {
    /// 运行中：等待 `tick` 推进。
    Running,
    /// 已完成：当前值等于目标值，完成事件已入队（至多一次）。
    Completed,
    /// 已取消：冻结在取消时的当前插值值，不会再完成，也不产生完成事件。
    Cancelled,
}

impl TransitionStatus {
    /// 稳定的小写名称（`running` / `completed` / `cancelled`）。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }

    /// 是否仍在运行。
    #[must_use]
    pub const fn is_running(self) -> bool {
        matches!(self, Self::Running)
    }

    /// 是否已经结束（完成或取消）。
    #[must_use]
    pub const fn is_finished(self) -> bool {
        !self.is_running()
    }
}

/// 一次完成事件：哪个 track 完成了、最终值是什么。
///
/// 只由 [`TransitionRuntime::poll_completed`] 投递；每段完成的过渡至多出现一次，被取消/替换的过渡不会出现。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletedTransition<V> {
    /// 完成过渡所在的 track。
    pub track: Track,
    /// 完成时的最终值（等于该过渡的目标值）。
    pub value: V,
}

/// 某个 track 当前过渡的只读快照。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitionView<'a, V> {
    /// 这段过渡的起点值。
    pub from: &'a V,
    /// 这段过渡的目标值。
    pub to: &'a V,
    /// 当前插值值（最近一次 `tick` / 操作时的值；完成时为 `to`，取消时冻结）。
    pub value: &'a V,
    /// 这段过渡的起始时钟时间。
    pub start: Duration,
    /// 这段过渡的计划时长；减少动态效果下新建的过渡为零，切换策略而立即完成时保留原时长。
    pub duration: Duration,
    /// 线性时间进度 `0..=1`（`elapsed / duration`；未开始为 0，已结束为 1）。
    pub progress: f64,
    /// 缓动后的进度系数（`curve.sample(progress)`；结束时为 1）。
    pub eased: f64,
    /// 这段过渡请求的时长/缓动角色。
    pub timing: TransitionTiming,
    /// 当前状态。
    pub status: TransitionStatus,
}

/// 从主题解析出的动效时长与缓动曲线。
///
/// 构造时一次读出 `motion.duration.*` 与 `motion.easing.*` 九个 token 的值；之后求值不再访问快照、
/// 不做字符串查找。主题在 `gelv-theme` 里已保证这九个角色齐全，因此构造不会失败也不回退到硬编码值。
#[derive(Debug, Clone, PartialEq)]
pub struct TransitionTokens {
    // 五个时长，按 DurationRole::ALL 顺序（instant、fast、normal、slow、deliberate）。
    pub(super) durations: [Duration; 5],
    // 四条曲线，按 EasingRole::ALL 顺序（standard、enter、exit、linear）。
    pub(super) curves: [EasingCurve; 4],
}

impl TransitionTokens {
    /// 从已预热主题读出时长与缓动曲线。
    ///
    /// 主题来自通过角色检查的 `ThemeBundle`，九个动效 token 必然存在；读取是确定性的，不做回退。
    #[must_use]
    pub fn from_theme(theme: &Theme) -> Self {
        let snapshot = theme.snapshot();
        let durations = DurationRole::ALL.map(|role| {
            // DurationRole::token 返回 Token<gelv_token::Duration>；快照里缓存的是已校验的毫秒值。
            duration_from_ms(snapshot.get(role.token()).ms())
        });
        let curves = EasingRole::ALL.map(|role| {
            // token 转换器已校验 x 在 0..=1；这里只把四个控制参数复制进求值用的曲线。
            let easing = snapshot.get(role.token());
            EasingCurve {
                x1: easing.x1(),
                y1: easing.y1(),
                x2: easing.x2(),
                y2: easing.y2(),
            }
        });
        Self { durations, curves }
    }

    /// 某个时长角色的已解析标准时长。
    #[must_use]
    pub fn duration(&self, role: DurationRole) -> Duration {
        self.durations[role.index()]
    }

    /// 某个缓动角色的已解析曲线。
    #[must_use]
    pub fn easing(&self, role: EasingRole) -> EasingCurve {
        self.curves[role.index()]
    }

    /// 以某个缓动角色在 `progress` 处采样（等价于 `self.easing(role).sample(progress)`）。
    #[must_use]
    pub fn sample(&self, role: EasingRole, progress: f64) -> f64 {
        self.easing(role).sample(progress)
    }
}

/// 过渡运行器：消费注入的时钟与主题动效 token，管理多个 track 的过渡与完成事件。
///
/// 运行器是可克隆值以外的普通对象（不实现 `Clone`：它是有状态的运行实体）；没有全局单例、没有内部锁。
/// 每个组件树或窗口持有自己的运行器，测试用 [`ManualClock`](crate::time::ManualClock) 推进时间。
/// 泛型 `V` 是插值值类型，默认 `f64`；颜色、点位等子系统用自己的不透明值类型实现 [`Interpolate`]。
///
/// # 语义摘要
///
/// - `tick(now)` 是推进的唯一入口（`track` / `retarget` / `set_reduced_motion` 会用注入时钟的 `now()` 处理
///   即时完成与当前值），运行器从不自己安排定时器；静止后调用方不需要再 `tick`。
/// - 同一 track 的新 `track` 替换旧过渡，旧过渡（运行中）被静默取消、不产生完成事件；`retarget` 从当前值续接
///   新目标，也不产生旧过渡的完成事件；`cancel` 冻结当前值且不产生完成事件；完成事件每段至多一次。
/// - `remove` 用于组件卸载：移除条目并丢弃该 track 尚未拉取的完成事件，保证不对已卸载对象回调。
pub struct TransitionRuntime<V: Interpolate = f64> {
    // 主题解析出的时长与曲线；创建后不随主题切换变化（主题切换是整快照替换，需新建运行器）。
    pub(super) tokens: TransitionTokens,
    // 注入的时钟；生产与测试都只通过 Clock trait 取时间。
    pub(super) clock: Arc<dyn Clock + Send + Sync>,
    // 宿主/系统注入的减少动态效果开关。
    pub(super) reduced_motion: ReducedMotion,
    // 各 track 的过渡状态；BTreeMap 让 tick 的完成事件顺序稳定可预期。
    pub(super) tracks: BTreeMap<Track, TransitionEntry<V>>,
    // 尚未被 poll_completed 取走的完成事件（完成顺序）。
    pub(super) completed: VecDeque<CompletedTransition<V>>,
}

impl<V: Interpolate> TransitionRuntime<V> {
    /// 从主题与注入的时钟创建运行器。
    ///
    /// `reduced_motion` 由宿主/系统决定后传入；运行器不读取系统设置。时钟以 trait 对象保存，
    /// 生产传 [`SystemClock`](crate::time::SystemClock)，测试传 [`ManualClock`](crate::time::ManualClock)。
    #[must_use]
    pub fn new(
        theme: &Theme,
        clock: Arc<dyn Clock + Send + Sync>,
        reduced_motion: ReducedMotion,
    ) -> Self {
        Self::from_tokens(TransitionTokens::from_theme(theme), clock, reduced_motion)
    }

    /// 用已解析的时长/曲线创建运行器；供单元测试注入零时长/极大时长等边界 token 值。
    pub(super) fn from_tokens(
        tokens: TransitionTokens,
        clock: Arc<dyn Clock + Send + Sync>,
        reduced_motion: ReducedMotion,
    ) -> Self {
        Self {
            tokens,
            clock,
            reduced_motion,
            tracks: BTreeMap::new(),
            completed: VecDeque::new(),
        }
    }

    /// 这次运行器解析出的时长与曲线（只读）。
    #[must_use]
    pub const fn tokens(&self) -> &TransitionTokens {
        &self.tokens
    }

    /// 当前注入的减少动态效果开关。
    #[must_use]
    pub const fn reduced_motion(&self) -> ReducedMotion {
        self.reduced_motion
    }

    /// 更新减少动态效果开关（宿主/系统设置变化时调用）。
    ///
    /// 切到 [`ReducedMotion::Reduced`] 时，所有运行中的过渡立即到达各自目标、标记 `Completed` 并各入队一次
    /// 完成事件（保留原 `start` / `duration` 字段以便诊断）；已完成/已取消的条目不变。切回
    /// [`ReducedMotion::Full`] 只影响之后新建的过渡，不恢复已经立即完成的过渡。
    pub fn set_reduced_motion(&mut self, reduced_motion: ReducedMotion) {
        self.reduced_motion = reduced_motion;
        if !reduced_motion.is_reduced() {
            return;
        }
        // 先把运行中的条目落到目标值并收集完成事件，再统一入队（避免同时可变借用 tracks 与 completed）。
        let finished: Vec<(Track, V)> = self
            .tracks
            .iter_mut()
            .filter_map(|(track, entry)| {
                if entry.status != TransitionStatus::Running {
                    return None;
                }
                entry.value = entry.to.clone();
                entry.progress = 1.0;
                entry.eased = 1.0;
                entry.status = TransitionStatus::Completed;
                Some((*track, entry.to.clone()))
            })
            .collect();
        for (track, value) in finished {
            self.completed
                .push_back(CompletedTransition { track, value });
        }
    }

    /// 开始或替换一个 track 的过渡：从显式 `from` 插值到 `to`，起始时间为注入时钟的当前时间。
    ///
    /// - 同一 track 上原有过渡被替换：运行中的旧过渡静默取消（不产生完成事件），已完成的旧过渡的完成事件
    ///   若尚未拉取仍保留（它确实完成过）；
    /// - 减少动态效果开启、或解析出的时长为零时，立即以 `Completed` 状态落到 `to` 并入队一次完成事件，
    ///   不产生活动帧；
    /// - `timing` 只含时长/缓动角色；裸毫秒入口不存在。
    pub fn track(&mut self, track: Track, from: V, to: V, timing: TransitionTiming) {
        let now = self.clock.now();
        self.begin(track, from, to, timing, now);
    }

    /// 把已有 track 重定向到新目标：从当前插值值平滑续接，绝不先跳回起点或跳回旧起点。
    ///
    /// 返回 `false` 表示该 track 没有任何条目（请先调用 [`track`](Self::track) 建立起点值）。
    /// 重定向前会先把旧过渡按注入时钟的当前时间推进到当前值：若旧过渡其实已经走完，它会先正常完成并入队
    /// 一次完成事件，再以最终值为新起点；仍在运行中的旧过渡被替换，不产生完成事件。新过渡沿用同一 track，
    /// 同一时刻仍只有一段过渡；减少动态效果或零时长时新过渡立即完成。
    pub fn retarget(&mut self, track: Track, to: V, timing: TransitionTiming) -> bool {
        if !self.tracks.contains_key(&track) {
            return false;
        }
        let now = self.clock.now();
        // 先把旧过渡推进到 now 并取当前值（无跳变续接的基础）。
        self.advance_track(track, now);
        let Some(current) = self.tracks.get(&track).map(|entry| entry.value.clone()) else {
            return false;
        };
        self.begin(track, current, to, timing, now);
        true
    }

    /// 取消一个仍在运行的过渡：按注入时钟的当前时间刷新当前值后冻结，状态变为 `Cancelled`。
    ///
    /// 返回 `true` 表示确实取消了一段运行中的过渡；若条目不存在、已经完成或已经取消则返回 `false`。
    /// 若调用时过渡按当前时钟其实已经到点，会先按完成处理（并入队完成事件），`cancel` 返回 `false`；
    /// 取消的过渡不再产生完成事件。
    pub fn cancel(&mut self, track: Track) -> bool {
        let now = self.clock.now();
        self.advance_track(track, now);
        match self.tracks.get_mut(&track) {
            Some(entry) if entry.status == TransitionStatus::Running => {
                entry.status = TransitionStatus::Cancelled;
                true
            }
            _ => false,
        }
    }

    /// 移除一个 track（组件卸载清理），返回它最后的当前值；同时丢弃该 track 尚未拉取的完成事件。
    ///
    /// 若条目仍在运行，会先按注入时钟推进到当前值再移除，不产生完成事件；已完成的条目移除时其待取事件
    /// 一并丢弃，避免对已卸载对象回调。
    pub fn remove(&mut self, track: Track) -> Option<V> {
        let now = self.clock.now();
        self.advance_track(track, now);
        let entry = self.tracks.remove(&track)?;
        // 卸载后不再向该 track 投递任何待取完成事件。
        self.completed.retain(|event| event.track != track);
        Some(entry.value)
    }

    /// 清空全部 track 与尚未拉取的完成事件（例如整个窗口关闭时）。
    pub fn clear(&mut self) {
        self.tracks.clear();
        self.completed.clear();
    }

    /// 以 `now` 推进所有运行中的过渡，返回没有（完成事件通过 [`poll_completed`](Self::poll_completed) 取）。
    ///
    /// `now` 应单调不减（通常就是注入时钟的 `now()`）；早于过渡起点时按进度 0 处理；已经完成或取消的条目
    /// 不再变化，也不会重复入队。到点的过渡落到精确目标值、标记 `Completed` 并入队一次完成事件。
    pub fn tick(&mut self, now: Duration) {
        // 先收集运行中的 track，避免在遍历 BTreeMap 时可变借用整个表。
        let running: Vec<Track> = self
            .tracks
            .iter()
            .filter(|(_, entry)| entry.status == TransitionStatus::Running)
            .map(|(track, _)| *track)
            .collect();
        for track in running {
            self.advance_track(track, now);
        }
    }

    /// 取出并清空自上次拉取以来的全部完成事件（按完成顺序）。
    ///
    /// 每段完成的过渡至多出现一次；被取消或替换的旧过渡不会出现；[`remove`](Self::remove) 会丢弃该 track 的
    /// 待取事件。完成事件是拉取式（poll）而不是回调：组件在每帧或状态更新后拉取，运行器不持有组件引用。
    #[must_use]
    pub fn poll_completed(&mut self) -> Vec<CompletedTransition<V>> {
        self.completed.drain(..).collect()
    }

    /// 某个 track 当前的状态；没有条目时为 `None`。
    #[must_use]
    pub fn status(&self, track: Track) -> Option<TransitionStatus> {
        self.tracks.get(&track).map(|entry| entry.status)
    }

    /// 某个 track 当前的插值值；没有条目时为 `None`。
    #[must_use]
    pub fn value(&self, track: Track) -> Option<&V> {
        self.tracks.get(&track).map(|entry| &entry.value)
    }

    /// 某个 track 当前过渡的只读快照（from / to / value / start / status 等）；没有条目时为 `None`。
    #[must_use]
    pub fn transition(&self, track: Track) -> Option<TransitionView<'_, V>> {
        self.tracks.get(&track).map(TransitionEntry::view)
    }

    /// 运行中的过渡数量。
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.tracks
            .values()
            .filter(|entry| entry.status.is_running())
            .count()
    }

    /// 当前保留的条目总数（含已完成与已取消，供诊断与测试核对清理）。
    #[must_use]
    pub fn track_count(&self) -> usize {
        self.tracks.len()
    }

    /// 尚未拉取的完成事件数量。
    #[must_use]
    pub fn pending_completion_count(&self) -> usize {
        self.completed.len()
    }

    /// 是否没有任何运行中的过渡；为真时调用方不需要请求动画帧或继续 `tick`。
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.active_count() == 0
    }

    /// 运行中过渡最早结束的绝对时钟时间；没有运行中的过渡时为 `None`。
    ///
    /// 供宿主调度：只在有运行过渡时请求帧，且可在该时间点/之后完成收尾；静止时没有待办定时器。
    #[must_use]
    pub fn next_deadline(&self) -> Option<Duration> {
        self.tracks
            .values()
            .filter(|entry| entry.status.is_running())
            .map(|entry| entry.start.saturating_add(entry.duration))
            .min()
    }

    /// 开始一段过渡（`track` 与 `retarget` 共用）：解析角色、判断是否立即完成、替换旧条目。
    pub(super) fn begin(
        &mut self,
        track: Track,
        from: V,
        to: V,
        timing: TransitionTiming,
        start: Duration,
    ) {
        let requested = self.tokens.duration(timing.duration());
        let reduced = self.reduced_motion.is_reduced();
        // 减少动态效果：时长按零记录（不请求帧）；否则用主题里解析出的时长。
        let duration = if reduced { Duration::ZERO } else { requested };
        let immediate = reduced || duration.is_zero();
        let curve = self.tokens.easing(timing.easing());
        let value = if immediate { to.clone() } else { from.clone() };
        let progress = if immediate { 1.0 } else { 0.0 };
        let entry = TransitionEntry {
            from,
            to: to.clone(),
            value,
            start,
            duration,
            curve,
            timing,
            progress,
            eased: progress,
            status: if immediate {
                TransitionStatus::Completed
            } else {
                TransitionStatus::Running
            },
        };
        // 同 track 的旧条目被直接替换：运行中的旧过渡被静默取消，不产生完成事件。
        self.tracks.insert(track, entry);
        if immediate {
            self.completed
                .push_back(CompletedTransition { track, value: to });
        }
    }

    /// 推进单个 track 到 `now`；只在状态为 `Running` 时起作用，到点时入队一次完成事件。
    pub(super) fn advance_track(&mut self, track: Track, now: Duration) {
        let mut finished: Option<V> = None;
        if let Some(entry) = self.tracks.get_mut(&track) {
            if entry.status != TransitionStatus::Running {
                return;
            }
            // 早于起点的 now 按进度 0；Duration 的 saturating_sub 保证不 panics。
            let elapsed = now.saturating_sub(entry.start);
            if elapsed >= entry.duration {
                // 到点：落到精确目标值，进度与缓动系数为 1，避免浮点误差留下偏差。
                entry.value = entry.to.clone();
                entry.progress = 1.0;
                entry.eased = 1.0;
                entry.status = TransitionStatus::Completed;
                finished = Some(entry.to.clone());
            } else {
                // 运行中：duration 必大于 0（零时长在 begin 里已经立即完成），除法安全。
                let progress = elapsed.as_secs_f64() / entry.duration.as_secs_f64();
                let eased = entry.curve.sample(progress);
                entry.value = V::interpolate(&entry.from, &entry.to, eased);
                entry.progress = progress;
                entry.eased = eased;
            }
        }
        if let Some(value) = finished {
            self.completed
                .push_back(CompletedTransition { track, value });
        }
    }
}

impl<V: Interpolate> fmt::Debug for TransitionRuntime<V> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TransitionRuntime")
            .field("reduced_motion", &self.reduced_motion)
            .field("tracks", &self.tracks.len())
            .field("active", &self.active_count())
            .field("pending_completions", &self.completed.len())
            .finish_non_exhaustive()
    }
}
