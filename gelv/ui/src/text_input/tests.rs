#[allow(clippy::wildcard_imports)]
    use super::*;

    /// 多行输入只规范化换行；单行输入把换行与制表符转成空格。
    #[test]
    fn prepare_input_normalizes_newlines_and_single_line_whitespace() {
        assert_eq!(prepare_input("a\r\nb\rc\nd\te", true), "a\nb\nc\nd\te");
        assert_eq!(prepare_input("a\r\nb\rc\nd\te", false), "a b c d e");
        assert_eq!(prepare_input("a\r\n\r\nb", false), "a  b");
    }

    /// grapheme 边界覆盖组合音标、ZWJ 家庭序列与键帽序列，偏移是 UTF-8 字节。
    #[test]
    fn grapheme_boundaries_cover_combining_zwj_and_keycap_clusters() {
        let text = "a\u{0301}👨\u{200d}👩\u{200d}👧\u{200d}👦1\u{fe0f}\u{20e3}";
        assert_eq!(grapheme_boundaries(text), vec![0, 3, 28, 35]);
        assert_eq!(text.len(), 35);
        assert_eq!(grapheme_boundaries(""), vec![0]);
    }

    /// 任意字节偏移夹到文本范围并吸附到最近 grapheme 边界；等距时取较早边界。
    #[test]
    fn normalize_offset_snaps_to_nearest_boundary_and_clamps() {
        let combining = "a\u{0301}b";
        assert_eq!(normalize_offset_in(combining, 0), 0);
        assert_eq!(normalize_offset_in(combining, 1), 0);
        assert_eq!(normalize_offset_in(combining, 2), 3);
        assert_eq!(normalize_offset_in(combining, 3), 3);
        assert_eq!(normalize_offset_in(combining, 99), combining.len());
        let cjk = "中文";
        assert_eq!(normalize_offset_in(cjk, 2), 3);
        assert_eq!(normalize_offset_in(cjk, 4), 3);
        assert_eq!(normalize_offset_in(cjk, 5), 6);
        // 4 字节 emoji 的中点与两侧等距，取较早边界 0。
        assert_eq!(normalize_offset_in("😀", 2), 0);
        assert_eq!(normalize_offset_in("😀", 3), 4);
        assert_eq!(normalize_offset_in("", 4), 0);
    }

    /// 词边界按 UAX #29 的 split_word_bounds 生成，至少包含起点与终点且单调去重。
    #[test]
    fn word_boundaries_cover_words_and_whitespace() {
        let boundaries = word_boundaries("hello world");
        assert_eq!(boundaries, vec![0, 5, 6, 11]);
        let boundaries = word_boundaries("中文");
        assert_eq!(boundaries.first(), Some(&0));
        assert_eq!(boundaries.last(), Some(&6));
        assert!(boundaries.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(word_boundaries(""), vec![0]);
    }

    /// 行首/行尾按 LF 分隔的逻辑行计算。
    #[test]
    fn line_start_and_end_use_lf_separated_lines() {
        let text = "ab\ncd\nef";
        assert_eq!(line_start(text, 0), 0);
        assert_eq!(line_end(text, 0), 2);
        assert_eq!(line_start(text, 2), 0);
        assert_eq!(line_end(text, 2), 2);
        assert_eq!(line_start(text, 3), 3);
        assert_eq!(line_end(text, 4), 5);
        assert_eq!(line_start(text, 6), 6);
        assert_eq!(line_end(text, 8), 8);
    }

    /// 选区的 range 与方向无关，折叠选区范围为空。
    #[test]
    fn selection_range_orders_anchor_and_focus() {
        let forward = Selection::new(2, 7);
        assert_eq!(forward.range(), 2..7);
        let backward = Selection::new(7, 2);
        assert_eq!(backward.range(), 2..7);
        assert_eq!(Selection::new(4, 4).range(), 4..4);
        assert!(Selection::new(4, 4).is_collapsed());
        assert!(!backward.is_collapsed());
    }

    /// TextInput 的语义属性写入节点 `SemanticAttrs`；外层 `Element::semantic_id` 等附着按 interaction 的
    /// 合并约定覆盖/追加；`semantic_attrs_of` 直接读取 TextInputNode 自身属性。
    #[test]
    fn semantic_attributes_of_text_input_merge_with_element_attachments() {
        use crate::interaction::{SemanticAttrs, semantic_attrs_of};

        let state = TextInputState::single_line();
        // 未设置语义属性时是默认值。
        let plain: Element<()> = TextInput::<()>::new(state.clone()).into();
        assert_eq!(semantic_attrs_of(&plain), SemanticAttrs::default());
        // 四个 builder 写入节点自身属性；described_by 按顺序累积并去重。
        let node_element: Element<()> = TextInput::<()>::new(state.clone())
            .semantic_id("recipient")
            .labelled_by("label")
            .described_by("hint")
            .described_by("hint")
            .described_by("extra")
            .error_message("error")
            .into();
        assert!(node_element.validate().is_ok());
        let node = node_element
            .node()
            .as_any()
            .downcast_ref::<TextInputNode<()>>()
            .expect("TextInput 元素节点应为 TextInputNode");
        let attrs = node.semantic_attrs();
        assert_eq!(attrs.id.as_ref().map(SemanticId::as_str), Some("recipient"));
        assert_eq!(
            attrs.labelled_by.as_ref().map(SemanticId::as_str),
            Some("label")
        );
        assert_eq!(
            attrs
                .described_by
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["hint", "extra"],
            "described_by 按顺序累积并去重"
        );
        assert_eq!(
            attrs.error_message.as_ref().map(SemanticId::as_str),
            Some("error")
        );
        let direct = semantic_attrs_of(&node_element);
        assert_eq!(
            direct.id.as_ref().map(SemanticId::as_str),
            Some("recipient")
        );
        assert_eq!(direct.described_by.len(), 2);
        assert!(!direct.scope);
        // 外层 Element 语义附着（同一约定）：id/labelled_by/error_message 后者覆盖，described_by 追加去重，
        // semantic_scope 取或；内层 TextInput 节点属性是合并链的底层。
        let wrapped = node_element
            .described_by("hint")
            .described_by("outer-hint")
            .semantic_id("outer")
            .labelled_by("outer-label")
            .error_message("outer-error")
            .semantic_scope();
        let merged = semantic_attrs_of(&wrapped);
        assert_eq!(merged.id.as_ref().map(SemanticId::as_str), Some("outer"));
        assert_eq!(
            merged.labelled_by.as_ref().map(SemanticId::as_str),
            Some("outer-label")
        );
        assert_eq!(
            merged.error_message.as_ref().map(SemanticId::as_str),
            Some("outer-error")
        );
        assert_eq!(
            merged
                .described_by
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["hint", "extra", "outer-hint"]
        );
        assert!(merged.scope);
        // 只读/禁用等属性不影响语义附着；语义描述仍给出相同的角色/值/状态（§semantics 的接线在 text_input_wiring）。
        let disabled: Element<()> = TextInput::new(state)
            .disabled(true)
            .semantic_id("off")
            .into();
        let disabled_attrs = semantic_attrs_of(&disabled);
        assert_eq!(
            disabled_attrs.id.as_ref().map(SemanticId::as_str),
            Some("off")
        );
    }
