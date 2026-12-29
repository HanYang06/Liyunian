//! 运行协议单元测试（纯 CPU，不打开窗口、不依赖 GPUI / test-support 特性）：
//! `ScrollArea` 默认值与节点访问器、视口/内容测量与无界轴诊断、`ScrollGeometry` 与滚动条 overlay
//! 命中/裁剪、偏移收敛、嵌套滚动链、滚轮与键盘输入、滚动条按下/拖动/按页/释放/锁定、
//! `on_scroll` 节流与最终值、字体行高步长、滚动条淡出 deadline、虚拟化实现/回收/定位/语义与
//! 共享 `ScrollState`。

#![allow(clippy::float_cmp, clippy::too_many_lines)]

#[allow(clippy::wildcard_imports)]
use super::*;
use crate::box_model::{Box as LayoutBox, Constraints, FillWeight, MeasureResult, SizeRule};
use crate::element::Element;
use crate::focus;
use crate::geometry::{Point, Rect, Size};
use crate::motion::{ReducedMotion, StandardTransition, TransitionTokens};
use crate::scroll::{
    FixedItemKind, ScrollAlign, ScrollArea, ScrollAxis, ScrollBarOrientation, ScrollBarPart,
    ScrollBarPressOutcome, ScrollBarVisibility, ScrollCommand, ScrollKey, ScrollNode,
    ScrollRequestStatus, ScrollState, VirtualItemHeight, VirtualListState,
};
use crate::scroll_wiring::test_support::{approx, ms, theme};
use crate::theme::Theme;
use crate::tokens;
use crate::typography::{TextRole, TextTone, resolve_text_style};

/// 确定父约束：宽 `width`、高 `height` 的有限可用空间。
fn fixed(width: f64, height: f64) -> Constraints {
    Constraints {
        min_width: 0.0,
        max_width: width,
        min_height: 0.0,
        max_height: height,
        available_width: width,
        available_height: height,
    }
}

/// 父轴无确定可用空间（两轴都无界）的约束。
fn unbounded() -> Constraints {
    Constraints {
        min_width: 0.0,
        max_width: f64::INFINITY,
        min_height: 0.0,
        max_height: f64::INFINITY,
        available_width: f64::INFINITY,
        available_height: f64::INFINITY,
    }
}

/// 测试用内容测量：内置支持 Box 与嵌套 ScrollArea（其它节点按空测量回退；真实运行时必须提供
/// 元素测量，这里的回退只服务叶子/夹具）。
fn measure(element: &Element<()>, theme: &Theme, constraints: Constraints) -> MeasureResult {
    measure_scroll_content(element, theme, constraints).unwrap_or_else(empty_measure)
}

/// 用内置内容测量回调测量一个 `ScrollNode`。
fn measure_area(node: &ScrollNode<()>, theme: &Theme, constraints: Constraints) -> ScrollMeasure {
    let mut callback = |element: &Element<()>, inner: Constraints| measure(element, theme, inner);
    measure_scroll_area(node, theme, constraints, &mut callback)
}

/// 纵向滚动状态：视口 `viewport`、内容 `content`（dp）。
fn vertical_state(viewport: Size, content: Size) -> ScrollState {
    let state = ScrollState::new();
    state.set_axis(ScrollAxis::Vertical);
    state.set_metrics(viewport, content);
    state
}

/// 横向滚动状态：视口 `viewport`、内容 `content`（dp）。
fn horizontal_state(viewport: Size, content: Size) -> ScrollState {
    let state = ScrollState::new();
    state.set_axis(ScrollAxis::Horizontal);
    state.set_metrics(viewport, content);
    state
}

/// 固定高度（`SPACE_4` = 12dp）的 100 项虚拟列表夹具（视口 300×60，overscan 2）。
fn list_fixture(theme: &Theme) -> VirtualListState<u32> {
    let list: VirtualListState<u32> = VirtualListState::new();
    list.set_item_height(VirtualItemHeight::fixed(tokens::SPACE_4), theme);
    assert_eq!(list.set_keys(0..100), Ok(()));
    list.set_overscan(2);
    list.set_viewport(Size::new(300.0, 60.0));
    list
}

mod geometry;
mod input;
mod measure;
mod notify;
