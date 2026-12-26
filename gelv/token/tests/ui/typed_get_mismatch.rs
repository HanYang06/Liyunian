// 故意把 Color 句柄传给期望 Number 的 get：trybuild 期望这个文件编译失败。
use gelv_token::{Color, Number, SourceToken, Token, TokenStore};

fn main() {
    let snapshot = TokenStore::new()
        .mount(SourceToken::json_inline(
            "base",
            "base",
            r##"{"color":{"bg":{"canvas":"#000000"}}}"##,
        ))
        .require(Token::<Color>::new("color.bg.canvas"))
        .prepare()
        .unwrap();
    let _wrong: Number = snapshot.get(Token::<Color>::new("color.bg.canvas"));
}
