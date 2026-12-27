#![allow(
    clippy::doc_markdown,
    clippy::assert_is_empty,
    clippy::float_cmp,
    clippy::too_many_lines,
    clippy::items_after_statements
)]
//! 焦点模型集成测试：逻辑顺序、roving、模态陷阱/inert、焦点可见性、归还与回退（纯 CPU、无 GPU/真实时间）。

use std::time::Duration;

use gelv_ui::focus::{
    FocusCause, FocusError, FocusId, FocusModel, FocusReason, FocusRole, FocusScope, FocusTarget,
    ImeDisposition, Key, KeyChord, KeyCommand, KeyDispatcher, KeyEnvironment, KeyEvent, KeySource,
    Modifiers, RovingActivation, RovingAxis, RovingFocus, ScopeId, ShortcutScope, TabDirection,
};

fn id(key: &str) -> FocusId {
    FocusId::new(key)
}

fn sid(key: &str) -> ScopeId {
    ScopeId::new(key)
}

fn env() -> KeyEnvironment {
    KeyEnvironment::default()
}

fn timed(milliseconds: u64) -> KeyEnvironment {
    KeyEnvironment::new(
        ImeDisposition::Inactive,
        Duration::from_millis(milliseconds),
    )
}

#[test]
fn tab_order_is_logical_and_skips_non_stops_disabled_and_unfocusable() {
    let mut focus = FocusModel::new();
    focus.register_target(
        FocusTarget::new("region")
            .tab_stop(false)
            .role(FocusRole::Other),
    );
    focus.register_target(FocusTarget::new("first").role(FocusRole::Button));
    focus.register_target(FocusTarget::new("disabled").enabled(false));
    focus.register_target(FocusTarget::new("hidden").focusable(false));
    focus.register_target(FocusTarget::new("second").role(FocusRole::Button));
    focus.register_target(FocusTarget::new("third").role(FocusRole::Link));
    assert_eq!(
        focus.tab_stops(),
        vec![id("first"), id("second"), id("third")]
    );

    // 从非停靠点区域开始：Tab 到它之后的下一个停靠点，Shift+Tab 找不到之前的停靠点。
    focus
        .focus(&id("region"), FocusCause::Programmatic)
        .expect("focusable region");
    assert!(
        focus
            .move_focus(TabDirection::Backward, FocusCause::Keyboard)
            .is_none()
    );
    let change = focus
        .move_focus(TabDirection::Forward, FocusCause::Keyboard)
        .expect("next stop");
    assert_eq!(change.previous, Some(id("region")));
    assert_eq!(change.current, Some(id("first")));
    assert!(change.focus_visible);
    assert_eq!(
        change.reason,
        FocusReason::Tab {
            direction: TabDirection::Forward
        }
    );

    // 依次走完停靠点；非模态到边界不移动（保持焦点，返回 None）。
    let change = focus
        .move_focus(TabDirection::Forward, FocusCause::Keyboard)
        .expect("second");
    assert_eq!(change.current, Some(id("second")));
    let change = focus
        .move_focus(TabDirection::Forward, FocusCause::Keyboard)
        .expect("third");
    assert_eq!(change.current, Some(id("third")));
    assert!(
        focus
            .move_focus(TabDirection::Forward, FocusCause::Keyboard)
            .is_none()
    );
    assert_eq!(focus.focused(), Some(&id("third")));
    assert_eq!(focus.focused_cause(), Some(FocusCause::Keyboard));

    // Shift+Tab 回退。
    let change = focus
        .move_focus(TabDirection::Backward, FocusCause::Keyboard)
        .expect("back to second");
    assert_eq!(change.current, Some(id("second")));
    assert_eq!(
        change.reason,
        FocusReason::Tab {
            direction: TabDirection::Backward
        }
    );

    // 禁用/不可聚焦目标：不在停靠点，也不能显式聚焦。
    assert!(matches!(
        focus.focus(&id("disabled"), FocusCause::Keyboard),
        Err(FocusError::Unavailable(_))
    ));
    assert!(matches!(
        focus.focus(&id("hidden"), FocusCause::Keyboard),
        Err(FocusError::Unavailable(_))
    ));
    assert!(matches!(
        focus.focus(&id("missing"), FocusCause::Keyboard),
        Err(FocusError::UnknownTarget(_))
    ));

    // 禁用再启用：不恢复任何旧状态，重新进入停靠点。
    focus.set_enabled(&id("disabled"), true);
    assert_eq!(
        focus.tab_stops(),
        vec![id("first"), id("disabled"), id("second"), id("third")]
    );
}

#[test]
fn tab_without_focus_goes_to_first_stop_and_shift_tab_to_last() {
    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("a").role(FocusRole::Button));
    focus.register_target(FocusTarget::new("b").role(FocusRole::Button));
    let change = focus
        .move_focus(TabDirection::Forward, FocusCause::Keyboard)
        .expect("first");
    assert_eq!(change.previous, None);
    assert_eq!(change.current, Some(id("a")));
    focus.clear_focus(FocusCause::Programmatic);
    let change = focus
        .move_focus(TabDirection::Backward, FocusCause::Keyboard)
        .expect("last");
    assert_eq!(change.current, Some(id("b")));
}

