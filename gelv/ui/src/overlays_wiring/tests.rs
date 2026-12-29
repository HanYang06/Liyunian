//! overlays_wiring 模块单元测试：声明收集、打开/关闭/焦点、Toast 与 Tooltip 行为。

#![allow(
    clippy::assert_is_empty,
    clippy::too_many_lines,
    clippy::redundant_closure_for_method_calls,
    clippy::doc_markdown
)] // 测试按场景集中成用例；空集合断言用 is_empty()/map 方法指针更可读。

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use crate::box_model::Box as GelvBox;
use crate::element::Element;
use crate::focus::{FocusCause, FocusId, FocusModel, FocusRole, FocusTarget, ScopeId};
use crate::geometry::{Point, Rect, Size};
use crate::layout::HStack;
use crate::motion::ReducedMotion;
use crate::overlays::{
    DismissReason, Modal, OpenTrigger, OverlayState, Popup, ToastHost, ToastSpec, ToastStatus,
    ToastTone, Tooltip, TooltipPhase,
};
use crate::semantics::Live;
use crate::theme::Theme;
use crate::time::{Clock, ManualClock};

#[allow(clippy::wildcard_imports)]
use super::*;

/// 测试消息类型。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    /// on_open_change 消息。
    Open(bool),
    /// on_dismiss 消息。
    Dismiss(DismissReason),
    /// Toast 动作消息。
    Action(&'static str),
    /// Toast 移除消息。
    Removed(ToastId, ToastEndReason),
}

