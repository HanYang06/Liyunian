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

#[test]
fn invalid_open_configurations_are_rejected_with_readable_errors() {
    let mut host = OverlayHost::new(LayerValues::DEFAULT);
    let position = position_at(rect(0.0, 0.0, 10.0, 10.0));
    let bad = |host: &mut OverlayHost, name: &str, options: OverlayOptions| {
        host.open(name, options, None, position, OpenTrigger::Programmatic)
            .expect_err("应校验失败")
            .message()
            .to_owned()
    };
    assert_eq!(
        bad(&mut host, "", OverlayOptions::popover()),
        "浮层 key 不能为空"
    );
    assert_eq!(
        bad(&mut host, "   ", OverlayOptions::popover()),
        "浮层 key 不能为空"
    );
    assert_eq!(
        bad(
            &mut host,
            "child",
            OverlayOptions::popover().parent("missing")
        ),
        "浮层「child」的父浮层「missing」不存在"
    );
    assert_eq!(
        bad(&mut host, "self", OverlayOptions::popover().parent("self")),
        "浮层「self」不能把自己设为父浮层"
    );
    assert_eq!(
        bad(
            &mut host,
            "bad",
            OverlayOptions::popover().focus(OverlayFocusPolicy::new().trap(true))
        ),
        "浮层「bad」的模态性必须与焦点陷阱一致：模态浮层启用 trap，非模态浮层不启用 trap"
    );
    assert_eq!(
        bad(
            &mut host,
            "bad2",
            OverlayOptions::modal().focus(OverlayFocusPolicy::new().trap(false))
        ),
        "浮层「bad2」的模态性必须与焦点陷阱一致：模态浮层启用 trap，非模态浮层不启用 trap"
    );
    assert!(host.effective_order().is_empty(), "失败的打开不改动宿主");

    // 合法父链与成环检测。
    host.open(
        "a",
        OverlayOptions::popover(),
        None,
        position,
        OpenTrigger::Programmatic,
    )
    .expect("a");
    host.open(
        "b",
        OverlayOptions::popover().parent("a"),
        None,
        position,
        OpenTrigger::Programmatic,
    )
    .expect("b");
    let err = host
        .open(
            "a",
            OverlayOptions::popover().parent("b"),
            None,
            position,
            OpenTrigger::Programmatic,
        )
        .expect_err("成环");
    assert_eq!(
        err.message(),
        "浮层「a」的父链成环：父浮层「b」位于它的子树中"
    );
    assert_eq!(host.state(&key("a")), OverlayState::Opening);
    assert_eq!(host.effective_order(), vec![key("a"), key("b")]);

    // 缺省选项：Modal 层模态+陷阱；Popover 非模态；Toast 层不响应 Esc/外点/锚点丢失；Tooltip 不可交互。
    let modal = OverlayOptions::new(OverlayLayer::Modal);
    assert!(
        modal.is_modal() && modal.focus_policy().is_trap() && modal.layer() == OverlayLayer::Modal
    );
    assert_eq!(OverlayOptions::modal(), modal);
    let popover = OverlayOptions::popover();
    assert!(!popover.is_modal() && !popover.focus_policy().is_trap());
    assert!(popover.dismisses_on_escape() && popover.dismisses_on_outside_press());
    assert!(popover.closes_on_anchor_lost() && popover.is_interactive());
    let toast = OverlayOptions::toast();
    assert!(!toast.is_modal() && toast.layer() == OverlayLayer::Toast);
    assert!(!toast.dismisses_on_escape() && !toast.dismisses_on_outside_press());
    assert!(!toast.closes_on_anchor_lost() && !toast.focus_policy().moves_focus());
    assert!(toast.is_interactive());
    let tooltip = OverlayOptions::tooltip();
    assert!(!tooltip.is_interactive() && !tooltip.dismisses_on_outside_press());
    assert!(!tooltip.focus_policy().moves_focus() && !tooltip.focus_policy().is_trap());
}

