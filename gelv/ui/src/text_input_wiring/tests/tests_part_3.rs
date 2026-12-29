#[allow(clippy::wildcard_imports)]
use super::*;

    #[test]
    fn pointer_down_places_caret_extends_with_shift_and_drag_selects() {
        let state = multi("ab\ncd");
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        let down = pointer_down(
            &state,
            &mut controller,
            plain(),
            Point::new(5.0, 5.0),
            false,
            &mut host,
        );
        assert!(down.consumed && down.selection_changed && !down.text_changed);
        assert_eq!(selection_of(&state), (1, 1));
        assert!(controller.is_dragging());
        // 拖到下一行 x10：最近边界 4。
        let moved = pointer_move(
            &state,
            &mut controller,
            plain(),
            Point::new(10.0, 30.0),
            &mut host,
        );
        assert!(moved.consumed && moved.selection_changed);
        assert_eq!(selection_of(&state), (1, 4));
        // 拖出控件右下：夹到最后一行行尾 5。
        pointer_move(
            &state,
            &mut controller,
            plain(),
            Point::new(500.0, 500.0),
            &mut host,
        );
        assert_eq!(selection_of(&state), (1, 5));
        // 拖出控件上方/左侧：夹到第一行行首 0。
        pointer_move(
            &state,
            &mut controller,
            plain(),
            Point::new(-50.0, -50.0),
            &mut host,
        );
        assert_eq!(selection_of(&state), (1, 0));
        assert!(pointer_up(&mut controller));
        assert!(!controller.is_dragging());
        assert!(!pointer_up(&mut controller), "抬起后再次抬起没有拖动可结束");
        let idle_move = pointer_move(
            &state,
            &mut controller,
            plain(),
            Point::new(10.0, 30.0),
            &mut host,
        );
        assert!(!idle_move.consumed);
        assert_eq!(selection_of(&state), (1, 0));
        // Shift+点击：从当前选区 anchor 扩展（anchor 1，点行 1 行首 3 → 选区 1..3）。
        let extend = pointer_down(
            &state,
            &mut controller,
            plain(),
            Point::new(0.0, 30.0),
            true,
            &mut host,
        );
        assert!(extend.consumed && extend.selection_changed);
        assert_eq!(selection_of(&state), (1, 3));
        assert!(pointer_up(&mut controller));
        // 普通点击清掉旧选区并开始新的拖动锚点；点击空行落到空行行首。
        let state = multi("ab\n\ncd");
        let mut controller = TextInputController::new();
        pointer_down(
            &state,
            &mut controller,
            plain(),
            Point::new(40.0, 30.0),
            false,
            &mut host,
        );
        assert_eq!(selection_of(&state), (3, 3));
        assert!(pointer_up(&mut controller));
        // 只读控件允许定位与拖动选择（用于复制），不改文本。
        let readonly_state = single("hello");
        let mut controller = TextInputController::new();
        let down = pointer_down(
            &readonly_state,
            &mut controller,
            readonly(),
            Point::new(1.0, 5.0),
            false,
            &mut host,
        );
        assert!(down.consumed && down.selection_changed && !down.text_changed);
        pointer_move(
            &readonly_state,
            &mut controller,
            readonly(),
            Point::new(100.0, 5.0),
            &mut host,
        );
        assert_eq!(selection_of(&readonly_state), (0, 5));
        assert_eq!(readonly_state.text(), "hello");
        assert!(pointer_up(&mut controller));
        // 禁用控件不响应指针。
        let down = pointer_down(
            &state,
            &mut controller,
            disabled(),
            Point::new(0.0, 0.0),
            false,
            &mut host,
        );
        assert!(!down.consumed);
    }

    #[test]
    fn pointer_down_commits_composition_before_placing_the_caret() {
        let state = single("ab");
        state.with_model(|model| model.set_caret(1));
        let mut host = TestHost::new();
        apply_ime(
            &state,
            plain(),
            ImeEvent::Update {
                preedit: "XY".into(),
                caret: None,
            },
            &mut host,
        );
        assert_eq!(state.display().text, "aXYb");
        assert_eq!(state.display().caret, 3);
        let mut controller = TextInputController::new();
        let down = pointer_down(
            &state,
            &mut controller,
            plain(),
            Point::new(0.0, 5.0),
            false,
            &mut host,
        );
        assert!(down.consumed && down.text_changed && down.composition_changed);
        assert_eq!(
            state.text(),
            "aXYb",
            "点击先确认组字（preedit 一次整体写入）"
        );
        assert_eq!(selection_of(&state), (0, 0));
        assert!(state.display().selection.is_some());
        assert!(controller.is_dragging());
        assert!(pointer_up(&mut controller));
    }

    #[test]
    fn semantics_describe_the_textbox_and_set_value_uses_a_history_transaction() {
        let state = single("ab");
        state.with_model(|model| model.set_selection(0, 1));
        let described = semantics(&state, plain(), false);
        assert_eq!(described.role, Role::TextInput);
        assert_eq!(described.value, "ab");
        assert_eq!(described.selection, Selection::new(0, 1));
        assert!(!described.read_only && !described.disabled && !described.invalid);
        assert!(described.accepts_set_value);
        assert_eq!(
            TextInputSemantics::ACTIONS,
            [Action::SetValue, Action::Focus]
        );
        let multi_state = multi("a\nb");
        let described = semantics(&multi_state, readonly(), true);
        assert_eq!(described.role, Role::MultilineTextInput);
        assert_eq!(described.value, "a\nb");
        assert!(described.read_only && described.invalid && !described.disabled);
        assert!(!described.accepts_set_value);
        let described = semantics(&state, disabled(), false);
        assert!(described.disabled && !described.read_only && !described.accepts_set_value);
        // SetValue：一次可撤销的用户级替换；文本改变时 text_changed（一次 on_change）。
        let mut host = TestHost::new();
        let set = apply_set_value(&state, plain(), "你好\r\n世界", &mut host);
        assert!(set.consumed && set.text_changed && set.needs_relayout && set.selection_changed);
        assert_eq!(state.text(), "你好 世界", "单行把 CRLF 归一化为空格");
        assert_eq!(selection_of(&state), (13, 13));
        // 相同文本的 SetValue 不改文本、不报告变化。
        let same = apply_set_value(&state, plain(), "你好 世界", &mut host);
        assert!(same.consumed && !same.text_changed && !same.needs_relayout);
        // 撤销 SetValue：恢复旧文本（它进入了历史、是单个可撤销事务）。
        let mut controller = TextInputController::new();
        let undo = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('z'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(undo.text_changed);
        assert_eq!(state.text(), "ab");
        // 只读/禁用拒绝 SetValue。
        let denied = apply_set_value(&state, readonly(), "zz", &mut host);
        assert!(!denied.consumed && !denied.text_changed);
        assert_eq!(state.text(), "ab");
        // 多行 SetValue：保留换行、CRLF 归一化为 LF。
        let multi_state = multi("");
        let set = apply_set_value(&multi_state, plain(), "l1\r\nl2", &mut host);
        assert!(set.text_changed);
        assert_eq!(multi_state.text(), "l1\nl2");
    }

    #[test]
    fn state_handles_share_buffers_track_binding_and_recover_from_poisoning() {
        // 克隆共享同一缓冲区；不同句柄身份不同。
        let state = single("ab");
        let clone = state.clone();
        assert!(state.same_buffer(&clone));
        assert_eq!(state.buffer_identity(), clone.buffer_identity());
        assert_ne!(state.buffer_identity(), single("ab").buffer_identity());
        // 一个缓冲区只允许一个控件绑定：不同 owner 冲突、同 owner 幂等；非持有者不能解除。
        assert_eq!(state.bind_owner(7), Ok(()));
        assert_eq!(state.bound_owner(), Some(7));
        assert_eq!(clone.bound_owner(), Some(7));
        assert_eq!(
            state.bind_owner(8),
            Err(7),
            "第二个控件绑定同一缓冲区被拒绝"
        );
        assert_eq!(state.bind_owner(7), Ok(()));
        state.unbind_owner(8);
        assert_eq!(state.bound_owner(), Some(7));
        state.unbind_owner(7);
        assert_eq!(state.bound_owner(), None);
        assert_eq!(state.bind_owner(8), Ok(()));
        // 克隆共享内核状态：一方 set_text 另一方可见；set_text 清历史（单/多行归一化在集成测试覆盖）。
        clone.set_text("xy");
        assert_eq!(state.text(), "xy");
        // replace_text_with_history 是一次可撤销的用户级替换。
        state.replace_text_with_history("zz");
        assert_eq!(state.text(), "zz");
        let mut controller = TextInputController::new();
        let mut host = TestHost::new();
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('z'), Modifiers::PRIMARY),
            &mut host,
        );
        assert_eq!(state.text(), "xy");
        // 锁中毒按恢复处理：panic 后仍可读写，不永久失效。
        let poisoned = state.clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            poisoned.with_model(|_| panic!("测试：持锁期间 panic"));
        }));
        assert!(result.is_err());
        assert_eq!(state.text(), "xy", "中毒后仍能读取内核数据");
        state.set_text("after");
        assert_eq!(state.text(), "after");
    }
