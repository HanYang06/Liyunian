// 传裸数字圆角：应报类型不符（期望 Token<Length>）。
use gelv_ui::Box;

fn main() {
    let _ = Box::new().radius(8.0);
}
