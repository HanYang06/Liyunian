//! 视图性能脚本与视口重排测量（run_view_perf / measure_view_reflow）。

use std::sync::Arc;
use std::time::Duration;

use crate::UiError;
use crate::adapter::test_support as raw_perf;
use crate::element::Element;
use crate::geometry::Size;
use crate::metrics::UiScale;
use crate::motion::ReducedMotion;
use crate::runtime::MessageSender;
use crate::theme::Theme;
use crate::time::ManualClock;

use super::input_script::InputStep;

// ---------- 视图性能脚本（真实窗口 + ViewRoot + 真实输入路径；release 性能基线用，仅 test-support） ----------

/// 视图性能脚本的一步（见 [`run_view_perf`]）。
#[derive(Clone, Debug)]
pub enum ViewPerfStep<M> {
    /// 派发一个真实输入步骤（键/点击/滚轮/指针/IME），测「派发 → 下一帧回调」延迟与触发的帧数。
    Input(InputStep),
    /// 经真实 `MessageSender` 投递一条消息（状态/页面切换），测「投递 → 下一帧回调」延迟。
    Send(M),
    /// 实时等待 `ms` 毫秒且不主动刷新窗口；`ViewPerfStepReport::frames` 为期间渲染的帧数（空闲硬约束应为 0）。
    IdleMs(u64),
    /// 连续 `window.refresh()` 采样 `count` 帧的相邻帧回调间隔（累积到 `ViewPerfReport::frame_intervals_ms`）。
    Frames(u32),
    /// 推进注入的 `ManualClock`：核心有到期工作/截止时间时刷新并测「推进 → 下一帧」；否则不发帧（frames=0）。
    AdvanceClock(Duration),
}

/// 视图性能脚本的一步报告。
#[derive(Clone, Debug)]
pub struct ViewPerfStepReport {
    /// 步骤描述（如 `click@24.0,16.0`、`scroll@200.0,300.0:600.0`、`send`、`idle:500ms`、`frames:30`、`advance_clock:16ms`）。
    pub description: String,
    /// 派发/投递/推进到下一帧回调的毫秒数；IdleMs 与无帧的 AdvanceClock 为 0；Frames 为该批首帧到末帧的总时长。
    pub latency_ms: f64,
    /// 输入是否被真实路径处理 / 消息是否投递 / 推进时钟是否请求了帧；IdleMs 与 Frames 恒为 true。
    pub handled: bool,
    /// 该步期间（到空闲）触发的 `ViewRoot::render` 帧数；IdleMs 为等待期间渲染的帧数。
    pub frames: u32,
}

/// 一次视图性能脚本的报告。
#[derive(Clone, Debug)]
pub struct ViewPerfReport {
    /// 函数入口到首次 `on_next_frame` 回调的毫秒数。
    pub first_frame_ms: f64,
    /// 函数入口到首帧稳定（首帧后运行时空闲）的毫秒数：首个可交互帧时间。
    pub ready_ms: f64,
    /// 窗口系统 DPI 缩放。
    pub system_scale: f32,
    /// 窗口逻辑视口。
    pub viewport_logical: Size,
    /// 会话渲染的总帧数。
    pub frames: u64,
    /// 逐步报告（顺序与输入一致）。
    pub steps: Vec<ViewPerfStepReport>,
    /// 各 `Frames` 步骤采样的相邻帧回调间隔（毫秒，按步骤顺序拼接）。
    pub frame_intervals_ms: Vec<f64>,
}

/// 在真实窗口里对 `ViewHost` 视图运行性能脚本：打开窗口并等首帧稳定后，逐步执行 `steps`，逐步测
/// 「真实输入/消息投递/推进时钟 → 下一帧回调」延迟与触发帧数、连续刷新帧间隔，以及空闲窗口（不主动刷新）
/// 期间渲染的帧数。窗口固定 1280×800 逻辑视口；`ViewPerfStep::IdleMs` 不调用刷新，所以空闲帧数可信。
///
/// 这是测试/示例用的测量入口（`test-support`）：不改应用状态机、不读取页面内部；`S`/`M` 与
/// [`ViewSession`] 同约束（`Clone + Send + 'static` 用于跨线程会话），本入口在同一调用线程内驱动。
///
/// # Errors
///
/// 字体/窗口/初始视图校验、输入步骤派发、等待帧超时（约 8 秒）或运行时/绘制失败时返回 [`UiError`]。
#[allow(clippy::too_many_arguments)]
pub fn run_view_perf<S: 'static, M: Clone + Send + 'static>(
    theme: Theme,
    ui_scale: UiScale,
    reduced_motion: ReducedMotion,
    clock: Arc<ManualClock>,
    state: S,
    view: impl Fn(&S) -> Element<M> + 'static,
    update: impl FnMut(&mut S, M, &MessageSender<M>) + 'static,
    steps: &[ViewPerfStep<M>],
) -> Result<ViewPerfReport, UiError> {
    raw_perf::run_view_perf(
        theme,
        ui_scale,
        reduced_motion,
        clock,
        state,
        Box::new(view),
        Box::new(update),
        steps.to_vec(),
    )
}

/// 单个目标视口的重排测量。
#[derive(Clone, Debug)]
pub struct ViewReflowCase {
    /// 目标 dp 视口。
    pub viewport: Size,
    /// 该视口下完整重排（求值/降层/布局/场景重建，含文本预排版）的耗时毫秒数。
    pub layout_ms: f64,
}

/// 视口重排测量报告。
#[derive(Clone, Debug)]
pub struct ViewReflowReport {
    /// 函数入口到首次 `on_next_frame` 回调的毫秒数。
    pub first_frame_ms: f64,
    /// 函数入口到首帧稳定的毫秒数。
    pub ready_ms: f64,
    /// 窗口系统 DPI 缩放。
    pub system_scale: f32,
    /// 窗口逻辑视口（真实窗口视口；各测量视口见 `cases`）。
    pub viewport_logical: Size,
    /// 各目标视口的重排耗时（顺序与 `viewports` 一致）。
    pub cases: Vec<ViewReflowCase>,
}

/// 在真实窗口里测量视图在多个目标视口下的重排耗时：打开窗口并等首帧稳定后，逐个视口做一次完整
/// 求值/布局/场景重建（与 `ViewRoot::render` 的布局段同口径，不绘制、不真正改变窗口尺寸），每次
/// 测量后强制刷新恢复真实窗口视口。用于窗口 resize 与大列表可变高度重排的 release 采样。
///
/// # Errors
///
/// 字体/窗口/初始视图校验、布局/场景重建失败或恢复渲染失败时返回 [`UiError`]。
#[allow(clippy::too_many_arguments)]
pub fn measure_view_reflow<S: 'static, M: Clone + Send + 'static>(
    theme: Theme,
    ui_scale: UiScale,
    reduced_motion: ReducedMotion,
    clock: Arc<ManualClock>,
    state: S,
    view: impl Fn(&S) -> Element<M> + 'static,
    update: impl FnMut(&mut S, M, &MessageSender<M>) + 'static,
    viewports: &[Size],
) -> Result<ViewReflowReport, UiError> {
    raw_perf::run_view_reflow(
        theme,
        ui_scale,
        reduced_motion,
        clock,
        state,
        Box::new(view),
        Box::new(update),
        viewports.to_vec(),
    )
}
