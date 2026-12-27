//! 组件分节：操作（Button/IconButton）、展示（Text/Icon/Badge/Divider/Surface）与输入
//! （TextField/TextArea 文本输入 + Checkbox/Switch/RadioGroup 字段框架；Select 因运行时浮层内容
//! 限制未挂载，见待补分节）。

use gelv_components::box_model::FillWeight;
use gelv_components::{
    Badge, Button, Checkbox, ControlSize, CrossAxis, Divider, Grid, GridTrack, HStack, Icon,
    IconButton, IconName, IconSize, RadioGroup, RadioGroupDirection, RadioOption, Select,
    SelectOption, SizeRule, Surface, Switch, Text, TextAlign, TextArea, TextAreaHeight, TextField,
    TextOverflow, TextTone, TextWrap, VStack, tokens,
};
use gelv_ui::Frame;

use super::{El, block, caption, caption_lines, page_column, row, row_tight};
use crate::state::{AppState, Msg};

/// 变体名小标签（固定宽 `space.9` = 64dp，便于多行对齐）。
fn variant_name(text: &str) -> El {
    Frame::<Msg>::row()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .child(
            Text::caption(text.to_owned())
                .tone(TextTone::Muted)
                .wrap(TextWrap::NoWrap),
        )
        .into()
}

