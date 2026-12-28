//! 浮层内容语义/UIA 映射真实窗口测试（`ViewSession`）：Popup/Menu 内容节点与 bounds、Modal Dialog 模态与
//! 背景 inert/隐藏、`Dismiss` 经浮层宿主关闭、Tooltip 触发者 description（不进焦点顺序）、Toast 公告 live
//! region 与 Toast 动作/关闭按钮的语义动作派发。
//!
//! 依赖运行时浮层内容子树（overlays-content）与语义挂接：`ViewCapture.semantics` 为按本帧浮层可见性、
//! 宿主矩形与内容 laid 树合成的确定性快照；真实 UIA 读回/Narrator 人工门禁仍为人工验收（见 README §20 与
//! docs/notes/2026-12-27/2026-12-27-uia-overlay.md）。

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::cell::RefCell;
use std::sync::Arc;

use gelv_theme::ThemeProfile;
use gelv_ui::box_model::FillWeight;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::overlays::{ToastEndReason, ToastHostState, ToastId, ToastSpec};
use gelv_ui::semantics::{
    Action, ActionOutcome, ActionRequest, NodeId, NodeSnapshot, Role, Snapshot,
};
use gelv_ui::testing::{self, ViewCapture, ViewSession};
use gelv_ui::{
    Box, DismissReason, Element, FocusScope, HStack, ManualClock, MessageSender, Modal,
    OverlayAlign, OverlayPlacement, OverlaySide, Popup, Pressable, SizeRule, Theme, ToastHost,
    Tooltip, UiScale, VStack, tokens,
};

thread_local! {
    static TOAST: RefCell<Option<ToastHostState<Msg>>> = const { RefCell::new(None) };
}

fn toast_state() -> ToastHostState<Msg> {
    TOAST.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(ToastHostState::new)
            .clone()
    })
}

fn theme() -> Theme {
    testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

#[derive(Clone, Default)]
struct State {
    popup_open: bool,
    modal_open: bool,
    log: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    OpenPopup(bool),
    PopupDismiss(DismissReason),
    OpenModal(bool),
    ModalDismiss(DismissReason),
    Press(&'static str),
    PushToast(&'static str),
    Tick,
    ToastAction,
    ToastRemoved(ToastId, ToastEndReason),
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::OpenPopup(open) => state.popup_open = open,
        Msg::PopupDismiss(reason) => {
            state.popup_open = false;
            state.log.push(format!("popup-dismiss:{reason}"));
        }
        Msg::OpenModal(open) => state.modal_open = open,
        Msg::ModalDismiss(reason) => {
            state.modal_open = false;
            state.log.push(format!("modal-dismiss:{reason}"));
        }
        Msg::Press(label) => state.log.push(format!("press:{label}")),
        Msg::PushToast(kind) => {
            let toast = toast_state();
            if kind == "danger" {
                toast.push(ToastSpec::<Msg>::danger("保存失败"));
            } else {
                toast.push(
                    ToastSpec::<Msg>::info("已保存")
                        .action("撤销", Msg::ToastAction)
                        .dismissible(true),
                );
            }
        }
        Msg::Tick => {}
        Msg::ToastAction => state.log.push("toast-action".to_owned()),
        Msg::ToastRemoved(id, reason) => {
            state
                .log
                .push(format!("toast-removed:{}:{reason}", id.value()));
        }
    }
}

fn button(label: &str, id: &str, message: Msg) -> Element<Msg> {
    Element::from(
        Pressable::new(|_| {
            Element::from(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_9))
                    .height(SizeRule::fixed(tokens::SPACE_7))
                    .background(tokens::BG_SURFACE),
            )
        })
        .role(Role::Button)
        .name(label)
        .semantic_id(id)
        .on_press(message),
    )
}

