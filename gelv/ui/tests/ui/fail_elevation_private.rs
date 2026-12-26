// 阴影解析层保持 crate 私有：页面只能经 Box::elevation(Token<Elevation>) 选语义等级。
use gelv_ui::elevation;

fn main() {
    let _ = elevation;
}
