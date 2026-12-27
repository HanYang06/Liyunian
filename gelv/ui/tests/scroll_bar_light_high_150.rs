//! 滚动条像素验证：LightHigh profile @ 150% 缩放（共享场景与断言见 `tests/support/scroll_bar_visual.rs`）。
#![allow(clippy::doc_markdown)]

#[path = "support/scroll_bar_visual.rs"]
mod scroll_bar_visual;

use gelv_theme::ThemeProfile;

#[test]
fn scroll_bar_light_high_150_pixels() {
    scroll_bar_visual::run_case(ThemeProfile::LightHigh, 1.5);
}
