#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::similar_names
)]
//! 受限静态 SVG 子集：形状/路径/渐变/变换/透明度/clipPath/本地 use 的像素断言、密度与目标像素、
//! 运行时集成（事件/缓存/合并/取消/失败记录）以及恶意/非法 SVG 的拒绝与运行时恢复。
//!
//! 全部 SVG 文本内联在测试里，经 ImageSource::from_bytes 进入同一 ImageRuntime 工作池栅格化；
//! 不读文件、不联网、不 sleep 长时（带超时的条件变量与 poll_wait 驱动）。

use std::time::{Duration, Instant};

use gelv_ui::geometry::Size;
use gelv_ui::image::{
    ImageBitmap, ImageDecodeGate, ImageEvent, ImageFormat, ImageHandle, ImageMetadata,
    ImageRequestOptions, ImageRuntime, ImageRuntimeConfig, ImageSource, ImageState, PixelSize,
};

/// 等待后台完成/闸门的宽松上限（只用来防死锁，不是测试延时）。
const TIMEOUT: Duration = Duration::from_secs(10);

/// 8×8 全红 SVG（默认固有尺寸 8×8）。
const RED_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8' viewBox='0 0 8 8'><rect width='8' height='8' fill='#ff0000'/></svg>";

/// 8×8 全绿 SVG。
const GREEN_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8' viewBox='0 0 8 8'><rect width='8' height='8' fill='#00ff00'/></svg>";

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

/// 用指定 id/version 与字节内容构造来源。
fn source(id: &str, version: u64, bytes: &[u8]) -> ImageSource {
    ImageSource::from_bytes(id, version, bytes.to_vec()).expect("合法来源")
}

/// 由文本构造 SVG 来源（1x 变体）。
fn svg_source(id: &str, svg: &str) -> ImageSource {
    source(id, 1, svg.as_bytes())
}

/// 句柄是否已经不再 Loading（None 表示已卸载）。
fn settled(state: Option<ImageState>) -> bool {
    !matches!(state, Some(ImageState::Loading))
}

/// 反复以短超时 poll，直到所有句柄不再 Loading，或超过总时限；返回是否全部落定。
fn wait_settled(runtime: &mut ImageRuntime, handles: &[ImageHandle], timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if handles.iter().all(|handle| settled(runtime.state(*handle))) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        runtime.poll_wait(Duration::from_millis(50));
    }
}

/// 取一个像素的直通 alpha RGBA8。
fn pixel_at(bitmap: &ImageBitmap, x: u32, y: u32) -> [u8; 4] {
    assert!(
        x < bitmap.pixel_size().width() && y < bitmap.pixel_size().height(),
        "像素 ({x},{y}) 超出 {:?}",
        bitmap.pixel_size()
    );
    let width = bitmap.pixel_size().width();
    let index = ((y * width + x) * 4) as usize;
    let rgba = bitmap.rgba8();
    [
        rgba[index],
        rgba[index + 1],
        rgba[index + 2],
        rgba[index + 3],
    ]
}

/// 断言像素各通道在容差内等于期望值。
fn assert_pixel_near(
    bitmap: &ImageBitmap,
    x: u32,
    y: u32,
    expected: [u8; 4],
    tolerance: u8,
    context: &str,
) {
    let actual = pixel_at(bitmap, x, y);
    let close = actual
        .iter()
        .zip(expected.iter())
        .all(|(actual, expected)| actual.abs_diff(*expected) <= tolerance);
    assert!(
        close,
        "{context}：像素 ({x},{y}) 期望 {expected:?}（容差 {tolerance}），实际 {actual:?}"
    );
}

/// 断言像素各通道在容差 2 内等于期望值（抗锯齿边界允许舍入误差）。
fn assert_pixel(bitmap: &ImageBitmap, x: u32, y: u32, expected: [u8; 4], context: &str) {
    assert_pixel_near(bitmap, x, y, expected, 2, context);
}

/// 断言像素完全透明且 RGB 为 0（反预乘后透明区域不出现脏色）。
fn assert_transparent(bitmap: &ImageBitmap, x: u32, y: u32, context: &str) {
    let actual = pixel_at(bitmap, x, y);
    assert_eq!(
        actual,
        [0, 0, 0, 0],
        "{context}：像素 ({x},{y}) 应完全透明 (0,0,0,0)，实际 {actual:?}"
    );
}

/// 用默认配置经运行时渲染一段 SVG，断言 loaded 并返回位图与元数据。
fn render(svg: &str, request: ImageRequestOptions) -> (ImageBitmap, ImageMetadata) {
    render_with(svg, request, ImageRuntimeConfig::new())
}

/// 用指定配置经运行时渲染一段 SVG，断言 loaded 并返回位图与元数据。
fn render_with(
    svg: &str,
    request: ImageRequestOptions,
    config: ImageRuntimeConfig,
) -> (ImageBitmap, ImageMetadata) {
    let mut runtime = ImageRuntime::with_config(config).expect("运行时");
    let handle = runtime.mount(svg_source("render", svg), request);
    assert!(
        wait_settled(&mut runtime, &[handle], TIMEOUT),
        "合法 SVG 未在时限内完成栅格化"
    );
    assert_eq!(
        runtime.state(handle),
        Some(ImageState::Loaded),
        "合法 SVG 应 loaded"
    );
    let bitmap = runtime.bitmap(handle).expect("位图");
    let metadata = runtime.metadata(handle).expect("元数据");
    (bitmap, metadata)
}

// ---------- 像素：形状、路径、渐变、变换、透明度、clipPath、本地 use ----------

