//! 基础分节：概览（矩阵页）、颜色角色浏览、排版与度量刻度。

use gelv_components::box_model::FillWeight;
use gelv_components::{
    Badge, Box, Button, Checkbox, ControlSize, CrossAxis, Grid, GridTrack, HStack, Icon,
    IconButton, IconSize, Image, ListRow, SizeRule, Surface, Switch, Text, TextTone, TextWrap,
    tokens,
};
use gelv_ui::Frame;

use super::{El, block, caption, page_column, row, row_tight, sample_image_source};
use crate::catalog::COLOR_ROLES;
use crate::state::{AppState, Msg};

/// 概览（矩阵页）：已合入组件的紧凑总览；四主题 × 四缩放矩阵只截这一页。
///
/// 控件全部为 Sm 档以便在 200% 缩放（有效视口 640×400dp）下也尽量完整呈现；内容若超出则由外层
/// `ScrollArea` 纵向滚动（滚动条 Hidden，避免截图受滚动条渐隐时机影响）。
pub(crate) fn overview(state: &AppState) -> El {
    let buttons = row(vec![
        Button::primary("保存")
            .size(ControlSize::Sm)
            .leading_icon(Icon::Check)
            .on_press(Msg::Button("保存"))
            .into(),
        Button::secondary("取消")
            .size(ControlSize::Sm)
            .on_press(Msg::Button("取消"))
            .into(),
        Button::quiet("更多")
            .size(ControlSize::Sm)
            .trailing_icon(Icon::ChevronDown)
            .on_press(Msg::Button("更多"))
            .into(),
        Button::danger("删除")
            .size(ControlSize::Sm)
            .on_press(Msg::Button("删除"))
            .into(),
        Button::primary("加载中")
            .size(ControlSize::Sm)
            .loading(true)
            .on_press(Msg::Button("加载中"))
            .into(),
    ]);
    let icon_buttons = row(vec![
        IconButton::primary(Icon::Plus, "添加")
            .size(ControlSize::Sm)
            .on_press(Msg::IconButton("添加"))
            .into(),
        IconButton::secondary(Icon::MoreHorizontal, "更多")
            .size(ControlSize::Sm)
            .on_press(Msg::IconButton("更多"))
            .into(),
        IconButton::quiet(Icon::Search, "搜索")
            .size(ControlSize::Sm)
            .on_press(Msg::IconButton("搜索"))
            .into(),
        IconButton::danger(Icon::Close, "关闭")
            .size(ControlSize::Sm)
            .on_press(Msg::IconButton("关闭"))
            .into(),
        IconButton::primary(Icon::Plus, "加载中")
            .size(ControlSize::Sm)
            .loading(true)
            .on_press(Msg::IconButton("加载中"))
            .into(),
    ]);
    let icons = row_tight(vec![
        Icon::new(Icon::Info).size(IconSize::Sm).into(),
        Icon::new(Icon::Info).size(IconSize::Md).into(),
        Icon::new(Icon::Info).size(IconSize::Lg).into(),
    ]);
    let badges = row(vec![
        Badge::neutral("中性").into(),
        Badge::accent("强调").dot(true).into(),
        Badge::success("成功").into(),
        Badge::warning("警告").dot(true).into(),
        Badge::danger("危险").into(),
        Text::body("正文 Body 示例").wrap(TextWrap::NoWrap).into(),
    ]);
    let fields = row(vec![
        Checkbox::new("已选")
            .checked(state.checked)
            .size(ControlSize::Sm)
            .on_change(Msg::Check)
            .into(),
        Switch::new("开关")
            .checked(state.switched)
            .size(ControlSize::Sm)
            .on_change(Msg::Switch)
            .into(),
        caption("长中文：格律组件陈列室用于验证排版与状态"),
    ]);
    let row_item: El = ListRow::new("收件箱 · 项目更新")
        .description("长中文描述：设计评审记录、附件与下周计划摘要")
        .meta("09:20")
        .leading(Icon::new(Icon::Info).size(IconSize::Sm))
        .trailing(
            IconButton::secondary(Icon::MoreHorizontal, "更多操作")
                .size(ControlSize::Sm)
                .on_press(Msg::IconButton("行内更多")),
        )
        .selected(state.row == 0)
        .fixed_height(tokens::SPACE_8)
        .on_press(Msg::ListRow(0))
        .into();
    let media_and_surfaces = row(vec![
        Image::new(sample_image_source(), "示例图片：格律渐变色块")
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_9))
            .into(),
        Surface::raised()
            .padding(tokens::SPACE_3)
            .child(caption("Surface raised"))
            .into(),
        Surface::flat()
            .padding(tokens::SPACE_3)
            .child(caption("Surface flat"))
            .into(),
    ]);
    page_column()
        .gap(tokens::SPACE_2)
        .child(buttons)
        .child(icon_buttons)
        .child(icons)
        .child(badges)
        .child(fields)
        .child(row_item)
        .child(gelv_components::Divider::horizontal().decorative(true))
        .child(media_and_surfaces)
        .into()
}

