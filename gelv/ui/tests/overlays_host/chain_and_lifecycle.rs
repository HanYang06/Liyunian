//! `overlays_host` 的 `chain_and_lifecycle` 测试组（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn effective_order_uses_layer_values_then_open_order_then_parent_chain() {
    let mut host = OverlayHost::new(LayerValues::DEFAULT);
    let mut focus = FocusModel::new();
    open_shown(
        &mut host,
        &mut focus,
        "pop-a",
        OverlayOptions::popover(),
        None,
        position_at(rect(10.0, 10.0, 100.0, 100.0)),
        OpenTrigger::Programmatic,
    );
    open_shown(
        &mut host,
        &mut focus,
        "pop-b",
        OverlayOptions::popover(),
        None,
        position_at(rect(20.0, 20.0, 100.0, 100.0)),
        OpenTrigger::Programmatic,
    );
    open_shown(
        &mut host,
        &mut focus,
        "dialog",
        OverlayOptions::modal(),
        None,
        position_at(rect(100.0, 100.0, 300.0, 200.0)),
        OpenTrigger::Programmatic,
    );
    open_shown(
        &mut host,
        &mut focus,
        "toasts",
        OverlayOptions::toast().interactive(false),
        None,
        position_at(rect(500.0, 400.0, 280.0, 180.0)),
        OpenTrigger::Programmatic,
    );
    assert_eq!(
        host.effective_order(),
        vec![key("pop-a"), key("pop-b"), key("dialog"), key("toasts")]
    );
    assert_eq!(host.topmost(), Some(key("toasts")));
    assert_eq!(host.topmost_modal(), Some(key("dialog")));

    // 子浮层（层 popover=100）在父对话框（modal=200）之上：有效层值取父链最大者 200，打开顺序更晚。
    host.open(
        "select",
        OverlayOptions::popover().parent("dialog"),
        Some(rect(200.0, 200.0, 80.0, 32.0)),
        position_at(rect(200.0, 240.0, 160.0, 120.0)),
        OpenTrigger::Programmatic,
    )
    .expect("子浮层打开");
    host.show(&key("select"), &mut focus);
    assert_eq!(
        host.effective_order(),
        vec![
            key("pop-a"),
            key("pop-b"),
            key("dialog"),
            key("select"),
            key("toasts")
        ]
    );
    let select = host.info(&key("select")).expect("select 快照");
    assert_eq!(select.effective_layer, 200.0);
    assert_eq!(select.parent.as_ref(), Some(&key("dialog")));
    assert_eq!(select.order, 4);
    assert_eq!(
        host.chain(&key("select")),
        vec![key("select"), key("dialog")]
    );
    assert_eq!(host.descendants(&key("dialog")), vec![key("select")]);

    // 同层后开在上：pop-c（层 100）打开顺序晚于 pop-a/pop-b，但有效层值低于对话框与子浮层。
    host.open(
        "pop-c",
        OverlayOptions::popover(),
        None,
        position_at(rect(30.0, 30.0, 100.0, 100.0)),
        OpenTrigger::Programmatic,
    )
    .expect("pop-c 打开");
    assert_eq!(
        host.effective_order(),
        vec![
            key("pop-a"),
            key("pop-b"),
            key("pop-c"),
            key("dialog"),
            key("select"),
            key("toasts")
        ]
    );

    // 自定义层值决定顺序：popover=500 > toast=300 > modal=200；子浮层继承父链最大值。
    let mut custom = OverlayHost::new(LayerValues::new(0.0, 500.0, 200.0, 300.0));
    let mut focus2 = FocusModel::new();
    custom
        .open(
            "m",
            OverlayOptions::modal(),
            None,
            position_at(rect(0.0, 0.0, 10.0, 10.0)),
            OpenTrigger::Programmatic,
        )
        .expect("m");
    custom.show(&key("m"), &mut focus2);
    custom
        .open(
            "p",
            OverlayOptions::popover().parent("m"),
            None,
            position_at(rect(0.0, 0.0, 10.0, 10.0)),
            OpenTrigger::Programmatic,
        )
        .expect("p");
    custom.show(&key("p"), &mut focus2);
    custom
        .open(
            "t",
            OverlayOptions::toast().interactive(false),
            None,
            position_at(rect(0.0, 0.0, 10.0, 10.0)),
            OpenTrigger::Programmatic,
        )
        .expect("t");
    custom.show(&key("t"), &mut focus2);
    // p 有效层 = max(500, 200) = 500；t = 300；m = 200。
    assert_eq!(custom.effective_order(), vec![key("m"), key("t"), key("p")]);
    assert_eq!(host.layers(), LayerValues::DEFAULT);
    assert_eq!(OverlayHost::default().layers(), LayerValues::DEFAULT);
}

