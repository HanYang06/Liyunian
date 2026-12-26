//! 输入法组字会话（preedit、组合区间、提交/取消、组字中命令与失焦）的纯逻辑测试。
#![allow(clippy::too_many_lines)]

use std::time::Duration;

use gelv_ui::text_input::{EditCommand, Motion, Selection, TextInputModel};

/// 固定时间点（毫秒）。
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
fn preedit_never_enters_text_history_or_version() {
    let mut state = TextInputModel::new();
    state.set_text("abc");
    state.set_caret(1);
    let version = state.version();
    let selection_version = state.selection_version();
    let selection = state.selection();
    let undo_depth = state.undo_depth();
    let redo_depth = state.redo_depth();

    let begin = state.begin_composition();
    assert!(begin.composition_changed());
    assert!(!begin.text_changed());
    assert!(!begin.selection_changed());
    assert!(state.is_composing());
    let composition = state.composition().expect("composing");
    assert_eq!(composition.preedit(), "");
    assert_eq!(composition.caret(), 0);
    assert_eq!(composition.range(), 1..1);
    // 再次 begin 不改变状态。
    assert!(!state.begin_composition().composition_changed());

    let update = state.update_preedit("ni", Some(1));
    assert!(update.composition_changed());
    assert!(!update.text_changed());
    assert!(!update.selection_changed());
    assert_eq!(state.text(), "abc");
    assert_eq!(state.version(), version);
    assert_eq!(state.selection_version(), selection_version);
    assert_eq!(state.selection(), selection);
    assert_eq!(state.undo_depth(), undo_depth);
    assert_eq!(state.redo_depth(), redo_depth);
    let composition = state.composition().expect("composing");
    assert_eq!(composition.preedit(), "ni");
    assert_eq!(composition.caret(), 1);
    assert_eq!(composition.range(), 1..1);

    // 相同 preedit 与光标不产生变化。
    assert!(!state.update_preedit("ni", Some(1)).composition_changed());

    let commit = state.commit_composition();
    assert!(commit.text_changed());
    assert!(commit.composition_changed());
    assert!(commit.selection_changed());
    assert!(!state.is_composing());
    assert_eq!(state.text(), "anibc");
    assert_eq!(state.selection(), Selection::new(3, 3));
    assert_eq!(state.version(), version + 1);
    assert_eq!(state.undo_depth(), 1);

    state.apply(EditCommand::Undo, at(0));
    assert_eq!(state.text(), "abc");
    assert_eq!(state.selection(), Selection::new(1, 1));
    state.apply(EditCommand::Redo, at(0));
    assert_eq!(state.text(), "anibc");
    assert_eq!(state.selection(), Selection::new(3, 3));
}

#[test]
fn commit_replaces_selection_as_one_group_and_restores_reversed_selection_on_undo() {
    let mut state = TextInputModel::new();
    state.set_text("hello world");
    state.set_selection(11, 6);
    let version = state.version();

    state.begin_composition();
    assert_eq!(state.composition().expect("composing").range(), 6..11);
    state.update_preedit("the", None);
    state.update_preedit("there", Some(5));
    assert_eq!(state.version(), version);
    assert_eq!(state.undo_depth(), 0);

    let outcome = state.commit_composition();
    assert!(outcome.text_changed());
    assert!(outcome.selection_changed());
    assert!(outcome.composition_changed());
    assert_eq!(state.text(), "hello there");
    assert_eq!(state.selection(), Selection::new(11, 11));
    assert_eq!(state.version(), version + 1);
    assert_eq!(state.undo_depth(), 1);
    assert_eq!(state.redo_depth(), 0);

    state.apply(EditCommand::Undo, at(0));
    assert_eq!(state.text(), "hello world");
    assert_eq!(state.selection(), Selection::new(11, 6));
    state.apply(EditCommand::Redo, at(0));
    assert_eq!(state.text(), "hello there");
    assert_eq!(state.selection(), Selection::new(11, 11));
}

