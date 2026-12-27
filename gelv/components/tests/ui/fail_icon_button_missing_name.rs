// IconButton 必须带非空可访问名称：缺名称参数不能编译（名称不是可选参数）。
use gelv_components::{Icon, IconButton};

fn main() {
    let _ = IconButton::<()>::new(Icon::Close);
}
