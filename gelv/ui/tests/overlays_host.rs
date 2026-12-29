#![allow(
    clippy::doc_markdown,
    clippy::assert_is_empty,
    clippy::float_cmp,
    clippy::too_many_lines,
    clippy::items_after_statements
)]
//! 浮层宿主模型集成测试（纯 CPU）：有效排序与父链、模态/inert/输入资格、生命周期（Opening/Open/Closing/
//! 中断重开）、防误触、关闭策略与全部 DismissReason、锚点丢失/重定位、焦点联动（FocusModel + KeyDispatcher：
//! trap/initial/归还/Esc/Tab/嵌套/无 opener 回退）与 Tooltip 显示模型。

use std::time::Duration;

use gelv_ui::focus::{
    FocusCause, FocusId, FocusModel, FocusRole, FocusTarget, Key, KeyCommand, KeyDispatcher,
    KeyEnvironment, KeyEvent, KeySource, Modifiers, ScopeId,
};
use gelv_ui::geometry::{Point, Rect, Size};
use gelv_ui::overlays::{
    DismissIntent, DismissReason, LayerValues, OpenTrigger, OverlayAlign, OverlayFocusPolicy,
    OverlayHost, OverlayKey, OverlayLayer, OverlayOptions, OverlaySide, OverlayState,
    PositionResult, TOOLTIP_SHOW_DELAY, TooltipPhase, TooltipState,
};

fn key(name: &str) -> OverlayKey {
    OverlayKey::new(name)
}

fn fid(name: &str) -> FocusId {
    FocusId::new(name)
}

fn env() -> KeyEnvironment {
    KeyEnvironment::default()
}

/// 以固定矩形构造定位结果（宿主测试不重复测定位算法，只关心 rect 用于命中/外部点击判断）。
fn position_at(rect: Rect) -> PositionResult {
    PositionResult {
        rect,
        side: OverlaySide::Bottom,
        align: OverlayAlign::Start,
        flipped: false,
        shifted: false,
        max_size: Size::new(800.0, 600.0),
        visible_area: rect.size.width * rect.size.height,
    }
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect::new(x, y, width, height)
}

/// 注册一个焦点目标（可选作用域）。
fn add_target(focus: &mut FocusModel, name: &str, scope: Option<&ScopeId>, role: FocusRole) {
    let mut target = FocusTarget::new(name).role(role);
    if let Some(scope) = scope {
        target = target.scope(scope.clone());
    }
    focus.register_target(target);
}

/// 打开并展示一个条目（默认选项 + 给定定位）。
fn open_shown(
    host: &mut OverlayHost,
    focus: &mut FocusModel,
    name: &str,
    options: OverlayOptions,
    anchor: Option<Rect>,
    position: PositionResult,
    trigger: OpenTrigger,
) {
    host.open(key(name), options, anchor, position, trigger)
        .expect("打开浮层");
    assert!(host.show(&key(name), focus), "首帧展示应进入 Open");
}

#[path = "overlays_host/chain_and_lifecycle.rs"]
mod chain_and_lifecycle;
#[path = "overlays_host/dismiss_and_outside.rs"]
mod dismiss_and_outside;
#[path = "overlays_host/modal_focus.rs"]
mod modal_focus;
#[path = "overlays_host/nested_and_tooltip.rs"]
mod nested_and_tooltip;
