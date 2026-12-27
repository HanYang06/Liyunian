#![allow(
    clippy::doc_markdown,
    clippy::assert_is_empty,
    clippy::float_cmp,
    clippy::too_many_lines
)]
//! 键盘与快捷键分发模型测试：优先级、IME 抢占、角色激活键、文本输入与滚动上下文、冲突与上下文栈（纯 CPU）。

use std::time::Duration;

use gelv_ui::focus::{
    ActivationKey, FocusCause, FocusId, FocusModel, FocusRole, FocusScope, FocusTarget,
    ImeDisposition, Key, KeyChord, KeyCommand, KeyDispatcher, KeyEnvironment, KeyEvent, KeySource,
    Modifiers, RovingActivation, RovingAxis, RovingFocus, ScopeId, ScrollCommand, ShortcutScope,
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

fn ime(ime: ImeDisposition) -> KeyEnvironment {
    KeyEnvironment::new(ime, Duration::ZERO)
}

fn ctrl(key: Key) -> KeyEvent {
    KeyEvent::press(key).with_modifiers(Modifiers::PRIMARY)
}

fn focus_one(role: FocusRole) -> (FocusModel, FocusId) {
    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("target").role(role));
    focus.register_target(FocusTarget::new("other").role(FocusRole::Button));
    focus
        .focus(&id("target"), FocusCause::Keyboard)
        .expect("focus target");
    (focus, id("target"))
}

#[test]
fn keyboard_dispatch_priority_ime_overlay_control_scope_then_global() {
    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("button").role(FocusRole::Button));
    focus.register_target(FocusTarget::new("field").role(FocusRole::TextInput));
    focus
        .focus(&id("button"), FocusCause::Keyboard)
        .expect("focus button");
    let mut keys = KeyDispatcher::new();
    keys.register_shortcut(
        ShortcutScope::Global,
        KeyChord::with_primary(Key::Character('s')),
        "global-save",
    )
    .expect("register");
    keys.register_shortcut(
        ShortcutScope::Global,
        KeyChord::plain(Key::Enter),
        "global-enter",
    )
    .expect("register");
    keys.register_shortcut(
        ShortcutScope::Scope(sid("panel")),
        KeyChord::with_primary(Key::Character('s')),
        "panel-save",
    )
    .expect("register");
    keys.register_shortcut(
        ShortcutScope::Scope(sid("inner")),
        KeyChord::with_primary(Key::Character('s')),
        "inner-save",
    )
    .expect("register");
    keys.register_shortcut(
        ShortcutScope::Scope(sid("panel")),
        KeyChord::plain(Key::Enter),
        "panel-enter",
    )
    .expect("register");
    keys.push_context(sid("panel"));
    keys.push_context(sid("inner"));
    assert_eq!(keys.context_stack(), &[sid("panel"), sid("inner")]);

    // 1) 输入法消费的键：最高优先，什么都不触发（即使焦点是按钮、有 Enter 快捷键）。
    let outcome = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Enter),
        &ime(ImeDisposition::Consumed),
    );
    assert_eq!(outcome.source, Some(KeySource::Ime));
    assert!(outcome.consumed);
    assert!(outcome.command.is_none());
    assert!(outcome.focus_change.is_none());

    // 2) 焦点控件本地键优先于祖先/全局：Enter 注册在 panel/global，但按钮本地激活获胜。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Enter), &env());
    assert_eq!(outcome.source, Some(KeySource::Control));
    assert_eq!(
        outcome.command,
        Some(KeyCommand::Activate {
            target: id("button"),
            key: ActivationKey::Enter
        })
    );
    assert_eq!(focus.focused(), Some(&id("button")));

    // 3) 祖先上下文栈：内层先于外层先于全局；已消费的键不冒泡。
    let save = ctrl(Key::Character('s'));
    let outcome = keys.dispatch(&mut focus, save, &env());
    assert_eq!(outcome.source, Some(KeySource::Scope));
    assert_eq!(
        outcome.command,
        Some(KeyCommand::Shortcut {
            scope: ShortcutScope::Scope(sid("inner")),
            action: "inner-save".into()
        })
    );
    assert!(keys.pop_context(&sid("inner")));
    let outcome = keys.dispatch(&mut focus, save, &env());
    assert_eq!(
        outcome.command,
        Some(KeyCommand::Shortcut {
            scope: ShortcutScope::Scope(sid("panel")),
            action: "panel-save".into()
        })
    );
    assert!(!keys.pop_context(&sid("inner")), "已弹出的作用域不再弹出");
    assert!(keys.pop_context(&sid("panel")));
    let outcome = keys.dispatch(&mut focus, save, &env());
    assert_eq!(outcome.source, Some(KeySource::Global));
    assert_eq!(
        outcome.command,
        Some(KeyCommand::Shortcut {
            scope: ShortcutScope::Global,
            action: "global-save".into()
        })
    );

    // 4) 修饰键精确匹配：Ctrl+Shift+S、单独 's' 不命中 Ctrl+S。
    let shifted = KeyEvent::press(Key::Character('s'))
        .with_modifiers(Modifiers::PRIMARY.union(Modifiers::SHIFT));
    let outcome = keys.dispatch(&mut focus, shifted, &env());
    assert!(!outcome.consumed, "修饰键不精确匹配时不触发快捷键");
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Character('s')), &env());
    assert!(!outcome.consumed || outcome.command.is_none());

    // 5) 未消费的键作为默认动作/命令返回。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Character('q')), &env());
    assert!(!outcome.consumed);
    assert!(outcome.allows_default());
    assert_eq!(outcome.source, None);
    assert!(outcome.command.is_none());
    assert_eq!(outcome.event, KeyEvent::press(Key::Character('q')));
}

