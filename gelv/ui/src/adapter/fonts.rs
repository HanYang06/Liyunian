//! 打包字体注册：从仓库 `assets/fonts/` 读入 13 个静态 TTF 并交给 GPUI 文本系统。
//!
//! 字体必须在开窗前注册（M3 擂台已证实这一前提），并且只注册打包字体：确定性测试环境
//! 不把系统当前字体作为主字体（见 engineering-foundation.md §3）。任一文件缺失都报错，
//! 不静默换成系统字体。

use std::borrow::Cow;
use std::path::PathBuf;

use gpui::App;

use crate::UiError;

/// 打包字体清单（相对 `assets/fonts/`）：Inter / Noto Sans SC / JetBrains Mono 三档字重，
/// Noto Sans Math、Noto Sans Symbols 2、Noto Color Emoji 与 Noto Emoji 单色回退，共 13 个。
/// 与 `docs/notes/2026-12-26-font-selection.md` 的资产清单一致。
pub(crate) const PACKAGED_FONT_FILES: [&str; 13] = [
    "inter/Inter-Regular.ttf",
    "inter/Inter-Medium.ttf",
    "inter/Inter-SemiBold.ttf",
    "noto-sans-sc/NotoSansSC-Regular.ttf",
    "noto-sans-sc/NotoSansSC-Medium.ttf",
    "noto-sans-sc/NotoSansSC-SemiBold.ttf",
    "jetbrains-mono/JetBrainsMono-Regular.ttf",
    "jetbrains-mono/JetBrainsMono-Medium.ttf",
    "jetbrains-mono/JetBrainsMono-SemiBold.ttf",
    "noto-sans-math/NotoSansMath-Regular.ttf",
    "noto-sans-symbols-2/NotoSansSymbols2-Regular.ttf",
    "noto-color-emoji/NotoColorEmoji_WindowsCompatible.ttf",
    "noto-emoji/NotoEmoji-Regular.ttf",
];

/// 仓库 `assets/fonts/` 目录（`gelv/ui` 往上两级）。
pub(crate) fn packaged_fonts_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts")
}

/// 把 13 个打包字体注册进当前应用的文本系统，返回注册的字体文件数。
///
/// # Errors
///
/// 任一字体文件读不到，或 GPUI 注册失败时返回 [`UiError`]；不会回退到系统字体。
pub(crate) fn register_packaged_fonts(cx: &mut App) -> Result<usize, UiError> {
    let dir = packaged_fonts_dir();
    let mut fonts: Vec<Cow<'static, [u8]>> = Vec::with_capacity(PACKAGED_FONT_FILES.len());
    for name in PACKAGED_FONT_FILES {
        let path = dir.join(name);
        let bytes = std::fs::read(&path).map_err(|error| {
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
