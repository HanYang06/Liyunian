//! `overlays_host` 的 `modal_focus` 测试组（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn modal_show_traps_focus_escape_and_restores_opener() {
    let mut focus = FocusModel::new();
    let mut host = OverlayHost::new(LayerValues::DEFAULT);
    let dialog_scope = ScopeId::new("overlay:dialog");
    add_target(&mut focus, "trigger", None, FocusRole::Button);
    add_target(&mut focus, "page-next", None, FocusRole::Button);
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
    focus
        .focus(&fid("trigger"), FocusCause::Keyboard)
        .expect("聚焦触发者");

    let options = OverlayOptions::modal().focus(
        OverlayFocusPolicy::new()
            .trap(true)
            .opener("trigger")
            .initial("dialog-cancel"),
    );
    host.open(
        "dialog",
        options,
        None,
        position_at(rect(200.0, 100.0, 300.0, 200.0)),
        OpenTrigger::Keyboard,
    )
    .expect("模态打开");
    assert_eq!(host.state(&key("dialog")), OverlayState::Opening);
    assert!(
        !host.semantic_visible(&key("dialog")),
        "Opening 尚无语义/焦点同步"
    );
    assert!(host.show(&key("dialog"), &mut focus));
    let snap = focus.snapshot();
    assert_eq!(snap.focused, Some(fid("dialog-cancel")), "声明的初始焦点");
    assert_eq!(snap.modal, Some(dialog_scope.clone()));
    assert!(snap.inert.contains(&fid("trigger")));
    assert!(snap.inert.contains(&fid("page-next")));
    assert!(host.semantic_visible(&key("dialog")));
    assert!(host.can_receive_input(&key("dialog")));
    assert_eq!(host.scope_for(&key("dialog")), Some(dialog_scope.clone()));
    assert_eq!(host.key_for_scope(&dialog_scope), Some(key("dialog")));

    // Tab 在模态陷阱内循环，不会走到页面目标。
    let mut keys = KeyDispatcher::new();
    let tab = keys.dispatch(&mut focus, KeyEvent::press(Key::Tab), &env());
    assert!(tab.consumed);
    assert_eq!(focus.focused(), Some(&fid("dialog-ok")));
    keys.dispatch(&mut focus, KeyEvent::press(Key::Tab), &env());
    assert_eq!(focus.focused(), Some(&fid("dialog-cancel")));

    // Esc：分发器给出 DismissOverlay{dialog_scope}（不移动焦点）；运行时映射为唯一意图并归还打开者。
    let esc = keys.dispatch(&mut focus, KeyEvent::press(Key::Escape), &env());
    assert!(esc.consumed);
    assert_eq!(esc.source, Some(KeySource::Overlay));
    assert_eq!(
        esc.command,
        Some(KeyCommand::DismissOverlay {
            scope: dialog_scope.clone()
        })
    );
    assert!(esc.focus_change.is_none());
    assert_eq!(focus.focused(), Some(&fid("dialog-cancel")));
    let intent = host
        .request_dismiss_for_scope(&dialog_scope, DismissReason::Escape, &mut focus)
        .expect("Esc 意图");
    assert_eq!(
        intent,
        DismissIntent {
            overlay: key("dialog"),
            reason: DismissReason::Escape
        }
    );
    assert_eq!(focus.focused(), Some(&fid("trigger")), "关闭归还触发者");
    let snap = focus.snapshot();
    assert_eq!(snap.modal, None);
    assert!(snap.inert.is_empty());
    assert_eq!(host.state(&key("dialog")), OverlayState::Closing);
    assert!(!host.semantic_visible(&key("dialog")));
    assert!(!host.can_receive_input(&key("dialog")));

    // 关闭后再次 Esc：焦点不在任何浮层作用域 → 不消费、无命令、无意图。
    let esc2 = keys.dispatch(&mut focus, KeyEvent::press(Key::Escape), &env());
    assert!(!esc2.consumed);
    assert_eq!(esc2.command, None);
    assert!(
        host.request_dismiss_for_scope(&dialog_scope, DismissReason::Escape, &mut focus)
            .is_none()
    );
    // 退场结束移除。
    assert!(host.finish_close(&key("dialog")));
    assert_eq!(host.state(&key("dialog")), OverlayState::Closed);
    assert!(
        host.request_dismiss_for_scope(&dialog_scope, DismissReason::Escape, &mut focus)
            .is_none()
    );
}