#[test]
fn dismiss_policies_and_all_reasons_produce_single_intent() {
    let anchor = rect(100.0, 100.0, 80.0, 32.0);
    let position = position_at(rect(100.0, 136.0, 200.0, 120.0));
    // 每个原因都能在允许策略下产生意图并记录原因。
    for reason in DismissReason::ALL {
        let mut host = OverlayHost::new(LayerValues::DEFAULT);
        let mut focus = FocusModel::new();
        open_shown(
            &mut host,
            &mut focus,
            "pop",
            OverlayOptions::popover(),
            Some(anchor),
            position,
            OpenTrigger::Programmatic,
        );
        let intent = host
            .request_dismiss(&key("pop"), reason, &mut focus)
            .expect("关闭意图");
        assert_eq!(
            intent,
            DismissIntent {
                overlay: key("pop"),
                reason
            }
        );
        assert_eq!(host.state(&key("pop")), OverlayState::Closing);
        assert_eq!(
            host.info(&key("pop")).expect("快照").dismiss_reason,
            Some(reason)
        );
        // 同一周期重复请求（任何原因）都不再产生意图。
        for other in DismissReason::ALL {
            assert!(
                host.request_dismiss(&key("pop"), other, &mut focus)
                    .is_none()
            );
        }
    }

    // Escape / OutsidePress / AnchorLost 分别受策略约束：关闭后请求返回 None 且状态不变。
    let cases = [
        (
            OverlayOptions::popover().dismiss_on_escape(false),
            DismissReason::Escape,
        ),
        (
            OverlayOptions::popover().dismiss_on_outside_press(false),
            DismissReason::OutsidePress,
        ),
        (
            OverlayOptions::popover().close_on_anchor_lost(false),
            DismissReason::AnchorLost,
        ),
    ];
    for (options, blocked) in cases {
        let mut host = OverlayHost::new(LayerValues::DEFAULT);
        let mut focus = FocusModel::new();
        open_shown(
            &mut host,
            &mut focus,
            "pop",
            options,
            Some(anchor),
            position,
            OpenTrigger::Programmatic,
        );
        assert!(
            host.request_dismiss(&key("pop"), blocked, &mut focus)
                .is_none()
        );
        assert_eq!(host.state(&key("pop")), OverlayState::Open);
        // 其余不依赖该策略的原因仍可关闭。
        let allowed = match blocked {
            DismissReason::Escape => DismissReason::TriggerActivated,
            _ => DismissReason::CloseButton,
        };
        assert_eq!(
            host.request_dismiss(&key("pop"), allowed, &mut focus)
                .expect("其他原因")
                .reason,
            allowed
        );
    }

    // TriggerActivated / CloseButton / Programmatic 在三个策略全部关闭时仍允许。
    let mut host = OverlayHost::new(LayerValues::DEFAULT);
    let mut focus = FocusModel::new();
    for (idx, reason) in [
        DismissReason::TriggerActivated,
        DismissReason::CloseButton,
        DismissReason::Programmatic,
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("p{idx}");
        host.open(
            name.as_str(),
            OverlayOptions::popover()
                .dismiss_on_escape(false)
                .dismiss_on_outside_press(false)
                .close_on_anchor_lost(false),
            Some(anchor),
            position,
            OpenTrigger::Programmatic,
        )
        .expect("打开");
        host.show(&key(&name), &mut focus);
        let intent = host
            .request_dismiss(&key(&name), reason, &mut focus)
            .expect("无条件允许的原因");
        assert_eq!(intent.reason, reason);
        host.finish_close(&key(&name));
    }
    // 模态禁用 Esc：request_dismiss(Escape) 返回 None（KeyDispatcher 仍吞掉 Esc，见焦点测试）。
    host.open(
        "dialog",
        OverlayOptions::modal().dismiss_on_escape(false),
        None,
        position,
        OpenTrigger::Programmatic,
    )
    .expect("模态打开");
    host.show(&key("dialog"), &mut focus);
    assert!(
        host.request_dismiss(&key("dialog"), DismissReason::Escape, &mut focus)
            .is_none()
    );
    assert_eq!(host.state(&key("dialog")), OverlayState::Open);
}