#[test]
fn rect_renders_expected_pixels_with_transparent_background() {
    let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect x='2' y='2' width='4' height='4' fill='#ff0000'/></svg>";
    let (bitmap, metadata) = render(svg, options());
    assert_eq!(bitmap.pixel_size(), PixelSize::new(8, 8));
    assert_eq!(metadata.pixel_size(), PixelSize::new(8, 8));
    assert_eq!(
        (
            metadata.logical_size().width,
            metadata.logical_size().height
        ),
        (8.0, 8.0)
    );
    assert_eq!(metadata.density(), 1.0);
    assert_eq!(metadata.format(), Some(ImageFormat::Svg));
    // 矩形外：反预乘后的透明像素为 (0,0,0,0)，没有脏色。
    assert_transparent(&bitmap, 0, 0, "矩形外左上");
    assert_transparent(&bitmap, 1, 1, "矩形外紧邻左上");
    assert_transparent(&bitmap, 6, 5, "矩形外紧邻右侧");
    assert_transparent(&bitmap, 7, 7, "矩形外右下");
    // 矩形内（含像素中心恰在边界内的一圈）。
    assert_pixel(&bitmap, 2, 2, [255, 0, 0, 255], "矩形内左上角");
    assert_pixel(&bitmap, 4, 4, [255, 0, 0, 255], "矩形中心");
    assert_pixel(&bitmap, 5, 5, [255, 0, 0, 255], "矩形内右下角");
}

#[test]
fn circle_ellipse_line_and_polyline_render_expected_pixels() {
    // 圆：圆心 (2,2) 半径 2。
    let circle = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><circle cx='2' cy='2' r='2' fill='#ff0000'/></svg>";
    let (bitmap, _) = render(circle, options());
    assert_pixel(&bitmap, 2, 2, [255, 0, 0, 255], "圆心");
    assert_transparent(&bitmap, 6, 0, "圆外右上");
    assert_transparent(&bitmap, 7, 7, "圆外右下");

    // 椭圆：圆心 (4,4)、rx=3、ry=1。
    let ellipse = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><ellipse cx='4' cy='4' rx='3' ry='1' fill='#00ff00'/></svg>";
    let (bitmap, _) = render(ellipse, options());
    assert_pixel(&bitmap, 4, 4, [0, 255, 0, 255], "椭圆中心");
    assert_transparent(&bitmap, 4, 1, "椭圆上方外");
    assert_transparent(&bitmap, 0, 0, "椭圆左上外");

    // 线：水平线 y=6，宽 2。
    let line = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><line x1='0' y1='6' x2='8' y2='6' stroke='#0000ff' stroke-width='2'/></svg>";
    let (bitmap, _) = render(line, options());
    assert_pixel(&bitmap, 4, 6, [0, 0, 255, 255], "线条中心");
    assert_transparent(&bitmap, 4, 2, "线条上方外");

    // 折线：stroke 不填充，仅描边路径经过的地方有颜色。
    let polyline = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><polyline points='0,7 4,3 8,7' fill='none' stroke='#ffff00' stroke-width='2'/></svg>";
    let (bitmap, _) = render(polyline, options());
    assert_pixel_near(&bitmap, 4, 3, [255, 255, 0, 255], 40, "折线顶点附近");
    assert_transparent(&bitmap, 4, 0, "折线上方外");
}

#[test]
fn path_curves_and_fill_rules_render_expected_pixels() {
    // evenodd：外方框内挖掉 2..6 的方块。
    let evenodd = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><path d='M0 0 H8 V8 H0 Z M2 2 H6 V6 H2 Z' fill='#00ff00' fill-rule='evenodd'/></svg>";
    let (bitmap, _) = render(evenodd, options());
    assert_pixel(&bitmap, 1, 1, [0, 255, 0, 255], "evenodd 外框");
    assert_transparent(&bitmap, 4, 4, "evenodd 内孔");
    assert_transparent(&bitmap, 2, 2, "evenodd 内孔边界内");

    // 曲线：三次贝塞尔拱形，弧线下方填充、上方透明。
    let curve = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><path d='M0 8 C0 0 8 0 8 8 Z' fill='#0000ff'/></svg>";
    let (bitmap, _) = render(curve, options());
    assert_pixel(&bitmap, 4, 6, [0, 0, 255, 255], "曲线下方填充");
    assert_transparent(&bitmap, 4, 0, "曲线上方透明");
}

#[test]
fn linear_radial_and_inherited_gradients_render_expected_colors() {
    // 线性渐变：左端红 → 右端蓝。
    let linear = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><defs><linearGradient id='g' x1='0' y1='0' x2='1' y2='0'><stop offset='0' stop-color='#ff0000'/><stop offset='1' stop-color='#0000ff'/></linearGradient></defs><rect width='8' height='8' fill='url(#g)'/></svg>";
    let (bitmap, _) = render(linear, options());
    let left = pixel_at(&bitmap, 0, 4);
    let right = pixel_at(&bitmap, 7, 4);
    assert_eq!(left[3], 255, "渐变左端不透明");
    assert_eq!(right[3], 255, "渐变右端不透明");
    assert!(left[0] > 220 && left[2] < 50, "渐变左端应接近红：{left:?}");
    assert!(
        right[2] > 220 && right[0] < 50,
        "渐变右端应接近蓝：{right:?}"
    );
    let middle = pixel_at(&bitmap, 3, 4);
    assert!(
        middle[0] > 60 && middle[2] > 60,
        "渐变中间应同时含红蓝：{middle:?}"
    );

    // 径向渐变：中心绿 → 边缘黑（spreadMethod 默认 pad，圆外取末色，保持不透明）。
    let radial = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><defs><radialGradient id='r' cx='0.5' cy='0.5' r='0.5'><stop offset='0' stop-color='#00ff00'/><stop offset='1' stop-color='#000000'/></radialGradient></defs><rect width='8' height='8' fill='url(#r)'/></svg>";
    let (bitmap, _) = render(radial, options());
    let center = pixel_at(&bitmap, 4, 4);
    let corner = pixel_at(&bitmap, 0, 0);
    assert_eq!(center[3], 255, "径向渐变中心不透明");
    assert!(center[1] > 170, "径向渐变中心应接近绿：{center:?}");
    assert_eq!(corner[3], 255, "径向渐变角落仍不透明");
    assert!(corner[1] < 30, "径向渐变角落应接近黑：{corner:?}");

    // 渐变 href 继承：第二个渐变只改坐标系，stops 继承自 base。
    let inherited = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><defs><linearGradient id='base'><stop offset='0' stop-color='#ff0000'/><stop offset='1' stop-color='#0000ff'/></linearGradient><linearGradient id='g' href='#base' x1='0' y1='0' x2='1' y2='0'/></defs><rect width='8' height='8' fill='url(#g)'/></svg>";
    let (bitmap, _) = render(inherited, options());
    let left = pixel_at(&bitmap, 0, 4);
    let right = pixel_at(&bitmap, 7, 4);
    assert!(
        left[0] > 220 && left[2] < 50,
        "继承渐变左端应接近红：{left:?}"
    );
    assert!(
        right[2] > 220 && right[0] < 50,
        "继承渐变右端应接近蓝：{right:?}"
    );
}