#[test]
fn modal_blocks_background_and_nested_child_inherits_input_chain() {
    let mut host = OverlayHost::new(LayerValues::DEFAULT);
    let mut focus = FocusModel::new();
    let pop_rect = rect(40.0, 74.0, 160.0, 120.0);
    open_shown(
        &mut host,
        &mut focus,
        "pop",
        OverlayOptions::popover(),
        Some(rect(40.0, 40.0, 80.0, 30.0)),
        position_at(pop_rect),
        OpenTrigger::Programmatic,
    );
    assert!(host.semantic_visible(&key("pop")));
    assert!(host.can_receive_input(&key("pop")));
    assert_eq!(
        host.pointer_target(Point::new(50.0, 80.0)),
        Some(key("pop"))
    );
    assert_eq!(host.pointer_target(Point::new(5.0, 5.0)), None);
    assert!(!host.background_inert());
    assert!(host.inert_overlays().is_empty());
    assert_eq!(host.interactive_overlays(), vec![key("pop")]);

    // 模态打开：背景非模态浮层对指针/键盘/AT 不可达。
    open_shown(
        &mut host,
        &mut focus,
        "dialog",
        OverlayOptions::modal(),
        None,
        position_at(rect(200.0, 100.0, 300.0, 200.0)),
        OpenTrigger::Programmatic,
    );
    assert!(host.background_inert());
    assert_eq!(host.topmost_modal(), Some(key("dialog")));
    assert!(!host.semantic_visible(&key("pop")));
    assert!(!host.accessible(&key("pop")));
    assert_eq!(host.inert_overlays(), vec![key("pop")]);
    assert!(!host.can_receive_input(&key("pop")));
    assert_eq!(host.pointer_target(Point::new(50.0, 80.0)), None);
    assert_eq!(
        host.pointer_target(Point::new(250.0, 150.0)),
        Some(key("dialog"))
    );
    assert_eq!(host.interactive_overlays(), vec![key("dialog")]);
    let pop_info = host.info(&key("pop")).expect("pop 快照");
    assert!(!pop_info.semantic_visible && !pop_info.can_receive_input);

    // 对话框内打开子浮层（Select 菜单）：仍在最上层模态子树内，输入链为 [dialog, select]。
    open_shown(
        &mut host,
        &mut focus,
        "select",
        OverlayOptions::popover().parent("dialog"),
        Some(rect(220.0, 130.0, 80.0, 30.0)),
        position_at(rect(220.0, 164.0, 160.0, 120.0)),
        OpenTrigger::Programmatic,
    );
    assert!(host.semantic_visible(&key("dialog")));
    assert!(host.semantic_visible(&key("select")));
    assert!(host.can_receive_input(&key("dialog")));
    assert!(host.can_receive_input(&key("select")));
    assert_eq!(
        host.interactive_overlays(),
        vec![key("dialog"), key("select")]
    );
    assert_eq!(
        host.pointer_target(Point::new(250.0, 180.0)),
        Some(key("select"))
    );
    assert_eq!(
        host.pointer_target(Point::new(450.0, 250.0)),
        Some(key("dialog"))
    );
    assert_eq!(host.inert_overlays(), vec![key("pop")]);

    // 关闭父浮层：先关闭子浮层（Programmatic），再关闭父（Escape）；每个只产生一个意图。
    let descendants = host.close_descendants(&key("dialog"), &mut focus);
    assert_eq!(
        descendants,
        vec![DismissIntent {
            overlay: key("select"),
            reason: DismissReason::Programmatic
        }]
    );
    assert_eq!(host.state(&key("select")), OverlayState::Closing);
    assert!(
        host.close_descendants(&key("dialog"), &mut focus)
            .is_empty()
    );
    let intent = host
        .request_dismiss(&key("dialog"), DismissReason::Escape, &mut focus)
        .expect("关闭对话框");
    assert_eq!(intent.reason, DismissReason::Escape);
    assert_eq!(host.state(&key("dialog")), OverlayState::Closing);
    assert_eq!(host.state(&key("select")), OverlayState::Closing);
    assert!(!host.background_inert());
    assert!(host.topmost_modal().is_none());
    // Closing 条目仍可绘制（有效顺序保留）但不可输入/语义不可见，随后退场结束移除。
    assert!(!host.can_receive_input(&key("select")));
    assert!(!host.semantic_visible(&key("select")));
    assert_eq!(host.inert_overlays(), vec![key("dialog"), key("select")]);
    // pop 重新可访问/可输入。
    assert!(host.semantic_visible(&key("pop")));
    assert!(host.can_receive_input(&key("pop")));
    assert_eq!(
        host.pointer_target(Point::new(50.0, 80.0)),
        Some(key("pop"))
    );
    assert!(host.finish_close(&key("select")));
    assert!(host.finish_close(&key("dialog")));
    assert_eq!(host.effective_order(), vec![key("pop")]);
    assert_eq!(host.state(&key("dialog")), OverlayState::Closed);
    assert_eq!(host.info(&key("dialog")), None);
}