#[test]
fn outside_press_anti_misclick_anchor_toggle_and_modal_scrim() {
    let mut host = OverlayHost::new(LayerValues::DEFAULT);
    let mut focus = FocusModel::new();
    let anchor = rect(100.0, 100.0, 80.0, 32.0);
    let position = position_at(rect(100.0, 136.0, 200.0, 120.0));

    // 指针打开的 popover：打开那次 press 的按下/释放（同序列）在外部/锚点上都不算外部点击。
    host.open(
        "pop",
        OverlayOptions::popover(),
        Some(anchor),
        position,
        OpenTrigger::Pointer { press_sequence: 5 },
    )
    .expect("open");
    host.show(&key("pop"), &mut focus);
    assert!(
        host.outside_press(Point::new(500.0, 500.0), 5, &mut focus)
            .is_none()
    );
    assert!(
        host.outside_press(Point::new(110.0, 110.0), 5, &mut focus)
            .is_none()
    );
    // 内容内部（新序列）：不是外部点击。
    assert!(
        host.outside_press(Point::new(150.0, 200.0), 6, &mut focus)
            .is_none()
    );
    // 新序列点在锚点：TriggerActivated 切换关闭。
    let intent = host
        .outside_press(Point::new(110.0, 110.0), 6, &mut focus)
        .expect("锚点切换关闭");
    assert_eq!(
        intent,
        DismissIntent {
            overlay: key("pop"),
            reason: DismissReason::TriggerActivated
        }
    );
    // 已 Closing：再次外部点击不再产生意图（无重复关闭事件），也不叠加。
    assert!(
        host.outside_press(Point::new(500.0, 500.0), 7, &mut focus)
            .is_none()
    );
    assert!(
        host.outside_press(Point::new(110.0, 110.0), 7, &mut focus)
            .is_none()
    );
    host.finish_close(&key("pop"));

    // 程序化打开：新序列点在外部 → OutsidePress；点在锚点 → TriggerActivated。
    host.open(
        "pop2",
        OverlayOptions::popover(),
        Some(anchor),
        position,
        OpenTrigger::Programmatic,
    )
    .expect("open");
    host.show(&key("pop2"), &mut focus);
    let intent = host
        .outside_press(Point::new(500.0, 500.0), 1, &mut focus)
        .expect("外部点击关闭");
    assert_eq!(intent.reason, DismissReason::OutsidePress);
    host.finish_close(&key("pop2"));

    // 非模态但策略禁止外部点击：不关闭。
    host.open(
        "pop3",
        OverlayOptions::popover().dismiss_on_outside_press(false),
        Some(anchor),
        position,
        OpenTrigger::Programmatic,
    )
    .expect("open");
    host.show(&key("pop3"), &mut focus);
    assert!(
        host.outside_press(Point::new(500.0, 500.0), 2, &mut focus)
            .is_none()
    );
    assert_eq!(host.state(&key("pop3")), OverlayState::Open);
    host.request_dismiss(&key("pop3"), DismissReason::Programmatic, &mut focus);
    host.finish_close(&key("pop3"));

    // 模态：打开它的同一次 press 不把遮罩点击转成关闭；新序列点遮罩（包括背景锚点矩形）→ OutsidePress。
    let dialog_anchor = rect(300.0, 300.0, 100.0, 32.0);
    let dialog_pos = position_at(rect(200.0, 120.0, 320.0, 160.0));
    host.open(
        "dialog",
        OverlayOptions::modal(),
        Some(dialog_anchor),
        dialog_pos,
        OpenTrigger::Pointer { press_sequence: 11 },
    )
    .expect("模态打开");
    host.show(&key("dialog"), &mut focus);
    assert!(
        host.outside_press(Point::new(600.0, 50.0), 11, &mut focus)
            .is_none()
    );
    let intent = host
        .outside_press(Point::new(350.0, 310.0), 12, &mut focus)
        .expect("遮罩点击");
    assert_eq!(intent.reason, DismissReason::OutsidePress);
    assert_eq!(host.state(&key("dialog")), OverlayState::Closing);
    host.finish_close(&key("dialog"));

    // 模态禁止点遮罩关闭：外部点击不关闭，内容内部点击也不算外部；Esc/程序化仍可关闭。
    host.open(
        "dialog2",
        OverlayOptions::modal().dismiss_on_outside_press(false),
        None,
        dialog_pos,
        OpenTrigger::Programmatic,
    )
    .expect("模态打开");
    host.show(&key("dialog2"), &mut focus);
    assert!(
        host.outside_press(Point::new(600.0, 50.0), 13, &mut focus)
            .is_none()
    );
    assert!(
        host.outside_press(Point::new(210.0, 130.0), 14, &mut focus)
            .is_none()
    );
    assert_eq!(host.state(&key("dialog2")), OverlayState::Open);
    let intent = host
        .request_dismiss(&key("dialog2"), DismissReason::Escape, &mut focus)
        .expect("Esc 关闭");
    assert_eq!(intent.reason, DismissReason::Escape);
}