#[test]
fn modal_without_initial_focuses_first_enabled_member_and_fallback_without_opener() {
    let mut focus = FocusModel::new();
    let mut host = OverlayHost::new(LayerValues::DEFAULT);
    let dialog_scope = ScopeId::new("overlay:dialog");
    add_target(&mut focus, "trigger", None, FocusRole::Button);
    add_target(&mut focus, "page-next", None, FocusRole::Button);
    focus.register_target(
        FocusTarget::new("dialog-disabled")
            .scope(dialog_scope.clone())
            .role(FocusRole::Button)
            .enabled(false),
    );
    add_target(
        &mut focus,
        "dialog-first",
        Some(&dialog_scope),
        FocusRole::Button,
    );
    add_target(
        &mut focus,
        "dialog-second",
        Some(&dialog_scope),
        FocusRole::Button,
    );
    focus
        .focus(&fid("trigger"), FocusCause::Keyboard)
        .expect("聚焦触发者");

    host.open(
        "dialog",
        OverlayOptions::modal(),
        None,
        position_at(rect(100.0, 100.0, 300.0, 200.0)),
        OpenTrigger::Keyboard,
    )
    .expect("模态打开");
    assert!(host.show(&key("dialog"), &mut focus));
    // 没声明 initial：取作用域内第一个启用可聚焦成员（跳过禁用项）。
    assert_eq!(focus.focused(), Some(&fid("dialog-first")));
    assert_eq!(focus.snapshot().modal, Some(dialog_scope.clone()));

    // 没有 opener：关闭后按回退规则落到窗口默认焦点。
    focus.set_window_default(Some(fid("page-next")));
    let intent = host
        .request_dismiss(&key("dialog"), DismissReason::CloseButton, &mut focus)
        .expect("关闭按钮");
    assert_eq!(intent.reason, DismissReason::CloseButton);
    assert_eq!(focus.focused(), Some(&fid("page-next")));
    assert_eq!(focus.snapshot().modal, None);
    host.finish_close(&key("dialog"));

    // opener 已不存在（未注册）：回退到最近合法祖先/窗口默认，不留在已移除节点上。
    add_target(
        &mut focus,
        "dialog-content",
        Some(&dialog_scope),
        FocusRole::Button,
    );
    focus
        .focus(&fid("trigger"), FocusCause::Keyboard)
        .expect("聚焦触发者");
    host.open(
        "dialog",
        OverlayOptions::modal().focus(OverlayFocusPolicy::new().trap(true).opener("gone")),
        None,
        position_at(rect(100.0, 100.0, 300.0, 200.0)),
        OpenTrigger::Keyboard,
    )
    .expect("模态打开");
    assert!(host.show(&key("dialog"), &mut focus));
    // 作用域内仍以先前注册的第一个启用成员为初始焦点（dialog-content 在它之后注册）。
    assert_eq!(focus.focused(), Some(&fid("dialog-first")));
    let intent = host
        .request_dismiss(&key("dialog"), DismissReason::Programmatic, &mut focus)
        .expect("关闭");
    assert_eq!(intent.reason, DismissReason::Programmatic);
    assert_eq!(focus.focused(), Some(&fid("page-next")));
    host.finish_close(&key("dialog"));
}

