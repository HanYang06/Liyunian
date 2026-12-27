//! 构建期图标资产编译与校验（`assets/icons` → `OUT_DIR/icon_table.rs`）。
//!
//! - 只读 `assets/icons/registry.json` 与 `src/*.svg`，不联网、不写仓库文件；路径由
//!   `CARGO_MANIFEST_DIR` 拼出（相对 workspace），输出确定。
//! - 任何资产缺失、结构不合规、越界、关键线不符、名字/登记不一致都会让构建失败并在错误里
//!   给出图标名与原因；运行时没有占位图标。
//! - 为每个源文件与登记表发出 `rerun-if-changed`，资产改动会触发重新生成并重新编译。

use std::path::Path;

#[path = "icon_gen.rs"]
mod icon_gen;

fn main() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let assets = manifest_dir.join("../../assets/icons");
    println!("cargo:rerun-if-changed=icon_gen.rs");
    println!("cargo:rerun-if-changed={}/registry.json", assets.display());
    println!("cargo:rerun-if-changed={}/src", assets.display());
    if let Ok(entries) = std::fs::read_dir(assets.join("src")) {
        for entry in entries.flatten() {
            println!("cargo:rerun-if-changed={}", entry.path().display());
        }
    }
    match icon_gen::generate(&assets) {
        Ok(generated) => {
            let table = icon_gen::render_table(&generated);
            let out_dir = std::path::PathBuf::from(
                std::env::var("OUT_DIR").expect("Cargo 必须为构建脚本设置 OUT_DIR"),
            );
            let target = out_dir.join("icon_table.rs");
            std::fs::write(&target, table).unwrap_or_else(|error| {
                panic!("写入图标几何表失败 {}: {error}", target.display());
            });
        }
        Err(errors) => {
            let mut message = String::from("图标资产校验失败（assets/icons）：\n");
            for error in &errors {
                message.push_str("  - ");
                message.push_str(error);
                message.push('\n');
            }
            panic!("{message}");
        }
    }
}
