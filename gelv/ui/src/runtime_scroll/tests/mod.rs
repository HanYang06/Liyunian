//! 运行时滚动协议单元测试（纯 CPU，不打开窗口）：链路由（指针最内层优先/键盘单容器）、滚动条
//! 按下/拖动/释放/锁定/显隐、焦点最小必要滚入（含嵌套时的外层调整）、`on_scroll` 节流与时间
//! 窗口、动画推进与帧截止时间、跨重建句柄身份、`on_scroll` 消息模板。

#![allow(clippy::float_cmp, clippy::too_many_lines)]

#[allow(clippy::wildcard_imports)]
use super::*;
use crate::box_model::{Box as LayoutBox, FillWeight, SizeRule};
use crate::element::Element;
use std::sync::Arc;

use crate::focus;
use crate::geometry::{Point, Rect, Size};
use crate::motion::{ReducedMotion, StandardTransition, TransitionTokens};
use crate::scroll::{
    ScrollArea, ScrollAxis, ScrollBarPressOutcome, ScrollBarVisibility, ScrollState,
};
use crate::scroll_wiring::test_support::{approx, ms, theme};
use crate::scroll_wiring::{ScrollBarOverlaySpec, scroll_geometry, scroll_line_step_dp};
use crate::theme::Theme;
use crate::tokens;

/// 设定轴与视口/内容的滚动状态（max 由模型计算、偏移夹取）。
fn state_for(axis: ScrollAxis, viewport: Size, content: Size) -> ScrollState {
    let state = ScrollState::new();
    state.set_axis(axis);
    state.set_metrics(viewport, content);
    state
}

/// 构造一个区域帧快照：几何按 `viewport_rect` 经 `scroll_geometry` 算出（与运行时同一路径）。
fn frame_for(
    theme: &Theme,
    state: &ScrollState,
    axis: ScrollAxis,
    visibility: ScrollBarVisibility,
    viewport_rect: Rect,
) -> ScrollAreaFrame {
    let element: Element<()> = ScrollArea::new(state.clone())
        .axis(axis)
        .scrollbar(visibility)
        .child(LayoutBox::new())
        .into();
    let node = element.as_scroll().expect("ScrollArea 产出 ScrollNode");
    // 与运行时同一路径：占位盒 `arrange` 把节点 builder 的显隐策略写回共享句柄。
    state.set_scrollbar_visibility(visibility);
    let geometry = scroll_geometry(
        node,
        viewport_rect,
        &ScrollBarOverlaySpec::from_theme(theme),
    );
    ScrollAreaFrame::new(state.clone(), geometry, visibility)
}

/// 纵向嵌套夹具：外层视口 300×300、内容 300×900（max 600）；内层视口 (20, 20, 200, 100)、
/// 内容 200×400（max 300）。`areas` 预序 [外层, 内层]；两区域滚动条 Always 显示。
fn nested_fixture(theme: &Theme) -> (ScrollState, ScrollState, Vec<ScrollAreaFrame>) {
    let outer = state_for(
        ScrollAxis::Vertical,
        Size::new(300.0, 300.0),
        Size::new(300.0, 900.0),
    );
    let inner = state_for(
        ScrollAxis::Vertical,
        Size::new(200.0, 100.0),
        Size::new(200.0, 400.0),
    );
    let areas = vec![
        frame_for(
            theme,
            &outer,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Always,
            Rect::new(0.0, 0.0, 300.0, 300.0),
        ),
        frame_for(
            theme,
            &inner,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Always,
            Rect::new(20.0, 20.0, 200.0, 100.0),
        ),
    ];
    (outer, inner, areas)
}

/// 纵向 300×100 视口、300×400 内容（max 300）的滚动状态。
fn vertical_state() -> ScrollState {
    state_for(
        ScrollAxis::Vertical,
        Size::new(300.0, 100.0),
        Size::new(300.0, 400.0),
    )
}

/// 纵向 300×100 视口（原点）、内容 300×400 的滚动区域快照。
fn vertical_frame(
    theme: &Theme,
    state: &ScrollState,
    visibility: ScrollBarVisibility,
) -> ScrollAreaFrame {
    frame_for(
        theme,
        state,
        ScrollAxis::Vertical,
        visibility,
        Rect::new(0.0, 0.0, 300.0, 100.0),
    )
}

mod input;
mod notify;
