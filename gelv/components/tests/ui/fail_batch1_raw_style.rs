// 批 1 组件不接受裸颜色/裸尺寸/裸内边距/裸圆角或不存在的事件样式入口；页面不能用字符当 tone。
use gelv_components::{Badge, Button, Divider, Icon, IconName, Surface, Text};

fn main() {
    let _ = Button::<()>::primary("保存").padding(8.0);
    let _ = Button::<()>::primary("保存").background("#fff");
    let _ = Button::<()>::primary("保存").round();
    let _ = Button::<()>::primary("保存").on_click(());
    let _ = Icon::new(IconName::Close).tone("#ff0000");
    let _ = Icon::new(IconName::Close).size(16.0);
    let _ = Surface::<()>::flat().padding(8.0);
    let _ = Surface::<()>::flat().radius(4.0);
    let _ = Divider::horizontal().inset(4.0);
    let _ = Badge::neutral("新").background("#fff");
    let _ = Text::body("x").tone("blue");
}
