// 批 3 公开组件调用形状（页面只依赖 gelv_components）：ListRow、Tabs/TabItem、ScrollArea/VirtualListState/
// SplitPane 重导出与 Element 槽位（leading/trailing + on_press 共存）。
use gelv_components::{
    ControlSize, Element, Icon, IconButton, ListRow, ScrollArea, ScrollAxis, ScrollBarVisibility,
    ScrollState, SizeRule, SplitDirection, SplitPane, SplitRatio, SplitState, Surface, TabItem, Tabs,
    Text, VirtualItemHeight, VirtualListState, box_model::FillWeight, tokens,
};

#[derive(Clone)]
enum Msg {
    Change(u8),
    Open(u32),
    More,
    Scroll,
    Resize,
    Reset,
}

fn main() {
    let tabs = Tabs::new(
        0_u8,
        [
            TabItem::new(0_u8, "邮件")
                .icon(Icon::Info)
                .panel(Text::body("列表")),
            TabItem::new(1_u8, "阅读").panel(Text::body("阅读")),
            TabItem::new(2_u8, "活动").disabled(true).panel(Text::body("活动")),
        ],
    )
    .label("工作区")
    .size(ControlSize::Md)
    .width(SizeRule::fill(FillWeight::ONE))
    .height(SizeRule::fixed(tokens::SPACE_10))
    .on_change(Msg::Change);
    let scroll = ScrollArea::new(ScrollState::new())
        .axis(ScrollAxis::Vertical)
        .scrollbar(ScrollBarVisibility::Auto)
        .on_scroll(Msg::Scroll)
        .height(SizeRule::fixed(tokens::SPACE_10))
        .child(
            ListRow::new("季度总结")
                .leading(Icon::new(Icon::Info))
                .description("摘要文本")
                .meta("10:30")
                .trailing(IconButton::new(Icon::MoreHorizontal, "更多操作").on_press(Msg::More))
                .selected(true)
                .fixed_height(tokens::SPACE_9)
                .on_press(Msg::Open(0)),
        );
    let view: Element<Msg> = Surface::flat()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(
            SplitPane::new(SplitDirection::Horizontal, SplitState::new(SplitRatio::HALF))
                .first(scroll)
                .second(tabs)
                .on_resize(Msg::Resize)
                .on_reset(Msg::Reset),
        )
        .into();
    assert!(view.validate().is_ok());
    let list: VirtualListState<u32> = VirtualListState::new();
    let _scroll: ScrollArea<Msg> =
        ScrollArea::new(list.scroll_state()).child(Text::body("虚拟列表共用滚动状态"));
    let _ = VirtualItemHeight::fixed(tokens::SPACE_9);
}
