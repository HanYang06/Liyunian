#![allow(clippy::float_cmp, clippy::doc_markdown)]
//! ScrollArea 原语公开形状测试（纯 CPU，不打开窗口、不依赖 GPUI / test-support 特性）：
//! 契约 §5.3 的构造器调用形状与链式组合、`From<ScrollArea<M>> for Element<M>`、缺内容静态诊断原文
//! 「ScrollArea 缺少内容」、内容槽接受 `Box`/`Text`/嵌套 `ScrollArea`、诊断前序传播与多个独立区域。
//! 默认值（`Vertical`/`Auto`/`Fill(1)`）与运行协议（布局/几何/输入/on_scroll/虚拟化）由 `scroll_wiring`
//! 单元测试覆盖（协议是 crate 私有）；编译期封口由 `tests/compile_fail.rs` 的 pass/fail 样例覆盖。

use std::rc::Rc;

use gelv_ui::box_model::FillWeight;
use gelv_ui::{
    Box, Element, ScrollArea, ScrollAxis, ScrollBarVisibility, ScrollState, SizeRule, Text, tokens,
};

/// 测试消息：`Clone`，但带 `Rc` 负载（不是 `Send`/`Sync`），用来证明 `M: Clone + 'static` 已足够。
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

#[test]
fn builder_defaults_chain_and_convert_into_element() {
    // 默认构造 + 只给内容：默认 Vertical / Auto / Fill(1) 的公开调用形状。
    let defaulted: Element<Msg> = ScrollArea::new(ScrollState::new()).child(Box::new()).into();
    assert!(defaulted.validate().is_ok());

    // 完整链式配置：轴、滚动条策略、宽高规则（token/fill/hug）、on_scroll 与内容槽。
    let state = ScrollState::new();
    let shared = state.clone();
    let message = Msg::new("已滚动");
    assert_eq!(message.payload.as_str(), "已滚动");
    let configured: Element<Msg> = ScrollArea::new(state.clone())
        .axis(ScrollAxis::Both)
        .scrollbar(ScrollBarVisibility::Always)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .on_scroll(message)
        .child(Text::body("内容"))
        .into();
    assert!(configured.validate().is_ok());
    // 句柄是共享的：构造 ScrollArea 后父层仍能驱动同一个 ScrollState（给尺寸后滚动到偏移）。
    state.set_metrics(
        gelv_ui::geometry::Size::new(100.0, 50.0),
        gelv_ui::geometry::Size::new(100.0, 200.0),
    );
    state.scroll_to(gelv_ui::geometry::Point::new(0.0, 12.0));
    assert_eq!(state.offset(), gelv_ui::geometry::Point::new(0.0, 12.0));
    assert_eq!(shared.offset(), state.offset());

    // 其余闭集选项：Hidden 滚动条、Hug 宽、固定高。
    let hidden: Element<Msg> = ScrollArea::new(ScrollState::new())
        .axis(ScrollAxis::Horizontal)
        .scrollbar(ScrollBarVisibility::Hidden)
        .width(SizeRule::hug())
        .height(SizeRule::fixed(tokens::SPACE_5))
        .child(Box::new())
        .into();
    assert!(hidden.validate().is_ok());
}

#[test]
fn missing_content_is_static_validation_error_with_contract_message() {
    // 内容槽必填：缺失时 validate 的第一条诊断原文是「ScrollArea 缺少内容」。
    let empty: Element<Msg> = ScrollArea::new(ScrollState::new()).into();
    let error = empty
        .validate()
        .expect_err("缺少内容的 ScrollArea 必须校验失败");
    assert_eq!(error.message(), "ScrollArea 缺少内容");
    assert_eq!(error.to_string(), "ScrollArea 缺少内容");
    // 纯函数：重复校验得到同一条诊断。
    assert_eq!(empty.validate().unwrap_err(), error);

    // 只设了 on_scroll/宽高、仍没有内容：同样是缺内容诊断。
    let still_empty: Element<Msg> = ScrollArea::new(ScrollState::new())
        .width(SizeRule::fixed(tokens::SPACE_10))
        .on_scroll(Msg::new("不应发出"))
        .into();
    assert_eq!(
        still_empty.validate().unwrap_err().message(),
        "ScrollArea 缺少内容"
    );
}

