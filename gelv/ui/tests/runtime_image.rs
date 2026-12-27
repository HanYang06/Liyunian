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
//! ViewHost 运行时图像根真实窗口测试（ViewSession）：PNG/半透明/SVG 加载与异步解码、on_load
//! 恰好一次并触发 update→重建、缓存命中重挂载、来源切换不残留旧图、Error 占位与 on_error 一次、
//! 视图移除卸载与重新挂载。一个测试二进制只启动一次 GPUI 应用。

use std::sync::Arc;
use std::time::{Duration, Instant};

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::image::ImageSource;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, CapturedImage, ViewSession};
use gelv_ui::{Box, Element, ManualClock, MessageSender, Theme, UiScale, tokens};

/// 仓库真实主题（light）。
fn light_theme() -> Theme {
    testing::repository_theme(ThemeProfile::Light).expect("真实主题")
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

/// 构造来源（id + version 1）。
fn source(id: &str, bytes: Vec<u8>) -> ImageSource {
    ImageSource::from_bytes(id, 1, bytes).expect("合法来源")
}

/// 40×40 SVG：左半品红、右半青。
fn svg_split() -> &'static str {
    "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='40' viewBox='0 0 40 40'><rect width='20' height='40' fill='#ff00ff'/><rect x='20' width='20' height='40' fill='#00ffff'/></svg>"
}

#[derive(Clone, Debug)]
struct State {
    source: ImageSource,
    size: f64,
    show_box: bool,
    loads: u32,
    errors: u32,
    pings: u32,
}

#[derive(Clone, Debug)]
enum Msg {
    Loaded,
    Failed,
    SetSource(ImageSource, f64),
    SetBox,
    SetImage,
    Ping,
}

fn view(state: &State) -> Element<Msg> {
    if state.show_box {
        return Element::from(Box::new().background(tokens::BG_CANVAS));
    }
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
        Msg::SetBox => state.show_box = true,
        Msg::SetImage => state.show_box = false,
        Msg::Ping => state.pings += 1,
    }
}