#[test]
fn focus_visible_tracks_cause_key_input_and_text_caret() {
    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("button").role(FocusRole::Button));
    focus.register_target(FocusTarget::new("field").role(FocusRole::TextInput));

    let change = focus
        .focus(&id("button"), FocusCause::Pointer)
        .expect("focus button")
        .expect("change");
    assert_eq!(change.current, Some(id("button")));
    assert_eq!(change.cause, FocusCause::Pointer);
    assert!(!change.focus_visible, "指针聚焦不显示焦点环");
    assert!(!focus.focus_visible());
    assert!(!focus.caret_visible());

    // 已聚焦控件收到键盘输入：focus-visible 提升为 true。
    assert!(focus.note_key_input());
    assert!(focus.focus_visible());
    assert!(!focus.note_key_input(), "已可见时不重复改变");

    // 指针聚焦文本输入：不显示焦点环，但始终有可见光标。
    let change = focus
        .focus(&id("field"), FocusCause::Pointer)
        .expect("focus field")
        .expect("change");
    assert!(!change.focus_visible);
    assert!(focus.caret_visible());
    assert!(focus.snapshot().caret_visible);

    // 键盘聚焦按钮：显示焦点环、不显示文本光标。
    let change = focus
        .focus(&id("button"), FocusCause::Keyboard)
        .expect("focus button")
        .expect("change");
    assert!(change.focus_visible);
    assert!(!focus.caret_visible());
    assert_eq!(change.reason, FocusReason::FocusRequest);

    // 同目标同来源：不重复产生变化。
    assert!(
        focus
            .focus(&id("button"), FocusCause::Keyboard)
            .expect("same")
            .is_none()
    );
    // 同目标换指针来源：只更新 focus-visible。
    let change = focus
        .focus(&id("button"), FocusCause::Pointer)
        .expect("pointer")
        .expect("visibility change");
    assert!(!change.focus_visible);
    assert_eq!(change.current, Some(id("button")));
    assert_eq!(change.cause, FocusCause::Pointer);

    // 辅助技术/程序化来源显示焦点环（只有指针来源不显示）。
    assert!(
        focus
            .focus(&id("button"), FocusCause::AssistiveTech)
            .expect("at")
            .expect("change")
            .focus_visible
    );
    assert!(FocusCause::Programmatic.shows_focus_ring());
    assert!(!FocusCause::Pointer.shows_focus_ring());
}

#[test]
fn roving_radio_group_is_a_single_tab_stop_and_follow_focus_requests_selection() {
    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("before").role(FocusRole::Button));
    let radio =
        RovingFocus::new(RovingAxis::Vertical, RovingActivation::FollowFocus).home_end(false);
    focus.register_scope(FocusScope::new("radio").roving(radio));
    for (key, selected, enabled) in [
        ("r1", false, true),
        ("r2", true, true),
        ("r3", false, false),
        ("r4", false, true),
    ] {
        focus.register_target(
            FocusTarget::new(key)
                .scope("radio")
                .role(FocusRole::RadioButton)
                .selected(selected)
                .enabled(enabled),
        );
    }
    focus.register_target(FocusTarget::new("after").role(FocusRole::Button));
    assert_eq!(
        focus.tab_stops(),
        vec![id("before"), id("r2"), id("after")],
        "roving 组只占一个停靠点：当前选中且启用的项"
    );
    assert_eq!(
        focus.scope_members(&sid("radio")).len(),
        4,
        "组仍包含禁用项（语义/视觉仍在树里）"
    );

    // Tab 进入组停在选中且启用的项；Tab 再离开组到下一个停靠点。
    focus
        .focus(&id("before"), FocusCause::Keyboard)
        .expect("focus before");
    let change = focus
        .move_focus(TabDirection::Forward, FocusCause::Keyboard)
        .expect("enter group");
    assert_eq!(change.current, Some(id("r2")));
    let change = focus
        .move_focus(TabDirection::Forward, FocusCause::Keyboard)
        .expect("leave group");
    assert_eq!(change.current, Some(id("after")));
    // Shift+Tab 回到组的停靠点（当前焦点不在组内，停靠点回到选中项）。
    let change = focus
        .move_focus(TabDirection::Backward, FocusCause::Keyboard)
        .expect("re-enter group");
    assert_eq!(change.current, Some(id("r2")));
    // 焦点在组内时组的停靠点保持为当前项：Tab 离开到 after。
    focus
        .focus(&id("r1"), FocusCause::Keyboard)
        .expect("focus r1");
    assert_eq!(focus.tab_stops(), vec![id("before"), id("r1"), id("after")]);
    let change = focus
        .move_focus(TabDirection::Forward, FocusCause::Keyboard)
        .expect("leave from r1");
    assert_eq!(change.current, Some(id("after")));

    let mut keys = KeyDispatcher::new();
    focus
        .focus(&id("r1"), FocusCause::Keyboard)
        .expect("focus r1");
    // 组内移动：跳过禁用项、FollowFocus 发 RovingSelect。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::ArrowDown), &env());
    assert_eq!(outcome.source, Some(KeySource::Control));
    assert_eq!(
        outcome.command,
        Some(KeyCommand::RovingSelect {
            scope: sid("radio"),
            target: id("r2")
        })
    );
    assert_eq!(focus.focused(), Some(&id("r2")));
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::ArrowDown), &env());
    assert_eq!(
        outcome.command,
        Some(KeyCommand::RovingSelect {
            scope: sid("radio"),
            target: id("r4")
        }),
        "跳过禁用的 r3"
    );
    // 首尾环绕。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::ArrowDown), &env());
    assert_eq!(
        outcome.command,
        Some(KeyCommand::RovingSelect {
            scope: sid("radio"),
            target: id("r1")
        })
    );
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::ArrowUp), &env());
    assert_eq!(
        outcome.command,
        Some(KeyCommand::RovingSelect {
            scope: sid("radio"),
            target: id("r4")
        })
    );
    // Home/End 未绑定（RadioGroup v0）：不消费也不移动。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Home), &env());
    assert!(!outcome.consumed, "RadioGroup 不绑定 Home");
    assert_eq!(focus.focused(), Some(&id("r4")));
    // Enter 在 FollowFocus 组不绑定：不消费、不产生命令。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Enter), &env());
    assert!(!outcome.consumed);
    assert!(outcome.command.is_none());
    // Space：按下挂起（无命令），释放才产生 RovingSelect。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Space), &env());
    assert!(outcome.consumed);
    assert!(outcome.command.is_none());
    let outcome = keys.dispatch(&mut focus, KeyEvent::release(Key::Space), &env());
    assert_eq!(
        outcome.command,
        Some(KeyCommand::RovingSelect {
            scope: sid("radio"),
            target: id("r4")
        })
    );
    // 按住重复的 Space 不重复挂起，释放仍对应一次已挂起的激活。
    let _ = keys.dispatch(&mut focus, KeyEvent::press(Key::Space), &env());
    let outcome = keys.dispatch(&mut focus, KeyEvent::release(Key::Space), &env());
    assert_eq!(
        outcome.command,
        Some(KeyCommand::RovingSelect {
            scope: sid("radio"),
            target: id("r4")
        })
    );
    // 只有少数启用项时方向键被消费但不改变状态、不发选择命令。
    focus.set_enabled(&id("r1"), false);
    focus.set_enabled(&id("r2"), false);
    focus.set_enabled(&id("r4"), true);
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::ArrowDown), &env());
    assert!(outcome.consumed);
    assert!(
        outcome.command.is_none(),
        "只有一个启用项时方向键不产生选择命令"
    );
    assert_eq!(focus.focused(), Some(&id("r4")));
}

