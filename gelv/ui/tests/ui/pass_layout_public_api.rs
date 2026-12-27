//! 布局原语与 AccessibleName 的公开调用形状（token/闭集/子元素/回调消息）；
//! 只构造、转换并调用 Element::validate()，不打开窗口、不挂载。

use gelv_ui::box_model::FillWeight;
use gelv_ui::{
    AccessibleName, Adaptive, Box, CrossAxis, Element, Grid, GridTrack, HStack, MainAxis, SizeRule,
    Spacer, SplitDirection, SplitPane, SplitRatio, SplitState, VStack, tokens,
};

#[derive(Clone)]
enum Msg {
    Resize,
    Reset,
}

fn main() {
    let hstack: Element<Msg> = HStack::new()
        .gap(tokens::SPACE_3)
        .justify(MainAxis::SpaceBetween)
        .align(CrossAxis::Baseline)
        .width(SizeRule::hug())
        .height(SizeRule::fill(FillWeight::ONE))
        .child(Box::new())
        .child(Spacer::new())
        .children([Box::new(), Box::new()])
        .into();
    assert!(hstack.validate().is_ok());

    let vstack: Element<Msg> = VStack::new()
        .gap(tokens::SPACE_2)
        .justify(MainAxis::Center)
        .align(CrossAxis::End)
        .width(SizeRule::fill(FillWeight::TWO))
        .height(SizeRule::hug())
        .child(Box::new())
        .child(Spacer::new())
        .into();
    assert!(vstack.validate().is_ok());

    let grid: Element<Msg> = Grid::new()
        .columns([
            GridTrack::fixed(tokens::SPACE_9),
            GridTrack::auto(),
            GridTrack::fraction(2),
        ])
        .column_gap(tokens::SPACE_2)
        .row_gap(tokens::SPACE_1)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::hug())
        .child(Box::new())
        .children([Box::new(), Box::new()])
        .into();
    assert!(grid.validate().is_ok());

    let adaptive: Element<Msg> = Adaptive::new()
        .compact(Box::new())
        .medium(Box::new())
        .expanded(Box::new())
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .into();
    assert!(adaptive.validate().is_ok());

    let name = AccessibleName::new("调整侧栏宽度").expect("非空名称");
    let split: Element<Msg> = SplitPane::new(
        SplitDirection::Horizontal,
        SplitState::new(SplitRatio::percent(30)),
    )
    .first(Box::new())
    .second(Box::new())
    .min_first(tokens::SPACE_7)
    .min_second(tokens::SPACE_7)
    .draggable(true)
    .divider_name(name)
    .width(SizeRule::fill(FillWeight::ONE))
    .height(SizeRule::fill(FillWeight::ONE))
    .on_resize(Msg::Resize)
    .on_reset(Msg::Reset)
    .into();
    assert!(split.validate().is_ok());

    let spacer: Element<()> = Spacer::new().into();
    assert!(spacer.validate().is_ok());
}
