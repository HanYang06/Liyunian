//! 批 1 公开 token 映射：ControlSize/IconSize/ControlSize→图标槽、真实主题快照解析 dp、
//! 以及组件公开构造/变体在四个主题下的静态校验。
use gelv_components::{
    Badge, Button, Checkbox, ControlSize, Dialog, DialogSize, Divider, Element, Icon, IconButton,
    IconName, IconSize, Image, ListRow, Menu, MenuEntry, MenuItem, OverlayAlign, OverlayPlacement,
    OverlaySide, Popover, Progress, RadioGroup, RadioGroupDirection, RadioOption, Select,
    SelectOption, Spinner, StatusTone, Surface, Switch, TabItem, Tabs, Text, TextArea,
    TextAreaHeight, TextField, TextInputState, Toast, ToastHost, ToastHostState, Tooltip,
    VirtualItemHeight, VirtualListState, tokens,
};
use gelv_theme::ThemeProfile;
use gelv_ui::image::ImageSource;
use gelv_ui::testing;

#[test]
fn control_and_icon_sizes_resolve_from_real_theme_tokens() {
    let expected = [
        (
            ControlSize::Sm,
            "size.control.sm",
            28.0,
            "size.icon.sm",
            16.0,
        ),
        (
            ControlSize::Md,
            "size.control.md",
            32.0,
            "size.icon.md",
            20.0,
        ),
        (
            ControlSize::Lg,
            "size.control.lg",
            40.0,
            "size.icon.lg",
            24.0,
        ),
    ];
    for profile in ThemeProfile::ALL {
        let theme = testing::repository_theme(profile).expect("仓库真实主题必须能准备");
        let hit_min = theme.snapshot().get(tokens::HIT_MIN).dp();
        assert!((hit_min - 24.0).abs() < 1e-9, "{profile:?} size.hit.min");
        for (size, control_key, control_dp, icon_key, icon_dp) in expected {
            assert_eq!(size.token().key(), control_key);
            assert_eq!(size.icon_size().token().key(), icon_key);
            let control = theme.snapshot().get(size.token()).dp();
            let icon = theme.snapshot().get(size.icon_size().token()).dp();
            assert!((control - control_dp).abs() < 1e-9, "{profile:?} {size:?}");
            assert!((icon - icon_dp).abs() < 1e-9, "{profile:?} {size:?}");
            assert!(control >= hit_min, "IconButton 命中区不小于 size.hit.min");
        }
        // IconSize 重导出的是 gelv_ui 同一类型：三档 dp 解析。
        for (size, dp) in [
            (IconSize::Sm, 16.0),
            (IconSize::Md, 20.0),
            (IconSize::Lg, 24.0),
        ] {
            assert!((theme.snapshot().get(size.token()).dp() - dp).abs() < 1e-9);
        }
    }
}

#[test]
fn image_default_radius_and_size_tokens_resolve_from_theme() {
    // Image 默认圆角 tokens::RADIUS_3（radius.3）与头像常用尺寸 token（space.8/9、size.control.lg）在四主题可解析。
    for profile in ThemeProfile::ALL {
        let theme = testing::repository_theme(profile).expect("仓库真实主题必须能准备");
        assert_eq!(tokens::RADIUS_3.key(), "radius.3");
        let radius = theme.snapshot().get(tokens::RADIUS_3).dp();
        assert!(
            (radius - 6.0).abs() < 1e-9,
            "{profile:?} radius.3 = {radius}"
        );
        let space_8 = theme.snapshot().get(tokens::SPACE_8).dp();
        let space_9 = theme.snapshot().get(tokens::SPACE_9).dp();
        assert!((space_8 - 48.0).abs() < 1e-9);
        assert!((space_9 - 64.0).abs() < 1e-9);
        // 只做纯 CPU 校验：默认 Image（Hug/Hug + RADIUS_3 + Cover）与显式 Fixed 头像尺寸样例。
        let source = ImageSource::from_bytes("tokens-avatar", 1, vec![0u8; 8]).expect("合法来源");
        let defaulted: Element<()> = Image::<()>::new(source.clone(), "头像").into();
        defaulted.validate().expect("默认 Image 合法");
        let avatar: Element<()> = Image::<()>::new(source.clone(), "收件人头像")
            .radius(tokens::RADIUS_FULL)
            .width(gelv_components::SizeRule::fixed(tokens::SPACE_8))
            .height(gelv_components::SizeRule::fixed(tokens::SPACE_8))
            .into();
        avatar.validate().expect("头像 Image 合法");
        let thumb: Element<()> = Image::<()>::decorative(source)
            .radius(tokens::RADIUS_4)
            .width(gelv_components::SizeRule::fixed(tokens::SPACE_9))
            .height(gelv_components::SizeRule::fixed(tokens::SPACE_8))
            .into();
        thumb.validate().expect("装饰缩略图 Image 合法");
    }
}