#[test]
fn roving_on_confirm_moves_without_confirm_and_typeahead_selects_by_label_prefix() {
    let mut focus = FocusModel::new();
    let config =
        RovingFocus::new(RovingAxis::Vertical, RovingActivation::OnConfirm).typeahead(true);
    for (key, label) in [
        ("a", "Alpha"),
        ("b", "Beta"),
        ("c", "Blueberry"),
        ("d", "  Cherry"),
    ] {
        focus.register_target(
            FocusTarget::new(key)
                .scope("list")
                .role(FocusRole::Option)
                .label(label),
        );
    }
    focus.register_target(
        FocusTarget::new("trigger")
            .role(FocusRole::Button)
            .label("打开"),
    );
    let change = focus
        .open_scope(
            FocusScope::new("list")
                .roving(config)
                .opener("trigger")
                .initial("a"),
        )
        .expect("open scope focuses initial");
    assert_eq!(change.current, Some(id("a")));
    assert!(focus.focus_visible(), "打开浮层初始焦点显示焦点环");
    assert_eq!(focus.focused_cause(), Some(FocusCause::Keyboard));
    assert_eq!(
        focus.tab_stops(),
        vec![id("trigger")],
        "非模态浮层成员不是窗口 Tab 停靠点"
    );

    let mut keys = KeyDispatcher::new();
    // 方向键只移动活动焦点，不产生命令（OnConfirm）。
    for (key, expected) in [
        (Key::ArrowDown, "b"),
        (Key::ArrowDown, "c"),
        (Key::ArrowUp, "b"),
        (Key::Home, "a"),
        (Key::End, "d"),
    ] {
        let outcome = keys.dispatch(&mut focus, KeyEvent::press(key), &timed(0));
        assert_eq!(
            focus.focused(),
            Some(&id(expected)),
            "方向键/Home/End 移动到 {expected}"
        );
        assert!(outcome.consumed);
        assert!(
            outcome.command.is_none(),
            "OnConfirm 的方向键只移动活动焦点"
        );
        assert_eq!(outcome.source, Some(KeySource::Control));
    }

    // Enter / Space 释放确认活动项；重复 Enter 不再确认。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Enter), &timed(0));
    assert_eq!(
        outcome.command,
        Some(KeyCommand::RovingConfirm {
            scope: sid("list"),
            target: id("d")
        })
    );
    let outcome = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Enter).with_repeat(true),
        &timed(0),
    );
    assert!(outcome.consumed);
    assert!(outcome.command.is_none(), "按住重复的 Enter 不重复确认");
    let _ = keys.dispatch(&mut focus, KeyEvent::press(Key::Space), &timed(0));
    let outcome = keys.dispatch(&mut focus, KeyEvent::release(Key::Space), &timed(0));
    assert_eq!(
        outcome.command,
        Some(KeyCommand::RovingConfirm {
            scope: sid("list"),
            target: id("d")
        })
    );

    // typeahead：当前 d，按 'b' → 环绕到 b。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Character('b')), &timed(0));
    assert_eq!(focus.focused(), Some(&id("b")));
    assert!(outcome.command.is_none(), "typeahead 只移动活动项，不提交");
    assert!(outcome.consumed);
    // 追加 'l'：b 不以 "bl" 开头 → c（Blueberry）。
    let _ = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Character('l')),
        &timed(300),
    );
    assert_eq!(focus.focused(), Some(&id("c")));
    // 追加无匹配 'x'：完整缓冲无匹配后退回最后字符 'x'，仍无匹配 → 保持 c。
    let _ = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Character('x')),
        &timed(600),
    );
    assert_eq!(focus.focused(), Some(&id("c")));
    // 超过 1 秒窗口后缓冲清空：按 'c' 从 c 之后环绕找到 "  Cherry"（跳过开头空白）→ d。
    let _ = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Character('c')),
        &timed(2200),
    );
    assert_eq!(focus.focused(), Some(&id("d")));
    // 非字符键清空缓冲：ArrowUp 移到 c（蓝莓 Blueberry 仍以新缓冲 'b' 为前缀 → 保持不动），
    // 追加 'e' 后当前项不匹配，从当前项之后环绕找到 Beta。
    let _ = keys.dispatch(&mut focus, KeyEvent::press(Key::ArrowUp), &timed(2200));
    assert_eq!(focus.focused(), Some(&id("c")));
    let _ = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Character('b')),
        &timed(2200),
    );
    assert_eq!(
        focus.focused(),
        Some(&id("c")),
        "ArrowUp 清空缓冲后重新从单字符搜索；当前项仍匹配则不动"
    );
    let _ = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Character('e')),
        &timed(2300),
    );
    assert_eq!(
        focus.focused(),
        Some(&id("b")),
        "be 不是 Blueberry 的前缀，环绕到 Beta"
    );
    // 同首字符循环：完整缓冲无任何匹配时退回最后输入的单字符。
    let _ = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Character('b')),
        &timed(2300),
    );
    assert_eq!(
        focus.focused(),
        Some(&id("c")),
        "beb 无匹配 → 退回单字符 b，从 b 之后找 Blueberry"
    );
    let _ = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Character('b')),
        &timed(2400),
    );
    assert_eq!(
        focus.focused(),
        Some(&id("b")),
        "bebb 无匹配 → 退回单字符 b，环绕回 Beta"
    );
}

