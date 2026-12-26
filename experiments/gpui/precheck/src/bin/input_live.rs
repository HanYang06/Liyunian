//! 活体输入示例：手工验证微软拼音组字、选区、剪贴板（不含撤销重做）。
//! 运行：`cargo run --bin input_live`；窗口自动聚焦输入框，标题带“微软拼音手工预检”。

fn main() {
    gpui_precheck::input_example::run_example();
}
