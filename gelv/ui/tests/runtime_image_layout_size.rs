#![allow(clippy::doc_markdown)]
//! 真实窗口（ViewHost::run）错误路径：布局容器内图像叶既无 width/height 规则、来源也无固有逻辑尺寸
//! 且无缓存元数据时，首帧 lowering 返回可读 UiError「Image 无法确定布局盒子：请给 width/height 或提供
//! 带固有尺寸的来源」并结束宿主（与根图像首帧 resolve_box 失败同一时机）。一个测试二进制只启动一次应用。

use std::sync::Arc;

use gelv_theme::ThemeProfile;
use gelv_ui::image::{ImageSource, ImageView};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing;
use gelv_ui::{Element, HStack, ManualClock, MessageSender, Theme, ViewHost};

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

#[test]
fn image_leaf_without_size_or_intrinsic_reports_readable_error_and_ends_host() {
    let theme = light_theme();
    // PNG 字节未声明逻辑尺寸（with_logical_size 未调用），运行时尚无缓存元数据，ImageView 未设宽高。
    let source =
        ImageSource::from_bytes("leaf-unknown-size", 1, png_solid(16, 16, [255, 0, 0, 255]))
            .expect("合法来源");
    let view_source = source.clone();
    let host = ViewHost::<u8, ()>::new(
        theme,
        0,
        move |_state: &u8| {
            Element::<()>::from(
                HStack::new().child(ImageView::new(view_source.clone(), "无尺寸图像")),
            )
        },
        |_state: &mut u8, _message: (), _sender: &MessageSender<()>| {},
    )
    .with_reduced_motion(ReducedMotion::Full)
    .with_clock(Arc::new(ManualClock::new()));
    let error = host
        .run()
        .expect_err("缺少尺寸与固有尺寸的图像叶必须在首帧报告可读错误");
    assert_eq!(
        error.message(),
        "Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源"
    );
}
