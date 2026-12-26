// 传裸数字 margin：应报类型不符（期望 Margin）。
use gelv_ui::Box;

fn main() {
    let _ = Box::new().margin(8.0);
}
