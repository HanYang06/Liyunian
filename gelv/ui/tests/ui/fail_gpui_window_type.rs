// 经 gelv-ui 使用 GPUI 的 Window 类型必须不能编译（公共 API 不导出底座类型）。
fn main() {
    let _: Option<gelv_ui::Window> = None;
}
