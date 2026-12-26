//! 撤销/重做、合并规则、上限与显式事务的纯逻辑测试。
#![allow(clippy::too_many_lines)]

use std::time::Duration;

use gelv_ui::text_input::{EditCommand, Selection, TextInputModel};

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
fn typing_merges_within_window_and_breaks_on_pause() {
    let mut state = TextInputModel::new();
    state.apply(insert("a"), at(0));
    state.apply(insert("b"), at(100));
    state.apply(insert("c"), at(599));
    assert_eq!(state.text(), "abc");
    assert_eq!(state.undo_depth(), 1);
    assert_eq!(state.redo_depth(), 0);

    // 距上次键入恰好 500ms：断开，新的一组。
    state.apply(insert("d"), at(1099));
    assert_eq!(state.text(), "abcd");
    assert_eq!(state.undo_depth(), 2);

    state.apply(EditCommand::Undo, at(0));
    assert_eq!(state.text(), "abc");
    assert_eq!(state.selection(), Selection::new(3, 3));
    state.apply(EditCommand::Undo, at(0));
    assert_eq!(state.text(), "");
    assert_eq!(state.selection(), Selection::new(0, 0));
    state.apply(EditCommand::Redo, at(0));
    assert_eq!(state.text(), "abc");
    state.apply(EditCommand::Redo, at(0));
    assert_eq!(state.text(), "abcd");
    assert_eq!(state.selection(), Selection::new(4, 4));

    // 新编辑清空重做栈。
    state.apply(EditCommand::Undo, at(0));
    assert_eq!(state.text(), "abc");
    state.apply(insert("x"), at(0));
    assert_eq!(state.text(), "abcx");
    assert_eq!(state.redo_depth(), 0);
    assert_eq!(state.undo_depth(), 2);
    assert!(!state.apply(EditCommand::Redo, at(0)).text_changed());
}

#[test]
fn backward_time_breaks_merge() {
    let mut state = TextInputModel::new();
    state.apply(insert("a"), at(1000));
    state.apply(insert("b"), at(500));
    assert_eq!(state.text(), "ab");
    assert_eq!(state.undo_depth(), 2);
}

#[test]
fn cursor_movement_breaks_merge_but_noop_selection_does_not() {
    let mut state = TextInputModel::new();
    state.apply(insert("ab"), at(0));
    // 光标已经在该位置：无变化的选区命令不断开合并。
    state.set_caret(2);
    state.apply(insert("c"), at(100));
    assert_eq!(state.text(), "abc");
    assert_eq!(state.undo_depth(), 1);

    // 真正的光标移动断开合并。
    state.set_caret(1);
    state.apply(insert("X"), at(101));
    assert_eq!(state.text(), "aXbc");
    assert_eq!(state.undo_depth(), 2);
    state.apply(EditCommand::Undo, at(0));
    assert_eq!(state.text(), "abc");
    assert_eq!(state.selection(), Selection::new(1, 1));
    state.apply(EditCommand::Redo, at(0));
    assert_eq!(state.text(), "aXbc");
    assert_eq!(state.selection(), Selection::new(2, 2));

    // 选区变化（全选）同样断开，替换选区的编辑是独立组。
    let mut selected = TextInputModel::new();
    selected.apply(insert("ab"), at(0));
    selected.apply(EditCommand::SelectAll, at(100));
    selected.apply(insert("c"), at(101));
    assert_eq!(selected.text(), "c");
    assert_eq!(selected.undo_depth(), 2);
    selected.apply(EditCommand::Undo, at(0));
    assert_eq!(selected.text(), "ab");
    assert_eq!(selected.selection(), Selection::new(0, 2));
}

#[test]
fn newline_paste_and_delete_are_independent_groups() {
    let mut state = TextInputModel::new();
    state.apply(insert("ab"), at(0));
    state.apply(EditCommand::InsertNewline, at(10));
    state.apply(insert("c"), at(11));
    assert_eq!(state.text(), "ab\nc");
    assert_eq!(state.undo_depth(), 3);
    state.apply(EditCommand::Undo, at(0));
    assert_eq!(state.text(), "ab\n");
    assert_eq!(state.selection(), Selection::new(3, 3));
    state.apply(EditCommand::Undo, at(0));
    assert_eq!(state.text(), "ab");
    assert_eq!(state.selection(), Selection::new(2, 2));
    state.apply(EditCommand::Redo, at(0));
    assert_eq!(state.text(), "ab\n");

    // 粘贴即使紧跟在键入之后、且光标未动，也是独立组。
    let mut pasted = TextInputModel::new();
    pasted.apply(insert("a"), at(0));
    pasted.apply(paste("b"), at(1));
    pasted.apply(insert("c"), at(2));
    assert_eq!(pasted.text(), "abc");
    assert_eq!(pasted.undo_depth(), 3);

    // 删除选区是独立组，并恢复选区方向。
    let mut deleted = TextInputModel::new();
    deleted.apply(insert("abc"), at(0));
    deleted.set_selection(0, 1);
    deleted.apply(EditCommand::Delete, at(10));
    assert_eq!(deleted.text(), "bc");
    assert_eq!(deleted.undo_depth(), 2);
    assert_eq!(deleted.selection(), Selection::new(0, 0));
    deleted.apply(EditCommand::Undo, at(0));
    assert_eq!(deleted.text(), "abc");
    assert_eq!(deleted.selection(), Selection::new(0, 1));
    deleted.apply(EditCommand::Redo, at(0));
    assert_eq!(deleted.text(), "bc");
    assert_eq!(deleted.selection(), Selection::new(0, 0));
}

