#![allow(clippy::doc_markdown)]
//! `TextInputState` 公开共享句柄的纯 CPU 测试：克隆共享同一缓冲区、单/多行归一化、`set_text` 与
//! `replace_text_with_history`、已提交文本快照。撤销/重做历史、组字 preedit、绑定冲突与几何接线都是 crate 内
//! 接口（见 `text_input_wiring` 单元测试）；本文件只走页面可用的公开面。

use gelv_ui::TextInputState;

#[test]
fn single_line_and_multiline_normalise_input_differently() {
    let single = TextInputState::single_line();
    let multi = TextInputState::multiline();
    assert!(!single.is_multiline());
    assert!(multi.is_multiline());
    assert_eq!(single.text(), "");
    assert_eq!(multi.text(), "");

    // 单行：CRLF/CR/LF 与制表符都转成空格。
    single.set_text("a\r\nb\rc\nd\te");
    assert_eq!(single.text(), "a b c d e");
    // 多行：换行保留并统一为 LF；制表符保留。
    multi.set_text("a\r\nb\rc\nd\te");
    assert_eq!(multi.text(), "a\nb\nc\nd\te");
    // 空串与纯空白按字面保留（不做 trim）。
    single.set_text("  ");
    assert_eq!(single.text(), "  ");
}

#[test]
fn replace_text_with_history_normalises_and_replaces_the_whole_buffer() {
    let state = TextInputState::single_line();
    state.set_text("旧文本");
    state.replace_text_with_history("新\r\n文本\t值");
    assert_eq!(state.text(), "新 文本 值");
    // 多行替换保留换行（CRLF 归一化为 LF）。
    let multi = TextInputState::multiline();
    multi.set_text("旧段落\n第二行");
    multi.replace_text_with_history("第一行\r\n第二行\r第三行");
    assert_eq!(multi.text(), "第一行\n第二行\n第三行");
    // 程序替换为空文本（例如清除按钮写回 set_text("") 的同类路径）同样接受。
    multi.replace_text_with_history("");
    assert_eq!(multi.text(), "");
}

#[test]
fn clones_share_one_buffer_and_the_handle_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<TextInputState>();
    let parent = TextInputState::multiline();
    let bound = parent.clone();
    parent.set_text("父层写入");
    assert_eq!(bound.text(), "父层写入");
    bound.replace_text_with_history("控件侧替换");
    assert_eq!(parent.text(), "控件侧替换");
    // 独立句柄互不影响。
    let other = TextInputState::multiline();
    other.set_text("另一个缓冲区");
    assert_eq!(parent.text(), "控件侧替换");
    assert_eq!(other.text(), "另一个缓冲区");
}

#[test]
fn text_returns_a_snapshot_not_a_live_view() {
    let state = TextInputState::single_line();
    state.set_text("abc");
    let snapshot = state.text();
    state.set_text("xyz");
    assert_eq!(snapshot, "abc");
    assert_eq!(state.text(), "xyz");
}
