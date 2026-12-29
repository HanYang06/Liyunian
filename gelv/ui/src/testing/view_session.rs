//! 真实窗口视图会话（ViewSession / ViewScriptReport / ViewStepReport）。

use std::sync::Arc;
use std::time::Duration;

use crate::UiError;
use crate::adapter::view_session as raw_session;
use crate::element::Element;
use crate::metrics::UiScale;
use crate::motion::ReducedMotion;
use crate::runtime::MessageSender;
use crate::semantics::{ActionOutcome, ActionRequest};
use crate::theme::Theme;
use crate::time::ManualClock;

use super::input_script::InputScript;
use super::view_capture::ViewCapture;

/// 视图脚本一步的报告。
#[derive(Clone, Debug)]
pub struct ViewStepReport {
    /// 步骤的可读描述（如 key:a、click@24.0,32.0、ime_commit:…）。
    pub description: String,
    /// 真实输入是否被分发/消费（IME no-op 步骤为 false）。
    pub handled: bool,
    /// 该步开始前已渲染的帧数。
    pub frames_before: u64,
    /// 该步空闲后已渲染的帧数（差值 = 这一步触发的帧数）。
    pub frames_after: u64,
}

/// 一次 ViewSession::run_script 的结果：逐步报告与脚本结束时总帧数。
#[derive(Clone, Debug, Default)]
pub struct ViewScriptReport {
    /// 逐步报告（顺序与脚本一致）。
    pub steps: Vec<ViewStepReport>,
    /// 脚本结束时的总帧数（ViewRoot::render 调用次数）。
    pub frames: u64,
}

/// 真实窗口视图会话（`ViewHost` 运行时闭环的确定性测试入口；仅 test-support）。
///
/// 会话在一个独立 UI 线程上运行与 ViewHost::run 相同的 RuntimeCore/ViewRoot/消息唤醒泵，
/// 测试线程经通道驱动多次 run_script/advance_clock/capture；窗口固定 1280×800 逻辑视口，
/// 显式注入主题、有效 UiScale、ReducedMotion 与 Arc<ManualClock>。一个测试二进制只能创建
/// 一个会话（application().run 不重入）；多次脚本/捕获复用同一窗口。
///
/// 测试专用约束：因 UI 线程与测试线程分离，状态与消息需跨线程移动，S: Clone + Send + 'static、
/// M: Clone + Send + 'static，view/update 闭包要求 Send + 'static。ViewHost/MessageSender 的
/// 生产约束保持契约（非 Send 页面走 ViewHost，自行在同线程驱动）。state() 返回会话内最近一次
/// 命令后的克隆快照；sender() 在 M: Send 时可交给后台线程投递消息。
pub struct ViewSession<S: Clone + Send + 'static, M: Clone + Send + 'static> {
    raw: raw_session::ViewSessionRaw<S, M>,
    state: S,
    log: Vec<String>,
}

