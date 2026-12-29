//! `overlays_host` 的 `nested_and_tooltip` 测试组（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn escape_in_nested_popover_inside_modal_closes_popover_first_then_modal() {
    let mut focus = FocusModel::new();
    let mut host = OverlayHost::new(LayerValues::DEFAULT);
    let dialog_scope = ScopeId::new("overlay:dialog");
    let menu_scope = ScopeId::new("overlay:menu");
    add_target(&mut focus, "trigger", None, FocusRole::Button);
    add_target(
        &mut focus,
        "dialog-ok",
        Some(&dialog_scope),
        FocusRole::Button,
    );
    add_target(
        &mut focus,
        "dialog-cancel",
        Some(&dialog_scope),
        FocusRole::Button,
    );
    add_target(&mut focus, "menu-1", Some(&menu_scope), FocusRole::Button);
    add_target(&mut focus, "menu-2", Some(&menu_scope), FocusRole::Button);
    focus
        .focus(&fid("trigger"), FocusCause::Keyboard)
        .expect("聚焦触发者");
    let mut keys = KeyDispatcher::new();

    host.open(
        "dialog",
        OverlayOptions::modal().focus(
            OverlayFocusPolicy::new()
                .trap(true)
                .opener("trigger")
                .initial("dialog-ok"),
        ),
        None,
        position_at(rect(100.0, 50.0, 400.0, 300.0)),
        OpenTrigger::Keyboard,
    )
    .expect("模态打开");
    assert!(host.show(&key("dialog"), &mut focus));
    assert_eq!(focus.focused(), Some(&fid("dialog-ok")));

    // Dialog 内打开 Select 菜单（非模态子浮层）：焦点进入菜单第一项；焦点作用域父链自动继承对话框作用域。
    host.open(
        "menu",
        OverlayOptions::popover().parent("dialog").focus(
            OverlayFocusPolicy::new()
                .opener("dialog-ok")
                .move_focus(true),
        ),
        Some(rect(150.0, 150.0, 100.0, 32.0)),
        position_at(rect(150.0, 186.0, 200.0, 160.0)),
        OpenTrigger::Keyboard,
    )
    .expect("菜单打开");
    assert!(host.show(&key("menu"), &mut focus));
    assert_eq!(focus.focused(), Some(&fid("menu-1")));
    let menu_scope_info = focus.scope(&menu_scope).expect("菜单作用域");
    assert_eq!(menu_scope_info.parent_id(), Some(&dialog_scope));
    // 只有模态子树可访问：菜单与对话框都在子树内，均可访问；菜单在最上层输入链上。
    assert!(host.semantic_visible(&key("menu")));
    assert!(host.semantic_visible(&key("dialog")));
    assert!(host.can_receive_input(&key("menu")));
    assert!(host.can_receive_input(&key("dialog")));
    assert_eq!(host.effective_order(), vec![key("dialog"), key("menu")]);
    assert_eq!(
        host.pointer_target(Point::new(160.0, 200.0)),
        Some(key("menu"))
    );
    assert_eq!(
        host.pointer_target(Point::new(110.0, 60.0)),
        Some(key("dialog"))
    );

    // KeyDispatcher 对模态内焦点返回顶层模态作用域（focus.rs 既有语义）；host 按当前焦点所在最近浮层解析
    // → 先关闭菜单（Esc 关闭当前焦点所在浮层）。
    let esc = keys.dispatch(&mut focus, KeyEvent::press(Key::Escape), &env());
    assert_eq!(
        esc.command,
        Some(KeyCommand::DismissOverlay {
            scope: dialog_scope.clone()
        })
    );
    let intent = host
        .request_dismiss_for_scope(&dialog_scope, DismissReason::Escape, &mut focus)
        .expect("Esc 关闭菜单");
    assert_eq!(
        intent,
        DismissIntent {
            overlay: key("menu"),
            reason: DismissReason::Escape
        }
    );
    assert_eq!(
        focus.focused(),
        Some(&fid("dialog-ok")),
        "归还菜单的 opener"
    );
    assert_eq!(host.state(&key("menu")), OverlayState::Closing);
    assert_eq!(host.state(&key("dialog")), OverlayState::Open);
    assert_eq!(focus.snapshot().modal, Some(dialog_scope.clone()));

    // 第二次 Esc：焦点在对话框内容、不在更深浮层 → 关闭对话框并归还页面触发者。
    let esc = keys.dispatch(&mut focus, KeyEvent::press(Key::Escape), &env());
    assert_eq!(
        esc.command,
        Some(KeyCommand::DismissOverlay {
            scope: dialog_scope.clone()
        })
    );
    let intent = host
        .request_dismiss_for_scope(&dialog_scope, DismissReason::Escape, &mut focus)
        .expect("Esc 关闭对话框");
    assert_eq!(
        intent,
        DismissIntent {
            overlay: key("dialog"),
            reason: DismissReason::Escape
        }
    );
    assert_eq!(focus.focused(), Some(&fid("trigger")));
    assert_eq!(focus.snapshot().modal, None);
    assert_eq!(host.state(&key("dialog")), OverlayState::Closing);
    // 运行时随后关闭子浮层（已在 Closing，不再产生意图）与移除条目。
    assert!(
        host.close_descendants(&key("dialog"), &mut focus)
            .is_empty()
    );
    assert!(host.finish_close(&key("menu")));
    assert!(host.finish_close(&key("dialog")));
    assert!(host.effective_order().is_empty());
}