#[test]
fn modal_escape_disabled_consumes_without_command_and_programmatic_still_works() {
    let mut focus = FocusModel::new();
    let mut host = OverlayHost::new(LayerValues::DEFAULT);
    let dialog_scope = ScopeId::new("overlay:dialog");
    add_target(&mut focus, "trigger", None, FocusRole::Button);
    add_target(
        &mut focus,
        "dialog-ok",
        Some(&dialog_scope),
        FocusRole::Button,
    );
    focus
        .focus(&fid("trigger"), FocusCause::Keyboard)
        .expect("聚焦触发者");
    host.open(
        "dialog",
        OverlayOptions::modal()
            .dismiss_on_escape(false)
            .focus(OverlayFocusPolicy::new().trap(true).opener("trigger")),
        None,
        position_at(rect(0.0, 0.0, 100.0, 100.0)),
        OpenTrigger::Programmatic,
    )
    .expect("模态打开");
    assert!(host.show(&key("dialog"), &mut focus));
    assert_eq!(focus.focused(), Some(&fid("dialog-ok")));

    let mut keys = KeyDispatcher::new();
    // 禁用 Esc 的模态仍吞掉 Esc（不落给后台快捷键），但没有关闭命令。
    let esc = keys.dispatch(&mut focus, KeyEvent::press(Key::Escape), &env());
    assert!(esc.consumed);
    assert_eq!(esc.source, Some(KeySource::Overlay));
    assert_eq!(esc.command, None);
    assert!(
        host.request_dismiss_for_scope(&dialog_scope, DismissReason::Escape, &mut focus)
            .is_none()
    );
    assert_eq!(host.state(&key("dialog")), OverlayState::Open);
    // Tab 仍只在模态内循环（单个成员环绕回自身）。
    let tab = keys.dispatch(&mut focus, KeyEvent::press(Key::Tab), &env());
    assert!(tab.consumed);
    assert_eq!(focus.focused(), Some(&fid("dialog-ok")));
    // 关闭按钮/程序化仍可关闭并归还。
    let intent = host
        .request_dismiss(&key("dialog"), DismissReason::CloseButton, &mut focus)
        .expect("关闭按钮");
    assert_eq!(intent.reason, DismissReason::CloseButton);
    assert_eq!(focus.focused(), Some(&fid("trigger")));
}

#[test]
fn non_modal_popover_focus_content_false_keeps_focus_and_esc_needs_focus_inside() {
    let mut focus = FocusModel::new();
    let mut host = OverlayHost::new(LayerValues::DEFAULT);
    let pop_scope = ScopeId::new("overlay:pop");
    add_target(&mut focus, "trigger", None, FocusRole::Button);
    add_target(&mut focus, "page-next", None, FocusRole::Button);
    add_target(&mut focus, "pop-item", Some(&pop_scope), FocusRole::Button);
    focus
        .focus(&fid("trigger"), FocusCause::Keyboard)
        .expect("聚焦触发者");
    let mut keys = KeyDispatcher::new();

    host.open(
        "pop",
        OverlayOptions::popover().focus(
            OverlayFocusPolicy::new()
                .opener("trigger")
                .move_focus(false),
        ),
        Some(rect(100.0, 100.0, 80.0, 32.0)),
        position_at(rect(100.0, 136.0, 200.0, 120.0)),
        OpenTrigger::Keyboard,
    )
    .expect("打开");
    assert!(host.show(&key("pop"), &mut focus));
    // focus_content(false)：不移动焦点、不建陷阱，但作用域已登记（opener 供之后 Esc 归还）。
    assert_eq!(focus.focused(), Some(&fid("trigger")));
    let scope = focus.scope(&pop_scope).expect("pop 作用域已登记");
    assert!(!scope.is_trap());
    assert_eq!(scope.opener_id(), Some(&fid("trigger")));
    assert!(host.semantic_visible(&key("pop")));
    assert!(host.can_receive_input(&key("pop")));
    assert!(focus.snapshot().modal.is_none());

    // 焦点仍在触发者（作用域外）：Esc 不被焦点层消费，也不产生浮层关闭意图。
    let esc = keys.dispatch(&mut focus, KeyEvent::press(Key::Escape), &env());
    assert!(!esc.consumed);
    assert_eq!(esc.command, None);
    assert_eq!(host.state(&key("pop")), OverlayState::Open);
    // 新序列点在外部：popover 仍可由外部点击关闭。
    // 先把焦点移入浮层（如指针点击内容项），Esc 关闭并归还触发者。
    focus
        .focus(&fid("pop-item"), FocusCause::Pointer)
        .expect("聚焦浮层内容");
    let esc = keys.dispatch(&mut focus, KeyEvent::press(Key::Escape), &env());
    assert!(esc.consumed);
    assert_eq!(
        esc.command,
        Some(KeyCommand::DismissOverlay {
            scope: pop_scope.clone()
        })
    );
    let intent = host
        .request_dismiss_for_scope(&pop_scope, DismissReason::Escape, &mut focus)
        .expect("Esc 关闭");
    assert_eq!(intent.reason, DismissReason::Escape);
    assert_eq!(focus.focused(), Some(&fid("trigger")));
    assert_eq!(host.state(&key("pop")), OverlayState::Closing);
    host.finish_close(&key("pop"));
    // 非陷阱浮层不使背景 inert。
    assert!(focus.snapshot().modal.is_none());
    assert!(!host.background_inert());
}

