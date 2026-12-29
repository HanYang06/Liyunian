//! 动效运行时：时长与缓动求值、过渡运行器、中断重定向、减少动态效果与标准过渡目录。
//!
//! 本模块是平台无关的原语层，遵循 [motion.md](../../../docs/design/liyunian-gelv/motion.md)：
//!
//! - **时间只来自注入的 [`Clock`]**（生产 [`SystemClock`](crate::time::SystemClock)、测试
//!   [`ManualClock`](crate::time::ManualClock)）；内部不 `sleep`、不读系统时间，也没有全局可变时钟或全局主题。
//!   运行器只保存一个 `Arc<dyn Clock + Send + Sync>`，同一进程可以有多个互不影响的运行器。
//! - **时长与曲线只来自主题 token**：[`TransitionTokens::from_theme`] 从已预热 [`Theme`]
//!   读出 `motion.duration.*` 与 `motion.easing.*`；[`DurationRole`] / [`EasingRole`] 是这些 token 的闭集角色，
//!   所有公开入口只接受角色、标准过渡条目或 [`TransitionTiming`]，不出现裸毫秒或自定义贝塞尔。
//! - **过渡运行器**：[`TransitionRuntime`] 以 [`Track`]（一个属性/视觉对象的稳定标识）管理过渡；同一 track
//!   同一时刻只有一段过渡。`track` 显式给出起点值，`retarget` 从当前插值值平滑续接新目标，`tick(now)` 推进，
//!   状态为 [`TransitionStatus::Running`] / `Completed` / `Cancelled`。完成事件通过 [`TransitionRuntime::poll_completed`]
//!   拉取，每段过渡至多一次；被取消或被替换的过渡不产生完成事件；`remove`（组件卸载）会丢弃该 track 尚未拉取的
//!   完成事件，避免对已卸载对象回调。
//! - **空闲不请求帧**：[`TransitionRuntime::is_idle`] 为真时没有运行中的过渡；[`TransitionRuntime::next_deadline`]
//!   给出运行中过渡最早结束的时间（绝对时钟时间），静止时为 `None`。调用方只需要在有运行过渡时请求帧。
//! - **减少动态效果**：宿主/系统把结果通过 [`ReducedMotion`] 显式注入（不在组件里读系统）。选择
//!   [`ReducedMotion::Reduced`] 时所有过渡立即到达目标（等价 `instant`，时长按零处理、不产生活动帧），进行中的
//!   过渡在切换时立即落到各自目标并入队一次完成事件；必要进度反馈（如不定进度）仍由组件以静态忙碌表达，
//!   不依赖运动。`motion.md` §6 允许的“极短透明度变化或立即切换”中，本实现统一选**立即切换**：它只使用
//!   `motion.duration.instant` 的零时长语义，不发明没有 token 的“最短过渡”。
//! - **标准过渡目录**：[`StandardTransition`] 定义 `motion.md` §3 的标准条目（hover/pressed/selected/disabled、
//!   焦点环、浮层进退、Tooltip、Toast、滚动条淡出、程序化滚动、不定进度循环、确需的布局尺寸过渡）及其
//!   时长/缓动角色、是否涉及空间位移与是否循环；目录只描述时间与动效性质，不消费颜色、状态层或任何组件类型。
//!
//! # 与其它子系统的接点
//!
//! - **状态层**：hover/pressed/selected/disabled 的覆盖透明度或颜色分量用目录条目（`fast` + `standard`）过渡；
//!   焦点环用 `FocusRing`（即时显示，不延迟、不做跨控件滑动）。状态语义在输入/焦点发生时就成立，动画只插值视觉。
//! - **浮层**：进入 `OverlayEnter`（`normal` + `enter`），退场 `OverlayExit`（`fast` + `exit`）；关闭中的浮层不再
//!   交互，`poll_completed` 收到退场完成事件后才从宿主移除；退场中途重新打开时用 `retarget` 从当前值续接回
//!   Open，不跳回起点。Tooltip 用 `TooltipEnter` / `TooltipHide`，Toast 用 `ToastEnter` / `ToastExit`。
//! - **滚动**：滚轮/触控板滚动不加缓动、直接跟手；程序化 scroll-to 用 `ScrollTo`（`deliberate` + `standard` 作为
//!   受距离限制的上界，滚动子系统对短距离用同一组角色的更短时长构造 [`TransitionTiming`]），可被新目标
//!   `retarget` 中断；减少动态效果下立即完成。滚动条空闲淡出用 `ScrollbarFade`。
//! - **进度**：不定进度循环用 `ProgressLoop`（`slow` + `linear`，`loops()` 为真）；减少动态效果下运行器立即完成，
//!   组件保留静态忙碌表达（`motion.md` §6）。
//!
//! # 示例
//!
//! ```no_run
//! use std::sync::Arc;
//!
//! use gelv_theme::{ThemeBundle, ThemeProfile};
//! use gelv_token::{CssAdapter, KvAdapter};
//! use gelv_ui::motion::{ReducedMotion, StandardTransition, Track, TransitionRuntime};
//! use gelv_ui::{Clock, ManualClock, Theme};
//!
//! # fn main() -> Result<(), std::boxed::Box<dyn std::error::Error>> {
//! let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
//! let bundle = ThemeBundle::from_theme_dir("themes", &adapter);
//! let theme = Theme::prepare(&bundle, ThemeProfile::Light)?;
//! let clock = Arc::new(ManualClock::new());
//! let mut motion = TransitionRuntime::<f64>::new(&theme, clock.clone(), ReducedMotion::Full);
//! motion.track(Track::new("overlay.opacity"), 0.0, 1.0, StandardTransition::OverlayEnter.timing());
//! clock.advance(std::time::Duration::from_millis(80));
//! motion.tick(clock.now());
//! assert!(motion.value(Track::new("overlay.opacity")).is_some());
//! # Ok(()) }
//! ```