#[test]
fn modal_trap_makes_background_inert_cycles_tab_and_esc_requests_dismiss_then_restores_opener() {
    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("open").role(FocusRole::Button));
    focus.register_target(FocusTarget::new("bg1").role(FocusRole::Button));
    focus.register_target(FocusTarget::new("bg2").role(FocusRole::Button));
    focus.register_target(
        FocusTarget::new("d1")
            .scope("dialog")
            .role(FocusRole::Button),
    );
    focus.register_target(
        FocusTarget::new("d2")
            .scope("dialog")
            .role(FocusRole::Button),
    );
    focus
        .focus(&id("open"), FocusCause::Keyboard)
        .expect("focus opener");
    let change = focus
        .open_scope(
            FocusScope::new("dialog")
                .trap(true)
                .opener("open")
                .initial("d2"),
        )
        .expect("modal open");
    assert_eq!(change.previous, Some(id("open")));
    assert_eq!(change.current, Some(id("d2")));
    assert_eq!(change.reason, FocusReason::OpenScope);
    assert_eq!(focus.top_modal(), Some(&sid("dialog")));
    assert!(
        focus.is_inert(&id("bg1")) && focus.is_inert(&id("open")) && focus.is_inert(&id("bg2"))
    );
    assert!(!focus.is_inert(&id("d1")) && !focus.is_inert(&id("d2")));
    assert_eq!(
        focus.tab_stops(),
        vec![id("d1"), id("d2")],
        "模态内只有其子树是停靠点"
    );
    let snapshot = focus.snapshot();
    assert_eq!(snapshot.focused, Some(id("d2")));
    assert_eq!(snapshot.modal, Some(sid("dialog")));
    assert_eq!(snapshot.inert, vec![id("open"), id("bg1"), id("bg2")]);
    assert!(snapshot.focus_visible && !snapshot.caret_visible);

    // 后台/inert 目标不可显式聚焦。
    assert!(matches!(
        focus.focus(&id("bg1"), FocusCause::Keyboard),
        Err(FocusError::Unavailable(_))
    ));
    assert!(matches!(
        focus.focus(&id("d1"), FocusCause::Keyboard),
        Ok(Some(_))
    ));
    focus
        .focus(&id("d2"), FocusCause::Keyboard)
        .expect("refocus d2");

    // Tab 在模态内循环：d2 → d1 → d2；Shift+Tab 反向。
    let mut keys = KeyDispatcher::new();
    keys.register_shortcut(
        ShortcutScope::Global,
        KeyChord::plain(Key::Escape),
        "global-escape",
    )
    .expect("register");
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Tab), &env());
    assert_eq!(outcome.source, Some(KeySource::Focus));
    assert_eq!(
        outcome
            .focus_change
            .as_ref()
            .and_then(|c| c.current.clone()),
        Some(id("d1"))
    );
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Tab), &env());
    assert_eq!(
        outcome
            .focus_change
            .as_ref()
            .and_then(|c| c.current.clone()),
        Some(id("d2"))
    );
    let outcome = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Tab).with_modifiers(Modifiers::SHIFT),
        &env(),
    );
    assert_eq!(
        outcome
            .focus_change
            .as_ref()
            .and_then(|c| c.current.clone()),
        Some(id("d1"))
    );

    // Esc：最顶层模态局部键，产生关闭请求（不会落到全局 Esc 快捷键）。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Escape), &env());
    assert_eq!(outcome.source, Some(KeySource::Overlay));
    assert_eq!(
        outcome.command,
        Some(KeyCommand::DismissOverlay {
            scope: sid("dialog")
        })
    );

    // 关闭（调用方处理 DismissOverlay 后关闭作用域并卸载目标）：焦点归还打开者。
    let change = focus.close_scope(&sid("dialog")).expect("restore opener");
    assert_eq!(change.previous, Some(id("d1")));
    assert_eq!(change.current, Some(id("open")));
    assert_eq!(change.reason, FocusReason::OpenerRestore);
    assert!(!focus.is_inert(&id("bg1")));
    assert_eq!(focus.top_modal(), None);
    assert!(focus.remove_target(&id("d1")).is_none());
    assert!(focus.remove_target(&id("d2")).is_none());
    assert_eq!(focus.tab_stops(), vec![id("open"), id("bg1"), id("bg2")]);
}

