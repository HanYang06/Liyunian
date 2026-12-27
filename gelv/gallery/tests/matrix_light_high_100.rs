//! 陈列室矩阵基线：LightHigh @ 100%（概览页）的截图 / 几何 / 语义快照。
//! 一个测试二进制只启动一次 GPUI 应用（一个 `ViewSession`）；基线更新用
//! `GELV_UPDATE_GALLERY_BASELINES=1 cargo test -p gelv-gallery --test matrix_light_high_100`（需逐项审阅）。
#![allow(clippy::doc_markdown)]

#[path = "support/gallery_harness.rs"]
mod gallery_harness;

use gelv_gallery::scene::GalleryScale;
use gelv_theme::ThemeProfile;

#[test]
fn overview_baseline_light_high_100() {
    gallery_harness::run_overview_case(ThemeProfile::LightHigh, GalleryScale::P100);
}
