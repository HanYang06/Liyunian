//! overlays 模块单元测试：公开 builder/节点诊断、回调映射与闭集稳定名。

use std::time::Duration;

#[allow(clippy::wildcard_imports)]
use super::*;
use crate::box_model::Box;
use crate::element::{Element, ElementNode};
use crate::semantics::Live;

/// 测试消息类型：回调映射到可比较的消息值。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    /// on_open_change 消息。
    Open(bool),
    /// on_dismiss 消息。
    Dismiss(DismissReason),
    /// Toast 移除消息。
    Removed(ToastId, ToastEndReason),
}

#[test]
fn popup_node_keeps_children_callbacks_and_diagnostic() {
    let missing: Element<Msg> = Popup::new(Box::new()).into();
    assert_eq!(
        missing.validate().expect_err("缺内容应校验失败").message(),
        "Popup 缺少内容"
    );
    let node = missing
        .node()
        .as_any()
        .downcast_ref::<PopupNode<Msg>>()
        .expect("Popup 节点");
    assert_eq!(node.kind(), "popup");
    assert_eq!(node.children().len(), 1);
    assert!(node.content().is_none());
    assert_eq!(node.open_message(), None);
    assert_eq!(node.dismiss_message(DismissReason::Escape), None);
    assert!(!node.open);
    assert_eq!(node.placement, OverlayPlacement::default());
    assert!(node.dismiss_on_outside_press);
    assert!(!node.focus_content);

    let element: Element<Msg> = Popup::new(Box::new())
        .content(Box::new())
        .open(true)
        .placement(OverlayPlacement::new(OverlaySide::Right, OverlayAlign::End))
        .dismiss_on_outside_press(false)
        .focus_content(true)
        .on_open_change(Msg::Open)
        .into();
    assert!(element.validate().is_ok());
    let node = element
        .node()
        .as_any()
        .downcast_ref::<PopupNode<Msg>>()
        .expect("Popup 节点");
    assert_eq!(node.kind(), "popup");
    assert_eq!(node.children().len(), 2);
    assert!(node.content().is_some());
    assert!(node.trigger().validate().is_ok());
    assert!(node.open);
    assert_eq!(node.placement.side(), OverlaySide::Right);
    assert_eq!(node.placement.align(), OverlayAlign::End);
    assert!(!node.dismiss_on_outside_press);
    assert!(node.focus_content);
    assert_eq!(node.open_message(), Some(Msg::Open(true)));
    // 只设 on_open_change：关闭请求走 on_open_change(false)。
    assert_eq!(
        node.dismiss_message(DismissReason::OutsidePress),
        Some(Msg::Open(false))
    );
}

#[test]
fn popup_on_dismiss_takes_precedence_over_on_open_change_false() {
    let element: Element<Msg> = Popup::new(Box::new())
        .content(Box::new())
        .on_open_change(Msg::Open)
        .on_dismiss(Msg::Dismiss)
        .into();
    let node = element
        .node()
        .as_any()
        .downcast_ref::<PopupNode<Msg>>()
        .expect("Popup 节点");
    assert_eq!(node.open_message(), Some(Msg::Open(true)));
    assert_eq!(
        node.dismiss_message(DismissReason::Escape),
        Some(Msg::Dismiss(DismissReason::Escape))
    );
    assert_eq!(
        node.dismiss_message(DismissReason::TriggerActivated),
        Some(Msg::Dismiss(DismissReason::TriggerActivated))
    );
}

#[test]
fn modal_node_validates_title_and_maps_callbacks() {
    let blank: Element<Msg> = Modal::new("   ", Box::new()).into();
    assert_eq!(
        blank.validate().expect_err("空标题应校验失败").message(),
        "Modal 标题不能为空（可访问名称来源）"
    );
    let element: Element<Msg> = Modal::new("删除文件？", Box::new())
        .description("不可恢复")
        .open(true)
        .show_close_button(true)
        .dismiss_on_escape(false)
        .dismiss_on_outside_press(false)
        .on_open_change(Msg::Open)
        .on_dismiss(Msg::Dismiss)
        .into();
    assert!(element.validate().is_ok());
    let node = element
        .node()
        .as_any()
        .downcast_ref::<ModalNode<Msg>>()
        .expect("Modal 节点");
    assert_eq!(node.kind(), "modal");
    assert_eq!(node.children().len(), 1);
    assert_eq!(node.content().validate(), Ok(()));
    assert_eq!(node.title, "删除文件？");
    assert_eq!(node.description.as_deref(), Some("不可恢复"));
    assert!(node.open);
    assert!(node.show_close_button);
    assert!(!node.dismiss_on_escape);
    assert!(!node.dismiss_on_outside_press);
    assert_eq!(node.open_message(), Some(Msg::Open(true)));
    assert_eq!(
        node.dismiss_message(DismissReason::CloseButton),
        Some(Msg::Dismiss(DismissReason::CloseButton))
    );
}

