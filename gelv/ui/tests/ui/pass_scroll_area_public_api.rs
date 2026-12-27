//! `ScrollArea<M>` 的公开调用形状（契约 §5.3）：默认真实构造、链式可调项、`on_scroll` 消息、
//! 内容槽（`Box`/`Text`/嵌套 `ScrollArea`）、`Into<Element<M>>`、缺内容静态诊断原文。
//! 不打开窗口、不挂载；只验证公开 API 的调用形状与类型封口。

use gelv_ui::box_model::FillWeight;
use gelv_ui::{
    Box, Element, ScrollArea, ScrollAxis, ScrollBarVisibility, ScrollState, SizeRule, Text, UiError,
    tokens,
};

#[derive(Clone)]
enum Msg {
    Scrolled,
}

fn main() {
    // 默认：Vertical / Auto / Fill(1)；只给内容。
    let state = ScrollState::new();
    let defaulted: Element<Msg> = ScrollArea::new(state.clone()).child(Box::new()).into();
    assert!(defaulted.validate().is_ok());

    // 链式可调项：轴、滚动条显隐、宽高规则（token/fill/hug）、on_scroll 与内容。
    let configured: Element<Msg> = ScrollArea::new(ScrollState::new())
        .axis(ScrollAxis::Both)
        .scrollbar(ScrollBarVisibility::Always)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .on_scroll(Msg::Scrolled)
        .child(Text::body("正文"))
        .into();
    assert!(configured.validate().is_ok());

    // 嵌套 ScrollArea 作为内容。
    let nested: Element<Msg> = ScrollArea::new(ScrollState::new())
        .axis(ScrollAxis::Horizontal)
        .scrollbar(ScrollBarVisibility::Hidden)
        .width(SizeRule::hug())
        .child(ScrollArea::new(ScrollState::new()).child(Box::new()))
        .into();
    assert!(nested.validate().is_ok());

    // 缺内容：静态诊断原文「ScrollArea 缺少内容」。
    let missing: Element<Msg> = ScrollArea::new(ScrollState::new()).into();
    let error: UiError = missing.validate().expect_err("缺少内容应校验失败");
    assert_eq!(error.message(), "ScrollArea 缺少内容");

    // 父层持有同一份 ScrollState：给尺寸后驱动滚动，偏移可读回。
    state.set_metrics(
        gelv_ui::geometry::Size::new(100.0, 50.0),
        gelv_ui::geometry::Size::new(100.0, 200.0),
    );
    state.scroll_to(gelv_ui::geometry::Point::new(0.0, 24.0));
    assert_eq!(state.offset().y, 24.0);
}