#[test]
fn ime_consuming_blocks_everything_but_composing_declined_keys_still_reach_edit_and_shortcuts() {
    let (mut focus, _) = focus_one(FocusRole::TextInput);
    let mut keys = KeyDispatcher::new();
    keys.register_shortcut(
        ShortcutScope::Global,
        KeyChord::with_primary(Key::Character('s')),
        "save",
    )
    .expect("register");
    // 组字中且输入法未消费：编辑键进入 TextInput 接线。
    let event = KeyEvent::press(Key::Character('a'));
    let outcome = keys.dispatch(&mut focus, event, &ime(ImeDisposition::Composing));
    assert_eq!(outcome.source, Some(KeySource::TextInput));
    assert_eq!(outcome.command, Some(KeyCommand::TextInput(event)));
    // 组字中输入法未消费的非编辑键（主修饰键 S）：进入快捷键分发。
    let outcome = keys.dispatch(
        &mut focus,
        ctrl(Key::Character('s')),
        &ime(ImeDisposition::Composing),
    );
    assert_eq!(outcome.source, Some(KeySource::Global));
    assert_eq!(
        outcome.command,
        Some(KeyCommand::Shortcut {
            scope: ShortcutScope::Global,
            action: "save".into()
        })
    );
    // 组字中方向键：输入法未消费时先给文本输入（不是全局/滚动）。
    let event = KeyEvent::press(Key::ArrowLeft);
    let outcome = keys.dispatch(&mut focus, event, &ime(ImeDisposition::Composing));
    assert_eq!(outcome.command, Some(KeyCommand::TextInput(event)));
    // 输入法消费：任何键都不进入编辑或快捷键。
    let outcome = keys.dispatch(
        &mut focus,
        ctrl(Key::Character('s')),
        &ime(ImeDisposition::Consumed),
    );
    assert_eq!(outcome.source, Some(KeySource::Ime));
    assert!(outcome.command.is_none());
    let outcome = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Character('a')),
        &ime(ImeDisposition::Consumed),
    );
    assert_eq!(outcome.source, Some(KeySource::Ime));
    assert!(outcome.command.is_none());
    // 输入法消费期间不改变 focus-visible（不记录为键盘输入）。
    assert!(focus.focus_visible());
}

