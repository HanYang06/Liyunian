//! 理与念格律内核组件（`gelv-components`）：26 个内核组件与组件级原语。
//!
//! 页面只需要依赖本 crate：它重导出 `gelv_ui` 中页面可用的原语与值类型（`tokens`、`Element`、
//! `AccessibleName`、`UiError`、`Text` 家族、布局原语与 `SizeRule`、滚动/虚拟列表与浮层共享类型等），
//! 并提供组件级名字（`IconName`/`IconSize`/`ControlSize`、`Icon`、`Surface`、`Divider`、`Badge`、
//! `Button`、`IconButton`、`ListRow`、`TabItem`/`Tabs`、`VirtualList`、`Image`、
//! `Tooltip`/`Popover`/`Menu`/`MenuItem`/`MenuEntry`/`Dialog`/`DialogSize`/`Toast`/`ToastHost`/
//! `Spinner`/`StatusTone`/`Progress`、`Select`/`SelectOption`、`TextField`/`TextArea`/
//! `TextAreaHeight`/`Checkbox`/`Switch`/`RadioGroup`/`RadioOption`/`RadioGroupDirection`）。
//! 所有组件只通过 `gelv_ui` 的公开原语构造 `Element<M>` 并实现 `Into<Element<M>>`，不扩展节点种类、
//! 不接触 GPUI 类型或裸样式；颜色/尺寸/间距/圆角只来自语义 token 或闭集。
//!
//! 组件按层组织：
//! - 展示与操作：`Icon`、`Surface`、`Divider`、`Badge`、`Button`、`IconButton`；
//! - 输入与字段框架：`field.rs`（crate 内共享）、`TextField`、`TextArea`、`Checkbox`、`Switch`、`RadioGroup`；
//! - 组织与集合：`ListRow`、`Tabs`、`Select`；`ScrollArea`/`SplitPane`/`VirtualList` 由 `gelv_ui` 提供并重导出同一类型；
//! - 图像：`Image` 转发 `gelv_ui::image::ImageView` 并重导出 `ImageSource`/`ImageFit`；
//! - 浮层与反馈：`Tooltip`、`Popover`、`Menu`、`Dialog`、`Toast`/`ToastHost`、`Spinner`、`Progress`。
//!
//! 语义色与状态口径、公开 API 守卫与限制见 `gelv/components/README.md`；设计依据见
//! `docs/design/liyunian-gelv/kernel-components.md`、`component-api.md`、`component-runtime.md` 与各组件规格。

#![warn(missing_docs)]
#![allow(clippy::doc_markdown)]

mod badge;
mod button;
mod checkbox;
mod control_size;
mod dialog;
mod divider;
mod field;
mod icon;
mod icon_button;
mod image;
mod list_row;
mod menu;
mod palette;
mod popover;
mod progress;
mod radio_group;
mod select;
mod spinner;
mod surface;
mod switch;
mod tabs;
mod text_area;
mod text_field;
mod toast;
mod tooltip;
mod virtual_list;

pub use gelv_ui::box_model;
pub use gelv_ui::image::{ImageFit, ImageSource};
pub use gelv_ui::tokens;
pub use gelv_ui::{
    AccessibleName, Adaptive, Box, CrossAxis, DismissReason, Element, Grid, GridTrack, HStack,
    IconSize, MainAxis, OverlayAlign, OverlayPlacement, OverlaySide, ScrollAlign, ScrollArea,
    ScrollAxis, ScrollBarVisibility, ScrollState, SizeClass, SizeRule, Spacer, SplitDirection,
    SplitPane, SplitRatio, SplitState, Text, TextAlign, TextInputState, TextOverflow, TextRole,
    TextTone, TextWrap, ToastEndReason, ToastHostState, ToastId, ToastTone, UiError, VStack,
    VirtualItemHeight, VirtualListState,
};

