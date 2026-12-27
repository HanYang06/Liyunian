//! 滚动接线真实窗口测试（`ScrollArea` 在 `ViewHost` 下工作）：视口裁剪与内容像素、滚轮滚动、程序化
//! `scroll_to`、`scroll_to_animated` 逐帧推进、`on_scroll` 消息与最终偏移、滚动条 overlay 显隐/淡出与
//! `next_deadline` 帧调度、空闲 0 帧。
//!
//! 本文件只启动一次真实 GPUI 会话（一个测试二进制只能 `application().run` 一次）。

#![allow(
    clippy::float_cmp,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::needless_pass_by_value
)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{Color, CssAdapter, KvAdapter, Token};
use gelv_ui::Clock;
use gelv_ui::box_model::FillWeight;
use gelv_ui::geometry::Point;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, CapturedImage, ViewRunStep};
use gelv_ui::{
    Box, Element, ManualClock, MessageSender, ScrollArea, ScrollAxis, ScrollBarVisibility,
    ScrollState, SizeRule, Theme, TransitionTokens, UiScale, VStack, tokens,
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

/// 应用状态：父层持有的滚动句柄（共享）、`on_scroll` 回调日志、注入时钟与过渡 token。
struct State {
    scroll: ScrollState,
    log: Vec<f64>,
    clock: Arc<ManualClock>,
    tokens: TransitionTokens,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    /// `on_scroll` 回调消息：记录发出时的 `state.offset().y`（最后一次应等于最终偏移）。
    Scrolled,
    /// 程序化立即滚动到纵向偏移。
    ScrollTo(f64),
    /// 程序化动画滚动到纵向偏移（`ScrollTo` 过渡时长/曲线取真实主题 token）。
    Animate(f64),
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Scrolled => state.log.push(state.scroll.offset().y),
        Msg::ScrollTo(y) => state.scroll.scroll_to(Point::new(0.0, y)),
        Msg::Animate(y) => {
            let started = state.scroll.scroll_to_animated(
                Point::new(0.0, y),
                &state.tokens,
                ReducedMotion::Full,
                state.clock.now(),
            );
            assert!(started, "Full 模式下应启动动画");
        }
    }
}

fn row(background: Token<Color>) -> Box {
    Box::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_6)) // 24dp
        .background(background)
}

fn view(state: &State) -> Element<Msg> {
    // 根 = 纵向 ScrollArea：视口固定 96×64dp（SPACE_10 × SPACE_9）、滚动条 Auto；内容 4 行 × 24dp = 96dp。
    let content = VStack::new()
        .child(row(tokens::ACCENT_DEFAULT))
        .child(row(tokens::DANGER_DEFAULT))
        .child(row(tokens::INFO_DEFAULT))
        .child(row(tokens::SUCCESS_DEFAULT));
    ScrollArea::new(state.scroll.clone())
        .axis(ScrollAxis::Vertical)
        .scrollbar(ScrollBarVisibility::Auto)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .on_scroll(Msg::Scrolled)
        .child(content)
        .into()
}