#[test]
fn enter_and_space_activation_by_role_respects_press_release_repeat_and_focus_change() {
    // Button：Enter 立即激活；Space 按下挂起、释放激活；按住不重复。
    let (mut focus, target) = focus_one(FocusRole::Button);
    let mut keys = KeyDispatcher::new();
    let activate_enter = KeyCommand::Activate {
        target: target.clone(),
        key: ActivationKey::Enter,
    };
    let activate_space = KeyCommand::Activate {
        target: target.clone(),
        key: ActivationKey::Space,
    };
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Enter), &env());
    assert_eq!(outcome.command, Some(activate_enter.clone()));
    assert_eq!(outcome.source, Some(KeySource::Control));
    let outcome = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Enter).with_repeat(true),
        &env(),
    );
    assert!(outcome.consumed);
    assert!(
        outcome.command.is_none(),
        "按住重复的 Enter 不重复激活破坏性动作"
    );
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Space), &env());
    assert!(outcome.consumed);
    assert!(outcome.command.is_none(), "Space 按下只挂起 pressed");
    // 重复按下不重新挂起、不激活。
    let outcome = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Space).with_repeat(true),
        &env(),
    );
    assert!(outcome.consumed && outcome.command.is_none());
    let outcome = keys.dispatch(&mut focus, KeyEvent::release(Key::Space), &env());
    assert_eq!(outcome.command, Some(activate_space.clone()));
    let outcome = keys.dispatch(&mut focus, KeyEvent::release(Key::Space), &env());
    assert!(!outcome.consumed, "没有挂起的释放不激活");

    // Space 按下后焦点移走：释放不激活旧目标。
    let _ = keys.dispatch(&mut focus, KeyEvent::press(Key::Space), &env());
    let change = focus.move_focus(gelv_ui::focus::TabDirection::Forward, FocusCause::Keyboard);
    assert_eq!(change.and_then(|c| c.current), Some(id("other")));
    let outcome = keys.dispatch(&mut focus, KeyEvent::release(Key::Space), &env());
    assert!(!outcome.consumed);
    assert!(outcome.command.is_none(), "焦点移走后释放不再激活原按钮");

    // CheckBox / Switch：Space 激活；Enter 不绑定。
    for role in [
        FocusRole::CheckBox,
        FocusRole::Switch,
        FocusRole::RadioButton,
    ] {
        let (mut focus, target) = focus_one(role);
        let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Enter), &env());
        assert!(!outcome.consumed, "{role:?} 不绑定 Enter");
        let _ = keys.dispatch(&mut focus, KeyEvent::press(Key::Space), &env());
        let outcome = keys.dispatch(&mut focus, KeyEvent::release(Key::Space), &env());
        assert_eq!(
            outcome.command,
            Some(KeyCommand::Activate {
                target,
                key: ActivationKey::Space
            }),
            "{role:?} 的 Space 激活"
        );
    }

    // ListItem / MenuItem / Option：Enter 立即激活、Space 释放激活。
    for role in [
        FocusRole::ListItem,
        FocusRole::MenuItem,
        FocusRole::Option,
        FocusRole::Link,
    ] {
        let (mut focus, target) = focus_one(role);
        let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Enter), &env());
        assert_eq!(
            outcome.command,
            Some(KeyCommand::Activate {
                target: target.clone(),
                key: ActivationKey::Enter
            }),
            "{role:?} 的 Enter 激活"
        );
        let _ = keys.dispatch(&mut focus, KeyEvent::press(Key::Space), &env());
        let outcome = keys.dispatch(&mut focus, KeyEvent::release(Key::Space), &env());
        assert_eq!(
            outcome.command,
            Some(KeyCommand::Activate {
                target,
                key: ActivationKey::Space
            }),
            "{role:?} 的 Space 激活"
        );
    }

    // Tab / Other：不绑定激活键。
    for role in [FocusRole::Tab, FocusRole::Other] {
        let (mut focus, _) = focus_one(role);
        assert!(
            !keys
                .dispatch(&mut focus, KeyEvent::press(Key::Enter), &env())
                .consumed
        );
        assert!(
            !keys
                .dispatch(&mut focus, KeyEvent::press(Key::Space), &env())
                .consumed
        );
    }

    // 取消/禁用后释放不激活：按下 Space，控件被禁用（焦点回退到另一目标），释放不激活原按钮也不激活新目标。
    let (mut focus, _) = focus_one(FocusRole::Button);
    let mut keys = KeyDispatcher::new();
    let _ = keys.dispatch(&mut focus, KeyEvent::press(Key::Space), &env());
    focus.set_enabled(&id("target"), false);
    assert_eq!(
        focus.focused(),
        Some(&id("other")),
        "禁用焦点后回退到首个停靠点"
    );
    let outcome = keys.dispatch(&mut focus, KeyEvent::release(Key::Space), &env());
    assert!(
        !outcome.consumed,
        "挂起目标是旧控件，焦点变化后释放不再消费"
    );
    assert!(outcome.command.is_none());
}

