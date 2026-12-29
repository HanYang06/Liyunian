#[allow(clippy::wildcard_imports)]
use super::*;

    #[test]
    fn undo_redo_and_clipboard_paste_follow_normalisation_rules() {
        let state = single("");
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        host.now = Duration::from_millis(0);
        press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::Character('a')),
            &mut host,
        );
        host.now = Duration::from_millis(600);
        press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::Character('b')),
            &mut host,
        );
        assert_eq!(state.text(), "ab");
        let undo = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('z'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(undo.consumed && undo.text_changed && undo.needs_relayout);
        assert_eq!(state.text(), "a");
        let undo_again = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('z'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(undo_again.text_changed);
        assert_eq!(state.text(), "");
        let redo = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('y'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(redo.text_changed);
        assert_eq!(state.text(), "a");
        let redo_shift = press_key(
            &state,
            &mut controller,
            plain(),
            chord(
                Key::Character('z'),
                Modifiers::PRIMARY.union(Modifiers::SHIFT),
            ),
            &mut host,
        );
        assert!(redo_shift.text_changed);
        assert_eq!(state.text(), "ab");
        // 单行粘贴：CRLF/CR/LF/制表符都归一化为空格。
        host.clipboard = MemoryClipboard::with_text("x\r\ny\tz\rw");
        let paste = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('v'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(paste.consumed && paste.text_changed && paste.needs_relayout);
        assert_eq!(state.text(), "abx y z w");
        // 空剪贴板粘贴：消费但不改文本。
        host.clipboard = MemoryClipboard::new();
        let empty = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('v'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(empty.consumed && !empty.text_changed && !empty.clipboard_written);
        assert_eq!(state.text(), "abx y z w");
        // 多行粘贴：保留换行，CRLF/CR 归一化为 LF。
        let multi_state = multi("");
        host.clipboard = MemoryClipboard::with_text("l1\r\nl2\rl3");
        let paste = press_key(
            &multi_state,
            &mut controller,
            plain(),
            chord(Key::Character('v'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(paste.text_changed);
        assert_eq!(multi_state.text(), "l1\nl2\nl3");
    }

    #[test]
    fn copy_and_cut_write_the_host_clipboard_and_only_cut_changes_text() {
        let state = single("hello world");
        state.with_model(|model| model.set_selection(6, 11));
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        let copy = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('c'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(
            copy.consumed
                && copy.clipboard_written
                && !copy.text_changed
                && !copy.selection_changed
        );
        assert_eq!(host.clipboard.text(), "world");
        assert_eq!(state.text(), "hello world");
        let cut = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('x'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(cut.consumed && cut.clipboard_written && cut.text_changed);
        assert_eq!(host.clipboard.text(), "world");
        assert_eq!(state.text(), "hello ");
        assert_eq!(selection_of(&state), (6, 6));
        // 无选区复制：消费但不写剪贴板。
        host.clipboard = MemoryClipboard::new();
        let copy = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('c'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(copy.consumed && !copy.clipboard_written);
        assert_eq!(host.clipboard.text(), "");
    }

    #[test]
    fn vertical_navigation_line_edges_and_pages_follow_layout() {
        let state = multi("ab\ncd\nef");
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        let home = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Home, Modifiers::PRIMARY),
            &mut host,
        );
        assert!(home.selection_changed);
        assert_eq!(selection_of(&state), (0, 0));
        let down = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowDown),
            &mut host,
        );
        assert!(
            down.consumed && down.selection_changed && !down.text_changed && !down.needs_relayout
        );
        assert_eq!(selection_of(&state), (3, 3));
        assert_eq!(controller.goal_x(), Some(0.0));
        press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowDown),
            &mut host,
        );
        assert_eq!(selection_of(&state), (6, 6));
        // 到底后再下移：光标不动。
        let bottom = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowDown),
            &mut host,
        );
        assert!(!bottom.selection_changed);
        assert_eq!(selection_of(&state), (6, 6));
        // End：当前可视行行尾 8；Home：行首 6；水平移动清掉目标列。
        press_key(&state, &mut controller, plain(), press(Key::End), &mut host);
        assert_eq!(selection_of(&state), (8, 8));
        assert_eq!(controller.goal_x(), None);
        press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::Home),
            &mut host,
        );
        assert_eq!(selection_of(&state), (6, 6));
        press_key(&state, &mut controller, plain(), press(Key::End), &mut host);
        assert_eq!(selection_of(&state), (8, 8));
        // Shift+Home 扩展选区（anchor 8, focus 6）。
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Home, Modifiers::SHIFT),
            &mut host,
        );
        assert_eq!(selection_of(&state), (8, 6));
        // 向上移动从活动端（focus 6，行 2 行首 x0）按目标列 0 移到行 1 行首 3、再移到行 0 行首 0。
        press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowUp),
            &mut host,
        );
        assert_eq!(selection_of(&state), (3, 3));
        press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowUp),
            &mut host,
        );
        assert_eq!(selection_of(&state), (0, 0));
        // Shift+Down 保持 anchor 0 扩展：行 1 行首 3。
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::ArrowDown, Modifiers::SHIFT),
            &mut host,
        );
        assert_eq!(selection_of(&state), (0, 3));
        // PageDown/PageUp 按 page_lines 行步长：5 行文本从行 0 翻 2 行到行 2。
        let paged = multi("a\nb\nc\nd\ne");
        let mut host = TestHost::new();
        host.page_lines = 2;
        let mut controller = TextInputController::new();
        press_key(
            &paged,
            &mut controller,
            plain(),
            chord(Key::Home, Modifiers::PRIMARY),
            &mut host,
        );
        let page_down = press_key(
            &paged,
            &mut controller,
            plain(),
            press(Key::PageDown),
            &mut host,
        );
        assert!(page_down.selection_changed);
        assert_eq!(selection_of(&paged), (4, 4));
        let page_up = press_key(
            &paged,
            &mut controller,
            plain(),
            press(Key::PageUp),
            &mut host,
        );
        assert!(page_up.selection_changed);
        assert_eq!(selection_of(&paged), (0, 0));
        // 从行 4 再 PageDown：夹到最后一行行首 8。
        paged.with_model(|model| model.set_caret(8));
        press_key(
            &paged,
            &mut controller,
            plain(),
            press(Key::PageDown),
            &mut host,
        );
        assert_eq!(selection_of(&paged), (8, 8));
    }

    #[test]
    fn paragraph_jumps_and_document_edges() {
        let state = multi("aa\nbb\ncc");
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Home, Modifiers::PRIMARY),
            &mut host,
        );
        assert_eq!(selection_of(&state), (0, 0));
        for expected in [3usize, 6, 8] {
            let apply = press_key(
                &state,
                &mut controller,
                plain(),
                chord(Key::ArrowDown, Modifiers::PRIMARY),
                &mut host,
            );
            assert!(apply.consumed && apply.selection_changed && !apply.text_changed);
            assert_eq!(selection_of(&state), (expected, expected));
        }
        // 已在文末：Ctrl+Down 被消费但没有变化。
        let at_end = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::ArrowDown, Modifiers::PRIMARY),
            &mut host,
        );
        assert!(at_end.consumed && !at_end.selection_changed && !at_end.text_changed);
        assert_eq!(selection_of(&state), (8, 8));
        for expected in [6usize, 3, 0] {
            press_key(
                &state,
                &mut controller,
                plain(),
                chord(Key::ArrowUp, Modifiers::PRIMARY),
                &mut host,
            );
            assert_eq!(selection_of(&state), (expected, expected));
        }
        let at_start = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::ArrowUp, Modifiers::PRIMARY),
            &mut host,
        );
        assert!(at_start.consumed && !at_start.selection_changed);
        assert_eq!(selection_of(&state), (0, 0));
        // 重新把光标放到文首，供后面的 Shift 扩展断言使用。
        state.with_model(|model| model.set_caret(0));
        // Shift + 主修饰键向下扩展选区：anchor 0, focus 3。
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::ArrowDown, Modifiers::PRIMARY.union(Modifiers::SHIFT)),
            &mut host,
        );
        assert_eq!(selection_of(&state), (0, 3));
        // Ctrl+Down 从行尾（换行前）跳到下一段起点；Ctrl+End 到文末；Ctrl+Home 到文首。
        state.with_model(|model| model.set_caret(2));
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::ArrowDown, Modifiers::PRIMARY),
            &mut host,
        );
        assert_eq!(selection_of(&state), (3, 3));
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::End, Modifiers::PRIMARY),
            &mut host,
        );
        assert_eq!(selection_of(&state), (8, 8));
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Home, Modifiers::PRIMARY),
            &mut host,
        );
        assert_eq!(selection_of(&state), (0, 0));
    }

    #[test]
    fn caret_is_scrolled_into_view_with_minimal_scroll_state_changes() {
        let state = multi("aa\nbb\ncc");
        let scroll = ScrollState::new();
        scroll.set_axis(ScrollAxis::Vertical);
        scroll.set_metrics(Size::new(100.0, 44.0), Size::new(100.0, 66.0));
        let mut host = TestHost::new();
        host.scroll = Some(scroll.clone());
        let mut controller = TextInputController::new();
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Home, Modifiers::PRIMARY),
            &mut host,
        );
        assert_eq!(scroll.offset().y, 0.0);
        let first = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowDown),
            &mut host,
        );
        assert_eq!(selection_of(&state), (3, 3));
        assert!(!first.scrolled);
        assert_eq!(scroll.offset().y, 0.0);
        let second = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowDown),
            &mut host,
        );
        assert_eq!(selection_of(&state), (6, 6));
        assert!(second.scrolled);
        assert_eq!(scroll.offset().y, 22.0, "行 2 刚好露出：只滚 22dp");
        // 回到完全可见的行 1：不再滚动。
        let up = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowUp),
            &mut host,
        );
        assert_eq!(selection_of(&state), (3, 3));
        assert!(!up.scrolled);
        assert_eq!(scroll.offset().y, 22.0);
        // 单行横向：8 个 ASCII = 64 宽，在 30 宽视口里；End 后滚到刚好露出右缘（64 - 30 = 34）。
        let single_state = single("abcdefgh");
        let scroll = ScrollState::new();
        scroll.set_axis(ScrollAxis::Horizontal);
        scroll.set_metrics(Size::new(30.0, 22.0), Size::new(64.0, 22.0));
        let mut host = TestHost::new();
        host.scroll = Some(scroll.clone());
        let mut controller = TextInputController::new();
        press_key(
            &single_state,
            &mut controller,
            plain(),
            chord(Key::Home, Modifiers::PRIMARY),
            &mut host,
        );
        let end = press_key(
            &single_state,
            &mut controller,
            plain(),
            press(Key::End),
            &mut host,
        );
        assert!(end.scrolled);
        assert_eq!(scroll.offset().x, 34.0);
        assert_eq!(scroll.offset().y, 0.0);
        // 再次 End 不重复滚动；Home 滚回可见区。
        let again = press_key(
            &single_state,
            &mut controller,
            plain(),
            press(Key::End),
            &mut host,
        );
        assert!(!again.scrolled);
        let home = press_key(
            &single_state,
            &mut controller,
            plain(),
            press(Key::Home),
            &mut host,
        );
        assert!(home.scrolled);
        assert_eq!(scroll.offset().x, 0.0);
    }

    #[test]
    fn composition_updates_the_display_snapshot_without_touching_committed_text() {
        let state = single("");
        let mut host = TestHost::new();
        let started = apply_ime(
            &state,
            plain(),
            ImeEvent::Update {
                preedit: "n".into(),
                caret: None,
            },
            &mut host,
        );
        assert!(
            started.consumed
                && started.composition_changed
                && !started.text_changed
                && started.needs_relayout
        );
        assert!(started.redraw() && !started.submitted);
        assert_eq!(state.text(), "");
        let display = state.display();
        assert!(display.is_composing());
        assert_eq!(display.text, "n");
        assert_eq!(display.caret, 1);
        assert!(display.selection.is_none());
        assert_eq!(
            display.composition,
            Some(DisplayComposition {
                start: 0,
                end: 1,
                caret: 1
            })
        );
        // 更新 preedit：不写已提交缓冲区、不进撤销、不发 on_change；显示文本替换组合区间。
        let updated = apply_ime(
            &state,
            plain(),
            ImeEvent::Update {
                preedit: "ni".into(),
                caret: Some(1),
            },
            &mut host,
        );
        assert!(updated.composition_changed && !updated.text_changed && updated.needs_relayout);
        assert_eq!(state.text(), "");
        let display = state.display();
        assert_eq!(display.text, "ni");
        assert_eq!(display.caret, 1);
        assert_eq!(
            display.composition,
            Some(DisplayComposition {
                start: 0,
                end: 2,
                caret: 1
            })
        );
        // 光标几何与 preedit 下划线按显示文本（preedit 光标在第一个 ASCII 之后：x=8）。
        let caret = caret_geometry(&state, &mut host).expect("caret");
        assert_eq!((caret.line, caret.x), (0, 8.0));
        let rects = composition_geometry(&state, &mut host);
        assert_eq!(rects.len(), 1);
        assert_eq!((rects[0].x, rects[0].width), (0.0, 16.0));
        assert!(
            selection_geometry(&state, &mut host).is_empty(),
            "组字期间不显示选区矩形"
        );
        // 提交：一次整体写入（文本改变一次、组字结束、选区折叠到末尾）。
        let committed = apply_ime(
            &state,
            plain(),
            ImeEvent::Commit {
                text: Some("你".into()),
            },
            &mut host,
        );
        assert!(
            committed.consumed
                && committed.text_changed
                && committed.composition_changed
                && committed.needs_relayout
        );
        assert_eq!(state.text(), "你");
        assert!(!state.display().is_composing());
        assert_eq!(selection_of(&state), (3, 3));
        // 一次提交是一个撤销组：撤销回到空文本。
        let mut controller = TextInputController::new();
        let undo = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('z'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(undo.text_changed);
        assert_eq!(state.text(), "");
        // 重做恢复这次提交（一次提交就是一个撤销组）。
        let redo = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('y'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(redo.text_changed);
        assert_eq!(state.text(), "你");
    }

    #[test]
    fn commit_without_text_uses_preedit_and_cancel_or_blur_clean_the_session() {
        let state = single("x");
        let mut host = TestHost::new();
        // 在光标（文末 1）处组字：组合区间 1..1，显示文本 "xni"。
        apply_ime(
            &state,
            plain(),
            ImeEvent::Update {
                preedit: "ni".into(),
                caret: None,
            },
            &mut host,
        );
        let display = state.display();
        assert_eq!(display.text, "xni");
        assert_eq!(
            (
                display.caret,
                display.composition.clone().map(|c| (c.start, c.end))
            ),
            (3, Some((1, 3)))
        );
        // Commit{text: None} 提交当前 preedit。
        let committed = apply_ime(&state, plain(), ImeEvent::Commit { text: None }, &mut host);
        assert!(committed.text_changed && committed.composition_changed);
        assert_eq!(state.text(), "xni");
        assert_eq!(selection_of(&state), (3, 3));
        // 取消：丢弃 preedit，不改文本与选区。
        apply_ime(
            &state,
            plain(),
            ImeEvent::Update {
                preedit: "hao".into(),
                caret: None,
            },
            &mut host,
        );
        assert_eq!(state.display().text, "xnihao");
        let cancelled = apply_ime(&state, plain(), ImeEvent::Cancel, &mut host);
        assert!(cancelled.consumed && cancelled.composition_changed && !cancelled.text_changed);
        assert_eq!(state.text(), "xni");
        assert_eq!(selection_of(&state), (3, 3));
        assert!(!state.display().is_composing());
        assert_eq!(state.display().text, "xni");
        // 取消不进历史：撤销回到上一个真实编辑（提交的 "ni"）。
        let mut controller = TextInputController::new();
        let undo = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('z'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(undo.text_changed);
        assert_eq!(state.text(), "x");
        // 失焦：提交 preedit 并清理会话（不丢已输入内容）。
        let redo = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('y'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(redo.text_changed);
        assert_eq!(state.text(), "xni");
        apply_ime(
            &state,
            plain(),
            ImeEvent::Update {
                preedit: "ma".into(),
                caret: None,
            },
            &mut host,
        );
        assert_eq!(state.display().text, "xnima");
        let blurred = apply_ime(&state, plain(), ImeEvent::Blur, &mut host);
        assert!(blurred.consumed && blurred.text_changed && blurred.composition_changed);
        assert_eq!(state.text(), "xnima");
        assert!(!state.display().is_composing());
        assert_eq!(selection_of(&state), (5, 5));
        assert!(state.display().selection.is_some());
    }

    #[test]
    fn composition_replaces_the_selection_and_ignores_editing_keys_until_committed() {
        let state = single("hello world");
        state.with_model(|model| model.set_selection(6, 11));
        let mut host = TestHost::new();
        let updated = apply_ime(
            &state,
            plain(),
            ImeEvent::Update {
                preedit: "shijie".into(),
                caret: None,
            },
            &mut host,
        );
        assert!(updated.composition_changed && !updated.text_changed);
        let display = state.display();
        assert_eq!(display.text, "hello shijie");
        assert_eq!(display.caret, 12);
        assert_eq!(
            display.composition,
            Some(DisplayComposition {
                start: 6,
                end: 12,
                caret: 12
            })
        );
        // 组字期间：输入法未消费的 Backspace/字符/粘贴/撤销被内核忽略（接线消费但不改文本、不改 preedit）。
        let mut controller = TextInputController::new();
        for event in [
            press(Key::Backspace),
            press(Key::Character('a')),
            press(Key::Space),
            chord(Key::Character('v'), Modifiers::PRIMARY),
            chord(Key::Character('z'), Modifiers::PRIMARY),
        ] {
            let apply = press_key(&state, &mut controller, plain(), event, &mut host);
            assert!(apply.consumed, "{event:?}");
            assert!(
                !apply.text_changed && !apply.composition_changed && !apply.clipboard_written,
                "{event:?}"
            );
            assert_eq!(state.text(), "hello world");
            assert_eq!(state.display().text, "hello shijie");
        }
        // 组字中 Enter：只确认组字、不提交表单、不插入换行（单行）。
        let enter = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::Enter),
            &mut host,
        );
        assert!(enter.consumed && enter.text_changed && !enter.submitted);
        assert_eq!(state.text(), "hello shijie");
        assert_eq!(selection_of(&state), (12, 12));
        // 撤销恢复被替换的选区文本。
        let undo = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('z'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(undo.text_changed);
        assert_eq!(state.text(), "hello world");
        // 多行：组字中 Enter 只确认组字；再按 Enter 才插入换行。
        let multi_state = multi("ab");
        apply_ime(
            &multi_state,
            plain(),
            ImeEvent::Update {
                preedit: "ni".into(),
                caret: None,
            },
            &mut host,
        );
        let confirm = press_key(
            &multi_state,
            &mut controller,
            plain(),
            press(Key::Enter),
            &mut host,
        );
        assert!(confirm.consumed && confirm.text_changed && !confirm.submitted);
        assert_eq!(multi_state.text(), "abni");
        let newline = press_key(
            &multi_state,
            &mut controller,
            plain(),
            press(Key::Enter),
            &mut host,
        );
        assert!(newline.text_changed && !newline.submitted);
        assert_eq!(multi_state.text(), "abni\n");
    }

    #[test]
    fn read_only_ignores_composition_and_cleans_up_existing_sessions() {
        let state = single("ab");
        let mut host = TestHost::new();
        for event in [
            ImeEvent::Update {
                preedit: "ni".into(),
                caret: None,
            },
            ImeEvent::Commit {
                text: Some("你".into()),
            },
            ImeEvent::Commit { text: None },
        ] {
            let apply = apply_ime(&state, readonly(), event, &mut host);
            assert!(!apply.consumed);
            assert!(!state.display().is_composing());
            assert_eq!(state.text(), "ab");
        }
        // 若只读切换前已有组字（属性在会话中途变只读）：读取期间不提交，取消/失焦只丢弃。
        apply_ime(
            &state,
            plain(),
            ImeEvent::Update {
                preedit: "ni".into(),
                caret: None,
            },
            &mut host,
        );
        assert!(state.display().is_composing());
        let cancelled = apply_ime(&state, readonly(), ImeEvent::Cancel, &mut host);
        assert!(cancelled.composition_changed && !cancelled.text_changed);
        assert_eq!(state.text(), "ab");
        assert!(!state.display().is_composing());
    }

