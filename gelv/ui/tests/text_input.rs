//! 文本输入编辑内核的编辑、grapheme、选区、移动与剪贴板纯数据测试。
#![allow(clippy::float_cmp, clippy::too_many_lines)]

use std::time::Duration;

use gelv_ui::text_input::{EditCommand, Motion, Selection, TextInputModel};

/// 测试用固定时间点。
fn at(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// 插入文本命令的简写。
fn insert(text: &str) -> EditCommand {
    EditCommand::InsertText(text.to_owned())
}

/// 粘贴文本命令的简写。
fn paste(text: &str) -> EditCommand {
    EditCommand::Paste(text.to_owned())
}

#[test]
fn insert_normalizes_newlines_and_honors_single_line_rules() {
    let mut multi = TextInputModel::new();
    let outcome = multi.apply(insert("a\r\nb\rc\nd\te"), at(0));
    assert_eq!(multi.text(), "a\nb\nc\nd\te");
    assert_eq!(multi.caret(), multi.len());
    assert!(outcome.text_changed());
    assert!(outcome.selection_changed());
    assert!(outcome.clipboard().is_none());
    assert_eq!(outcome.version(), multi.version());

    let mut single = TextInputModel::single_line();
    single.apply(insert("a\r\nb\rc\nd\te"), at(0));
    assert_eq!(single.text(), "a b c d e");
    assert!(!single.text().contains('\n'));
    assert!(!single.text().contains('\t'));

    // 空插入不改变任何状态。
    let outcome = single.apply(insert(""), at(5));
    assert!(!outcome.text_changed());
    assert!(!outcome.selection_changed());
    assert_eq!(single.undo_depth(), 1);
}

#[test]
fn grapheme_editing_never_splits_clusters() {
    // A + 中 + e + 组合音标 + ZWJ 家庭 + 键帽 1️⃣。
    let sample = "A中e\u{0301}👨\u{200d}👩\u{200d}👧\u{200d}👦1\u{fe0f}\u{20e3}";
    assert_eq!(sample.len(), 39);
    let mut state = TextInputModel::new();
    state.apply(insert(sample), at(0));
    assert_eq!(state.caret(), 39);

    // grapheme 间移动：键帽 7 字节、家庭 25 字节、组合音标 3 字节、汉字 3 字节、A 1 字节。
    let mut boundaries = vec![state.caret()];
    for _ in 0..5 {
        state.apply(
            EditCommand::Move {
                motion: Motion::PrevGrapheme,
                extend: false,
            },
            at(1),
        );
        boundaries.push(state.caret());
    }
    assert_eq!(boundaries, vec![39, 32, 7, 4, 1, 0]);
    for _ in 0..5 {
        state.apply(
            EditCommand::Move {
                motion: Motion::NextGrapheme,
                extend: false,
            },
            at(1),
        );
    }
    assert_eq!(state.caret(), 39);

    // 连续 Backspace 每次删除一个完整 grapheme。
    state.apply(EditCommand::Backspace, at(10));
    assert_eq!(state.text(), "A中e\u{0301}👨\u{200d}👩\u{200d}👧\u{200d}👦");
    assert_eq!(state.caret(), 32);
    state.apply(EditCommand::Backspace, at(10));
    assert_eq!(state.text(), "A中e\u{0301}");
    assert_eq!(state.caret(), 7);
    state.apply(EditCommand::Backspace, at(10));
    assert_eq!(state.text(), "A中");
    assert_eq!(state.caret(), 4);
    state.apply(EditCommand::Backspace, at(10));
    assert_eq!(state.text(), "A");
    assert_eq!(state.caret(), 1);
    state.apply(EditCommand::Backspace, at(10));
    assert_eq!(state.text(), "");
    assert_eq!(state.caret(), 0);

    // 文本开头再 Backspace 是无操作，不递增版本。
    let version = state.version();
    let outcome = state.apply(EditCommand::Backspace, at(10));
    assert!(!outcome.text_changed());
    assert_eq!(state.version(), version);

    // Delete 对称：从文本开头删除一个 grapheme。
    state.apply(
        paste("A中e\u{0301}👨\u{200d}👩\u{200d}👧\u{200d}👦1\u{fe0f}\u{20e3}"),
        at(20),
    );
    state.set_caret(0);
    state.apply(EditCommand::Delete, at(21));
    assert_eq!(
        state.text(),
        "中e\u{0301}👨\u{200d}👩\u{200d}👧\u{200d}👦1\u{fe0f}\u{20e3}"
    );
    state.apply(EditCommand::Delete, at(21));
    assert_eq!(
        state.text(),
        "e\u{0301}👨\u{200d}👩\u{200d}👧\u{200d}👦1\u{fe0f}\u{20e3}"
    );
    state.apply(EditCommand::Delete, at(21));
    assert_eq!(
        state.text(),
        "👨\u{200d}👩\u{200d}👧\u{200d}👦1\u{fe0f}\u{20e3}"
    );
}

#[test]
fn selection_normalizes_offsets_and_preserves_direction() {
    let mut state = TextInputModel::new();
    state.set_text("a\u{0301}b中文");
    // 边界：0、3（a+组合音标）、4（b）、7（中）、10（文）。
    state.set_caret(1);
    assert_eq!(state.caret(), 0);
    state.set_caret(2);
    assert_eq!(state.caret(), 3);
    state.set_caret(5);
    assert_eq!(state.caret(), 4);
    state.set_caret(8);
    assert_eq!(state.caret(), 7);
    state.set_caret(999);
    assert_eq!(state.caret(), state.len());
    state.set_caret(usize::MAX);
    assert_eq!(state.caret(), state.len());

    let normal = state.set_selection(0, 7);
    assert_eq!(normal.selection(), Selection::new(0, 7));
    assert_eq!(state.selected_text(), "a\u{0301}b中");

    // 反向选区保留 anchor > focus，范围仍然有序。
    state.set_selection(7, 0);
    assert_eq!(state.selection(), Selection::new(7, 0));
    assert_eq!(state.selection().range(), 0..7);
    assert_eq!(state.caret(), 0);
    assert!(!state.selection().is_collapsed());
    assert_eq!(state.selected_text(), "a\u{0301}b中");

    // 空串上的任何偏移都归一化为 0。
    let mut empty = TextInputModel::new();
    empty.set_selection(9, 4);
    assert_eq!(empty.selection(), Selection::new(0, 0));
    empty.apply(EditCommand::SelectAll, at(0));
    assert_eq!(empty.selection(), Selection::new(0, 0));
    assert_eq!(empty.selected_text(), "");
    assert!(!empty.apply(EditCommand::Copy, at(0)).text_changed());
    assert!(empty.apply(EditCommand::Copy, at(0)).clipboard().is_none());
}

#[test]
fn movement_covers_grapheme_word_line_and_extension() {
    let mut state = TextInputModel::new();
    state.set_text("hello world\n第二行");
    assert_eq!(state.len(), 21);

    // 词边界：[0, 5, 6, 11, 12, ...]；词移动逐词边界前进。
    state.set_caret(0);
    for expected in [5, 6, 11] {
        state.apply(
            EditCommand::Move {
                motion: Motion::NextWord,
                extend: false,
            },
            at(0),
        );
        assert_eq!(state.caret(), expected);
    }
    for expected in [6, 5, 0] {
        state.apply(
            EditCommand::Move {
                motion: Motion::PrevWord,
                extend: false,
            },
            at(0),
        );
        assert_eq!(state.caret(), expected);
    }

    // 逻辑行首尾与文档首尾。
    state.set_caret(4);
    state.apply(
        EditCommand::Move {
            motion: Motion::LineStart,
            extend: false,
        },
        at(0),
    );
    assert_eq!(state.caret(), 0);
    state.apply(
        EditCommand::Move {
            motion: Motion::LineEnd,
            extend: false,
        },
        at(0),
    );
    assert_eq!(state.caret(), 11);
    state.set_caret(15);
    state.apply(
        EditCommand::Move {
            motion: Motion::LineStart,
            extend: false,
        },
        at(0),
    );
    assert_eq!(state.caret(), 12);
    state.apply(
        EditCommand::Move {
            motion: Motion::LineEnd,
            extend: false,
        },
        at(0),
    );
    assert_eq!(state.caret(), 21);
    state.apply(
        EditCommand::Move {
            motion: Motion::DocumentStart,
            extend: false,
        },
        at(0),
    );
    assert_eq!(state.caret(), 0);
    state.apply(
        EditCommand::Move {
            motion: Motion::DocumentEnd,
            extend: false,
        },
        at(0),
    );
    assert_eq!(state.caret(), 21);

    // 扩展、收缩与方向翻转：anchor 固定，focus 移动。
    state.set_caret(1);
    state.apply(
        EditCommand::Move {
            motion: Motion::NextGrapheme,
            extend: true,
        },
        at(0),
    );
    assert_eq!(state.selection(), Selection::new(1, 2));
    state.apply(
        EditCommand::Move {
            motion: Motion::PrevGrapheme,
            extend: true,
        },
        at(0),
    );
    assert_eq!(state.selection(), Selection::new(1, 1));
    state.apply(
        EditCommand::Move {
            motion: Motion::PrevGrapheme,
            extend: true,
        },
        at(0),
    );
    assert_eq!(state.selection(), Selection::new(1, 0));
    assert_eq!(state.selection().range(), 0..1);

    // 词扩展从 focus 走词边界。
    state.set_caret(0);
    state.apply(
        EditCommand::Move {
            motion: Motion::NextWord,
            extend: true,
        },
        at(0),
    );
    assert_eq!(state.selection(), Selection::new(0, 5));
    state.apply(
        EditCommand::Move {
            motion: Motion::NextWord,
            extend: true,
        },
        at(0),
    );
    assert_eq!(state.selection(), Selection::new(0, 6));

    // 非扩展移动在已有选区时只折叠到对应方向的一端。
    state.set_selection(0, 3);
    state.apply(
        EditCommand::Move {
            motion: Motion::NextGrapheme,
            extend: false,
        },
        at(0),
    );
    assert_eq!(state.selection(), Selection::new(3, 3));
    state.set_selection(0, 3);
    state.apply(
        EditCommand::Move {
            motion: Motion::PrevGrapheme,
            extend: false,
        },
        at(0),
    );
    assert_eq!(state.selection(), Selection::new(0, 0));

    // 行扩展：LineEnd 从 focus 走到当前行尾。
    state.set_caret(4);
    state.apply(
        EditCommand::Move {
            motion: Motion::LineEnd,
            extend: true,
        },
        at(0),
    );
    assert_eq!(state.selection(), Selection::new(4, 11));
}

#[test]
fn editing_commands_replace_selection_and_handle_edges() {
    let mut state = TextInputModel::new();
    // 空缓冲区上的删除与全选都不改变文本或版本。
    for command in [
        EditCommand::Backspace,
        EditCommand::Delete,
        EditCommand::BackspaceWord,
        EditCommand::DeleteWord,
        EditCommand::Undo,
        EditCommand::Redo,
    ] {
        let outcome = state.apply(command, at(0));
        assert!(!outcome.text_changed());
        assert!(!outcome.selection_changed());
        assert_eq!(outcome.version(), 0);
    }
    assert_eq!(state.text(), "");
    assert_eq!(state.selection(), Selection::new(0, 0));

    state.apply(insert("hello world"), at(0));
    state.set_selection(6, 11);
    let outcome = state.apply(insert("there"), at(1));
    assert_eq!(state.text(), "hello there");
    assert_eq!(state.caret(), 11);
    assert!(outcome.text_changed());
    assert!(outcome.selection_changed());

    // 有选区时 Backspace/Delete 都删除选区本身。
    state.set_selection(0, 5);
    state.apply(EditCommand::Backspace, at(2));
    assert_eq!(state.text(), " there");
    assert_eq!(state.selection(), Selection::new(0, 0));
    state.set_selection(1, 6);
    state.apply(EditCommand::Delete, at(3));
    assert_eq!(state.text(), " ");
    assert_eq!(state.selection(), Selection::new(1, 1));

    // 词删除逐词边界删除。
    state.set_text("hello world");
    state.set_caret(state.len());
    state.apply(EditCommand::BackspaceWord, at(0));
    assert_eq!(state.text(), "hello ");
    assert_eq!(state.caret(), 6);
    state.apply(EditCommand::BackspaceWord, at(0));
    assert_eq!(state.text(), "hello");
    assert_eq!(state.caret(), 5);
    state.apply(EditCommand::BackspaceWord, at(0));
    assert_eq!(state.text(), "");
    state.apply(EditCommand::BackspaceWord, at(0));
    assert_eq!(state.text(), "");

    state.apply(paste("hello world"), at(1));
    state.set_caret(0);
    state.apply(EditCommand::DeleteWord, at(2));
    assert_eq!(state.text(), " world");
    state.apply(EditCommand::DeleteWord, at(2));
    assert_eq!(state.text(), "world");
    state.apply(EditCommand::DeleteWord, at(2));
    assert_eq!(state.text(), "");
    state.apply(EditCommand::DeleteWord, at(2));
    assert_eq!(state.text(), "");
}

#[test]
fn newline_insertion_and_single_line_rules() {
    let mut multi = TextInputModel::new();
    multi.set_text("ab");
    multi.set_caret(1);
    let outcome = multi.apply(EditCommand::InsertNewline, at(0));
    assert_eq!(multi.text(), "a\nb");
    assert_eq!(multi.caret(), 2);
    assert!(outcome.text_changed());

    // 选区被换行替换，换行是独立的非合并编辑。
    multi.set_selection(0, 1);
    multi.apply(EditCommand::InsertNewline, at(1));
    assert_eq!(multi.text(), "\n\nb");
    assert_eq!(multi.caret(), 1);

    let mut single = TextInputModel::single_line();
    single.set_text("ab");
    single.set_caret(1);
    let outcome = single.apply(EditCommand::InsertNewline, at(0));
    assert_eq!(single.text(), "ab");
    assert_eq!(single.caret(), 1);
    assert!(!outcome.text_changed());
    assert!(!outcome.selection_changed());
    assert_eq!(outcome.version(), single.version());
}

#[test]
fn paste_and_insert_respect_mode_and_ignore_empty_paste() {
    let mut multi = TextInputModel::new();
    multi.set_text("hello");
    multi.set_selection(1, 4);
    let outcome = multi.apply(paste("i\r\nj"), at(0));
    assert_eq!(multi.text(), "hi\njo");
    assert_eq!(multi.caret(), 4);
    assert!(outcome.text_changed());

    let mut single = TextInputModel::single_line();
    single.apply(paste("a\r\n\tb"), at(0));
    assert_eq!(single.text(), "a  b");
    assert_eq!(single.caret(), 4);
    single.apply(paste(""), at(1));
    assert_eq!(single.text(), "a  b");
    assert_eq!(single.selection(), Selection::new(4, 4));

    // 空粘贴即使有选区也不删除选区内容。
    single.set_selection(0, 1);
    let outcome = single.apply(paste(""), at(2));
    assert!(!outcome.text_changed());
    assert_eq!(single.selection(), Selection::new(0, 1));
    assert_eq!(single.text(), "a  b");
}

#[test]
fn copy_and_cut_return_pure_clipboard_data() {
    let mut state = TextInputModel::new();
    state.set_text("hello world");
    state.set_selection(6, 11);
    let version = state.version();
    let selection = state.selection();

    let copy = state.apply(EditCommand::Copy, at(0));
    assert_eq!(copy.clipboard(), Some("world"));
    assert!(!copy.text_changed());
    assert!(!copy.selection_changed());
    assert_eq!(state.version(), version);
    assert_eq!(state.selection(), selection);
    assert_eq!(state.undo_depth(), 0);

    let cut = state.apply(EditCommand::Cut, at(1));
    assert_eq!(cut.clipboard(), Some("world"));
    assert!(cut.text_changed());
    assert!(cut.selection_changed());
    assert_eq!(state.text(), "hello ");
    assert_eq!(state.selection(), Selection::new(6, 6));
    assert_eq!(state.selected_text(), "");

    // 折叠选区上的复制/剪切没有剪贴板数据，也不产生撤销组。
    let undo_depth = state.undo_depth();
    let copy = state.apply(EditCommand::Copy, at(2));
    assert!(copy.clipboard().is_none());
    let cut = state.apply(EditCommand::Cut, at(2));
    assert!(cut.clipboard().is_none());
    assert!(!cut.text_changed());
    assert_eq!(state.undo_depth(), undo_depth);
    assert_eq!(state.text(), "hello ");
}

#[test]
fn select_all_and_version_counters_track_text_and_selection_separately() {
    let mut state = TextInputModel::new();
    state.set_text("abc");
    assert_eq!(state.version(), 1);
    let selection_version = state.selection_version();
    assert_eq!(state.selection(), Selection::new(3, 3));

    // 纯选择不改文本版本，只改选区版本。
    let outcome = state.apply(EditCommand::SelectAll, at(0));
    assert_eq!(state.selection(), Selection::new(0, 3));
    assert!(!outcome.text_changed());
    assert!(outcome.selection_changed());
    assert_eq!(state.version(), 1);
    assert_eq!(state.selection_version(), selection_version + 1);
    assert_eq!(outcome.version(), 1);

    // 纯移动光标同样不清版本。
    state.set_caret(0);
    let version_before = state.version();
    let selection_before = state.selection_version();
    state.apply(
        EditCommand::Move {
            motion: Motion::NextGrapheme,
            extend: false,
        },
        at(0),
    );
    assert_eq!(state.version(), version_before);
    assert_eq!(state.selection_version(), selection_before + 1);
    assert_eq!(state.caret(), 1);

    // 复制既不改变文本也不改变选区版本。
    state.set_selection(0, 2);
    let version_before = state.version();
    let selection_before = state.selection_version();
    let copy = state.apply(EditCommand::Copy, at(1));
    assert_eq!(copy.clipboard(), Some("ab"));
    assert_eq!(state.version(), version_before);
    assert_eq!(state.selection_version(), selection_before);

    // 文本改变递增文本版本。
    state.set_caret(3);
    state.apply(insert("d"), at(2));
    assert_eq!(state.text(), "abcd");
    assert_eq!(state.version(), version_before + 1);
    assert_eq!(state.selection(), Selection::new(4, 4));

    // 插入不会拆开 grapheme；把组合音标插在基字符后时光标落在 cluster 末尾。
    let mut combining = TextInputModel::new();
    combining.set_text("a");
    combining.set_caret(1);
    combining.apply(insert("\u{0301}"), at(0));
    assert_eq!(combining.text(), "a\u{0301}");
    assert_eq!(combining.caret(), 3);
    assert_eq!(combining.selected_text(), "");
}
