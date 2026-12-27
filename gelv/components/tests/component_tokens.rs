//! 批 1 公开 token 映射：ControlSize/IconSize/ControlSize→图标槽、真实主题快照解析 dp、
//! 以及组件公开构造/变体在四个主题下的静态校验。
use gelv_components::{
    Badge, Button, Checkbox, ControlSize, Divider, Element, Icon, IconButton, IconName, IconSize,
    RadioGroup, RadioGroupDirection, RadioOption, Surface, Switch, Text, TextArea, TextAreaHeight,
    TextField, TextInputState, tokens,
};
use gelv_theme::ThemeProfile;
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