#[test]
fn nested_modal_keeps_only_top_modal_reachable_and_restores_chain() {
    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("open").role(FocusRole::Button));
    focus.register_target(
        FocusTarget::new("d1")
            .scope("dialog")
            .role(FocusRole::Button),
    );
    focus.register_target(
        FocusTarget::new("d2")
            .scope("dialog")
            .role(FocusRole::Button),
    );
    focus.register_target(
        FocusTarget::new("c1")
            .scope("confirm")
            .role(FocusRole::Button),
    );
    focus.register_target(
        FocusTarget::new("c2")
            .scope("confirm")
            .role(FocusRole::Button),
    );
    focus
        .focus(&id("open"), FocusCause::Keyboard)
        .expect("focus opener");
    focus.open_scope(
        FocusScope::new("dialog")
            .trap(true)
            .opener("open")
            .initial("d2"),
    );
    let change = focus
        .open_scope(
            FocusScope::new("confirm")
                .trap(true)
                .parent("dialog")
                .opener("d1")
                .initial("c1"),
        )
        .expect("confirm open");
    assert_eq!(change.previous, Some(id("d2")));
    assert_eq!(change.current, Some(id("c1")));
    assert_eq!(focus.top_modal(), Some(&sid("confirm")));
    assert_eq!(focus.tab_stops(), vec![id("c1"), id("c2")]);
    assert!(
        focus.is_inert(&id("d1")) && focus.is_inert(&id("d2")),
        "栈中只有最上层模态可达"
    );
    assert_eq!(focus.snapshot().inert, vec![id("open"), id("d1"), id("d2")]);
    // 顶层模态是 confirm：Esc 关闭请求指向 confirm；Tab 在 confirm 内循环。
    let mut keys = KeyDispatcher::new();
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Escape), &env());
    assert_eq!(
        outcome.command,
        Some(KeyCommand::DismissOverlay {
            scope: sid("confirm")
        })
    );
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Tab), &env());
    assert_eq!(
        outcome
            .focus_change
            .as_ref()
            .and_then(|c| c.current.clone()),
        Some(id("c2"))
    );
    // 关闭 confirm → 焦点归还它的打开者 d1；dialog 仍是顶层模态。
    let change = focus.close_scope(&sid("confirm")).expect("close confirm");
    assert_eq!(change.current, Some(id("d1")));
    assert_eq!(change.reason, FocusReason::OpenerRestore);
    assert_eq!(focus.top_modal(), Some(&sid("dialog")));
    assert_eq!(focus.tab_stops(), vec![id("d1"), id("d2")]);
    assert!(!focus.is_inert(&id("d1")) && focus.is_inert(&id("c1")));
    // 再关闭 dialog → 归还 open。
    focus.remove_target(&id("c1"));
    focus.remove_target(&id("c2"));
    let change = focus.close_scope(&sid("dialog")).expect("close dialog");
    assert_eq!(change.current, Some(id("open")));
    assert_eq!(change.reason, FocusReason::OpenerRestore);
    assert_eq!(focus.top_modal(), None);
    assert!(focus.snapshot().inert.is_empty());
}