/// 循环捕获直到状态谓词成立（每次 capture 会等待已排队消息/帧稳定），超时 panic。
fn capture_until(
    session: &mut ViewSession<State, Msg>,
    timeout: Duration,
    what: &str,
    predicate: impl Fn(&State) -> bool,
) -> CapturedImage {
    let deadline = Instant::now() + timeout;
    loop {
        let capture = session.capture().expect("捕获截图");
        let state = session.state();
        if predicate(state) {
            return capture.image;
        }
        assert!(
            Instant::now() < deadline,
            "等待 {what} 超时；当前状态 {state:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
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

/// sRGB 编码值 source-over：src（直通 alpha）叠在不透明背景上。
fn blend_over(src: [u8; 3], alpha: u8, bg: [u8; 3]) -> [u8; 3] {
    let a = f64::from(alpha) / 255.0;
    let mix = |s: u8, b: u8| (f64::from(s) * a + f64::from(b) * (1.0 - a)).round() as u8;
    [mix(src[0], bg[0]), mix(src[1], bg[1]), mix(src[2], bg[2])]
}

#[test]
fn view_host_loads_paints_and_rebuilds_image_root_with_callbacks_and_switches() {
    let theme = light_theme();
    let canvas = rgb_of(&theme, tokens::BG_CANVAS);
    let subtle = rgb_of(&theme, tokens::BG_SUBTLE);
    let danger = rgb_of(&theme, tokens::DANGER_DEFAULT);

    let red = source("rt-red", png_solid(64, 64, [255, 0, 0, 255]));
    let blue = source("rt-blue", png_solid(64, 64, [0, 0, 255, 255]));
    let semi = source("rt-semi", png_solid(64, 64, [0, 0, 255, 128]));
    let bad = source("rt-bad", b"not an image".to_vec());
    let svg = source("rt-svg", svg_split().as_bytes().to_vec());

    let state = State {
        source: red,
        size: 64.0,
        show_box: false,
        loads: 0,
        errors: 0,
        pings: 0,
    };
    let mut session = ViewSession::new(
        theme,
        UiScale::new(1.0).expect("缩放"),
        ReducedMotion::Full,
        Arc::new(ManualClock::new()),
        state,
        view,
        update,
    )
    .expect("ViewSession 打开真实窗口");

    // 1) 初始 PNG：异步解码后 Loaded → on_load 一次 → update 计一次；画面出现红色。
    let loaded = capture_until(&mut session, Duration::from_secs(10), "PNG 加载", |s| {
        s.loads >= 1
    });
    assert_eq!(session.state().loads, 1, "on_load 恰好一次");
    assert_eq!(session.state().errors, 0);
    assert_rgb(&loaded, 32, 32, [255, 0, 0], 2, "PNG 红色中心");
    assert_rgb(&loaded, 8, 8, [255, 0, 0], 2, "PNG 红色近角");
    assert_rgb(&loaded, 100, 100, canvas, 2, "图像盒子外为画布背景");
    // 再次捕获与普通重建不重复 on_load。
    let again = session.capture().expect("再次捕获");
    assert_eq!(session.state().loads, 1);
    assert_rgb(&again.image, 32, 32, [255, 0, 0], 2, "重复帧仍为红色");
    session.sender().send(Msg::Ping);
    let pinged = session.capture().expect("Ping 后捕获");
    assert_eq!(session.state().pings, 1, "Ping 消息触发 update/重建");
    assert_eq!(session.state().loads, 1, "普通重建不重复 on_load");
    assert_rgb(&pinged.image, 32, 32, [255, 0, 0], 2, "Ping 后仍为红色");

    // 2) 半透明 PNG：直通 alpha 与 BG_CANVAS 的 sRGB source-over。
    session.sender().send(Msg::SetSource(semi, 64.0));
    let semi_image = capture_until(
        &mut session,
        Duration::from_secs(10),
        "半透明加载",
        |s| s.loads >= 2,
    );
    assert_eq!(session.state().loads, 2, "新来源请求交付一次 on_load");
    let expected = blend_over([0, 0, 255], 128, canvas);
    assert_rgb(
        &semi_image,
        32,
        32,
        expected,
        2,
        "半透明蓝与画布 sRGB source-over",
    );

    // 3) 切换来源到纯蓝：旧红图不残留；新请求 on_load 一次。
    session.sender().send(Msg::SetSource(blue, 64.0));
    let blue_image = capture_until(&mut session, Duration::from_secs(10), "蓝色加载", |s| {
        s.loads >= 3
    });
    assert_eq!(session.state().loads, 3);
    assert_rgb(&blue_image, 32, 32, [0, 0, 255], 2, "切换后中心为蓝色");
    assert_rgb(
        &blue_image,
        8,
        8,
        [0, 0, 255],
        2,
        "切换后近角为蓝色（旧红不残留）",
    );

    // 4) 坏来源：Error 占位（中性表面 + danger 边框），盒子不变，on_error 一次；重复重建不重复。
    session.sender().send(Msg::SetSource(bad, 64.0));
    let error_image = capture_until(&mut session, Duration::from_secs(10), "错误占位", |s| {
        s.errors >= 1
    });
    assert_eq!(session.state().errors, 1, "on_error 恰好一次");
    assert_eq!(session.state().loads, 3, "失败不增加 on_load");
    // error 占位 chrome（image-assets §4）：盒内居中画 error 图标（danger.default 矢量墨迹），
    // 表面仍是 BG_SUBTLE、边框仍是 danger；图标之外的 (10,10) 与 (2,2) 保持中性表面。
    assert_rgb(
        &error_image,
        10,
        10,
        subtle,
        2,
        "Error 中性占位表面（图标之外）",
    );
    assert_rgb(&error_image, 2, 2, subtle, 2, "Error 表面内部");
    let icon_center = error_image.pixel(32, 32).expect("Error 盒中心像素");
    assert!(
        icon_center[..3]
            .iter()
            .zip(subtle.iter())
            .any(|(actual, expected)| actual.abs_diff(*expected) > 8),
        "Error 占位中心应画 error 图标墨迹（danger 矢量路径），实际 {icon_center:?}"
    );
    assert_rgb(&error_image, 0, 0, danger, 2, "Error 1dp danger 边框");
    assert_rgb(
        &error_image,
        100,
        100,
        canvas,
        2,
        "Error 盒子外仍为画布背景",
    );
    session.sender().send(Msg::Ping);
    let after_ping = session.capture().expect("失败后 Ping 捕获");
    assert_eq!(session.state().errors, 1, "同来源重建不重复 on_error");
    assert_eq!(session.state().loads, 3);
    assert_rgb(
        &after_ping.image,
        10,
        10,
        subtle,
        2,
        "失败占位保持（图标之外）",
    );
    let icon_center_after = after_ping.image.pixel(32, 32).expect("Error 盒中心像素");
    assert!(
        icon_center_after[..3]
            .iter()
            .zip(subtle.iter())
            .any(|(actual, expected)| actual.abs_diff(*expected) > 8),
        "重建后 error 图标仍在，实际 {icon_center_after:?}"
    );

    // 5) SVG（40×40）：在 ViewHost 中加载并绘制（左半品红、右半青）；边界清晰。
    session.sender().send(Msg::SetSource(svg, 40.0));
    let svg_image = capture_until(&mut session, Duration::from_secs(10), "SVG 加载", |s| {
        s.loads >= 4
    });
    assert_eq!(session.state().loads, 4, "SVG 请求交付一次 on_load");
    assert_eq!(session.state().errors, 1);
    assert_rgb(&svg_image, 10, 20, [255, 0, 255], 2, "SVG 左半品红");
    assert_rgb(&svg_image, 30, 20, [0, 255, 255], 2, "SVG 右半青");
    assert_rgb(&svg_image, 19, 20, [255, 0, 255], 2, "SVG 100% 边界左像素");
    assert_rgb(&svg_image, 20, 20, [0, 255, 255], 2, "SVG 100% 边界右像素");
    assert_rgb(&svg_image, 60, 20, canvas, 2, "SVG 盒子外为画布背景");

    // 6) 视图移除（切到 Box 根）：图像卸载、不再绘制；再回到图像（同来源仍缓存）重新请求 on_load 一次。
    session.sender().send(Msg::SetBox);
    let box_image = capture_until(
        &mut session,
        Duration::from_secs(10),
        "切到 Box 根",
        |s| s.show_box,
    );
    assert_rgb(&box_image, 10, 20, canvas, 2, "移除图像后只画 Box 背景");
    assert_rgb(&box_image, 32, 32, canvas, 2, "移除图像后原位置为画布背景");
    let loads_before = session.state().loads;
    session.sender().send(Msg::Ping);
    let box_after = session.capture().expect("Box 根下 Ping");
    assert_eq!(session.state().loads, loads_before, "移除后不交付 on_load");
    assert_rgb(&box_after.image, 10, 20, canvas, 2, "仍只画 Box 背景");
    session.sender().send(Msg::SetImage);
    let remounted = capture_until(
        &mut session,
        Duration::from_secs(10),
        "重新挂载图像",
        |s| s.loads > loads_before,
    );
    assert_eq!(
        session.state().loads,
        loads_before + 1,
        "重新挂载交付一次 on_load"
    );
    assert_rgb(
        &remounted,
        10,
        20,
        [255, 0, 255],
        2,
        "重新挂载后 SVG 左半品红",
    );
    assert_rgb(
        &remounted,
        30,
        20,
        [0, 255, 255],
        2,
        "重新挂载后 SVG 右半青",
    );
    assert_eq!(session.state().errors, 1);
}