#[test]
fn scroll_area_clips_paints_scrolls_fades_and_reports_final_offset() {
    let theme = theme();
    let accent = rgb_of(&theme, tokens::ACCENT_DEFAULT);
    let danger = rgb_of(&theme, tokens::DANGER_DEFAULT);
    let info = rgb_of(&theme, tokens::INFO_DEFAULT);
    let success = rgb_of(&theme, tokens::SUCCESS_DEFAULT);
    let thumb = rgb_of(&theme, tokens::BORDER_STRONG);
    let clock = Arc::new(ManualClock::new());
    let tokens = TransitionTokens::from_theme(&theme);
    let state = State {
        scroll: ScrollState::new(),
        log: Vec::new(),
        clock: Arc::clone(&clock),
        tokens,
    };
    let steps = vec![
        ViewRunStep::WaitIdle,
        ViewRunStep::Capture("initial".to_string()),
        // 滚轮 +10dp（指针在内容上）：内容上移 10dp，Auto 滚动条因滚动活动显示。
        ViewRunStep::Scroll {
            x: 10.0,
            y: 10.0,
            dy: 10.0,
        },
        ViewRunStep::Capture("after-wheel".to_string()),
        // 空闲 1000ms 后进入淡出（opacity 从 1 开始）、再 90ms 淡出结束隐藏（ScrollbarFade fast=90ms）。
        ViewRunStep::AdvanceClock(Duration::from_millis(1000)),
        ViewRunStep::Capture("fade-start".to_string()),
        ViewRunStep::AdvanceClock(Duration::from_millis(90)),
        ViewRunStep::Capture("fade-end".to_string()),
        // 淡出结束之后没有待办：推进时钟不请求帧（空闲 0 帧）。
        ViewRunStep::AdvanceClock(Duration::from_millis(5000)),
        // 程序化立即滚动到底（32dp）：偏移实际变化 → on_scroll 入队（下一帧 update 读到最终偏移）。
        ViewRunStep::Send(Msg::ScrollTo(32.0)),
        ViewRunStep::Capture("bottom".to_string()),
        // 程序化回到顶部。
        ViewRunStep::Send(Msg::ScrollTo(0.0)),
        ViewRunStep::Capture("top".to_string()),
        // 程序化动画：中途帧（final_offset=false）→ 结束帧（final_offset=true，偏移=最终值）。
        ViewRunStep::Send(Msg::Animate(32.0)),
        ViewRunStep::AdvanceClock(Duration::from_millis(40)),
        ViewRunStep::Capture("anim-mid".to_string()),
        ViewRunStep::AdvanceClock(Duration::from_millis(500)),
        ViewRunStep::Capture("anim-end".to_string()),
        // 动画结束后的滚动条淡出：空闲 1000ms → 淡出开始帧；再 90ms → 隐藏帧；之后空闲 0 帧。
        ViewRunStep::AdvanceClock(Duration::from_millis(1000)),
        ViewRunStep::AdvanceClock(Duration::from_millis(90)),
        ViewRunStep::AdvanceClock(Duration::from_millis(5000)),
        ViewRunStep::CloseWindow,
    ];
    let report = testing::run_view_script(
        theme.clone(),
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::clone(&clock),
        state,
        view,
        update,
        steps,
    )
    .expect("滚动接线视图宿主会话成功");
    let step = |index: usize| &report.steps[index];
    let capture = |name: &str| -> &CapturedImage {
        &report
            .captures
            .iter()
            .find(|capture| capture.name == name)
            .unwrap_or_else(|| panic!("缺少截图 {name}"))
            .image
    };
    // 初始：空闲 0 帧；像素 = 视口内三行（第三行被视口裁到 64dp，第四行不画）。
    assert_eq!(
        step(0).frames_after,
        step(0).frames_before,
        "挂载后空闲不请求帧"
    );
    let initial = capture("initial");
    assert_eq!(pixel_rgb(initial, 10, 10), accent, "第 1 行在视口内");
    assert_eq!(pixel_rgb(initial, 10, 30), danger, "第 2 行");
    assert_eq!(pixel_rgb(initial, 10, 55), info, "第 3 行（部分可见）");
    assert_ne!(
        pixel_rgb(initial, 10, 70),
        success,
        "第 4 行在视口外不绘制（裁剪）"
    );
    assert_ne!(pixel_rgb(initial, 10, 70), info, "视口下缘外不残留第 3 行");
    assert_eq!(
        pixel_rgb(initial, 90, 10),
        accent,
        "Auto 滚动条初始未活动：不显示（内容直达视口右缘）"
    );
    // 滚轮 +10dp：内容上移（(10,20) 从第 1 行变为第 2 行），滚动条出现（thumb 不透明 = border.strong）。
    let after_wheel = capture("after-wheel");
    assert_eq!(
        pixel_rgb(after_wheel, 10, 20),
        danger,
        "滚轮后内容上移 10dp"
    );
    assert_eq!(pixel_rgb(after_wheel, 10, 10), accent);
    assert_eq!(
        pixel_rgb(after_wheel, 90, 20),
        thumb,
        "滚动后 Auto 滚动条显示：thumb 不透明 border.strong"
    );
    assert_ne!(
        pixel_rgb(after_wheel, 90, 58),
        info,
        "轨道（半透明 border.subtle × opacity.4）覆盖在内容上"
    );
    // 淡出开始：仍显示（opacity 1）；淡出结束：滚动条隐藏、内容不受影响。
    assert_eq!(pixel_rgb(capture("fade-start"), 90, 20), thumb);
    assert_ne!(
        pixel_rgb(capture("fade-end"), 90, 20),
        thumb,
        "淡出结束后滚动条不再绘制"
    );
    assert_eq!(
        pixel_rgb(capture("fade-end"), 90, 58),
        info,
        "滚动条隐藏后露出内容"
    );
    // 淡出结束后的推进时钟：空闲 0 帧。
    assert_eq!(
        step(8).frames_after,
        step(8).frames_before,
        "淡出结束后推进时钟不请求帧"
    );
    // 程序化滚到底：内容上移 32dp → (10,10) 是第 2 行、(10,30) 第 3 行、(10,60) 第 4 行。
    let bottom = capture("bottom");
    assert_eq!(pixel_rgb(bottom, 10, 10), danger);
    assert_eq!(pixel_rgb(bottom, 10, 30), info);
    assert_eq!(pixel_rgb(bottom, 10, 60), success, "第 4 行滚入视口");
    assert_eq!(
        pixel_rgb(bottom, 90, 60),
        thumb,
        "程序化滚动也显示滚动条（thumb 在底部）"
    );
    // 程序化回顶。
    let top = capture("top");
    assert_eq!(pixel_rgb(top, 10, 10), accent);
    assert_eq!(pixel_rgb(top, 10, 55), info);
    // 动画结束：偏移 = 目标 32dp（与程序化落点同一绘制）。
    let anim_end = capture("anim-end");
    assert_eq!(pixel_rgb(anim_end, 10, 10), danger);
    assert_eq!(pixel_rgb(anim_end, 10, 60), success);
    // 状态读回：on_scroll 每次发出时的偏移；最后一条等于最终偏移 32。
    let state = report.state.expect("CloseWindow 取回状态");
    assert_eq!(
        state.scroll.offset(),
        Point::new(0.0, 32.0),
        "最终偏移 = 目标"
    );
    assert_eq!(
        state.scroll.max_offset(),
        Point::new(0.0, 32.0),
        "内容 96dp、视口 64dp → 最大偏移 32dp"
    );
    let first = state.log.first().copied().expect("滚轮滚动触发 on_scroll");
    assert!(
        (first - 10.0).abs() < 1e-3,
        "滚轮滚动触发 on_scroll（偏移 10dp，逻辑像素换算有 f32 舍入）：{first}"
    );
    assert!(
        state.log.contains(&32.0),
        "程序化滚动触发 on_scroll 且偏移为 32"
    );
    assert!(state.log.contains(&0.0), "回到顶部触发 on_scroll");
    assert!(
        state.log.iter().any(|&y| y > 0.0 && y < 32.0),
        "动画中间帧触发 on_scroll（final_offset=false），偏移在途中"
    );
    assert_eq!(
        state.log.last().copied(),
        Some(32.0),
        "最后一次 on_scroll 的偏移等于最终偏移"
    );
}
