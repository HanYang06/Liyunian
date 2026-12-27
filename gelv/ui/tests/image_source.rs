#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::similar_names
)]
//! 图像来源与真实光栅解码：格式按内容识别、元数据/密度变体、透明/sRGB、首帧、限制与拒绝路径。
//!
//! 测试在运行时自己的后台工作池里解码真实编码字节（PNG/JPEG/WebP/GIF），用 `poll_wait`
//! 等待完成，不依赖网络、不读写用户文件，也不 sleep 长时。

use std::time::Duration;

use gelv_ui::geometry::Size;
use gelv_ui::image::{
    ImageBitmap, ImageEvent, ImageFormat, ImageMetadata, ImageRequestOptions, ImageRuntime,
    ImageRuntimeConfig, ImageSource, ImageState, PixelSize,
};
use image::ImageEncoder as _;
use image::codecs::gif::GifEncoder;

const ANIMATED_WEBP: &[u8] = &[
    82, 73, 70, 70, 132, 0, 0, 0, 87, 69, 66, 80, 86, 80, 56, 88, 10, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0,
    3, 0, 0, 65, 78, 73, 77, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 65, 78, 77, 70, 40, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 3, 0, 0, 3, 0, 0, 100, 0, 0, 2, 86, 80, 56, 76, 15, 0, 0, 0, 47, 3, 192, 0, 0, 7, 16,
    253, 143, 254, 7, 34, 162, 255, 1, 0, 65, 78, 77, 70, 40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0,
    3, 0, 0, 100, 0, 0, 0, 86, 80, 56, 76, 15, 0, 0, 0, 47, 3, 192, 0, 0, 7, 16, 209, 255, 254, 7,
    34, 162, 255, 1, 0,
];
const ANIMATED_APNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 4, 0, 0, 0, 4, 8, 6, 0,
    0, 0, 169, 241, 158, 126, 0, 0, 0, 8, 97, 99, 84, 76, 0, 0, 0, 2, 0, 0, 0, 0, 243, 141, 147,
    112, 0, 0, 0, 26, 102, 99, 84, 76, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 1, 0, 10, 0, 0, 87, 114, 3, 225, 0, 0, 0, 21, 73, 68, 65, 84, 120, 156, 99, 252, 207, 192,
    240, 159, 1, 9, 48, 33, 115, 136, 19, 0, 0, 131, 209, 2, 6, 4, 188, 36, 71, 0, 0, 0, 26, 102,
    99, 84, 76, 0, 0, 0, 1, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 10, 0, 0, 204,
    1, 233, 53, 0, 0, 0, 25, 102, 100, 65, 84, 0, 0, 0, 2, 120, 156, 99, 100, 96, 248, 255, 159, 1,
    9, 48, 33, 115, 136, 19, 0, 0, 129, 211, 2, 6, 74, 143, 240, 96, 0, 0, 0, 0, 73, 69, 78, 68,
    174, 66, 96, 130,
];

/// 断言两个 f64 在容差内相等。
fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "期望 {expected}，实际 {actual}"
    );
}

/// 断言逻辑尺寸在容差内相等。
fn assert_logical(metadata: ImageMetadata, width: f64, height: f64) {
    assert_close(metadata.logical_size().width, width);
    assert_close(metadata.logical_size().height, height);
}

/// 默认请求选项（密度 1.0、不限目标像素）。
fn options() -> ImageRequestOptions {
    ImageRequestOptions::new()
}

/// 指定密度的请求选项。
fn density(scale: f32) -> ImageRequestOptions {
    ImageRequestOptions::new()
        .with_density(scale)
        .expect("合法密度")
}

/// 编码一个 RGBA8 PNG。
fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(rgba, width, height, image::ExtendedColorType::Rgba8)
        .expect("PNG 测试编码");
    bytes
}

/// 编码一个纯色 RGBA PNG。
fn solid_png(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..width * height {
        rgba.extend_from_slice(&color);
    }
    encode_png(width, height, &rgba)
}

/// 编码一个 RGB JPEG。
fn encode_jpeg(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95)
        .write_image(rgb, width, height, image::ExtendedColorType::Rgb8)
        .expect("JPEG 测试编码");
    bytes
}

