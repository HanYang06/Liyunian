//! 陈列室分节基线：Light @ 100% 依次捕获全部分节的截图 / 几何 / 语义快照。
//! 基线更新：`GELV_UPDATE_GALLERY_BASELINES=1 cargo test -p gelv-gallery --test sections_light_100`。
#![allow(clippy::doc_markdown)]

#[path = "support/gallery_harness.rs"]
mod gallery_harness;

use gelv_gallery::scene::GalleryScale;
use gelv_theme::ThemeProfile;

#[test]
fn all_sections_light_100_match_baselines() {
    gallery_harness::run_sections_case(ThemeProfile::Light, GalleryScale::P100);
}
