// 传裸颜色字符串给 Box::background：应报类型不符（期望 Token<Color>，找到 &str）。
use gelv_ui::Box;

fn main() {
    let _ = Box::new().background("#ff0000");
}