#[test]
fn modal_escape_can_be_disabled_and_still_blocks_background_shortcuts_but_modal_scope_works() {
    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("open").role(FocusRole::Button));
    focus.register_target(
        FocusTarget::new("ok")
            .scope("confirm")
            .role(FocusRole::Button),
    );
    focus
        .focus(&id("open"), FocusCause::Keyboard)
        .expect("focus opener");
    focus.open_scope(
        FocusScope::new("confirm")
            .trap(true)
            .opener("open")
            .initial("ok")
            .dismiss_on_escape(false),
    );
    assert_eq!(focus.focused(), Some(&id("ok")));
    let mut keys = KeyDispatcher::new();
    keys.register_shortcut(
        ShortcutScope::Global,
        KeyChord::plain(Key::Escape),
        "global-escape",
    )
    .expect("register");
    keys.register_shortcut(
        ShortcutScope::Global,
        KeyChord::with_primary(Key::Character('s')),
        "save",
    )
    .expect("register");
    keys.register_shortcut(
        ShortcutScope::Global,
        KeyChord::plain(Key::Enter),
        "global-enter",
    )
    .expect("register");
    keys.register_shortcut(
        ShortcutScope::Scope(sid("confirm")),
        KeyChord::plain(Key::Character('y')),
        "confirm-yes",
    )
    .expect("register");
    // Esc 被禁止关闭：仍由模态消费、不产生关闭请求、不落给全局 Esc 快捷键。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Escape), &env());
    assert_eq!(outcome.source, Some(KeySource::Overlay));
    assert!(outcome.consumed);
    assert!(outcome.command.is_none(), "Esc 关闭被禁用时不产生关闭请求");
    // 模态打开时后台全局快捷键全部失效。
    let outcome = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Character('s')).with_modifiers(Modifiers::PRIMARY),
        &env(),
    );
    assert!(!outcome.consumed, "模态打开时全局快捷键失效");
    assert!(outcome.command.is_none());
    assert_eq!(outcome.source, None);
    // 焦点控件本地键仍工作（按钮 Enter 激活）。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Enter), &env());
    assert_eq!(outcome.source, Some(KeySource::Control));
    assert_eq!(
        outcome.command,
        Some(KeyCommand::Activate {
            target: id("ok"),
            key: gelv_ui::focus::ActivationKey::Enter
        })
    );
    // 模态作用域自己注册的快捷键仍有效。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Character('y')), &env());
    assert_eq!(outcome.source, Some(KeySource::Scope));
    assert_eq!(
        outcome.command,
        Some(KeyCommand::Shortcut {
            scope: ShortcutScope::Scope(sid("confirm")),
            action: "confirm-yes".into()
        })
    );
}

#[test]
fn disabling_or_removing_focused_target_falls_back_to_ancestor_then_window_default_then_first_stop()
{
    let mut focus = FocusModel::new();
    focus.register_target(
        FocusTarget::new("panel")
            .tab_stop(false)
            .role(FocusRole::Other),
    );
    focus.register_target(
        FocusTarget::new("save")
            .parent("panel")
            .role(FocusRole::Button),
    );
    focus.register_target(FocusTarget::new("home").role(FocusRole::Button));
    focus.set_window_default(Some(id("home")));
    focus
        .focus(&id("save"), FocusCause::Keyboard)
        .expect("focus save");

    // 禁用当前焦点：先回退到最近合法祖先（非停靠点可聚焦区域也可持有焦点）。
    let change = focus
        .set_enabled(&id("save"), false)
        .expect("fallback on disable");
    assert_eq!(change.previous, Some(id("save")));
    assert_eq!(change.current, Some(id("panel")));
    assert_eq!(change.reason, FocusReason::TargetDisabled);
    assert!(change.focus_visible, "程序化回退保持焦点环可见");
    assert_eq!(focus.focused_cause(), Some(FocusCause::Programmatic));

    // 重新启用并聚焦，移除当前焦点：同样回退到祖先。
    focus.register_target(
        FocusTarget::new("save")
            .parent("panel")
            .role(FocusRole::Button),
    );
    focus
        .focus(&id("save"), FocusCause::Keyboard)
        .expect("refocus save");
    let change = focus
        .remove_target(&id("save"))
        .expect("fallback on remove");
    assert_eq!(change.previous, Some(id("save")));
    assert_eq!(change.current, Some(id("panel")));

    // 移除祖先（分支卸载）：窗口默认。
    let change = focus.remove_target(&id("panel")).expect("window default");
    assert_eq!(change.previous, Some(id("panel")));
    assert_eq!(change.current, Some(id("home")));
    assert_eq!(change.reason, FocusReason::WindowDefault);

    // 窗口默认不可用且没有其他停靠点：清空焦点（None），不会指向失效目标。
    focus.set_window_default(Some(id("gone")));
    let change = focus
        .set_enabled(&id("home"), false)
        .expect("first stop fallback");
    assert_eq!(change.current, None);
    assert_eq!(focus.focused(), None);
    assert!(!focus.focus_visible());

    // 未被聚焦目标禁用/移除不产生焦点变化。
    let mut other = FocusModel::new();
    other.register_target(FocusTarget::new("x"));
    other.register_target(FocusTarget::new("y"));
    other
        .focus(&id("x"), FocusCause::Keyboard)
        .expect("focus x");
    assert!(other.set_enabled(&id("y"), false).is_none());
    assert!(other.remove_target(&id("y")).is_none());
    assert_eq!(other.focused(), Some(&id("x")));
}