#[test]
fn group_transform_opacity_and_clip_path_are_applied() {
    // g transform：向右平移 4。
    let translated = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><g transform='translate(4 0)'><rect width='4' height='8' fill='#ff0000'/></g></svg>";
    let (bitmap, _) = render(translated, options());
    assert_transparent(&bitmap, 1, 4, "平移后左侧外");
    assert_transparent(&bitmap, 3, 4, "平移后边界左侧");
    assert_pixel(&bitmap, 4, 4, [255, 0, 0, 255], "平移后右侧内");
    assert_pixel(&bitmap, 7, 4, [255, 0, 0, 255], "平移后最右");

    // clipPath + g opacity：左半裁剪，50% 白色 → 直通 alpha 255,255,255,128；裁剪外透明。
    let clipped = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><defs><clipPath id='clip'><rect x='0' y='0' width='4' height='8'/></clipPath></defs><g clip-path='url(#clip)' opacity='0.5'><rect width='8' height='8' fill='#ffffff'/></g></svg>";
    let (bitmap, _) = render(clipped, options());
    assert_pixel_near(&bitmap, 1, 4, [255, 255, 255, 128], 2, "裁剪内 50% 白色");
    assert_pixel_near(
        &bitmap,
        3,
        1,
        [255, 255, 255, 128],
        2,
        "裁剪内左上 50% 白色",
    );
    assert_transparent(&bitmap, 4, 4, "裁剪外右侧");
    assert_transparent(&bitmap, 7, 7, "裁剪外右下");
}

#[test]
fn local_use_accepts_href_and_xlink_href() {
    let svg = "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink' width='8' height='8'><defs><rect id='tile' width='4' height='4' fill='#00ff00'/></defs><use href='#tile' x='0' y='0'/><use xlink:href='#tile' x='4' y='4'/></svg>";
    let (bitmap, _) = render(svg, options());
    assert_pixel(&bitmap, 1, 1, [0, 255, 0, 255], "use href 复用");
    assert_pixel(&bitmap, 5, 5, [0, 255, 0, 255], "use xlink:href 复用");
    assert_transparent(&bitmap, 6, 1, "use 未覆盖区域");
    assert_transparent(&bitmap, 1, 6, "use 未覆盖区域下方");
}

// ---------- 固有尺寸、密度、目标像素与声明逻辑尺寸 ----------

#[test]
fn viewbox_and_px_units_define_intrinsic_logical_size() {
    // 没有 width/height：固有尺寸取 viewBox 宽高。
    let viewbox_only = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 4 2'><rect width='2' height='2' fill='#00ff00'/></svg>";
    let (bitmap, metadata) = render(viewbox_only, options());
    assert_eq!(bitmap.pixel_size(), PixelSize::new(4, 2));
    assert_eq!(
        (
            metadata.logical_size().width,
            metadata.logical_size().height
        ),
        (4.0, 2.0)
    );
    assert_eq!(metadata.density(), 1.0);
    assert_eq!(metadata.format(), Some(ImageFormat::Svg));
    assert_pixel(&bitmap, 1, 1, [0, 255, 0, 255], "viewBox 画布左半填充");
    assert_transparent(&bitmap, 2, 1, "viewBox 画布右半未填充");
    assert_transparent(&bitmap, 3, 1, "viewBox 画布右下未填充");

    // width/height 带 px 单位：px 视为 dp。
    let with_px = "<svg xmlns='http://www.w3.org/2000/svg' width='6px' height='3px' viewBox='0 0 6 3'><rect width='6' height='3' fill='#ff0000'/></svg>";
    let (bitmap, metadata) = render(with_px, options());
    assert_eq!(bitmap.pixel_size(), PixelSize::new(6, 3));
    assert_eq!(
        (
            metadata.logical_size().width,
            metadata.logical_size().height
        ),
        (6.0, 3.0)
    );
    assert_pixel(&bitmap, 5, 2, [255, 0, 0, 255], "px 单位画布右下");

    // 无单位数字与带 px 等价。
    let unitless = "<svg xmlns='http://www.w3.org/2000/svg' width='6' height='3' viewBox='0 0 6 3'><rect width='6' height='3' fill='#ff0000'/></svg>";
    let (bitmap, metadata) = render(unitless, options());
    assert_eq!(bitmap.pixel_size(), PixelSize::new(6, 3));
    assert_eq!(
        (
            metadata.logical_size().width,
            metadata.logical_size().height
        ),
        (6.0, 3.0)
    );
}

#[test]
fn density_scales_pixel_size_while_logical_size_and_colors_stay_fixed() {
    // 100%：逻辑 8×8 → 8×8 像素。
    let (bitmap, metadata) = render(RED_SVG, options());
    assert_eq!(bitmap.pixel_size(), PixelSize::new(8, 8));
    assert_eq!(
        (
            metadata.logical_size().width,
            metadata.logical_size().height
        ),
        (8.0, 8.0)
    );
    assert_eq!(metadata.density(), 1.0);
    assert_pixel(&bitmap, 4, 4, [255, 0, 0, 255], "100% 中心像素");

    // 200%：逻辑仍为 8×8，像素变为 16×16，且同一位置颜色一致。
    let (bitmap, metadata) = render(RED_SVG, density(2.0));
    assert_eq!(bitmap.pixel_size(), PixelSize::new(16, 16));
    assert_eq!(
        (
            metadata.logical_size().width,
            metadata.logical_size().height
        ),
        (8.0, 8.0)
    );
    assert_eq!(metadata.density(), 2.0);
    assert_eq!(metadata.format(), Some(ImageFormat::Svg));
    assert_pixel(&bitmap, 8, 8, [255, 0, 0, 255], "200% 中心像素");
    assert_pixel(&bitmap, 0, 0, [255, 0, 0, 255], "200% 角落像素");

    // 非整数密度 1.5：8×8 × 1.5 = 12×12。
    let (bitmap, metadata) = render(RED_SVG, density(1.5));
    assert_eq!(bitmap.pixel_size(), PixelSize::new(12, 12));
    assert_eq!(
        (
            metadata.logical_size().width,
            metadata.logical_size().height
        ),
        (8.0, 8.0)
    );
    assert_eq!(metadata.density(), 1.5);
    assert_pixel(&bitmap, 6, 6, [255, 0, 0, 255], "150% 中心像素");
}

