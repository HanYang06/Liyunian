//! 宿主入口：用显式主题与场景运行一个真实窗口。

use crate::UiError;
use crate::adapter::app;
use crate::box_model::Box as GelvBox;
use crate::theme::Theme;

/// 宿主入口：把一份已预热的主题和一个 Box 场景放进真实窗口运行，直到窗口关闭。
///
/// 宿主负责主题输入（用真实的 `ThemeBundle` 准备 [`Theme`] 后显式传入，没有全局主题）、
/// 应用缩放（[`UiScale`](crate::metrics::UiScale) = 系统 DPI × 应用缩放）、打包字体注册
/// 与窗口创建；这些细节都封在 `gelv-ui` 的私有适配层里。
///
/// 本切片固定 1280×800 逻辑视口，窗口关闭即返回；窗口大小、主题/缩放运行时切换、
/// 事件回调与页面状态由后续子系统任务扩展（`Host` 是唯一入口，方法以追加方式增长）。
#[derive(Debug)]
pub struct Host {
    theme: Theme,
    scene: GelvBox,
    app_scale: f32,
}

impl Host {
    /// 用显式主题与场景创建宿主入口；默认应用缩放为 1.0（100%）。
    #[must_use]
    pub fn new(theme: Theme, scene: GelvBox) -> Self {
        Self {
            theme,
            scene,
            app_scale: 1.0,
        }
    }

    /// 设置应用缩放（100% → 1.0、125% → 1.25、150% → 1.5、200% → 2.0）。
    ///
    /// 有效 `UiScale` 在开窗时按 `窗口系统 DPI × app_scale` 求出；非法值在 [`run`](Self::run)
    /// 时以错误返回，不 panic。
    #[must_use]
    pub fn with_app_scale(mut self, app_scale: f32) -> Self {
        self.app_scale = app_scale;
        self
    }

    /// 运行窗口事件循环直到窗口关闭。
    ///
    /// # Errors
    ///
    /// 应用缩放非法、打包字体缺失/注册失败或窗口创建失败时返回 [`UiError`]。
    pub fn run(self) -> Result<(), UiError> {
        if !self.app_scale.is_finite() || self.app_scale <= 0.0 {
            return Err(UiError::new(format!(
                "应用缩放必须是有限正数，收到 {}",
                self.app_scale
            )));
        }
        app::run_host_window(self.theme, self.app_scale, self.scene)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

    #[allow(clippy::wildcard_imports)]
    use super::*;

    fn light_theme() -> Theme {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
        Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
    }

    #[test]
    fn invalid_app_scale_fails_before_opening_a_window() {
        let host = Host::new(light_theme(), GelvBox::new()).with_app_scale(0.0);
        let error = host.run().expect_err("0 缩放必须被拒绝");
        assert!(error.message().contains("应用缩放"));
        let host = Host::new(light_theme(), GelvBox::new()).with_app_scale(f32::NAN);
        assert!(host.run().is_err());
    }
}
