// 传裸数字权重：应报类型不符（期望 FillWeight）；权重不是裸长度。
use gelv_ui::SizeRule;

fn main() {
    let _ = SizeRule::fill(2.0);
}