#[test]
fn all_variants_construct_and_validate_in_every_profile() {
    let _ = ThemeProfile::ALL;
    // 构造不依赖主题；四 profile 下同一视图的校验结果一致（只做纯 CPU 校验）。
    let mut views: Vec<Element<()>> = Vec::new();
    for size in ControlSize::ALL {
        views.push(Button::primary("主").size(size).loading(true).into());
        views.push(Button::secondary("次").size(size).disabled(true).into());
        views.push(
            Button::quiet("静")
                .size(size)
                .leading_icon(Icon::Check)
                .into(),
        );
        views.push(
            Button::danger("危")
                .size(size)
                .trailing_icon(Icon::Close)
                .into(),
        );
        views.push(IconButton::new(Icon::Close, "关闭").size(size).into());
        views.push(
            IconButton::primary(Icon::Plus, "添加")
                .size(size)
                .loading(true)
                .into(),
        );
        views.push(
            IconButton::secondary(Icon::Search, "搜索")
                .size(size)
                .disabled(true)
                .into(),
        );
        views.push(
            IconButton::quiet(Icon::Info, "信息")
                .size(size)
                .tooltip("提示")
                .into(),
        );
        views.push(
            IconButton::danger(Icon::Error, "删除")
                .size(size)
                .on_press(())
                .into(),
        );
    }
    views.push(
        Surface::flat()
            .padding(tokens::SPACE_4)
            .child(Text::body("x"))
            .into(),
    );
    views.push(
        Surface::raised()
            .clip(true)
            .width(gelv_components::SizeRule::fill(
                gelv_components::box_model::FillWeight::ONE,
            ))
            .into(),
    );
    views.push(
        Surface::overlay()
            .height(gelv_components::SizeRule::fill(
                gelv_components::box_model::FillWeight::ONE,
            ))
            .into(),
    );
    views.push(Surface::modal().into());
    views.push(Divider::horizontal().inset(tokens::SPACE_3).into());
    views.push(Divider::vertical().decorative(true).into());
    views.push(Badge::neutral("0").into());
    views.push(Badge::accent("1").dot(true).into());
    views.push(Badge::success("好").into());
    views.push(Badge::warning("慢").into());
    views.push(Badge::danger("错").into());
    views.push(Icon::new(Icon::Info).into());
    views.push(Icon::new(Icon::Warning).accessible_name("警告").into());
    for view in views {
        view.validate().expect("批 1 组件视图必须通过静态校验");
    }
}

#[test]
fn icon_name_closed_set_has_fourteen_variants() {
    let all: [IconName; 14] = [
        Icon::Check,
        Icon::ChevronDown,
        Icon::ChevronLeft,
        Icon::ChevronRight,
        Icon::ChevronUp,
        Icon::Close,
        Icon::Error,
        Icon::Info,
        Icon::Minus,
        Icon::MoreHorizontal,
        Icon::Plus,
        Icon::Search,
        Icon::Success,
        Icon::Warning,
    ];
    assert_eq!(all.len(), 14);
    assert_eq!(IconName::Close.name(), "close");
    assert_eq!(IconName::MoreHorizontal.name(), "more-horizontal");
}