#[test]
fn nested_modals_expose_only_topmost_subtree() {
    let mut host = OverlayHost::new(LayerValues::DEFAULT);
    let mut focus = FocusModel::new();
    let m1_rect = rect(100.0, 100.0, 300.0, 200.0);
    open_shown(
        &mut host,
        &mut focus,
        "m1",
        OverlayOptions::modal(),
        None,
        position_at(m1_rect),
        OpenTrigger::Programmatic,
    );
    open_shown(
        &mut host,
        &mut focus,
        "m1-child",
        OverlayOptions::popover().parent("m1"),
        None,
        position_at(rect(120.0, 140.0, 120.0, 80.0)),
        OpenTrigger::Programmatic,
    );
    open_shown(
        &mut host,
        &mut focus,
        "m2",
        OverlayOptions::modal().parent("m1"),
        None,
        position_at(rect(150.0, 120.0, 240.0, 160.0)),
        OpenTrigger::Programmatic,
    );
    // 最上层模态是 m2：只有 m2 子树可访问，m1 与 m1-child 都不在 m2 子树中。
    assert_eq!(host.topmost_modal(), Some(key("m2")));
    assert_eq!(
        host.effective_order(),
        vec![key("m1"), key("m1-child"), key("m2")]
    );
    assert!(host.semantic_visible(&key("m2")));
    assert!(!host.semantic_visible(&key("m1")));
    assert!(!host.semantic_visible(&key("m1-child")));
    assert_eq!(host.inert_overlays(), vec![key("m1"), key("m1-child")]);
    assert_eq!(host.interactive_overlays(), vec![key("m2")]);
    assert_eq!(
        host.pointer_target(Point::new(160.0, 160.0)),
        Some(key("m2"))
    );
    assert_eq!(host.pointer_target(Point::new(105.0, 105.0)), None);

    // 关闭 m2：m1 子树恢复可访问与输入。
    host.request_dismiss(&key("m2"), DismissReason::Programmatic, &mut focus);
    assert_eq!(host.topmost_modal(), Some(key("m1")));
    assert!(host.semantic_visible(&key("m1")));
    assert!(host.semantic_visible(&key("m1-child")));
    assert!(!host.semantic_visible(&key("m2")));
    assert_eq!(
        host.interactive_overlays(),
        vec![key("m1"), key("m1-child")]
    );
    assert_eq!(
        host.pointer_target(Point::new(130.0, 160.0)),
        Some(key("m1-child"))
    );
    host.finish_close(&key("m2"));
}

