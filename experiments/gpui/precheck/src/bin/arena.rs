//! M3 擂台 GPUI 页面入口。
//!
//! 用法示例：
//! `cargo run -q --bin arena --offline -- --mode tokens`
//! `cargo run -q --bin arena --offline -- --mode shot --profile light --scale 1.0 --out light-100`
//! `cargo run -q --bin arena --offline -- --mode page`

fn main() -> anyhow::Result<()> {
    gpui_precheck::arena::page::mark_start();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = gpui_precheck::arena::app::parse_args(&args)?;
    gpui_precheck::arena::app::run(options)
}