#[test]
fn text_input_consumes_editing_keys_before_shortcuts_and_tab_still_moves_focus() {
    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("field").role(FocusRole::TextInput));
    focus.register_target(FocusTarget::new("after").role(FocusRole::Button));
    focus
        .focus(&id("field"), FocusCause::Keyboard)
        .expect("focus field");
    let mut keys = KeyDispatcher::new();
    keys.register_shortcut(
        ShortcutScope::Global,
        KeyChord::with_primary(Key::Character('s')),
        "save",
    )
    .expect("register");
    keys.register_shortcut(
        ShortcutScope::Global,
        KeyChord::with_primary(Key::Character('a')),
        "select-all-global",
    )
    .expect("register");
    keys.register_shortcut(
        ShortcutScope::Global,
        KeyChord::with_primary(Key::Character('c')),
        "copy-global",
    )
    .expect("register");
    keys.register_shortcut(
        ShortcutScope::Global,
        KeyChord::plain(Key::Character('q')),
        "quit",
    )
    .expect("register");

    // 编辑/导航键：焦点控件文本输入消费，先于快捷键。
    for event in [
        KeyEvent::press(Key::Character('a')),
        KeyEvent::press(Key::Space),
        KeyEvent::press(Key::Backspace),
        KeyEvent::press(Key::Delete),
        KeyEvent::press(Key::Enter),
        KeyEvent::press(Key::ArrowLeft),
        KeyEvent::press(Key::ArrowUp),
        KeyEvent::press(Key::Home),
        KeyEvent::press(Key::End),
        KeyEvent::press(Key::PageUp),
        KeyEvent::press(Key::PageDown),
        KeyEvent::press(Key::Character('a')).with_modifiers(Modifiers::SHIFT),
    ] {
        let outcome = keys.dispatch(&mut focus, event, &env());
        assert_eq!(outcome.source, Some(KeySource::TextInput), "{event:?}");
        assert_eq!(
            outcome.command,
            Some(KeyCommand::TextInput(event)),
            "{event:?}"
        );
        assert!(outcome.consumed);
    }
    // 主修饰键编辑组合（全选/复制/剪切/粘贴/撤销/重做）由文本输入消费，不触发同名全局快捷键。
    for key in ['a', 'c', 'v', 'x', 'z', 'y'] {
        let event = ctrl(Key::Character(key));
        let outcome = keys.dispatch(&mut focus, event, &env());
        assert_eq!(outcome.source, Some(KeySource::TextInput), "Ctrl+{key}");
        assert_eq!(outcome.command, Some(KeyCommand::TextInput(event)));
    }
    let redo = KeyEvent::press(Key::Character('z'))
        .with_modifiers(Modifiers::PRIMARY.union(Modifiers::SHIFT));
    let outcome = keys.dispatch(&mut focus, redo, &env());
    assert_eq!(outcome.command, Some(KeyCommand::TextInput(redo)));
    // 追加编辑键的修饰键变体（Ctrl+Backspace/方向键）也归文本输入。
    for key in [Key::Backspace, Key::Delete, Key::ArrowLeft, Key::Home] {
        let event = ctrl(key);
        let outcome = keys.dispatch(&mut focus, event, &env());
        assert_eq!(
            outcome.command,
            Some(KeyCommand::TextInput(event)),
            "Ctrl+{key:?}"
        );
    }
    // 非编辑快捷键仍触发全局：Ctrl+S。
    let outcome = keys.dispatch(&mut focus, ctrl(Key::Character('s')), &env());
    assert_eq!(outcome.source, Some(KeySource::Global));
    assert_eq!(
        outcome.command,
        Some(KeyCommand::Shortcut {
            scope: ShortcutScope::Global,
            action: "save".into()
        })
    );
    // 未修饰的普通字符不被全局单键快捷键抢走（文本输入先消费）。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Character('q')), &env());
    assert_eq!(outcome.source, Some(KeySource::TextInput));
    // Esc 不被文本输入消费：无浮层/快捷键时未消费。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Escape), &env());
    assert!(!outcome.consumed);
    // Tab 走焦点顺序（不被文本输入消费、不插入制表符）。
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::Tab), &env());
    assert_eq!(outcome.source, Some(KeySource::Focus));
    assert_eq!(
        outcome
            .focus_change
            .as_ref()
            .and_then(|c| c.current.clone()),
        Some(id("after"))
    );
    assert!(outcome.command.is_none());
    // Shift+Tab 回退到文本输入。
    let outcome = keys.dispatch(
        &mut focus,
        KeyEvent::press(Key::Tab).with_modifiers(Modifiers::SHIFT),
        &env(),
    );
    assert_eq!(focus.focused(), Some(&id("field")));
    assert!(outcome.consumed);
    // 释放事件不参与编辑（只有 Space 的释放用于激活）。
    let outcome = keys.dispatch(&mut focus, KeyEvent::release(Key::Character('a')), &env());
    assert!(!outcome.consumed);
}

