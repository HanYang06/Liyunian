//! `Element<M>` 的公开调用形状：`diagnostic`/`validate`、`From<Box>`、`From<Text>` 与 `UiError::new`。
//! 这是 M5 组件与页面在元素树基础上的最小调用面；不打开窗口、不挂载。

use gelv_ui::{Box, Element, Text, UiError, tokens};

#[derive(Clone)]
enum Msg {
    Saved,
}

fn main() {
    let boxed: Element<Msg> = Box::new()
        .background(tokens::BG_SURFACE)
        .child(Box::new().background(tokens::BG_CANVAS))
        .into();
    assert!(boxed.validate().is_ok());

    let text: Element<Msg> = Text::body("正文").into();
    assert!(text.validate().is_ok());

    let failed: Element<Msg> = Element::diagnostic("Button 标签不能为空（可访问名称来源）");
    let error: UiError = failed.validate().expect_err("诊断应校验失败");
    assert_eq!(error.message(), "Button 标签不能为空（可访问名称来源）");

    let constructed: UiError = UiError::new("可读诊断");
    assert_eq!(constructed.to_string(), "可读诊断");
}
