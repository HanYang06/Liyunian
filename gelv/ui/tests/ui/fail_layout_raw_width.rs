//! 布局 width/height 只接受 SizeRule；裸数值必须不能编译。

use gelv_ui::HStack;

fn main() {
    let _ = HStack::<()>::new().width(100.0);
}
