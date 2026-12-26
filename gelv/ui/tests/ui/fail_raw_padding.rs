// 传裸数字 padding：应报类型不符（期望 Token<Length>）。
use gelv_ui::Box;

fn main() {
    let _ = Box::new().padding(16.0);
}