#[test]
fn max_pixels_only_downscales_svg_raster() {
    // 200% 目标 16×16，目标盒 8×8：等比夹到 8×8，逻辑尺寸仍为 8×8。
    let request = density(2.0).with_max_pixels(8, 8).expect("合法像素上限");
    let (bitmap, metadata) = render(RED_SVG, request);
    assert_eq!(bitmap.pixel_size(), PixelSize::new(8, 8));
    assert_eq!(metadata.pixel_size(), PixelSize::new(8, 8));
    assert_eq!(
        (
            metadata.logical_size().width,
            metadata.logical_size().height
        ),
        (8.0, 8.0)
    );
    assert_eq!(metadata.density(), 2.0);
    assert_pixel(&bitmap, 4, 4, [255, 0, 0, 255], "夹到目标盒后的中心像素");

    // 非等比目标盒：16×16 → 盒 4×8，等比缩到 4×4（不拉伸）。
    let request = density(2.0).with_max_pixels(4, 8).expect("合法像素上限");
    let (bitmap, metadata) = render(RED_SVG, request);
    assert_eq!(bitmap.pixel_size(), PixelSize::new(4, 4));
    assert_eq!(metadata.pixel_size(), PixelSize::new(4, 4));
    assert_eq!(
        (
            metadata.logical_size().width,
            metadata.logical_size().height
        ),
        (8.0, 8.0)
    );

    // 目标盒比目标大时不放大：8×8 请求、64×64 目标盒仍是 8×8。
    let request = options().with_max_pixels(64, 64).expect("合法像素上限");
    let (bitmap, metadata) = render(RED_SVG, request);
    assert_eq!(bitmap.pixel_size(), PixelSize::new(8, 8));
    assert_eq!(metadata.pixel_size(), PixelSize::new(8, 8));
}

#[test]
fn declared_logical_size_overrides_svg_intrinsic_size() {
    // 声明逻辑 4×4（与 SVG 固有 8×8 同纵横比）：目标像素 = 逻辑 × 密度 = 4×4。
    let source = svg_source("declared", RED_SVG)
        .with_logical_size(Size::new(4.0, 4.0))
        .expect("合法逻辑尺寸");
    let mut runtime = ImageRuntime::new().expect("运行时");
    let handle = runtime.mount(source, options());
    assert!(wait_settled(&mut runtime, &[handle], TIMEOUT));
    assert_eq!(runtime.state(handle), Some(ImageState::Loaded));
    let bitmap = runtime.bitmap(handle).expect("位图");
    let metadata = runtime.metadata(handle).expect("元数据");
    assert_eq!(bitmap.pixel_size(), PixelSize::new(4, 4));
    assert_eq!(
        (
            metadata.logical_size().width,
            metadata.logical_size().height
        ),
        (4.0, 4.0)
    );
    assert_eq!(metadata.density(), 1.0);
    assert_eq!(metadata.format(), Some(ImageFormat::Svg));
    assert_pixel(&bitmap, 2, 2, [255, 0, 0, 255], "声明逻辑尺寸后的中心像素");
}

// ---------- 运行时集成：事件、缓存、合并、取消、失败记录 ----------

#[test]
fn runtime_mount_event_cache_hit_and_metadata_for_svg() {
    let mut runtime = ImageRuntime::new().expect("运行时");
    // 来源 id 带 .png 扩展名也不影响按内容识别为 SVG。
    let source = source("logo.png", 1, RED_SVG.as_bytes());
    let handle = runtime.mount(source.clone(), options());
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    assert!(wait_settled(&mut runtime, &[handle], TIMEOUT));
    assert_eq!(runtime.state(handle), Some(ImageState::Loaded));
    let metadata = runtime.metadata(handle).expect("元数据");
    assert_eq!(metadata.format(), Some(ImageFormat::Svg));
    assert_eq!(metadata.pixel_size(), PixelSize::new(8, 8));
    assert_eq!(
        (
            metadata.logical_size().width,
            metadata.logical_size().height
        ),
        (8.0, 8.0)
    );
    assert_eq!(metadata.density(), 1.0);
    let bitmap = runtime.bitmap(handle).expect("位图");
    assert_eq!(bitmap.pixel_size(), PixelSize::new(8, 8));
    assert_pixel(&bitmap, 4, 4, [255, 0, 0, 255], "运行时加载的 SVG 中心");
    assert_eq!(runtime.take_event(handle), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(handle), None);
    assert_eq!(runtime.poll().completed_jobs(), 0);

    // 卸载后仍留在内存缓存；再次挂载直接 Loaded 且仍交付一次 Load。
    assert!(runtime.unmount(handle));
    assert_eq!(runtime.cache_entry_count(), 1);
    assert!(runtime.is_cached(&source, options()));
    assert_eq!(
        runtime
            .cached_metadata(&source, options())
            .map(ImageMetadata::format),
        Some(Some(ImageFormat::Svg))
    );
    let hit = runtime.mount(source.clone(), options());
    assert_eq!(runtime.state(hit), Some(ImageState::Loaded));
    assert_eq!(runtime.take_event(hit), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(hit), None);
    let bitmap = runtime.bitmap(hit).expect("缓存位图");
    assert_pixel(&bitmap, 0, 0, [255, 0, 0, 255], "缓存命中位图");
    assert!(runtime.unmount(hit));
}

