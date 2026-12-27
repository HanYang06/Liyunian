//! 浮层公开原语与共享类型的调用形状（pass 样例）：Popup/Modal/Tooltip/ToastHost、共享闭集、
//! OverlayHost/FocusModel 联动、ToastSpec/ToastHostState/ToastHostModel 与 TooltipState 的最小调用面。
//! 这是 M5 组件与运行时接线验收的调用形状；不打开窗口、不挂载。

use std::time::Duration;

use gelv_ui::focus::{FocusCause, FocusModel, FocusRole, FocusTarget};
use gelv_ui::geometry::{Rect, Size};
use gelv_ui::overlays::{
    DismissReason, LayerValues, OpenTrigger, OverlayAlign, OverlayHost, OverlayKey, OverlayOptions,
    OverlayPlacement, OverlaySide, PositionRequest, TOOLTIP_SHOW_DELAY, ToastEndReason, ToastHostConfig,
    ToastHostModel, ToastHostState, ToastId, ToastSpec, ToastTone, TooltipPhase, TooltipState,
};
use gelv_ui::{Box, Element, Modal, Popup, Text, ToastHost, Tooltip};

#[derive(Clone)]
enum Msg {
    Open(bool),
    Dismiss(DismissReason),
    Action,
    Removed(ToastId, ToastEndReason),
}

fn main() {
    let popup: Element<Msg> = Popup::new(Box::new())
        .open(false)
        .content(Text::body("内容"))
        .placement(OverlayPlacement::new(OverlaySide::Bottom, OverlayAlign::Start))
        .dismiss_on_outside_press(true)
        .focus_content(false)
        .on_open_change(Msg::Open)
        .on_dismiss(Msg::Dismiss)
        .into();
    popup.validate().expect("popup 合法");

    let modal: Element<Msg> = Modal::new("标题", Box::new())
        .description("说明")
        .open(true)
        .show_close_button(true)
        .dismiss_on_escape(true)
        .dismiss_on_outside_press(false)
        .on_open_change(Msg::Open)
        .on_dismiss(Msg::Dismiss)
        .into();
    modal.validate().expect("modal 合法");

    let tooltip: Element<Msg> = Tooltip::new(Box::new(), "提示").into();
    tooltip.validate().expect("tooltip 合法");

    let state: ToastHostState<Msg> = ToastHostState::new();
    let host: Element<Msg> = ToastHost::new(state.clone()).on_remove(Msg::Removed).into();
    host.validate().expect("toast host 合法");
    state.push(
        ToastSpec::info("消息")
            .action("动作", Msg::Action)
            .dismissible(true),
    );
    state.clear();

    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("trigger").role(FocusRole::Button));
    focus.register_target(FocusTarget::new("ok").role(FocusRole::Button));
    focus
        .focus(&"trigger".into(), FocusCause::Keyboard)
        .expect("聚焦");
    let placement = PositionRequest::new(
        Rect::new(0.0, 0.0, 10.0, 10.0),
        Size::new(100.0, 40.0),
        Size::new(800.0, 600.0),
    )
    .placement(OverlayPlacement::new(OverlaySide::Top, OverlayAlign::Center))
    .place();
    let mut overlays = OverlayHost::new(LayerValues::DEFAULT);
    let menu = OverlayKey::new("menu");
    overlays
        .open(
            menu.clone(),
            OverlayOptions::popover(),
            Some(Rect::new(0.0, 0.0, 10.0, 10.0)),
            placement,
            OpenTrigger::Keyboard,
        )
        .expect("打开");
    overlays.show(&menu, &mut focus);
    let intent = overlays.request_dismiss(&menu, DismissReason::Programmatic, &mut focus);
    assert!(intent.is_some());
    overlays.finish_close(&menu);

    let mut model: ToastHostModel<Msg> = ToastHostModel::new(state.clone(), ToastHostConfig::default());
    let _events = model.tick(Duration::ZERO);
    let _deadline = model.next_deadline();
    let _live = ToastTone::Danger.live();

    let mut tip = TooltipState::new();
    tip.hover_enter(Duration::ZERO);
    assert_eq!(tip.tick(TOOLTIP_SHOW_DELAY), TooltipPhase::Visible);
}
