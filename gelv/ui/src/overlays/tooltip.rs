//! Tooltip 显示延迟与单触发者显示状态机 [`TooltipState`]。

use std::time::Duration;

/// Tooltip 显示延迟：hover 触发后等待 400ms 再显示（键盘焦点触发可立即显示）。
///
/// overlays.md `7 / motion.md 只规定"hover 延迟显示、键盘焦点可立即出现"，未给数值；本任务冻结 400ms 为
/// 模型缺省常量，运行时可用 [`TooltipState::with_delay`] 覆盖（例如按用户设置或平台约定）。
pub const TOOLTIP_SHOW_DELAY: Duration = Duration::from_millis(400);

/// Tooltip 显示阶段（可见性是组件瞬态，没有 open 属性与回调）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TooltipPhase {
    /// 隐藏（初始、离开/失焦/Esc/锚点丢失之后）。
    Hidden,
    /// 已进入 hover 延迟，等待到点显示。
    Pending,
    /// 可见（hover 延迟已到或键盘焦点立即显示）。
    Visible,
}

/// 单个 Tooltip 的显示/隐藏计时模型（纯状态机；时间来自调用方传入的单调时钟读数）。
///
/// 规则（overlays.md `7、kernel-components Tooltip）：hover 进入后延迟显示（[`TOOLTIP_SHOW_DELAY`] 或自定），
/// 键盘焦点触发立即显示；离开/失焦/Esc/锚点丢失立即隐藏；hover 延迟中途失焦/离开则取消；隐藏期间不自动
/// 重新显示（Esc 之后要下一次 hover/focus 进入）；焦点优先于悬停计时（延迟中途焦点进入立即显示）。
/// "同一时间最多显示一个 Tooltip"由运行时协调，本模型只管一个触发者。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TooltipState {
    /// 当前阶段。
    phase: TooltipPhase,
    /// Pending 阶段的显示截止时刻；其他阶段为 None。
    deadline: Option<Duration>,
    /// 显示延迟（hover 延迟；默认 [`TOOLTIP_SHOW_DELAY`]）。
    delay: Duration,
}

impl TooltipState {
    /// 新建隐藏的 Tooltip 状态（缺省延迟 [`TOOLTIP_SHOW_DELAY`]）。
    #[must_use]
    pub fn new() -> Self {
        Self {
            phase: TooltipPhase::Hidden,
            deadline: None,
            delay: TOOLTIP_SHOW_DELAY,
        }
    }

    /// 新建并指定显示延迟。
    #[must_use]
    pub fn with_delay(delay: Duration) -> Self {
        Self {
            phase: TooltipPhase::Hidden,
            deadline: None,
            delay,
        }
    }

    /// 当前显示延迟。
    #[must_use]
    pub fn delay(&self) -> Duration {
        self.delay
    }

    /// 当前阶段。
    #[must_use]
    pub fn phase(&self) -> TooltipPhase {
        self.phase
    }

    /// 是否正在等待延迟到点。
    #[must_use]
    pub fn is_pending(&self) -> bool {
        self.phase == TooltipPhase::Pending
    }

    /// 是否可见。
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.phase == TooltipPhase::Visible
    }

    /// 下一次需要调用 [`TooltipState::tick`] 的时刻（Pending 的显示截止时刻）；否则 None。
    #[must_use]
    pub fn next_deadline(&self) -> Option<Duration> {
        self.deadline
    }

    /// 指针进入触发者：隐藏时进入 Pending 并开始延迟；Pending 时保持原截止时刻（不反复重置）；Visible 不变。
    pub fn hover_enter(&mut self, now: Duration) {
        if self.phase == TooltipPhase::Hidden {
            self.phase = TooltipPhase::Pending;
            self.deadline = Some(now.saturating_add(self.delay));
        }
    }

    /// 指针离开触发者：立即隐藏并取消延迟。
    pub fn hover_leave(&mut self) {
        self.hide();
    }

    /// 键盘焦点进入触发者：立即显示（不等延迟；若在 Pending 中途则取消延迟）。
    pub fn focus_enter(&mut self) {
        self.phase = TooltipPhase::Visible;
        self.deadline = None;
    }

    /// 键盘焦点离开触发者：立即隐藏。
    pub fn focus_leave(&mut self) {
        self.hide();
    }

    /// 按下 Esc：立即隐藏（当前 hover/focus 不会自动重新弹出，需要下一次进入事件）。
    pub fn escape(&mut self) {
        self.hide();
    }

    /// 锚点被卸载/隐藏：立即隐藏。
    pub fn anchor_lost(&mut self) {
        self.hide();
    }

    /// 推进到时刻 now：Pending 且到点则进入 Visible；返回推进后的阶段（纯状态迁移，不产生事件）。
    pub fn tick(&mut self, now: Duration) -> TooltipPhase {
        if self.phase == TooltipPhase::Pending
            && self.deadline.is_some_and(|deadline| now >= deadline)
        {
            self.phase = TooltipPhase::Visible;
            self.deadline = None;
        }
        self.phase
    }

    /// 立即回到隐藏并取消延迟。
    fn hide(&mut self) {
        self.phase = TooltipPhase::Hidden;
        self.deadline = None;
    }
}

impl Default for TooltipState {
    fn default() -> Self {
        Self::new()
    }
}