#[test]
fn roving_member_loss_falls_back_to_selected_enabled_or_first_enabled_member() {
    let mut focus = FocusModel::new();
    let config = RovingFocus::new(RovingAxis::Vertical, RovingActivation::FollowFocus);
    focus.register_scope(FocusScope::new("radio").roving(config));
    for (key, selected, enabled) in [("r1", false, true), ("r2", true, true), ("r3", false, true)] {
        focus.register_target(
            FocusTarget::new(key)
                .scope("radio")
                .role(FocusRole::RadioButton)
                .selected(selected)
                .enabled(enabled),
        );
    }
    // r1 被禁用：当前选中且启用的 r2 成为组入口与焦点。
    focus
        .focus(&id("r1"), FocusCause::Keyboard)
        .expect("focus r1");
    let change = focus
        .set_enabled(&id("r1"), false)
        .expect("roving fallback");
    assert_eq!(change.current, Some(id("r2")));
    assert_eq!(change.reason, FocusReason::TargetDisabled);
    // 移除 r2：选中项不存在了，取首个启用项 r3。
    let previous = focus.focused().cloned();
    let change = focus
        .remove_target(&id("r2"))
        .expect("roving fallback after removal");
    assert_eq!(change.previous, previous);
    assert_eq!(change.current, Some(id("r3")));
    // r4 加入并选中；焦点在 r3 被禁用 → 选中且启用的 r4。
    focus.register_target(
        FocusTarget::new("r4")
            .scope("radio")
            .role(FocusRole::RadioButton)
            .selected(true),
    );
    focus
        .focus(&id("r3"), FocusCause::Keyboard)
        .expect("focus r3");
    let change = focus
        .set_enabled(&id("r3"), false)
        .expect("selected fallback");
    assert_eq!(change.current, Some(id("r4")));
    // 整组禁用后没有停靠点，Tab 越过整组。
    focus.set_enabled(&id("r4"), false);
    assert_eq!(focus.tab_stops(), Vec::<FocusId>::new());
    assert_eq!(focus.focused(), None);
}

#[test]
fn non_modal_overlay_returns_focus_to_opener_and_falls_back_when_opener_is_gone() {
    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("trigger").role(FocusRole::Button));
    focus.register_target(
        FocusTarget::new("m1")
            .scope("menu")
            .role(FocusRole::MenuItem),
    );
    focus.register_target(
        FocusTarget::new("m2")
            .scope("menu")
            .role(FocusRole::MenuItem),
    );
    focus.register_target(FocusTarget::new("other").role(FocusRole::Button));
    focus.set_window_default(Some(id("other")));
    focus
        .focus(&id("trigger"), FocusCause::Keyboard)
        .expect("focus trigger");
    focus.open_scope(FocusScope::new("menu").opener("trigger").initial("m1"));
    assert_eq!(focus.focused(), Some(&id("m1")));
    assert!(!focus.is_inert(&id("trigger")), "非模态浮层不让后台 inert");
    assert_eq!(
        focus.tab_stops(),
        vec![id("trigger"), id("other")],
        "浮层成员不是 Tab 停靠点"
    );
    let change = focus.close_scope(&sid("menu")).expect("return to opener");
    assert_eq!(change.current, Some(id("trigger")));
    assert_eq!(change.reason, FocusReason::OpenerRestore);

    // 打开者被禁用后关闭：不回到关闭的菜单项，按打开者祖先/窗口默认回退。
    focus.open_scope(FocusScope::new("menu").opener("trigger").initial("m2"));
    focus.set_enabled(&id("trigger"), false);
    let change = focus.close_scope(&sid("menu")).expect("fallback close");
    assert_eq!(change.current, Some(id("other")));
    assert_eq!(change.reason, FocusReason::WindowDefault);

    // 打开者被移除后关闭：同样回退。
    focus.set_enabled(&id("trigger"), true);
    focus
        .focus(&id("trigger"), FocusCause::Keyboard)
        .expect("refocus trigger");
    focus.open_scope(FocusScope::new("menu").opener("trigger").initial("m1"));
    assert!(
        focus.remove_target(&id("trigger")).is_none(),
        "移除后台打开者不影响浮层内焦点"
    );
    let change = focus
        .close_scope(&sid("menu"))
        .expect("fallback close after opener removed");
    assert_eq!(change.current, Some(id("other")));

    // 打开者的合法祖先可用时优先回退到祖先。
    let mut second = FocusModel::new();
    second.register_target(
        FocusTarget::new("panel")
            .tab_stop(false)
            .role(FocusRole::Other),
    );
    second.register_target(
        FocusTarget::new("trigger")
            .parent("panel")
            .role(FocusRole::Button),
    );
    second.register_target(
        FocusTarget::new("m1")
            .scope("menu")
            .role(FocusRole::MenuItem),
    );
    second
        .focus(&id("trigger"), FocusCause::Keyboard)
        .expect("focus trigger");
    second.open_scope(FocusScope::new("menu").opener("trigger").initial("m1"));
    second.set_enabled(&id("trigger"), false);
    let change = second.close_scope(&sid("menu")).expect("ancestor fallback");
    assert_eq!(change.current, Some(id("panel")));
    assert_eq!(change.reason, FocusReason::Fallback);
}