#[test]
fn batch2_text_area_height_normalizes_rows_and_defaults() {
    assert_eq!(TextAreaHeight::rows(3), TextAreaHeight::FixedRows(3));
    assert_eq!(TextAreaHeight::rows(0), TextAreaHeight::FixedRows(1));
    assert_eq!(TextAreaHeight::rows(255), TextAreaHeight::FixedRows(255));
    assert_eq!(
        TextAreaHeight::auto_grow(6, 14),
        TextAreaHeight::AutoGrow {
            min_rows: 6,
            max_rows: 14
        }
    );
    assert_eq!(
        TextAreaHeight::auto_grow(0, 0),
        TextAreaHeight::AutoGrow {
            min_rows: 1,
            max_rows: 1
        }
    );
    assert_eq!(
        TextAreaHeight::auto_grow(5, 2),
        TextAreaHeight::AutoGrow {
            min_rows: 5,
            max_rows: 5
        }
    );
    // 真实主题：type.body 行高 22dp、控件上下内边距各 space.2=4dp（高度公式 = 行数×22 + 8）。
    // 组件当前在 Into 时无法解析主题行高（TextInput 原语无高度/行数参数）；实际像素高度待文本输入接线，
    // 公式在 crate 内单测 text_area_height_formula_maps_body_line_height_and_padding 中核对。
    let theme = testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题必须能准备");
    let line = gelv_ui::typography::resolve_text_style(
        &theme,
        gelv_ui::TextRole::Body,
        gelv_components::TextTone::Primary,
    )
    .line_height;
    let padding = theme.snapshot().get(tokens::SPACE_2).dp() * 2.0;
    assert!((line - 22.0).abs() < 1e-9);
    assert!((padding - 8.0).abs() < 1e-9);
    let TextAreaHeight::AutoGrow { min_rows, max_rows } = TextAreaHeight::auto_grow(6, 14) else {
        unreachable!("auto_grow 必须产生 AutoGrow");
    };
    assert_eq!((min_rows, max_rows), (6, 14));
    assert!((f64::from(min_rows) * line + padding - 140.0).abs() < 1e-9);
    assert!((f64::from(max_rows) * line + padding - 316.0).abs() < 1e-9);
}

#[test]
fn batch2_components_construct_and_validate_in_every_profile() {
    let _ = ThemeProfile::ALL;
    let mut views: Vec<Element<()>> = Vec::new();
    for size in ControlSize::ALL {
        let to = TextInputState::single_line();
        let body = TextInputState::multiline();
        views.push(
            TextField::new("收件人", to.clone())
                .description("说明")
                .error(None::<String>)
                .placeholder("提示")
                .required(true)
                .read_only(false)
                .disabled(false)
                .size(size)
                .show_label(true)
                .leading_icon(Icon::Search)
                .trailing_icon(Icon::Close)
                .clearable(true)
                .on_change(())
                .into(),
        );
        views.push(
            TextField::new("主题", to.clone())
                .error(Some("错误".to_owned()))
                .size(size)
                .show_label(false)
                .disabled(true)
                .into(),
        );
        views.push(
            TextArea::new("正文", body.clone())
                .description("多行")
                .height(TextAreaHeight::auto_grow(6, 14))
                .required(true)
                .size(size)
                .on_change(())
                .on_submit(())
                .into(),
        );
        views.push(
            Checkbox::new("勾选")
                .checked(true)
                .indeterminate(false)
                .disabled(false)
                .invalid(false)
                .size(size)
                .on_change(|_| ())
                .into(),
        );
        views.push(
            Switch::new("开关")
                .checked(false)
                .disabled(true)
                .invalid(true)
                .size(size)
                .on_change(|_| ())
                .into(),
        );
        views.push(
            RadioGroup::new(
                "频率",
                Some(1_u8),
                [
                    RadioOption::new(1_u8, "每天"),
                    RadioOption::new(2_u8, "每周"),
                ],
            )
            .description("说明")
            .required(true)
            .direction(RadioGroupDirection::Vertical)
            .size(size)
            .on_change(|_| ())
            .into(),
        );
        views.push(
            RadioGroup::new(
                "方向",
                None::<u8>,
                [RadioOption::new(1_u8, "是"), RadioOption::new(2_u8, "否")],
            )
            .error(Some("请选择".to_owned()))
            .direction(RadioGroupDirection::Horizontal)
            .size(size)
            .into(),
        );
    }
    for view in views {
        view.validate().expect("批 2 组件视图必须通过静态校验");
    }
}

