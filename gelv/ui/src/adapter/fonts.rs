//! 打包字体注册：从仓库 `assets/fonts/` 动态发现并注册全部 `.ttf`。
//!
//! 字体必须在开窗前注册（M3 擂台已证实这一前提），并且只注册打包字体：确定性测试环境
//! 不把系统当前字体作为主字体（见 engineering-foundation.md §3）。
//!
//! 这里不维护硬编码文件名清单：递归扫描 `assets/fonts/` 下全部 `.ttf` 并按相对路径排序，
//! 字体资产切换（例如 2026-12-26 把 emoji 彩色来源从 Noto Color Emoji 换成 Twemoji Mozilla，
//! 见 docs/notes/2026-12-26/2026-12-26-emoji-asset-switch.md）只需改资产与主题族名，适配层自动跟随；
//! 子目录里的许可证/说明文件（md、txt、py 等）不会被当作字体。扫不到任何字体或读取失败都报错，
//! 不静默换成系统字体。

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use gpui::App;

use crate::UiError;

/// 仓库 `assets/fonts/` 目录（`gelv/ui` 往上两级）。
pub(crate) fn packaged_fonts_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts")
}

/// 递归收集目录下的 `.ttf` 文件（大小写不敏感匹配扩展名）。
fn collect_ttf(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), UiError> {
    let entries = std::fs::read_dir(dir)
        .map_err(|error| UiError::new(format!("读取字体目录失败 {}: {error}", dir.display())))?;
    for entry in entries {
        let entry = entry.map_err(|error| {
            UiError::new(format!("读取字体目录项失败 {}: {error}", dir.display()))
        })?;
        let path = entry.path();
        if path.is_dir() {
            collect_ttf(&path, out)?;
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ttf"))
        {
            out.push(path);
        }
    }
    Ok(())
}

/// 仓库 `assets/fonts/` 下全部打包 TTF（绝对路径、已排序，保证注册顺序确定）。
///
/// # Errors
///
/// 目录不存在、读取失败或没有任何 `.ttf` 时返回 [`UiError`]。
pub(crate) fn packaged_font_files() -> Result<Vec<PathBuf>, UiError> {
    let dir = packaged_fonts_dir();
    let mut files = Vec::new();
    collect_ttf(&dir, &mut files)?;
    files.sort();
    if files.is_empty() {
        return Err(UiError::new(format!(
            "assets/fonts/ 下没有找到任何 .ttf 字体: {}",
            dir.display()
        )));
    }
    Ok(files)
}

/// 把 `assets/fonts/` 下的全部打包字体注册进当前应用的文本系统，返回注册的字体文件数。
///
/// # Errors
///
/// 字体目录不可读、没有任何字体、任一字体读不到，或 GPUI 注册失败时返回 [`UiError`]；
/// 不会回退到系统字体。
pub(crate) fn register_packaged_fonts(cx: &mut App) -> Result<usize, UiError> {
    let files = packaged_font_files()?;
    let mut fonts: Vec<Cow<'static, [u8]>> = Vec::with_capacity(files.len());
    for path in &files {
        let bytes = std::fs::read(path).map_err(|error| {
            UiError::new(format!("读取打包字体失败 {}: {error}", path.display()))
        })?;
        fonts.push(Cow::Owned(bytes));
    }
    let count = fonts.len();
    cx.text_system()
        .add_fonts(fonts)
        .map_err(|error| UiError::new(format!("向 GPUI 注册打包字体失败: {error:#}")))?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    #[test]
    fn packaged_fonts_are_discovered_dynamically() {
        let files = packaged_font_files().expect("assets/fonts/ 必须能扫描出字体");
        // 当前资产为 7 族 13 个 TTF（Inter / JetBrains Mono / Noto Sans SC 各 3 档字重，
        // Noto Emoji、Noto Sans Math、Noto Sans Symbols 2、Twemoji Mozilla 各 1 个）。
        // 这里只核对数量与扫描性质，不硬编码任何字体文件名：资产切换时数量变化才需要改这一行。
        assert_eq!(
            files.len(),
            13,
            "当前 assets/fonts/ 应有 13 个 TTF（7 族）；资产更新后同步核对"
        );
        assert!(files.iter().all(|path| path.is_file()));
        assert!(
            files
                .iter()
                .all(|path| path.extension().is_some_and(|ext| ext == "ttf"))
        );
        assert!(
            files.windows(2).all(|pair| pair[0] < pair[1]),
            "扫描结果必须去重且有序"
        );
        assert!(
            files
                .iter()
                .all(|path| std::fs::metadata(path).is_ok_and(|meta| meta.len() > 0))
        );
        // 扫描结果来自 assets/fonts/ 目录（而不是仓库其它位置）。
        let root = packaged_fonts_dir();
        assert!(files.iter().all(|path| path.starts_with(&root)));
        // 至少覆盖一个子目录与多个族（当前资产是多族分目录布局）。
        let families: std::collections::BTreeSet<String> = files
            .iter()
            .filter_map(|path| path.parent().and_then(Path::file_name))
            .map(|name| name.to_string_lossy().into_owned())
            .collect();
        assert!(
            families.len() >= 7,
            "当前应有至少 7 个字体族目录，实际: {families:?}"
        );
    }
}
