#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::float_cmp
)]
//! 图像节点真实窗口绘制：PNG/JPEG/WebP/GIF 首帧/SVG 的颜色与透明混合、Cover/Contain/Original
//! 内容矩形与像素、圆角裁剪、祖先裁剪、100%/200% 密度清晰度与浅/深主题下的像素不变性。
//!
//! 一个测试二进制只启动一次真实 GPUI 会话（一个测试函数内顺序执行全部脚本步骤）；探针坐标取自
//! 截图读回的物理像素 border_box/content_box，不依赖系统 DPI 的具体数值。

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::geometry::{Point, Rect, Size};
use gelv_ui::image::{ImageFit, ImageFormat, ImageSource, ImageState};
use gelv_ui::testing::{
    self, CapturedImage, ImagePaintItem, ImageRenderCapture, ImageRunStep, PixelRect,
};
use gelv_ui::{Box, Theme, UiScale, tokens};

/// 仓库真实主题。
fn theme(profile: ThemeProfile) -> Theme {
    testing::repository_theme(profile).expect("真实主题可准备")
}

/// 取语义颜色 token 的 sRGB 8 位值。
fn rgb_of(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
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

/// 编码 8×4 左右分色 PNG（左半红、右半蓝），配合声明逻辑尺寸 80×40 使用。
fn png_split() -> Vec<u8> {
    use image::ImageEncoder as _;
    let mut rgba = Vec::with_capacity(8 * 4 * 4);
    for y in 0..4 {
        for x in 0..8 {
            let _ = y;
            if x < 4 {
                rgba.extend_from_slice(&[255, 0, 0, 255]);
            } else {
                rgba.extend_from_slice(&[0, 0, 255, 255]);
            }
        }
    }
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&rgba, 8, 4, image::ExtendedColorType::Rgba8)
        .expect("PNG 编码");
    bytes
}

/// 编码纯色 RGB JPEG。
fn jpeg_solid(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
    use image::ImageEncoder as _;
    let rgb = color.repeat((width * height) as usize);
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95)
        .write_image(&rgb, width, height, image::ExtendedColorType::Rgb8)
        .expect("JPEG 编码");
    bytes
}

/// 编码纯色无损 RGBA WebP。
fn webp_solid(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    use image::ImageEncoder as _;
    let rgba = color.repeat((width * height) as usize);
    let mut bytes = Vec::new();
    image::codecs::webp::WebPEncoder::new_lossless(&mut bytes)
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .expect("WebP 编码");
    bytes
}

/// 编码纯色单帧 GIF。
fn gif_solid(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    let rgba = color.repeat((width * height) as usize);
    let frame = image::RgbaImage::from_raw(width, height, rgba).expect("尺寸一致");
    let mut bytes = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
        encoder
            .encode_frame(image::Frame::new(frame))
            .expect("GIF 编码");
    }
    bytes
}

/// 40×40 受限 SVG：左半品红、右半青。
fn svg_split() -> &'static str {
    "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='40' viewBox='0 0 40 40'><rect width='20' height='40' fill='#ff00ff'/><rect x='20' width='20' height='40' fill='#00ffff'/></svg>"
}

/// 构造来源（id + version 1）。
fn source(id: &str, bytes: Vec<u8>) -> ImageSource {
    ImageSource::from_bytes(id, 1, bytes).expect("合法来源")
}

/// 构造指定盒子的图像项（默认 Cover、装饰性）。
fn item(source: ImageSource, x: f64, y: f64, width: f64, height: f64) -> ImagePaintItem {
    let mut item = ImagePaintItem::new(source, Point::new(x, y));
    item.width = Some(width);
    item.height = Some(height);
    item
}

/// 取像素 RGBA。
fn pix(image: &CapturedImage, x: i32, y: i32) -> [u8; 4] {
    image
        .pixel(x as u32, y as u32)
        .unwrap_or_else(|| panic!("像素 ({x},{y}) 应在截图内"))
}

