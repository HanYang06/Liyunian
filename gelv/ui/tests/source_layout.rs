//! 源文件体量守卫：拆分之后的模块必须长期保持可读的规模，避免再次长出难以浏览的超级文件。
//!
//! 守卫扫描整个 `gelv` 目录下的 Rust 文件（源码、测试、示例、构建脚本都算），每个文件最多 1200 行。
//! 上限按事实上的可读性经验选取：拆分时按职责而不是按行数切片，合理的模块自然落在这个范围之内；
//! 一旦超限，说明该模块承担了多种职责，需要继续按子系统拆分，而不是提高上限。

use std::fs;
use std::path::{Path, PathBuf};

/// 单个 Rust 文件允许的最大行数（含空行与测试模块）。
const MAX_SOURCE_LINES: usize = 1200;

/// 递归收集一个目录下的全部 `.rs` 文件，跳过构建产物与版本库元数据目录。
fn collect_rust_files(directory: &Path, files: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("读取目录 {} 失败: {error}", directory.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|error| panic!("读取目录项失败: {error}"));
        let path = entry.path();
        let file_type = entry.file_type().expect("读取目录项类型失败");
        if file_type.is_dir() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name == "target" || name == ".git" {
                continue;
            }
            collect_rust_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

/// 按换行符计行（与编辑器、`wc -l` 的行数一致；最后一行没有换行也算一行）。
fn line_count(text: &str) -> usize {
    text.lines().count()
}

#[test]
fn gelv_rust_files_stay_below_the_line_limit() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let gelv_root = manifest_dir
        .parent()
        .expect("gelv-ui 应位于 gelv 目录下")
        .to_path_buf();
    assert!(
        gelv_root.join("ui").is_dir(),
        "源文件体量守卫没有定位到 gelv 目录: {}",
        gelv_root.display()
    );
    let mut files = Vec::new();
    collect_rust_files(&gelv_root, &mut files);
    assert!(
        files.len() > 100,
        "只扫描到 {} 个 Rust 文件，守卫的目录定位可能已失效",
        files.len()
    );
    files.sort();
    let mut violations = Vec::new();
    for file in &files {
        let text = fs::read_to_string(file)
            .unwrap_or_else(|error| panic!("读取 {} 失败: {error}", file.display()));
        let lines = line_count(&text);
        if lines > MAX_SOURCE_LINES {
            let relative = file.strip_prefix(&gelv_root).unwrap_or(file);
            violations.push(format!("{}: {lines} 行", relative.display()));
        }
    }
    assert!(
        violations.is_empty(),
        "以下 Rust 文件超过 {MAX_SOURCE_LINES} 行，请按职责拆分为目录模块或测试子模块（不要只按行号切片）:\n{}",
        violations.join("\n")
    );
}