#[test]
fn anchor_lost_reposition_and_set_interactive_semantics() {
    let mut host = OverlayHost::new(LayerValues::DEFAULT);
    let mut focus = FocusModel::new();
    let anchor = rect(100.0, 100.0, 80.0, 32.0);
    let position = position_at(rect(100.0, 136.0, 200.0, 120.0));
    open_shown(
        &mut host,
        &mut focus,
        "pop",
        OverlayOptions::popover(),
        Some(anchor),
        position,
        OpenTrigger::Programmatic,
    );
    // 重新定位：不改状态、顺序、焦点与触发来源。
    let new_anchor = rect(120.0, 140.0, 80.0, 32.0);
    let new_position = position_at(rect(120.0, 176.0, 180.0, 100.0));
    assert!(host.reposition(&key("pop"), Some(new_anchor), new_position));
    let info = host.info(&key("pop")).expect("快照");
    assert_eq!(info.anchor, Some(new_anchor));
    assert_eq!(info.position.rect, new_position.rect);
    assert_eq!(info.state, OverlayState::Open);
    assert_eq!(info.order, 0);
    assert_eq!(info.open_trigger, OpenTrigger::Programmatic);
    assert!(host.reposition(&key("pop"), None, new_position));
    assert_eq!(host.info(&key("pop")).expect("快照").anchor, None);
    assert!(!host.reposition(&key("missing"), None, new_position));

    // 锚点丢失：默认以 AnchorLost 关闭；Closing 后不再有意图。
    assert!(host.reposition(&key("pop"), Some(new_anchor), new_position));
    let intent = host
        .anchor_lost(&key("pop"), &mut focus)
        .expect("锚点丢失关闭");
    assert_eq!(
        intent,
        DismissIntent {
            overlay: key("pop"),
            reason: DismissReason::AnchorLost
        }
    );
    assert!(host.anchor_lost(&key("pop"), &mut focus).is_none());
    // Closing 中仍可更新定位（退场动画期间锚点/视口变化不改变状态）。
    assert!(host.reposition(&key("pop"), None, position_at(rect(10.0, 10.0, 50.0, 50.0))));
    assert_eq!(host.state(&key("pop")), OverlayState::Closing);
    host.finish_close(&key("pop"));

    // 没有记录锚点：不产生 AnchorLost。
    host.open(
        "p2",
        OverlayOptions::popover(),
        None,
        position,
        OpenTrigger::Programmatic,
    )
    .expect("open");
    host.show(&key("p2"), &mut focus);
    assert!(host.anchor_lost(&key("p2"), &mut focus).is_none());
    host.request_dismiss(&key("p2"), DismissReason::Programmatic, &mut focus);
    host.finish_close(&key("p2"));

    // 策略关闭锚点丢失关闭：不关闭。
    host.open(
        "p3",
        OverlayOptions::popover().close_on_anchor_lost(false),
        Some(anchor),
        position,
        OpenTrigger::Programmatic,
    )
    .expect("open");
    host.show(&key("p3"), &mut focus);
    assert!(host.anchor_lost(&key("p3"), &mut focus).is_none());
    assert_eq!(host.state(&key("p3")), OverlayState::Open);

    // set_interactive 切换可接收指针（Toast 区域按模态/可交互 Toast 存在性切换）。
    assert!(host.set_interactive(&key("p3"), false));
    assert!(!host.info(&key("p3")).expect("快照").interactive);
    assert!(!host.can_receive_input(&key("p3")));
    assert!(host.set_interactive(&key("p3"), true));
    assert!(host.can_receive_input(&key("p3")));
    assert!(!host.set_interactive(&key("missing"), true));
}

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