/// 断言像素 RGB 在容差内等于期望值（忽略 alpha）。
fn assert_rgb(
    capture: &ImageRenderCapture,
    x: i32,
    y: i32,
    expected: [u8; 3],
    tolerance: u8,
    context: &str,
) {
    let actual = pix(&capture.image, x, y);
    let close = actual[..3]
        .iter()
        .zip(expected.iter())
        .all(|(actual, expected)| actual.abs_diff(*expected) <= tolerance);
    assert!(
        close,
        "{context}：像素 ({x},{y}) 期望 RGB {expected:?}（容差 {tolerance}），实际 {actual:?}"
    );
}

/// 断言像素 RGBA 各通道在容差内等于期望值。
fn assert_rgba(
    capture: &ImageRenderCapture,
    x: i32,
    y: i32,
    expected: [u8; 4],
    tolerance: u8,
    context: &str,
) {
    let actual = pix(&capture.image, x, y);
    let close = actual
        .iter()
        .zip(expected.iter())
        .all(|(actual, expected)| actual.abs_diff(*expected) <= tolerance);
    assert!(
        close,
        "{context}：像素 ({x},{y}) 期望 RGBA {expected:?}（容差 {tolerance}），实际 {actual:?}"
    );
}

/// sRGB 编码值 source-over：src（直通 alpha）叠在不透明背景上。
fn blend_over(src: [u8; 3], alpha: u8, bg: [u8; 3]) -> [u8; 3] {
    let a = f64::from(alpha) / 255.0;
    let mix = |s: u8, b: u8| (f64::from(s) * a + f64::from(b) * (1.0 - a)).round() as u8;
    [mix(src[0], bg[0]), mix(src[1], bg[1]), mix(src[2], bg[2])]
}

/// 取某个捕获（按名称）。
fn capture<'a>(captures: &'a [ImageRenderCapture], name: &str) -> &'a ImageRenderCapture {
    captures
        .iter()
        .find(|capture| capture.name == name)
        .unwrap_or_else(|| panic!("缺少截图 {name}"))
}

/// 断言物理像素矩形相等。
fn assert_rect(actual: PixelRect, expected: (i32, i32, i32, i32), context: &str) {
    assert_eq!(
        (actual.x, actual.y, actual.width, actual.height),
        expected,
        "{context}：物理矩形不符"
    );
}