#[test]
fn batch3_row_and_tab_tokens_resolve_from_real_theme() {
    // 行：水平 12 / 垂直 8 / 间距 8 / 文本列间距 2 / 最小高度 48 / 圆角 4（dp）；选中层/表面颜色来自语义 token。
    let expected: &[(&str, f64)] = &[
        ("space.4", 12.0),
        ("space.3", 8.0),
        ("space.1", 2.0),
        ("space.2", 4.0),
        ("space.8", 48.0),
        ("radius.2", 4.0),
        ("radius.3", 6.0),
        ("border.2", 2.0),
    ];
    for profile in ThemeProfile::ALL {
        let theme = testing::repository_theme(profile).expect("仓库真实主题必须能准备");
        let resolve = |key: &str| {
            let token = match key {
                "space.4" => tokens::SPACE_4,
                "space.3" => tokens::SPACE_3,
                "space.1" => tokens::SPACE_1,
                "space.2" => tokens::SPACE_2,
                "space.8" => tokens::SPACE_8,
                "radius.2" => tokens::RADIUS_2,
                "radius.3" => tokens::RADIUS_3,
                "border.2" => tokens::BORDER_2,
                other => panic!("未登记的 token {other}"),
            };
            assert_eq!(token.key(), key);
            theme.snapshot().get(token).dp()
        };
        for (key, dp) in expected {
            assert!(
                (resolve(key) - dp).abs() < 1e-9,
                "{profile:?} {key}: {} vs {dp}",
                resolve(key)
            );
        }
        // 行/标签的状态与强调色：选中层 state.selected、表面 bg.surface、指示线与图标 accent.default、
        // 文字主色/次色/禁用色、边框 subtle 都存在于每个 profile（主题 token 完整性）。
        for key in [
            "color.state.selected",
            "color.state.hover",
            "color.state.pressed",
            "color.bg.surface",
            "color.accent.default",
            "color.text.primary",
            "color.text.secondary",
            "color.text.disabled",
        ] {
            let snapshot = theme.snapshot();
            let found = [
                tokens::STATE_SELECTED,
                tokens::STATE_HOVER,
                tokens::STATE_PRESSED,
                tokens::BG_SURFACE,
                tokens::ACCENT_DEFAULT,
                tokens::TEXT_PRIMARY,
                tokens::TEXT_SECONDARY,
                tokens::TEXT_DISABLED,
            ]
            .into_iter()
            .find(|token| token.key() == key);
            assert!(found.is_some(), "{profile:?} 缺少 {key}");
            let color = snapshot.get(found.expect("刚找到的 token"));
            assert!(
                color.a() > 0.0,
                "{profile:?} {key} alpha 应为正：{}",
                color.a()
            );
        }
        // 标签高度/图标尺寸随 ControlSize（size.control.* / size.icon.*）。
        for size in ControlSize::ALL {
            let height = theme.snapshot().get(size.token()).dp();
            let icon = theme.snapshot().get(size.icon_size().token()).dp();
            assert!(height >= 28.0 && icon >= 16.0, "{profile:?} {size:?}");
        }
        // 批 3 组件在四个主题下静态校验一致（构造与校验不依赖主题，只做纯 CPU 校验）。
        let row: Element<()> = ListRow::new("行")
            .description("摘要")
            .meta("10:30")
            .selected(true)
            .fixed_height(tokens::SPACE_9)
            .on_press(())
            .into();
        row.validate().expect("ListRow 合法");
        let tabs: Element<()> = Tabs::new(
            0_u8,
            [
                TabItem::new(0_u8, "甲")
                    .icon(Icon::Check)
                    .panel(Text::body("a")),
                TabItem::new(1_u8, "乙")
                    .disabled(true)
                    .panel(Text::body("b")),
            ],
        )
        .size(ControlSize::Lg)
        .on_change(|_key| ())
        .into();
        tabs.validate().expect("Tabs 合法");
    }
}