/// 根 HStack（填满视口）：子 0 画布背景、子 1 垫盒、子 2 Popup（键 root/2）、子 3 尾按钮、
/// 子 4 Modal（键 root/4）、子 5 Tooltip（键 root/5）、子 6 ToastHost（键 root/6）。
fn view(state: &State) -> Element<Msg> {
    let background = Box::new()
        .out_of_flow(tokens::SPACE_0, tokens::SPACE_0)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .background(tokens::BG_CANVAS);
    let spacer = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_5))
        .height(SizeRule::fixed(tokens::SPACE_7));
    let popup_trigger = button("打开弹层", "open-popup", Msg::OpenPopup(true));
    let popup_menu = VStack::new()
        .gap(tokens::SPACE_2)
        .child(button("弹层甲", "popup-a", Msg::Press("popup-a")))
        .child(button("弹层乙", "popup-b", Msg::Press("popup-b")));
    let menu = Element::from(
        FocusScope::new(popup_menu)
            .role(Role::Menu)
            .name("操作菜单")
            .semantic_id("menu"),
    );
    let popup = Popup::<Msg>::new(popup_trigger)
        .open(state.popup_open)
        .content(menu)
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::Start,
        ))
        .dismiss_on_outside_press(true)
        .focus_content(true)
        .on_open_change(Msg::OpenPopup)
        .on_dismiss(Msg::PopupDismiss);
    let tail = button("尾按钮", "tail", Msg::Press("tail"));
    let modal = Modal::<Msg>::new(
        "删除文件？",
        VStack::new().gap(tokens::SPACE_2).child(button(
            "确认",
            "modal-ok",
            Msg::Press("modal-ok"),
        )),
    )
    .description("不可恢复")
    .open(state.modal_open)
    .dismiss_on_escape(true)
    .dismiss_on_outside_press(false)
    .on_open_change(Msg::OpenModal)
    .on_dismiss(Msg::ModalDismiss);
    let tooltip = Tooltip::<Msg>::new(button("帮助", "help-trigger", Msg::Tick), "显示帮助");
    let toast_host = ToastHost::new(toast_state()).on_remove(Msg::ToastRemoved);
    Element::from(
        HStack::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(background)
            .child(spacer)
            .child(popup)
            .child(tail)
            .child(modal)
            .child(tooltip)
            .child(toast_host),
    )
}

fn action(node: &str, kind: Action) -> ActionRequest {
    ActionRequest::new(NodeId::new(node), kind)
}

fn node<'a>(snapshot: &'a Snapshot, id: &str) -> &'a NodeSnapshot {
    snapshot.node(id).unwrap_or_else(|| {
        panic!(
            "语义快照缺少节点 {id}（现有：{:?}）",
            snapshot
                .nodes()
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>()
        )
    })
}

fn by_name<'a>(snapshot: &'a Snapshot, name: &str) -> &'a NodeSnapshot {
    snapshot
        .nodes()
        .iter()
        .find(|node| node.name.as_deref() == Some(name))
        .unwrap_or_else(|| {
            panic!(
                "语义快照缺少名称 `{name}`（现有：{:?}）",
                snapshot
                    .nodes()
                    .iter()
                    .map(|node| (node.id.as_str(), node.name.as_deref()))
                    .collect::<Vec<_>>()
            )
        })
}

fn overlay_rect(capture: &ViewCapture, path: &str) -> Option<gelv_ui::geometry::Rect> {
    capture
        .geometry
        .overlays()
        .iter()
        .find(|overlay| overlay.path == path)
        .map(|overlay| overlay.rect)
}

fn assert_bounds_near(actual: Option<gelv_ui::semantics::PixelBounds>, x: f64, y: f64, what: &str) {
    let bounds = actual.unwrap_or_else(|| panic!("{what} 应有 bounds"));
    assert!(
        (bounds.x - x).abs() < 0.6 && (bounds.y - y).abs() < 0.6,
        "{what} bounds 原点应为 ({x}, {y})，实际 ({}, {})",
        bounds.x,
        bounds.y
    );
    assert!(
        bounds.width > 0.0 && bounds.height > 0.0,
        "{what} bounds 面积应为正"
    );
}