#[test]
fn modal_without_on_dismiss_falls_back_to_open_change_false() {
    let element: Element<Msg> = Modal::new("标题", Box::new())
        .on_open_change(Msg::Open)
        .into();
    let node = element
        .node()
        .as_any()
        .downcast_ref::<ModalNode<Msg>>()
        .expect("Modal 节点");
    assert_eq!(
        node.dismiss_message(DismissReason::Escape),
        Some(Msg::Open(false))
    );
    assert_eq!(node.open_message(), Some(Msg::Open(true)));
}

#[test]
fn tooltip_node_keeps_trigger_and_text_with_diagnostic() {
    let blank: Element<Msg> = Tooltip::new(Box::new(), "  ").into();
    assert_eq!(
        blank.validate().expect_err("空文本应校验失败").message(),
        "Tooltip 提示文本不能为空"
    );
    let element: Element<Msg> = Tooltip::new(Box::new(), "复制链接").into();
    assert!(element.validate().is_ok());
    let node = element
        .node()
        .as_any()
        .downcast_ref::<TooltipNode<Msg>>()
        .expect("Tooltip 节点");
    assert_eq!(node.kind(), "tooltip");
    assert_eq!(node.children().len(), 1);
    assert_eq!(node.trigger().validate(), Ok(()));
    assert_eq!(node.text, "复制链接");
}

#[test]
fn toast_host_node_maps_removal_and_shares_state() {
    let state: ToastHostState<Msg> = ToastHostState::new();
    let handle = state.clone();
    let element: Element<Msg> = ToastHost::new(state).on_remove(Msg::Removed).into();
    assert!(element.validate().is_ok());
    let node = element
        .node()
        .as_any()
        .downcast_ref::<ToastHostNode<Msg>>()
        .expect("ToastHost 节点");
    assert_eq!(node.kind(), "toast-host");
    assert!(node.children().is_empty());
    handle.push(ToastSpec::info("已保存"));
    let mut host = ToastHostModel::new(node.state().clone(), ToastHostConfig::default());
    let events = host.tick(Duration::ZERO);
    match events.as_slice() {
        [
            ToastHostEvent::Announce {
                id,
                tone,
                live,
                message,
            },
        ] => {
            assert_eq!(id.value(), 1);
            assert_eq!(*tone, ToastTone::Info);
            assert_eq!(*live, Live::Polite);
            assert_eq!(message, "已保存");
            assert_eq!(
                node.on_remove_message(*id, ToastEndReason::Timeout),
                Some(Msg::Removed(*id, ToastEndReason::Timeout))
            );
        }
        other => panic!("unexpected events: {other:?}"),
    }
    let plain: Element<Msg> = ToastHost::new(ToastHostState::new()).into();
    let plain_node = plain
        .node()
        .as_any()
        .downcast_ref::<ToastHostNode<Msg>>()
        .expect("ToastHost 节点");
    assert_eq!(
        plain_node.on_remove_message(ToastId::new(1), ToastEndReason::Dismissed),
        None
    );
}

#[test]
fn toast_tone_maps_live_region_and_spec_keeps_content() {
    assert_eq!(ToastTone::Info.live(), Live::Polite);
    assert_eq!(ToastTone::Success.live(), Live::Polite);
    assert_eq!(ToastTone::Warning.live(), Live::Polite);
    assert_eq!(ToastTone::Danger.live(), Live::Assertive);

    let spec: ToastSpec<Msg> = ToastSpec::warning("磁盘空间不足")
        .action("清理", Msg::Open(true))
        .dismissible(true);
    assert_eq!(spec.tone(), ToastTone::Warning);
    assert_eq!(spec.message(), "磁盘空间不足");
    assert_eq!(spec.action_label(), Some("清理"));
    assert_eq!(
        spec.action_spec().map(ToastAction::message),
        Some(&Msg::Open(true))
    );
    assert!(spec.is_dismissible());
    assert!(spec.is_interactive());
    assert!(!ToastSpec::<Msg>::info("仅信息").is_interactive());
    // 单槽位：后设覆盖先设。
    let replaced: ToastSpec<Msg> = ToastSpec::info("x")
        .action("先", Msg::Open(true))
        .action("后", Msg::Open(false));
    assert_eq!(replaced.action_label(), Some("后"));
    assert_eq!(
        replaced.action_spec().map(ToastAction::message),
        Some(&Msg::Open(false))
    );
}

#[test]
fn dismiss_reason_and_end_reason_names_are_stable() {
    assert_eq!(DismissReason::ALL.len(), 6);
    assert_eq!(DismissReason::CloseButton.as_str(), "close-button");
    assert_eq!(
        DismissReason::TriggerActivated.to_string(),
        "trigger-activated"
    );
    assert_eq!(ToastEndReason::ALL.len(), 4);
    assert_eq!(ToastEndReason::ActionTriggered.as_str(), "action-triggered");
    assert_eq!(ToastEndReason::HostCleared.to_string(), "host-cleared");
    assert_eq!(ToastId::new(7).to_string(), "toast#7");
    assert_eq!(OverlaySide::Top.opposite(), OverlaySide::Bottom);
    assert_eq!(OverlaySide::Left.opposite(), OverlaySide::Right);
    assert!(OverlaySide::Bottom.is_vertical());
    assert!(!OverlaySide::Right.is_vertical());
}
