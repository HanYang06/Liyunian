//! `ViewHost` 布局集成真实窗口测试：HStack/gap、Text 叶、Adaptive 选中方案（Expanded/Compact）、SplitPane 两窗格。
//! 一个测试二进制只启动一次真实 GPUI 会话。

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    clippy::float_cmp
)]

use std::path::PathBuf;
use std::sync::Arc;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{Color, CssAdapter, KvAdapter, Token};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, CapturedImage, ViewRunStep};
use gelv_ui::{
    Adaptive, Box, Element, HStack, ManualClock, SizeRule, SplitDirection, SplitPane, SplitRatio,
    SplitState, Text, Theme, UiScale, tokens,
};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn theme() -> Theme {
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir(repo_root().join("themes"), &adapter);
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

fn rgb_of(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

fn pixel_rgb(image: &CapturedImage, x: u32, y: u32) -> [u8; 3] {
    let pixel = image.pixel(x, y).expect("像素坐标落在图像内");
    [pixel[0], pixel[1], pixel[2]]
}

fn differing_from(
    image: &CapturedImage,
    background: [u8; 3],
    x0: u32,
    x1: u32,
    y0: u32,
    y1: u32,
) -> usize {
    let mut count = 0;
    for y in y0..y1.min(image.height()) {
        for x in x0..x1.min(image.width()) {
            let pixel = pixel_rgb(image, x, y);
            let delta = pixel[0]
                .abs_diff(background[0])
                .max(pixel[1].abs_diff(background[1]))
                .max(pixel[2].abs_diff(background[2]));
            if delta > 40 {
                count += 1;
            }
        }
    }
    count
}

#[derive(Default)]
struct State {
    count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Inc,
}

fn block(token: Token<Color>) -> Box {
    Box::new()
        .width(SizeRule::fixed(tokens::SPACE_8))
        .height(SizeRule::fixed(tokens::SPACE_7))
        .background(token)
}

fn adaptive() -> Adaptive<Msg> {
    Adaptive::new()
        .compact(block(tokens::DANGER_DEFAULT))
        .medium(block(tokens::ACCENT_DEFAULT))
        .expanded(block(tokens::INFO_DEFAULT))
}

fn view(state: &State) -> Element<Msg> {
    match state.count {
        0 => {
            // HStack：红 48dp + gap 16dp + 蓝 48dp + 16dp + Text 叶。
            let stack = HStack::new()
                .gap(tokens::SPACE_5)
                .child(block(tokens::DANGER_DEFAULT))
                .child(block(tokens::ACCENT_DEFAULT))
                .child(Text::body("Hello 理与念 layout"));
            Element::from(stack)
        }
        1 => {
            // 根 Adaptive 为 Fill → 容器宽 1600dp（125% 显示下 1280 逻辑像素）→ Expanded。
            Element::from(adaptive())
        }
        2 => {
            // 96dp 宽的 HStack 容器里放 Adaptive → 可用内联宽 96dp < 640dp → Compact。
            let stack = HStack::new()
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_7))
                .child(adaptive());
            Element::from(stack)
        }
        _ => {
            // SplitPane：横向 50/50，左红右蓝。
            let state = SplitState::new(SplitRatio::HALF);
            let split = SplitPane::new(SplitDirection::Horizontal, state)
                .first(block(tokens::DANGER_DEFAULT))
                .second(block(tokens::ACCENT_DEFAULT));
            Element::from(split)
        }
    }
}

fn update(state: &mut State, message: Msg, _sender: &gelv_ui::MessageSender<Msg>) {
    match message {
        Msg::Inc => state.count += 1,
    }
}

#[test]
fn view_host_lays_out_layout_primitives_and_selects_adaptive_plan() {
    let host_theme = theme();
    let danger = rgb_of(&host_theme, tokens::DANGER_DEFAULT);
    let accent = rgb_of(&host_theme, tokens::ACCENT_DEFAULT);
    let info = rgb_of(&host_theme, tokens::INFO_DEFAULT);
    let steps = vec![
        ViewRunStep::WaitIdle,
        ViewRunStep::Capture("stack".to_string()),
        ViewRunStep::Send(Msg::Inc),
        ViewRunStep::WaitIdle,
        ViewRunStep::Capture("adaptive-expanded".to_string()),
        ViewRunStep::Send(Msg::Inc),
        ViewRunStep::WaitIdle,
        ViewRunStep::Capture("adaptive-compact".to_string()),
        ViewRunStep::Send(Msg::Inc),
        ViewRunStep::WaitIdle,
        ViewRunStep::Capture("split".to_string()),
        ViewRunStep::CloseWindow,
    ];
    let report = testing::run_view_script(
        host_theme,
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::new(ManualClock::new()),
        State::default(),
        view,
        update,
        steps,
    )
    .expect("布局原语视图宿主会话成功");
    let state = report.state.expect("状态取回");
    assert_eq!(state.count, 3);
    let names: Vec<&str> = report.captures.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["stack", "adaptive-expanded", "adaptive-compact", "split"]
    );
    // 1) HStack：红在 [0,48)dp、gap [48,64)dp 是背景、蓝在 [64,112)dp、Text 叶墨迹在 x≥128dp。
    let stack = &report.captures[0].image;
    let bg = pixel_rgb(stack, stack.width() - 8, stack.height() - 8);
    assert_eq!(pixel_rgb(stack, 10, 10), danger, "HStack 第一个子项（红）");
    assert_eq!(
        pixel_rgb(stack, 56, 10),
        bg,
        "HStack gap 区域应是背景（16dp gap）"
    );
    assert_eq!(pixel_rgb(stack, 74, 10), accent, "HStack 第二个子项（蓝）");
    let ink = differing_from(stack, bg, 128, 600, 0, 40);
    assert!(ink > 20, "HStack 里的 Text 叶应画出字形墨迹（{ink} 像素）");
    // 2) Adaptive 根（容器宽 1600dp → Expanded）：信息色，无红/蓝。
    let expanded = &report.captures[1].image;
    assert_eq!(
        pixel_rgb(expanded, 10, 10),
        info,
        "Expanded 方案应显示（信息色）"
    );
    assert_ne!(pixel_rgb(expanded, 10, 10), danger);
    assert_ne!(pixel_rgb(expanded, 10, 10), accent);
    // 3) Adaptive 在 96dp 容器里 → Compact：危险色，未选方案不出现。
    let compact = &report.captures[2].image;
    let compact_bg = pixel_rgb(compact, compact.width() - 8, compact.height() - 8);
    assert_eq!(
        pixel_rgb(compact, 10, 10),
        danger,
        "Compact 方案应显示（危险色）"
    );
    assert_eq!(
        pixel_rgb(compact, 100, 10),
        compact_bg,
        "96dp 容器外无 Adaptive 绘制"
    );
    // 4) SplitPane 横向 50/50：左红、右蓝（分隔条约 1dp 在中间）。
    let split = &report.captures[3].image;
    let app_scale = UiScale::ONE.app_scale(report.system_scale);
    let dp_width = report.viewport_logical.width / f64::from(app_scale);
    let mid = dp_width / 2.0;
    assert_eq!(
        pixel_rgb(split, 20, 10),
        danger,
        "SplitPane 第一窗格（左红）"
    );
    assert_eq!(
        pixel_rgb(split, (mid + 20.0) as u32, 10),
        accent,
        "SplitPane 第二窗格（右蓝，mid={mid}dp）"
    );
}