#[test]
fn content_slot_accepts_box_text_and_nested_scroll_area() {
    // Box 子内容（含嵌套 Box 子树）。
    let boxed: Element<Msg> = ScrollArea::new(ScrollState::new())
        .child(
            Box::new()
                .background(tokens::BG_SURFACE)
                .child(Box::new().background(tokens::BG_CANVAS)),
        )
        .into();
    assert!(boxed.validate().is_ok(), "Box 作为内容槽不应产生诊断");

    // Text 子内容（任意角色）。
    let text: Element<Msg> = ScrollArea::new(ScrollState::new())
        .child(Text::body("长中文内容"))
        .into();
    assert!(text.validate().is_ok());

    // 嵌套 ScrollArea：内层也有内容 → 整树合法；内层缺内容 → 诊断从内层冒上来。
    let nested_ok: Element<Msg> = ScrollArea::new(ScrollState::new())
        .axis(ScrollAxis::Vertical)
        .child(
            ScrollArea::new(ScrollState::new())
                .axis(ScrollAxis::Horizontal)
                .child(Box::new()),
        )
        .into();
    assert!(nested_ok.validate().is_ok());

    let nested_missing: Element<Msg> = ScrollArea::new(ScrollState::new())
        .child(ScrollArea::<Msg>::new(ScrollState::new()))
        .into();
    assert_eq!(
        nested_missing.validate().unwrap_err().message(),
        "ScrollArea 缺少内容",
        "外层有内容，但内层 ScrollArea 缺内容的诊断必须前序传播"
    );
}

#[test]
fn content_diagnostics_propagate_from_child_subtree() {
    // 子内容自带诊断：ScrollArea 本身无诊断，按前序返回子元素的第一条诊断。
    let child_diagnostic = "子内容诊断：文本不能为空";
    let with_child: Element<Msg> = ScrollArea::new(ScrollState::new())
        .child(Element::<Msg>::diagnostic(child_diagnostic))
        .into();
    assert_eq!(
        with_child.validate().unwrap_err().message(),
        child_diagnostic
    );

    // 子内容有内容且其内部还有诊断：仍返回子内容自身诊断（前序）。
    let deeper: Element<Msg> = ScrollArea::new(ScrollState::new())
        .child(
            ScrollArea::new(ScrollState::new()).child(Element::<Msg>::diagnostic("更深层的诊断")),
        )
        .into();
    assert_eq!(deeper.validate().unwrap_err().message(), "更深层的诊断");
}

#[test]
fn multiple_areas_are_independent_and_accept_any_message_type() {
    // 两个 ScrollArea 各自持有独立的 ScrollState；同一页面可并存、互不干扰。
    let first = ScrollState::new();
    let second = ScrollState::new();
    let a: Element<Msg> = ScrollArea::new(first.clone())
        .axis(ScrollAxis::Vertical)
        .child(Box::new())
        .into();
    let b: Element<Msg> = ScrollArea::new(second.clone())
        .axis(ScrollAxis::Horizontal)
        .child(Text::body("另一块"))
        .into();
    assert!(a.validate().is_ok());
    assert!(b.validate().is_ok());
    first.scroll_to(gelv_ui::geometry::Point::new(0.0, 30.0));
    assert_eq!(second.offset(), gelv_ui::geometry::Point::new(0.0, 0.0));

    // 任意消息类型（`()`、非 Send 的 Rc 负载、枚举）都能作为 ScrollArea 的 M。
    let unit: Element<()> = ScrollArea::new(ScrollState::new()).child(Box::new()).into();
    assert!(unit.validate().is_ok());
    let no_message: Element<u8> = ScrollArea::new(ScrollState::new())
        .child(Text::caption("无回调"))
        .into();
    assert!(no_message.validate().is_ok());
}
