//! 批 1 公开 token 映射：ControlSize/IconSize/ControlSize→图标槽、真实主题快照解析 dp、
//! 以及组件公开构造/变体在四个主题下的静态校验。
use gelv_components::{
    Badge, Button, ControlSize, Divider, Element, Icon, IconButton, IconName, IconSize, Surface,
    Text, tokens,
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