#[test]
fn svg_density_and_max_pixels_options_are_distinct_cache_keys() {
    let mut runtime = ImageRuntime::new().expect("运行时");
    let source = svg_source("scaled.svg", RED_SVG);
    let at_1x = runtime.mount(source.clone(), options());
    let at_2x = runtime.mount(source.clone(), density(2.0));
    let bounded = options().with_max_pixels(4, 4).expect("合法像素上限");
    let clamped = runtime.mount(source.clone(), bounded);
    assert!(wait_settled(
        &mut runtime,
        &[at_1x, at_2x, clamped],
        TIMEOUT
    ));
    assert_eq!(runtime.state(at_1x), Some(ImageState::Loaded));
    assert_eq!(runtime.state(at_2x), Some(ImageState::Loaded));
    assert_eq!(runtime.state(clamped), Some(ImageState::Loaded));

    // 100% / 200%：逻辑尺寸相同、像素尺寸与元数据密度不同、颜色一致。
    let meta_1x = runtime.metadata(at_1x).expect("1x 元数据");
    let meta_2x = runtime.metadata(at_2x).expect("2x 元数据");
    assert_eq!(meta_1x.pixel_size(), PixelSize::new(8, 8));
    assert_eq!(meta_2x.pixel_size(), PixelSize::new(16, 16));
    assert_eq!(
        (meta_1x.logical_size().width, meta_1x.logical_size().height),
        (8.0, 8.0)
    );
    assert_eq!(
        (meta_2x.logical_size().width, meta_2x.logical_size().height),
        (8.0, 8.0)
    );
    assert_eq!(meta_1x.density(), 1.0);
    assert_eq!(meta_2x.density(), 2.0);
    assert_eq!(meta_1x.format(), Some(ImageFormat::Svg));
    assert_eq!(meta_2x.format(), Some(ImageFormat::Svg));
    let bitmap_1x = runtime.bitmap(at_1x).expect("1x 位图");
    let bitmap_2x = runtime.bitmap(at_2x).expect("2x 位图");
    assert_eq!(bitmap_1x.pixel_size(), PixelSize::new(8, 8));
    assert_eq!(bitmap_2x.pixel_size(), PixelSize::new(16, 16));
    assert_pixel(&bitmap_1x, 4, 4, [255, 0, 0, 255], "1x 颜色");
    assert_pixel(&bitmap_2x, 4, 4, [255, 0, 0, 255], "2x 同位颜色");
    assert_pixel(&bitmap_2x, 12, 12, [255, 0, 0, 255], "2x 右下颜色");

    // max_pixels 目标 4×4：逻辑与密度不变，像素缩到 4×4。
    let meta_clamped = runtime.metadata(clamped).expect("夹取元数据");
    assert_eq!(meta_clamped.pixel_size(), PixelSize::new(4, 4));
    assert_eq!(
        (
            meta_clamped.logical_size().width,
            meta_clamped.logical_size().height
        ),
        (8.0, 8.0)
    );
    assert_eq!(meta_clamped.density(), 1.0);
    let bitmap_clamped = runtime.bitmap(clamped).expect("夹取位图");
    assert_eq!(bitmap_clamped.pixel_size(), PixelSize::new(4, 4));
    assert_pixel(&bitmap_clamped, 2, 2, [255, 0, 0, 255], "夹取后中心颜色");

    // 三个不同请求键 = 三个缓存条目；各自的 Load 事件恰好一次。
    assert_eq!(runtime.take_event(at_1x), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(at_2x), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(clamped), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(at_1x), None);
    assert_eq!(runtime.cache_entry_count(), 3);
    assert!(runtime.is_cached(&source, options()));
    assert!(runtime.is_cached(&source, density(2.0)));
    assert!(runtime.is_cached(&source, bounded));
    assert!(!runtime.is_cached(&source, density(1.5)));
}

#[test]
fn gate_blocks_svg_rasterization_and_merges_same_key_requests() {
    let gate = ImageDecodeGate::new();
    let config = ImageRuntimeConfig::new().with_max_concurrent_decodes(2);
    let mut runtime = ImageRuntime::with_test_gate(config, gate.clone()).expect("运行时");
    let source = svg_source("shared.svg", RED_SVG);

    // 闸门关闭时工作线程被挡住，UI 线程调用立即返回。
    let started = Instant::now();
    let first = runtime.mount(source.clone(), options());
    let second = runtime.mount(source.clone(), options());
    assert_eq!(runtime.state(first), Some(ImageState::Loading));
    assert_eq!(runtime.state(second), Some(ImageState::Loading));
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "UI 线程不得等待被闸门挡住的后台 SVG 栅格化"
    );
    assert!(gate.wait_reached(1, TIMEOUT), "SVG 栅格化应进入闸门");
    assert_eq!(gate.reached(), 1, "同键并发请求只栅格化一次");
    assert_eq!(runtime.poll().completed_jobs(), 0);
    assert_eq!(runtime.take_event(first), None);

    // 放行后两个句柄共享同一次栅格化结果，各交付一次 Load。
    gate.release();
    assert!(wait_settled(&mut runtime, &[first, second], TIMEOUT));
    assert_eq!(runtime.state(first), Some(ImageState::Loaded));
    assert_eq!(runtime.state(second), Some(ImageState::Loaded));
    assert_eq!(runtime.take_event(first), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(second), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(first), None);
    assert_eq!(runtime.take_event(second), None);
    assert_eq!(gate.reached(), 1, "没有发生第二次栅格化");
    let metadata = runtime.metadata(first).expect("元数据");
    assert_eq!(metadata.format(), Some(ImageFormat::Svg));
    assert_eq!(metadata.pixel_size(), PixelSize::new(8, 8));
    assert_eq!(
        runtime.bitmap(second).expect("位图").pixel_size(),
        PixelSize::new(8, 8)
    );
    assert_eq!(runtime.cache_entry_count(), 1);

    // 从缓存再次挂载不经过闸门，也不增加栅格化次数。
    assert!(runtime.unmount(first));
    assert!(runtime.unmount(second));
    let hit = runtime.mount(source, options());
    assert_eq!(runtime.state(hit), Some(ImageState::Loaded));
    assert_eq!(runtime.take_event(hit), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(hit), None);
    assert_eq!(gate.reached(), 1);
    assert!(runtime.unmount(hit));
}

