//! 运行时图标（`IconGlyph`）真实窗口测试：浅色高对比 profile @ 125%：运行时图标真实窗口场景。
//! 一个测试二进制只启动一次 GPUI 应用（一个 `ViewSession`）；四 profile × 100%/125%/150%/200% 抽样由
//! `runtime_icon.rs`（light@100）、`runtime_icon_dark.rs`（dark@200）、`runtime_icon_light_high.rs`
//! （light-high@125）、`runtime_icon_dark_high.rs`（dark-high@150）四个入口覆盖；场景与断言在
//! `tests/support/icon_wiring.rs`。运行时语义记录（信息性 Role::Image、装饰性不入语义）由 `runtime.rs`
//! 单元测试 `icon_glyph_records_paint_items_and_image_semantics` 覆盖（`ViewSession` 不暴露语义记录）。
#![allow(clippy::doc_markdown)]

#[path = "support/icon_wiring.rs"]
mod icon_wiring;

use gelv_theme::ThemeProfile;

#[test]
fn runtime_icon_light_high_scene() {
    icon_wiring::run_scene(ThemeProfile::LightHigh, 1.25);
}