#[test]
fn cancel_and_empty_commit_leave_buffer_history_and_selection_unchanged() {
    let mut state = TextInputModel::new();
    state.set_text("abc");
    state.set_selection(0, 2);
    let version = state.version();
    let selection_version = state.selection_version();
    let undo_depth = state.undo_depth();
    let redo_depth = state.redo_depth();

    state.begin_composition();
    state.update_preedit("xy", None);
    let cancel = state.cancel_composition();
    assert!(cancel.composition_changed());
    assert!(!cancel.text_changed());
    assert!(!cancel.selection_changed());
    assert!(!state.is_composing());
    assert_eq!(state.text(), "abc");
    assert_eq!(state.selection(), Selection::new(0, 2));
    assert_eq!(state.version(), version);
    assert_eq!(state.selection_version(), selection_version);
    assert_eq!(state.undo_depth(), undo_depth);
    assert_eq!(state.redo_depth(), redo_depth);

    state.begin_composition();
    let commit = state.commit_composition();
    assert!(commit.composition_changed());
    assert!(!commit.text_changed());
    assert!(!commit.selection_changed());
    assert!(!state.is_composing());
    assert_eq!(state.text(), "abc");
    assert_eq!(state.selection(), Selection::new(0, 2));
    assert_eq!(state.version(), version);
    assert_eq!(state.undo_depth(), undo_depth);

    // 没有活动会话时提交/取消是无操作。
    assert!(!state.commit_composition().composition_changed());
    assert!(!state.cancel_composition().composition_changed());
}

#[test]
fn commit_that_matches_selected_text_collapses_selection_without_history() {
    let mut state = TextInputModel::new();
    state.set_text("abc");
    state.set_selection(1, 2);
    let version = state.version();
    state.begin_composition();
    state.update_preedit("b", None);
    let outcome = state.commit_composition();
    assert!(!outcome.text_changed());
    assert!(outcome.selection_changed());
    assert!(outcome.composition_changed());
    assert_eq!(state.text(), "abc");
    assert_eq!(state.selection(), Selection::new(2, 2));
    assert_eq!(state.version(), version);
    assert_eq!(state.undo_depth(), 0);
}

#[test]
fn blur_commits_or_cancels_preedit_and_breaks_typing_group() {
    let mut state = TextInputModel::new();
    state.set_text("a");
    state.set_caret(1);
    state.begin_composition();
    state.update_preedit("中", None);
    let outcome = state.blur(true);
    assert!(outcome.composition_changed());
    assert!(outcome.text_changed());
    assert!(!state.is_composing());
    assert_eq!(state.text(), "a中");
    assert_eq!(state.undo_depth(), 1);
    state.apply(insert("x"), at(0));
    assert_eq!(state.text(), "a中x");
    assert_eq!(state.undo_depth(), 2);

    let mut cancelled = TextInputModel::new();
    cancelled.set_text("ab");
    cancelled.set_selection(0, 1);
    cancelled.begin_composition();
    cancelled.update_preedit("p", Some(1));
    let outcome = cancelled.blur(false);
    assert!(outcome.composition_changed());
    assert!(!outcome.text_changed());
    assert_eq!(cancelled.text(), "ab");
    assert_eq!(cancelled.selection(), Selection::new(0, 1));
    assert!(!cancelled.is_composing());
    assert_eq!(cancelled.undo_depth(), 0);

    // 没有组字时 blur 只断开连续键入合并。
    let mut plain = TextInputModel::new();
    plain.apply(insert("a"), at(0));
    plain.blur(false);
    plain.apply(insert("b"), at(1));
    assert_eq!(plain.text(), "ab");
    assert_eq!(plain.undo_depth(), 2);
}

#[test]
fn editing_and_clipboard_commands_are_ignored_while_composing() {
    let mut state = TextInputModel::new();
    state.set_text("abc");
    state.set_selection(0, 2);
    state.begin_composition();
    state.update_preedit("ni", Some(2));
    let text = state.text().to_owned();
    let version = state.version();
    let selection = state.selection();
    let undo_depth = state.undo_depth();

    let commands = [
        insert("x"),
        EditCommand::InsertNewline,
        EditCommand::Backspace,
        EditCommand::Delete,
        EditCommand::BackspaceWord,
        EditCommand::DeleteWord,
        EditCommand::Copy,
        EditCommand::Cut,
        paste("p"),
        EditCommand::Undo,
        EditCommand::Redo,
    ];
    for command in commands {
        let outcome = state.apply(command, at(0));
        assert!(!outcome.text_changed(), "{outcome:?}");
        assert!(!outcome.selection_changed(), "{outcome:?}");
        assert!(!outcome.composition_changed(), "{outcome:?}");
        assert!(outcome.clipboard().is_none(), "{outcome:?}");
    }
    assert!(state.is_composing());
    assert_eq!(state.text(), text);
    assert_eq!(state.version(), version);
    assert_eq!(state.selection(), selection);
    assert_eq!(state.undo_depth(), undo_depth);
    assert_eq!(state.composition().expect("composing").preedit(), "ni");
}

