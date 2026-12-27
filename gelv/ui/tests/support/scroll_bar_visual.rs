//! 滚动条四主题 × 100/125/150/200% 缩放的真实窗口像素验证共享场景（`ViewSession` 固定 profile 与 UiScale）。
//!
//! 一个测试二进制只启动一次 GPUI 应用（一个 `ViewSession`）：`tests/scroll_bar_<profile>_<scale>.rs` 16 个入口
//! 各调用 [`run_case`]。场景：根 `ScrollArea`（Always 纵向滚动条，内容 80×24dp 纯 `bg.canvas` 行，可滚动）铺满
//! 视口。验证：1) 滚动条颜色来自主题 token——thumb `border.strong` 像素与 canvas 的 WCAG 对比度（高对比 ≥7:1、
//! 常规 ≥4.5:1），thumb 中心/S 段与轨道（`border.subtle × opacity.4` 叠加 canvas）像素；2) 像素几何按有效缩放
//! 放大：thumb 中心横向连续 thumb 色像素数 ≈ 厚度(space.3=8dp)×缩放（±2 像素），轨道贴视口右缘内缩 space.1=2dp；
//! 3) dp 几何不随缩放改变（轨道/thumb 宽 = 8dp）。
#![allow(
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::too_many_lines
)]

use std::sync::Arc;

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::geometry::Rect;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::scroll::{ScrollBarOrientation, ScrollState};
use gelv_ui::testing::{CapturedImage, ViewSession, repository_theme};
use gelv_ui::{
    Box, Element, ManualClock, MessageSender, ScrollArea, ScrollAxis, ScrollBarVisibility,
    SizeRule, Theme, UiScale, VStack, tokens,
};

#[derive(Clone)]
struct AppState {
    scroll: ScrollState,
}

type Msg = ();

fn update(_state: &mut AppState, _message: Msg, _sender: &MessageSender<Msg>) {}

fn view(state: &AppState) -> Element<Msg> {
    let mut content = VStack::<Msg>::new().width(SizeRule::fill(FillWeight::ONE));
    // 80 行 × 24dp = 1920dp 内容（高于任意测试 DPI 与缩放下的 dp 视口）；行背景与画布同色，滚动条叠加在其上。
    for _ in 0..80 {
        content = content.child(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_6))
                .background(tokens::BG_CANVAS),
        );
    }
    ScrollArea::<Msg>::new(state.scroll.clone())
        .axis(ScrollAxis::Vertical)
        .scrollbar(ScrollBarVisibility::Always)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(content)
        .into()
}

fn channel(value: f64) -> u8 {
    (value * 255.0).round().clamp(0.0, 255.0) as u8
}

