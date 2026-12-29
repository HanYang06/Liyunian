//! `overlays_host` 的 `dismiss_and_outside` 测试组（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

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