#[test]
fn redo_clears_on_new_edit_and_survives_selection_and_copy() {
    let mut state = TextInputModel::new();
    state.set_text("hello");
    state.apply(insert("!"), at(0));
    state.apply(EditCommand::Undo, at(0));
    assert_eq!(state.text(), "hello");
    assert_eq!(state.selection(), Selection::new(5, 5));
    assert_eq!(state.redo_depth(), 1);

    // 纯选择与复制不清空重做栈。
    state.set_selection(0, 2);
    let copy = state.apply(EditCommand::Copy, at(1));
    assert_eq!(copy.clipboard(), Some("he"));
    assert_eq!(state.redo_depth(), 1);
    state.apply(EditCommand::Redo, at(0));
    assert_eq!(state.text(), "hello!");
    assert_eq!(state.redo_depth(), 0);

    state.apply(EditCommand::Undo, at(0));
    state.apply(insert("?"), at(0));
    assert_eq!(state.text(), "hello?");
    assert_eq!(state.redo_depth(), 0);
    assert_eq!(state.undo_depth(), 1);
    assert!(!state.apply(EditCommand::Redo, at(0)).text_changed());
}

#[test]
fn undo_limit_trims_oldest_groups_and_zero_disables_history() {
    let mut state = TextInputModel::new().with_undo_limit(2);
    state.apply(paste("a"), at(0));
    state.apply(paste("b"), at(0));
    state.apply(paste("c"), at(0));
    assert_eq!(state.text(), "abc");
    assert_eq!(state.undo_depth(), 2);
    assert_eq!(state.undo_limit(), 2);

    state.apply(EditCommand::Undo, at(0));
    assert_eq!(state.text(), "ab");
    state.apply(EditCommand::Undo, at(0));
    assert_eq!(state.text(), "a");
    state.apply(EditCommand::Undo, at(0));
    assert_eq!(state.text(), "a");
    assert_eq!(state.redo_depth(), 2);
    state.apply(EditCommand::Redo, at(0));
    assert_eq!(state.text(), "ab");
    state.apply(EditCommand::Redo, at(0));
    assert_eq!(state.text(), "abc");

    let mut zero = TextInputModel::new().with_undo_limit(0);
    zero.apply(paste("a"), at(0));
    assert_eq!(zero.text(), "a");
    assert_eq!(zero.undo_depth(), 0);
    assert_eq!(zero.redo_depth(), 0);
    zero.apply(EditCommand::Undo, at(0));
    assert_eq!(zero.text(), "a");
    zero.apply(EditCommand::Redo, at(0));
    assert_eq!(zero.text(), "a");
}

#[test]
fn programmatic_text_and_replace_with_history() {
    let mut state = TextInputModel::new();
    state.apply(paste("abc"), at(0));
    state.apply(EditCommand::Undo, at(0));
    let outcome = state.set_text("xyz\r\nw");
    assert_eq!(state.text(), "xyz\nw");
    assert_eq!(state.selection(), Selection::new(5, 5));
    assert_eq!(state.undo_depth(), 0);
    assert_eq!(state.redo_depth(), 0);
    assert!(outcome.text_changed());

    // 相同文本的 set_text 不改变版本与选区，但仍清空历史。
    let version = state.version();
    let selection_version = state.selection_version();
    let outcome = state.set_text("xyz\nw");
    assert!(!outcome.text_changed());
    assert_eq!(state.version(), version);
    assert_eq!(state.selection_version(), selection_version);
    assert_eq!(state.undo_depth(), 0);

    // 单行 set_text 同样规范化换行与制表符。
    let mut single = TextInputModel::single_line();
    single.set_text("a\r\nb\tc");
    assert_eq!(single.text(), "a b c");

    // replace_text_with_history 是可撤销的一次编辑。
    let mut replaceable = TextInputModel::new();
    replaceable.apply(paste("abc"), at(0));
    replaceable.set_caret(0);
    let outcome = replaceable.replace_text_with_history("def\nghi");
    assert!(outcome.text_changed());
    assert_eq!(replaceable.text(), "def\nghi");
    assert_eq!(replaceable.selection(), Selection::new(7, 7));
    assert_eq!(replaceable.undo_depth(), 2);
    replaceable.apply(EditCommand::Undo, at(0));
    assert_eq!(replaceable.text(), "abc");
    assert_eq!(replaceable.selection(), Selection::new(0, 0));
    replaceable.apply(EditCommand::Redo, at(0));
    assert_eq!(replaceable.text(), "def\nghi");
    assert_eq!(replaceable.selection(), Selection::new(7, 7));
}

