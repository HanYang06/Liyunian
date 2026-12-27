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
//! ViewHost 运行时图像：ImageDecodeGate 阻塞后台解码时的 Loading 占位、UI 不阻塞（消息/帧/捕获
//! 仍响应）、释放闸门后解码完成唤醒并交付 on_load 一次、阻塞期间视图移除取消请求且不交付旧事件。
//! 一个测试二进制只启动一次 GPUI 应用。

use std::sync::Arc;
use std::time::{Duration, Instant};

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::image::{ImageDecodeGate, ImageSource, set_runtime_image_decode_gate};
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

/// 构造来源。
fn source(id: &str, bytes: Vec<u8>) -> ImageSource {
    ImageSource::from_bytes(id, 1, bytes).expect("合法来源")
}

/// 闸门守卫：即使测试 panic 也先释放闸门并清除全局钩子（声明在 session 之后 → 先于 session drop），
/// 避免运行时 Drop 时工作线程仍阻塞在闸门前。
struct GateGuard(ImageDecodeGate);

impl Drop for GateGuard {
    fn drop(&mut self) {
        self.0.release();
        set_runtime_image_decode_gate(None);
    }
}

#[derive(Clone, Debug)]
struct State {
    source: ImageSource,
    show_box: bool,
    loads: u32,
    errors: u32,
    pings: u32,
}

#[derive(Clone, Debug)]
enum Msg {
    Loaded,
    Failed,
    SetSource(ImageSource),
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
        Msg::SetSource(source) => state.source = source,
        Msg::SetBox => state.show_box = true,
        Msg::SetImage => state.show_box = false,
        Msg::Ping => state.pings += 1,
    }
}

/// 循环捕获直到状态谓词成立，超时 panic。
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

#[test]
fn runtime_image_gate_blocks_decode_keeps_ui_responsive_and_cancels_on_unmount() {
    let theme = light_theme();
    let canvas = rgb_of(&theme, tokens::BG_CANVAS);
    let subtle = rgb_of(&theme, tokens::BG_SUBTLE);
    let red = source("gate-red", png_solid(64, 64, [255, 0, 0, 255]));
    let green = source("gate-green", png_solid(64, 64, [0, 255, 0, 255]));

    let gate = ImageDecodeGate::new(); // 初始关闭：后台解码在闸门前阻塞
    set_runtime_image_decode_gate(Some(gate.clone()));
    let mut session = ViewSession::new(
        theme,
        UiScale::new(1.0).expect("缩放"),
        ReducedMotion::Full,
        Arc::new(ManualClock::new()),
        State {
            source: red,
            show_box: false,
            loads: 0,
            errors: 0,
            pings: 0,
        },
        view,
        update,
    )
    .expect("ViewSession 打开真实窗口");
    let _guard = GateGuard(gate.clone());

    // 闸门阻塞：首帧稳定后仍是 Loading 占位（color.bg.subtle，无边框、无旧图、无回调）。
    assert_eq!(session.state().loads, 0, "解码被闸门挡住，尚未 on_load");
    let loading = session.capture().expect("Loading 占位捕获");
    assert_eq!(session.state().loads, 0);
    assert_rgb(&loading.image, 32, 32, subtle, 2, "Loading 中性占位表面");
    assert_rgb(&loading.image, 0, 0, subtle, 2, "Loading 占位无边框");
    assert_rgb(
        &loading.image,
        100,
        100,
        canvas,
        2,
        "Loading 盒子外画布背景",
    );

    // UI 不阻塞：被闸门挡住时消息仍被处理、update/重建与捕获在宽松时间上界内完成。
    let started = Instant::now();
    session.sender().send(Msg::Ping);
    let pinged = session.capture().expect("阻塞期间 Ping 捕获");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "解码阻塞时 UI 不得阻塞（耗时 {:?}）",
        started.elapsed()
    );
    assert_eq!(session.state().pings, 1, "阻塞期间消息仍触发 update");
    assert_eq!(session.state().loads, 0, "仍在 Loading");
    assert_rgb(
        &pinged.image,
        32,
        32,
        subtle,
        2,
        "Ping 重建后仍为 Loading 占位",
    );
    let started = Instant::now();
    session.sender().send(Msg::Ping);
    let _ = session.capture().expect("第二次 Ping 捕获");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "第二次消息仍及时处理"
    );
    assert_eq!(session.state().pings, 2);
    assert_eq!(session.state().loads, 0);

    // 释放闸门：解码完成唤醒一帧 → Loaded → on_load 一次 → 画面出现红色。
    gate.release();
    let loaded = capture_until(
        &mut session,
        Duration::from_secs(10),
        "闸门释放后加载",
        |s| s.loads >= 1,
    );
    assert_eq!(session.state().loads, 1, "解码完成后 on_load 恰好一次");
    assert_eq!(session.state().errors, 0);
    assert_rgb(&loaded, 32, 32, [255, 0, 0], 2, "Loaded 后 PNG 红色");
    assert_rgb(&loaded, 8, 8, [255, 0, 0], 2, "Loaded 后近角红色");
    assert_rgb(&loaded, 100, 100, canvas, 2, "Loaded 盒子外画布背景");

    // 阻塞期间切来源再移除图像：取消请求；释放闸门后不交付 on_load/on_error。
    gate.close();
    session.sender().send(Msg::SetSource(green));
    let switched = capture_until(
        &mut session,
        Duration::from_secs(10),
        "切换来源 Loading",
        |s| s.loads == 1 && !s.show_box,
    );
    assert_rgb(
        &switched,
        32,
        32,
        subtle,
        2,
        "切换来源后立即回 Loading 占位（旧红不残留）",
    );
    assert_eq!(session.state().loads, 1);
    session.sender().send(Msg::SetBox);
    let boxed = capture_until(&mut session, Duration::from_secs(10), "移除图像", |s| {
        s.show_box
    });
    assert_rgb(&boxed, 32, 32, canvas, 2, "移除图像后只画 Box 背景");
    gate.release();
    // 给后台线程与消息循环一点时间确认没有旧事件到达；再经 Ping 强制一次重建/捕获。
    std::thread::sleep(Duration::from_millis(80));
    session.sender().send(Msg::Ping);
    let after_cancel = session.capture().expect("取消后捕获");
    assert_eq!(session.state().loads, 1, "取消的请求不交付 on_load");
    assert_eq!(session.state().errors, 0, "取消的请求不交付 on_error");
    assert_eq!(session.state().pings, 3);
    assert_rgb(
        &after_cancel.image,
        32,
        32,
        canvas,
        2,
        "取消后仍只画 Box 背景",
    );

    // 重新回到图像（新请求）：闸门已放行，加载绿色并交付一次 on_load。
    session.sender().send(Msg::SetImage);
    let reloaded = capture_until(
        &mut session,
        Duration::from_secs(10),
        "重新挂载图像",
        |s| s.loads >= 2,
    );
    assert_eq!(session.state().loads, 2, "重新挂载的来源交付一次 on_load");
    assert_rgb(&reloaded, 32, 32, [0, 255, 0], 2, "重新挂载后 PNG 绿色");
    assert_rgb(&reloaded, 100, 100, canvas, 2, "重新挂载后盒子外画布背景");

    drop(session);
    set_runtime_image_decode_gate(None);
}