/// 一行三档尺寸的按钮。
fn sized_buttons(
    title: &str,
    label: &'static str,
    make: impl Fn(&'static str, ControlSize, Msg) -> Button<Msg>,
    events: [&'static str; 3],
) -> El {
    row(vec![
        variant_name(title),
        make(label, ControlSize::Sm, Msg::Button(events[0])).into(),
        make(label, ControlSize::Md, Msg::Button(events[1])).into(),
        make(label, ControlSize::Lg, Msg::Button(events[2])).into(),
    ])
}

/// 一行三档尺寸的图标按钮。
fn sized_icon_buttons(
    title: &str,
    icon: IconName,
    make: impl Fn(IconName, ControlSize, Msg) -> IconButton<Msg>,
    events: [&'static str; 3],
) -> El {
    row(vec![
        variant_name(title),
        make(icon, ControlSize::Sm, Msg::IconButton(events[0])).into(),
        make(icon, ControlSize::Md, Msg::IconButton(events[1])).into(),
        make(icon, ControlSize::Lg, Msg::IconButton(events[2])).into(),
    ])
}

/// 操作分节：Button 与 IconButton 的变体 × 尺寸 × 状态 × 槽位。
pub(crate) fn actions() -> El {
    let button_rows = vec![
        sized_buttons(
            "primary 主要",
            "主要按钮",
            |label, size, msg| Button::primary(label).size(size).on_press(msg),
            ["primary-sm", "primary-md", "primary-lg"],
        ),
        sized_buttons(
            "secondary 次要",
            "次要按钮",
            |label, size, msg| Button::secondary(label).size(size).on_press(msg),
            ["secondary-sm", "secondary-md", "secondary-lg"],
        ),
        sized_buttons(
            "quiet 轻量",
            "轻量按钮",
            |label, size, msg| Button::quiet(label).size(size).on_press(msg),
            ["quiet-sm", "quiet-md", "quiet-lg"],
        ),
        sized_buttons(
            "danger 危险",
            "危险按钮",
            |label, size, msg| Button::danger(label).size(size).on_press(msg),
            ["danger-sm", "danger-md", "danger-lg"],
        ),
    ];
    let state_rows = vec![
        row(vec![
            variant_name("槽位与状态"),
            Button::primary("保存并继续")
                .size(ControlSize::Lg)
                .leading_icon(Icon::Check)
                .on_press(Msg::Button("槽位-前置图标"))
                .into(),
            Button::secondary("展开更多")
                .size(ControlSize::Lg)
                .trailing_icon(Icon::ChevronDown)
                .on_press(Msg::Button("槽位-后置图标"))
                .into(),
            Button::quiet("加载中")
                .size(ControlSize::Lg)
                .loading(true)
                .on_press(Msg::Button("加载中"))
                .into(),
            Button::danger("删除")
                .size(ControlSize::Lg)
                .disabled(true)
                .on_press(Msg::Button("禁用"))
                .into(),
        ]),
        row(vec![
            variant_name("禁用与加载"),
            Button::primary("已禁用")
                .size(ControlSize::Md)
                .disabled(true)
                .on_press(Msg::Button("已禁用"))
                .into(),
            Button::primary("提交中")
                .size(ControlSize::Md)
                .loading(true)
                .on_press(Msg::Button("提交中"))
                .into(),
            Button::secondary("搜索")
                .size(ControlSize::Md)
                .leading_icon(Icon::Search)
                .on_press(Msg::Button("搜索"))
                .into(),
            Button::quiet("静音")
                .size(ControlSize::Md)
                .disabled(true)
                .on_press(Msg::Button("静音"))
                .into(),
        ]),
    ];
    let icon_button_rows = vec![
        sized_icon_buttons(
            "primary 主要",
            Icon::Plus,
            |icon, size, msg| {
                IconButton::primary(icon, "添加（primary）")
                    .size(size)
                    .on_press(msg)
            },
            ["ib-primary-sm", "ib-primary-md", "ib-primary-lg"],
        ),
        sized_icon_buttons(
            "secondary 次要",
            Icon::MoreHorizontal,
            |icon, size, msg| {
                IconButton::secondary(icon, "更多（secondary）")
                    .size(size)
                    .on_press(msg)
            },
            ["ib-secondary-sm", "ib-secondary-md", "ib-secondary-lg"],
        ),
        sized_icon_buttons(
            "quiet 轻量",
            Icon::Search,
            |icon, size, msg| {
                IconButton::quiet(icon, "搜索（quiet）")
                    .size(size)
                    .on_press(msg)
            },
            ["ib-quiet-sm", "ib-quiet-md", "ib-quiet-lg"],
        ),
        sized_icon_buttons(
            "danger 危险",
            Icon::Close,
            |icon, size, msg| {
                IconButton::danger(icon, "关闭（danger）")
                    .size(size)
                    .on_press(msg)
            },
            ["ib-danger-sm", "ib-danger-md", "ib-danger-lg"],
        ),
        row(vec![
            variant_name("图标按钮状态"),
            IconButton::primary(Icon::ChevronDown, "更多（加载中）")
                .size(ControlSize::Md)
                .loading(true)
                .on_press(Msg::IconButton("ib-loading"))
                .into(),
            IconButton::secondary(Icon::Search, "搜索（禁用）")
                .size(ControlSize::Md)
                .disabled(true)
                .on_press(Msg::IconButton("ib-disabled"))
                .into(),
            IconButton::quiet(Icon::Info, "说明（工具提示）")
                .size(ControlSize::Md)
                .tooltip("提示文本：Tooltip 组件属批 4")
                .on_press(Msg::IconButton("ib-tooltip"))
                .into(),
            IconButton::danger(Icon::Close, "删除（禁用）")
                .size(ControlSize::Md)
                .disabled(true)
                .on_press(Msg::IconButton("ib-danger-disabled"))
                .into(),
        ]),
    ];
    page_column()
        .child(block("按钮 Button · 变体 × 尺寸", button_rows))
        .child(block("按钮 Button · 状态与槽位", state_rows))
        .child(block(
            "图标按钮 IconButton · 变体 × 尺寸与状态",
            icon_button_rows,
        ))
        .child(caption(
            "键盘：Tab 聚焦控件、Enter 激活；disabled/loading 不激活；焦点环由运行时窗口级绘制。点击/回车后页头显示最近事件。",
        ))
        .into()
}

/// 一个文字 tone 的展示单元：tone 名 + 示例文字。
fn tone_cell(name: &str, sample: El) -> El {
    row_tight(vec![
        Frame::<Msg>::row()
            .width(SizeRule::fixed(tokens::SPACE_8))
            .child(
                Text::caption(name.to_owned())
                    .tone(TextTone::Muted)
                    .wrap(TextWrap::NoWrap),
            )
            .into(),
        sample,
    ])
}

/// 展示分节：Text（tone/换行/对齐/省略）、14 图标 × 3 档 × tone、Badge、Divider、Surface。
pub(crate) fn display() -> El {
    let tone_samples: Vec<(&str, El)> = vec![
        (
            "Primary",
            Text::body("正文 tone 示例")
                .tone(TextTone::Primary)
                .wrap(TextWrap::NoWrap)
                .into(),
        ),
        (
            "Secondary",
            Text::body("正文 tone 示例")
                .tone(TextTone::Secondary)
                .into(),
        ),
        (
            "Muted",
            Text::body("正文 tone 示例")
                .tone(TextTone::Muted)
                .wrap(TextWrap::NoWrap)
                .into(),
        ),
        (
            "Disabled",
            Text::body("正文 tone 示例")
                .tone(TextTone::Disabled)
                .wrap(TextWrap::NoWrap)
                .into(),
        ),
        (
            "Danger",
            Text::body("正文 tone 示例")
                .tone(TextTone::Danger)
                .wrap(TextWrap::NoWrap)
                .into(),
        ),
        (
            "OnAccent",
            Frame::<Msg>::row()
                .background(tokens::ACCENT_DEFAULT)
                .padding_x(tokens::SPACE_2)
                .radius(tokens::RADIUS_2)
                .child(
                    Text::body("OnAccent 反白")
                        .tone(TextTone::OnAccent)
                        .wrap(TextWrap::NoWrap),
                )
                .into(),
        ),
        (
            "Inverse",
            Frame::<Msg>::row()
                .background(tokens::TEXT_PRIMARY)
                .padding_x(tokens::SPACE_2)
                .radius(tokens::RADIUS_2)
                .child(
                    Text::body("Inverse 反白")
                        .tone(TextTone::Inverse)
                        .wrap(TextWrap::NoWrap),
                )
                .into(),
        ),
    ];
    let tone_cells: Vec<El> = tone_samples
        .into_iter()
        .map(|(name, sample)| tone_cell(name, sample))
        .collect();
    let tone_grid = Grid::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .columns([GridTrack::fraction(1), GridTrack::fraction(1)])
        .column_gap(tokens::SPACE_4)
        .row_gap(tokens::SPACE_2)
        .children(tone_cells);
    let wrap_row = HStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .align(CrossAxis::Start)
        .gap(tokens::SPACE_4)
        .child(wrap_note(
            "换行 Word",
            Text::caption("长中文与英文 URL：格律的段落会在有限宽度内按词换行，https://example.com/very/long/url 同样处理。")
                .tone(TextTone::Secondary)
                .wrap(TextWrap::Word),
        ))
        .child(wrap_note(
            "省略 Ellipsis",
            Text::caption("不换行的长文本按省略号截断显示，保持一行高度")
                .tone(TextTone::Secondary)
                .wrap(TextWrap::NoWrap)
                .overflow(TextOverflow::Ellipsis),
        ))
        .child(wrap_note(
            "居中 Center",
            Text::caption("居中对齐示例")
                .tone(TextTone::Secondary)
                .align(TextAlign::Center),
        ));
    let icon_rows: Vec<El> = IconSize::ALL
        .into_iter()
        .map(|size| {
            HStack::<Msg>::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .align(CrossAxis::Center)
                .gap(tokens::SPACE_2)
                .child(
                    Frame::<Msg>::row()
                        .width(SizeRule::fixed(tokens::SPACE_7))
                        .child(
                            Text::caption(format!("{size:?}"))
                                .tone(TextTone::Muted)
                                .wrap(TextWrap::NoWrap),
                        ),
                )
                .children(IconName::ALL.into_iter().map(|icon| {
                    let element: El = Icon::new(icon).size(size).into();
                    element
                }))
                .into()
        })
        .collect();
    let icon_tones: Vec<El> = [
        ("Primary", TextTone::Primary),
        ("Secondary", TextTone::Secondary),
        ("Muted", TextTone::Muted),
        ("Disabled", TextTone::Disabled),
        ("Danger", TextTone::Danger),
        ("OnAccent", TextTone::OnAccent),
        ("Inverse", TextTone::Inverse),
    ]
    .into_iter()
    .map(|(name, tone)| {
        row_tight(vec![
            Icon::new(Icon::Check).size(IconSize::Md).tone(tone).into(),
            Text::caption(name.to_owned())
                .tone(TextTone::Muted)
                .wrap(TextWrap::NoWrap)
                .into(),
        ])
    })
    .collect();
    let icon_tone_grid = Grid::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .columns([
            GridTrack::fraction(1),
            GridTrack::fraction(1),
            GridTrack::fraction(1),
            GridTrack::fraction(1),
        ])
        .column_gap(tokens::SPACE_3)
        .row_gap(tokens::SPACE_2)
        .children(icon_tones);
    let badges_plain = row(vec![
        Badge::neutral("中性").into(),
        Badge::accent("强调").into(),
        Badge::success("成功").into(),
        Badge::warning("警告").into(),
        Badge::danger("危险").into(),
    ]);
    let badges_dot = row(vec![
        Badge::neutral("中性").dot(true).into(),
        Badge::accent("强调").dot(true).into(),
        Badge::success("成功").dot(true).into(),
        Badge::warning("警告").dot(true).into(),
        Badge::danger("危险").dot(true).into(),
    ]);
    let divider_rows = vec![
        Divider::horizontal().decorative(true).into(),
        Divider::horizontal()
            .inset(tokens::SPACE_5)
            .decorative(true)
            .into(),
        Frame::<Msg>::row()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fixed(tokens::SPACE_6))
            .align(CrossAxis::Center)
            .gap(tokens::SPACE_3)
            .child(caption("垂直分隔"))
            .child(Divider::vertical().decorative(true))
            .child(caption("两侧内容"))
            .into(),
    ];
    let surfaces = row(vec![
        Surface::flat()
            .padding(tokens::SPACE_3)
            .child(caption("flat 表面"))
            .into(),
        Surface::raised()
            .padding(tokens::SPACE_3)
            .child(caption("raised 表面"))
            .into(),
        Surface::overlay()
            .padding(tokens::SPACE_3)
            .child(caption("overlay 表面"))
            .into(),
        Surface::modal()
            .padding(tokens::SPACE_3)
            .child(caption("modal 表面"))
            .into(),
    ]);
    let mut text_block_children = vec![tone_grid.into(), wrap_row.into()];
    text_block_children.shrink_to_fit();
    let mut icon_block_children = icon_rows;
    icon_block_children.push(icon_tone_grid.into());
    let mut surface_children = divider_rows;
    surface_children.push(badges_plain);
    surface_children.push(badges_dot);
    surface_children.push(surfaces);
    page_column()
        .child(block(
            "文字 Text · tone / 换行 / 对齐 / 省略",
            text_block_children,
        ))
        .child(block(
            "图标 Icon · 14 个 × 3 档（Sm/Md/Lg）× tone",
            icon_block_children,
        ))
        .child(block("Badge · Divider · Surface", surface_children))
        .into()
}

/// 固定宽 96dp 的换行/省略/对齐演示单元：上方说明 + 下方文字。
fn wrap_note(label: &str, body: Text) -> El {
    VStack::<Msg>::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .gap(tokens::SPACE_1)
        .child(
            Text::caption(label.to_owned())
                .tone(TextTone::Muted)
                .wrap(TextWrap::NoWrap),
        )
        .child(body)
        .into()
}

/// 输入分节：TextField/TextArea 文本输入 + Checkbox/Switch/RadioGroup 字段框架。
pub(crate) fn inputs(state: &AppState) -> El {
    let fields: Vec<El> = vec![
        TextField::new("收件人", state.field_to.clone())
            .description("多个地址用逗号分隔")
            .placeholder("name@example.com")
            .required(true)
            .leading_icon(IconName::Search)
            .clearable(true)
            .size(ControlSize::Md)
            .on_change(Msg::TextFieldChange)
            .on_submit(Msg::TextFieldSubmit)
            .into(),
        TextField::new("主题", state.field_subject.clone())
            .description("空值时显示 placeholder")
            .error(Some("请输入主题".to_owned()))
            .placeholder("请输入主题")
            .required(true)
            .size(ControlSize::Sm)
            .on_change(Msg::TextFieldChange)
            .into(),
        TextArea::new("正文", state.field_body.clone())
            .description("多行文本：Enter 换行，主修饰键+Enter 提交")
            .placeholder("写点什么")
            .height(TextAreaHeight::rows(4))
            .size(ControlSize::Md)
            .on_change(Msg::TextAreaChange)
            .into(),
        caption(
            "TextField / TextArea：点击标签或控件聚焦后键入/退格/粘贴；清除按钮在非空时显示并触发 on_change；错误态见「主题」。",
        ),
    ];
    let checkbox_rows = vec![
        row(vec![
            variant_name("状态"),
            Checkbox::new("未选/已选")
                .checked(state.checked)
                .on_change(Msg::Check)
                .into(),
            Checkbox::new("混合").indeterminate(true).into(),
            Checkbox::new("禁用").disabled(true).into(),
            Checkbox::new("无效").invalid(true).into(),
        ]),
        row(vec![
            variant_name("尺寸"),
            Checkbox::new("小")
                .size(ControlSize::Sm)
                .checked(true)
                .into(),
            Checkbox::new("中")
                .size(ControlSize::Md)
                .checked(true)
                .into(),
            Checkbox::new("大")
                .size(ControlSize::Lg)
                .checked(true)
                .into(),
        ]),
    ];
    let switch_rows = vec![
        row(vec![
            variant_name("状态"),
            Switch::new("通知")
                .checked(state.switched)
                .on_change(Msg::Switch)
                .into(),
            Switch::new("开启").checked(true).into(),
            Switch::new("禁用").disabled(true).into(),
            Switch::new("无效").invalid(true).into(),
        ]),
        row(vec![
            variant_name("尺寸"),
            Switch::new("小").size(ControlSize::Sm).checked(true).into(),
            Switch::new("中").size(ControlSize::Md).checked(true).into(),
            Switch::new("大").size(ControlSize::Lg).checked(true).into(),
        ]),
    ];
    let radio_vertical: El = RadioGroup::<u8, Msg>::new(
        "摘要频率",
        Some(state.radio_freq),
        [
            RadioOption::new(0_u8, "每天"),
            RadioOption::new(1_u8, "每周"),
            RadioOption::new(2_u8, "仅重要"),
        ],
    )
    .description("选择接收摘要的频率（示例数据，非业务字段）")
    .error(Some("请选择摘要频率".to_owned()))
    .required(true)
    .size(ControlSize::Sm)
    .direction(RadioGroupDirection::Vertical)
    .on_change(Msg::RadioFreq)
    .into();
    let radio_horizontal: El = RadioGroup::<u8, Msg>::new(
        "视图密度",
        Some(state.radio_density),
        [
            RadioOption::new(0_u8, "舒适"),
            RadioOption::new(1_u8, "紧凑"),
            RadioOption::new(2_u8, "自定义").disabled(true),
        ],
    )
    .description("横向方向：指示器 + 文案；禁用项跳过焦点与激活")
    .size(ControlSize::Sm)
    .direction(RadioGroupDirection::Horizontal)
    .on_change(Msg::RadioDensity)
    .into();
    let radio_children: Vec<El> = vec![
        radio_vertical,
        radio_horizontal,
        caption(
            "上行「摘要频率」为错误态（error → invalid + error_message 关联、live 公告）；下行「视图密度」为常规说明态。",
        ),
    ];
    let select: Vec<El> = vec![
        Select::<u8, Msg>::new(
            "汇总周期",
            Some(state.select_value),
            [
                SelectOption::new(0_u8, "每天"),
                SelectOption::new(1_u8, "每周"),
                SelectOption::new(2_u8, "每月"),
            ],
        )
        .description("父层持有当前值与打开态；关闭请求经 on_open_change(false) 写回。")
        .required(true)
        .size(ControlSize::Md)
        .open(state.select_open)
        .on_change(Msg::SelectChange)
        .on_open_change(Msg::SelectOpen)
        .into(),
        caption(
            "Select：点击触发器或聚焦后 Enter/Space 打开浮层 Listbox（↑↓/Home/End 移动活动项、Enter 提交、Esc/外部点击关闭、typeahead 定位）；选中后页面把 open 置 false。",
        ),
    ];
    page_column()
        .child(
            VStack::<Msg>::new()
                .gap(tokens::SPACE_1)
                .children(caption_lines(&[
                    "字段框架：TextField / TextArea（文本输入运行时已接入）、Select 与 Checkbox / Switch / RadioGroup。",
                    "标签、说明、必填标记、错误文案与 invalid 状态经各自组件展示；输入状态由共享 TextInputState 句柄持有。",
                ])),
        )
        .child(block("TextField / TextArea · 文本输入（字段框架 + 文本运行时）", fields))
        .child(block("Select · 单选下拉（批 4b，浮层内容 Listbox）", select))
        .child(block("Checkbox · 状态与尺寸", checkbox_rows))
        .child(block("Switch · 状态与尺寸", switch_rows))
        .child(block("RadioGroup · 方向 / 错误 / 说明 / 必填", radio_children))
        .into()
}
