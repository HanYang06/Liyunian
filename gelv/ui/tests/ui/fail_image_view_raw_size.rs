// 传裸数字宽度/圆角：应报类型不符（期望 SizeRule / Token<Length>）。
use gelv_ui::image::{ImageSource, ImageView};

fn main() {
    let source = ImageSource::from_bytes("sample", 1, vec![0_u8; 8]).expect("合法来源");
    let _ = ImageView::<()>::decorative(source).width(120.0).radius(4.0);
}