#[test]
fn non_modal_overlay_tab_closes_it_and_continues_in_window_tab_order() {
    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("before").role(FocusRole::Button));
    focus.register_target(FocusTarget::new("trigger").role(FocusRole::Button));
    focus.register_target(FocusTarget::new("m1").scope("list").role(FocusRole::Option));
    focus.register_target(FocusTarget::new("m2").scope("list").role(FocusRole::Option));
    focus.register_target(FocusTarget::new("after").role(FocusRole::Button));
    let config = RovingFocus::new(RovingAxis::Vertical, RovingActivation::OnConfirm);
    focus.register_scope(FocusScope::new("list").roving(config).opener("trigger"));
    focus
        .focus(&id("trigger"), FocusCause::Keyboard)
        .expect("focus trigger");
    focus.open_scope(
        FocusScope::new("list")
            .roving(config)
            .opener("trigger")
            .initial("m1"),
    );
    assert_eq!(focus.focused(), Some(&id("m1")));

    let mut keys = KeyDispatcher::new();
    // Tab：关闭浮层（DismissOverlay）并从打开者之后移动到下一个停靠点 after。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Tab), &env());
    assert_eq!(outcome.source, Some(KeySource::Overlay));
    assert_eq!(
        outcome.command,
        Some(KeyCommand::DismissOverlay { scope: sid("list") })
    );
    assert_eq!(focus.focused(), Some(&id("after")));
    assert_eq!(
        focus.scope(&sid("list")),
        None,
        "Tab 离开时模型直接关闭该作用域"
    );
    assert!(focus.remove_target(&id("m1")).is_none());
    assert!(focus.remove_target(&id("m2")).is_none());
    // Shift+Tab 从 after 回到 trigger。
    let outcome = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Tab).with_modifiers(Modifiers::SHIFT),
        &env(),
    );
    assert_eq!(focus.focused(), Some(&id("trigger")));
    assert!(outcome.command.is_none());
    assert_eq!(
        focus.tab_stops(),
        vec![id("before"), id("trigger"), id("after")]
    );
}

#[test]
fn clearing_focus_is_refused_while_modal_is_open_and_works_otherwise() {
    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("a").role(FocusRole::Button));
    focus.register_target(
        FocusTarget::new("d1")
            .scope("dialog")
            .role(FocusRole::Button),
    );
    focus.focus(&id("a"), FocusCause::Pointer).expect("focus a");
    let change = focus.clear_focus(FocusCause::Pointer).expect("cleared");
    assert_eq!(change.current, None);
    assert!(!change.focus_visible);
    assert_eq!(change.reason, FocusReason::Cleared);
    assert!(focus.snapshot().focused.is_none());
    focus
        .focus(&id("a"), FocusCause::Keyboard)
        .expect("refocus a");
    focus.open_scope(
        FocusScope::new("dialog")
            .trap(true)
            .opener("a")
            .initial("d1"),
    );
    assert!(
        focus.clear_focus(FocusCause::Pointer).is_none(),
        "模态内不清除焦点"
    );
    assert_eq!(focus.focused(), Some(&id("d1")));
}

/// 打开浮层作用域时，成员按作用域子树计算：浮层内容自带 `FocusScope`（Menu/ListBox 等 roving 组）时，
/// 声明初始项与无 initial 的首个成员回退都进入后代作用域里的合法目标；关闭时连同子作用域归还打开者。
#[test]
fn open_scope_enters_members_of_nested_scopes_and_closes_them_with_the_overlay() {
    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("trigger").role(FocusRole::Button));
    focus.register_target(
        FocusTarget::new("item1")
            .scope("menu-inner")
            .role(FocusRole::MenuItem),
    );
    focus.register_target(
        FocusTarget::new("item2")
            .scope("menu-inner")
            .role(FocusRole::MenuItem),
    );
    focus.register_scope(FocusScope::new("menu-inner").parent("popup"));
    focus
        .focus(&id("trigger"), FocusCause::Keyboard)
        .expect("focus trigger");
    focus.open_scope(FocusScope::new("popup").opener("trigger").initial("item1"));
    assert_eq!(
        focus.focused(),
        Some(&id("item1")),
        "初始项在内容自带的子作用域里也能进入"
    );
    focus
        .focus(&id("trigger"), FocusCause::Keyboard)
        .expect("focus trigger");
    focus.open_scope(FocusScope::new("popup").opener("trigger"));
    assert_eq!(
        focus.focused(),
        Some(&id("item1")),
        "无 initial 时回退到后代作用域的首个合法成员"
    );
    let change = focus.close_scope(&sid("popup")).expect("return to opener");
    assert_eq!(change.current, Some(id("trigger")));
    assert_eq!(change.reason, FocusReason::OpenerRestore);
}