use std::collections::{BTreeMap, VecDeque};
use std::fmt;

use std::sync::Arc;

use std::time::Duration;

use gelv_token::{Color, Token};

use crate::theme::Theme;

use crate::time::Clock;

use crate::tokens;

impl Interpolate for f64 {
    fn interpolate(from: &Self, to: &Self, progress: f64) -> Self {
        from + (to - from) * progress
    }
}

impl Interpolate for f32 {
    fn interpolate(from: &Self, to: &Self, progress: f64) -> Self {
        // progress 以 f64 计算（与曲线求值一致），到最后一步才落到 f32；精度损失只发生在目标类型本身。
        from + (to - from) * progress as f32
    }
}

/// 三次贝塞尔在参数 `t` 处的值；端点固定为 `(0,0)` 与 `(1,1)`，`p1`、`p2` 是两个控制点坐标。
fn bezier(t: f64, p1: f64, p2: f64) -> f64 {
    let inv = 1.0 - t;
    3.0 * inv * inv * t * p1 + 3.0 * inv * t * t * p2 + t * t * t
}

/// 把主题里的毫秒字符串值换成的标准时长。
///
/// `gelv-token` 的 Duration 转换器已拒绝负值、非 `ms` 与非有限值；这里再做防御性处理：零、负数与非有限
/// 值一律按零时长（立即完成），超过 `std::time::Duration` 可表示范围的极大值饱和到上限，不 panic。
fn duration_from_ms(ms: f64) -> Duration {
    if !ms.is_finite() || ms <= 0.0 {
        return Duration::ZERO;
    }
    Duration::try_from_secs_f64(ms / 1000.0).unwrap_or(Duration::MAX)
}

/// 一个 track 上的过渡内部状态。
struct TransitionEntry<V> {
    // 起点值。
    pub(super) from: V,
    // 目标值。
    pub(super) to: V,
    // 当前插值值。
    pub(super) value: V,
    // 起始时钟时间。
    pub(super) start: Duration,
    // 计划时长（减少动态效果下为零）。
    pub(super) duration: Duration,
    // 解析后的缓动曲线。
    pub(super) curve: EasingCurve,
    // 请求的时长/缓动角色。
    pub(super) timing: TransitionTiming,
    // 线性时间进度 0..=1。
    pub(super) progress: f64,
    // 缓动后的进度系数。
    pub(super) eased: f64,
    // 生命周期状态。
    pub(super) status: TransitionStatus,
}

impl<V> TransitionEntry<V> {
    /// 构造只读视图。
    pub(super) fn view(&self) -> TransitionView<'_, V> {
        TransitionView {
            from: &self.from,
            to: &self.to,
            value: &self.value,
            start: self.start,
            duration: self.duration,
            progress: self.progress,
            eased: self.eased,
            timing: self.timing,
            status: self.status,
        }
    }
}

mod interpolate;
pub use interpolate::Activity;
pub use interpolate::CompletedTransition;
pub use interpolate::DurationRole;
pub use interpolate::EasingCurve;
pub use interpolate::EasingRole;
pub use interpolate::Interpolate;
pub use interpolate::ReducedMotion;
pub use interpolate::StandardTransition;
pub use interpolate::Track;
pub use interpolate::TransitionRuntime;
pub use interpolate::TransitionStatus;
pub use interpolate::TransitionTiming;
pub use interpolate::TransitionTokens;
pub use interpolate::TransitionView;
