// 传裸数字最小宽度：应报类型不符（期望 Token<Length>）。
use gelv_ui::Box;

fn main() {
    let _ = Box::new().min_width(48.0);
}
