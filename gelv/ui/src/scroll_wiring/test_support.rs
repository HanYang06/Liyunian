//! 滚动子系统单元测试的共享夹具：真实仓库主题与浮点/时间断言辅助。
//!
//! 原先 `scroll`、`scroll_wiring`、`runtime_scroll` 与 `adapter::scroll` 的单元测试各自复制同一份
//! 主题装载/断言夹具（每份约 19 行）；集中到一处供这些 `#[cfg(test)]` 测试模块共用，不引入
//! `test-support` 特性。

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};

use crate::theme::Theme;

/// 真实仓库主题（与其它单元测试同一路径，不依赖 test-support 特性）。
pub(crate) fn theme() -> Theme {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

/// 浮点近似断言。
pub(crate) fn approx(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected}, got {actual}"
    );
}

/// 毫秒时间点。
pub(crate) fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}
