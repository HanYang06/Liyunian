#![allow(clippy::doc_markdown)]
//! `TextInput` 公开原语的调用形状与元素转换：builder 链、默认值、`Element<M>` 转换与 `validate()`；
//! 消息类型只需 `Clone + 'static`。运行时的绑定、键/IME/指针/几何接线与语义描述是 crate 内接口
//! （`text_input_wiring` 单元测试覆盖）。

use gelv_ui::{Element, TextInput, TextInputState, TextRole, TextTone};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Changed,
    Submitted,
    Focused,
    Blurred,
}

#[test]
fn text_input_builder_chain_builds_a_valid_element() {
    let to = TextInputState::single_line();
    let element: Element<Msg> = TextInput::new(to.clone())
        .text_role(TextRole::Label)
        .tone(TextTone::Primary)
        .placeholder("收件人")
        .disabled(false)
        .read_only(false)
        .invalid(false)
        .on_change(Msg::Changed)
        .on_submit(Msg::Submitted)
        .on_focus(Msg::Focused)
        .on_blur(Msg::Blurred)
        .into();
    assert!(element.validate().is_ok());
    // on_change 无载荷：应用在读消息时取 state.text()。
    to.set_text("alice@example.com");
    assert_eq!(to.text(), "alice@example.com");
}

#[test]
fn text_field_and_text_area_states_coexist_as_separate_buffers() {
    let to = TextInputState::single_line();
    let body = TextInputState::multiline();
    let _to_element: Element<Msg> = TextInput::new(to.clone()).on_change(Msg::Changed).into();
    let _body_element: Element<Msg> = TextInput::new(body.clone())
        .placeholder("正文")
        .on_change(Msg::Changed)
        .into();
    assert!(!to.is_multiline());
    assert!(body.is_multiline());
    body.set_text("第一行\r\n第二行");
    assert_eq!(body.text(), "第一行\n第二行");
    to.set_text("a\nb\tc");
    assert_eq!(to.text(), "a b c");
}

#[test]
fn message_type_only_needs_clone_and_static_lifetime() {
    #[derive(Clone)]
    struct UnitMsg;
    let element: Element<UnitMsg> = TextInput::new(TextInputState::multiline())
        .on_change(UnitMsg)
        .on_submit(UnitMsg)
        .on_focus(UnitMsg)
        .on_blur(UnitMsg)
        .into();
    assert!(element.validate().is_ok());
    // 单元消息类型也能用于单行输入；元素不透明、只能 validate。
    let single: Element<()> = TextInput::new(TextInputState::single_line())
        .text_role(TextRole::Body)
        .tone(TextTone::Muted)
        .placeholder(String::from("占位"))
        .into();
    assert!(single.validate().is_ok());
}

#[test]
fn attributes_are_independent_builder_flags_and_do_not_touch_the_buffer() {
    let state = TextInputState::single_line();
    state.set_text("只读内容");
    let disabled: Element<Msg> = TextInput::new(state.clone()).disabled(true).into();
    let read_only: Element<Msg> = TextInput::new(state.clone()).read_only(true).into();
    let invalid: Element<Msg> = TextInput::new(state.clone()).invalid(true).into();
    let editable: Element<Msg> = TextInput::new(state.clone()).into();
    for element in [disabled, read_only, invalid, editable] {
        assert!(element.validate().is_ok());
    }
    assert_eq!(state.text(), "只读内容", "构造原语不修改句柄文本");
}

#[test]
fn element_diagnostic_remains_the_single_invalid_element_channel() {
    let diagnostic: Element<Msg> =
        Element::diagnostic("TextField 需要 TextInputState::single_line()，收到多行状态");
    let error = diagnostic.validate().expect_err("诊断元素必须报错");
    assert!(error.message().contains("TextField") && error.message().contains("single_line"));
    // TextInput 节点本身没有静态诊断：单/多行匹配由 M5 组件校验，句柄双重绑定是运行时挂载诊断。
    let input: Element<Msg> = TextInput::new(TextInputState::multiline()).into();
    assert!(input.validate().is_ok());
}
