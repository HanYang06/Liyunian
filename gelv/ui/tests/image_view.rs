#![allow(clippy::doc_markdown, clippy::needless_pass_by_value)]
//! 公开低层图像元素原语 ImageView 的纯 CPU 形状测试：构造器与链式入口、Info/装饰性校验、非 Send 消息、
//! AccessibleName 空名拒绝、作为布局容器子项/根元素的 Element 校验与转换（不打开窗口）。

use std::panic::{AssertUnwindSafe, catch_unwind};

use gelv_theme::ThemeProfile;
use gelv_ui::box_model::{FillWeight, SizeRule};
use gelv_ui::geometry::Size;
use gelv_ui::image::{ImageSource, ImageView};
use gelv_ui::testing;
use gelv_ui::{
    AccessibleName, Adaptive, Box, Element, Grid, GridTrack, HStack, SplitDirection, SplitPane,
    SplitRatio, SplitState, Theme, tokens,
};

/// 仓库真实主题（light）。
fn light_theme() -> Theme {
    testing::repository_theme(ThemeProfile::Light).expect("真实主题")
}

/// 编码纯色 RGBA PNG。
fn png_solid(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    use image::ImageEncoder as _;
    let rgba = color.repeat((width * height) as usize);
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .expect("PNG 编码");
    bytes
}

fn source() -> ImageSource {
    ImageSource::from_bytes("view-public", 1, png_solid(32, 20, [255, 0, 0, 255]))
        .expect("合法来源")
        .with_logical_size(Size::new(32.0, 20.0))
        .expect("合法逻辑尺寸")
}

/// 非 Send 消息（含 Rc）：ImageView 只要求 M: Clone + 'static，与 Element/布局容器一致。
#[derive(Clone)]
#[allow(dead_code)]
enum LocalMsg {
    Loaded(std::rc::Rc<u32>),
    Failed,
}

#[test]
fn image_view_public_construction_validation_and_container_shapes() {
    let _theme = light_theme();
    let src = source();
    // 1) 信息性图像：new(source, alt) + 全部可调入口 + Into<Element>。
    let informative: ImageView<()> = ImageView::new(src.clone(), "红色示例")
        .fit(gelv_ui::image::ImageFit::Contain)
        .radius(tokens::RADIUS_5)
        .width(SizeRule::fixed(tokens::SPACE_8))
        .height(SizeRule::hug())
        .on_load(())
        .on_error(());
    let element: Element<()> = informative.into();
    element.validate().expect("信息性图像通过 Element 校验");

    // 2) 装饰性图像：decorative(source) 语义隐藏；默认 fit/radius/尺寸规则。
    let decorative: Element<()> = ImageView::<()>::decorative(src.clone())
        .fit(gelv_ui::image::ImageFit::Original)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_7))
        .into();
    decorative.validate().expect("装饰性图像通过 Element 校验");

    // 3) 作为根元素与布局容器子项的形状：HStack / Grid / Adaptive / SplitPane 校验通过。
    let row: Element<()> = HStack::new()
        .child(ImageView::<()>::new(src.clone(), "行内图像"))
        .child(ImageView::<()>::decorative(src.clone()))
        .into();
    row.validate().expect("HStack 内图像子项通过校验");
    let grid: Element<()> = Grid::new()
        .columns([GridTrack::auto(), GridTrack::fixed(tokens::SPACE_10)])
        .child(ImageView::<()>::decorative(src.clone()))
        .into();
    grid.validate().expect("Grid 内图像子项通过校验");
    let adaptive: Element<()> = Adaptive::new()
        .compact(ImageView::<()>::decorative(src.clone()))
        .medium(HStack::new().child(ImageView::<()>::new(src.clone(), "中屏图像")))
        .expanded(Box::new().background(tokens::BG_CANVAS))
        .into();
    adaptive.validate().expect("Adaptive 方案内图像通过校验");
    let split: Element<()> = SplitPane::new(
        SplitDirection::Horizontal,
        SplitState::new(SplitRatio::HALF),
    )
    .first(ImageView::<()>::decorative(src.clone()))
    .second(ImageView::<()>::new(src.clone(), "右窗格图像"))
    .into();
    split.validate().expect("SplitPane 窗格内图像通过校验");

    // 4) 非 Send 消息类型同样可构造（消息只要求 Clone + 'static）。
    let local: Element<LocalMsg> = HStack::new()
        .child(
            ImageView::new(src.clone(), "本地消息图像")
                .on_load(LocalMsg::Loaded(std::rc::Rc::new(1)))
                .on_error(LocalMsg::Failed),
        )
        .into();
    local.validate().expect("非 Send 消息的图像元素通过校验");
    let _ = src;
}

#[test]
fn image_view_alt_uses_accessible_name_rules() {
    // 动态 alt 经 AccessibleName 校验：空/仅空白才失败并给出可读错误，非空原样保留。
    let err = AccessibleName::new("   ").expect_err("仅空白名称必须失败");
    assert_eq!(err.message(), "可访问名称不能为空或仅空白");
    let name = AccessibleName::new("  装饰文字  ").expect("非空名称");
    let ok: Element<()> = ImageView::<()>::new(source(), name).into();
    ok.validate()
        .expect("非空 AccessibleName 作为 alt 通过校验");
    // 空字面量在 From<&str> 处 panic（消息与 AccessibleName 一致），不会构造出缺 alt 的 ImageView。
    let panicked = catch_unwind(AssertUnwindSafe(|| {
        let _ = ImageView::<()>::new(source(), "");
    }));
    let payload = panicked.expect_err("空字面量 alt 必须 panic");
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
