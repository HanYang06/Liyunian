// 传裸颜色 + 裸线宽给 Box::border：两处都应报类型不符。
use gelv_ui::Box;

fn main() {
    let _ = Box::new().border("#000000", 1.0);
}
