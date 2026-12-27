//! 元素树基础测试（纯 CPU，不打开窗口、不依赖 GPUI / test-support 特性）：
//! `Element<M>` 的公开形状（validate/diagnostic）、`From<Box>`、`From<Text>`、非 Send 消息类型、
//! 可读错误与空诊断兜底；内部节点协议的前序校验与私有性由 element.rs 单元测试与 compile-fail 守卫覆盖。

use std::rc::Rc;

use gelv_ui::{Box, Element, Text, TextAlign, TextOverflow, TextTone, UiError, tokens};

/// 测试消息：`Clone`，但带 `Rc` 负载（不是 `Send`/`Sync`）、不是 `Copy`、没有 `Debug`；
/// 用来证明 `Element<M>` 只要求 `M: Clone + 'static`，页面消息不需要 `Send`/`Sync`/`Copy`/`Debug`。
#[derive(Clone)]
struct Msg {
    payload: Rc<String>,
}

impl Msg {
    fn new(text: &str) -> Self {
        Self {
            payload: Rc::new(text.to_owned()),
        }
    }
}

/// 嵌套 Box 子树：根盒 → 子盒 → 孙盒，全部无消息、无诊断。
fn nested_box() -> Box {
    Box::new().background(tokens::BG_SURFACE).child(
        Box::new()
            .padding(tokens::SPACE_4)
            .background(tokens::BG_CANVAS)
            .child(Box::new().background(tokens::BG_RAISED)),
    )
}

#[test]
fn box_and_text_convert_for_any_message_type_and_validate() {
    // From<Box>：任意 M（这里用带 Rc 负载的消息类型、() 与 u8 各验证一次）。
    let boxed: Element<Msg> = nested_box().into();
    assert!(boxed.validate().is_ok(), "嵌套 Box 子树不应产生诊断");
    assert!(boxed.validate().is_ok(), "validate 是纯函数，可重复调用");

    let unit_box: Element<()> = Box::new().into();
    assert!(unit_box.validate().is_ok(), "空 Box 是合法的无消息子树");
    let byte_box: Element<u8> = Box::new().background(tokens::BG_CANVAS).into();
    assert!(byte_box.validate().is_ok());

    // From<Text>：任意 M；角色/tone/对齐/行数/溢出都随 Text 保留（保留事实由 element.rs 单元测试用
    // 内部 as_text() 逐字段核对，这里验证公开转换与校验路径）。
    let body: Element<Msg> = Text::body("这是一段长中文正文，用来验证 Text → Element<M> 的转换。")
        .tone(TextTone::Secondary)
        .align(TextAlign::Start)
        .max_lines(3)
        .overflow(TextOverflow::Ellipsis)
        .into();
    assert!(body.validate().is_ok(), "Text 不应产生诊断");
    let heading: Element<()> = Text::heading("收件箱").into();
    assert!(heading.validate().is_ok());
    let empty_text: Element<u8> = Text::caption("").into();
    assert!(empty_text.validate().is_ok(), "空字符串 Text 本身不是诊断");
}

#[test]
fn element_accepts_non_copy_non_send_message_types() {
    // Msg 持有 Rc：!Send/!Sync/!Copy/无 Debug；Element<Msg> 仍可构造、移动与校验。
    let message = Msg::new("保存后回到列表");
    let element: Element<Msg> = Element::diagnostic("这张卡片不能为空");
    let moved = element;
    let error = moved.validate().expect_err("诊断应返回错误");
    assert_eq!(error.message(), "这张卡片不能为空");
    assert_eq!(message.payload.as_str(), "保存后回到列表");
}

#[test]
fn diagnostic_returns_readable_ui_error() {
    let message = "Button 标签不能为空（可访问名称来源）；无文字按钮请用 IconButton";
    let element: Element<Msg> = Element::diagnostic(message);
    let error = element.validate().expect_err("诊断元素必须校验失败");
    assert_eq!(error.message(), message);
    assert_eq!(error.to_string(), message);
    assert_eq!(format!("{error}"), message);
    assert!(std::error::Error::source(&error).is_none());
    assert!(!error.message().trim().is_empty());

    // 同一诊断元素重复校验得到同一可读消息（纯函数、不消耗状态）。
    let again = element.validate().expect_err("重复校验仍失败");
    assert_eq!(again, error);
    assert_eq!(again.message(), message);

    // 非空消息原样保留（含换行与全角标点）。
    let multiline = "Dialog 标题不能为空（可访问名称来源）\n请传入标题文本";
    let error = Element::<()>::diagnostic(multiline)
        .validate()
        .expect_err("多行消息");
    assert_eq!(error.message(), multiline);
}

#[test]
fn empty_or_whitespace_diagnostic_message_still_fails_with_readable_fallback() {
    // 空消息仍算一条诊断：validate 不能静默通过，也不能返回空字符串错误。
    for message in ["", " ", "   ", "\t\n", " \t \n "] {
        let element: Element<()> = Element::diagnostic(message);
        let error = element
            .validate()
            .expect_err("空/纯空白诊断消息仍应校验失败");
        assert_eq!(
            error.message(),
            "元素校验失败：诊断消息为空",
            "输入 {message:?}"
        );
        assert!(!error.message().is_empty());
        assert!(error.message().contains("诊断消息为空"));
        assert_eq!(error.to_string(), error.message());
    }
}

#[test]
fn ui_error_new_is_public_and_keeps_message_display_and_error_behavior() {
    let from_str = UiError::new("元素校验失败：示例");
    assert_eq!(from_str.message(), "元素校验失败：示例");
    assert_eq!(from_str.to_string(), "元素校验失败：示例");
    assert_eq!(from_str.clone(), from_str, "UiError 保持 Clone/PartialEq");

    let from_string = UiError::new(String::from("组件静态校验失败"));
    assert_eq!(from_string.message(), "组件静态校验失败");

    // 公开构造的 UiError 可作为 std::error::Error trait object 使用。
    let boxed: std::boxed::Box<dyn std::error::Error> = std::boxed::Box::new(from_string);
    assert_eq!(boxed.to_string(), "组件静态校验失败");
    assert!(boxed.source().is_none());
}

#[test]
fn newly_constructed_elements_do_not_share_or_retain_window_state() {
    // 两个独立的 Box 元素都合法，校验不依赖窗口/主题/运行时；把其中一个移走后另一个仍可校验。
    let first: Element<Msg> = Box::new().into();
    let second: Element<Msg> = Box::new().child(Box::new()).into();
    let moved_first = first;
    assert!(moved_first.validate().is_ok());
    assert!(second.validate().is_ok());
}
