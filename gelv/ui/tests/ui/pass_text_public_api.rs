// 只用公开语义构造器、闭集可调项与 token 句柄的 Text 调用形状必须能编译并运行。
use gelv_ui::{Text, TextAlign, TextOverflow, TextRole, TextTone, WrapStrategy, tokens};

fn main() {
    let title = Text::heading("理与念")
        .tone(TextTone::OnAccent)
        .align(TextAlign::Center)
        .wrap(WrapStrategy::Word)
        .max_lines(2)
        .overflow(TextOverflow::Ellipsis);
    let code = Text::code("fn main() {}")
        .tone(TextTone::Primary)
        .align(TextAlign::Start)
        .wrap(WrapStrategy::NoWrap)
        .overflow(TextOverflow::Clip);
    assert_eq!(title.role(), TextRole::Heading);
    assert_eq!(code.role(), TextRole::Code);
    assert_eq!(title.content(), "理与念");
    assert_eq!(title.request(Some(320.0)).max_lines, Some(2));
    let _ = tokens::TYPE_BODY;
}