#[test]
fn scroll_context_navigation_keys_are_consumed_by_focused_control_before_shortcuts() {
    let mut focus = FocusModel::new();
    focus.register_target(
        FocusTarget::new("scroller")
            .role(FocusRole::Other)
            .scrollable(true)
            .tab_stop(false),
    );
    focus.register_target(FocusTarget::new("button").role(FocusRole::Button));
    focus.register_target(
        FocusTarget::new("item1")
            .scope("list")
            .role(FocusRole::Option)
            .scrollable(true),
    );
    focus.register_target(
        FocusTarget::new("item2")
            .scope("list")
            .role(FocusRole::Option),
    );
    let config = RovingFocus::new(RovingAxis::Vertical, RovingActivation::OnConfirm);
    focus.register_scope(FocusScope::new("list").roving(config));
    let mut keys = KeyDispatcher::new();
    for key in [
        Key::ArrowDown,
        Key::ArrowUp,
        Key::PageDown,
        Key::PageUp,
        Key::Home,
        Key::End,
    ] {
        keys.register_shortcut(ShortcutScope::Global, KeyChord::plain(key), "global-nav")
            .expect("register");
    }
    focus
        .focus(&id("scroller"), FocusCause::Keyboard)
        .expect("focus scroller");
    for (key, expected) in [
        (Key::ArrowDown, ScrollCommand::LineDown),
        (Key::ArrowUp, ScrollCommand::LineUp),
        (Key::PageDown, ScrollCommand::PageDown),
        (Key::PageUp, ScrollCommand::PageUp),
        (Key::Home, ScrollCommand::Home),
        (Key::End, ScrollCommand::End),
    ] {
        let outcome = keys.dispatch(&mut focus, KeyEvent::press(key), &env());
        assert_eq!(outcome.source, Some(KeySource::Scroll), "{key:?}");
        assert_eq!(
            outcome.command,
            Some(KeyCommand::Scroll(expected)),
            "{key:?}"
        );
    }
    // 非滚动控件上同键落到全局快捷键。
    focus
        .focus(&id("button"), FocusCause::Keyboard)
        .expect("focus button");
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::ArrowDown), &env());
    assert_eq!(outcome.source, Some(KeySource::Global));
    // roving 组内方向键先由组处理（不滚滚动容器，也不落全局）。
    focus
        .focus(&id("item1"), FocusCause::Keyboard)
        .expect("focus item");
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::ArrowDown), &env());
    assert_eq!(outcome.source, Some(KeySource::Control));
    assert!(outcome.command.is_none(), "OnConfirm 的方向键只移动活动项");
    assert_eq!(focus.focused(), Some(&id("item2")));
    // 组内不被绑定且成员声明滚动上下文时（此处 item2 未声明）落到全局；PageDown 在 roving 组未绑定 → 若成员可滚动则滚动。
    focus
        .focus(&id("item1"), FocusCause::Keyboard)
        .expect("focus item");
    let outcome = keys.dispatch(&mut focus, KeyEvent::press(Key::PageDown), &env());
    assert_eq!(
        outcome.source,
        Some(KeySource::Scroll),
        "PageDown 在 roving 组未绑定 → 滚动上下文"
    );
    assert_eq!(
        outcome.command,
        Some(KeyCommand::Scroll(ScrollCommand::PageDown))
    );
    // 主修饰键的方向键不属于编辑/滚动（无全局 → 未消费）。
    let outcome = keys.dispatch(&mut focus, ctrl(Key::ArrowDown), &env());
    assert!(!outcome.consumed);
}

