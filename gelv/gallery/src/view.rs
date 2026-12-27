//! 陈列室根视图：页头 + 分节导航（Tabs：标签栏 + 选中面板）+ 可滚动内容面板。

use gelv_components::box_model::FillWeight;
use gelv_components::{
    ControlSize, CrossAxis, Element, HStack, ScrollArea, ScrollBarVisibility, SizeRule, Spacer,
    TabItem, Tabs, Text, TextTone, TextWrap, tokens,
};
use gelv_ui::Frame;

use crate::pages;
use crate::scene::{SectionId, profile_label, reduced_motion_label};
use crate::state::{AppState, Msg};

/// 页头最近事件的最大显示字符数（超出截断加省略号，保证页头单行不挤压标题）。
const HEADER_EVENT_CHARS: usize = 26;

/// 陈列室根视图（`ViewHost`/`ViewSession` 的 view 函数；纯函数，只读状态）。
///
/// 结构：根 `Frame` 列（画布背景、`space.5`/`space.4` 内边距、`space.3` 组间距）→ 页头行（标题 +
/// 主题/缩放/动态效果 + 最近事件）→ 导航 `Tabs`（10 个分节标签；`size = Sm`、宽高 Fill、横向 roving
/// 自动激活）→ 选中面板 = `ScrollArea`（纵向滚动、滚动条 Hidden、高 Fill）包住当前分节页面。
pub fn view(state: &AppState) -> Element<Msg> {
    let scene_caption = format!(
        "{} · 缩放 {}% · {}",
        profile_label(state.profile),
        state.scale.percent(),
        reduced_motion_label(state.reduced_motion)
    );
    let event = state.events.last().map_or_else(
        || "最近事件：无".to_owned(),
        |event| {
            let mut short: String = event.chars().take(HEADER_EVENT_CHARS).collect();
            if event.chars().count() > HEADER_EVENT_CHARS {
                short.push('…');
            }
            format!("最近事件：{short}")
        },
    );
    let header = HStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .align(CrossAxis::Center)
        .gap(tokens::SPACE_4)
        .child(Text::heading("格律 · 组件陈列室").wrap(TextWrap::NoWrap))
        .child(
            Text::caption(scene_caption)
                .tone(TextTone::Secondary)
                .wrap(TextWrap::NoWrap),
        )
        .child(Spacer::new())
        .child(
            Text::caption(event)
                .tone(TextTone::Muted)
                .wrap(TextWrap::NoWrap),
        );
    let tabs: Vec<TabItem<SectionId, Msg>> = SectionId::ALL
        .into_iter()
        .map(|section| {
            let panel: Element<Msg> = ScrollArea::<Msg>::new(state.scroll.clone())
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fill(FillWeight::ONE))
                .scrollbar(ScrollBarVisibility::Hidden)
                .child(pages::page(section, state))
                .into();
            TabItem::new(section, section.label()).panel(panel)
        })
        .collect();
    let nav: Element<Msg> = Tabs::new(state.section, tabs)
        .size(ControlSize::Sm)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .label("陈列室分节")
        .on_change(Msg::Show)
        .into();
    Frame::<Msg>::column()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .background(tokens::BG_CANVAS)
        .padding_x(tokens::SPACE_5)
        .padding_y(tokens::SPACE_4)
        .gap(tokens::SPACE_3)
        .child(header)
        .child(nav)
        .into()
}