#[test]
fn tooltip_state_hover_delay_focus_immediate_and_immediate_hide_events() {
    assert_eq!(TOOLTIP_SHOW_DELAY, Duration::from_millis(400));
    let mut tip = TooltipState::new();
    assert_eq!(tip.phase(), TooltipPhase::Hidden);
    assert!(!tip.is_visible() && !tip.is_pending());
    assert_eq!(tip.next_deadline(), None);
    assert_eq!(tip.delay(), TOOLTIP_SHOW_DELAY);

    // hover：延迟后显示；重复 hover_enter 不重置截止时刻。
    tip.hover_enter(Duration::from_millis(1000));
    assert_eq!(tip.phase(), TooltipPhase::Pending);
    assert_eq!(tip.next_deadline(), Some(Duration::from_millis(1400)));
    assert_eq!(tip.tick(Duration::from_millis(1399)), TooltipPhase::Pending);
    tip.hover_enter(Duration::from_millis(1200));
    assert_eq!(tip.next_deadline(), Some(Duration::from_millis(1400)));
    assert_eq!(tip.tick(Duration::from_millis(1400)), TooltipPhase::Visible);
    assert!(tip.is_visible());
    assert_eq!(tip.next_deadline(), None);
    // 已显示后再次 hover_enter 保持 Visible。
    tip.hover_enter(Duration::from_millis(1500));
    assert!(tip.is_visible());
    // 离开立即隐藏。
    tip.hover_leave();
    assert_eq!(tip.phase(), TooltipPhase::Hidden);
    assert_eq!(tip.next_deadline(), None);

    // 键盘焦点立即显示、失焦立即隐藏。
    tip.focus_enter();
    assert!(tip.is_visible());
    assert_eq!(tip.next_deadline(), None);
    tip.focus_leave();
    assert_eq!(tip.phase(), TooltipPhase::Hidden);

    // hover 延迟中途焦点进入 → 立即显示并取消截止时刻。
    tip.hover_enter(Duration::from_millis(2000));
    assert!(tip.is_pending());
    tip.focus_enter();
    assert!(tip.is_visible());
    assert_eq!(tip.next_deadline(), None);
    // Esc 立即隐藏，且不会在旧截止时刻自动再出现。
    tip.escape();
    assert_eq!(tip.tick(Duration::from_secs(100)), TooltipPhase::Hidden);
    // 锚点丢失立即隐藏。
    tip.focus_enter();
    tip.anchor_lost();
    assert_eq!(tip.phase(), TooltipPhase::Hidden);
    // hover 延迟中途离开取消延迟。
    tip.hover_enter(Duration::from_millis(3000));
    tip.hover_leave();
    assert_eq!(tip.tick(Duration::from_millis(4000)), TooltipPhase::Hidden);
    // 自定义延迟。
    let mut custom = TooltipState::with_delay(Duration::from_millis(50));
    assert_eq!(custom.delay(), Duration::from_millis(50));
    custom.hover_enter(Duration::ZERO);
    assert_eq!(
        custom.tick(Duration::from_millis(49)),
        TooltipPhase::Pending
    );
    assert_eq!(
        custom.tick(Duration::from_millis(50)),
        TooltipPhase::Visible
    );
    assert_eq!(TooltipState::default(), TooltipState::new());
}

#[test]
fn unknown_keys_and_empty_host_queries_are_safe() {
    let host = OverlayHost::default();
    let mut focus = FocusModel::new();
    let mut host = host;
    let missing = key("missing");
    assert_eq!(host.state(&missing), OverlayState::Closed);
    assert_eq!(host.info(&missing), None);
    assert!(!host.finish_close(&missing));
    assert!(
        host.request_dismiss(&missing, DismissReason::Programmatic, &mut focus)
            .is_none()
    );
    assert!(!host.reposition(&missing, None, position_at(rect(0.0, 0.0, 1.0, 1.0))));
    assert!(host.anchor_lost(&missing, &mut focus).is_none());
    assert!(
        host.outside_press(Point::new(0.0, 0.0), 1, &mut focus)
            .is_none()
    );
    assert!(host.pointer_target(Point::new(0.0, 0.0)).is_none());
    assert!(!host.semantic_visible(&missing));
    assert!(!host.can_receive_input(&missing));
    assert!(host.effective_order().is_empty());
    assert_eq!(host.topmost(), None);
    assert_eq!(host.topmost_modal(), None);
    assert!(!host.background_inert());
    assert_eq!(host.chain(&missing), vec![missing.clone()]);
    assert!(host.descendants(&missing).is_empty());
    assert!(host.inert_overlays().is_empty());
    assert!(host.interactive_overlays().is_empty());
    assert_eq!(host.scope_for(&missing), None);
    assert_eq!(host.key_for_scope(&ScopeId::new("nope")), None);
}