pub use crate::badge::Badge;
pub use crate::button::Button;
pub use crate::checkbox::Checkbox;
pub use crate::control_size::ControlSize;
pub use crate::dialog::{Dialog, DialogSize};
pub use crate::divider::Divider;
pub use crate::icon::{Icon, IconName};
pub use crate::icon_button::IconButton;
pub use crate::image::Image;
pub use crate::list_row::ListRow;
pub use crate::menu::{Menu, MenuEntry, MenuItem};
pub use crate::popover::Popover;
pub use crate::progress::Progress;
pub use crate::radio_group::{RadioGroup, RadioGroupDirection, RadioOption};
pub use crate::select::{Select, SelectOption};
pub use crate::spinner::{Spinner, StatusTone};
pub use crate::surface::Surface;
pub use crate::switch::Switch;
pub use crate::tabs::{TabItem, Tabs};
pub use crate::text_area::{TextArea, TextAreaHeight};
pub use crate::text_field::TextField;
pub use crate::toast::{Toast, ToastHost};
pub use crate::tooltip::Tooltip;
pub use crate::virtual_list::VirtualList;

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::path::Path;
    use std::sync::Arc;

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};
    use gelv_ui::icons::IconGlyph;
    use gelv_ui::tokens;

    #[allow(clippy::wildcard_imports)]
    use super::*;

    fn repository_theme(profile: ThemeProfile) -> gelv_ui::Theme {
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes"),
            &adapter,
        );
        gelv_ui::Theme::prepare(&bundle, profile).expect("仓库真实主题必须能准备")
    }

    fn dp(theme: &gelv_ui::Theme, token: gelv_token::Token<gelv_token::Length>) -> f64 {
        theme.snapshot().get(token).dp()
    }

    #[test]
    fn control_size_and_icon_size_map_to_theme_tokens() {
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
            let theme = repository_theme(profile);
            let hit_min = dp(&theme, tokens::HIT_MIN);
            assert!((hit_min - 24.0).abs() < 1e-9, "{profile:?} size.hit.min");
            for (size, control_key, control_dp, icon_key, icon_dp) in expected {
                assert_eq!(size.token().key(), control_key);
                assert_eq!(size.icon_size().token().key(), icon_key);
                assert!(
                    (dp(&theme, size.token()) - control_dp).abs() < 1e-9,
                    "{profile:?} {size:?}"
                );
                assert!((dp(&theme, size.icon_size().token()) - icon_dp).abs() < 1e-9);
                let metrics = crate::palette::control_metrics(size);
                assert_eq!(metrics.height, size.token());
                assert_eq!(metrics.icon, size.icon_size());
                assert_eq!(metrics.padding_x, tokens::SPACE_4);
                assert_eq!(metrics.gap, tokens::SPACE_2);
                assert_eq!(metrics.radius, tokens::RADIUS_3);
                assert_eq!(metrics.hit_min, tokens::HIT_MIN);
                // IconButton 命中区：control 边长是正方形且不小于 hit.min。
                assert!(dp(&theme, metrics.height) >= dp(&theme, metrics.hit_min));
            }
        }
    }

    #[test]
    fn surface_variants_map_to_elevation_tokens_with_paired_surfaces() {
        use crate::surface::{SurfaceLevel, surface_elevation_token};
        let expected = [
            (SurfaceLevel::Flat, tokens::ELEVATION_FLAT, "elevation.flat"),
            (
                SurfaceLevel::Raised,
                tokens::ELEVATION_RAISED,
                "elevation.raised",
            ),
            (
                SurfaceLevel::Overlay,
                tokens::ELEVATION_OVERLAY,
                "elevation.overlay",
            ),
            (
                SurfaceLevel::Modal,
                tokens::ELEVATION_MODAL,
                "elevation.modal",
            ),
        ];
        for (level, token, key) in expected {
            assert_eq!(surface_elevation_token(level), token);
            assert_eq!(token.key(), key);
        }
        // 配对表面/边界由 gelv_ui 的 Box::elevation 解析（elevation 模块测试覆盖配对角色）；
        // 这里确认四种 Surface 构造器得到可校验的元素且空表面合法。
        let surfaces: [Element<()>; 4] = [
            Surface::<()>::flat().into(),
            Surface::<()>::raised().into(),
            Surface::<()>::overlay().into(),
            Surface::<()>::modal().into(),
        ];
        for element in surfaces {
            element.validate().expect("空表面必须合法");
        }
    }

    #[test]
    fn button_palette_selects_semantic_group_tokens_by_state() {
        use crate::palette::{ControlVariant, control_palette};
        // primary/danger/secondary：内容闭包只选基础表面与文字 tone；hover/pressed/disabled 背景由运行时
        // Pressable 状态层叠画（强调/危险用语义组 hover/pressed 角色与 bg.disabled；中性用 state.*），
        // 内容闭包不能重复换 hover/pressed token（否则与状态层叠两次色）。
        for (variant, base) in [
            (ControlVariant::Primary, tokens::ACCENT_DEFAULT),
            (ControlVariant::Danger, tokens::DANGER_DEFAULT),
        ] {
            let default = control_palette(variant, false, false, false, false);
            assert_eq!(default.background, Some(base));
            assert_eq!(default.text, TextTone::OnAccent);
            assert_eq!(default.border, None);
            let hovered = control_palette(variant, false, false, true, false);
            assert_eq!(
                hovered.background,
                Some(base),
                "hover 背景由运行时状态层按语义组角色叠画"
            );
            let pressed = control_palette(variant, false, false, true, true);
            assert_eq!(pressed.background, Some(base));
            let loading = control_palette(variant, false, true, true, true);
            assert_eq!(loading.background, Some(base));
            let disabled = control_palette(variant, true, false, true, true);
            assert_eq!(
                disabled.background,
                Some(base),
                "disabled 背景由运行时状态层渐变到 bg.disabled"
            );
            assert_eq!(disabled.text, TextTone::Disabled);
            assert_eq!(disabled.border, None);
        }
        // secondary：默认/悬停/按下都用 bg.surface（状态层叠 state.hover/pressed/disabled）；禁用边框弱化。
        let secondary = control_palette(ControlVariant::Secondary, false, false, false, false);
        assert_eq!(secondary.background, Some(tokens::BG_SURFACE));
        assert_eq!(
            secondary.border,
            Some((tokens::BORDER_DEFAULT, tokens::BORDER_1))
        );
        assert_eq!(secondary.text, TextTone::Primary);
        for (hovered, pressed) in [(true, false), (true, true)] {
            let state = control_palette(ControlVariant::Secondary, false, false, hovered, pressed);
            assert_eq!(state.background, Some(tokens::BG_SURFACE));
            assert_eq!(state.text, TextTone::Primary);
        }
        let secondary_disabled =
            control_palette(ControlVariant::Secondary, true, false, true, true);
        assert_eq!(secondary_disabled.background, Some(tokens::BG_SURFACE));
        assert_eq!(
            secondary_disabled.border,
            Some((tokens::BORDER_SUBTLE, tokens::BORDER_1))
        );
        assert_eq!(secondary_disabled.text, TextTone::Disabled);
        // quiet：没有背景让运行时叠状态层，内容闭包直接按 InteractionState 选 state.hover/pressed。
        let quiet = control_palette(ControlVariant::Quiet, false, false, false, false);
        assert_eq!(quiet.background, None);
        assert_eq!(quiet.border, None);
        assert_eq!(quiet.text, TextTone::Primary);
        assert_eq!(
            control_palette(ControlVariant::Quiet, false, false, true, false).background,
            Some(tokens::STATE_HOVER)
        );
        assert_eq!(
            control_palette(ControlVariant::Quiet, false, false, true, true).background,
            Some(tokens::STATE_PRESSED),
            "pressed 优先于 hover"
        );
        assert_eq!(
            control_palette(ControlVariant::Quiet, false, true, true, true).background,
            None,
            "loading 不绘制 hover/pressed"
        );
        let quiet_disabled = control_palette(ControlVariant::Quiet, true, false, true, true);
        assert_eq!(quiet_disabled.background, None);
        assert_eq!(quiet_disabled.text, TextTone::Disabled);
    }

    #[test]
    fn badge_palette_uses_semantic_surfaces_and_tones() {
        use crate::badge::{BadgeVariant, badge_palette};
        assert_eq!(
            badge_palette(BadgeVariant::Neutral),
            (tokens::BG_SUBTLE, TextTone::Secondary)
        );
        assert_eq!(
            badge_palette(BadgeVariant::Accent),
            (tokens::ACCENT_DEFAULT, TextTone::OnAccent)
        );
        assert_eq!(
            badge_palette(BadgeVariant::Success),
            (tokens::SUCCESS_DEFAULT, TextTone::OnAccent)
        );
        assert_eq!(
            badge_palette(BadgeVariant::Warning),
            (tokens::WARNING_DEFAULT, TextTone::OnAccent)
        );
        assert_eq!(
            badge_palette(BadgeVariant::Danger),
            (tokens::DANGER_DEFAULT, TextTone::OnAccent)
        );
    }

    #[test]
    fn components_construct_validate_and_report_author_errors() {
        // 展示组件：Icon 默认装饰性；accessible_name 成为信息性；Data 信息性缺名是静态诊断。
        let icon: Element<()> = Icon::new(Icon::Close)
            .size(IconSize::Lg)
            .tone(TextTone::Danger)
            .into();
        icon.validate().expect("装饰性图标合法");
        let info: Element<()> = Icon::new(Icon::Warning).accessible_name("警告").into();
        info.validate().expect("信息性图标合法");
        let glyph_error =
            Element::<()>::from(IconGlyph::new(gelv_ui::Icon::Check).decorative(false))
                .validate()
                .expect_err("信息性图标缺名必须报错");
        assert!(
            glyph_error.message().contains("IconGlyph"),
            "{}",
            glyph_error.message()
        );
        assert!(glyph_error.message().contains("accessible_name"));
        // Surface：空表面与带内容均合法。
        let empty = Surface::<()>::flat();
        let empty: Element<()> = empty.into();
        empty.validate().expect("空表面合法");
        let filled: Element<()> = Surface::<()>::raised()
            .padding(tokens::SPACE_4)
            .clip(true)
            .width(SizeRule::fill(gelv_ui::box_model::FillWeight::ONE))
            .child(Text::body("内容"))
            .into();
        filled.validate().expect("带内容表面合法");
        // Divider：默认与装饰性都合法；线宽/颜色来自 token。
        let horizontal: Element<()> = Divider::horizontal().inset(tokens::SPACE_3).into();
        horizontal.validate().expect("分隔线合法");
        let vertical: Element<()> = Divider::vertical().decorative(true).into();
        vertical.validate().expect("装饰分隔线合法");
        // Badge：五变体 + dot 合法；空文本是可读诊断。
        for badge in [
            Badge::neutral("3 个未读"),
            Badge::accent("新").dot(true),
            Badge::success("通过"),
            Badge::warning("待处理"),
            Badge::danger("失败"),
        ] {
            let element: Element<()> = badge.into();
            element.validate().expect("Badge 合法");
        }
        let empty_badge: Element<()> = Badge::neutral("  ").into();
        let badge_error = empty_badge.validate().expect_err("空 Badge 文本必须报错");
        assert!(badge_error.message().contains("Badge 文本不能为空"));
        // Button：常规合法；空标签静默不发布，validate 返回契约错误表原文。
        let button: Element<()> = Button::primary("保存")
            .size(ControlSize::Lg)
            .leading_icon(Icon::Check)
            .trailing_icon(Icon::ChevronDown)
            .width(SizeRule::fill(gelv_ui::box_model::FillWeight::ONE))
            .on_press(())
            .into();
        button.validate().expect("Button 合法");
        let empty_button: Element<()> = Button::<()>::secondary("").into();
        let error = empty_button.validate().expect_err("空标签必须报错");
        assert_eq!(
            error.message(),
            "Button 标签不能为空（可访问名称来源）；无文字按钮请用 IconButton"
        );
        // IconButton：名称必填（AccessibleName）；tooltip 只记录；空名称构造期 panic。
        let icon_button: IconButton<()> = IconButton::primary(Icon::Close, "关闭通知")
            .size(ControlSize::Sm)
            .tooltip("关闭通知");
        assert_eq!(icon_button.tooltip_text(), Some("关闭通知"));
        let element: Element<()> = icon_button.on_press(()).into();
        element.validate().expect("IconButton 合法");
        assert!(AccessibleName::new("   ").is_err());
        let panic = catch_unwind(AssertUnwindSafe(|| {
            let _ = IconButton::<()>::new(Icon::Close, "");
        }));
        assert!(
            panic.is_err(),
            "空名称字面量必须在构造期 panic（AccessibleName::from）"
        );
    }

    #[test]
    fn icon_constants_match_icon_name_variants() {
        let expected = [
            (Icon::Check, IconName::Check, "check"),
            (Icon::ChevronDown, IconName::ChevronDown, "chevron-down"),
            (Icon::ChevronLeft, IconName::ChevronLeft, "chevron-left"),
            (Icon::ChevronRight, IconName::ChevronRight, "chevron-right"),
            (Icon::ChevronUp, IconName::ChevronUp, "chevron-up"),
            (Icon::Close, IconName::Close, "close"),
            (Icon::Error, IconName::Error, "error"),
            (Icon::Info, IconName::Info, "info"),
            (Icon::Minus, IconName::Minus, "minus"),
            (
                Icon::MoreHorizontal,
                IconName::MoreHorizontal,
                "more-horizontal",
            ),
            (Icon::Plus, IconName::Plus, "plus"),
            (Icon::Search, IconName::Search, "search"),
            (Icon::Success, IconName::Success, "success"),
            (Icon::Warning, IconName::Warning, "warning"),
        ];
        assert_eq!(expected.len(), 14);
        let mut names: Vec<&str> = expected.iter().map(|(_, _, name)| *name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 14, "14 个图标名必须唯一");
        for (constant, variant, name) in expected {
            assert_eq!(constant, variant);
            assert_eq!(constant.name(), name);
        }
    }
}