/// 编码一个无损 RGBA WebP。
fn encode_webp(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    image::codecs::webp::WebPEncoder::new_lossless(&mut bytes)
        .write_image(rgba, width, height, image::ExtendedColorType::Rgba8)
        .expect("WebP 测试编码");
    bytes
}

/// 编码一个单帧 GIF。
fn encode_gif(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let frame = image::RgbaImage::from_raw(width, height, rgba.to_vec()).expect("尺寸一致");
    let mut bytes = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut bytes);
        encoder
            .encode_frame(image::Frame::new(frame))
            .expect("GIF 测试编码");
    }
    bytes
}

/// 编码一个两帧 GIF（首帧红、次帧蓝）。
fn encode_animated_gif() -> Vec<u8> {
    let red = image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]));
    let blue = image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 255, 255]));
    let mut bytes = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut bytes);
        encoder
            .encode_frame(image::Frame::new(red))
            .expect("GIF 首帧");
        encoder
            .encode_frame(image::Frame::new(blue))
            .expect("GIF 次帧");
    }
    bytes
}

/// 在默认配置的新运行时里挂载来源并等待解码完成。
fn decode(
    source: ImageSource,
    request: ImageRequestOptions,
) -> (ImageBitmap, ImageMetadata, ImageRuntime) {
    let mut runtime = ImageRuntime::new().expect("创建运行时");
    let handle = runtime.mount(source, request);
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    let poll = runtime.poll_wait(Duration::from_secs(10));
    assert_eq!(poll.completed_jobs(), 1, "应恰好应用一次解码完成");
    assert_eq!(runtime.state(handle), Some(ImageState::Loaded));
    let bitmap = runtime.bitmap(handle).expect("loaded 必须有位图");
    let metadata = runtime.metadata(handle).expect("loaded 必须有元数据");
    (bitmap, metadata, runtime)
}

/// 读取位图中的一个像素。
fn pixel(bitmap: &ImageBitmap, x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * bitmap.width() + x) * 4) as usize;
    let bytes = &bitmap.rgba8()[offset..offset + 4];
    [bytes[0], bytes[1], bytes[2], bytes[3]]
}

/// 判断像素是否以红色为主（用于首帧与 GIF 调色板近似）。
fn is_red(pixel: [u8; 4]) -> bool {
    pixel[0] > 200 && pixel[1] < 80 && pixel[2] < 80
}

#[test]
fn png_rgba_is_preserved_as_straight_srgb_with_metadata() {
    // 半透明红、全透明绿、不透明蓝与四分之一透明灰：直通 alpha 原样保留，不做预乘或 gamma 变换。
    let rgba = vec![255, 0, 0, 128, 0, 255, 0, 0, 1, 2, 3, 255, 4, 5, 6, 64];
    let bytes = encode_png(2, 2, &rgba);
    let source = ImageSource::from_bytes("png", 1, bytes).expect("合法来源");
    let (bitmap, metadata, _runtime) = decode(source, options());
    assert_eq!(bitmap.pixel_size(), PixelSize::new(2, 2));
    assert_eq!(
        bitmap.rgba8(),
        rgba.as_slice(),
        "PNG 像素应逐字节保留直通 alpha 与 sRGB 编码值"
    );
    assert_eq!(metadata.pixel_size(), PixelSize::new(2, 2));
    assert_eq!(metadata.format(), Some(ImageFormat::Png));
    assert_close(f64::from(metadata.density()), 1.0);
    assert_logical(metadata, 2.0, 2.0);
}

#[test]
fn load_event_is_delivered_exactly_once() {
    let source =
        ImageSource::from_bytes("events", 1, solid_png(2, 2, [9, 8, 7, 255])).expect("合法来源");
    let mut runtime = ImageRuntime::new().expect("运行时");
    let handle = runtime.mount(source, options());
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    assert_eq!(runtime.take_event(handle), None, "loading 不交付事件");
    let poll = runtime.poll_wait(Duration::from_secs(10));
    assert_eq!(poll.completed_jobs(), 1);
    assert_eq!(poll.changed_handles(), &[handle]);
    assert_eq!(runtime.take_event(handle), Some(ImageEvent::Load));
    assert_eq!(
        runtime.take_event(handle),
        None,
        "同一请求只交付一次 on_load"
    );
    assert_eq!(runtime.poll().completed_jobs(), 0);
    assert_eq!(runtime.take_event(handle), None, "普通轮询不重复交付事件");
}

