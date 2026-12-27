//! 从仓库 `themes/` 目录准备真实主题（四 profile），供应用入口与测试共用。
//!
//! 只读取 `themes/` 的受限 CSS 与 `gelv-token` 的 `CssAdapter`；不访问网络、用户配置或系统主题。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gelv_theme::{PreparedTheme, ThemeBundle, ThemeError, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::Theme;

/// 仓库 `themes/` 目录（`gelv/gallery` 往上两级）。
#[must_use]
pub fn themes_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes")
}

/// 读取仓库主题目录构造 `ThemeBundle`（base.css + 四个 profile）。
#[must_use]
pub fn theme_bundle() -> ThemeBundle {
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    ThemeBundle::from_theme_dir(themes_dir(), &adapter)
}

/// 准备一个 profile 的已预热主题（含 token 清单、引用/语义/对比度自检报告）。
///
/// # Errors
///
/// 主题文件读取、解析、引用、语义或对比度检查失败时返回 `ThemeError`。
pub fn prepare_theme(profile: ThemeProfile) -> Result<PreparedTheme, ThemeError> {
    theme_bundle().prepare(profile)
}

/// 准备 `gelv_ui::Theme`（陈列室 `ViewHost`/`ViewSession` 使用的已预热主题）。
///
/// # Errors
///
/// 同 [`prepare_theme`]。
pub fn load_theme(profile: ThemeProfile) -> Result<Theme, ThemeError> {
    prepare_theme(profile).map(Theme::from_prepared)
}