#[test]
fn toast_is_independent_of_modal_chain_and_info_toast_stays_announced() {
    let mut host = OverlayHost::new(LayerValues::DEFAULT);
    let mut focus = FocusModel::new();
    open_shown(
        &mut host,
        &mut focus,
        "pop",
        OverlayOptions::popover(),
        None,
        position_at(rect(100.0, 100.0, 200.0, 100.0)),
        OpenTrigger::Programmatic,
    );
    open_shown(
        &mut host,
        &mut focus,
        "toasts",
        OverlayOptions::toast().interactive(false),
        None,
        position_at(rect(600.0, 450.0, 150.0, 100.0)),
        OpenTrigger::Programmatic,
    );
    // 无模态：非交互信息型 Toast 语义可见但不可接收输入（点击穿透）；可交互 Toast 才进入指针命中。
    assert!(host.semantic_visible(&key("toasts")));
    assert!(!host.can_receive_input(&key("toasts")));
    assert_eq!(host.pointer_target(Point::new(650.0, 500.0)), None);
    assert_eq!(
        host.pointer_target(Point::new(150.0, 150.0)),
        Some(key("pop"))
    );

    assert!(host.set_interactive(&key("toasts"), true));
    assert!(host.can_receive_input(&key("toasts")));
    assert_eq!(
        host.pointer_target(Point::new(650.0, 500.0)),
        Some(key("toasts"))
    );
    assert_eq!(host.interactive_overlays(), vec![key("pop"), key("toasts")]);
    // 点在 Toast 表面不是 popover 的外部点击（Toast 独立显示、不误关后面的浮层）。
    assert!(
        host.outside_press(Point::new(650.0, 500.0), 1, &mut focus)
            .is_none()
    );
    assert_eq!(host.state(&key("pop")), OverlayState::Open);

    // 模态打开：可交互 Toast 不可见/不可接收（运行时由 Toast 宿主暂缓，并把区域设为非交互）。
    open_shown(
        &mut host,
        &mut focus,
        "dialog",
        OverlayOptions::modal(),
        None,
        position_at(rect(100.0, 100.0, 300.0, 200.0)),
        OpenTrigger::Programmatic,
    );
    assert!(host.semantic_visible(&key("dialog")));
    assert!(!host.semantic_visible(&key("pop")));
    assert!(!host.semantic_visible(&key("toasts")));
    assert!(!host.can_receive_input(&key("toasts")));
    assert_eq!(host.pointer_target(Point::new(650.0, 500.0)), None);
    assert_eq!(host.inert_overlays(), vec![key("pop"), key("toasts")]);

    // 切回非交互（模态下只显示信息型 Toast）：Toast 独立于模态链，仍语义可见（播报），但仍不可交互。
    assert!(host.set_interactive(&key("toasts"), false));
    assert!(host.semantic_visible(&key("toasts")));
    assert!(!host.can_receive_input(&key("toasts")));
    assert_eq!(host.inert_overlays(), vec![key("pop")]);
    assert_eq!(host.pointer_target(Point::new(650.0, 500.0)), None);
    assert_eq!(
        host.pointer_target(Point::new(110.0, 110.0)),
        Some(key("dialog"))
    );
    assert!(!host.set_interactive(&key("missing"), true));
}