#[test]
fn declared_logical_size_and_density_variants_select_by_scale() {
    let one_x = solid_png(2, 2, [255, 0, 0, 255]);
    let two_x = solid_png(4, 4, [0, 0, 255, 255]);
    let source = ImageSource::from_bytes("avatar", 3, one_x)
        .expect("合法来源")
        .with_variant(2.0, two_x)
        .expect("合法变体")
        .with_logical_size(Size::new(24.0, 24.0))
        .expect("合法逻辑尺寸");
    assert_eq!(source.logical_size(), Some(Size::new(24.0, 24.0)));
    assert_eq!(source.density_variants(), vec![1.0, 2.0]);

    // 1.0 需求选择 1x 变体：像素 2×2，逻辑尺寸始终是声明的 24×24，密度是变体的 1.0。
    let (bitmap, metadata, _runtime) = decode(source.clone(), density(1.0));
    assert_eq!(bitmap.pixel_size(), PixelSize::new(2, 2));
    assert_eq!(metadata.format(), Some(ImageFormat::Png));
    assert_close(f64::from(metadata.density()), 1.0);
    assert_logical(metadata, 24.0, 24.0);
    assert!(is_red(pixel(&bitmap, 0, 0)));

    // 1.5 需求选择覆盖它的最小变体 2x：像素 4×4、密度 2.0，逻辑尺寸不变。
    let (bitmap, metadata, _runtime) = decode(source.clone(), density(1.5));
    assert_eq!(bitmap.pixel_size(), PixelSize::new(4, 4));
    assert_close(f64::from(metadata.density()), 2.0);
    assert_logical(metadata, 24.0, 24.0);
    let blue = pixel(&bitmap, 1, 1);
    assert!(
        blue[2] > 200 && blue[0] < 80,
        "应选中 2x 蓝色变体，实际 {blue:?}"
    );

    // 超过最大变体密度时退回最大密度 2.0，不放大像素。
    let (bitmap, metadata, _runtime) = decode(source, density(3.0));
    assert_eq!(bitmap.pixel_size(), PixelSize::new(4, 4));
    assert_close(f64::from(metadata.density()), 2.0);
    assert_logical(metadata, 24.0, 24.0);
}

#[test]
fn jpeg_webp_and_gif_decode_by_content() {
    // JPEG：RGB 纯色经有损编码，尺寸与大致颜色正确。
    let rgb = vec![200u8, 100, 50].repeat(8 * 8);
    let jpeg = encode_jpeg(8, 8, &rgb);
    let (bitmap, metadata, _runtime) = decode(
        ImageSource::from_bytes("jpeg", 1, jpeg).expect("来源"),
        options(),
    );
    assert_eq!(metadata.format(), Some(ImageFormat::Jpeg));
    assert_eq!(bitmap.pixel_size(), PixelSize::new(8, 8));
    let center = pixel(&bitmap, 4, 4);
    assert!(
        (i32::from(center[0]) - 200).abs() < 12,
        "JPEG R 偏差过大: {center:?}"
    );
    assert!(
        (i32::from(center[1]) - 100).abs() < 12,
        "JPEG G 偏差过大: {center:?}"
    );
    assert!(
        (i32::from(center[2]) - 50).abs() < 12,
        "JPEG B 偏差过大: {center:?}"
    );
    assert_eq!(center[3], 255);

    // 无损 WebP：纯色逐字节一致。
    let webp = encode_webp(2, 2, &[10, 20, 30, 255].repeat(4));
    let (bitmap, metadata, _runtime) = decode(
        ImageSource::from_bytes("webp", 1, webp).expect("来源"),
        options(),
    );
    assert_eq!(metadata.format(), Some(ImageFormat::WebP));
    assert_eq!(bitmap.pixel_size(), PixelSize::new(2, 2));
    assert_eq!(pixel(&bitmap, 0, 0), [10, 20, 30, 255]);

    // 单帧 GIF：纯红经调色板编码后仍为红。
    let gif = encode_gif(2, 2, &[255, 0, 0, 255].repeat(4));
    let (bitmap, metadata, _runtime) = decode(
        ImageSource::from_bytes("gif", 1, gif).expect("来源"),
        options(),
    );
    assert_eq!(metadata.format(), Some(ImageFormat::Gif));
    assert_eq!(bitmap.pixel_size(), PixelSize::new(2, 2));
    assert!(is_red(pixel(&bitmap, 0, 0)));
}

