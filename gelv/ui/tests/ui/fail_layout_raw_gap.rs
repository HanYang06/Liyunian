//! 布局 gap 只接受长度 token 句柄；裸 f32（px/数值）必须不能编译。

use gelv_ui::HStack;

fn main() {
    let _ = HStack::<()>::new().gap(8.0);
}