#[test]
fn lifecycle_opening_open_closing_finish_and_interrupt_reopen() {
    let mut host = OverlayHost::new(LayerValues::DEFAULT);
    let mut focus = FocusModel::new();
    let anchor = rect(100.0, 100.0, 80.0, 32.0);
    let position = position_at(rect(100.0, 136.0, 200.0, 120.0));
    let open = OpenTrigger::Pointer { press_sequence: 5 };

    assert!(
        host.open(
            "pop",
            OverlayOptions::popover(),
            Some(anchor),
            position,
            open
        )
        .expect("打开")
    );
    assert_eq!(host.state(&key("pop")), OverlayState::Opening);
    let info = host.info(&key("pop")).expect("快照");
    assert_eq!(info.order, 0);
    assert_eq!(info.dismiss_reason, None);
    assert_eq!(info.open_trigger, open);
    assert!(!info.semantic_visible);
    assert!(!info.can_receive_input);
    assert_eq!(host.inert_overlays(), vec![key("pop")]);
    assert_eq!(host.pointer_target(Point::new(150.0, 200.0)), None);
    assert_eq!(host.effective_order(), vec![key("pop")]);
    // Opening 期间 show 建立 Open 与焦点/语义同步点。
    assert!(host.show(&key("pop"), &mut focus));
    assert_eq!(host.state(&key("pop")), OverlayState::Open);
    assert!(!host.show(&key("pop"), &mut focus));
    assert!(host.semantic_visible(&key("pop")));
    assert!(host.can_receive_input(&key("pop")));
    assert_eq!(
        host.pointer_target(Point::new(150.0, 200.0)),
        Some(key("pop"))
    );

    // 幂等 open：不重复实例、不重置 order/触发来源/策略，只写回最新锚点与定位。
    let moved = position_at(rect(60.0, 90.0, 160.0, 120.0));
    let again = host
        .open(
            "pop",
            OverlayOptions::popover().dismiss_on_outside_press(false),
            Some(rect(60.0, 54.0, 80.0, 32.0)),
            moved,
            OpenTrigger::Keyboard,
        )
        .expect("幂等打开");
    assert!(!again);
    let info = host.info(&key("pop")).expect("快照");
    assert_eq!(info.state, OverlayState::Open);
    assert_eq!(info.order, 0);
    assert_eq!(info.open_trigger, open);
    assert!(info.dismiss_on_outside_press, "幂等 open 不改关闭策略");
    assert_eq!(info.anchor, Some(rect(60.0, 54.0, 80.0, 32.0)));
    assert_eq!(info.position.rect, moved.rect);
    assert_eq!(host.effective_order().len(), 1);

    // 请求关闭：进入 Closing、记录原因；同一周期只返回一个意图。
    let intent = host
        .request_dismiss(&key("pop"), DismissReason::OutsidePress, &mut focus)
        .expect("关闭意图");
    assert_eq!(
        intent,
        DismissIntent {
            overlay: key("pop"),
            reason: DismissReason::OutsidePress
        }
    );
    assert_eq!(host.state(&key("pop")), OverlayState::Closing);
    let info = host.info(&key("pop")).expect("快照");
    assert_eq!(info.dismiss_reason, Some(DismissReason::OutsidePress));
    assert!(!info.semantic_visible && !info.can_receive_input);
    assert!(!host.show(&key("pop"), &mut focus));
    assert!(
        host.request_dismiss(&key("pop"), DismissReason::Programmatic, &mut focus)
            .is_none()
    );
    assert!(
        host.outside_press(Point::new(500.0, 500.0), 9, &mut focus)
            .is_none()
    );
    assert_eq!(host.inert_overlays(), vec![key("pop")]);
    // 退场结束才移除。
    assert!(host.finish_close(&key("pop")));
    assert!(!host.finish_close(&key("pop")));
    assert_eq!(host.state(&key("pop")), OverlayState::Closed);
    assert_eq!(host.info(&key("pop")), None);
    assert!(host.effective_order().is_empty());
    assert!(
        host.request_dismiss(&key("pop"), DismissReason::Programmatic, &mut focus)
            .is_none()
    );

    // 关闭后再打开：新的打开周期、新的顺序。
    assert!(
        host.open(
            "pop",
            OverlayOptions::popover(),
            None,
            moved,
            OpenTrigger::Keyboard
        )
        .expect("重开")
    );
    let info = host.info(&key("pop")).expect("快照");
    assert_eq!(info.state, OverlayState::Opening);
    assert_eq!(info.order, 1);
    assert_eq!(info.dismiss_reason, None);
    assert_eq!(info.open_trigger, OpenTrigger::Keyboard);
    assert_eq!(info.anchor, None);
    assert!(host.show(&key("pop"), &mut focus));

    // 关闭（Closing）后中断退场再打开：不叠加实例、不泄漏计时器/监听；取新顺序、清原因、换触发来源。
    host.request_dismiss(&key("pop"), DismissReason::Programmatic, &mut focus)
        .expect("关闭");
    assert_eq!(host.state(&key("pop")), OverlayState::Closing);
    let reopened = host
        .open(
            "pop",
            OverlayOptions::popover(),
            Some(anchor),
            position,
            OpenTrigger::Pointer { press_sequence: 9 },
        )
        .expect("中断重开");
    assert!(reopened);
    let info = host.info(&key("pop")).expect("快照");
    assert_eq!(info.state, OverlayState::Opening);
    assert_eq!(info.order, 2);
    assert_eq!(info.dismiss_reason, None);
    assert_eq!(
        info.open_trigger,
        OpenTrigger::Pointer { press_sequence: 9 }
    );
    assert_eq!(host.effective_order().len(), 1, "不叠加实例");
    assert!(!host.finish_close(&key("pop")));
    assert!(host.show(&key("pop"), &mut focus));
    assert_eq!(host.state(&key("pop")), OverlayState::Open);
    // 防误触：打开那次 press（序列 9）的释放不算外部点击；新序列 10 才算。
    assert!(
        host.outside_press(Point::new(500.0, 500.0), 9, &mut focus)
            .is_none()
    );
    let intent = host
        .outside_press(Point::new(500.0, 500.0), 10, &mut focus)
        .expect("外部点击");
    assert_eq!(intent.reason, DismissReason::OutsidePress);
}