#[test]
fn non_modal_menu_focus_content_true_tab_closes_and_continues_in_both_directions() {
    let mut focus = FocusModel::new();
    let mut host = OverlayHost::new(LayerValues::DEFAULT);
    let menu_scope = ScopeId::new("overlay:menu");
    add_target(&mut focus, "trigger", None, FocusRole::Button);
    add_target(&mut focus, "menu-1", Some(&menu_scope), FocusRole::Button);
    add_target(&mut focus, "menu-2", Some(&menu_scope), FocusRole::Button);
    add_target(&mut focus, "next-control", None, FocusRole::Button);
    focus
        .focus(&fid("trigger"), FocusCause::Keyboard)
        .expect("聚焦触发者");
    let mut keys = KeyDispatcher::new();
    let options = OverlayOptions::popover()
        .focus(OverlayFocusPolicy::new().opener("trigger").move_focus(true));
    let anchor = rect(100.0, 100.0, 80.0, 32.0);
    let position = position_at(rect(100.0, 136.0, 200.0, 120.0));
    host.open(
        "menu",
        options.clone(),
        Some(anchor),
        position,
        OpenTrigger::Keyboard,
    )
    .expect("打开");
    assert!(host.show(&key("menu"), &mut focus));
    // focus_content(true)：焦点进入内容第一个启用成员。
    assert_eq!(focus.focused(), Some(&fid("menu-1")));
    assert!(!host.background_inert());

    // Tab：非模态浮层 Tab 离开视为关闭并继续到下一个普通焦点（浮层成员不进窗口 Tab 序列）。
    let tab = keys.dispatch(&mut focus, KeyEvent::press(Key::Tab), &env());
    assert!(tab.consumed);
    assert_eq!(tab.source, Some(KeySource::Overlay));
    assert_eq!(
        tab.command,
        Some(KeyCommand::DismissOverlay {
            scope: menu_scope.clone()
        })
    );
    assert_eq!(focus.focused(), Some(&fid("next-control")));
    let intent = host
        .request_dismiss_for_scope(&menu_scope, DismissReason::Programmatic, &mut focus)
        .expect("Tab 离开关闭");
    assert_eq!(
        intent,
        DismissIntent {
            overlay: key("menu"),
            reason: DismissReason::Programmatic
        }
    );
    assert_eq!(focus.focused(), Some(&fid("next-control")));
    assert_eq!(host.state(&key("menu")), OverlayState::Closing);
    host.finish_close(&key("menu"));

    // Shift+Tab 反向：关闭后归还 trigger，并从 trigger 反向移动（已是第一个停靠点 → 停在 trigger）。
    host.open(
        "menu",
        options,
        Some(anchor),
        position,
        OpenTrigger::Keyboard,
    )
    .expect("重开");
    assert!(host.show(&key("menu"), &mut focus));
    assert_eq!(focus.focused(), Some(&fid("menu-1")));
    let back = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Tab).with_modifiers(Modifiers::SHIFT),
        &env(),
    );
    assert_eq!(
        back.command,
        Some(KeyCommand::DismissOverlay {
            scope: menu_scope.clone()
        })
    );
    let intent = host
        .request_dismiss_for_scope(&menu_scope, DismissReason::Programmatic, &mut focus)
        .expect("Shift+Tab 离开关闭");
    assert_eq!(intent.reason, DismissReason::Programmatic);
    assert_eq!(focus.focused(), Some(&fid("trigger")));
    assert_eq!(host.state(&key("menu")), OverlayState::Closing);
}