#[test]
fn hidden_and_unmounted_svg_requests_cancel_without_delivery() {
    let gate = ImageDecodeGate::new();
    let config = ImageRuntimeConfig::new().with_max_concurrent_decodes(1);
    let mut runtime = ImageRuntime::with_test_gate(config, gate.clone()).expect("运行时");
    let visible = svg_source("visible.svg", RED_SVG);
    let unmounted = svg_source("unmounted.svg", GREEN_SVG);

    // 隐藏：取消请求，放行后的栅格化完成不得应用、不缓存、不交付事件。
    let handle = runtime.mount(visible.clone(), options());
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    assert!(gate.wait_reached(1, TIMEOUT));
    assert!(runtime.set_visible(handle, false));
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    assert!(runtime.bitmap(handle).is_none());
    assert_eq!(runtime.take_event(handle), None);
    gate.release();
    assert!(gate.wait_idle(TIMEOUT), "放行后等待工作线程离开闸门");
    gate.close();
    assert_eq!(
        runtime
            .poll_wait(Duration::from_millis(100))
            .completed_jobs(),
        0,
        "隐藏取消后的 SVG 栅格化完成不得应用"
    );
    assert_eq!(runtime.cache_entry_count(), 0);
    assert_eq!(runtime.take_event(handle), None);

    // 再次可见：重新发起请求，放行后正常 loaded 并交付一次 Load。
    assert!(runtime.set_visible(handle, true));
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    assert!(gate.wait_reached(2, TIMEOUT));
    gate.release();
    assert!(wait_settled(&mut runtime, &[handle], TIMEOUT));
    assert_eq!(runtime.state(handle), Some(ImageState::Loaded));
    assert_eq!(runtime.take_event(handle), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(handle), None);

    // 加载中卸载：取消请求，放行后没有回调，也不进入缓存。
    gate.close();
    let pending = runtime.mount(unmounted.clone(), options());
    assert_eq!(runtime.state(pending), Some(ImageState::Loading));
    assert!(gate.wait_reached(3, TIMEOUT));
    assert!(runtime.unmount(pending));
    assert_eq!(runtime.state(pending), None);
    gate.release();
    assert!(gate.wait_idle(TIMEOUT));
    gate.close();
    assert_eq!(
        runtime
            .poll_wait(Duration::from_millis(100))
            .completed_jobs(),
        0,
        "卸载取消后的 SVG 栅格化完成不得应用"
    );
    assert_eq!(runtime.take_event(pending), None);
    assert!(!runtime.is_cached(&unmounted, options()));
    // 合法来源再次挂载仍可正常加载。
    let again = runtime.mount(visible, options());
    assert_eq!(
        runtime.state(again),
        Some(ImageState::Loaded),
        "上一份 SVG 已在缓存"
    );
    assert_eq!(runtime.take_event(again), Some(ImageEvent::Load));
    assert!(runtime.unmount(again));
}

#[test]
fn stale_svg_results_never_reach_the_new_source() {
    let gate = ImageDecodeGate::new();
    let config = ImageRuntimeConfig::new().with_max_concurrent_decodes(2);
    let mut runtime = ImageRuntime::with_test_gate(config, gate.clone()).expect("运行时");
    let bad = svg_source(
        "old-bad.svg",
        "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><script>alert(1)</script></svg>",
    );
    let fresh = svg_source("fresh.svg", GREEN_SVG);
    let handle = runtime.mount(bad.clone(), options());
    assert!(gate.wait_reached(1, TIMEOUT), "旧来源栅格化应进入闸门");

    // 来源切换：旧请求取消，新来源立即 Loading；旧栅格化的失败不得落到新来源。
    assert!(runtime.set_source(handle, Some(fresh.clone())));
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    assert!(gate.wait_reached(2, TIMEOUT), "新来源的栅格化应进入闸门");
    gate.release();
    assert!(wait_settled(&mut runtime, &[handle], TIMEOUT));
    assert_eq!(runtime.state(handle), Some(ImageState::Loaded));
    let bitmap = runtime.bitmap(handle).expect("应为新来源的位图");
    assert_eq!(bitmap.pixel_size(), PixelSize::new(8, 8));
    assert_pixel(&bitmap, 4, 4, [0, 255, 0, 255], "新来源绿色");
    assert_eq!(
        runtime.metadata(handle).expect("元数据").format(),
        Some(ImageFormat::Svg)
    );
    assert_eq!(
        runtime.take_event(handle),
        Some(ImageEvent::Load),
        "只交付新来源的一次 Load"
    );
    assert_eq!(runtime.take_event(handle), None, "旧来源的 Error 不得到达");
    assert_eq!(runtime.poll().completed_jobs(), 0);

    // 旧来源的陈旧失败没有被记录：重新挂载它会真正再栅格化一次并进入 error。
    let reached_before = gate.reached();
    let old_again = runtime.mount(bad, options());
    assert_eq!(
        runtime.state(old_again),
        Some(ImageState::Loading),
        "陈旧失败不得写入失败记录"
    );
    assert!(wait_settled(&mut runtime, &[old_again], TIMEOUT));
    assert_eq!(runtime.state(old_again), Some(ImageState::Error));
    assert_eq!(runtime.take_event(old_again), Some(ImageEvent::Error));
    assert!(gate.reached() > reached_before);
}