#[test]
fn shortcut_conflicts_are_reported_and_ambiguous_chords_never_execute_a_side() {
    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("button").role(FocusRole::Button));
    focus
        .focus(&id("button"), FocusCause::Keyboard)
        .expect("focus button");
    let chord = KeyChord::with_primary(Key::Character('s'));
    let save = ctrl(Key::Character('s'));

    let mut keys = KeyDispatcher::new();
    keys.register_shortcut(ShortcutScope::Global, chord, "save")
        .expect("first wins");
    let conflict = keys
        .register_shortcut(ShortcutScope::Global, chord, "search")
        .expect_err("same scope same chord conflicts");
    assert_eq!(conflict.scope, ShortcutScope::Global);
    assert_eq!(conflict.chord, chord);
    assert_eq!(conflict.existing, "save".into());
    assert_eq!(conflict.requested, "search".into());
    assert_eq!(keys.shortcuts().conflicts().len(), 1);
    // 冲突组合：被消费但不执行任何动作（不靠注册顺序）。
    let outcome = keys.dispatch(&mut focus, save, &env());
    assert!(outcome.consumed);
    assert_eq!(outcome.source, Some(KeySource::Conflict));
    assert!(outcome.command.is_none());
    // 同动作重复注册幂等，不算冲突。
    keys.register_shortcut(ShortcutScope::Global, chord, "save")
        .expect("idempotent");
    assert_eq!(keys.shortcuts().conflicts().len(), 1);

    // 反序注册（先 search 后 save）同样冲突、同样不执行：结果与顺序无关。
    let mut reverse = KeyDispatcher::new();
    reverse
        .register_shortcut(ShortcutScope::Global, chord, "search")
        .expect("first");
    let conflict = reverse
        .register_shortcut(ShortcutScope::Global, chord, "save")
        .expect_err("conflict");
    assert_eq!(conflict.existing, "search".into());
    assert_eq!(conflict.requested, "save".into());
    let outcome = reverse.dispatch(&mut focus, save, &env());
    assert_eq!(outcome.source, Some(KeySource::Conflict));
    assert!(outcome.command.is_none());

    // 同组合注册在更内层作用域不冲突：上下文作用域先命中，不被全局冲突影响。
    keys.push_context(sid("panel"));
    keys.register_shortcut(ShortcutScope::Scope(sid("panel")), chord, "panel-save")
        .expect("different scope");
    let outcome = keys.dispatch(&mut focus, save, &env());
    assert_eq!(outcome.source, Some(KeySource::Scope));
    assert_eq!(
        outcome.command,
        Some(KeyCommand::Shortcut {
            scope: ShortcutScope::Scope(sid("panel")),
            action: "panel-save".into()
        })
    );
    // 全局冲突仍在（不被内层注册解决），弹出上下文后回到冲突。
    assert_eq!(keys.shortcuts().conflicts().len(), 1);
    assert!(keys.pop_context(&sid("panel")));
    let outcome = keys.dispatch(&mut focus, save, &env());
    assert_eq!(outcome.source, Some(KeySource::Conflict));

    // 按住重复的快捷键不重复执行动作（仍消费该组合）。
    let mut single = KeyDispatcher::new();
    single
        .register_shortcut(
            ShortcutScope::Global,
            KeyChord::with_primary(Key::Character('z')),
            "undo",
        )
        .expect("register");
    let undo = ctrl(Key::Character('z'));
    let outcome = single.dispatch(&mut focus, undo, &env());
    assert_eq!(
        outcome.command,
        Some(KeyCommand::Shortcut {
            scope: ShortcutScope::Global,
            action: "undo".into()
        })
    );
    let outcome = single.dispatch(&mut focus, undo.with_repeat(true), &env());
    assert!(outcome.consumed);
    assert_eq!(outcome.source, Some(KeySource::Global));
    assert!(outcome.command.is_none(), "按住重复不重复执行快捷键动作");
}

