// 只用公开 token 句柄与闭集参数的调用形状必须能编译并运行。
use gelv_ui::{Box, SizeRule, tokens};

fn main() {
    let chip = Box::new()
        .offset(tokens::SPACE_3, tokens::SPACE_3)
        .width(SizeRule::fixed(tokens::SPACE_8))
        .height(SizeRule::fixed(tokens::SPACE_7))
        .background(tokens::ACCENT_DEFAULT)
        .radius(tokens::RADIUS_3);
    let card = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .padding(tokens::SPACE_4)
        .background(tokens::BG_SURFACE)
        .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
        .radius(tokens::RADIUS_5)
        .clip(true)
        .child(chip);
    let _scene = Box::new().background(tokens::BG_CANVAS).child(card);
}
