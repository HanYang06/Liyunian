// 传裸 RGBA 数组给 Box::background：应报类型不符（不是 Token<Color>）。
use gelv_ui::Box;

fn main() {
    let _ = Box::new().background([255_u8, 0, 0, 255]);
}
