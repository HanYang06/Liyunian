// 只用公开语义构造器、闭集可调项与 token 句柄的 Text 调用形状必须能编译并运行。
use gelv_ui::{Text, TextAlign, TextOverflow, TextRole, TextTone, TextWrap, tokens};

fn main() {
    let title = Text::heading("理与念")
        .tone(TextTone::OnAccent)
        .align(TextAlign::Center)
        .wrap(TextWrap::Word)
        .max_lines(2)
        .overflow(TextOverflow::Ellipsis)
        .decorative(false);
    let code = Text::code("fn main() {}")
        .tone(TextTone::Primary)
        .align(TextAlign::Start)
        .wrap(TextWrap::NoWrap)
        .overflow(TextOverflow::Clip);
    // 语义构造器接受 impl Into<String>（&str 与 String 均可）。
    let dynamic = Text::body(String::from("正文"))
        .tone(TextTone::Muted)
        .decorative(true);
    assert_eq!(title.role(), TextRole::Heading);
    assert_eq!(code.role(), TextRole::Code);
    assert_eq!(title.content(), "理与念");
    assert_eq!(title.request(Some(320.0)).max_lines, Some(2));
    assert!(!title.is_decorative());
    assert!(dynamic.is_decorative());
    assert_eq!(dynamic.content(), "正文");
    let _ = tokens::TYPE_BODY;
}