#[test]
fn animated_gif_webp_and_apng_only_decode_the_first_frame() {
    // 两帧 GIF：首帧红、次帧蓝；解码结果必须仍是首帧红。
    let (bitmap, metadata, _runtime) = decode(
        ImageSource::from_bytes("anim-gif", 1, encode_animated_gif()).expect("来源"),
        options(),
    );
    assert_eq!(metadata.format(), Some(ImageFormat::Gif));
    assert!(is_red(pixel(&bitmap, 0, 0)), "GIF 只应显示首帧");

    // 两帧动画 WebP（Pillow 生成的首帧红、次帧蓝）：首帧红。
    let (bitmap, metadata, _runtime) = decode(
        ImageSource::from_bytes("anim-webp", 1, ANIMATED_WEBP.to_vec()).expect("来源"),
        options(),
    );
    assert_eq!(metadata.format(), Some(ImageFormat::WebP));
    assert_eq!(bitmap.pixel_size(), PixelSize::new(4, 4));
    assert!(is_red(pixel(&bitmap, 0, 0)), "动画 WebP 只应显示首帧");

    // 两帧 APNG（同一 PNG 内容）：按 PNG 解码，首帧红。
    let (bitmap, metadata, _runtime) = decode(
        ImageSource::from_bytes("anim-apng", 1, ANIMATED_APNG.to_vec()).expect("来源"),
        options(),
    );
    assert_eq!(metadata.format(), Some(ImageFormat::Png));
    assert_eq!(bitmap.pixel_size(), PixelSize::new(4, 4));
    assert!(is_red(pixel(&bitmap, 0, 0)), "APNG 只应显示首帧");
}

#[test]
fn max_pixels_downscales_proportionally_without_changing_logical_size() {
    let source = ImageSource::from_bytes("resize", 1, solid_png(4, 4, [10, 20, 30, 255]))
        .expect("合法来源")
        .with_logical_size(Size::new(4.0, 4.0))
        .expect("合法逻辑尺寸");
    let request = options().with_max_pixels(2, 2).expect("合法像素上限");
    let (bitmap, metadata, runtime) = decode(source.clone(), request);
    assert_eq!(bitmap.pixel_size(), PixelSize::new(2, 2));
    assert_eq!(metadata.pixel_size(), PixelSize::new(2, 2));
    assert_eq!(pixel(&bitmap, 0, 0), [10, 20, 30, 255]);
    assert_logical(metadata, 4.0, 4.0);
    // 请求键包含最大目标像素：同一来源不同选项是不同的缓存条目与请求。
    assert!(runtime.is_cached(&source, request));
    let uncapped = options();
    assert!(!runtime.is_cached(&source, uncapped));

    // 目标盒比来源大时不放大（4×4 保持 4×4）。
    let bigger = options().with_max_pixels(8, 8).expect("合法像素上限");
    let (bitmap, metadata, _runtime) = decode(source, bigger);
    assert_eq!(bitmap.pixel_size(), PixelSize::new(4, 4));
    assert_eq!(metadata.pixel_size(), PixelSize::new(4, 4));
    assert_logical(metadata, 4.0, 4.0);
}

