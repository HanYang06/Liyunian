//! `component_api_samples` 的 `batch1` 部分（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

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
                        .child(
                            Image::new(sample_source("mail-avatar"), "发件人头像")
                                .fit(ImageFit::Cover)
                                .width(SizeRule::fixed(tokens::SPACE_8))
                                .height(SizeRule::fixed(tokens::SPACE_8))
                                .on_load(Msg::Compose)
                                .on_error(Msg::Send),
                        )
                        .child(Text::title("收件箱"))
                        .child(Badge::accent(format!("{count} 个未读")).dot(true))
                        .child(
                            Icon::new(Icon::Info)
                                .size(IconSize::Sm)
                                .tone(TextTone::Secondary),
                        ),
                )
                .child(Divider::horizontal().inset(tokens::SPACE_4))
                .child(
                    HStack::<Msg>::new()
                        .gap(tokens::SPACE_3)
                        .align(CrossAxis::Center)
                        .child(Text::body("来自理与念的问候").tone(TextTone::Primary))
                        .child(
                            Image::decorative(sample_source("mail-attachment-thumb"))
                                .fit(ImageFit::Contain)
                                .width(SizeRule::fixed(tokens::SPACE_9))
                                .height(SizeRule::fixed(tokens::SPACE_8)),
                        ),
                )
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

/// Image 组件：信息性/装饰性构造、全链式可调项、alt 二选一与 `AccessibleName` 规则、作为布局子项。
#[test]
fn image_component_samples_alt_rules_and_contract_shape() {
    // 信息性图像：new(source, alt) + 全部可调项（fit/radius/width/height/on_load/on_error）→ Into<Element>。
    let informational: Element<Msg> = Image::new(sample_source("avatar"), "收件人头像")
        .fit(ImageFit::Contain)
        .radius(tokens::RADIUS_FULL)
        .width(SizeRule::fixed(tokens::SPACE_8))
        .height(SizeRule::hug())
        .on_load(Msg::Compose)
        .on_error(Msg::Send)
        .into();
    informational.validate().expect("信息性 Image 样例合法");
    // 装饰性图像：decorative(source)；作为 HStack 子项（与头像并排）。
    let row: Element<Msg> = HStack::<Msg>::new()
        .child(Image::<Msg>::new(
            sample_source("avatar-2"),
            "第二位收件人头像",
        ))
        .child(Image::<Msg>::decorative(sample_source("decor")))
        .into();
    row.validate().expect("HStack 内 Image 子项合法");
    // 默认（Cover + RADIUS_3 + Hug）也合法：仅给来源与 alt。
    let defaulted: Element<()> = Image::<()>::new(sample_source("plain"), "示例图像").into();
    defaulted.validate().expect("默认 Image 合法");
    // 动态 alt：AccessibleName::new 校验；空/仅空白返回可读 UiError 而不是 panic。
    let err = AccessibleName::new("   ").expect_err("仅空白名称必须失败");
    assert_eq!(err.message(), "可访问名称不能为空或仅空白");
    let name = AccessibleName::new("动态头像名称").expect("非空名称");
    let dynamic: Element<()> = Image::<()>::new(sample_source("dynamic"), name).into();
    dynamic
        .validate()
        .expect("动态 AccessibleName 作为 alt 合法");
    // 空字面量 alt：From<&str> 在构造处 panic（消息「可访问名称不能为空或仅空白」），不会产出缺 alt 的 Image。
    for literal in ["", "   "] {
        let panic = catch_unwind(AssertUnwindSafe(|| {
            let _ = Image::<()>::new(sample_source("empty-alt"), literal);
        }));
        let payload = panic.expect_err("空/仅空白字面量 alt 必须 panic");
        let message = payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap_or("");
        assert!(
            message.contains("可访问名称不能为空或仅空白"),
            "panic 消息应说明可访问名称规则，实际 {message:?}"
        );
    }
    // 非法来源 id（空/仅空白）在构造处返回可读 UiError。
    let bad = ImageSource::from_bytes("   ", 1, vec![0u8; 8]).expect_err("空白来源 id 必须失败");
    assert!(bad.message().contains("ImageSource 的 id"));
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