impl<S: Clone + Send + 'static, M: Clone + Send + 'static> ViewSession<S, M> {
    /// 创建真实窗口会话并等待首帧稳定；初始视图的 validate()/可挂载检查在开窗前完成，失败返回
    /// UiError（不留下窗口或 UI 线程）。
    ///
    /// # Errors
    ///
    /// 字体注册、初始视图校验/挂载检查、窗口打开、首帧等待或状态读回失败时返回 UiError。
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        theme: Theme,
        ui_scale: UiScale,
        reduced_motion: ReducedMotion,
        clock: Arc<ManualClock>,
        state: S,
        view: impl Fn(&S) -> Element<M> + Send + 'static,
        update: impl FnMut(&mut S, M, &MessageSender<M>) + Send + 'static,
    ) -> Result<Self, UiError> {
        let snapshot = state.clone();
        let raw = raw_session::ViewSessionRaw::new(
            theme,
            ui_scale,
            reduced_motion,
            clock,
            state,
            Box::new(view),
            Box::new(update),
        )?;
        Ok(Self {
            raw,
            state: snapshot,
            log: Vec::new(),
        })
    }

    /// 消息发送句柄（克隆；M: Send 时可从后台线程投递，消息在下一帧/下一次脚本/捕获前生效）。
    #[must_use]
    pub fn sender(&self) -> MessageSender<M> {
        self.raw.sender()
    }

    /// 最近一次命令后的应用状态快照（会话内克隆；不阻塞 UI 线程）。
    #[must_use]
    pub fn state(&self) -> &S {
        &self.state
    }

    /// 会话的命令/脚本步骤日志（失败产物 report.txt 的消息/事件日志来源之一）。
    #[must_use]
    pub fn event_log(&self) -> &[String] {
        &self.log
    }

    /// 以真实窗口输入路径派发脚本（按键/点击/滚轮/指针移动/悬停/按下/释放/IME）；每步后等待运行时
    /// 空闲并记录帧数。IME 步骤是显式 no-op（handled=false；输入脚本不模拟平台 IME 事件，真实 IME 走
    /// 适配层 `EntityInputHandler`）；实际事件派发与既有 run_input_script 共用同一真实路径。
    ///
    /// # Errors
    ///
    /// 按键语法无效、等待空闲超时或运行时/绘制失败时返回 UiError。
    pub fn run_script(&mut self, script: &InputScript) -> Result<ViewScriptReport, UiError> {
        let (report, state) = self.raw.run_script(script)?;
        self.state = state;
        for step in &report.steps {
            self.log.push(format!(
                "{} handled={} frames={}->{}",
                step.description, step.handled, step.frames_before, step.frames_after
            ));
        }
        Ok(report)
    }

    /// 推进注入的 ManualClock 并让运行时处理到期工作（消息与 `next_deadline` 到期项）；不真实等待。
    /// 空闲且无到期工作时（`next_deadline` 为 `None` 且无消息）不产生帧。
    ///
    /// # Errors
    ///
    /// 运行时/绘制失败或等待空闲超时时返回 UiError。
    pub fn advance_clock(&mut self, by: Duration) -> Result<(), UiError> {
        let state = self.raw.advance_clock(by)?;
        self.state = state;
        self.log.push(format!("advance_clock:{}ms", by.as_millis()));
        Ok(())
    }

    /// 捕获当前帧图像、元素几何与语义快照；先等待已排队消息/帧稳定，不修改应用状态（除非有待处理消息）。
    /// `capture().semantics` 是运行时上一帧构建的确定性语义树快照（含 Text/Heading、Pressable、
    /// FocusScope 组、SplitPane 分隔条、bounds、焦点/模态/inert 与语义动作）。
    ///
    /// # Errors
    ///
    /// 等待空闲超时、截图失败、几何/文本测量失败或运行时报错时返回 UiError。
    pub fn capture(&mut self) -> Result<ViewCapture, UiError> {
        let (capture, state) = self.raw.capture()?;
        self.state = state;
        self.log.push("capture".to_owned());
        Ok(capture)
    }

    /// 在 UI 线程派发一条语义动作请求（与真实窗口 AccessKit/UIA 动作同一个入口：
    /// `RuntimeCore::dispatch_semantic_action` → 语义树校验 → 与指针/键盘相同的命令路径）。
    /// 返回 `Handled`（激活消息已入队/焦点已变化，并已等待下一帧稳定）或 `Rejected`（不可达/inert/
    /// 禁用/未声明动作/非法值/当前未支持的命令，例如滑块数值/步进），随后更新 `state()`；下一次 `capture().semantics` 反映
    /// 新的语义快照。请求目标使用语义 `NodeId`（见 `Snapshot::nodes()`）。
    ///
    /// # Errors
    ///
    /// 会话 UI 线程已退出、等待空闲超时或运行时/绘制失败时返回 `UiError`。
    pub fn dispatch_action(&mut self, request: &ActionRequest) -> Result<ActionOutcome, UiError> {
        let (outcome, state) = self.raw.dispatch_action(request)?;
        self.state = state;
        self.log.push(format!(
            "dispatch_action:{}@{}",
            request.action.as_str(),
            request.target.as_str()
        ));
        Ok(outcome)
    }
}
