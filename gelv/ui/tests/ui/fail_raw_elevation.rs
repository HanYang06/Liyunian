// 传裸数字抬升等级：应报类型不符（期望 Token<Elevation>）；阴影不是裸样式入口。
use gelv_ui::Box;

fn main() {
    let _ = Box::new().elevation(2.0);
}
