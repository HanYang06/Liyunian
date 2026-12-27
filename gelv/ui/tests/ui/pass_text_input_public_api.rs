// 只用公开 TextInputState / TextInput 的调用形状必须能编译并运行（页面的输入控件组合面）。
use gelv_ui::{Element, TextInput, TextInputState, TextRole, TextTone};

#[derive(Clone)]
enum Msg {
    Changed,
    Submitted,
    Focused,
    Blurred,
}

fn main() {
    let to = TextInputState::single_line();
    to.set_text("alice@example.com");
    let body = TextInputState::multiline();
    body.replace_text_with_history("正文");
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
        .semantic_id("recipient")
        .labelled_by("recipient-label")
        .described_by("recipient-hint")
        .error_message("recipient-error")
        .into();
    assert!(element.validate().is_ok());
    assert!(!to.is_multiline());
    assert!(body.is_multiline());
    assert_eq!(to.text(), "alice@example.com");
    assert_eq!(body.text(), "正文");
}
