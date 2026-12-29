    #![allow(clippy::too_many_lines, clippy::float_cmp)]

    use std::path::Path;
    use std::sync::{Arc, OnceLock};

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

#[allow(clippy::wildcard_imports)]
    use super::*;
    use crate::focus::Modifiers;
    use crate::geometry::Size;
    use crate::scroll::ScrollAxis;
    use crate::typography::{TextRole, TextTone, TextWrap};

    /// 固定规则的 mock 测量：ASCII（含标点）8dp、空格 4dp、CJK/emoji 等非 ASCII 16dp、省略号 8dp；
    /// 行盒度量固定 20 高 / 15 基线（与真实字体无关，纯确定性）。
    struct MockShaper;

    impl MeasureShaper for MockShaper {
        fn shape(&self, request: &ShapeRequest<'_>) -> ShapeResult {
            let width: f64 = request
                .text
                .chars()
                .map(|ch| match ch {
                    ' ' => 4.0,
                    '…' => 8.0,
                    c if c.is_ascii() => 8.0,
                    _ => 16.0,
                })
                .sum();
            ShapeResult {
                width,
                height: 20.0,
                baseline: 15.0,
            }
        }
    }

    /// 仓库真实主题（Light）与打包字体目录：测试只读一次。
    fn shared() -> &'static (Theme, FontCatalog) {
        static SHARED: OnceLock<(Theme, FontCatalog)> = OnceLock::new();
        SHARED.get_or_init(|| {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
            let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
            let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
            let theme =
                Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备");
            let catalog = FontCatalog::from_bundled_dir(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"),
            )
            .expect("打包字体目录必须可加载");
            (theme, catalog)
        })
    }

    /// 测试宿主：真实主题 + 打包字体目录 + mock 测量 + 内存剪贴板 + 可控时钟与可选滚动句柄。
    struct TestHost {
        clipboard: MemoryClipboard,
        now: Duration,
        page_lines: usize,
        scroll: Option<ScrollState>,
        role: TextRole,
        tone: TextTone,
        max_width: Option<f64>,
        wrap: TextWrap,
    }

    impl TestHost {
        fn new() -> Self {
            Self {
                clipboard: MemoryClipboard::new(),
                now: Duration::ZERO,
                page_lines: 3,
                scroll: None,
                role: TextRole::Body,
                tone: TextTone::Primary,
                max_width: None,
                wrap: TextWrap::Word,
            }
        }

        fn with_clipboard(text: &str) -> Self {
            let mut host = Self::new();
            host.clipboard = MemoryClipboard::with_text(text);
            host
        }

        fn geometry_for(&self, display_text: &str) -> Option<TextInputGeometry> {
            let (theme, catalog) = shared();
            let mut request = TextLayoutRequest::new(self.role, display_text)
                .tone(self.tone)
                .wrap(self.wrap);
            if let Some(width) = self.max_width {
                request = request.max_width(width);
            }
            TextInputGeometry::layout_with(&MockShaper, catalog, theme, &request).ok()
        }
    }

    impl TextInputHost for TestHost {
        fn geometry(&mut self, display_text: &str) -> Option<TextInputGeometry> {
            self.geometry_for(display_text)
        }

        fn now(&self) -> Duration {
            self.now
        }

        fn clipboard(&mut self) -> &mut dyn Clipboard {
            &mut self.clipboard
        }

        fn scroll_state(&self) -> Option<&ScrollState> {
            self.scroll.as_ref()
        }

        fn page_lines(&self) -> usize {
            self.page_lines
        }
    }

    fn single(text: &str) -> TextInputState {
        let state = TextInputState::single_line();
        state.set_text(text);
        state
    }

    fn multi(text: &str) -> TextInputState {
        let state = TextInputState::multiline();
        state.set_text(text);
        state
    }

    fn plain() -> TextInputAttributes {
        TextInputAttributes::default()
    }

    fn readonly() -> TextInputAttributes {
        TextInputAttributes {
            read_only: true,
            disabled: false,
        }
    }

    fn disabled() -> TextInputAttributes {
        TextInputAttributes {
            read_only: false,
            disabled: true,
        }
    }

    fn press(key: Key) -> KeyEvent {
        KeyEvent::press(key)
    }

    fn chord(key: Key, modifiers: Modifiers) -> KeyEvent {
        KeyEvent::press(key).with_modifiers(modifiers)
    }

    fn press_key(
        state: &TextInputState,
        controller: &mut TextInputController,
        attributes: TextInputAttributes,
        event: KeyEvent,
        host: &mut TestHost,
    ) -> TextInputApply {
        apply_key(state, controller, attributes, event, host)
    }

    fn geometry_of(host: &mut TestHost, state: &TextInputState) -> TextInputGeometry {
        let display = state.display();
        host.geometry(&display.text).expect("测试布局必须可用")
    }

    fn selection_of(state: &TextInputState) -> (usize, usize) {
        let selection = state.with_model(|model| model.selection());
        (selection.anchor(), selection.focus())
    }

    #[test]
    fn geometry_maps_carets_and_pointer_positions_to_grapheme_boundaries() {
        let state = multi("ab\ncd");
        let mut host = TestHost::new();
        let geometry = geometry_of(&mut host, &state);
        assert_eq!(geometry.line_count(), 2);
        assert_eq!(geometry.layout().lines.len(), 2);
        let caret = geometry.caret(0);
        assert_eq!(
            (caret.line, caret.x, caret.top, caret.height, caret.baseline),
            (0, 0.0, 0.0, 22.0, 16.0)
        );
        assert_eq!(caret.rect(), Rect::new(0.0, 0.0, 0.0, 22.0));
        assert_eq!((geometry.caret(1).line, geometry.caret(1).x), (0, 8.0));
        assert_eq!((geometry.caret(2).line, geometry.caret(2).x), (0, 16.0));
        assert_eq!(
            (
                geometry.caret(3).line,
                geometry.caret(3).x,
                geometry.caret(3).top
            ),
            (1, 0.0, 22.0)
        );
        assert_eq!((geometry.caret(5).line, geometry.caret(5).x), (1, 16.0));
        assert_eq!(geometry.line_of(0), 0);
        assert_eq!(geometry.line_of(2), 0);
        assert_eq!(geometry.line_of(3), 1);
        assert_eq!(geometry.line_edge(0, false), 0);
        assert_eq!(geometry.line_edge(0, true), 2);
        assert_eq!(geometry.line_edge(1, true), 5);
        // 指针：按簇中点取最近边界；越界夹到首/末行与行首/行尾。
        assert_eq!(geometry.offset_at(Point::new(3.0, 5.0)), 0);
        assert_eq!(geometry.offset_at(Point::new(5.0, 5.0)), 1);
        assert_eq!(geometry.offset_at(Point::new(100.0, 5.0)), 2);
        assert_eq!(geometry.offset_at(Point::new(0.0, 30.0)), 3);
        assert_eq!(geometry.offset_at(Point::new(100.0, 30.0)), 5);
        assert_eq!(geometry.offset_at(Point::new(10.0, 1000.0)), 4);
        assert_eq!(geometry.offset_at(Point::new(-5.0, -5.0)), 0);
        // 中文按 16dp 宽："你好" 边界 0/3/6。
        let cjk = single("你好");
        let mut host = TestHost::new();
        let geometry = geometry_of(&mut host, &cjk);
        assert_eq!(geometry.caret(3).x, 16.0);
        assert_eq!(geometry.offset_at(Point::new(7.0, 5.0)), 0);
        assert_eq!(geometry.offset_at(Point::new(9.0, 5.0)), 3);
        assert_eq!(geometry.offset_at(Point::new(30.0, 5.0)), 6);
        // 空行与行尾空行："ab\n\ncd" 的三行来源区间 0..2 / 3..3 / 4..6。
        let empty_line = multi("ab\n\ncd");
        let mut host = TestHost::new();
        let geometry = geometry_of(&mut host, &empty_line);
        assert_eq!(geometry.line_count(), 3);
        assert_eq!(geometry.line_of(3), 1);
        assert_eq!(geometry.line_edge(1, false), 3);
        assert_eq!(geometry.line_edge(1, true), 3);
        assert_eq!(geometry.offset_at(Point::new(50.0, 30.0)), 3);
        assert_eq!(geometry.offset_at(Point::new(0.0, 50.0)), 4);
        // 末尾换行产生空行，光标在文末落在空行行首。
        let trailing = multi("ab\n");
        let mut host = TestHost::new();
        let geometry = geometry_of(&mut host, &trailing);
        assert_eq!(geometry.line_count(), 2);
        assert_eq!(
            (
                geometry.caret(3).line,
                geometry.caret(3).x,
                geometry.caret(3).top
            ),
            (1, 0.0, 22.0)
        );
    }

    #[test]
    fn geometry_selection_rects_cover_lines_and_wrapped_boundaries() {
        let state = multi("ab\n\ncd");
        let mut host = TestHost::new();
        let geometry = geometry_of(&mut host, &state);
        let rects = geometry.selection_rects(Selection::new(0, 6));
        assert_eq!(rects.len(), 3);
        assert_eq!(
            (
                rects[0].line,
                rects[0].x,
                rects[0].top,
                rects[0].width,
                rects[0].height
            ),
            (0, 0.0, 0.0, 16.0, 22.0)
        );
        assert_eq!(
            (
                rects[1].line,
                rects[1].x,
                rects[1].top,
                rects[1].width,
                rects[1].height
            ),
            (1, 0.0, 22.0, 0.0, 22.0)
        );
        assert_eq!(
            (
                rects[2].line,
                rects[2].x,
                rects[2].top,
                rects[2].width,
                rects[2].height
            ),
            (2, 0.0, 44.0, 16.0, 22.0)
        );
        // 反向选区（anchor > focus）与正向相同。
        assert_eq!(geometry.selection_rects(Selection::new(6, 0)), rects);
        // 折叠选区没有矩形。
        assert_eq!(geometry.selection_rects(Selection::new(2, 2)).len(), 0);
        // 选择部分行：第一行从 x8 到行尾；空行只选中换行时为零宽；第三行未开始。
        let rects = geometry.selection_rects(Selection::new(1, 4));
        assert_eq!(rects.len(), 2);
        assert_eq!((rects[0].line, rects[0].x, rects[0].width), (0, 8.0, 8.0));
        assert_eq!(
            (rects[1].line, rects[1].x, rects[1].top, rects[1].width),
            (1, 0.0, 22.0, 0.0)
        );
        // 软换行："aaaaaa" 按 Anywhere 25 宽折成两行（每行 3 簇 24 宽）；边界 3 属下一行开头。
        let mut wrapped_host = TestHost::new();
        wrapped_host.wrap = TextWrap::Anywhere;
        wrapped_host.max_width = Some(25.0);
        let wrapped = single("aaaaaa");
        let geometry = geometry_of(&mut wrapped_host, &wrapped);
        assert_eq!(geometry.line_count(), 2);
        assert_eq!(
            (
                geometry.caret(3).line,
                geometry.caret(3).x,
                geometry.caret(3).top
            ),
            (1, 0.0, 22.0)
        );
        assert_eq!((geometry.caret(2).line, geometry.caret(2).x), (0, 16.0));
        assert_eq!((geometry.caret(6).line, geometry.caret(6).x), (1, 24.0));
        let rects = geometry.selection_rects(Selection::new(2, 4));
        assert_eq!(rects.len(), 2);
        assert_eq!((rects[0].line, rects[0].x, rects[0].width), (0, 16.0, 8.0));
        assert_eq!((rects[1].line, rects[1].x, rects[1].width), (1, 0.0, 8.0));
        // Home/End 按可视行（软换行边界）：行 1 的行首是 3、行尾是 6。
        assert_eq!(geometry.line_edge(geometry.line_of(4), false), 3);
        assert_eq!(geometry.line_edge(geometry.line_of(4), true), 6);
        // 空文本：没有行盒，光标为零矩形、点击返回 0。
        let empty = single("");
        let mut host = TestHost::new();
        assert!(geometry_of(&mut host, &empty).layout().is_empty());
        let geometry = geometry_of(&mut host, &empty);
        assert_eq!(geometry.caret(0).height, 0.0);
        assert_eq!(geometry.offset_at(Point::new(5.0, 5.0)), 0);
        assert_eq!(geometry.selection_rects(Selection::new(0, 0)).len(), 0);
    }

    #[test]
    fn geometry_vertical_movement_keeps_the_goal_column_and_clamps() {
        let mut host = TestHost::new();
        host.wrap = TextWrap::Anywhere;
        host.max_width = Some(25.0);
        let state = single("aaaaaa");
        let geometry = geometry_of(&mut host, &state);
        // 从行 0 偏移 1（x8）下移：行 1 取最近边界 4（x8），目标列 8。
        assert_eq!(geometry.move_vertical(1, 1, None), (4, 8.0));
        // 从行 1 偏移 4（x8）上移并保持目标列：回到偏移 1。
        assert_eq!(geometry.move_vertical(4, -1, Some(8.0)), (1, 8.0));
        // 目标列 20（超出窄行）在行 1 落到行尾 6，并把目标列 20 保留给下一次移动。
        assert_eq!(geometry.move_vertical(2, 1, Some(20.0)), (6, 20.0));
        assert_eq!(
            geometry.move_vertical(6, -1, Some(20.0)),
            (3, 20.0),
            "回到行 0 时按保留的目标列取最近边界"
        );
        // 到了首/末行：偏移保持、目标列保留。
        assert_eq!(geometry.move_vertical(1, -1, None), (1, 8.0));
        assert_eq!(geometry.move_vertical(5, 3, None), (5, 16.0));
        // 多行硬换行：从行首下移到下一行行首、再下移到行尾。
        let multi_state = multi("ab\ncd\nef");
        let mut host = TestHost::new();
        let geometry = geometry_of(&mut host, &multi_state);
        assert_eq!(geometry.move_vertical(0, 1, None), (3, 0.0));
        assert_eq!(geometry.move_vertical(3, 1, Some(0.0)), (6, 0.0));
        assert_eq!(geometry.move_vertical(1, 1, None), (4, 8.0));
        assert_eq!(geometry.move_vertical(4, 2, None), (7, 8.0));
        // 空行垂直移动：行 1 是空行（3..3），从行 0 下移落到空行行首 3；
        // 从空行下移到行 2 时保持目标列 8（恰在 "c" 与 "d" 之间 → 边界 5）。
        let gaps = multi("ab\n\ncd");
        let geometry = geometry_of(&mut host, &gaps);
        assert_eq!(geometry.move_vertical(1, 1, None), (3, 8.0));
        assert_eq!(geometry.move_vertical(3, 1, Some(8.0)), (5, 8.0));
    }

    #[test]
    fn map_key_event_covers_editing_navigation_and_modifiers() {
        use crate::text_input::Motion;
        assert_eq!(
            map_key_event(press(Key::Character('a'))),
            KeyIntent::Edit(EditCommand::InsertText("a".into()))
        );
        assert_eq!(
            map_key_event(press(Key::Character('中'))),
            KeyIntent::Edit(EditCommand::InsertText("中".into()))
        );
        assert_eq!(
            map_key_event(press(Key::Character('😀'))),
            KeyIntent::Edit(EditCommand::InsertText("😀".into()))
        );
        assert_eq!(
            map_key_event(press(Key::Space)),
            KeyIntent::Edit(EditCommand::InsertText(" ".into()))
        );
        assert_eq!(
            map_key_event(press(Key::Backspace)),
            KeyIntent::Edit(EditCommand::Backspace)
        );
        assert_eq!(
            map_key_event(press(Key::Delete)),
            KeyIntent::Edit(EditCommand::Delete)
        );
        assert_eq!(map_key_event(press(Key::Enter)), KeyIntent::Enter);
        assert_eq!(
            map_key_event(press(Key::ArrowLeft)),
            KeyIntent::Edit(EditCommand::Move {
                motion: Motion::PrevGrapheme,
                extend: false
            })
        );
        assert_eq!(
            map_key_event(chord(Key::ArrowRight, Modifiers::SHIFT)),
            KeyIntent::Edit(EditCommand::Move {
                motion: Motion::NextGrapheme,
                extend: true
            })
        );
        assert_eq!(
            map_key_event(press(Key::ArrowUp)),
            KeyIntent::VisualLine {
                delta: -1,
                extend: false
            }
        );
        assert_eq!(
            map_key_event(chord(Key::ArrowDown, Modifiers::SHIFT)),
            KeyIntent::VisualLine {
                delta: 1,
                extend: true
            }
        );
        assert_eq!(
            map_key_event(press(Key::Home)),
            KeyIntent::LineEdge {
                end: false,
                extend: false
            }
        );
        assert_eq!(
            map_key_event(chord(Key::End, Modifiers::SHIFT)),
            KeyIntent::LineEdge {
                end: true,
                extend: true
            }
        );
        assert_eq!(
            map_key_event(press(Key::PageUp)),
            KeyIntent::Page {
                direction: -1,
                extend: false
            }
        );
        assert_eq!(
            map_key_event(chord(Key::PageDown, Modifiers::SHIFT)),
            KeyIntent::Page {
                direction: 1,
                extend: true
            }
        );
        // Tab/Escape 不归文本输入；释放阶段、Alt 组合与控制字符不映射。
        assert_eq!(map_key_event(press(Key::Tab)), KeyIntent::Ignore);
        assert_eq!(map_key_event(press(Key::Escape)), KeyIntent::Ignore);
        assert_eq!(
            map_key_event(KeyEvent::release(Key::Character('a'))),
            KeyIntent::Ignore
        );
        assert_eq!(
            map_key_event(KeyEvent::release(Key::Enter)),
            KeyIntent::Ignore
        );
        assert_eq!(
            map_key_event(chord(Key::Backspace, Modifiers::ALT)),
            KeyIntent::Ignore
        );
        assert_eq!(
            map_key_event(chord(Key::Character('a'), Modifiers::ALT)),
            KeyIntent::Ignore
        );
        assert_eq!(
            map_key_event(chord(
                Key::Character('a'),
                Modifiers::PRIMARY.union(Modifiers::ALT)
            )),
            KeyIntent::Ignore
        );
        assert_eq!(
            map_key_event(press(Key::Character('\u{7}'))),
            KeyIntent::Ignore
        );
        // 主修饰键编辑集合：A/C/V/X/Z/Y、按词删除/移动、段落、文首/文尾。
        assert_eq!(
            map_key_event(chord(Key::Character('a'), Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::SelectAll)
        );
        assert_eq!(
            map_key_event(chord(Key::Character('C'), Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::Copy)
        );
        assert_eq!(
            map_key_event(chord(Key::Character('x'), Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::Cut)
        );
        assert_eq!(
            map_key_event(chord(Key::Character('v'), Modifiers::PRIMARY)),
            KeyIntent::Paste
        );
        assert_eq!(
            map_key_event(chord(Key::Character('z'), Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::Undo)
        );
        assert_eq!(
            map_key_event(chord(
                Key::Character('z'),
                Modifiers::PRIMARY.union(Modifiers::SHIFT)
            )),
            KeyIntent::Edit(EditCommand::Redo)
        );
        assert_eq!(
            map_key_event(chord(Key::Character('y'), Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::Redo)
        );
        assert_eq!(
            map_key_event(chord(
                Key::Character('a'),
                Modifiers::PRIMARY.union(Modifiers::SHIFT)
            )),
            KeyIntent::Ignore
        );
        assert_eq!(
            map_key_event(chord(Key::Backspace, Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::BackspaceWord)
        );
        assert_eq!(
            map_key_event(chord(Key::Delete, Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::DeleteWord)
        );
        assert_eq!(
            map_key_event(chord(Key::ArrowLeft, Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::Move {
                motion: Motion::PrevWord,
                extend: false
            })
        );
        assert_eq!(
            map_key_event(chord(
                Key::ArrowRight,
                Modifiers::PRIMARY.union(Modifiers::SHIFT)
            )),
            KeyIntent::Edit(EditCommand::Move {
                motion: Motion::NextWord,
                extend: true
            })
        );
        assert_eq!(
            map_key_event(chord(Key::ArrowUp, Modifiers::PRIMARY)),
            KeyIntent::Paragraph {
                forward: false,
                extend: false
            }
        );
        assert_eq!(
            map_key_event(chord(
                Key::ArrowDown,
                Modifiers::PRIMARY.union(Modifiers::SHIFT)
            )),
            KeyIntent::Paragraph {
                forward: true,
                extend: true
            }
        );
        assert_eq!(
            map_key_event(chord(Key::Home, Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::Move {
                motion: Motion::DocumentStart,
                extend: false
            })
        );
        assert_eq!(
            map_key_event(chord(Key::End, Modifiers::PRIMARY.union(Modifiers::SHIFT))),
            KeyIntent::Edit(EditCommand::Move {
                motion: Motion::DocumentEnd,
                extend: true
            })
        );
        // 主修饰键 + Enter / Space / Tab / 上下翻页不在文本输入集合里。
        assert_eq!(
            map_key_event(chord(Key::Enter, Modifiers::PRIMARY)),
            KeyIntent::Ignore
        );
        assert_eq!(
            map_key_event(chord(Key::Space, Modifiers::PRIMARY)),
            KeyIntent::Ignore
        );
        assert_eq!(
            map_key_event(chord(Key::PageDown, Modifiers::PRIMARY)),
            KeyIntent::Ignore
        );
    }

    #[test]
    fn apply_key_edits_text_by_graphemes_and_reports_changes() {
        let state = single("");
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        for (millis, event) in [
            (0u64, press(Key::Character('a'))),
            (600, press(Key::Character('中'))),
            (1200, press(Key::Character('😀'))),
            (1800, press(Key::Space)),
        ] {
            host.now = Duration::from_millis(millis);
            let apply = press_key(&state, &mut controller, plain(), event, &mut host);
            assert!(
                apply.consumed
                    && apply.text_changed
                    && apply.selection_changed
                    && apply.needs_relayout
            );
            assert!(
                !apply.submitted && apply.redraw() && !apply.clipboard_written && !apply.scrolled
            );
        }
        assert_eq!(state.text(), "a中😀 ");
        assert_eq!(selection_of(&state), (9, 9));
        // 左移一个 grapheme：只改选区，不改文本、不重排。
        host.now = Duration::from_millis(2400);
        let left = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowLeft),
            &mut host,
        );
        assert!(
            left.consumed && left.selection_changed && !left.text_changed && !left.needs_relayout
        );
        assert_eq!(selection_of(&state), (8, 8));
        // Backspace 删除前一个 grapheme（😀，不拆 4 字节）；Delete 删除后面的字符。
        let back = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::Backspace),
            &mut host,
        );
        assert!(back.consumed && back.text_changed);
        assert_eq!(state.text(), "a中 ");
        assert_eq!(selection_of(&state), (4, 4));
        let delete = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::Delete),
            &mut host,
        );
        assert!(delete.consumed && delete.text_changed);
        assert_eq!(state.text(), "a中");
        assert_eq!(selection_of(&state), (4, 4));
        // Shift+Left 扩展选区；Shift+Right 收缩。
        let extend = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::ArrowLeft, Modifiers::SHIFT),
            &mut host,
        );
        assert!(extend.selection_changed && !extend.text_changed);
        assert_eq!(selection_of(&state), (4, 1));
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::ArrowRight, Modifiers::SHIFT),
            &mut host,
        );
        assert_eq!(selection_of(&state), (4, 4));
    }

    #[test]
    fn enter_submits_single_line_and_inserts_newline_in_multiline() {
        let single_state = single("ab");
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        let enter = press_key(
            &single_state,
            &mut controller,
            plain(),
            press(Key::Enter),
            &mut host,
        );
        assert!(enter.consumed && enter.submitted && !enter.text_changed && !enter.needs_relayout);
        assert_eq!(single_state.text(), "ab");
        // 多行：Enter 插入换行；Shift+Enter 同样插入换行；都不触发提交。
        let multi_state = multi("ab");
        let inserted = press_key(
            &multi_state,
            &mut controller,
            plain(),
            press(Key::Enter),
            &mut host,
        );
        assert!(inserted.consumed && inserted.text_changed && !inserted.submitted);
        assert_eq!(multi_state.text(), "ab\n");
        assert_eq!(selection_of(&multi_state), (3, 3));
        let shifted = press_key(
            &multi_state,
            &mut controller,
            plain(),
            chord(Key::Enter, Modifiers::SHIFT),
            &mut host,
        );
        assert!(shifted.text_changed && !shifted.submitted);
        assert_eq!(multi_state.text(), "ab\n\n");
        // 主修饰键 + Enter 不归文本输入（多行提交由组件决定，不由原语映射）。
        let primary_enter = press_key(
            &multi_state,
            &mut controller,
            plain(),
            chord(Key::Enter, Modifiers::PRIMARY),
            &mut host,
        );
        assert!(!primary_enter.consumed && !primary_enter.submitted);
        assert_eq!(multi_state.text(), "ab\n\n");
    }

    #[test]
    fn read_only_allows_navigation_and_copy_but_rejects_modification() {
        let state = single("hello");
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        let all = press_key(
            &state,
            &mut controller,
            readonly(),
            chord(Key::Character('a'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(all.consumed && all.selection_changed && !all.text_changed);
        assert_eq!(selection_of(&state), (0, 5));
        let copy = press_key(
            &state,
            &mut controller,
            readonly(),
            chord(Key::Character('c'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(copy.consumed && copy.clipboard_written && !copy.text_changed);
        assert_eq!(host.clipboard.text(), "hello");
        // 修改类命令被拒绝：consumed=true、无变化、不写剪贴板、历史不变。
        for event in [
            press(Key::Character('x')),
            press(Key::Space),
            press(Key::Backspace),
            press(Key::Delete),
            chord(Key::Backspace, Modifiers::PRIMARY),
            chord(Key::Character('x'), Modifiers::PRIMARY),
            chord(Key::Character('v'), Modifiers::PRIMARY),
            chord(Key::Character('z'), Modifiers::PRIMARY),
            chord(Key::Character('y'), Modifiers::PRIMARY),
        ] {
            let before = selection_of(&state);
            let apply = press_key(&state, &mut controller, readonly(), event, &mut host);
            assert!(apply.consumed, "{event:?}");
            assert!(
                !apply.text_changed && !apply.clipboard_written && !apply.selection_changed,
                "{event:?}"
            );
            assert_eq!(state.text(), "hello");
            assert_eq!(selection_of(&state), before);
        }
        // 只读多行 Enter 不插入换行；只读单行 Enter 可提交。
        let multi_state = multi("ab");
        let enter = press_key(
            &multi_state,
            &mut controller,
            readonly(),
            press(Key::Enter),
            &mut host,
        );
        assert!(enter.consumed && !enter.text_changed && !enter.submitted);
        assert_eq!(multi_state.text(), "ab");
        let submitted = press_key(
            &state,
            &mut controller,
            readonly(),
            press(Key::Enter),
            &mut host,
        );
        assert!(submitted.consumed && submitted.submitted && !submitted.text_changed);
        // 方向键移动允许；粘贴在剪贴板有内容时也不改文本。
        let left = press_key(
            &state,
            &mut controller,
            readonly(),
            press(Key::ArrowLeft),
            &mut host,
        );
        assert!(left.consumed && left.selection_changed);
        host.clipboard = MemoryClipboard::with_text("zzz");
        let paste = press_key(
            &state,
            &mut controller,
            readonly(),
            chord(Key::Character('v'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(paste.consumed && !paste.text_changed && !paste.clipboard_written);
        assert_eq!(state.text(), "hello");
    }

    #[test]
    fn disabled_controls_ignore_keys_pointer_editor_actions_and_ime() {
        let state = single("ab");
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        let before = selection_of(&state);
        let key = press_key(
            &state,
            &mut controller,
            disabled(),
            press(Key::Character('x')),
            &mut host,
        );
        assert!(!key.consumed && !key.text_changed);
        let down = pointer_down(
            &state,
            &mut controller,
            disabled(),
            Point::new(4.0, 5.0),
            false,
            &mut host,
        );
        assert!(!down.consumed);
        assert!(!controller.is_dragging());
        let ime = apply_ime(
            &state,
            disabled(),
            ImeEvent::Update {
                preedit: "ni".into(),
                caret: None,
            },
            &mut host,
        );
        assert!(!ime.consumed);
        assert!(!state.display().is_composing());
        let set = apply_set_value(&state, disabled(), "zz", &mut host);
        assert!(!set.consumed && !set.text_changed);
        assert_eq!(selection_of(&state), before);
        assert_eq!(state.text(), "ab");
        // 禁用时失焦只做清理（没有组字时无变化）。
        let blur = apply_ime(&state, disabled(), ImeEvent::Blur, &mut host);
        assert!(blur.consumed && !blur.text_changed);
    }


mod tests_part_2;
mod tests_part_3;