#[test]
fn modal_blocks_background_context_and_global_shortcuts_but_keeps_modal_scoped_shortcuts() {
    let mut focus = FocusModel::new();
    focus.register_target(FocusTarget::new("open").role(FocusRole::Button));
    focus.register_target(
        FocusTarget::new("d1")
            .scope("dialog")
            .role(FocusRole::Button),
    );
    focus
        .focus(&id("open"), FocusCause::Keyboard)
        .expect("focus open");
    let mut keys = KeyDispatcher::new();
    keys.register_shortcut(
        ShortcutScope::Global,
        KeyChord::with_primary(Key::Character('s')),
        "save",
    )
    .expect("register");
    keys.register_shortcut(
        ShortcutScope::Scope(sid("panel")),
        KeyChord::with_primary(Key::Character('s')),
        "panel-save",
    )
    .expect("register");
    keys.register_shortcut(
        ShortcutScope::Scope(sid("dialog")),
        KeyChord::with_primary(Key::Character('s')),
        "dialog-save",
    )
    .expect("register");
    keys.push_context(sid("panel"));
    // 模态打开前：上下文作用域快捷键生效。
    let outcome = keys.dispatch(&mut focus, ctrl(Key::Character('s')), &env());
    assert_eq!(
        outcome.command,
        Some(KeyCommand::Shortcut {
            scope: ShortcutScope::Scope(sid("panel")),
            action: "panel-save".into()
        })
    );
    focus.open_scope(
        FocusScope::new("dialog")
            .trap(true)
            .opener("open")
            .initial("d1"),
    );
    // 模态打开：后台 panel 与全局快捷键全部失效；模态作用域自己的快捷键仍生效。
    let outcome = keys.dispatch(&mut focus, ctrl(Key::Character('s')), &env());
    assert_eq!(
        outcome.command,
        Some(KeyCommand::Shortcut {
            scope: ShortcutScope::Scope(sid("dialog")),
            action: "dialog-save".into()
        })
    );
    // 弹出后台上下文不会让后台快捷键在模态打开时恢复。
    keys.pop_context(&sid("panel"));
    let outcome = keys.dispatch(&mut focus, ctrl(Key::Character('s')), &env());
    assert_eq!(outcome.source, Some(KeySource::Scope));
    // 模态未注册同名快捷键的后台键（如 Ctrl+O）不落全局。
    keys.register_shortcut(
        ShortcutScope::Global,
        KeyChord::with_primary(Key::Character('o')),
        "open",
    )
    .expect("register");
    let outcome = keys.dispatch(&mut focus, ctrl(Key::Character('o')), &env());
    assert!(!outcome.consumed, "模态打开时全局快捷键失效");
    assert!(outcome.command.is_none());
    // 关闭模态后全局快捷键恢复。
    focus.close_scope(&sid("dialog"));
    focus
        .focus(&id("open"), FocusCause::Keyboard)
        .expect("focus open");
    let outcome = keys.dispatch(&mut focus, ctrl(Key::Character('o')), &env());
    assert_eq!(outcome.source, Some(KeySource::Global));
    assert_eq!(
        outcome.command,
        Some(KeyCommand::Shortcut {
            scope: ShortcutScope::Global,
            action: "open".into()
        })
    );
}
#[test]
fn combobox_role_enter_activates_and_arrows_emit_expand_step() {
    let (mut focus, target) = focus_one(FocusRole::ComboBox);
    let mut keys = KeyDispatcher::new();
    // Enter 激活（打开请求）不变。
    let enter = keys.dispatch(&mut focus, KeyEvent::press(Key::Enter), &env());
    assert_eq!(enter.source, Some(KeySource::Control));
    assert_eq!(
        enter.command,
        Some(KeyCommand::Activate {
            target: target.clone(),
            key: ActivationKey::Enter,
        }),
        "ComboBox Enter 仍是普通激活"
    );
    // 关闭态 Down/Up 产生 Expand 命令（打开并前进一步/后退一步）。
    let down = keys.dispatch(&mut focus, KeyEvent::press(Key::ArrowDown), &env());
    assert_eq!(
        down.command,
        Some(KeyCommand::Expand {
            target: target.clone(),
            step: gelv_ui::focus::ExpandStep::Next,
        }),
        "ArrowDown → Expand Next"
    );
    let up = keys.dispatch(&mut focus, KeyEvent::press(Key::ArrowUp), &env());
    assert_eq!(
        up.command,
        Some(KeyCommand::Expand {
            target: target.clone(),
            step: gelv_ui::focus::ExpandStep::Previous,
        }),
        "ArrowUp → Expand Previous"
    );
    // 重复按键不重复产生展开命令（仍消费）。
    let repeat = keys.dispatch(
        &mut focus,
        KeyEvent {
            repeat: true,
            ..KeyEvent::press(Key::ArrowDown)
        },
        &env(),
    );
    assert!(
        repeat.consumed && repeat.command.is_none(),
        "重复 Down 不重复展开"
    );
    // 普通按钮的 Down 不属于控件本地键（落到未处理）。
    let (mut button_focus, _) = focus_one(FocusRole::Button);
    let mut other = KeyDispatcher::new();
    let outcome = other.dispatch(&mut button_focus, KeyEvent::press(Key::ArrowDown), &env());
    assert!(outcome.command.is_none(), "Button 不产生 Expand");
}
