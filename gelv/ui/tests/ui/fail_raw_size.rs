// 传裸数字宽度：应报类型不符（期望 SizeRule）。
use gelv_ui::Box;

fn main() {
    let _ = Box::new().width(96.0);
}
