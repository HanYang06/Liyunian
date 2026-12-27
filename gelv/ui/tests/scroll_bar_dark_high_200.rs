//! 滚动条像素验证：DarkHigh profile @ 200% 缩放（共享场景与断言见 `tests/support/scroll_bar_visual.rs`）。
#![allow(clippy::doc_markdown)]

#[path = "support/scroll_bar_visual.rs"]
mod scroll_bar_visual;

use gelv_theme::ThemeProfile;

#[test]
fn scroll_bar_dark_high_200_pixels() {
    scroll_bar_visual::run_case(ThemeProfile::DarkHigh, 2.0);
}