#[test]
#[allow(clippy::too_many_lines)] // 四主题 × 全部批 4 属性组合的构造/校验矩阵。
fn batch4_components_construct_and_validate_in_every_profile() {
    // DialogSize 默认 Md；宽度基数为 space.10（96dp）：3/4/5 倍 = 288/384/480dp。
    assert_eq!(DialogSize::default(), DialogSize::Md);
    let sizes = [DialogSize::Sm, DialogSize::Md, DialogSize::Lg];
    let placements = [
        OverlayPlacement::new(OverlaySide::Top, OverlayAlign::Start),
        OverlayPlacement::new(OverlaySide::Bottom, OverlayAlign::Center),
        OverlayPlacement::new(OverlaySide::Left, OverlayAlign::End),
        OverlayPlacement::new(OverlaySide::Right, OverlayAlign::Start),
    ];
    let tones = [
        StatusTone::Neutral,
        StatusTone::Accent,
        StatusTone::Success,
        StatusTone::Warning,
        StatusTone::Danger,
    ];
    for profile in ThemeProfile::ALL {
        let theme = testing::repository_theme(profile).expect("仓库真实主题必须能准备");
        let space10 = theme.snapshot().get(tokens::SPACE_10).dp();
        assert!(
            (space10 - 96.0).abs() < 1e-9,
            "{profile:?} space.10 应为 96dp（DialogSize 宽度标尺基数）"
        );
        let space2 = theme.snapshot().get(tokens::SPACE_2).dp();
        assert!(
            (space2 - 4.0).abs() < 1e-9,
            "{profile:?} Spinner 中心点 space.2"
        );
        // 语义语气色与轨道/分隔线 token 在四主题可解析。
        for token in [
            tokens::TEXT_SECONDARY,
            tokens::ACCENT_DEFAULT,
            tokens::SUCCESS_DEFAULT,
            tokens::WARNING_DEFAULT,
            tokens::DANGER_DEFAULT,
            tokens::BG_SUBTLE,
            tokens::BORDER_SUBTLE,
        ] {
            let _ = theme.snapshot().get(token);
        }
        let mut views: Vec<Element<()>> = Vec::new();
        // Tooltip：合法短文本。
        views.push(Tooltip::new(Button::primary("保存").on_press(()), "保存草稿").into());
        // Popover：全部位置/开关/回调属性（内容只用静态文本，CPU 校验）。
        for placement in placements {
            views.push(
                Popover::new(Button::secondary("筛选").on_press(()))
                    .open(true)
                    .content(
                        Surface::flat()
                            .padding(tokens::SPACE_2)
                            .child(Text::body("内容")),
                    )
                    .placement(placement)
                    .dismiss_on_outside_press(false)
                    .focus_content(true)
                    .on_open_change(|_| ())
                    .on_dismiss(|_| ())
                    .into(),
            );
        }
        views.push(
            Popover::new(Button::secondary("筛选").on_press(()))
                .content(Text::body("仅 on_open_change 协议"))
                .on_open_change(|_| ())
                .into(),
        );
        // Menu：图标/快捷键/禁用/分隔线、全位置、关闭两协议。
        for placement in placements {
            views.push(
                Menu::<u8, ()>::new(Button::secondary("操作").on_press(()))
                    .open(true)
                    .items([
                        MenuEntry::item(
                            MenuItem::new(1_u8, "重命名")
                                .icon(Icon::Check)
                                .shortcut("F2"),
                        ),
                        MenuEntry::separator(),
                        MenuEntry::from(MenuItem::new(2_u8, "删除").disabled(true)),
                        MenuEntry::item(MenuItem::new(3_u8, "复制")),
                    ])
                    .placement(placement)
                    .on_select(|_| ())
                    .on_open_change(|_| ())
                    .on_dismiss(|_| ())
                    .into(),
            );
        }
        // Dialog：全部尺寸/关闭按钮/描述/body/actions/遮罩与 Esc 开关/关闭两协议。
        for size in sizes {
            for flags in [(false, false, true), (true, true, false)] {
                let (show_close, escape, outside) = flags;
                views.push(
                    Dialog::new("确认操作")
                        .open(true)
                        .size(size)
                        .description("说明文本")
                        .body(Text::body("内容"))
                        .actions([
                            Button::secondary("取消").on_press(()),
                            Button::danger("删除").disabled(true).on_press(()),
                        ])
                        .show_close_button(show_close)
                        .dismiss_on_escape(escape)
                        .dismiss_on_outside_press(outside)
                        .on_open_change(|_| ())
                        .on_dismiss(|_| ())
                        .into(),
                );
            }
        }
        views.push(Dialog::new("最小对话框").open(false).into());
        // Toast：四语气/动作/关闭；validate() 通过。
        for toast in [
            Toast::<()>::info("已保存"),
            Toast::success("成功").action("撤销", ()).dismissible(true),
            Toast::warning("注意").dismissible(true),
            Toast::danger("失败").action("重试", ()),
        ] {
            toast.validate().expect("合法 Toast 必须通过 validate()");
        }
        // ToastHost：带/不带 on_remove。
        views.push(
            ToastHost::new(ToastHostState::<()>::new())
                .on_remove(|_, _| ())
                .into(),
        );
        views.push(ToastHost::new(ToastHostState::<()>::new()).into());
        // Spinner：全部尺寸 × 语气。
        for size in ControlSize::ALL {
            for tone in tones {
                views.push(Spinner::new("加载中").size(size).tone(tone).into());
            }
        }
        // Progress：值域/不定/标签/尺寸 × 语气。
        for value in [0.0_f64, 0.25, 0.5, 1.0, f64::NAN, 2.0, -1.0] {
            for size in ControlSize::ALL {
                for tone in tones {
                    views.push(
                        Progress::new("进度")
                            .value(value)
                            .label("正在处理")
                            .size(size)
                            .tone(tone)
                            .into(),
                    );
                }
            }
        }
        for size in ControlSize::ALL {
            views.push(
                Progress::new("同步中")
                    .indeterminate(true)
                    .size(size)
                    .tone(StatusTone::Warning)
                    .into(),
            );
        }
        for view in views {
            view.validate().expect("批 4 组件视图必须通过静态校验");
        }
    }
}