#[test]
fn uia_overlay_semantics_visibility_modal_tooltip_announcements_and_toast_buttons() {
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        theme(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        State::default(),
        view,
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");

    // ===== 1) 关闭的浮层不进语义树；Tooltip 文本只作触发者 description =====\n
    let initial = session.capture().expect("初始捕获");
    let snapshot = initial.semantics.clone().expect("语义快照");
    let open_popup = node(&snapshot, "window/open-popup");
    assert_eq!(open_popup.role, Role::Button);
    assert_eq!(open_popup.name.as_deref(), Some("打开弹层"));
    assert!(open_popup.bounds.is_some(), "弹层触发者 bounds 取基础树");
    let help = node(&snapshot, "window/help-trigger");
    assert_eq!(help.name.as_deref(), Some("帮助"));
    assert_eq!(
        help.description.as_deref(),
        Some("显示帮助"),
        "Tooltip 文本附着为触发者 description"
    );
    assert!(
        !snapshot
            .nodes()
            .iter()
            .any(|node| node.name.as_deref() == Some("显示帮助")),
        "Tooltip 不产生独立语义节点、不进焦点顺序"
    );
    for hidden in [
        "window/popup-a",
        "window/popup-b",
        "window/modal-ok",
        "window/menu",
    ] {
        assert!(
            snapshot.node(hidden).is_none(),
            "{hidden} 关闭时不应进入语义树"
        );
    }
    assert!(
        !snapshot
            .nodes()
            .iter()
            .any(|node| node.role == Role::Dialog),
        "关闭的 Modal 不产生 Dialog 节点"
    );

    // ===== 2) 打开 Popup（非模态）：Menu/MenuItem 进树带内容局部偏移 bounds；背景仍可达且可动作 =====\n
    session.sender().send(Msg::OpenPopup(true));
    let opened = session.capture().expect("Popup 打开捕获");
    assert!(session.state().popup_open);
    let popup_rect = overlay_rect(&opened, "root/2").expect("Popup 宿主矩形");
    let snapshot = opened.semantics.clone().expect("语义快照");
    let menu = node(&snapshot, "window/menu");
    assert_eq!(menu.role, Role::Menu);
    assert_eq!(menu.name.as_deref(), Some("操作菜单"));
    assert_eq!(menu.actions, vec![Action::Focus, Action::Dismiss]);
    let first = node(&snapshot, "window/popup-a");
    assert_eq!(first.role, Role::Button);
    assert_eq!(first.name.as_deref(), Some("弹层甲"));
    // 浮层内容坐标 = 宿主浮层矩形原点 + 表面内边距 12dp + 内容 laid 局部坐标（首按钮从 (0,0) 开始）。
    assert_bounds_near(
        first.bounds,
        popup_rect.origin.x + 12.0,
        popup_rect.origin.y + 12.0,
        "弹层甲",
    );
    let second = node(&snapshot, "window/popup-b");
    assert_eq!(second.name.as_deref(), Some("弹层乙"));
    let second_bounds = second.bounds.expect("弹层乙 bounds");
    assert!(
        second_bounds.y > first.bounds.expect("弹层甲 bounds").y,
        "第二个菜单项在纵向布局上位于第一个之后"
    );
    assert!(
        node(&snapshot, "window/tail").accessible,
        "非模态 Popup 不隐藏背景"
    );
    assert!(node(&snapshot, "window/open-popup").accessible);
    // 语义 Invoke 浮层内容按钮：origin 映射回运行时 overlay 目标键并走同一 activate 入口。
    assert_eq!(
        session
            .dispatch_action(&action("window/popup-a", Action::Invoke))
            .expect("派发弹层按钮"),
        ActionOutcome::Handled
    );
    assert!(session.state().log.contains(&"press:popup-a".to_owned()));

    // ===== 3) 打开 Modal：Dialog 节点（名称/描述/模态/Dismiss）、内容 bounds、背景 inert/隐藏 =====\n
    session.sender().send(Msg::OpenModal(true));
    let modal_open = session.capture().expect("Modal 打开捕获");
    assert!(session.state().modal_open);
    let modal_rect = overlay_rect(&modal_open, "root/4").expect("Modal 宿主矩形");
    let snapshot = modal_open.semantics.clone().expect("语义快照");
    let dialog = snapshot
        .nodes()
        .iter()
        .find(|node| node.role == Role::Dialog)
        .expect("Modal Dialog 节点");
    assert_eq!(dialog.name.as_deref(), Some("删除文件？"));
    assert_eq!(dialog.description.as_deref(), Some("不可恢复"));
    assert!(dialog.states.modal);
    assert_eq!(dialog.actions, vec![Action::Dismiss]);
    assert_eq!(
        snapshot.modal().map(NodeId::as_str),
        Some(dialog.id.as_str())
    );
    assert_eq!(
        dialog.bounds,
        Some(gelv_ui::semantics::PixelBounds::new(
            modal_rect.origin.x,
            modal_rect.origin.y,
            modal_rect.size.width,
            modal_rect.size.height,
        )),
        "Dialog bounds 取宿主浮层表面矩形"
    );
    let ok = node(&snapshot, "window/modal-ok");
    assert!(ok.accessible);
    assert_bounds_near(
        ok.bounds,
        modal_rect.origin.x + 12.0,
        modal_rect.origin.y + 12.0,
        "确认",
    );
    assert_eq!(
        snapshot.focus().map(NodeId::as_str),
        Some("window/modal-ok"),
        "模态打开后焦点进入内容首个可交互项（浮层内容目标焦点映射）"
    );
    assert!(ok.states.focused);
    // 模态下：背景基础节点不可达；被模态遮挡的非模态 Popup 内容隐藏出树；后台语义动作拒绝。
    assert!(!node(&snapshot, "window/tail").accessible);
    assert!(!node(&snapshot, "window/open-popup").accessible);
    assert!(snapshot.node("window/popup-a").is_none());
    let log_before = session.state().log.clone();
    assert_eq!(
        session
            .dispatch_action(&action("window/tail", Action::Invoke))
            .expect("后台派发"),
        ActionOutcome::Rejected,
        "模态背景语义动作拒绝"
    );
    assert_eq!(session.state().log, log_before, "拒绝不产生消息");
    // Dialog Dismiss → 浮层宿主 dismiss_scope（与键盘 Esc 同一路径）→ on_dismiss 消息。
    assert_eq!(
        session
            .dispatch_action(&action(dialog.id.as_str(), Action::Dismiss))
            .expect("Dialog Dismiss"),
        ActionOutcome::Handled
    );
    let closed_modal = session.capture().expect("Modal 关闭捕获");
    assert!(!session.state().modal_open);
    assert!(
        session
            .state()
            .log
            .iter()
            .any(|line| line.starts_with("modal-dismiss:")),
        "Dismiss 产生关闭消息：{:?}",
        session.state().log
    );
    let snapshot = closed_modal.semantics.clone().expect("语义快照");
    assert!(
        !snapshot
            .nodes()
            .iter()
            .any(|node| node.role == Role::Dialog)
    );
    assert!(
        node(&snapshot, "window/tail").accessible,
        "关闭模态后背景恢复可达"
    );
    assert!(
        snapshot.node("window/popup-a").is_some(),
        "Popup 内容重新可见"
    );

    // ===== 4) 非模态 Popup 的 Menu Dismiss：沿身份路径匹配浮层宿主作用域关闭 =====\n
    assert_eq!(
        session
            .dispatch_action(&action("window/menu", Action::Dismiss))
            .expect("Menu Dismiss"),
        ActionOutcome::Handled
    );
    let closed_popup = session.capture().expect("Popup 关闭捕获");
    assert!(!session.state().popup_open);
    let snapshot = closed_popup.semantics.clone().expect("语义快照");
    assert!(snapshot.node("window/popup-a").is_none());
    assert!(snapshot.node("window/menu").is_none());
    assert!(node(&snapshot, "window/open-popup").accessible);

    // ===== 5) Toast：公告进 live region（Polite/Assertive）；动作/关闭按钮进语义树并可派发 =====\n
    session.sender().send(Msg::PushToast("info"));
    let info_toast = session.capture().expect("Info Toast 捕获");
    let snapshot = info_toast.semantics.clone().expect("语义快照");
    let saved = by_name(&snapshot, "已保存");
    assert_eq!(saved.role, Role::Text);
    assert_eq!(
        saved.states.live,
        gelv_ui::semantics::Live::Polite,
        "Info Toast 公告为 Polite live region"
    );
    let undo = by_name(&snapshot, "撤销");
    assert_eq!(undo.role, Role::Button);
    assert_eq!(undo.actions, vec![Action::Invoke, Action::Focus]);
    assert!(
        undo.bounds.is_some(),
        "Toast 动作按钮 bounds 取 Toast 条目内命中矩形"
    );
    let close = by_name(&snapshot, "关闭通知");
    assert_eq!(close.role, Role::Button);
    assert_eq!(close.actions, vec![Action::Invoke, Action::Focus]);
    assert!(close.bounds.is_some(), "Toast 关闭按钮 bounds 存在");
    // 语义 Invoke Toast 动作按钮 → Toast 模型动作消息（与键盘/指针同一入口）。
    assert_eq!(
        session
            .dispatch_action(&action(undo.id.as_str(), Action::Invoke))
            .expect("Toast 动作"),
        ActionOutcome::Handled
    );
    assert!(
        session
            .state()
            .log
            .iter()
            .any(|line| line == "toast-action")
    );
    let _ = session.capture().expect("Toast 动作后捕获");
    session.sender().send(Msg::PushToast("danger"));
    let danger_toast = session.capture().expect("Danger Toast 捕获");
    let snapshot = danger_toast.semantics.clone().expect("语义快照");
    let failed = by_name(&snapshot, "保存失败");
    assert_eq!(failed.role, Role::Text);
    assert_eq!(
        failed.states.live,
        gelv_ui::semantics::Live::Assertive,
        "Danger Toast 公告为 Assertive live region"
    );
    // 确定性：无变化两次捕获语义快照一致。
    let again = session.capture().expect("再次捕获");
    assert_eq!(
        danger_toast
            .semantics
            .as_ref()
            .map(Snapshot::to_json_string),
        again.semantics.as_ref().map(Snapshot::to_json_string),
        "语义快照必须确定性"
    );
}