#[test]
fn unsupported_corrupt_and_oversized_sources_become_error() {
    let valid = solid_png(4, 4, [1, 2, 3, 255]);

    // 未知格式（按内容识别，不因为 BMP 能解码就接受）。
    let mut runtime = ImageRuntime::new().expect("运行时");
    let unknown = runtime.mount(
        ImageSource::from_bytes("bmp", 1, b"BM\0\0\0\0\0\0\0\0".to_vec()).expect("来源"),
        options(),
    );
    assert_eq!(runtime.state(unknown), Some(ImageState::Loading));
    runtime.poll_wait(Duration::from_secs(10));
    assert_eq!(runtime.state(unknown), Some(ImageState::Error));
    assert!(runtime.bitmap(unknown).is_none());
    assert_eq!(runtime.take_event(unknown), Some(ImageEvent::Error));
    assert_eq!(runtime.take_event(unknown), None);

    // 被截断的 PNG：解码失败进入 error，不崩溃。
    let corrupt = runtime.mount(
        ImageSource::from_bytes("corrupt", 1, valid[..16].to_vec()).expect("来源"),
        options(),
    );
    runtime.poll_wait(Duration::from_secs(10));
    assert_eq!(runtime.state(corrupt), Some(ImageState::Error));
    assert_eq!(runtime.take_event(corrupt), Some(ImageEvent::Error));

    // 同一个运行时仍然可用：有效来源继续加载。
    let good = runtime.mount(
        ImageSource::from_bytes("good", 1, solid_png(2, 2, [5, 6, 7, 255])).expect("来源"),
        options(),
    );
    runtime.poll_wait(Duration::from_secs(10));
    assert_eq!(runtime.state(good), Some(ImageState::Loaded));

    // 解码限制：4×4 超过 2×2/4 像素的上限，直接 error；2×2 在上限内可加载。
    let mut limited = ImageRuntime::with_config(ImageRuntimeConfig::new().with_decode_limits(2, 4))
        .expect("合法配置");
    let too_large = limited.mount(
        ImageSource::from_bytes("too-large", 1, valid.clone()).expect("来源"),
        options(),
    );
    limited.poll_wait(Duration::from_secs(10));
    assert_eq!(limited.state(too_large), Some(ImageState::Error));
    let within = limited.mount(
        ImageSource::from_bytes("within", 1, solid_png(2, 2, [5, 6, 7, 255])).expect("来源"),
        options(),
    );
    limited.poll_wait(Duration::from_secs(10));
    assert_eq!(limited.state(within), Some(ImageState::Loaded));

    // 编码字节数上限：任何解码前就拒绝。
    let mut tiny = ImageRuntime::with_config(ImageRuntimeConfig::new().with_max_source_bytes(8))
        .expect("合法配置");
    let too_many_bytes = tiny.mount(
        ImageSource::from_bytes("too-many-bytes", 1, valid).expect("来源"),
        options(),
    );
    tiny.poll_wait(Duration::from_secs(10));
    assert_eq!(tiny.state(too_many_bytes), Some(ImageState::Error));
}

#[test]
fn predecoded_source_is_loaded_immediately_without_worker() {
    let pixels = vec![1u8, 2, 3, 255, 4, 5, 6, 128, 7, 8, 9, 255, 10, 11, 12, 0];
    let bitmap = ImageBitmap::from_rgba8(2, 2, pixels.clone()).expect("合法位图");
    let source = ImageSource::from_decoded("decoded", 1, bitmap, 2.0).expect("合法来源");
    let mut runtime = ImageRuntime::new().expect("运行时");
    let handle = runtime.mount(source.clone(), options());
    assert_eq!(
        runtime.state(handle),
        Some(ImageState::Loaded),
        "预解码来源应直接 loaded"
    );
    assert_eq!(runtime.take_event(handle), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(handle), None);
    let bitmap = runtime.bitmap(handle).expect("位图");
    assert_eq!(bitmap.rgba8(), pixels.as_slice());
    let metadata = runtime.metadata(handle).expect("元数据");
    assert_eq!(metadata.format(), None);
    assert_eq!(metadata.pixel_size(), PixelSize::new(2, 2));
    assert_close(f64::from(metadata.density()), 2.0);
    assert_logical(metadata, 1.0, 1.0);
    assert!(runtime.is_cached(&source, options()));
    assert_eq!(runtime.poll().completed_jobs(), 0, "预解码不经过工作池");
}
