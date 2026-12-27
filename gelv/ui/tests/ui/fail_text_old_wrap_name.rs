// 旧名 WrapStrategy 不得保留别名：公共 API 只有 TextWrap。
use gelv_ui::WrapStrategy;

fn main() {
    let _ = WrapStrategy::Word;
}
