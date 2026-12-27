//! M5 批 1 纯 CPU 样例：只用公开组件名字构造 `Element<M>` 并 `validate()`；
//! 覆盖展示与操作组件（Text 重导出、Icon/IconName、Surface、Divider、Badge、Button、IconButton、
//! ControlSize、IconSize）与错误表的作者错误。不启动 GPUI 应用、不开窗口。
#![allow(clippy::too_many_lines)]

use std::panic::{AssertUnwindSafe, catch_unwind};

use gelv_components::box_model::FillWeight;
use gelv_components::{
    AccessibleName, Badge, Box, Button, ControlSize, CrossAxis, Divider, Element, HStack, Icon,
    IconButton, IconName, IconSize, MainAxis, SizeRule, Surface, Text, TextTone, VStack, tokens,
};
use gelv_ui::icons::IconGlyph;
use gelv_ui::{Icon as ClosedIcon, tokens as raw_tokens};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Compose,
    Send,
    CloseNotice,
}

/// 批 1 组件组合视图：Surface + 布局 + Text/Icon/Divider/Badge + Button/IconButton。
fn batch1_view(count: usize, loading: bool, disabled: bool) -> Element<Msg> {
    Surface::raised()
        .padding(tokens::SPACE_5)
        .clip(true)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(
            VStack::<Msg>::new()
                .gap(tokens::SPACE_3)
                .child(
                    HStack::<Msg>::new()
                        .gap(tokens::SPACE_2)
                        .align(CrossAxis::Center)
                        .child(Text::title("收件箱"))
                        .child(Badge::accent(format!("{count} 个未读")).dot(true))
                        .child(
                            Icon::new(Icon::Info)
                                .size(IconSize::Sm)
                                .tone(TextTone::Secondary),
                        ),
                )
                .child(Divider::horizontal().inset(tokens::SPACE_4))
                .child(Text::body("来自理与念的问候").tone(TextTone::Primary))
                .child(
                    HStack::<Msg>::new()
                        .gap(tokens::SPACE_3)
                        .align(CrossAxis::Center)
                        .child(
                            Button::primary("发送")
                                .size(ControlSize::Md)
                                .leading_icon(Icon::Check)
                                .trailing_icon(Icon::ChevronDown)
                                .loading(loading)
                                .disabled(disabled)
                                .on_press(Msg::Send),
                        )
                        .child(
                            Button::secondary("存草稿")
                                .size(ControlSize::Sm)
                                .on_press(Msg::Compose),
                        )
                        .child(
                            Button::quiet("更多")
                                .trailing_icon(Icon::MoreHorizontal)
                                .width(SizeRule::fill(FillWeight::ONE)),
                        )
                        .child(
                            IconButton::new(Icon::Close, "关闭通知")
                                .size(ControlSize::Lg)
                                .tooltip("关闭通知")
                                .on_press(Msg::CloseNotice),
                        )
                        .child(IconButton::primary(Icon::Search, "搜索").loading(loading))
                        .child(IconButton::danger(Icon::Error, "删除").disabled(disabled)),
                )
                .child(
                    Surface::flat().padding(tokens::SPACE_3).child(
                        HStack::<Msg>::new()
                            .child(Icon::new(Icon::Warning).accessible_name("警告"))
                            .child(Text::caption("仅剩 3 个名额")),
                    ),
                ),
        )
        .into()
}

#[test]
fn batch1_samples_compile_and_validate() {
    let view: Element<Msg> = batch1_view(3, false, false);
    view.validate().expect("批 1 样例必须通过静态校验");
    let loading: Element<Msg> = batch1_view(0, true, false);
    loading.validate().expect("loading 样例合法");
    let disabled: Element<Msg> = batch1_view(0, false, true);
    disabled.validate().expect("disabled 样例合法");
}