#[test]
fn svg_failures_are_recorded_by_identity_and_new_identity_retries() {
    let gate = ImageDecodeGate::new();
    let mut runtime =
        ImageRuntime::with_test_gate(ImageRuntimeConfig::new(), gate.clone()).expect("运行时");
    let bad_bytes = b"<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><script>alert(1)</script></svg>";
    let bad = source("bad.svg", 1, bad_bytes);

    let first = runtime.mount(bad.clone(), options());
    assert_eq!(runtime.state(first), Some(ImageState::Loading));
    assert!(gate.wait_reached(1, TIMEOUT));
    gate.release();
    assert!(wait_settled(&mut runtime, &[first], TIMEOUT));
    assert_eq!(runtime.state(first), Some(ImageState::Error));
    assert_eq!(runtime.take_event(first), Some(ImageEvent::Error));
    assert_eq!(runtime.take_event(first), None);
    assert!(runtime.bitmap(first).is_none());
    assert!(runtime.metadata(first).is_none());
    assert!(runtime.unmount(first));

    // 同一 (id, version)：直接 Error，不再进入解码/栅格化。
    gate.close();
    let again = runtime.mount(bad.clone(), options());
    assert_eq!(runtime.state(again), Some(ImageState::Error));
    assert_eq!(runtime.take_event(again), Some(ImageEvent::Error));
    assert_eq!(gate.reached(), 1, "失败记录命中时不得再次进入解码");
    assert!(runtime.unmount(again));

    // 新 version 是新的来源身份：重新栅格化（仍失败并记录新身份）。
    let retried = runtime.mount(source("bad.svg", 2, bad_bytes), options());
    assert_eq!(
        runtime.state(retried),
        Some(ImageState::Loading),
        "新版本号应重新栅格化"
    );
    assert!(gate.wait_reached(2, TIMEOUT));
    gate.release();
    assert!(wait_settled(&mut runtime, &[retried], TIMEOUT));
    assert_eq!(runtime.state(retried), Some(ImageState::Error));
    assert_eq!(runtime.take_event(retried), Some(ImageEvent::Error));
    assert!(runtime.unmount(retried));

    // 修正后的内容放到新 version：新身份成功加载。
    gate.close();
    let fixed = runtime.mount(source("bad.svg", 3, RED_SVG.as_bytes()), options());
    assert_eq!(runtime.state(fixed), Some(ImageState::Loading));
    assert!(gate.wait_reached(3, TIMEOUT));
    gate.release();
    assert!(wait_settled(&mut runtime, &[fixed], TIMEOUT));
    assert_eq!(runtime.state(fixed), Some(ImageState::Loaded));
    assert_eq!(
        runtime.metadata(fixed).expect("元数据").format(),
        Some(ImageFormat::Svg)
    );
}

// ---------- 非法/恶意 SVG 拒绝与限制 ----------

/// 构造超深嵌套（70 层 g，超过 64 层上限）的 SVG。
fn deeply_nested_svg() -> String {
    let mut svg = String::from("<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'>");
    for _ in 0..70 {
        svg.push_str("<g>");
    }
    svg.push_str("<rect width='8' height='8' fill='#00ff00'/>");
    for _ in 0..70 {
        svg.push_str("</g>");
    }
    svg.push_str("</svg>");
    svg
}

#[test]
fn malicious_svgs_become_error_and_runtime_stays_usable() {
    let cases: Vec<(&str, String)> = vec![
        (
            "script",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><script>alert(1)</script></svg>".to_owned(),
        ),
        (
            "onload",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8' onload='alert(1)'><rect width='8' height='8' fill='#ff0000'/></svg>".to_owned(),
        ),
        (
            "animate",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' fill='#ff0000'><animate attributeName='x' from='0' to='4' dur='1s'/></rect></svg>".to_owned(),
        ),
        (
            "external-href",
            "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink' width='8' height='8'><use xlink:href='https://example.com/logo.svg#mark' x='0' y='0'/></svg>".to_owned(),
        ),
        (
            "remote-image",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><image href='https://example.com/logo.png' width='8' height='8'/></svg>".to_owned(),
        ),
        (
            "data-url-fill",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' fill='url(data:image/svg+xml;base64,PHN2Zz4=)'/></svg>".to_owned(),
        ),
        (
            "foreignObject",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><foreignObject width='8' height='8'><div xmlns='http://www.w3.org/1999/xhtml'/></foreignObject></svg>".to_owned(),
        ),
        (
            "filter",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><defs><filter id='f'><feGaussianBlur stdDeviation='1'/></filter></defs><rect width='8' height='8' filter='url(#f)'/></svg>".to_owned(),
        ),
        (
            "text",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><text x='0' y='8'>hello</text></svg>".to_owned(),
        ),
        (
            "style-element",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><style>rect{fill:red}</style><rect width='8' height='8'/></svg>".to_owned(),
        ),
        (
            "style-attribute",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' style='fill:red'/></svg>".to_owned(),
        ),
        (
            "doctype-entity",
            "<!DOCTYPE svg [<!ENTITY xxe SYSTEM 'file:///etc/passwd'>]><svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'/>".to_owned(),
        ),
        (
            "current-color",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' fill='currentColor'/></svg>".to_owned(),
        ),
        (
            "css-var",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' fill='var(--accent)'/></svg>".to_owned(),
        ),
        (
            "bad-xml",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect".to_owned(),
        ),
        (
            "no-size",
            "<svg xmlns='http://www.w3.org/2000/svg'><rect width='8' height='8' fill='#ff0000'/></svg>".to_owned(),
        ),
        (
            "huge-dimensions",
            "<svg xmlns='http://www.w3.org/2000/svg' width='100000' height='100000'/>".to_owned(),
        ),
        (
            "percentage-size",
            "<svg xmlns='http://www.w3.org/2000/svg' width='100%' height='100%'><rect width='8' height='8' fill='#ff0000'/></svg>".to_owned(),
        ),
        (
            "use-cycle",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><defs><g id='a'><use href='#b'/></g><g id='b'><use href='#a'/></g></defs><use href='#a'/></svg>".to_owned(),
        ),
        ("deep-nesting", deeply_nested_svg()),
        (
            "unknown-element",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><unknown/></svg>".to_owned(),
        ),
        (
            "unknown-attribute",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' mystery='1'/></svg>".to_owned(),
        ),
        (
            "nested-svg",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><svg width='4' height='4'><rect width='4' height='4' fill='#00ff00'/></svg></svg>".to_owned(),
        ),
        (
            "xml-stylesheet",
            "<?xml version='1.0'?><?xml-stylesheet href='http://example.com/a.css'?><svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'/>".to_owned(),
        ),
        (
            "foreign-namespace",
            "<svg xmlns='http://www.w3.org/2000/svg' xmlns:evil='http://example.com/evil' width='8' height='8'><rect width='8' height='8' fill='#ff0000' evil:attr='1'/></svg>".to_owned(),
        ),
        (
            "css-import",
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' fill='@import url(x)'/></svg>".to_owned(),
        ),
    ];

    let mut runtime = ImageRuntime::new().expect("运行时");
    for (name, svg) in &cases {
        let handle = runtime.mount(source(&format!("bad-{name}"), 1, svg.as_bytes()), options());
        assert!(
            wait_settled(&mut runtime, &[handle], TIMEOUT),
            "非法 SVG 用例「{name}」未在时限内落定"
        );
        assert_eq!(
            runtime.state(handle),
            Some(ImageState::Error),
            "非法 SVG 用例「{name}」应进入 error"
        );
        assert!(
            runtime.bitmap(handle).is_none(),
            "非法 SVG 用例「{name}」不应产生位图"
        );
        assert!(
            runtime.metadata(handle).is_none(),
            "非法 SVG 用例「{name}」不应产生元数据"
        );
        assert_eq!(
            runtime.take_event(handle),
            Some(ImageEvent::Error),
            "非法 SVG 用例「{name}」应交付一次 Error"
        );
        assert_eq!(
            runtime.take_event(handle),
            None,
            "非法 SVG 用例「{name}」的 Error 不重复"
        );
        assert!(runtime.unmount(handle));
    }
    assert_eq!(runtime.cache_entry_count(), 0, "被拒绝的 SVG 不得进入缓存");

    // 拒绝之后运行时仍然可用：继续加载合法 SVG。
    let good = runtime.mount(svg_source("good-after-bad", GREEN_SVG), options());
    assert!(wait_settled(&mut runtime, &[good], TIMEOUT));
    assert_eq!(runtime.state(good), Some(ImageState::Loaded));
    assert_eq!(
        runtime.metadata(good).expect("元数据").format(),
        Some(ImageFormat::Svg)
    );
    let bitmap = runtime.bitmap(good).expect("位图");
    assert_pixel(
        &bitmap,
        4,
        4,
        [0, 255, 0, 255],
        "拒绝恶意输入后仍可加载合法 SVG",
    );
    assert_eq!(runtime.take_event(good), Some(ImageEvent::Load));
    assert_eq!(runtime.take_event(good), None);
}

