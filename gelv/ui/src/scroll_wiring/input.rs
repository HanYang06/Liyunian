//! 滚动输入接线：滚轮增量换算与滚动链、滚动条拖动/释放、焦点键盘命令映射与键盘滚动。

use std::time::Duration;

use crate::focus;
use crate::geometry::Point;
use crate::scroll::{ScrollCommand, ScrollKey, ScrollState, scroll_by_key, scroll_chain};
use crate::theme::Theme;
use crate::typography::{TextRole, TextTone, resolve_text_style};

use super::geometry::finite_nonneg;

/// 滚动条拖动（指针已捕获，可离开轨道/窗口继续）：继续把指针位置映射到该轴偏移并夹取；拖动期间
/// 恒显示（记一次滚动条活动，`now`）；没有进行中的拖动（或锁定/轴不可滚动导致不移动）时返回 `false`。
/// 指针捕获状态由运行时/指针模型持有（`is_dragging_scrollbar` 只是滚动条模型里的拖动几何状态）。
#[must_use]
pub(crate) fn drag_scrollbar(state: &ScrollState, point: Point, now: Duration) -> bool {
    if !state.is_dragging_scrollbar() {
        return false;
    }
    state.note_scrollbar_activity(now);
    state.scrollbar_drag_to(point)
}

/// 松开滚动条拖动（释放指针捕获）；松开后记一次滚动条活动（让 `ScrollbarFade` 重新计空闲）。返回之前
/// 是否在拖动（未在拖动时不记活动）。
#[must_use]
pub(crate) fn release_scrollbar(state: &ScrollState, now: Duration) -> bool {
    let released = state.scrollbar_release();
    if released {
        state.note_scrollbar_activity(now);
    }
    released
}

/// 滚轮/触控板增量（逻辑像素）换算为 dp：`dp = logical_px / app_scale`。GPUI `ScrollEvent` 的 delta
/// 是逻辑像素（= dp × 应用缩放，见适配层输入脚本的 `dy × app_scale`）；`app_scale` 非有限或 ≤ 0 时
/// 按 1 处理，非有限分量按 0。正负约定：增量直接加到偏移上（`+y` 使内容视口向下移动、`offset.y`
/// 增大即查看更下方内容；`+x` 向右）；适配层先把平台滚轮/触控板方向归一化到这个约定。
#[must_use]
pub(crate) fn wheel_delta_dp(logical_pixels: Point, app_scale: f32) -> Point {
    let scale = if app_scale.is_finite() && app_scale > 0.0 {
        f64::from(app_scale)
    } else {
        1.0
    };
    let x = if logical_pixels.x.is_finite() {
        logical_pixels.x / scale
    } else {
        0.0
    };
    let y = if logical_pixels.y.is_finite() {
        logical_pixels.y / scale
    } else {
        0.0
    };
    Point::new(x, y)
}

/// 键盘滚动行步长（dp）：取正文字体角色的行高（`type.body.line_height`，经
/// `typography::resolve_text_style` 读取真实主题 token，不硬编码）。
#[must_use]
pub(crate) fn scroll_line_step_dp(theme: &Theme) -> f64 {
    finite_nonneg(resolve_text_style(theme, TextRole::Body, TextTone::Primary).line_height)
}

/// 滚轮/触控板输入（crate 内统一路径）：逻辑像素→dp 后交给嵌套滚动链
/// [`scroll_chain`](crate::scroll::scroll_chain)（`states[0]` 最内层先滚，到边界把剩余量传外层；
/// 横纵轴独立；锁定/不参与链的容器被跳过；不反弹；不活动轴的分量作为剩余量返回——即“按 axis：
/// 不活动轴被忽略”）。偏移实际变化的容器各记一次滚动条活动（`now` 注入时钟）。返回未消费的剩余 dp
/// （交给更外层/窗口或丢弃）。
#[must_use]
pub(crate) fn apply_wheel(
    states: &[ScrollState],
    logical_pixels: Point,
    app_scale: f32,
    now: Duration,
) -> Point {
    let delta = wheel_delta_dp(logical_pixels, app_scale);
    let before: Vec<Point> = states.iter().map(ScrollState::offset).collect();
    let leftover = scroll_chain(states, delta);
    for (state, before) in states.iter().zip(before) {
        if state.offset() != before {
            state.note_scrollbar_activity(now);
        }
    }
    leftover
}

/// `focus::ScrollCommand` → 滚动模型的 [`ScrollKey`]（方向键/PageUp/PageDown/Home/End 一一对应）。
#[must_use]
pub(crate) fn scroll_key_for_focus(command: focus::ScrollCommand) -> ScrollKey {
    match command {
        focus::ScrollCommand::LineUp => ScrollKey::ArrowUp,
        focus::ScrollCommand::LineDown => ScrollKey::ArrowDown,
        focus::ScrollCommand::LineLeft => ScrollKey::ArrowLeft,
        focus::ScrollCommand::LineRight => ScrollKey::ArrowRight,
        focus::ScrollCommand::PageUp => ScrollKey::PageUp,
        focus::ScrollCommand::PageDown => ScrollKey::PageDown,
        focus::ScrollCommand::Home => ScrollKey::Home,
        focus::ScrollCommand::End => ScrollKey::End,
    }
}

/// `focus::ScrollCommand` → 滚动模型统一命令 [`ScrollCommand`]（供 `ScrollState::apply_command`/
/// 单容器消费或运行时把焦点命令交给特定容器）。
#[must_use]
#[allow(dead_code)] // 焦点命令到统一滚动命令的映射：当前由单元测试覆盖，键盘路径经 scroll_key_for_focus。
pub(crate) fn command_for_focus(command: focus::ScrollCommand) -> ScrollCommand {
    match command {
        focus::ScrollCommand::LineUp => ScrollCommand::LineUp,
        focus::ScrollCommand::LineDown => ScrollCommand::LineDown,
        focus::ScrollCommand::LineLeft => ScrollCommand::LineLeft,
        focus::ScrollCommand::LineRight => ScrollCommand::LineRight,
        focus::ScrollCommand::PageUp => ScrollCommand::PageUp,
        focus::ScrollCommand::PageDown => ScrollCommand::PageDown,
        focus::ScrollCommand::Home => ScrollCommand::Home,
        focus::ScrollCommand::End => ScrollCommand::End,
    }
}

/// 键盘滚动输入（crate 内统一路径）：`command` 是焦点子系统交出的**未被焦点控件消费**的
/// `focus::ScrollCommand`（focus-keyboard.md §3：方向键/Home/End/PageUp/PageDown 由焦点控件优先消费，
/// 未被消费的键才沿焦点/祖先关系交给滚动）；`states` 按“最近滚动祖先 → 更外层”排列。只让第一个能
/// 真正改变偏移的容器消费（`scroll_by_key`：不一次滚两个父容器；已到边界/轴不活动/锁定/不参与链跳过）；
/// 行步长 `line_step`（[`scroll_line_step_dp`]），Page 用各容器自身视口高度，Home/End 到纵向首尾。
/// 消费的容器记一次滚动条活动（`now`）。返回消费的 `states` 下标；没有容器能消费时 `None`。
#[must_use]
pub(crate) fn apply_key_scroll(
    states: &[ScrollState],
    command: focus::ScrollCommand,
    line_step: f64,
    now: Duration,
) -> Option<usize> {
    let key = scroll_key_for_focus(command);
    let consumed = scroll_by_key(states, key, line_step);
    if let Some(state) = consumed.and_then(|index| states.get(index)) {
        state.note_scrollbar_activity(now);
    }
    consumed
}
