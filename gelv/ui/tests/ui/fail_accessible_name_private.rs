//! accessible_name 模块保持私有；页面只能使用从 crate 根重导出的 AccessibleName。

fn main() {
    let _ = gelv_ui::accessible_name::AccessibleName::new("关闭");
}