#[test]
fn component_names_and_constants_match_contract() {
    // IconName 闭集 14 个 PascalCase 变体；Icon::Close 等关联常量是 IconName 值。
    let names: [IconName; 14] = [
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
    assert_eq!(names.len(), 14);
    assert_eq!(Icon::Close, ClosedIcon::Close);
    assert_eq!(Icon::MoreHorizontal, ClosedIcon::MoreHorizontal);
    assert_eq!(Icon::Close.name(), "close");
    assert_eq!(IconSize::ALL.len(), 3);
    assert_eq!(ControlSize::ALL.len(), 3);
    let _ = (IconSize::Sm, IconSize::Md, IconSize::Lg);
    let _ = (ControlSize::Sm, ControlSize::Md, ControlSize::Lg);
    assert_eq!(tokens::SPACE_4.key(), "space.4");
    assert_eq!(raw_tokens::SPACE_4.key(), "space.4");
    let _ = MainAxis::Start;
}

#[test]
fn icon_component_and_glyph_semantics() {
    // Icon 默认装饰性；accessible_name 成为信息性（IconGlyph 属性可经 crate 接口读取）。
    let decorative: Element<Msg> = Icon::new(Icon::Check).size(IconSize::Sm).into();
    decorative.validate().expect("装饰性 Icon 合法");
    let informational: Element<()> = Icon::new(Icon::Warning)
        .size(IconSize::Lg)
        .tone(TextTone::Danger)
        .accessible_name("警告")
        .into();
    informational.validate().expect("信息性 Icon 合法");
    let glyph = IconGlyph::new(ClosedIcon::Warning).decorative(false);
    let missing: Element<()> = glyph.into();
    let error = missing.validate().expect_err("信息性缺名必须报错");
    assert!(error.message().contains("accessible_name"));
}

#[test]
fn error_table_author_errors_are_readable() {
    // Button 空标签：静态校验错误（契约错误表原文）。
    let empty: Element<()> = Button::<()>::primary("").into();
    let error = empty.validate().expect_err("Button 空标签必须报错");
    assert_eq!(
        error.message(),
        "Button 标签不能为空（可访问名称来源）；无文字按钮请用 IconButton"
    );
    let whitespace: Element<()> = Button::<()>::danger("   ").into();
    assert!(whitespace.validate().is_err(), "仅空白标签同样不可发布");
    // IconButton 空名称：AccessibleName 构造期拒绝 / 字面量 panic。
    assert!(AccessibleName::new("").is_err());
    assert!(AccessibleName::new("   ").is_err());
    let err = AccessibleName::new(" ").expect_err("空白名称必须 Err");
    assert!(err.message().contains("可访问名称不能为空"));
    let panic = catch_unwind(AssertUnwindSafe(|| {
        let _ = IconButton::<()>::new(Icon::Close, "");
    }));
    assert!(panic.is_err(), "空名称字面量构造期 panic");
    // Badge 空文本：按设计由文本承担含义，空文本是静态诊断。
    let badge: Element<()> = Badge::neutral(" ").into();
    let error = badge.validate().expect_err("Badge 空文本必须报错");
    assert!(error.message().contains("Badge 文本不能为空"));
    // Surface 缺省 child 合法（空表面）；Divider 默认与装饰均合法。
    let empty_surface: Element<()> = Surface::flat().into();
    empty_surface.validate().expect("空表面合法");
    let divider: Element<()> = Divider::horizontal().into();
    divider.validate().expect("分隔线合法");
    let decorative: Element<()> = Divider::vertical().decorative(true).into();
    decorative.validate().expect("装饰分隔线合法");
    // 布局/文本重导出是同一类型（页面经 gelv_components 使用）。
    let _: Element<()> = Box::new().background(tokens::BG_SURFACE).into();
    let _: Element<()> = Text::body("同一类型").into();
    // 只有测试用的窄约束：FillWeight 来自公开 box_model 模块（M5 页面写 SizeRule::fill 时同源）。
    let _ = SizeRule::fill(FillWeight::ONE);
}
