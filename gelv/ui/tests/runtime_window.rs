//! `ViewHost` 真实窗口集成测试（Box 根）：消息闭环、跨线程投递、同帧多批、空闲 0 帧、绘制与关闭。
//!
//! 本文件只启动一次真实 GPUI 会话（一个测试二进制只能 `application().run` 一次）。

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]
#![allow(clippy::float_cmp)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{Color, CssAdapter, KvAdapter, Token};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, CapturedImage, ViewRunStep};
use gelv_ui::{Box, Element, ManualClock, Theme, UiScale, tokens};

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

/// 应用状态：计数与消息日志（测试里由 `update` 独占修改）。
#[derive(Default)]
struct State {
    count: u32,
    log: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Inc,
    /// 需要 3 批自投递才能到达 count=5 的链式消息（验证同帧多批只出一帧）。
    Chain,
}

fn view(state: &State) -> Element<Msg> {
    // 根 Box 铺满视口；计数改变背景色，用来证明“消息→update→view→重建→绘制”闭环。
    let background = match state.count {
        0 => tokens::BG_CANVAS,
        1 => tokens::DANGER_DEFAULT,
        2 => tokens::ACCENT_DEFAULT,
        _ => tokens::INFO_DEFAULT,
    };
    Element::from(Box::new().background(background))
}

fn update(state: &mut State, message: Msg, sender: &gelv_ui::MessageSender<Msg>) {
    match message {
        Msg::Inc => {
            state.count += 1;
            state.log.push(state.count);
        }
        Msg::Chain => {
            if state.count < 5 {
                state.count += 1;
                state.log.push(state.count);
                sender.send(Msg::Chain);
            }
        }
    }
}

#[test]
fn view_host_runs_message_loop_frames_and_paints_on_a_real_window() {
    let light = theme();
    let canvas = rgb_of(&light, tokens::BG_CANVAS);
    let danger = rgb_of(&light, tokens::DANGER_DEFAULT);
    let accent = rgb_of(&light, tokens::ACCENT_DEFAULT);
    let info = rgb_of(&light, tokens::INFO_DEFAULT);
    let steps = vec![
        ViewRunStep::WaitIdle,
        ViewRunStep::Capture("initial".to_string()),
        ViewRunStep::Send(Msg::Inc),
        ViewRunStep::Capture("after-inc".to_string()),
        ViewRunStep::SendFromThread(Msg::Inc),
        ViewRunStep::Capture("after-thread".to_string()),
        ViewRunStep::Send(Msg::Chain),
        ViewRunStep::Capture("after-chain".to_string()),
        ViewRunStep::AdvanceClock(Duration::from_millis(200)),
        ViewRunStep::WaitIdle,
        ViewRunStep::Key("tab"),
        ViewRunStep::WaitIdle,
        ViewRunStep::Click { x: 10.0, y: 10.0 },
        ViewRunStep::WaitIdle,
        ViewRunStep::Capture("final".to_string()),
        ViewRunStep::CloseWindow,
    ];
    let report = testing::run_view_script(
        light.clone(),
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::new(ManualClock::new()),
        State::default(),
        view,
        update,
        steps,
    )
    .expect("视图宿主脚本会话成功");
    let step = |index: usize| &report.steps[index];
    assert_eq!(step(0).description, "wait_idle");
    assert_eq!(
        step(0).frames_after,
        step(0).frames_before,
        "空闲时（无消息/无过渡/无输入）不请求帧"
    );
    // 消息唤醒：单条消息产生一帧。
    assert!(
        step(2).frames_after > step(2).frames_before,
        "MessageSender::send 应唤醒一帧"
    );
    assert_eq!(
        step(2).frames_after - step(2).frames_before,
        1,
        "单条消息只出一帧"
    );
    // 跨线程 send：同样入队并唤醒。
    assert!(
        step(4).frames_after > step(4).frames_before,
        "后台线程 send 应唤醒一帧"
    );
    // 链式自投递：同帧多批、一次绘制。
    assert_eq!(
        step(6).frames_after - step(6).frames_before,
        1,
        "update 内自投递的多批消息在同一帧完成（只出一帧）"
    );
    // 推进注入时钟但无过渡/计时器：不产生帧；等待空闲、Tab、点击无目标都不产生帧。
    assert_eq!(
        step(8).frames_after,
        step(8).frames_before,
        "推进 ManualClock 不强制帧（没有到期过渡/计时器）"
    );
    assert_eq!(step(9).frames_after, step(9).frames_before);
    // Tab 在无焦点目标时路由到 KeyDispatcher/FocusModel 但不改变状态；GPUI 的按键分发本身可能调度一帧绘制，
    // 因此这里不断言帧数不变（运行时不发消息、不重建；下一次等待空闲后应回到 0 帧）。
    assert_eq!(
        step(11).frames_after,
        step(11).frames_before,
        "按键分发后等待空闲不再产生帧"
    );
    assert_eq!(
        step(13).frames_after,
        step(13).frames_before,
        "点击无命中/无聚焦目标后不残留刷新"
    );
    // 关闭窗口 → 状态交还、报告以 Ok 结束。
    assert_eq!(step(15).description, "close_window");
    let state = report.state.expect("CloseWindow 步骤取回状态");
    assert_eq!(state.count, 5);
    assert_eq!(state.log, vec![1, 2, 3, 4, 5], "FIFO 顺序与批间自投递顺序");
    // 截图验证绘制闭环：初始画布色 → Inc 后危险色 → 线程 Inc 后强调色 → Chain 后信息色。
    let names: Vec<&str> = report.captures.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "initial",
            "after-inc",
            "after-thread",
            "after-chain",
            "final"
        ]
    );
    let probe = |index: usize| pixel_rgb(&report.captures[index].image, 100, 100);
    assert_eq!(probe(0), canvas, "初始视图画布色");
    assert_eq!(probe(1), danger, "第一次消息后重建为危险底色");
    assert_eq!(probe(2), accent, "跨线程消息后重建为强调底色");
    assert_eq!(probe(3), info, "链式消息后重建为信息底色");
    assert_eq!(probe(4), info, "无状态变化时画面保持");
    assert!(
        report.frames >= 5,
        "至少初始帧 + 3 次消息帧 + 截图帧（实际 {}）",
        report.frames
    );
    assert!(report.first_frame_ms > 0.0);
    assert!(report.system_scale > 0.0);
}
