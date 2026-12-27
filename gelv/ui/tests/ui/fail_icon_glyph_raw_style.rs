// IconGlyph 只接受闭集图标/尺寸档/文字语义 tone、装饰性布尔与可访问名称；
// 裸颜色、裸像素、裸背景/内边距/样式入口、尺寸非 IconSize 都必须不能编译。
use gelv_ui::icons::IconGlyph;
use gelv_ui::{Icon, tokens};

fn main() {
    let _ = IconGlyph::new(Icon::Close).tone("#ff0000");
    let _ = IconGlyph::new(Icon::Close).size(16.0);
    let _ = IconGlyph::new(Icon::Close).background(tokens::BG_SURFACE);
    let _ = IconGlyph::new(Icon::Close).padding(tokens::SPACE_4);
    let _ = IconGlyph::new(Icon::Close).blue();
    let _ = IconGlyph::new(Icon::Close).color(tokens::TEXT_PRIMARY);
}