#[test]
fn image_nodes_paint_formats_fit_radius_scale_and_theme() {
    let light_theme = theme(ThemeProfile::Light);
    let dark_theme = theme(ThemeProfile::Dark);
    let canvas_light = rgb_of(&light_theme, tokens::BG_CANVAS);
    let canvas_dark = rgb_of(&dark_theme, tokens::BG_CANVAS);
    let scene = Box::new().background(tokens::BG_CANVAS);

    // 来源：四种光栅格式各一、半透明 PNG、分色 PNG、分色 SVG。
    let png_red = source("png-red", png_solid(8, 8, [255, 0, 0, 255]));
    let png_semi = source("png-semi", png_solid(8, 8, [0, 0, 255, 128]));
    let jpeg_green = source("jpeg-green", jpeg_solid(8, 8, [0, 200, 0]));
    let webp_blue = source("webp-blue", webp_solid(8, 8, [0, 0, 255, 255]));
    let gif_yellow = source("gif-yellow", gif_solid(8, 8, [255, 220, 0, 255]));
    let svg = source("svg-split", svg_split().as_bytes().to_vec());
    let split = source("split", png_split())
        .with_logical_size(Size::new(80.0, 40.0))
        .expect("声明逻辑尺寸");

    // 第一行（y=20）：格式与透明混合；第二行（y=100）：适合模式、圆角、直角与祖先裁剪。
    let mut items = vec![
        item(png_red.clone(), 20.0, 20.0, 40.0, 40.0),
        item(png_semi, 80.0, 20.0, 40.0, 40.0),
        item(jpeg_green, 140.0, 20.0, 40.0, 40.0),
        item(webp_blue, 200.0, 20.0, 40.0, 40.0),
        item(gif_yellow, 260.0, 20.0, 40.0, 40.0),
        item(svg.clone(), 320.0, 20.0, 40.0, 40.0),
    ];
    let mut cover = item(split.clone(), 20.0, 100.0, 80.0, 80.0);
    cover.fit = ImageFit::Cover;
    items.push(cover);
    let mut contain = item(split.clone(), 120.0, 100.0, 80.0, 80.0);
    contain.fit = ImageFit::Contain;
    items.push(contain);
    let mut original = item(split, 220.0, 100.0, 160.0, 160.0);
    original.fit = ImageFit::Original;
    items.push(original);
    let mut rounded = item(png_red.clone(), 420.0, 100.0, 64.0, 64.0);
    rounded.radius = Some(tokens::RADIUS_4);
    items.push(rounded);
    items.push(item(png_red.clone(), 500.0, 100.0, 64.0, 64.0));
    let mut clipped = item(png_red.clone(), 580.0, 100.0, 64.0, 64.0);
    clipped.clip = Some(Rect::new(580.0, 100.0, 20.0, 64.0));
    items.push(clipped);

    let steps = vec![
        ImageRunStep::Theme {
            theme: light_theme,
            ui_scale: UiScale::ONE,
        },
        ImageRunStep::Show {
            scene: scene.clone(),
            items: items.clone(),
        },
        ImageRunStep::WaitSettled,
        ImageRunStep::Capture("light".to_string()),
        ImageRunStep::Theme {
            theme: dark_theme,
            ui_scale: UiScale::ONE,
        },
        ImageRunStep::Show {
            scene: scene.clone(),
            items: items.clone(),
        },
        ImageRunStep::Capture("dark".to_string()),
        // 100% / 200%：同一 40×40 逻辑盒里的 SVG（40×40 固有尺寸）与 PNG（40×40 像素）。
        ImageRunStep::Theme {
            theme: theme(ThemeProfile::Light),
            ui_scale: UiScale::ONE,
        },
        ImageRunStep::Show {
            scene: scene.clone(),
            items: vec![
                item(svg.clone(), 20.0, 20.0, 40.0, 40.0),
                item(png_red, 100.0, 20.0, 40.0, 40.0),
            ],
        },
        ImageRunStep::WaitSettled,
        ImageRunStep::Capture("scale-1x".to_string()),
        ImageRunStep::Theme {
            theme: theme(ThemeProfile::Light),
            ui_scale: UiScale::new(2.0).expect("合法缩放"),
        },
        ImageRunStep::Show {
            scene,
            items: vec![
                item(svg, 20.0, 20.0, 40.0, 40.0),
                item(
                    source("png-red", png_solid(8, 8, [255, 0, 0, 255])),
                    100.0,
                    20.0,
                    40.0,
                    40.0,
                ),
            ],
        },
        ImageRunStep::WaitSettled,
        ImageRunStep::Capture("scale-2x".to_string()),
    ];
    let session = testing::run_image_script(steps).expect("图像绘制脚本");
    let light = capture(&session.captures, "light");
    let dark = capture(&session.captures, "dark");
    let scale_1x = capture(&session.captures, "scale-1x");
    let scale_2x = capture(&session.captures, "scale-2x");

    assert_eq!(light.items.len(), 12);
    assert_eq!(light.profile, "light");
    assert_eq!(dark.profile, "dark");
    for item in &light.items {
        assert_eq!(item.state, ImageState::Loaded, "全部来源应已载入");
    }

    // ---- 格式颜色 ----
    let box0 = light.items[0].border_box;
    assert_rgba(
        light,
        box0.x + box0.width / 2,
        box0.y + box0.height / 2,
        [255, 0, 0, 255],
        2,
        "PNG 纯红",
    );
    let box1 = light.items[1].border_box;
    let expected_semi = blend_over([0, 0, 255], 128, canvas_light);
    assert_rgba(
        light,
        box1.x + box1.width / 2,
        box1.y + box1.height / 2,
        [expected_semi[0], expected_semi[1], expected_semi[2], 255],
        2,
        "半透明 PNG 与背景 sRGB source-over",
    );
    let box2 = light.items[2].border_box;
    let jpeg_pixel = pix(
        &light.image,
        box2.x + box2.width / 2,
        box2.y + box2.height / 2,
    );
    assert!(
        jpeg_pixel[1] > 160 && jpeg_pixel[0] < 40 && jpeg_pixel[2] < 40 && jpeg_pixel[3] == 255,
        "JPEG 纯绿：{jpeg_pixel:?}"
    );
    let box3 = light.items[3].border_box;
    assert_rgba(
        light,
        box3.x + box3.width / 2,
        box3.y + box3.height / 2,
        [0, 0, 255, 255],
        2,
        "WebP 纯蓝",
    );
    let box4 = light.items[4].border_box;
    assert_rgb(
        light,
        box4.x + box4.width / 2,
        box4.y + box4.height / 2,
        [255, 220, 0],
        8,
        "GIF 首帧纯黄",
    );
    let format_of = |index: usize| light.items[index].format;
    assert_eq!(format_of(0), Some(ImageFormat::Png));
    assert_eq!(format_of(2), Some(ImageFormat::Jpeg));
    assert_eq!(format_of(3), Some(ImageFormat::WebP));
    assert_eq!(format_of(4), Some(ImageFormat::Gif));
    assert_eq!(format_of(5), Some(ImageFormat::Svg));

    // SVG：40×40 左半品红、右半青（边界在物理 x = box.x + 20）。
    let svg_box = light.items[5].border_box;
    assert_rect(svg_box, (320, 20, 40, 40), "SVG 盒子");
    assert_rgb(
        light,
        svg_box.x + 10,
        svg_box.y + 20,
        [255, 0, 255],
        2,
        "SVG 左半品红",
    );
    assert_rgb(
        light,
        svg_box.x + 30,
        svg_box.y + 20,
        [0, 255, 255],
        2,
        "SVG 右半青",
    );
    assert_eq!(
        light.items[5]
            .pixel_size
            .map(|size| (size.width(), size.height())),
        Some((40, 40))
    );
    assert_eq!(
        light.items[5]
            .content_box
            .map(|rect| (rect.x, rect.y, rect.width, rect.height)),
        Some((320, 20, 40, 40))
    );

    // 子项之间的背景 = color.bg.canvas。
    assert_rgb(light, 70, 40, canvas_light, 2, "格式行之间的背景");

    // ---- Cover / Contain / Original 内容矩形与像素 ----
    // Cover：80×80 盒、80×40 固有 → 内容 160×80 居中于 (-40, 0)，左右各溢出 40，裁剪到盒内。
    let cover_box = light.items[6].border_box;
    assert_rect(cover_box, (20, 100, 80, 80), "Cover 盒子");
    assert_eq!(
        light.items[6]
            .content_box
            .map(|rect| (rect.x, rect.y, rect.width, rect.height)),
        Some((-20, 100, 160, 80)),
        "Cover 内容矩形（超出盒子）"
    );
    assert_rgb(light, 30, 140, [255, 0, 0], 2, "Cover 左半红");
    assert_rgb(light, 80, 140, [0, 0, 255], 2, "Cover 右半蓝");
    assert_rgb(light, 19, 140, canvas_light, 2, "Cover 盒外左侧不画");
    assert_rgb(light, 100, 140, canvas_light, 2, "Cover 盒外右侧不画");

    // Contain：80×80 盒、80×40 固有 → 内容 80×40 居中于 (0, 20)，上下留背景。
    let contain_box = light.items[7].border_box;
    assert_rect(contain_box, (120, 100, 80, 80), "Contain 盒子");
    assert_eq!(
        light.items[7]
            .content_box
            .map(|rect| (rect.x, rect.y, rect.width, rect.height)),
        Some((120, 120, 80, 40)),
        "Contain 内容矩形"
    );
    assert_rgb(light, 140, 110, canvas_light, 2, "Contain 上方留空");
    assert_rgb(light, 140, 140, [255, 0, 0], 2, "Contain 左半红");
    assert_rgb(light, 180, 140, [0, 0, 255], 2, "Contain 右半蓝");
    assert_rgb(light, 140, 170, canvas_light, 2, "Contain 下方留空");

    // Original：160×160 盒、80×40 固有 → 不放大，内容 80×40 居中于 (40, 60)。
    let original_box = light.items[8].border_box;
    assert_rect(original_box, (220, 100, 160, 160), "Original 盒子");
    assert_eq!(
        light.items[8]
            .content_box
            .map(|rect| (rect.x, rect.y, rect.width, rect.height)),
        Some((260, 160, 80, 40)),
        "Original 内容矩形（不放大）"
    );
    assert_rgb(light, 230, 180, canvas_light, 2, "Original 内容左侧留空");
    assert_rgb(light, 270, 180, [255, 0, 0], 2, "Original 左半红");
    assert_rgb(light, 320, 180, [0, 0, 255], 2, "Original 右半蓝");
    assert_rgb(light, 300, 110, canvas_light, 2, "Original 内容上方留空");

    // ---- 圆角裁剪 ----
    let rounded_box = light.items[9].border_box;
    assert_rect(rounded_box, (420, 100, 64, 64), "圆角盒子");
    assert_rgb(light, 420, 100, canvas_light, 3, "圆角外左上角不画内容");
    assert_rgb(light, 452, 132, [255, 0, 0], 2, "圆角内中心画内容");
    assert_rgb(light, 424, 104, [255, 0, 0], 24, "圆角内近角像素");
    assert_rgb(light, 452, 100, [255, 0, 0], 2, "圆角直边中点画内容");
    // 直角盒子：左上角与中心都是内容。
    let square_box = light.items[10].border_box;
    assert_rgb(
        light,
        square_box.x + 4,
        square_box.y + 4,
        [255, 0, 0],
        2,
        "直角盒子近左上角（内缩 4px）",
    );
    assert_rgb(
        light,
        square_box.x + 32,
        square_box.y + 32,
        [255, 0, 0],
        2,
        "直角盒子中心",
    );

    // ---- 祖先裁剪 ----
    let clipped_box = light.items[11].border_box;
    assert_rect(clipped_box, (580, 100, 64, 64), "裁剪盒子");
    assert_rgb(light, 590, 130, [255, 0, 0], 2, "裁剪内画内容");
    assert_rgb(light, 610, 130, canvas_light, 2, "裁剪外不画内容");
    assert_rgb(light, 640, 130, canvas_light, 2, "裁剪外右侧不画内容");

    // ---- 深色主题：图像像素与几何不变，半透明像素在深色背景上重新混合 ----
    assert_eq!(light.items.len(), dark.items.len());
    for (index, (light_item, dark_item)) in light.items.iter().zip(&dark.items).enumerate() {
        assert_eq!(light_item.state, dark_item.state, "第 {index} 项状态应不变");
        assert_eq!(
            light_item.border_box, dark_item.border_box,
            "第 {index} 项盒子不随主题变"
        );
        assert_eq!(
            light_item.content_box, dark_item.content_box,
            "第 {index} 项内容矩形不随主题变"
        );
        assert_eq!(
            light_item.pixel_size, dark_item.pixel_size,
            "第 {index} 项像素尺寸不随主题变"
        );
    }
    assert_rgba(
        dark,
        box0.x + box0.width / 2,
        box0.y + box0.height / 2,
        [255, 0, 0, 255],
        2,
        "深色下 PNG 纯红不变",
    );
    let expected_dark_semi = blend_over([0, 0, 255], 128, canvas_dark);
    assert_rgba(
        dark,
        box1.x + box1.width / 2,
        box1.y + box1.height / 2,
        [
            expected_dark_semi[0],
            expected_dark_semi[1],
            expected_dark_semi[2],
            255,
        ],
        2,
        "深色下半透明 PNG 与深色背景混合",
    );
    assert_rgb(
        dark,
        svg_box.x + 10,
        svg_box.y + 20,
        [255, 0, 255],
        2,
        "深色下 SVG 左半不变",
    );
    assert_rgb(
        dark,
        svg_box.x + 30,
        svg_box.y + 20,
        [0, 255, 255],
        2,
        "深色下 SVG 右半不变",
    );
    assert_rgb(dark, 70, 40, canvas_dark, 2, "深色背景颜色");

    // ---- 100% vs 200%：SVG 按目标像素重新栅格化，PNG 保持源像素 ----
    assert_eq!(scale_1x.items.len(), 2);
    assert_eq!(scale_2x.items.len(), 2);
    let svg_1x = scale_1x.items[0].border_box;
    assert_rect(svg_1x, (20, 20, 40, 40), "100% SVG 盒子");
    assert_eq!(
        scale_1x.items[0]
            .pixel_size
            .map(|size| (size.width(), size.height())),
        Some((40, 40)),
        "100% SVG 栅格像素"
    );
    assert_eq!(scale_1x.items[0].format, Some(ImageFormat::Svg));
    assert_rgb(
        scale_1x,
        svg_1x.x + 10,
        svg_1x.y + 20,
        [255, 0, 255],
        2,
        "100% SVG 左半",
    );
    assert_rgb(
        scale_1x,
        svg_1x.x + 30,
        svg_1x.y + 20,
        [0, 255, 255],
        2,
        "100% SVG 右半",
    );
    assert_eq!(
        scale_1x.items[1]
            .pixel_size
            .map(|size| (size.width(), size.height())),
        Some((8, 8)),
        "100% PNG 像素（源 8×8）"
    );
    let svg_2x = scale_2x.items[0].border_box;
    assert_rect(svg_2x, (40, 40, 80, 80), "200% SVG 盒子");
    assert_eq!(
        scale_2x.items[0]
            .pixel_size
            .map(|size| (size.width(), size.height())),
        Some((80, 80)),
        "200% SVG 按密度栅格化为 80×80"
    );
    assert_eq!(scale_2x.items[0].format, Some(ImageFormat::Svg));
    assert_rgb(
        scale_2x,
        svg_2x.x + 20,
        svg_2x.y + 40,
        [255, 0, 255],
        2,
        "200% SVG 左半",
    );
    assert_rgb(
        scale_2x,
        svg_2x.x + 60,
        svg_2x.y + 40,
        [0, 255, 255],
        2,
        "200% SVG 右半",
    );
    assert_rgb(
        scale_2x,
        svg_2x.x + 39,
        svg_2x.y + 40,
        [255, 0, 255],
        2,
        "200% SVG 边界左像素",
    );
    assert_rgb(
        scale_2x,
        svg_2x.x + 40,
        svg_2x.y + 40,
        [0, 255, 255],
        2,
        "200% SVG 边界右像素",
    );
    let png_2x = scale_2x.items[1].border_box;
    assert_rect(png_2x, (200, 40, 80, 80), "200% PNG 盒子");
    assert_eq!(
        scale_2x.items[1]
            .pixel_size
            .map(|size| (size.width(), size.height())),
        Some((8, 8)),
        "200% 下 PNG 仍为源像素 8×8"
    );
    assert_rgb(
        scale_2x,
        png_2x.x + 40,
        png_2x.y + 40,
        [255, 0, 0],
        2,
        "200% PNG 中心红色",
    );
}
