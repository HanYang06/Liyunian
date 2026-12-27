#![allow(
    clippy::doc_markdown,
    clippy::assert_is_empty,
    clippy::float_cmp,
    clippy::too_many_lines
)]
//! 指针状态机测试：hover/pressed 独立、按下释放内外、指针捕获跨出、取消/捕获丢失、拖拽阈值、禁用与卸载（纯 CPU）。

use gelv_ui::focus::{
    DRAG_THRESHOLD_DEFAULT, PointerButton, PointerEvent, PointerEventOut, PointerHit, PointerModel,
    PointerOptions, PointerStyle, PointerTargetId,
};
use gelv_ui::geometry::Point;

fn pid(key: &str) -> PointerTargetId {
    PointerTargetId::new(key)
}

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn hit(key: &str) -> PointerHit {
    PointerHit::new(key)
}

fn has(outcome: &gelv_ui::focus::PointerOutcome, expected: &PointerEventOut) -> bool {
    outcome.events.contains(expected)
}

fn has_activate(outcome: &gelv_ui::focus::PointerOutcome) -> bool {
    outcome
        .events
        .iter()
        .any(|event| matches!(event, PointerEventOut::Activate { .. }))
}

#[test]
fn hover_press_release_inside_activates_and_outside_release_cancels() {
    let mut model = PointerModel::new();
    assert_eq!(model.pointer_style(), PointerStyle::Default);
    assert!(model.hovered().is_none() && model.pressed().is_none() && model.captured().is_none());

    // 指针进入可交互目标：hover 出现、样式可点击；hover 不等于 pressed。
    let outcome = model.handle(PointerEvent::Move {
        position: pt(5.0, 5.0),
        hit: Some(hit("a")),
    });
    assert_eq!(model.hovered(), Some(&pid("a")));
    assert_eq!(model.pointer_style(), PointerStyle::Clickable);
    assert_eq!(
        outcome.events,
        vec![
            PointerEventOut::HoverEnter { target: pid("a") },
            PointerEventOut::StyleChanged(PointerStyle::Clickable),
        ]
    );
    assert!(model.pressed().is_none(), "hover 不隐含 pressed");
    assert_eq!(model.last_position(), Some(pt(5.0, 5.0)));

    // 按下：同一事务取得捕获；可聚焦目标请求焦点；pressed 成立。
    let outcome = model.handle(PointerEvent::Down {
        position: pt(5.0, 5.0),
        button: PointerButton::Primary,
        hit: Some(hit("a")),
    });
    assert_eq!(model.pressed(), Some(&pid("a")));
    assert_eq!(
        model.captured().map(|capture| capture.target.clone()),
        Some(pid("a"))
    );
    assert_eq!(
        model.captured().map(|capture| capture.button),
        Some(PointerButton::Primary)
    );
    assert!(has(
        &outcome,
        &PointerEventOut::Press {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::CaptureAcquired {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::FocusRequest { target: pid("a") }
    ));
    assert!(!has_activate(&outcome));

    // 在目标内释放：Release + Activate + CaptureReleased，事务结束但 hover 保持。
    let outcome = model.handle(PointerEvent::Up {
        position: pt(6.0, 5.0),
        button: PointerButton::Primary,
        hit: Some(hit("a")),
    });
    assert!(has(
        &outcome,
        &PointerEventOut::Activate {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::Release {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::CaptureReleased {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    assert!(model.captured().is_none() && model.pressed().is_none());
    assert_eq!(model.hovered(), Some(&pid("a")));

    // 拖出按钮：hover 清除、pressed 视觉清除但捕获保留；控件外释放取消激活并释放捕获。
    let _ = model.handle(PointerEvent::Down {
        position: pt(5.0, 5.0),
        button: PointerButton::Primary,
        hit: Some(hit("a")),
    });
    let outcome = model.handle(PointerEvent::Move {
        position: pt(50.0, 5.0),
        hit: None,
    });
    assert_eq!(model.hovered(), None);
    assert!(model.pressed().is_none(), "拖出按钮后 pressed 视觉清除");
    assert!(has(
        &outcome,
        &PointerEventOut::HoverLeave { target: pid("a") }
    ));
    assert!(model.captured().is_some(), "捕获保留到释放");
    assert_eq!(model.pointer_style(), PointerStyle::Default);
    let outcome = model.handle(PointerEvent::Up {
        position: pt(50.0, 5.0),
        button: PointerButton::Primary,
        hit: None,
    });
    assert!(model.captured().is_none() && model.pressed().is_none());
    assert!(
        !has_activate(&outcome),
        "控件外释放取消激活：拖出按钮后释放不触发"
    );
    assert!(has(
        &outcome,
        &PointerEventOut::Release {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::CaptureReleased {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));

    // 拖出后再回到原目标：pressed 视觉恢复（补发 Press），释放仍激活。
    let _ = model.handle(PointerEvent::Down {
        position: pt(5.0, 5.0),
        button: PointerButton::Primary,
        hit: Some(hit("a")),
    });
    let _ = model.handle(PointerEvent::Move {
        position: pt(50.0, 5.0),
        hit: None,
    });
    let outcome = model.handle(PointerEvent::Move {
        position: pt(5.0, 5.0),
        hit: Some(hit("a")),
    });
    assert!(has(
        &outcome,
        &PointerEventOut::HoverEnter { target: pid("a") }
    ));
    assert!(
        has(
            &outcome,
            &PointerEventOut::Press {
                target: pid("a"),
                button: PointerButton::Primary
            }
        ),
        "重新进入捕获目标恢复 pressed 视觉"
    );
    assert_eq!(model.pressed(), Some(&pid("a")));
    let outcome = model.handle(PointerEvent::Up {
        position: pt(5.0, 5.0),
        button: PointerButton::Primary,
        hit: Some(hit("a")),
    });
    assert!(has(
        &outcome,
        &PointerEventOut::Activate {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
}

#[test]
fn pointer_capture_keeps_transaction_across_leave_and_cancel_or_capture_lost_never_activates() {
    let mut model = PointerModel::new();
    // 按下后指针离开窗口：hover 清除、捕获与事务保留，窗口外的 move/up 仍送给原目标。
    let _ = model.handle(PointerEvent::Move {
        position: pt(4.0, 4.0),
        hit: Some(hit("a")),
    });
    let _ = model.handle(PointerEvent::Down {
        position: pt(4.0, 4.0),
        button: PointerButton::Primary,
        hit: Some(hit("a")),
    });
    let outcome = model.handle(PointerEvent::Leave);
    assert_eq!(model.hovered(), None);
    assert!(model.pressed().is_none());
    assert!(has(
        &outcome,
        &PointerEventOut::HoverLeave { target: pid("a") }
    ));
    assert!(model.captured().is_some(), "离开窗口不释放捕获");
    let outcome = model.handle(PointerEvent::Move {
        position: pt(-40.0, -10.0),
        hit: None,
    });
    assert!(outcome.events.is_empty(), "窗口外移动没有 hover 变化");
    assert_eq!(model.last_position(), Some(pt(-40.0, -10.0)));
    let outcome = model.handle(PointerEvent::Up {
        position: pt(-40.0, -10.0),
        button: PointerButton::Primary,
        hit: None,
    });
    assert!(!has_activate(&outcome), "窗口外释放取消激活");
    assert!(has(
        &outcome,
        &PointerEventOut::Release {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::CaptureReleased {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    assert!(model.captured().is_none());

    // Cancel：释放捕获、取消交互、不补发激活与 Release。
    let _ = model.handle(PointerEvent::Move {
        position: pt(4.0, 4.0),
        hit: Some(hit("a")),
    });
    let _ = model.handle(PointerEvent::Down {
        position: pt(4.0, 4.0),
        button: PointerButton::Primary,
        hit: Some(hit("a")),
    });
    let outcome = model.handle(PointerEvent::Cancel);
    assert!(has(
        &outcome,
        &PointerEventOut::CancelInteraction {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::CaptureReleased {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    assert!(!has_activate(&outcome), "取消不产生激活");
    assert!(
        !outcome
            .events
            .iter()
            .any(|event| matches!(event, PointerEventOut::Release { .. }))
    );
    assert!(model.captured().is_none() && model.pressed().is_none());
    assert_eq!(
        model.hovered(),
        Some(&pid("a")),
        "取消事务不清除 hover（指针仍在该目标上）"
    );

    // 捕获丢失：按取消处理，不补发激活。
    let _ = model.handle(PointerEvent::Down {
        position: pt(4.0, 4.0),
        button: PointerButton::Primary,
        hit: Some(hit("a")),
    });
    let outcome = model.handle(PointerEvent::CaptureLost);
    assert!(has(
        &outcome,
        &PointerEventOut::CancelInteraction {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::CaptureReleased {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    assert!(!has_activate(&outcome), "捕获丢失不补发激活");
    assert!(model.captured().is_none());

    // 窗口失焦：清 hover、取消事务、释放捕获、样式回默认。
    let _ = model.handle(PointerEvent::Move {
        position: pt(4.0, 4.0),
        hit: Some(hit("a")),
    });
    let _ = model.handle(PointerEvent::Down {
        position: pt(4.0, 4.0),
        button: PointerButton::Primary,
        hit: Some(hit("a")),
    });
    let outcome = model.handle(PointerEvent::WindowBlur);
    assert!(has(
        &outcome,
        &PointerEventOut::HoverLeave { target: pid("a") }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::CancelInteraction {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::CaptureReleased {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    assert!(!has_activate(&outcome));
    assert_eq!(model.hovered(), None);
    assert!(model.captured().is_none() && model.pressed().is_none());
    assert_eq!(model.pointer_style(), PointerStyle::Default);

    // 没有捕获时的 Leave 只清 hover，不产生交互取消事件。
    let _ = model.handle(PointerEvent::Move {
        position: pt(4.0, 4.0),
        hit: Some(hit("a")),
    });
    let outcome = model.handle(PointerEvent::Leave);
    assert_eq!(
        outcome.events,
        vec![
            PointerEventOut::HoverLeave { target: pid("a") },
            PointerEventOut::StyleChanged(PointerStyle::Default)
        ]
    );
    assert_eq!(model.hovered(), None);

    // 没有捕获时的 Cancel / CaptureLost 不产生任何事件。
    let outcome = model.handle(PointerEvent::Cancel);
    assert!(outcome.events.is_empty());
    let outcome = model.handle(PointerEvent::CaptureLost);
    assert!(outcome.events.is_empty());
}

#[test]
fn pointer_hover_is_independent_of_pressed_and_disabled_hits_are_ignored() {
    let mut model = PointerModel::new();
    // disabled 命中（accepts_pointer=false 或样式 Disabled）按未命中处理：不 hover、不按下、不请求焦点。
    let outcome = model.handle(PointerEvent::Move {
        position: pt(1.0, 1.0),
        hit: Some(PointerHit::disabled("ghost")),
    });
    assert!(outcome.events.is_empty());
    assert_eq!(model.hovered(), None);
    assert_eq!(model.pointer_style(), PointerStyle::Default);
    let outcome = model.handle(PointerEvent::Down {
        position: pt(1.0, 1.0),
        button: PointerButton::Primary,
        hit: Some(PointerHit::disabled("ghost")),
    });
    assert!(outcome.events.is_empty());
    assert!(model.captured().is_none() && model.pressed().is_none());
    let non_interactive = PointerHit {
        accepts_pointer: false,
        ..hit("content")
    };
    let outcome = model.handle(PointerEvent::Move {
        position: pt(2.0, 2.0),
        hit: Some(non_interactive),
    });
    assert!(outcome.events.is_empty());
    assert_eq!(model.hovered(), None, "非交互区域不成为 hover 目标");
    let style_disabled = PointerHit {
        style: PointerStyle::Disabled,
        ..hit("disabled-style")
    };
    let outcome = model.handle(PointerEvent::Move {
        position: pt(2.0, 2.0),
        hit: Some(style_disabled),
    });
    assert!(outcome.events.is_empty());
    assert_eq!(model.hovered(), None);

    // pressed 与 hover 独立：捕获中指针移到另一目标 → hover 变为新目标、pressed 变为 None、捕获仍是原目标。
    let _ = model.handle(PointerEvent::Move {
        position: pt(4.0, 4.0),
        hit: Some(hit("a")),
    });
    let _ = model.handle(PointerEvent::Down {
        position: pt(4.0, 4.0),
        button: PointerButton::Primary,
        hit: Some(hit("a")),
    });
    let outcome = model.handle(PointerEvent::Move {
        position: pt(40.0, 4.0),
        hit: Some(hit("b")),
    });
    assert_eq!(model.hovered(), Some(&pid("b")));
    assert_eq!(
        model.pressed(),
        None,
        "指针不在捕获目标内时 pressed 为 None"
    );
    assert_eq!(
        model.captured().map(|capture| capture.target.clone()),
        Some(pid("a"))
    );
    assert!(has(
        &outcome,
        &PointerEventOut::HoverLeave { target: pid("a") }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::HoverEnter { target: pid("b") }
    ));
    assert_eq!(model.pointer_style(), PointerStyle::Clickable);
    // 移回原目标：pressed 恢复；在原目标内释放才激活。
    let outcome = model.handle(PointerEvent::Move {
        position: pt(4.0, 4.0),
        hit: Some(hit("a")),
    });
    assert_eq!(model.pressed(), Some(&pid("a")));
    assert!(has(
        &outcome,
        &PointerEventOut::Press {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    let outcome = model.handle(PointerEvent::Up {
        position: pt(4.0, 4.0),
        button: PointerButton::Primary,
        hit: Some(hit("a")),
    });
    assert!(has(
        &outcome,
        &PointerEventOut::Activate {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    // 外部释放（移到 b 后松开）：不激活 a，也不激活 b.。
    let _ = model.handle(PointerEvent::Down {
        position: pt(4.0, 4.0),
        button: PointerButton::Primary,
        hit: Some(hit("a")),
    });
    let _ = model.handle(PointerEvent::Move {
        position: pt(40.0, 4.0),
        hit: Some(hit("b")),
    });
    let outcome = model.handle(PointerEvent::Up {
        position: pt(40.0, 4.0),
        button: PointerButton::Primary,
        hit: Some(hit("b")),
    });
    assert!(
        !has_activate(&outcome),
        "只激活按下的原目标，且外部释放不激活"
    );
    assert!(model.captured().is_none());
}

#[test]
fn pointer_drag_threshold_and_drag_events_for_draggable_targets() {
    let mut model = PointerModel::with_options(PointerOptions::new().drag_threshold(4.0));
    assert_eq!(model.options().drag_threshold_dp(), 4.0);
    let drag_hit = || PointerHit {
        draggable: true,
        activation: false,
        focusable: false,
        style: PointerStyle::Drag,
        ..PointerHit::new("bar")
    };
    assert_eq!(DRAG_THRESHOLD_DEFAULT, 4.0);
    // 悬停拖拽型目标显示拖动样式。
    let outcome = model.handle(PointerEvent::Move {
        position: pt(10.0, 10.0),
        hit: Some(drag_hit()),
    });
    assert_eq!(model.pointer_style(), PointerStyle::Drag);
    assert!(has(
        &outcome,
        &PointerEventOut::StyleChanged(PointerStyle::Drag)
    ));
    // 按下：进入事务、取得捕获；不可聚焦目标不请求焦点；尚未开始拖拽。
    let outcome = model.handle(PointerEvent::Down {
        position: pt(10.0, 10.0),
        button: PointerButton::Primary,
        hit: Some(drag_hit()),
    });
    assert!(has(
        &outcome,
        &PointerEventOut::Press {
            target: pid("bar"),
            button: PointerButton::Primary
        }
    ));
    assert!(!has(
        &outcome,
        &PointerEventOut::FocusRequest { target: pid("bar") }
    ));
    assert!(model.dragging().is_none());
    // 移动 3dp（小于阈值）：不开始拖拽。
    let outcome = model.handle(PointerEvent::Move {
        position: pt(13.0, 10.0),
        hit: Some(drag_hit()),
    });
    assert!(model.dragging().is_none());
    assert!(
        !outcome
            .events
            .iter()
            .any(|event| matches!(event, PointerEventOut::DragStart { .. }))
    );
    // 移动 4dp（等于阈值）：开始拖拽。
    let outcome = model.handle(PointerEvent::Move {
        position: pt(14.0, 10.0),
        hit: Some(drag_hit()),
    });
    assert!(model.dragging().is_some());
    assert!(has(
        &outcome,
        &PointerEventOut::DragStart {
            target: pid("bar"),
            origin: pt(10.0, 10.0),
            position: pt(14.0, 10.0)
        }
    ));
    // 移出目标（命中为 None）：拖拽继续、样式保持 Drag、捕获仍是原目标；DragMove 带相对起点的位移。
    let outcome = model.handle(PointerEvent::Move {
        position: pt(20.0, 12.0),
        hit: None,
    });
    assert_eq!(model.hovered(), None);
    assert_eq!(model.pointer_style(), PointerStyle::Drag);
    assert_eq!(
        model.captured().map(|capture| capture.target.clone()),
        Some(pid("bar"))
    );
    assert!(has(
        &outcome,
        &PointerEventOut::DragMove {
            target: pid("bar"),
            origin: pt(10.0, 10.0),
            position: pt(20.0, 12.0),
            delta: pt(10.0, 2.0),
        }
    ));
    assert!(
        model
            .dragging()
            .is_some_and(|drag| drag.position == pt(20.0, 12.0))
    );
    // 释放（即使指针已在目标外）：DragEnd cancelled=false、不补发 Activate、释放捕获、样式回默认。
    let outcome = model.handle(PointerEvent::Up {
        position: pt(20.0, 12.0),
        button: PointerButton::Primary,
        hit: None,
    });
    assert!(has(
        &outcome,
        &PointerEventOut::DragEnd {
            target: pid("bar"),
            origin: pt(10.0, 10.0),
            position: pt(20.0, 12.0),
            cancelled: false
        }
    ));
    assert!(!has_activate(&outcome), "拖拽释放不产生点击激活");
    assert!(has(
        &outcome,
        &PointerEventOut::CaptureReleased {
            target: pid("bar"),
            button: PointerButton::Primary
        }
    ));
    assert!(model.dragging().is_none() && model.captured().is_none());
    assert_eq!(model.pointer_style(), PointerStyle::Default);

    // 拖拽中取消：DragEnd cancelled=true + CancelInteraction + CaptureReleased，样式回默认。
    let _ = model.handle(PointerEvent::Move {
        position: pt(10.0, 10.0),
        hit: Some(drag_hit()),
    });
    let _ = model.handle(PointerEvent::Down {
        position: pt(10.0, 10.0),
        button: PointerButton::Primary,
        hit: Some(drag_hit()),
    });
    let _ = model.handle(PointerEvent::Move {
        position: pt(20.0, 10.0),
        hit: None,
    });
    assert!(model.dragging().is_some());
    let outcome = model.handle(PointerEvent::Cancel);
    assert!(has(
        &outcome,
        &PointerEventOut::DragEnd {
            target: pid("bar"),
            origin: pt(10.0, 10.0),
            position: pt(20.0, 10.0),
            cancelled: true
        }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::CancelInteraction {
            target: pid("bar"),
            button: PointerButton::Primary
        }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::CaptureReleased {
            target: pid("bar"),
            button: PointerButton::Primary
        }
    ));
    assert!(model.dragging().is_none() && model.captured().is_none());
    assert_eq!(model.pointer_style(), PointerStyle::Default);

    // 阈值 0：按下后的第一次移动立即开始拖拽。
    let mut instant = PointerModel::with_options(PointerOptions::new().drag_threshold(0.0));
    let _ = instant.handle(PointerEvent::Move {
        position: pt(5.0, 5.0),
        hit: Some(drag_hit()),
    });
    let _ = instant.handle(PointerEvent::Down {
        position: pt(5.0, 5.0),
        button: PointerButton::Primary,
        hit: Some(drag_hit()),
    });
    let outcome = instant.handle(PointerEvent::Move {
        position: pt(5.0, 5.5),
        hit: Some(drag_hit()),
    });
    assert!(instant.dragging().is_some(), "阈值 0 时移动立即进入拖拽");
    assert!(
        outcome
            .events
            .iter()
            .any(|event| matches!(event, PointerEventOut::DragStart { .. }))
    );
}

#[test]
fn pointer_style_follows_hover_and_invalidate_clears_hover_press_capture_and_drag() {
    let mut model = PointerModel::new();
    // 文本输入目标：样式 TextInput；指针按下可聚焦、不激活（选择/光标由文本输入接线处理）。
    let text_hit = || PointerHit {
        style: PointerStyle::TextInput,
        activation: false,
        focusable: true,
        ..PointerHit::new("field")
    };
    let outcome = model.handle(PointerEvent::Move {
        position: pt(8.0, 8.0),
        hit: Some(text_hit()),
    });
    assert_eq!(model.pointer_style(), PointerStyle::TextInput);
    assert!(has(
        &outcome,
        &PointerEventOut::StyleChanged(PointerStyle::TextInput)
    ));
    let outcome = model.handle(PointerEvent::Down {
        position: pt(8.0, 8.0),
        button: PointerButton::Primary,
        hit: Some(text_hit()),
    });
    assert!(has(
        &outcome,
        &PointerEventOut::FocusRequest {
            target: pid("field")
        }
    ));
    assert!(
        model.captured().is_some(),
        "文本输入按下也取得捕获（供拖选/追踪）"
    );
    let outcome = model.handle(PointerEvent::Up {
        position: pt(8.0, 8.0),
        button: PointerButton::Primary,
        hit: Some(text_hit()),
    });
    assert!(!has_activate(&outcome), "文本目标不在松开始发应用激活");
    assert!(model.captured().is_none());

    // 目标被禁用/卸载：invalidate_target 清 hover、取消事务、释放捕获、样式回默认。
    let _ = model.handle(PointerEvent::Move {
        position: pt(8.0, 8.0),
        hit: Some(text_hit()),
    });
    let _ = model.handle(PointerEvent::Down {
        position: pt(8.0, 8.0),
        button: PointerButton::Primary,
        hit: Some(text_hit()),
    });
    let outcome = model.invalidate_target(&pid("field"));
    assert!(has(
        &outcome,
        &PointerEventOut::HoverLeave {
            target: pid("field")
        }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::CancelInteraction {
            target: pid("field"),
            button: PointerButton::Primary
        }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::CaptureReleased {
            target: pid("field"),
            button: PointerButton::Primary
        }
    ));
    assert!(!has_activate(&outcome));
    assert_eq!(model.hovered(), None);
    assert!(model.captured().is_none() && model.pressed().is_none() && model.dragging().is_none());
    assert_eq!(model.pointer_style(), PointerStyle::Default);
    // 失效其他目标不产生任何事件、不影响当前状态。
    let _ = model.handle(PointerEvent::Move {
        position: pt(3.0, 3.0),
        hit: Some(hit("a")),
    });
    let before = model.pointer_style();
    let outcome = model.invalidate_target(&pid("other"));
    assert!(outcome.events.is_empty());
    assert_eq!(model.hovered(), Some(&pid("a")));
    assert_eq!(model.pointer_style(), before);

    // 拖拽中目标失效：取消拖拽并释放捕获。
    let drag_hit = || PointerHit {
        draggable: true,
        activation: false,
        focusable: false,
        ..PointerHit::new("bar")
    };
    let _ = model.handle(PointerEvent::Move {
        position: pt(10.0, 10.0),
        hit: Some(drag_hit()),
    });
    let _ = model.handle(PointerEvent::Down {
        position: pt(10.0, 10.0),
        button: PointerButton::Primary,
        hit: Some(drag_hit()),
    });
    let _ = model.handle(PointerEvent::Move {
        position: pt(18.0, 10.0),
        hit: Some(drag_hit()),
    });
    assert!(model.dragging().is_some());
    let outcome = model.invalidate_target(&pid("bar"));
    assert!(has(
        &outcome,
        &PointerEventOut::DragEnd {
            target: pid("bar"),
            origin: pt(10.0, 10.0),
            position: pt(18.0, 10.0),
            cancelled: true
        }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::CaptureReleased {
            target: pid("bar"),
            button: PointerButton::Primary
        }
    ));
    assert!(model.dragging().is_none() && model.captured().is_none());
    assert_eq!(model.pointer_style(), PointerStyle::Default);
}

#[test]
fn second_press_during_capture_and_non_capture_button_release_are_ignored() {
    let mut model = PointerModel::new();
    let _ = model.handle(PointerEvent::Move {
        position: pt(4.0, 4.0),
        hit: Some(hit("a")),
    });
    let _ = model.handle(PointerEvent::Down {
        position: pt(4.0, 4.0),
        button: PointerButton::Primary,
        hit: Some(hit("a")),
    });
    // 事务进行中再按次键：不替换捕获、不再发 Press/FocusRequest（hover 仍跟随命中）。
    let outcome = model.handle(PointerEvent::Down {
        position: pt(40.0, 4.0),
        button: PointerButton::Secondary,
        hit: Some(hit("b")),
    });
    assert_eq!(
        model.captured().map(|capture| capture.target.clone()),
        Some(pid("a"))
    );
    assert_eq!(
        model.captured().map(|capture| capture.button),
        Some(PointerButton::Primary)
    );
    assert!(
        !outcome
            .events
            .iter()
            .any(|event| matches!(event, PointerEventOut::Press { .. }))
    );
    assert!(
        !outcome
            .events
            .iter()
            .any(|event| matches!(event, PointerEventOut::FocusRequest { .. }))
    );
    assert!(model.dragging().is_none());
    // 释放非捕获按键：忽略（捕获保持不变、不激活）。
    let outcome = model.handle(PointerEvent::Up {
        position: pt(40.0, 4.0),
        button: PointerButton::Secondary,
        hit: Some(hit("b")),
    });
    assert!(model.captured().is_some(), "非捕获按键的释放不结束事务");
    assert!(!has_activate(&outcome));
    assert!(
        !outcome
            .events
            .iter()
            .any(|event| matches!(event, PointerEventOut::Release { .. }))
    );
    // 回到原目标后用捕获按键释放：正常激活并释放捕获。
    let _ = model.handle(PointerEvent::Move {
        position: pt(4.0, 4.0),
        hit: Some(hit("a")),
    });
    let outcome = model.handle(PointerEvent::Up {
        position: pt(4.0, 4.0),
        button: PointerButton::Primary,
        hit: Some(hit("a")),
    });
    assert!(has(
        &outcome,
        &PointerEventOut::Activate {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    assert!(has(
        &outcome,
        &PointerEventOut::CaptureReleased {
            target: pid("a"),
            button: PointerButton::Primary
        }
    ));
    assert!(model.captured().is_none());

    // 无捕获时 Up 只更新 hover（无释放/激活事件）。
    let outcome = model.handle(PointerEvent::Up {
        position: pt(4.0, 4.0),
        button: PointerButton::Primary,
        hit: Some(hit("a")),
    });
    assert!(outcome.events.is_empty(), "没有按下事务的释放不产生事件");
}