#[test]
fn svg_source_dimension_pixel_and_byte_limits_are_enforced() {
    // 单边上限：8×8 SVG 超出 max_dimension = 4。
    let mut dimension_limited =
        ImageRuntime::with_config(ImageRuntimeConfig::new().with_decode_limits(4, 1024))
            .expect("合法配置");
    let too_wide = dimension_limited.mount(svg_source("wide", RED_SVG), options());
    assert!(wait_settled(&mut dimension_limited, &[too_wide], TIMEOUT));
    assert_eq!(dimension_limited.state(too_wide), Some(ImageState::Error));
    assert_eq!(
        dimension_limited.take_event(too_wide),
        Some(ImageEvent::Error)
    );
    // 同一运行时里 2×2 的 SVG 仍可加载。
    let small = "<svg xmlns='http://www.w3.org/2000/svg' width='2' height='2'><rect width='2' height='2' fill='#00ff00'/></svg>";
    let fits = dimension_limited.mount(svg_source("small", small), options());
    assert!(wait_settled(&mut dimension_limited, &[fits], TIMEOUT));
    assert_eq!(dimension_limited.state(fits), Some(ImageState::Loaded));
    let bitmap = dimension_limited.bitmap(fits).expect("位图");
    assert_eq!(bitmap.pixel_size(), PixelSize::new(2, 2));
    assert_pixel(&bitmap, 1, 1, [0, 255, 0, 255], "上限内的小 SVG");

    // 总像素上限：8×8 = 64 像素 > 16。
    let mut pixel_limited =
        ImageRuntime::with_config(ImageRuntimeConfig::new().with_decode_limits(8192, 16))
            .expect("合法配置");
    let too_many_pixels = pixel_limited.mount(svg_source("pixels", RED_SVG), options());
    assert!(wait_settled(
        &mut pixel_limited,
        &[too_many_pixels],
        TIMEOUT
    ));
    assert_eq!(
        pixel_limited.state(too_many_pixels),
        Some(ImageState::Error),
        "栅格目标像素超限应 error"
    );
    assert_eq!(
        pixel_limited.take_event(too_many_pixels),
        Some(ImageEvent::Error)
    );

    // 密度导致的目标像素超限：单边上限 16、8×8 在 3 倍密度下目标 24×24。
    let mut density_limited =
        ImageRuntime::with_config(ImageRuntimeConfig::new().with_decode_limits(16, 1024))
            .expect("合法配置");
    let too_dense = density_limited.mount(svg_source("dense", RED_SVG), density(3.0));
    assert!(wait_settled(&mut density_limited, &[too_dense], TIMEOUT));
    assert_eq!(
        density_limited.state(too_dense),
        Some(ImageState::Error),
        "密度放大后的栅格目标超限应 error"
    );

    // 来源编码字节上限：任何解析/栅格化前就拒绝。
    let mut byte_limited =
        ImageRuntime::with_config(ImageRuntimeConfig::new().with_max_source_bytes(32))
            .expect("合法配置");
    let too_many_bytes = byte_limited.mount(svg_source("bytes", RED_SVG), options());
    assert!(wait_settled(&mut byte_limited, &[too_many_bytes], TIMEOUT));
    assert_eq!(byte_limited.state(too_many_bytes), Some(ImageState::Error));
    assert_eq!(
        byte_limited.take_event(too_many_bytes),
        Some(ImageEvent::Error)
    );
}