/// 仓库真实主题（Light）。
fn test_theme() -> Theme {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
    let bundle = gelv_theme::ThemeBundle::from_theme_dir(dir, &adapter);
    Theme::prepare(&bundle, gelv_theme::ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

/// 新建接线与可控时钟。
fn setup(reduced: bool) -> (OverlayWiring<Msg>, Arc<ManualClock>) {
    let clock = Arc::new(ManualClock::new());
    let motion = if reduced {
        ReducedMotion::Reduced
    } else {
        ReducedMotion::Full
    };
    let wiring = OverlayWiring::new(
        &test_theme(),
        Arc::clone(&clock) as Arc<dyn Clock + Send + Sync>,
        motion,
    );
    (wiring, clock)
}

fn viewport() -> Size {
    Size::new(800.0, 600.0)
}

fn anchors(pairs: &[(&str, Rect)]) -> BTreeMap<OverlayKey, Rect> {
    pairs
        .iter()
        .map(|(key, rect)| (OverlayKey::new(*key), *rect))
        .collect()
}

fn sync(
    wiring: &mut OverlayWiring<Msg>,
    root: &Element<Msg>,
    anchors: &BTreeMap<OverlayKey, Rect>,
    focus: &mut FocusModel,
) -> Vec<Msg> {
    wiring.sync_declarations(collect_overlay_declarations(root), anchors, focus)
}

/// 对当前 open_requests 给固定内容尺寸并完成打开（Popup/Modal 200x120；Tooltip 80x24）。
/// 同步根 Popup 声明、设置焦点提示并以键盘触发打开（`focus_content(true)` 用例共用）。
fn open_root_popup(
    wiring: &mut OverlayWiring<Msg>,
    root: &Element<Msg>,
    anchor: &BTreeMap<OverlayKey, Rect>,
    focus: &mut FocusModel,
    now: Duration,
) {
    let key = OverlayKey::new("root");
    sync(wiring, root, anchor, focus);
    wiring.set_focus_hint(
        &key,
        OverlayFocusHint {
            opener: Some(FocusId::new("trigger")),
            initial: None,
        },
    );
    let position = wiring
        .position_for(&key, Size::new(200.0, 120.0), viewport())
        .expect("定位");
    assert!(wiring.complete_open(&key, position, OpenTrigger::Keyboard, focus, now));
}

fn open_pending(
    wiring: &mut OverlayWiring<Msg>,
    trigger: OpenTrigger,
    focus: &mut FocusModel,
    now: Duration,
) -> Vec<OverlayKey> {
    let keys = wiring.open_requests();
    for key in &keys {
        let size = if wiring.tooltip_text(key).is_some() {
            Size::new(80.0, 24.0)
        } else {
            Size::new(200.0, 120.0)
        };
        if let Some(position) = wiring.position_for(key, size, viewport()) {
            wiring.complete_open(key, position, trigger, focus, now);
        }
    }
    keys
}

#[test]
fn collects_declarations_from_layout_tree_and_finds_content() {
    let root: Element<Msg> = HStack::new()
        .child(
            Popup::new(GelvBox::new())
                .open(true)
                .content(GelvBox::new())
                .on_dismiss(Msg::Dismiss),
        )
        .child(
            Modal::new("标题", Popup::new(GelvBox::new()).content(GelvBox::new()))
                .on_open_change(Msg::Open),
        )
        .child(Tooltip::new(GelvBox::new(), "提示"))
        .child(ToastHost::new(ToastHostState::<Msg>::new()).on_remove(Msg::Removed))
        .into();
    let decls = collect_overlay_declarations(&root);
    let keys: Vec<String> = decls.iter().map(|d| d.key.as_str().to_owned()).collect();
    assert_eq!(
        keys,
        vec!["root/0", "root/1", "root/1/0", "root/2", "root/3"]
    );
    assert!(matches!(
        &decls[0].kind,
        OverlayKind::Popup { open: true, .. }
    ));
    assert!(matches!(
        &decls[1].kind,
        OverlayKind::Modal {
            open: false,
            dismiss_on_escape: true,
            ..
        }
    ));
    assert!(matches!(&decls[2].kind, OverlayKind::Popup { .. }));
    assert!(matches!(&decls[3].kind, OverlayKind::Tooltip { text } if text == "提示"));
    assert!(matches!(&decls[4].kind, OverlayKind::ToastHost { .. }));

    let popup_content = overlay_content(&root, &OverlayKey::new("root/0")).expect("Popup 内容");
    assert_eq!(popup_content.node().kind(), "box");
    let modal_content = overlay_content(&root, &OverlayKey::new("root/1")).expect("Modal 内容");
    assert_eq!(modal_content.node().kind(), "popup");
    assert!(overlay_content(&root, &OverlayKey::new("root/2")).is_none());
    assert!(overlay_content(&root, &OverlayKey::new("root/3")).is_none());
    assert!(overlay_content(&root, &OverlayKey::new("root/9")).is_none());
}

#[test]
fn popup_opens_after_measure_closes_by_outside_press_without_misclick() {
    let (mut wiring, clock) = setup(false);
    let mut focus = FocusModel::new();
    let root: Element<Msg> = Popup::new(GelvBox::new())
        .open(true)
        .content(GelvBox::new())
        .on_open_change(Msg::Open)
        .on_dismiss(Msg::Dismiss)
        .into();
    let key = OverlayKey::new("root");
    let anchor = anchors(&[("root", Rect::new(100.0, 100.0, 80.0, 32.0))]);
    assert!(sync(&mut wiring, &root, &anchor, &mut focus).is_empty());
    assert_eq!(wiring.host().state(&key), OverlayState::Closed);
    assert_eq!(wiring.open_requests(), vec![key.clone()]);
    let position = wiring
        .position_for(&key, Size::new(200.0, 120.0), viewport())
        .expect("Popup 定位");
    assert_eq!(position.rect, Rect::new(100.0, 136.0, 200.0, 120.0));
    // 指针打开：press 序列 5；首帧 show 后开始进场过渡。
    assert!(wiring.complete_open(
        &key,
        position,
        OpenTrigger::Pointer { press_sequence: 5 },
        &mut focus,
        Duration::ZERO
    ));
    assert_eq!(wiring.host().state(&key), OverlayState::Open);
    assert_eq!(wiring.overlay_progress(&key), 0.0);
    assert_eq!(
        wiring.overlay_offset(&key),
        Point::new(0.0, OVERLAY_OFFSET_DP)
    );
    clock.advance(Duration::from_millis(150));
    assert!(
        wiring
            .tick(Duration::from_millis(150), &mut focus)
            .is_empty()
    );
    assert_eq!(wiring.overlay_progress(&key), 1.0);
    assert_eq!(wiring.overlay_offset(&key), Point::new(0.0, 0.0));

    // 防误触：同一次 press 序列在外部不算关闭。
    let route = wiring.outside_press(
        Point::new(500.0, 500.0),
        5,
        &mut focus,
        Duration::from_millis(150),
    );
    assert!(!route.consumed && route.messages.is_empty());
    assert_eq!(wiring.host().state(&key), OverlayState::Open);

    // 新序列外部点击 → OutsidePress，只发唯一消息 on_dismiss(reason)。
    let route = wiring.outside_press(
        Point::new(500.0, 500.0),
        6,
        &mut focus,
        Duration::from_millis(150),
    );
    assert!(route.consumed);
    assert_eq!(
        route.messages,
        vec![Msg::Dismiss(DismissReason::OutsidePress)]
    );
    assert_eq!(wiring.host().state(&key), OverlayState::Closing);
    // 父层尚未更新 open 时不会自动重开。
    assert!(wiring.open_requests().is_empty());
    // 退场过渡（fast 90ms）：到点前仍 Closing，到点后移除。
    assert_eq!(wiring.next_deadline(), Some(Duration::from_millis(240)));
    clock.advance(Duration::from_millis(45));
    assert!(
        wiring
            .tick(Duration::from_millis(195), &mut focus)
            .is_empty()
    );
    assert_eq!(wiring.host().state(&key), OverlayState::Closing);
    let mid = wiring.overlay_progress(&key);
    assert!(mid > 0.0 && mid < 1.0, "退场进度应在中间：{mid}");
    clock.advance(Duration::from_millis(45));
    assert!(
        wiring
            .tick(Duration::from_millis(240), &mut focus)
            .is_empty()
    );
    assert_eq!(wiring.host().state(&key), OverlayState::Closed);

    // 父层把 open 置为 false 再置回 true：重新打开。
    let closed: Element<Msg> = Popup::new(GelvBox::new())
        .open(false)
        .content(GelvBox::new())
        .on_dismiss(Msg::Dismiss)
        .into();
    assert!(sync(&mut wiring, &closed, &anchor, &mut focus).is_empty());
    assert!(wiring.open_requests().is_empty());
    assert!(sync(&mut wiring, &root, &anchor, &mut focus).is_empty());
    assert_eq!(wiring.open_requests(), vec![key]);
}

#[test]
fn popup_fallback_open_change_false_anchor_toggle_focus_content_and_escape() {
    let (mut wiring, clock) = setup(false);
    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("trigger").role(FocusRole::Button));
    focus.register_target(
        FocusTarget::new("item")
            .scope(ScopeId::new("overlay:root"))
            .role(FocusRole::Button),
    );
    focus
        .focus(&FocusId::new("trigger"), FocusCause::Keyboard)
        .expect("聚焦触发者");
    let root: Element<Msg> = Popup::new(GelvBox::new())
        .open(true)
        .content(GelvBox::new())
        .focus_content(true)
        .on_open_change(Msg::Open)
        .into();
    let key = OverlayKey::new("root");
    let anchor = anchors(&[("root", Rect::new(100.0, 100.0, 80.0, 32.0))]);
    open_root_popup(&mut wiring, &root, &anchor, &mut focus, Duration::ZERO);
    // focus_content(true)：焦点进入内容首个可聚焦成员；非模态不建陷阱。
    assert_eq!(focus.focused(), Some(&FocusId::new("item")));
    assert_eq!(focus.snapshot().modal, None);
    // 新序列点击锚点：TriggerActivated；未设 on_dismiss → 回退 on_open_change(false)。
    let route = wiring.outside_press(
        Point::new(110.0, 110.0),
        7,
        &mut focus,
        Duration::from_millis(10),
    );
    assert!(route.consumed);
    assert_eq!(route.messages, vec![Msg::Open(false)]);
    assert_eq!(
        focus.focused(),
        Some(&FocusId::new("trigger")),
        "关闭归还触发者"
    );
    assert_eq!(wiring.host().state(&key), OverlayState::Closing);

    // 再次同步 open=false（父层已关）：不发消息；等退场结束移除。
    let closed: Element<Msg> = Popup::new(GelvBox::new())
        .open(false)
        .on_open_change(Msg::Open)
        .into();
    assert!(sync(&mut wiring, &closed, &anchor, &mut focus).is_empty());
    clock.advance(Duration::from_millis(90));
    wiring.tick(Duration::from_millis(100), &mut focus);
    assert_eq!(wiring.host().state(&key), OverlayState::Closed);

    // 重新打开 → 从焦点作用域请求关闭（Esc/Programmatic）：唯一 on_open_change(false) 并归还。
    let root2: Element<Msg> = Popup::new(GelvBox::new())
        .open(true)
        .content(GelvBox::new())
        .focus_content(true)
        .on_open_change(Msg::Open)
        .into();
    open_root_popup(
        &mut wiring,
        &root2,
        &anchor,
        &mut focus,
        Duration::from_millis(100),
    );
    assert_eq!(focus.focused(), Some(&FocusId::new("item")));
    let scope = wiring.host().scope_for(&key).expect("作用域");
    assert_eq!(scope, ScopeId::new("overlay:root"));
    let messages = wiring.dismiss_scope(
        &scope,
        DismissReason::Programmatic,
        &mut focus,
        Duration::from_millis(100),
    );
    assert_eq!(messages, vec![Msg::Open(false)]);
    assert_eq!(focus.focused(), Some(&FocusId::new("trigger")));
    assert_eq!(wiring.host().state(&key), OverlayState::Closing);
    clock.advance(Duration::from_millis(90));
    wiring.tick(Duration::from_millis(190), &mut focus);
    assert_eq!(wiring.host().state(&key), OverlayState::Closed);
}

#[test]
fn modal_centers_traps_focus_and_closes_through_scope_with_on_dismiss() {
    let (mut wiring, clock) = setup(false);
    let mut focus = FocusModel::new();
    let scope = ScopeId::new("overlay:root");
    focus.register_target(FocusTarget::new("trigger").role(FocusRole::Button));
    focus.register_target(
        FocusTarget::new("ok")
            .scope(scope.clone())
            .role(FocusRole::Button),
    );
    focus.register_target(
        FocusTarget::new("cancel")
            .scope(scope.clone())
            .role(FocusRole::Button),
    );
    focus
        .focus(&FocusId::new("trigger"), FocusCause::Keyboard)
        .expect("聚焦触发者");
    let root: Element<Msg> = Modal::new("确认", GelvBox::new())
        .open(true)
        .on_open_change(Msg::Open)
        .on_dismiss(Msg::Dismiss)
        .into();
    let key = OverlayKey::new("root");
    let empty = BTreeMap::new();
    assert!(sync(&mut wiring, &root, &empty, &mut focus).is_empty());
    wiring.set_focus_hint(
        &key,
        OverlayFocusHint {
            opener: Some(FocusId::new("trigger")),
            initial: Some(FocusId::new("ok")),
        },
    );
    assert_eq!(wiring.open_requests(), vec![key.clone()]);
    let position = wiring
        .position_for(&key, Size::new(300.0, 200.0), viewport())
        .expect("Modal 居中");
    assert_eq!(position.rect, Rect::new(250.0, 200.0, 300.0, 200.0));
    assert!(wiring.complete_open(
        &key,
        position,
        OpenTrigger::Keyboard,
        &mut focus,
        Duration::ZERO
    ));
    assert_eq!(focus.focused(), Some(&FocusId::new("ok")), "声明的初始焦点");
    let snapshot = focus.snapshot();
    assert_eq!(snapshot.modal, Some(scope.clone()));
    assert!(snapshot.inert.contains(&FocusId::new("trigger")));
    assert!(wiring.host().semantic_visible(&key));
    assert!(wiring.host().can_receive_input(&key));

    // 点在模态内容内：不是外部点击。
    let route = wiring.outside_press(
        Point::new(300.0, 300.0),
        1,
        &mut focus,
        Duration::from_millis(10),
    );
    assert!(!route.consumed && route.messages.is_empty());
    // Esc 经焦点作用域：唯一 on_dismiss(Escape) 并归还 opener。
    let messages = wiring.dismiss_scope(
        &scope,
        DismissReason::Escape,
        &mut focus,
        Duration::from_millis(10),
    );
    assert_eq!(messages, vec![Msg::Dismiss(DismissReason::Escape)]);
    assert_eq!(focus.focused(), Some(&FocusId::new("trigger")));
    assert_eq!(focus.snapshot().modal, None);
    assert_eq!(wiring.host().state(&key), OverlayState::Closing);
    clock.advance(Duration::from_millis(90));
    wiring.tick(Duration::from_millis(100), &mut focus);
    assert_eq!(wiring.host().state(&key), OverlayState::Closed);

    // 关闭策略：dismiss_on_escape(false) 与 dismiss_on_outside_press(false)。
    let closed: Element<Msg> = Modal::new("配置", GelvBox::new()).open(false).into();
    sync(&mut wiring, &closed, &empty, &mut focus);
    let locked: Element<Msg> = Modal::new("配置", GelvBox::new())
        .open(true)
        .dismiss_on_escape(false)
        .dismiss_on_outside_press(false)
        .on_open_change(Msg::Open)
        .on_dismiss(Msg::Dismiss)
        .into();
    sync(&mut wiring, &locked, &empty, &mut focus);
    wiring.set_focus_hint(
        &key,
        OverlayFocusHint {
            opener: Some(FocusId::new("trigger")),
            initial: None,
        },
    );
    assert_eq!(wiring.open_requests(), vec![key.clone()]);
    let position = wiring
        .position_for(&key, Size::new(300.0, 200.0), viewport())
        .expect("居中");
    assert!(wiring.complete_open(
        &key,
        position,
        OpenTrigger::Keyboard,
        &mut focus,
        Duration::from_millis(200)
    ));
    let messages = wiring.dismiss_scope(
        &scope,
        DismissReason::Escape,
        &mut focus,
        Duration::from_millis(200),
    );
    assert!(messages.is_empty(), "Esc 禁用时不关闭");
    assert_eq!(wiring.host().state(&key), OverlayState::Open);
    let route = wiring.outside_press(
        Point::new(500.0, 500.0),
        2,
        &mut focus,
        Duration::from_millis(200),
    );
    assert!(
        !route.consumed && route.messages.is_empty(),
        "遮罩点击禁用时不关闭"
    );
    assert_eq!(wiring.host().state(&key), OverlayState::Open);
    // 关闭按钮（Dialog 外壳按钮触发 CloseButton）：经作用域请求，唯一 on_dismiss(CloseButton)。
    let messages = wiring.dismiss_scope(
        &scope,
        DismissReason::CloseButton,
        &mut focus,
        Duration::from_millis(200),
    );
    assert_eq!(messages, vec![Msg::Dismiss(DismissReason::CloseButton)]);
}

#[test]
fn removed_declaration_closes_with_anchor_lost_message_and_cleans_slots() {
    let (mut wiring, _clock) = setup(false);
    let mut focus = FocusModel::new();
    let root: Element<Msg> = Popup::new(GelvBox::new())
        .open(true)
        .content(GelvBox::new())
        .on_dismiss(Msg::Dismiss)
        .into();
    let key = OverlayKey::new("root");
    let anchor = anchors(&[("root", Rect::new(100.0, 100.0, 80.0, 32.0))]);
    sync(&mut wiring, &root, &anchor, &mut focus);
    open_pending(
        &mut wiring,
        OpenTrigger::Programmatic,
        &mut focus,
        Duration::ZERO,
    );
    assert_eq!(wiring.host().state(&key), OverlayState::Open);
    // 节点卸载（声明消失）：内容不可绘制 → AnchorLost 消息 + 立即移除。
    let empty: Element<Msg> = GelvBox::new().into();
    let messages = sync(&mut wiring, &empty, &anchor, &mut focus);
    assert_eq!(messages, vec![Msg::Dismiss(DismissReason::AnchorLost)]);
    assert_eq!(wiring.host().state(&key), OverlayState::Closed);
    assert!(wiring.open_requests().is_empty());
    assert_eq!(wiring.overlay_progress(&key), 1.0);
    assert!(wiring.next_deadline().is_none());
}

#[test]
fn toast_host_messages_announcements_region_and_actions() {
    let (mut wiring, clock) = setup(false);
    let mut focus = FocusModel::new();
    let state: ToastHostState<Msg> = ToastHostState::new();
    let root: Element<Msg> = HStack::new()
        .child(ToastHost::new(state.clone()).on_remove(Msg::Removed))
        .into();
    let empty = BTreeMap::new();
    assert!(sync(&mut wiring, &root, &empty, &mut focus).is_empty());
    assert!(wiring.toast_model().is_some());
    wiring.ensure_toast_region(viewport(), &mut focus);
    let region = toast_region_key();
    assert_eq!(wiring.host().state(&region), OverlayState::Open);
    assert!(!wiring.host().can_receive_input(&region));

    state.push(ToastSpec::info("已保存").action("撤销", Msg::Action("undo")));
    let messages = wiring.tick(Duration::ZERO, &mut focus);
    assert!(messages.is_empty());
    assert_eq!(
        wiring.take_announcements(),
        vec![ToastAnnouncement {
            id: ToastId::new(1),
            tone: ToastTone::Info,
            live: Live::Polite,
            message: "已保存".to_owned(),
        }]
    );
    let info = wiring.toast_info(ToastId::new(1)).expect("toast 1");
    assert_eq!(info.status, ToastStatus::Visible);
    assert_eq!(info.remaining, Duration::from_secs(8));
    assert_eq!(wiring.toast_progress(ToastId::new(1)), 0.0);
    clock.advance(Duration::from_millis(150));
    wiring.tick(Duration::from_millis(150), &mut focus);
    assert_eq!(wiring.toast_progress(ToastId::new(1)), 1.0);

    // 堆叠布局与宿主项镜像：可交互 Toast 条目接收指针。
    let mut sizes = BTreeMap::new();
    sizes.insert(ToastId::new(1), Size::new(200.0, 60.0));
    let rects = wiring.layout_toasts(&sizes, viewport());
    assert_eq!(
        rects,
        vec![(ToastId::new(1), Rect::new(584.0, 524.0, 200.0, 60.0))]
    );
    wiring.sync_toast_items(&rects, &mut focus);
    let item = toast_item_key(ToastId::new(1));
    assert_eq!(wiring.host().state(&item), OverlayState::Open);
    assert!(wiring.host().can_receive_input(&item));
    assert_eq!(
        wiring.host().pointer_target(Point::new(600.0, 550.0)),
        Some(item.clone())
    );
    assert_eq!(
        wiring.host().chain(&item),
        vec![item.clone(), region.clone()]
    );

    // 动作：只发一次动作消息；按 ActionTriggered 结束（退场 90ms 后 on_remove）。
    let messages = wiring.activate_toast_action(ToastId::new(1), Duration::from_millis(150));
    assert_eq!(messages, vec![Msg::Action("undo")]);
    assert_eq!(
        wiring.toast_info(ToastId::new(1)).map(|i| i.status),
        Some(ToastStatus::Closing)
    );
    assert!(
        wiring
            .activate_toast_action(ToastId::new(1), Duration::from_millis(150))
            .is_empty()
    );
    wiring.sync_toast_items(&[], &mut focus);
    assert_eq!(wiring.host().state(&item), OverlayState::Closed);
    clock.advance(Duration::from_millis(90));
    let messages = wiring.tick(Duration::from_millis(240), &mut focus);
    assert_eq!(
        messages,
        vec![Msg::Removed(
            ToastId::new(1),
            ToastEndReason::ActionTriggered
        )]
    );
    assert!(wiring.toast_info(ToastId::new(1)).is_none());

    // 关闭按钮：Dismissed（不触发动作）。
    state.push(ToastSpec::info("可关闭").dismissible(true));
    wiring.tick(Duration::from_millis(240), &mut focus);
    assert_eq!(
        wiring.toast_info(ToastId::new(2)).map(|i| i.status),
        Some(ToastStatus::Visible)
    );
    let messages = wiring.dismiss_toast(ToastId::new(2), Duration::from_millis(240));
    assert!(messages.is_empty());
    clock.advance(Duration::from_millis(90));
    let messages = wiring.tick(Duration::from_millis(330), &mut focus);
    assert_eq!(
        messages,
        vec![Msg::Removed(ToastId::new(2), ToastEndReason::Dismissed)]
    );
    assert!(wiring.toast_info(ToastId::new(2)).is_none());
}

#[test]
fn modal_defers_interactive_toasts_and_info_stays_visible() {
    let (mut wiring, _clock) = setup(false);
    let mut focus = FocusModel::new();
    let state: ToastHostState<Msg> = ToastHostState::new();
    let root: Element<Msg> = HStack::new()
        .child(Modal::new("对话框", GelvBox::new()).open(true))
        .child(ToastHost::new(state.clone()).on_remove(Msg::Removed))
        .into();
    let empty = BTreeMap::new();
    sync(&mut wiring, &root, &empty, &mut focus);
    let modal_key = OverlayKey::new("root/0");
    let position = wiring
        .position_for(&modal_key, Size::new(300.0, 200.0), viewport())
        .expect("Modal 居中");
    assert!(wiring.complete_open(
        &modal_key,
        position,
        OpenTrigger::Programmatic,
        &mut focus,
        Duration::ZERO
    ));
    assert!(wiring.host().background_inert());
    wiring.ensure_toast_region(viewport(), &mut focus);

    state.push(ToastSpec::info("模态期间").dismissible(true));
    wiring.tick(Duration::ZERO, &mut focus);
    let info = wiring.toast_info(ToastId::new(1)).expect("等待项");
    assert_eq!(
        info.status,
        ToastStatus::Waiting,
        "模态期间交互式 Toast 不显示"
    );
    assert_eq!(
        wiring.toast_model().map(|model| model.waiting_ids()),
        Some(vec![ToastId::new(1)])
    );
    // 信息型 Toast 在模态期间仍可显示。
    state.push(ToastSpec::info("信息型"));
    wiring.tick(Duration::ZERO, &mut focus);
    assert_eq!(
        wiring.toast_info(ToastId::new(2)).map(|i| i.status),
        Some(ToastStatus::Visible)
    );
}

#[test]
fn tooltip_hover_delay_focus_immediate_and_escape_suppression() {
    let (mut wiring, clock) = setup(false);
    let mut focus = FocusModel::new();
    let root: Element<Msg> = HStack::new()
        .child(Tooltip::new(GelvBox::new(), "复制链接"))
        .into();
    let key = OverlayKey::new("root/0");
    let anchor = anchors(&[("root/0", Rect::new(100.0, 100.0, 80.0, 32.0))]);
    sync(&mut wiring, &root, &anchor, &mut focus);
    assert!(wiring.open_requests().is_empty());
    assert_eq!(wiring.tooltip_text(&key), Some("复制链接"));

    // hover：延迟 400ms 后才显示。
    wiring.set_tooltip_inputs(Some(key.clone()), None);
    wiring.tick(Duration::ZERO, &mut focus);
    assert_eq!(wiring.tooltip_phase(&key), Some(TooltipPhase::Pending));
    assert_eq!(wiring.next_deadline(), Some(Duration::from_millis(400)));
    clock.advance(Duration::from_millis(399));
    wiring.tick(Duration::from_millis(399), &mut focus);
    assert_eq!(wiring.tooltip_phase(&key), Some(TooltipPhase::Pending));
    assert!(wiring.open_requests().is_empty());
    clock.advance(Duration::from_millis(1));
    wiring.tick(Duration::from_millis(400), &mut focus);
    assert_eq!(wiring.tooltip_phase(&key), Some(TooltipPhase::Visible));
    assert_eq!(wiring.open_requests(), vec![key.clone()]);
    let position = wiring
        .position_for(&key, Size::new(80.0, 24.0), viewport())
        .expect("Tooltip 定位");
    assert_eq!(position.rect, Rect::new(100.0, 136.0, 80.0, 24.0));
    assert!(wiring.complete_open(
        &key,
        position,
        OpenTrigger::Keyboard,
        &mut focus,
        Duration::from_millis(400)
    ));
    assert_eq!(wiring.host().state(&key), OverlayState::Open);
    assert!(
        !wiring.host().can_receive_input(&key),
        "Tooltip 不可交互、不拦截指针"
    );

    // 离开立即隐藏。
    wiring.set_tooltip_inputs(None, None);
    clock.advance(Duration::from_millis(16));
    wiring.tick(Duration::from_millis(416), &mut focus);
    assert_eq!(wiring.tooltip_phase(&key), Some(TooltipPhase::Hidden));
    assert_eq!(wiring.host().state(&key), OverlayState::Closed);

    // 键盘焦点：立即显示（无延迟）。
    wiring.set_tooltip_inputs(None, Some(key.clone()));
    wiring.tick(Duration::from_millis(416), &mut focus);
    assert_eq!(wiring.tooltip_phase(&key), Some(TooltipPhase::Visible));
    let position = wiring
        .position_for(&key, Size::new(80.0, 24.0), viewport())
        .expect("定位");
    assert!(wiring.complete_open(
        &key,
        position,
        OpenTrigger::Keyboard,
        &mut focus,
        Duration::from_millis(416)
    ));
    // Esc 立即隐藏并抑制；焦点保持时不重弹。
    assert!(wiring.escape_tooltip(&mut focus));
    assert_eq!(wiring.host().state(&key), OverlayState::Closed);
    assert_eq!(wiring.tooltip_phase(&key), Some(TooltipPhase::Hidden));
    wiring.tick(Duration::from_millis(432), &mut focus);
    assert_eq!(wiring.tooltip_phase(&key), Some(TooltipPhase::Hidden));
    // 离开后再次进入 → 重新显示。
    wiring.set_tooltip_inputs(None, None);
    wiring.tick(Duration::from_millis(448), &mut focus);
    wiring.set_tooltip_inputs(None, Some(key.clone()));
    wiring.tick(Duration::from_millis(464), &mut focus);
    assert_eq!(wiring.tooltip_phase(&key), Some(TooltipPhase::Visible));
}

#[test]
fn reduced_motion_finishes_immediately_and_stack_layout_is_pure() {
    let (mut wiring, _clock) = setup(true);
    let mut focus = FocusModel::new();
    let root: Element<Msg> = Popup::new(GelvBox::new())
        .open(true)
        .content(GelvBox::new())
        .on_dismiss(Msg::Dismiss)
        .into();
    let key = OverlayKey::new("root");
    let anchor = anchors(&[("root", Rect::new(100.0, 100.0, 80.0, 32.0))]);
    sync(&mut wiring, &root, &anchor, &mut focus);
    let position = wiring
        .position_for(&key, Size::new(200.0, 120.0), viewport())
        .expect("定位");
    assert!(wiring.complete_open(
        &key,
        position,
        OpenTrigger::Programmatic,
        &mut focus,
        Duration::ZERO
    ));
    assert_eq!(
        wiring.overlay_progress(&key),
        1.0,
        "减少动态效果立即到达目标"
    );
    let route = wiring.outside_press(Point::new(500.0, 500.0), 1, &mut focus, Duration::ZERO);
    assert!(route.consumed);
    assert_eq!(wiring.host().state(&key), OverlayState::Closing);
    wiring.tick(Duration::ZERO, &mut focus);
    assert_eq!(
        wiring.host().state(&key),
        OverlayState::Closed,
        "减少动态效果退场立即移除"
    );

    let insets = OverlayInsets::all(16.0);
    let sizes: BTreeMap<ToastId, Size> = [
        (ToastId::new(1), Size::new(200.0, 60.0)),
        (ToastId::new(2), Size::new(200.0, 80.0)),
        (ToastId::new(3), Size::new(300.0, 50.0)),
    ]
    .into_iter()
    .collect();
    let rects = layout_toast_stack(
        &[ToastId::new(1), ToastId::new(2), ToastId::new(3)],
        &sizes,
        viewport(),
        insets,
    );
    assert_eq!(
        rects,
        vec![
            (ToastId::new(1), Rect::new(584.0, 386.0, 200.0, 60.0)),
            (ToastId::new(2), Rect::new(584.0, 450.0, 200.0, 80.0)),
            (ToastId::new(3), Rect::new(484.0, 534.0, 300.0, 50.0)),
        ]
    );
    // 最大宽度 420dp、右对齐安全区。
    let wide: BTreeMap<ToastId, Size> = [(ToastId::new(1), Size::new(900.0, 60.0))]
        .into_iter()
        .collect();
    let rects = layout_toast_stack(&[ToastId::new(1)], &wide, viewport(), insets);
    assert_eq!(
        rects,
        vec![(ToastId::new(1), Rect::new(364.0, 524.0, 420.0, 60.0))]
    );
    // 小视口：安全区高 118，仅最新一条放得下（较早装不下 → 减少可见条数）。
    let small = Size::new(800.0, 150.0);
    let pair: BTreeMap<ToastId, Size> = [
        (ToastId::new(1), Size::new(200.0, 50.0)),
        (ToastId::new(2), Size::new(200.0, 80.0)),
    ]
    .into_iter()
    .collect();
    let rects = layout_toast_stack(&[ToastId::new(1), ToastId::new(2)], &pair, small, insets);
    assert_eq!(
        rects,
        vec![(ToastId::new(2), Rect::new(584.0, 54.0, 200.0, 80.0))]
    );
    // 单条超高：高度夹到安全区高并贴顶。
    let huge: BTreeMap<ToastId, Size> = [(ToastId::new(1), Size::new(200.0, 500.0))]
        .into_iter()
        .collect();
    let rects = layout_toast_stack(&[ToastId::new(1)], &huge, small, insets);
    assert_eq!(
        rects,
        vec![(ToastId::new(1), Rect::new(584.0, 16.0, 200.0, 118.0))]
    );
    // 模态居中。
    let center = center_in_safe_area(Size::new(300.0, 200.0), viewport(), insets);
    assert_eq!(center.rect, Rect::new(250.0, 200.0, 300.0, 200.0));
    assert_eq!(center.max_size, Size::new(768.0, 568.0));
}
