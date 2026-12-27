#![allow(clippy::doc_markdown, clippy::float_cmp, clippy::too_many_lines)]
//! 浮层公开原语的调用形状与静态诊断（纯 CPU；只走公开 API，不访问 crate 私有节点）。

use std::time::Duration;

use gelv_ui::overlays::{
    OverlayAlign, OverlayPlacement, OverlaySide, TOOLTIP_SHOW_DELAY, ToastEndReason,
    ToastHostConfig, ToastHostEvent, ToastHostModel, ToastHostState, ToastId, ToastSpec,
    ToastStatus, ToastTone, TooltipPhase, TooltipState,
};
use gelv_ui::{Box, DismissReason, Element, Modal, Popup, Text, ToastHost, Tooltip};

/// 测试消息类型：打开/关闭请求、Toast 动作与移除通知。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    /// 打开状态请求。
    Opened(bool),
    /// 带原因关闭请求。
    Dismissed(DismissReason),
    /// Toast 移除通知（id + 原因）。
    ToastRemoved(ToastId, ToastEndReason),
    /// Toast 动作。
    Action,
}

#[test]
fn popup_converts_to_element_for_any_message_type_and_validates_content() {
    let popup: Element<Msg> = Popup::new(Box::new())
        .open(true)
        .content(Text::body("菜单内容"))
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::Start,
        ))
        .dismiss_on_outside_press(true)
        .focus_content(true)
        .on_open_change(Msg::Opened)
        .on_dismiss(Msg::Dismissed)
        .into();
    assert!(popup.validate().is_ok());

    // 缺内容：静态诊断「Popup 缺少内容」。
    let missing: Element<Msg> = Popup::new(Box::new()).into();
    assert_eq!(
        missing.validate().expect_err("缺内容").message(),
        "Popup 缺少内容"
    );

    // 内容子元素自身诊断参与前序校验。
    let child_diag: Element<Msg> = Popup::new(Box::new())
        .content(Element::diagnostic("Popup 内容诊断"))
        .into();
    assert_eq!(
        child_diag.validate().expect_err("子诊断").message(),
        "Popup 内容诊断"
    );

    // 触发器诊断也参与校验（触发者在内容之前）。
    let trigger_diag: Element<Msg> = Popup::new(Element::diagnostic("触发器诊断"))
        .content(Box::new())
        .into();
    assert_eq!(
        trigger_diag.validate().expect_err("触发器诊断").message(),
        "触发器诊断"
    );
}

#[test]
fn modal_converts_and_requires_non_blank_title() {
    let modal: Element<Msg> = Modal::new("确认删除", Text::body("不可恢复"))
        .description("删除后无法找回")
        .open(true)
        .show_close_button(true)
        .dismiss_on_escape(true)
        .dismiss_on_outside_press(false)
        .on_open_change(Msg::Opened)
        .on_dismiss(Msg::Dismissed)
        .into();
    assert!(modal.validate().is_ok());
    for blank in ["", "   ", "\t\n"] {
        let bad: Element<Msg> = Modal::new(blank, Box::new()).into();
        assert_eq!(
            bad.validate().expect_err("空标题").message(),
            "Modal 标题不能为空（可访问名称来源）"
        );
    }
    // 内容诊断优先于标题之后的检查（前序：节点自身标题先于子元素）。
    let both: Element<Msg> = Modal::new("标题", Element::diagnostic("内容诊断")).into();
    assert_eq!(both.validate().expect_err("子诊断").message(), "内容诊断");
}

#[test]
fn tooltip_converts_and_requires_non_blank_text() {
    let tip: Element<Msg> = Tooltip::new(Text::body("复制"), "复制链接").into();
    assert!(tip.validate().is_ok());
    for blank in ["", "  ", "\t"] {
        let bad: Element<Msg> = Tooltip::new(Box::new(), blank).into();
        assert_eq!(
            bad.validate().expect_err("空文本").message(),
            "Tooltip 提示文本不能为空"
        );
    }
    // Tooltip 没有 open 属性与回调：可见性是组件瞬态，由 TooltipState 驱动。
    let mut state = TooltipState::new();
    state.hover_enter(Duration::ZERO);
    assert!(state.is_pending());
    assert_eq!(state.tick(TOOLTIP_SHOW_DELAY), TooltipPhase::Visible);
    state.focus_leave();
    assert_eq!(state.phase(), TooltipPhase::Hidden);
}

#[test]
fn toast_host_converts_and_shares_push_clear_handle_through_public_api() {
    let state: ToastHostState<Msg> = ToastHostState::new();
    let page_handle = state.clone();
    let host: Element<Msg> = ToastHost::new(state).on_remove(Msg::ToastRemoved).into();
    assert!(host.validate().is_ok());

    let mut model: ToastHostModel<Msg> =
        ToastHostModel::new(page_handle.clone(), ToastHostConfig::default());
    page_handle.push(
        ToastSpec::success("已保存")
            .action("撤销", Msg::Action)
            .dismissible(true),
    );
    let events = model.tick(Duration::ZERO);
    assert_eq!(events.len(), 1);
    let info = model.toast(ToastId::new(1)).expect("toast");
    assert_eq!(info.tone, ToastTone::Success);
    assert_eq!(info.message, "已保存");
    assert_eq!(info.action_label.as_deref(), Some("撤销"));
    assert!(info.dismissible);
    assert_eq!(info.status, ToastStatus::Visible);
    assert_eq!(info.remaining, Duration::from_secs(8)); // 带动作 8s

    // 页面句柄 clear：下一次 tick 以 HostCleared 结束且不再播报。
    page_handle.clear();
    let events = model.tick(Duration::ZERO);
    assert_eq!(
        events,
        vec![ToastHostEvent::Removed {
            id: ToastId::new(1),
            reason: ToastEndReason::HostCleared,
        }]
    );
    assert_eq!(model.toast(ToastId::new(1)), None);
    assert!(model.next_deadline().is_none());
}

#[test]
fn root_reexports_cover_shared_types_and_non_exhaustive_matches_need_wildcard() {
    // 根重导出：共享闭集与公开原语可直接从 gelv_ui 根导入。
    let reason: DismissReason = DismissReason::Escape;
    let name = match reason {
        DismissReason::Escape => "esc",
        DismissReason::OutsidePress => "out",
        DismissReason::TriggerActivated => "trigger",
        DismissReason::AnchorLost => "anchor",
        DismissReason::CloseButton => "close",
        DismissReason::Programmatic => "program",
        _ => "other",
    };
    assert_eq!(name, "esc");
    let end: ToastEndReason = ToastEndReason::Timeout;
    let text = match end {
        ToastEndReason::Timeout => "t",
        ToastEndReason::Dismissed => "d",
        ToastEndReason::ActionTriggered => "a",
        ToastEndReason::HostCleared => "h",
        _ => "?",
    };
    assert_eq!(text, "t");
    assert_eq!(
        ToastTone::Danger.live(),
        gelv_ui::semantics::Live::Assertive
    );
    let placement = OverlayPlacement::new(OverlaySide::Top, OverlayAlign::End);
    assert_eq!(placement.side(), OverlaySide::Top);
    assert_eq!(placement.align(), OverlayAlign::End);
}
