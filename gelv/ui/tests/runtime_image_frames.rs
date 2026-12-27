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
//! ViewHost 运行时图像根的帧调度测试（run_view_script）：后台解码完成经唤醒回调请求一帧，
//! 运行时 poll 取到 Loaded 后经 MessageSender 入队 on_load 消息触发 update/重建；之后等待空闲与
//! 推进注入时钟均为 0 帧（无忙轮询）。脚本里没有任何 Send 步骤，状态推进只能来自后台唤醒。
//! 一个测试二进制只启动一次 GPUI 应用。

use std::sync::Arc;
use std::time::Duration;

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::image::ImageSource;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, CapturedImage, ViewRunStep};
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

#[derive(Clone, Debug, Default)]
struct State {
    loads: u32,
    errors: u32,
}

#[derive(Clone, Debug)]
enum Msg {
    Loaded,
    Failed,
}

fn view(_state: &State) -> Element<Msg> {
    // 每次重建都构造同 id/version/内容的来源：sync 走同源空操作，不重新发起请求。
    let source = ImageSource::from_bytes("rt-frames-red", 1, png_solid(64, 64, [255, 0, 0, 255]))
        .expect("合法 PNG 来源");
    gelv_ui::image::test_image_element::<Msg>(
        source,
        64.0,
        64.0,
        Some(Msg::Loaded),
        Some(Msg::Failed),
    )
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Loaded => state.loads += 1,
        Msg::Failed => state.errors += 1,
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

#[test]
fn background_decode_wakes_exactly_enough_frames_and_idle_requests_none() {
    let theme = testing::repository_theme(ThemeProfile::Light).expect("真实主题");
    let canvas = rgb_of(&theme, tokens::BG_CANVAS);
    let steps = vec![
        ViewRunStep::WaitIdle,
        ViewRunStep::Capture("loaded".to_string()),
        ViewRunStep::WaitIdle,
        ViewRunStep::AdvanceClock(Duration::from_millis(50)),
        ViewRunStep::WaitIdle,
        ViewRunStep::Capture("still".to_string()),
        ViewRunStep::CloseWindow,
    ];
    let report = testing::run_view_script(
        theme,
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::new(ManualClock::new()),
        State::default(),
        view,
        update,
        steps,
    )
    .expect("视图宿主脚本会话成功");
    let descriptions: Vec<&str> = report
        .steps
        .iter()
        .map(|s| s.description.as_str())
        .collect();
    assert_eq!(
        descriptions,
        vec![
            "wait_idle",
            "capture:loaded",
            "wait_idle",
            "advance_clock:50",
            "wait_idle",
            "capture:still",
            "close_window"
        ]
    );
    // 脚本没有 Send 步骤：on_load 只能来自后台解码完成唤醒的一帧（poll 取事件入队）与消息帧（update）。
    let state = report.state.expect("CloseWindow 步骤取回状态");
    assert_eq!(state.loads, 1, "后台解码完成后 on_load 恰好交付一次");
    assert_eq!(state.errors, 0, "解码不应失败");
    // 稳定后：等待空闲、推进注入时钟、再次等待均不请求帧（无忙轮询）。
    for step in &report.steps[2..=5] {
        assert_eq!(
            step.frames_after, step.frames_before,
            "步骤 {} 空闲不应产生帧",
            step.description
        );
    }
    // 总帧数只包含首帧、完成唤醒帧与 on_load 消息帧（少量抖动余量），远小于忙轮询会产生的帧数。
    assert!(
        report.frames >= 2,
        "至少首帧 + 唤醒/消息帧（实际 {}）",
        report.frames
    );
    assert!(
        report.frames <= 16,
        "空闲与推进时钟不应产生大量帧（实际 {}）",
        report.frames
    );
    let names: Vec<&str> = report.captures.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, vec!["loaded", "still"]);
    for capture in &report.captures {
        assert_rgb(&capture.image, 32, 32, [255, 0, 0], 2, "PNG 中心红色");
        assert_rgb(&capture.image, 8, 8, [255, 0, 0], 2, "PNG 近左上角红色");
        assert_rgb(&capture.image, 100, 100, canvas, 2, "盒子外画布背景");
    }
    assert!(report.first_frame_ms > 0.0);
}