#[test]
fn selection_and_movement_commands_commit_preedit_before_applying() {
    let mut state = TextInputModel::new();
    state.set_text("abc");
    state.set_caret(1);
    state.begin_composition();
    state.update_preedit("ni", None);
    let outcome = state.apply(
        EditCommand::Move {
            motion: Motion::NextGrapheme,
            extend: false,
        },
        at(0),
    );
    assert!(outcome.composition_changed());
    assert!(outcome.text_changed());
    assert!(outcome.selection_changed());
    assert!(!state.is_composing());
    assert_eq!(state.text(), "anibc");
    assert_eq!(state.selection(), Selection::new(4, 4));
    state.apply(EditCommand::Undo, at(0));
    assert_eq!(state.text(), "abc");
    assert_eq!(state.selection(), Selection::new(1, 1));

    let mut state = TextInputModel::new();
    state.set_text("ab");
    state.set_caret(2);
    state.begin_composition();
    state.update_preedit("中", None);
    state.apply(EditCommand::SelectAll, at(0));
    assert_eq!(state.text(), "ab中");
    assert_eq!(state.selection(), Selection::new(0, 5));

    let mut state = TextInputModel::new();
    state.set_text("abc");
    state.set_caret(0);
    state.begin_composition();
    state.update_preedit("x", None);
    let outcome = state.set_caret(4);
    assert_eq!(state.text(), "xabc");
    assert_eq!(state.selection(), Selection::new(4, 4));
    assert!(outcome.text_changed());
    assert!(outcome.composition_changed());

    let mut state = TextInputModel::new();
    state.set_text("hello");
    state.set_selection(1, 3);
    state.begin_composition();
    state.update_preedit("X", None);
    state.set_selection(0, 2);
    assert_eq!(state.text(), "hXlo");
    assert_eq!(state.selection(), Selection::new(0, 2));
}

#[test]
fn preedit_caret_is_normalized_to_grapheme_boundaries() {
    let mut state = TextInputModel::new();
    state.begin_composition();
    state.update_preedit("a\u{0301}b", Some(1));
    assert_eq!(state.composition().expect("composing").caret(), 0);
    state.update_preedit("a\u{0301}b", Some(2));
    assert_eq!(state.composition().expect("composing").caret(), 3);
    state.update_preedit("a\u{0301}b", None);
    assert_eq!(state.composition().expect("composing").caret(), 4);
    state.update_preedit("a\u{0301}b", Some(999));
    assert_eq!(state.composition().expect("composing").caret(), 4);
    state.update_preedit("", None);
    assert_eq!(state.composition().expect("composing").caret(), 0);
    assert_eq!(state.composition().expect("composing").preedit(), "");
}

#[test]
fn update_preedit_auto_begins_at_current_selection() {
    let mut state = TextInputModel::new();
    state.set_text("ab");
    state.set_caret(1);
    let outcome = state.update_preedit("x", None);
    assert!(outcome.composition_changed());
    assert!(state.is_composing());
    assert_eq!(state.composition().expect("composing").range(), 1..1);
    assert_eq!(state.version(), 1);
    let commit = state.commit_composition();
    assert_eq!(state.text(), "axb");
    assert_eq!(state.selection(), Selection::new(2, 2));
    assert!(commit.text_changed());
}

#[test]
fn composition_respects_single_line_normalization_on_commit() {
    let mut state = TextInputModel::single_line();
    state.begin_composition();
    state.update_preedit("a\tb", None);
    // preedit 本身保持 IME 提供的文本；提交进入缓冲区时执行单行规范化。
    assert_eq!(state.composition().expect("composing").preedit(), "a\tb");
    state.commit_composition();
    assert_eq!(state.text(), "a b");
    assert_eq!(state.selection(), Selection::new(3, 3));
}