fn rgb_of(color: Color) -> [u8; 3] {
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

fn rgb(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    rgb_of(theme.snapshot().get(token))
}

/// 前景色（带 alpha）source-over 叠加到不透明背景上的 8 位 sRGB 结果。
fn composite(foreground: Color, weight: f64, background: [u8; 3]) -> [u8; 3] {
    let alpha = (foreground.a() * weight.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let mix = |fg: f64, bg: u8| channel(fg * alpha + f64::from(bg) / 255.0 * (1.0 - alpha));
    [
        mix(foreground.r(), background[0]),
        mix(foreground.g(), background[1]),
        mix(foreground.b(), background[2]),
    ]
}

fn luminance(rgb: [u8; 3]) -> f64 {
    let linear = |value: u8| {
        let v = f64::from(value) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2])
}

fn contrast(left: [u8; 3], right: [u8; 3]) -> f64 {
    let (a, b) = (luminance(left), luminance(right));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn pixel(image: &CapturedImage, x: f64, y: f64) -> [u8; 3] {
    let x = x.round().max(0.0) as u32;
    let y = y.round().max(0.0) as u32;
    let value = image.pixel(x, y).unwrap_or_else(|| {
        panic!(
            "像素坐标 ({x}, {y}) 落在图像 {}×{} 内",
            image.width(),
            image.height()
        )
    });
    [value[0], value[1], value[2]]
}

fn close(actual: [u8; 3], expected: [u8; 3], tolerance: i32) -> bool {
    actual
        .iter()
        .zip(expected)
        .all(|(a, b)| (i32::from(*a) - i32::from(b)).abs() <= tolerance)
}

/// 执行一个 profile × 缩放的真实窗口滚动条像素验证。
pub(crate) fn run_case(profile: ThemeProfile, scale: f32) {
    let theme = repository_theme(profile).expect("仓库真实主题必须能准备");
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        theme.clone(),
        UiScale::new(scale).expect("有效缩放"),
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        AppState {
            scroll: ScrollState::new(),
        },
        view,
        update,
    )
    .expect("滚动条像素 ViewSession 应能打开真实窗口并稳定首帧");
    assert!(session.state().scroll.max_offset().y > 0.0, "内容可滚动");
    let capture = session.capture().expect("滚动条像素捕获");
    let geometry = &capture.geometry;
    assert!(
        (geometry.ui_scale() - scale).abs() < 1e-4,
        "有效缩放 {} 与请求 {scale} 一致",
        geometry.ui_scale()
    );
    let viewport = geometry.node("/").expect("根 ScrollArea 几何").border_box;
    let snapshot = theme.snapshot();
    let thickness = snapshot.get(tokens::SPACE_3).dp();
    let inset = snapshot.get(tokens::SPACE_1).dp();
    let min_thumb = snapshot.get(tokens::HIT_MIN).dp();
    // 与 scroll_wiring::geometry_for_state 同一公式：轨道贴视口右缘内缩 inset、厚 thickness。
    let track = Rect::new(
        viewport.origin.x + viewport.size.width - inset - thickness,
        viewport.origin.y + inset,
        thickness,
        (viewport.size.height - 2.0 * inset).max(0.0),
    );
    let bar = session
        .state()
        .scroll
        .scrollbar_geometry(ScrollBarOrientation::Vertical, track, min_thumb)
        .expect("可滚动内容应有竖直滚动条几何");
    // dp 几何不随缩放改变。
    assert!(
        (bar.track.size.width - thickness).abs() < 1e-9,
        "轨道宽 = space.3 dp"
    );
    assert!(
        (bar.thumb.size.width - thickness).abs() < 1e-9,
        "thumb 宽 = space.3 dp"
    );
    assert!(
        (bar.track.origin.x - (viewport.origin.x + viewport.size.width - inset - thickness)).abs()
            < 1e-9,
        "轨道贴视口右缘内缩 space.1"
    );
    // 颜色与对比度：thumb = border.strong（不透明），轨道 = border.subtle × opacity.4 叠加 canvas。
    let canvas = rgb(&theme, tokens::BG_CANVAS);
    let thumb_color = snapshot.get(tokens::BORDER_STRONG);
    let track_color = snapshot.get(tokens::BORDER_SUBTLE);
    let opacity = snapshot.get(tokens::OPACITY_4).get();
    let thumb_rgb = rgb_of(thumb_color);
    let track_rgb = composite(track_color, opacity, canvas);
    let high = matches!(profile, ThemeProfile::LightHigh | ThemeProfile::DarkHigh);
    let threshold = if high { 7.0 } else { 4.5 };
    let ratio = contrast(thumb_rgb, canvas);
    assert!(
        ratio + 1e-9 >= threshold,
        "{profile:?}@{scale}: 滚动条 thumb 与 canvas 对比度 {ratio:.2} < {threshold}"
    );
    assert!(
        contrast(track_rgb, canvas) >= 1.2,
        "{profile:?}@{scale}: 轨道叠加 canvas 后可辨（{track_rgb:?} vs {canvas:?}）"
    );
    let ui = f64::from(scale);
    let image = &capture.image;
    // thumb 中心像素 = border.strong（HSLA 往返取整容差 ±3）。
    let thumb_center_x = (bar.thumb.origin.x + bar.thumb.size.width / 2.0) * ui;
    let thumb_center_y = (bar.thumb.origin.y + bar.thumb.size.height / 2.0) * ui;
    let actual_thumb = pixel(image, thumb_center_x, thumb_center_y);
    assert!(
        close(actual_thumb, thumb_rgb, 3),
        "{profile:?}@{scale}: thumb 像素 {actual_thumb:?} 应为主题 border.strong {thumb_rgb:?}"
    );
    assert_ne!(actual_thumb, canvas, "thumb 与画布可辨");
    // 轨道（thumb 下方 10dp 处）像素 = border.subtle × opacity.4 叠加 canvas（容差 ±4）。
    let track_sample_y = (bar.thumb.origin.y + bar.thumb.size.height + 10.0) * ui;
    let track_bottom = (bar.track.origin.y + bar.track.size.height) * ui;
    assert!(track_sample_y < track_bottom, "thumb 下方仍有轨道可采样");
    let actual_track = pixel(image, thumb_center_x, track_sample_y);
    assert!(
        close(actual_track, track_rgb, 4),
        "{profile:?}@{scale}: 轨道像素 {actual_track:?} 应为 {track_rgb:?}（canvas {canvas:?}，opacity {opacity}）"
    );
    // 缩放下像素几何：thumb 中心横向连续 thumb 色像素数 ≈ thickness×缩放（±2px），轨道不越过视口右缘。
    let expected_px = thickness * ui;
    let scan_y = thumb_center_y.round();
    let scan_start = ((bar.track.origin.x - 2.0) * ui).floor().max(0.0) as u32;
    let scan_end = ((bar.track.origin.x + bar.track.size.width + 2.0) * ui).ceil() as u32;
    let mut thumb_px = 0_u32;
    // 扫描范围允许包含视口右缘外的 2dp 探针（见下方「滚动条在视口内」断言），但像素读取必须停在图像
    // 最后一列：x == 图像宽度是越界列而非图内像素。
    let scan_last = scan_end.min(image.width().saturating_sub(1));
    for x in scan_start..=scan_last {
        if close(pixel(image, f64::from(x), scan_y), thumb_rgb, 3) {
            thumb_px += 1;
        }
    }
    assert!(
        (f64::from(thumb_px) - expected_px).abs() <= 2.0,
        "{profile:?}@{scale}: thumb 横向像素宽 {thumb_px} ≈ 厚度 {thickness}dp×{scale} = {expected_px:.2}px"
    );
    let right_edge_px = ((viewport.origin.x + viewport.size.width) * ui).round() as u32;
    assert!(
        scan_end <= right_edge_px + 2 && scan_start > 0,
        "滚动条在视口内且贴右缘（scan {scan_start}..={scan_end}，右缘 {right_edge_px}）"
    );
    drop(session);
}