#[test]
fn transaction_commit_is_one_group_and_ignores_undo_redo_set_text() {
    let mut state = TextInputModel::new();
    state.set_text("hello");
    state.set_caret(5);
    assert!(state.begin_transaction());
    assert!(state.in_transaction());
    assert!(!state.begin_transaction());
    state.apply(paste(" world"), at(0));
    assert_eq!(state.text(), "hello world");
    assert_eq!(state.undo_depth(), 0);
    state.apply(EditCommand::Backspace, at(1));
    assert_eq!(state.text(), "hello worl");
    state.set_caret(0);
    state.apply(insert(">"), at(2));
    assert_eq!(state.text(), ">hello worl");
    assert_eq!(state.undo_depth(), 0);

    // 事务内撤销/重做与程序替换都被忽略。
    state.apply(EditCommand::Undo, at(3));
    state.apply(EditCommand::Redo, at(3));
    assert_eq!(state.text(), ">hello worl");
    assert_eq!(state.undo_depth(), 0);
    assert!(!state.apply(EditCommand::Undo, at(5)).text_changed());
    state.set_text("ignored");
    assert_eq!(state.text(), ">hello worl");
    state.replace_text_with_history("ignored");
    assert_eq!(state.text(), ">hello worl");

    let outcome = state.commit_transaction();
    assert!(!state.in_transaction());
    assert_eq!(state.text(), ">hello worl");
    assert_eq!(state.selection(), Selection::new(1, 1));
    assert!(outcome.text_changed());
    assert_eq!(state.undo_depth(), 1);
    assert_eq!(state.redo_depth(), 0);
    state.apply(EditCommand::Undo, at(0));
    assert_eq!(state.text(), "hello");
    assert_eq!(state.selection(), Selection::new(5, 5));
    state.apply(EditCommand::Redo, at(0));
    assert_eq!(state.text(), ">hello worl");
    assert_eq!(state.selection(), Selection::new(1, 1));

    // 没有事务时 commit/abort 无效果。
    let mut fresh = TextInputModel::new();
    assert!(!fresh.commit_transaction().text_changed());
    assert!(!fresh.abort_transaction().text_changed());
}

#[test]
fn transaction_abort_restores_text_selection_history_and_composition() {
    let mut state = TextInputModel::new();
    state.apply(paste("a"), at(0));
    state.apply(paste("b"), at(1));
    state.apply(EditCommand::Undo, at(2));
    let text_before = state.text().to_owned();
    let selection_before = state.selection();
    let undo_before = state.undo_depth();
    let redo_before = state.redo_depth();
    assert_eq!(text_before, "a");
    assert_eq!(selection_before, Selection::new(1, 1));
    assert_eq!(undo_before, 1);
    assert_eq!(redo_before, 1);

    assert!(state.begin_transaction());
    state.apply(paste("XYZ"), at(3));
    state.set_caret(0);
    state.begin_composition();
    state.update_preedit("p", None);
    assert_eq!(state.text(), "aXYZ");
    assert!(state.is_composing());
    let outcome = state.abort_transaction();
    assert!(outcome.text_changed());
    assert!(outcome.selection_changed());
    assert!(outcome.composition_changed());
    assert_eq!(state.text(), text_before);
    assert_eq!(state.selection(), selection_before);
    assert_eq!(state.undo_depth(), undo_before);
    assert_eq!(state.redo_depth(), redo_before);
    assert!(!state.is_composing());

    // 放弃的事务没有破坏重做栈：仍能重做之前的粘贴。
    state.apply(EditCommand::Redo, at(0));
    assert_eq!(state.text(), "ab");
    assert_eq!(state.selection(), Selection::new(2, 2));
}

#[test]
fn selection_only_transaction_creates_no_history_and_keeps_redo() {
    let mut state = TextInputModel::new();
    state.apply(paste("a"), at(0));
    state.apply(paste("b"), at(1));
    state.apply(EditCommand::Undo, at(2));
    let undo_before = state.undo_depth();
    let redo_before = state.redo_depth();
    assert_eq!(redo_before, 1);

    assert!(state.begin_transaction());
    state.set_selection(0, 1);
    let outcome = state.commit_transaction();
    assert!(!outcome.text_changed());
    assert!(outcome.selection_changed());
    assert_eq!(state.text(), "a");
    assert_eq!(state.selection(), Selection::new(0, 1));
    assert_eq!(state.undo_depth(), undo_before);
    assert_eq!(state.redo_depth(), redo_before);

    state.apply(EditCommand::Redo, at(0));
    assert_eq!(state.text(), "ab");
    assert_eq!(state.selection(), Selection::new(2, 2));
}
