//! 仓库真实 themes/ 目录准备主题（repository_theme / repository_themes_dir）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};

use crate::UiError;
use crate::theme::Theme;

/// 用仓库真实 `themes/` 目录（`base.css` + profile）准备一份主题。
///
/// 走真实 `ThemeBundle::prepare`（角色清单、引用残留、类型化预热、语义与对比度检查全部执行）；
/// 失败时返回带原始错误信息的 [`UiError`]。
///
/// # Errors
///
/// 主题目录缺失或 prepare 任一阶段失败。
pub fn repository_theme(profile: ThemeProfile) -> Result<Theme, UiError> {
    let dir = repository_themes_dir();
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
    Theme::prepare(&bundle, profile)
        .map_err(|error| UiError::new(format!("准备仓库主题 {profile} 失败: {error}")))
}

/// 仓库 `themes/` 目录（`gelv/ui` 往上两级）。
#[must_use]
pub fn repository_themes_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes")
}