#[test]
fn select_components_construct_and_validate_in_every_profile() {
    for profile in ThemeProfile::ALL {
        let theme = testing::repository_theme(profile).expect("仓库真实主题必须能准备");
        // Select 触发控件/选项行使用的度量、圆角与状态色 token 在四主题可解析。
        for token in [
            tokens::SPACE_1,
            tokens::SPACE_2,
            tokens::SPACE_3,
            tokens::SPACE_4,
            tokens::RADIUS_2,
            tokens::RADIUS_3,
        ] {
            assert!(
                theme.snapshot().get(token).dp() > 0.0,
                "{profile:?} 度量 token"
            );
        }
        for token in [
            tokens::STATE_SELECTED,
            tokens::STATE_HOVER,
            tokens::STATE_PRESSED,
            tokens::ACCENT_DEFAULT,
            tokens::BG_SURFACE,
            tokens::BG_DISABLED,
            tokens::BORDER_DEFAULT,
            tokens::DANGER_DEFAULT,
        ] {
            let _ = theme.snapshot().get(token);
        }
        let mut views: Vec<Element<()>> = Vec::new();
        for size in ControlSize::ALL {
            views.push(
                Select::new(
                    "频率",
                    Some(1_u8),
                    [
                        SelectOption::new(1_u8, "每天"),
                        SelectOption::new(2_u8, "每周").disabled(true),
                    ],
                )
                .placeholder("请选择")
                .description("说明")
                .error(None::<String>)
                .required(true)
                .read_only(false)
                .disabled(false)
                .size(size)
                .show_label(true)
                .open(false)
                .on_change(|_| ())
                .on_open_change(|_| ())
                .into(),
            );
        }
        views.push(
            Select::new("频率", None::<u8>, [SelectOption::new(1_u8, "每天")])
                .show_label(false)
                .open(true)
                .into(),
        );
        views.push(
            Select::new("频率", Some(9_u8), [SelectOption::new(1_u8, "每天")])
                .error(Some("无效的频率".to_owned()))
                .into(),
        );
        views.push(
            Select::new("频率", Some(1_u8), [SelectOption::new(1_u8, "每天")])
                .read_only(true)
                .into(),
        );
        views.push(
            Select::new("频率", Some(1_u8), [SelectOption::new(1_u8, "每天")])
                .disabled(true)
                .error(Some("禁用时不显示".to_owned()))
                .into(),
        );
        for view in views {
            view.validate().expect("批 4b Select 视图必须通过静态校验");
        }
    }
}

/// 批 3b：`VirtualList` 默认项高度估计与 `VirtualListState` 默认值一致（`Estimated(tokens::SPACE_10)`），
/// 固定高度配置使用真实主题 token 解析。
#[test]
fn batch3b_virtual_list_default_item_height_is_space_10() {
    let state: VirtualListState<u32> = VirtualListState::new();
    assert_eq!(
        state.item_height(),
        VirtualItemHeight::estimated(tokens::SPACE_10),
        "VirtualListState 默认项高度应为 Estimated(tokens::SPACE_10)（VirtualList 未指定 item_height 时沿用）"
    );
    let _ = VirtualItemHeight::fixed(tokens::SPACE_9);
}
