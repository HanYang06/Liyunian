#![allow(clippy::doc_markdown)]
//! 批 1/批 3/批 4/批 4b 组件编译面守卫（trybuild）：反面样例拒绝裸颜色/裸尺寸/裸样式入口/缺名称/裸图标名；
//! 正面样例只用 gelv_components 公开名字构造并 validate 批 1/批 3 视图。
#[test]
fn batch1_component_compile_surface() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui/fail_batch1_raw_style.rs");
    t.compile_fail("tests/ui/fail_icon_button_missing_name.rs");
    t.pass("tests/ui/pass_batch1_public_api.rs");
    t.compile_fail("tests/ui/fail_batch2_raw_style.rs");
    t.pass("tests/ui/pass_batch2_public_api.rs");
    t.compile_fail("tests/ui/fail_batch3_raw_style.rs");
    t.pass("tests/ui/pass_batch3_public_api.rs");
    t.compile_fail("tests/ui/fail_image_raw_style.rs");
    t.pass("tests/ui/pass_image_public_api.rs");
    t.compile_fail("tests/ui/fail_batch4_raw_style.rs");
    t.pass("tests/ui/pass_batch4_public_api.rs");
    t.compile_fail("tests/ui/fail_select_raw_style.rs");
    t.pass("tests/ui/pass_select_public_api.rs");
}