/// 颜色分节：42 个颜色角色的色块与 key（三列网格，当前 profile 的解析值）。
pub(crate) fn colors() -> El {
    let cells: Vec<El> = COLOR_ROLES
        .iter()
        .map(|(name, token)| {
            HStack::<Msg>::new()
                .align(CrossAxis::Center)
                .gap(tokens::SPACE_2)
                .child(
                    Box::new()
                        .width(SizeRule::fixed(tokens::ICON_MD))
                        .height(SizeRule::fixed(tokens::ICON_MD))
                        .radius(tokens::RADIUS_2)
                        .background(*token)
                        .border(tokens::BORDER_SUBTLE, tokens::BORDER_1),
                )
                .child(
                    Text::caption((*name).to_owned())
                        .tone(TextTone::Primary)
                        .wrap(TextWrap::NoWrap),
                )
                .into()
        })
        .collect();
    let grid = Grid::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .columns([
            GridTrack::fraction(1),
            GridTrack::fraction(1),
            GridTrack::fraction(1),
        ])
        .column_gap(tokens::SPACE_3)
        .row_gap(tokens::SPACE_1)
        .children(cells);
    page_column()
        .child(caption(
            "42 个颜色角色：key 与当前 profile 的解析色块（半透明角色按 Box 背景叠在画布上）；对比度由主题 prepare 自检与 tests/contrast.rs 核对。",
        ))
        .child(block("颜色角色 color.*（42）", vec![grid.into()]))
        .into()
}

/// 排版与度量刻度分节：7 个排版角色、长度类刻度（真实主题解析值）、其它 token 族与抬升等级。
pub(crate) fn typography(state: &AppState) -> El {
    let role_row = |label: &str, sample: El| -> El {
        HStack::<Msg>::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .align(CrossAxis::Center)
            .gap(tokens::SPACE_4)
            .child(
                Frame::<Msg>::row()
                    .width(SizeRule::fixed(tokens::SPACE_9))
                    .child(
                        Text::caption(label.to_owned())
                            .tone(TextTone::Muted)
                            .wrap(TextWrap::NoWrap),
                    ),
            )
            .child(sample)
            .into()
    };
    let roles = vec![
        role_row(
            "heading",
            Text::heading("格律 Typography 0123")
                .wrap(TextWrap::NoWrap)
                .into(),
        ),
        role_row(
            "title",
            Text::title("格律 Typography 0123")
                .wrap(TextWrap::NoWrap)
                .into(),
        ),
        role_row(
            "body",
            Text::body("格律 Typography 0123")
                .wrap(TextWrap::NoWrap)
                .into(),
        ),
        role_row(
            "bodystrong",
            Text::bodystrong("格律 Typography 0123")
                .wrap(TextWrap::NoWrap)
                .into(),
        ),
        role_row("label", Text::label("格律 Typography 0123").into()),
        role_row(
            "caption",
            Text::caption("格律 Typography 0123")
                .wrap(TextWrap::NoWrap)
                .into(),
        ),
        role_row(
            "code",
            Text::code("gelv::gallery(0123)")
                .wrap(TextWrap::NoWrap)
                .into(),
        ),
    ];
    let mut metrics: Vec<El> = state
        .token_notes
        .metric_lines
        .iter()
        .map(|line| caption(line.clone()))
        .collect();
    for line in [
        "透明度 opacity：opacity.0 … opacity.6（7 档）",
        "动效时长 duration：instant / fast / normal / slow / deliberate",
        "动效缓动 easing：standard / enter / exit / linear",
        "浮层层级 layer：base / popover / modal / toast",
        "字体角色 font：font.ui / font.mono / font.emoji",
    ] {
        metrics.push(caption(line));
    }
    metrics.push(caption(state.token_notes.contrast_line.clone()));
    let elevations = row(vec![
        Surface::flat()
            .padding(tokens::SPACE_3)
            .child(caption("elevation.flat"))
            .into(),
        Surface::raised()
            .padding(tokens::SPACE_3)
            .child(caption("elevation.raised"))
            .into(),
        Surface::overlay()
            .padding(tokens::SPACE_3)
            .child(caption("elevation.overlay"))
            .into(),
        Surface::modal()
            .padding(tokens::SPACE_3)
            .child(caption("elevation.modal"))
            .into(),
    ]);
    page_column()
        .child(block("排版角色 type.*（7）", roles))
        .child(block("度量刻度（真实主题解析值）", metrics))
        .child(block("抬升等级 elevation.*（4）", vec![elevations]))
        .into()
}
