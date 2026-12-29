//! 视图宿主轻量脚本驱动（ViewRunStep / ViewRunReport / run_view_script）。

use std::sync::Arc;
use std::time::Duration;

use crate::UiError;
use crate::adapter::test_support as raw;
use crate::element::Element;
use crate::geometry::Size;
use crate::metrics::UiScale;
use crate::motion::ReducedMotion;
use crate::runtime::MessageSender;
use crate::theme::Theme;
use crate::time::ManualClock;

use super::image_files::CapturedImage;

// ===== 视图宿主（`ViewHost`）真实窗口测试脚本（轻量版；完整会话见 `ViewSession`） =====

/// 视图宿主测试脚本的一步。
///
/// 这是 [`run_view_script`] 的真实窗口驱动步骤：[`run_view_script`] 与 `ViewHost::run`
/// 共用同一 `RuntimeCore`/`ViewRoot`/消息唤醒泵，只把“发消息、真实输入、推进时钟、截图、关闭窗口”
/// 写成脚本由测试驱动。需要多次脚本/捕获/几何读回的完整会话使用 `ViewSession`。

#[derive(Clone, Debug)]
pub enum ViewRunStep<M> {
    /// 在 UI 线程经 `MessageSender::send` 投递一条消息。
    Send(M),
    /// 在后台线程经 `MessageSender::send` 投递一条消息（验证跨线程队列与唤醒）。
    SendFromThread(M),
    /// 派发一个真实按键（`Keystroke::parse` 语法，如 `tab`、`enter`、`space`、`a`）。
    Key(&'static str),
    /// 在 dp 坐标左键点击（真实指针输入路径：移动→按下→释放）。
    Click {
        /// 横坐标（dp）。
        x: f64,
        /// 纵坐标（dp）。
        y: f64,
    },
    /// 在 dp 坐标滚动（`dy` 为 dp，负值向上）。
    Scroll {
        /// 横坐标（dp）。
        x: f64,
        /// 纵坐标（dp）。
        y: f64,
        /// 纵向滚动量（dp）。
        dy: f64,
    },
    /// 推进注入的 `ManualClock`（不真实等待；不强制刷新帧）。
    AdvanceClock(Duration),
    /// 等待宿主空闲（消息队列清空且帧计数稳定）。
    WaitIdle,
    /// 读回当前帧图像。
    Capture(String),
    /// 取出状态并移除窗口（模拟用户关闭窗口；作为最后一步）。
    CloseWindow,
}

/// 视图宿主测试会话的一次截图读回。
pub struct ViewRunCapture {
    /// 读回名（对应 [`ViewRunStep::Capture`] 的名字）。
    pub name: String,
    /// 当前帧图像。
    pub image: CapturedImage,
}

/// 视图宿主测试脚本一步的报告。
#[derive(Clone, Debug)]
pub struct ViewRunStepReport {
    /// 步骤描述（`send`、`key:tab`、`click@…`、`capture:name` 等）。
    pub description: String,
    /// 该步开始前已渲染的帧数。
    pub frames_before: u64,
    /// 该步空闲后已渲染的帧数（差值 = 这一步触发的帧数）。
    pub frames_after: u64,
    /// 真实输入步骤是否被分发/处理（非输入步骤恒为 true）。
    pub handled: bool,
}

/// 一次视图宿主测试会话的读回。
pub struct ViewRunReport<S> {
    /// 会话结束时的应用状态（`CloseWindow` 或正常结束时取出）。
    pub state: Option<S>,
    /// 窗口系统缩放（DPI）。
    pub system_scale: f32,
    /// 窗口逻辑视口。
    pub viewport_logical: Size,
    /// 首帧回调耗时（毫秒，含窗口创建后的等待；不是性能数字）。
    pub first_frame_ms: f64,
    /// 整个会话渲染的总帧数（`ViewRoot::render` 调用次数）。
    pub frames: u64,
    /// 脚本里 `Capture` 步骤的截图。
    pub captures: Vec<ViewRunCapture>,
    /// 逐步报告（顺序与脚本一致）。
    pub steps: Vec<ViewRunStepReport>,
}

/// 跑一次 `ViewHost` 真实窗口测试脚本（轻量驱动；一个测试二进制只能调用一次）。
///
/// 会话与 `ViewHost::run` 共用 `RuntimeCore`、`ViewRoot`（基础绘制与焦点/键盘/指针模型入口）
/// 与 `MessageSender` 唤醒泵；窗口固定 1280×800 逻辑视口，测试显式注入主题、有效 `UiScale`、
/// `ReducedMotion` 与 `ManualClock`。脚本在 UI 线程逐步驱动：消息经真实 `MessageSender` 入队并
/// 由唤醒泵请求帧，输入走真实 GPUI 分发路径，`WaitIdle` 不主动刷新窗口（空闲 0 帧可信）。
///
/// # Errors
///
/// 字体/窗口/渲染失败、初始视图或重建的校验失败（运行时报错也返回 `Err`）、等待空闲超时、
/// 状态读回失败时返回 [`UiError`]。
#[allow(clippy::too_many_arguments)]
pub fn run_view_script<S: 'static, M: Clone + Send + 'static>(
    theme: Theme,
    ui_scale: UiScale,
    reduced_motion: ReducedMotion,
    clock: Arc<ManualClock>,
    state: S,
    view: impl Fn(&S) -> Element<M> + 'static,
    update: impl FnMut(&mut S, M, &MessageSender<M>) + 'static,
    steps: Vec<ViewRunStep<M>>,
) -> Result<ViewRunReport<S>, UiError> {
    let steps = steps
        .into_iter()
        .map(|step| match step {
            ViewRunStep::Send(message) => raw::ViewScriptStepRaw::Send(message),
            ViewRunStep::SendFromThread(message) => raw::ViewScriptStepRaw::SendFromThread(message),
            ViewRunStep::Key(key) => raw::ViewScriptStepRaw::Key(key),
            ViewRunStep::Click { x, y } => raw::ViewScriptStepRaw::Click { x, y },
            ViewRunStep::Scroll { x, y, dy } => raw::ViewScriptStepRaw::Scroll { x, y, dy },
            ViewRunStep::AdvanceClock(by) => raw::ViewScriptStepRaw::AdvanceClock(by),
            ViewRunStep::WaitIdle => raw::ViewScriptStepRaw::WaitIdle,
            ViewRunStep::Capture(name) => raw::ViewScriptStepRaw::Capture(name),
            ViewRunStep::CloseWindow => raw::ViewScriptStepRaw::CloseWindow,
        })
        .collect();
    let report = raw::run_view_script(
        theme,
        ui_scale,
        reduced_motion,
        clock,
        state,
        Box::new(view),
        Box::new(update),
        steps,
    )?;
    let captures = report
        .captures
        .into_iter()
        .map(|capture| ViewRunCapture {
            name: capture.name,
            image: CapturedImage::from_image(capture.image),
        })
        .collect();
    let steps = report
        .steps
        .into_iter()
        .map(|step| ViewRunStepReport {
            description: step.description,
            frames_before: step.frames_before,
            frames_after: step.frames_after,
            handled: step.handled,
        })
        .collect();
    Ok(ViewRunReport {
        state: report.state,
        system_scale: report.system_scale,
        viewport_logical: report.viewport_logical,
        first_frame_ms: report.first_frame_ms,
        frames: report.frames,
        captures,
        steps,
    })
}
