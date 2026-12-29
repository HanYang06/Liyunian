//! 统一输入脚本与探针会话（InputStep / InputScript / run_input_script）。

use crate::UiError;
use crate::adapter::test_support as raw;
use crate::geometry::Size;
use crate::metrics::UiScale;
use crate::theme::Theme;

/// 输入脚本的一步。
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum InputStep {
    /// 一个完整按键：先按下、再释放同一击键（`Keystroke::parse` 语法，如 `a`、`ctrl-a`、`space`）；
    /// 探针窗口只绑定了 `a`。释放阶段让 Space 激活（按钮/组合框/选项按下挂起、释放激活）可被真实窗口测试覆盖。
    Key(&'static str),
    /// 在给定 dp 坐标左键点击（先移动、按下、再释放）。
    Click {
        /// 横坐标（dp）。
        x: f64,
        /// 纵坐标（dp）。
        y: f64,
    },
    /// 在给定 dp 坐标滚动（`dy` 为 dp，负值向上）。
    Scroll {
        /// 横坐标（dp）。
        x: f64,
        /// 纵坐标（dp）。
        y: f64,
        /// 纵向滚动量（dp）。
        dy: f64,
    },
    /// 移动指针到给定 dp 坐标（真实 MouseMove；悬停由运行时指针模型处理）。
    MoveTo {
        /// 横坐标（dp）。
        x: f64,
        /// 纵坐标（dp）。
        y: f64,
    },
    /// 悬停到给定 dp 坐标（与 [`ViewSession`] 中移动指针同一真实 MouseMove 路径；可读别名）。
    Hover {
        /// 横坐标（dp）。
        x: f64,
        /// 纵坐标（dp）。
        y: f64,
    },
    /// 在给定 dp 坐标按下左键（真实 MouseDown；不抬起）。
    PointerDown {
        /// 横坐标（dp）。
        x: f64,
        /// 纵坐标（dp）。
        y: f64,
    },
    /// 在给定 dp 坐标释放左键（真实 MouseUp）。
    PointerUp {
        /// 横坐标（dp）。
        x: f64,
        /// 纵坐标（dp）。
        y: f64,
    },
    /// IME 组字更新（preedit 文本）；输入脚本不模拟平台 IME 事件，派发为显式 no-op（handled=false）；真实 IME 走适配层 `EntityInputHandler`。
    ImeSetComposition(String),
    /// IME 提交文本；输入脚本不模拟平台 IME 事件，派发为显式 no-op（handled=false）；真实 IME 走适配层 `EntityInputHandler`。
    ImeCommit(String),
    /// IME 取消组字；输入脚本不模拟平台 IME 事件，派发为显式 no-op（handled=false）；真实 IME 走适配层 `EntityInputHandler`。
    ImeCancel,
}

/// 统一输入事件脚本：一串按键、点击与滚轮步骤，交给 [`run_input_script`] 派发。
#[derive(Clone, Debug, Default)]
pub struct InputScript {
    steps: Vec<InputStep>,
}

impl InputScript {
    /// 空脚本。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 追加一个按键步骤。
    #[must_use]
    pub fn key(mut self, keystroke: &'static str) -> Self {
        self.steps.push(InputStep::Key(keystroke));
        self
    }

    /// 追加一个点击步骤（dp 坐标）。
    #[must_use]
    pub fn click(mut self, x: f64, y: f64) -> Self {
        self.steps.push(InputStep::Click { x, y });
        self
    }

    /// 追加一个滚轮步骤（dp 坐标与纵向增量）。
    #[must_use]
    pub fn scroll(mut self, x: f64, y: f64, dy: f64) -> Self {
        self.steps.push(InputStep::Scroll { x, y, dy });
        self
    }

    /// 追加一个指针移动步骤（dp 坐标）。
    #[must_use]
    pub fn move_to(mut self, x: f64, y: f64) -> Self {
        self.steps.push(InputStep::MoveTo { x, y });
        self
    }

    /// 追加一个悬停步骤（真实 MouseMove；与 [`move_to`](Self::move_to) 同路径）。
    #[must_use]
    pub fn hover(mut self, x: f64, y: f64) -> Self {
        self.steps.push(InputStep::Hover { x, y });
        self
    }

    /// 追加一个左键按下步骤（不抬起）。
    #[must_use]
    pub fn pointer_down(mut self, x: f64, y: f64) -> Self {
        self.steps.push(InputStep::PointerDown { x, y });
        self
    }

    /// 追加一个左键释放步骤。
    #[must_use]
    pub fn pointer_up(mut self, x: f64, y: f64) -> Self {
        self.steps.push(InputStep::PointerUp { x, y });
        self
    }

    /// 追加一个 IME 组字更新步骤（纯输入表示；输入脚本派发为显式 no-op）。
    #[must_use]
    pub fn ime_set_composition(mut self, text: impl Into<String>) -> Self {
        self.steps.push(InputStep::ImeSetComposition(text.into()));
        self
    }

    /// 追加一个 IME 提交步骤（纯输入表示；输入脚本派发为显式 no-op）。
    #[must_use]
    pub fn ime_commit(mut self, text: impl Into<String>) -> Self {
        self.steps.push(InputStep::ImeCommit(text.into()));
        self
    }

    /// 追加一个 IME 取消组字步骤（纯输入表示；输入脚本派发为显式 no-op）。
    #[must_use]
    pub fn ime_cancel(mut self) -> Self {
        self.steps.push(InputStep::ImeCancel);
        self
    }

    /// 已追加的步骤。
    #[must_use]
    pub fn steps(&self) -> &[InputStep] {
        &self.steps
    }
}

/// 输入脚本一步的执行结果。
#[derive(Clone, Debug)]
pub struct StepOutcome {
    /// 步骤的可读描述（如 `key:a`、`click@24.0,32.0`）。
    pub description: String,
    /// 派发到下一帧回调的毫秒数。
    pub latency_ms: f64,
    /// 事件是否被处理（按键被绑定消费，或探针记录了事件）。
    pub handled: bool,
    /// 该步在下一帧前新增的探针事件数。
    pub events_added: usize,
}

/// 输入探针会话的结果。
#[derive(Clone, Debug)]
pub struct InputReport {
    /// 进程内起点到首个 `on_next_frame` 回调的毫秒数。
    pub first_frame_ms: f64,
    /// 系统 DPI 缩放。
    pub system_scale: f32,
    /// 窗口逻辑视口。
    pub viewport_logical: Size,
    /// 探针记录的完整事件日志（key / mouse_down / mouse_up / scroll，坐标为 dp）。
    pub events: Vec<String>,
    /// 各步骤结果。
    pub steps: Vec<StepOutcome>,
    /// 连续刷新 48 帧的相邻帧回调间隔（毫秒）。
    pub frame_intervals_ms: Vec<f64>,
}

/// 在真实探针窗口上派发输入脚本，采集事件日志、每步延迟与帧节拍。
///
/// # Errors
///
/// 字体、窗口、`Keystroke::parse` 或等待帧失败时返回 [`UiError`]。
pub fn run_input_script(
    theme: Theme,
    ui_scale: UiScale,
    script: &InputScript,
) -> Result<InputReport, UiError> {
    let raw = raw::run_input_session(theme, ui_scale, script)?;
    Ok(InputReport {
        first_frame_ms: raw.first_frame_ms,
        system_scale: raw.system_scale,
        viewport_logical: raw.viewport_logical,
        events: raw.events,
        steps: raw
            .steps
            .into_iter()
            .map(|step| StepOutcome {
                description: step.description,
                latency_ms: step.latency_ms,
                handled: step.handled,
                events_added: step.events_added,
            })
            .collect(),
        frame_intervals_ms: raw.frame_intervals_ms,
    })
}
