#![allow(clippy::doc_markdown)]
//! 编译期封口守卫（trybuild）：
//! - 外部代码经 gelv-ui 使用 GPUI 类型、或访问私有 adapter 模块必须不能编译；
//! - 向公开原语传裸颜色、裸 padding、裸圆角、裸尺寸、裸边框、裸布局 gap/宽高必须不能编译；
//! - accessible_name 模块保持私有，页面只能导入根重导出的 AccessibleName；
//! - 页面的 Element 元素不能访问/匹配私有节点、不能导入私有节点协议，非 Clone 消息类型不能构造 Element<M>；
//!   浮层节点（PopupNode/ModalNode/TooltipNode/ToastHostNode）同样保持 crate 私有、页面不可导入；
//! - 只用公开 token 句柄与闭集参数的调用必须能编译并运行（pass 样例即调用形状验收）。
//!
//! 预期错误在 tests/ui/*.stderr；有意修改公开 API 时用 `TRYBUILD=overwrite cargo test -p gelv-ui --test compile_fail`
//! 重新生成并逐条审阅。

#[test]
fn api_sealing_compile_failures_hold() {
    let cases = trybuild::TestCases::new();
    cases.compile_fail("tests/ui/fail_gpui_window_type.rs");
    cases.compile_fail("tests/ui/fail_gpui_module.rs");
    cases.compile_fail("tests/ui/fail_adapter_private.rs");
    cases.compile_fail("tests/ui/fail_raw_color.rs");
    cases.compile_fail("tests/ui/fail_raw_color_value.rs");
    cases.compile_fail("tests/ui/fail_raw_padding.rs");
    cases.compile_fail("tests/ui/fail_raw_radius.rs");
    cases.compile_fail("tests/ui/fail_raw_size.rs");
    cases.compile_fail("tests/ui/fail_raw_border.rs");
    cases.compile_fail("tests/ui/fail_raw_min_width.rs");
    cases.compile_fail("tests/ui/fail_raw_margin.rs");
    cases.compile_fail("tests/ui/fail_raw_fill_weight.rs");
    cases.compile_fail("tests/ui/fail_raw_elevation.rs");
    cases.compile_fail("tests/ui/fail_elevation_private.rs");
    cases.compile_fail("tests/ui/fail_text_raw_style.rs");
    cases.compile_fail("tests/ui/fail_element_private_node.rs");
    cases.compile_fail("tests/ui/fail_element_private_protocol.rs");
    cases.compile_fail("tests/ui/fail_element_non_clone_message.rs");
    cases.compile_fail("tests/ui/fail_text_old_wrap_name.rs");
    cases.compile_fail("tests/ui/fail_layout_raw_gap.rs");
    cases.compile_fail("tests/ui/fail_layout_raw_width.rs");
    cases.compile_fail("tests/ui/fail_accessible_name_private.rs");
    cases.compile_fail("tests/ui/fail_interaction_raw_style.rs");
    cases.compile_fail("tests/ui/fail_runtime_update_shape.rs");
    cases.compile_fail("tests/ui/fail_overlays_private_node.rs");
    cases.compile_fail("tests/ui/fail_scroll_area_raw_size.rs");
    cases.compile_fail("tests/ui/fail_scroll_area_non_clone_message.rs");
    cases.pass("tests/ui/pass_box_public_api.rs");
    cases.pass("tests/ui/pass_text_public_api.rs");
    cases.pass("tests/ui/pass_element_public_api.rs");
    cases.pass("tests/ui/pass_overlays_public_api.rs");
    cases.pass("tests/ui/pass_layout_public_api.rs");
    cases.pass("tests/ui/pass_interaction_public_api.rs");
    cases.pass("tests/ui/pass_runtime_public_api.rs");
    cases.pass("tests/ui/pass_scroll_area_public_api.rs");
    cases.compile_fail("tests/ui/fail_text_input_raw_style.rs");
    cases.pass("tests/ui/pass_text_input_public_api.rs");
    cases.compile_fail("tests/ui/fail_icon_glyph_raw_style.rs");
    cases.pass("tests/ui/pass_icon_glyph_public_api.rs");
    cases.compile_fail("tests/ui/fail_image_view_raw_size.rs");
    cases.pass("tests/ui/pass_image_view_public_api.rs");
}