#[test]
fn tooltip_never_steals_focus_and_does_not_intercept_escape_or_pointer() {
    let mut focus = FocusModel::new();
    let mut host = OverlayHost::new(LayerValues::DEFAULT);
    add_target(&mut focus, "trigger", None, FocusRole::Button);
    add_target(&mut focus, "page-next", None, FocusRole::Button);
    focus
        .focus(&fid("trigger"), FocusCause::Keyboard)
        .expect("聚焦触发者");
    let mut keys = KeyDispatcher::new();
    host.open(
        "tip",
        OverlayOptions::tooltip(),
        Some(rect(100.0, 100.0, 80.0, 32.0)),
        position_at(rect(100.0, 136.0, 120.0, 32.0)),
        OpenTrigger::Keyboard,
    )
    .expect("打开");
    assert!(host.show(&key("tip"), &mut focus));
    // 不抢焦点、不建陷阱。
    assert_eq!(focus.focused(), Some(&fid("trigger")));
    assert!(focus.snapshot().modal.is_none());
    let scope = host.scope_for(&key("tip")).expect("派生作用域");
    assert_eq!(scope, ScopeId::new("overlay:tip"));
    let tip_scope = focus.scope(&scope).expect("已登记作用域");
    assert!(!tip_scope.is_trap());
    assert_eq!(tip_scope.opener_id(), None);
    // 语义可见（文本作描述），但不可交互/不拦截指针。
    assert!(host.semantic_visible(&key("tip")));
    assert!(!host.can_receive_input(&key("tip")));
    assert_eq!(host.pointer_target(Point::new(110.0, 140.0)), None);
    assert!(host.interactive_overlays().is_empty());
    // Esc 不被 Tooltip 拦截（焦点在触发者上，不在浮层作用域）。
    let esc = keys.dispatch(&mut focus, KeyEvent::press(Key::Escape), &env());
    assert!(!esc.consumed);
    assert_eq!(esc.command, None);
    assert_eq!(host.state(&key("tip")), OverlayState::Open);
    // 外部点击不因 Tooltip 产生关闭意图（没有最上层可交互浮层）。
    assert!(
        host.outside_press(Point::new(500.0, 500.0), 3, &mut focus)
            .is_none()
    );
    // Tooltip 的隐藏由显示模型驱动，不走 DismissIntent；条目由运行时程序化关闭。
    let intent = host
        .request_dismiss(&key("tip"), DismissReason::Programmatic, &mut focus)
        .expect("程序化关闭");
    assert_eq!(intent.reason, DismissReason::Programmatic);
    assert_eq!(host.state(&key("tip")), OverlayState::Closing);
    host.finish_close(&key("tip"));
    // 锚点丢失默认关闭策略仍适用于 Tooltip。
    host.open(
        "tip2",
        OverlayOptions::tooltip(),
        Some(rect(100.0, 100.0, 80.0, 32.0)),
        position_at(rect(100.0, 136.0, 120.0, 32.0)),
        OpenTrigger::Keyboard,
    )
    .expect("打开");
    host.show(&key("tip2"), &mut focus);
    let intent = host
        .anchor_lost(&key("tip2"), &mut focus)
        .expect("锚点丢失");
    assert_eq!(intent.reason, DismissReason::AnchorLost);
}
