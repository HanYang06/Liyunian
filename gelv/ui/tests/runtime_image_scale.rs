#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::float_cmp,
    clippy::needless_pass_by_value
)]
//! ViewHost 运行时图像根在 UiScale 2.0 下的真实窗口测试：SVG 按 200% 目标像素重新栅格化、
//! PNG 保持源像素放大、物理盒子 = dp × 有效缩放；切换来源后旧图不残留。
//! 一个测试二进制只启动一次 GPUI 应用。

use std::sync::Arc;
use std::time::{Duration, Instant};

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::image::ImageSource;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, CapturedImage, ViewSession};
use gelv_ui::{Element, ManualClock, MessageSender, Theme, UiScale, tokens};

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

/// 40×40 SVG：左半品红、右半青。
fn svg_split() -> &'static str {
    "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='40' viewBox='0 0 40 40'><rect width='20' height='40' fill='#ff00ff'/><rect x='20' width='20' height='40' fill='#00ffff'/></svg>"
}

#[derive(Clone, Debug)]
struct State {
    source: ImageSource,
    size: f64,
    loads: u32,
    errors: u32,
}

#[derive(Clone, Debug)]
enum Msg {
    Loaded,
    Failed,
    SetSource(ImageSource, f64),
}

fn view(state: &State) -> Element<Msg> {
    gelv_ui::image::test_image_element::<Msg>(
        state.source.clone(),
        state.size,
        state.size,
        Some(Msg::Loaded),
        Some(Msg::Failed),
    )
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Loaded => state.loads += 1,
        Msg::Failed => state.errors += 1,
        Msg::SetSource(source, size) => {
            state.source = source;
            state.size = size;
        }
    }
}

/// 断言像素 RGB 在容差内等于期望值。
fn assert_rgb(
    image: &CapturedImage,
    x: u32,
    y: u32,
    expected: [u8; 3],
    tolerance: u8,
    context: &str,
) {
    let pixel = image
        .pixel(x, y)
        .unwrap_or_else(|| panic!("像素 ({x},{y}) 应在截图内"));
    let close = pixel[..3]
        .iter()
        .zip(expected.iter())
        .all(|(actual, expected)| actual.abs_diff(*expected) <= tolerance);
    assert!(
        close,
        "{context}：像素 ({x},{y}) 期望 RGB {expected:?}（容差 {tolerance}），实际 {pixel:?}"
    );
}

/// 循环捕获直到状态谓词成立（每次 capture 会等待已排队消息/帧稳定），超时 panic。
fn capture_until(
    session: &mut ViewSession<State, Msg>,
    timeout: Duration,
    what: &str,
    predicate: impl Fn(&State) -> bool,
) -> CapturedImage {
    let started = Instant::now();
    loop {
        let capture = session.capture().expect("捕获截图");
        let state = session.state();
        if predicate(state) {
            return capture.image;
        }
        assert!(
            started.elapsed() < timeout,
            "等待 {what} 超时；当前状态 {state:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn view_host_rasters_svg_and_png_at_double_scale_and_clears_old_source() {
    let theme = testing::repository_theme(ThemeProfile::Light).expect("真实主题");
    let canvas = rgb_of(&theme, tokens::BG_CANVAS);
    let svg = ImageSource::from_bytes("rt-scale-svg", 1, svg_split().as_bytes().to_vec())
        .expect("合法 SVG 来源");
    let red = ImageSource::from_bytes("rt-scale-red", 1, png_solid(64, 64, [255, 0, 0, 255]))
        .expect("合法 PNG 来源");
    let state = State {
        source: svg,
        size: 40.0,
        loads: 0,
        errors: 0,
    };
    let mut session = ViewSession::new(
        theme,
        UiScale::new(2.0).expect("2 倍缩放"),
        ReducedMotion::Full,
        Arc::new(ManualClock::new()),
        state,
        view,
        update,
    )
    .expect("ViewSession 打开真实窗口");

    // 40dp 盒子在 2 倍缩放下是 80×80 物理像素；SVG 按 80×80 目标栅格化，分界在物理 x = 40。
    let svg_capture = capture_until(&mut session, Duration::from_secs(10), "SVG 加载", |s| {
        s.loads >= 1
    });
    assert_eq!(session.state().errors, 0, "SVG 应解码成功");
    assert_rgb(
        &svg_capture,
        20,
        40,
        [255, 0, 255],
        2,
        "SVG 左半品红（物理中点左）",
    );
    assert_rgb(
        &svg_capture,
        60,
        40,
        [0, 255, 255],
        2,
        "SVG 右半青（物理中点右）",
    );
    assert_rgb(
        &svg_capture,
        39,
        40,
        [255, 0, 255],
        4,
        "SVG 分界左侧一像素仍为品红",
    );
    assert_rgb(
        &svg_capture,
        40,
        40,
        [0, 255, 255],
        4,
        "SVG 分界右侧一像素已为青",
    );
    assert_rgb(
        &svg_capture,
        4,
        4,
        [255, 0, 255],
        2,
        "SVG 近左上角品红（避开最外沿）",
    );
    assert_rgb(
        &svg_capture,
        78,
        20,
        [0, 255, 255],
        2,
        "SVG 近右沿青（物理盒 80 宽）",
    );
    assert_rgb(
        &svg_capture,
        82,
        20,
        canvas,
        2,
        "物理盒外一像素即为画布背景",
    );
    assert_rgb(&svg_capture, 100, 100, canvas, 2, "盒子外画布背景");

    // 切换为 64dp 的纯红 PNG：物理盒 128×128，源像素保持红色、旧 SVG 不残留。
    session.sender().send(Msg::SetSource(red, 64.0));
    let red_capture = capture_until(&mut session, Duration::from_secs(10), "PNG 加载", |s| {
        s.loads >= 2
    });
    assert_eq!(session.state().loads, 2, "两次来源各交付一次 on_load");
    assert_eq!(session.state().errors, 0);
    assert_rgb(&red_capture, 8, 8, [255, 0, 0], 2, "PNG 近左上角红色");
    assert_rgb(&red_capture, 64, 64, [255, 0, 0], 2, "PNG 物理中心红色");
    assert_rgb(
        &red_capture,
        120,
        120,
        [255, 0, 0],
        2,
        "PNG 近右下角红色（128 物理盒）",
    );
    assert_rgb(
        &red_capture,
        20,
        40,
        [255, 0, 0],
        2,
        "原 SVG 品红位置已被红色取代",
    );
    assert_rgb(&red_capture, 200, 200, canvas, 2, "新盒子外画布背景");

    drop(session);
}
