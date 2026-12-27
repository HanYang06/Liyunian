//! M4 真实窗口样例（Box 根）：ViewSession 驱动一个最小计数器面板（根背景随消息变化），
//! 验证初始画面与 Box 路径几何、后台线程/本线程 sender 投递、update 重建、截图变化与脚本无副作用。
//! 当前运行时只挂载 Box/Text/布局原语；交互/滚动/浮层节点的 CPU 样例见 fixtures_surface.rs。
//! 一个测试二进制只启动一次 GPUI 应用。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::sync::Arc;
use std::time::Duration;

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, CapturedImage, ViewNodeKind, ViewSession};
use gelv_ui::{Box, Element, ManualClock, MessageSender, SizeRule, Theme, UiScale, tokens};

fn theme() -> Theme {
    testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题必须能准备")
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

fn approx(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "实际 {actual}，期望 {expected}"
    );
}

#[derive(Clone, Default)]
struct State {
    count: u32,
    log: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Inc,
}

/// 最小应用：根盒铺满视口（padding 4dp、clip），根背景随计数变化；两个子盒用于路径几何断言。
fn view(state: &State) -> Element<Msg> {
    let background = match state.count {
        0 => tokens::BG_CANVAS,
        1 => tokens::DANGER_DEFAULT,
        _ => tokens::SUCCESS_DEFAULT,
    };
    let scene = Box::new()
        .background(background)
        .padding(tokens::SPACE_2)
        .clip(true)
        .child(
            Box::new()
                .offset(tokens::SPACE_5, tokens::SPACE_5)
                .width(SizeRule::fixed(tokens::SPACE_9))
                .height(SizeRule::fixed(tokens::SPACE_9))
                .background(tokens::BG_SURFACE),
        )
        .child(
            Box::new()
                .offset(tokens::SPACE_10, tokens::SPACE_5)
                .width(SizeRule::fixed(tokens::SPACE_7))
                .height(SizeRule::fixed(tokens::SPACE_7))
                .background(tokens::BG_SUBTLE),
        );
    Element::from(scene)
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Inc => {
            state.count += 1;
            state.log.push(state.count);
        }
    }
}

#[test]
fn fixtures_app_box_root_view_session_counter_smoke() {
    let light = theme();
    let canvas = rgb_of(&light, tokens::BG_CANVAS);
    let danger = rgb_of(&light, tokens::DANGER_DEFAULT);
    let success = rgb_of(&light, tokens::SUCCESS_DEFAULT);
    let clock = Arc::new(ManualClock::new());
    let ui_scale = UiScale::new(1.0).expect("有效缩放 1.0");
    let mut session = ViewSession::new(
        light.clone(),
        ui_scale,
        ReducedMotion::Full,
        Arc::clone(&clock),
        State::default(),
        view,
        update,
    )
    .expect("ViewSession 应能打开真实窗口并稳定首帧");
    assert_eq!(session.state().count, 0);
    assert!(session.state().log.is_empty());

    // 初始画面：主题/缩放/视口与 Box 路径几何（/、/0、/1）。
    let initial = session.capture().expect("初始捕获");
    assert_eq!(initial.geometry.profile(), "light");
    assert!((initial.geometry.ui_scale() - 1.0).abs() < 1e-6);
    assert!(initial.geometry.system_scale() > 0.0);
    assert!(initial.image.width() > 0 && initial.image.height() > 0);
    assert_eq!(
        initial.geometry.image_size(),
        (initial.image.width(), initial.image.height())
    );
    assert!(initial.semantics.is_none(), "语义层未接入时语义快照为 None");
    assert!(initial.geometry.overlays().is_empty());
    // 窗口逻辑视口按 capture 报告；根盒铺满的是有效 dp 视口（viewport_logical / app_scale）。
    let viewport = initial.geometry.viewport_logical();
    assert!(viewport.width > 0.0 && viewport.height > 0.0);
    let system_scale = f64::from(initial.geometry.system_scale());
    let app_scale = f64::from(initial.geometry.ui_scale()) / system_scale;
    let expected_width = viewport.width / app_scale;
    let expected_height = viewport.height / app_scale;
    let nodes = initial.geometry.nodes();
    assert_eq!(nodes.len(), 3, "根 + 两个子盒");
    assert_eq!(nodes[0].path, "/");
    assert_eq!(nodes[1].path, "/0");
    assert_eq!(nodes[2].path, "/1");
    let root = initial.geometry.node("/").expect("根几何");
    approx(root.border_box.origin.x, 0.0);
    approx(root.border_box.size.width, expected_width);
    approx(root.border_box.size.height, expected_height);
    approx(root.content_box.origin.x, 4.0);
    approx(root.content_box.origin.y, 4.0);
    assert_eq!(root.kind, ViewNodeKind::Box);
    let first_child = initial.geometry.node("/0").expect("子盒 /0");
    approx(first_child.border_box.origin.x, 20.0);
    approx(first_child.border_box.origin.y, 20.0);
    approx(first_child.border_box.size.width, 64.0);
    approx(first_child.border_box.size.height, 64.0);
    let second_child = initial.geometry.node("/1").expect("子盒 /1");
    approx(second_child.border_box.origin.x, 100.0);
    approx(second_child.border_box.origin.y, 20.0);
    approx(second_child.border_box.size.width, 32.0);
    assert_eq!(
        pixel_rgb(&initial.image, 600, 500),
        canvas,
        "初始根背景画布色"
    );
    assert!(
        initial
            .geometry
            .to_json_string()
            .contains("\"path\": \"/0\""),
        "几何 JSON 包含子盒路径"
    );

    // 注入时钟推进：没有到期过渡/计时器，状态与画面不变。
    session
        .advance_clock(Duration::from_millis(16))
        .expect("推进注入时钟");
    assert_eq!(session.state().count, 0);
    let after_clock = session.capture().expect("推进时钟后捕获");
    assert_eq!(
        testing::diff_images(&initial.image, &after_clock.image).diff_pixels,
        0,
        "无到期过渡时画面保持"
    );

    // 后台线程经 sender 投递消息：下一次 capture 前 update→重建→绘制。
    let sender = session.sender();
    std::thread::spawn(move || sender.send(Msg::Inc))
        .join()
        .expect("后台投递线程正常结束");
    let after_first = session.capture().expect("消息后捕获");
    assert_eq!(session.state().count, 1);
    assert_eq!(session.state().log, vec![1]);
    assert_eq!(
        pixel_rgb(&after_first.image, 600, 500),
        danger,
        "第一次消息后根背景变危险色"
    );
    assert!(testing::diff_images(&initial.image, &after_first.image).diff_pixels > 0);
    assert_eq!(
        after_first.geometry.node("/").expect("根").border_box,
        root.border_box,
        "状态变化不改变根几何"
    );
    assert_eq!(
        after_first.geometry.node("/0").expect("子盒 /0").border_box,
        first_child.border_box,
        "状态变化不改变子盒几何"
    );

    // 本线程 sender 再投递一条：画面继续变化到成功色。
    session.sender().send(Msg::Inc);
    let after_second = session.capture().expect("第二次消息后捕获");
    assert_eq!(session.state().count, 2);
    assert_eq!(session.state().log, vec![1, 2]);
    assert_eq!(
        pixel_rgb(&after_second.image, 600, 500),
        success,
        "第二次消息后根背景变成功色"
    );
    assert!(testing::diff_images(&after_first.image, &after_second.image).diff_pixels > 0);

    // 输入脚本：当前没有焦点/命中目标，按键/点击/移动/悬停/滚轮不改变应用状态与画面。
    let script = testing::InputScript::new()
        .key("tab")
        .click(30.0, 30.0)
        .move_to(40.0, 40.0)
        .hover(50.0, 50.0)
        .scroll(30.0, 30.0, -12.0);
    let report = session.run_script(&script).expect("输入脚本应成功");
    assert_eq!(report.steps.len(), 5);
    let descriptions: Vec<&str> = report
        .steps
        .iter()
        .map(|step| step.description.as_str())
        .collect();
    assert_eq!(
        descriptions,
        vec![
            "key:tab",
            "click@30.0,30.0",
            "move_to@40.0,40.0",
            "hover@50.0,50.0",
            "scroll@30.0,30.0:-12.0",
        ]
    );
    assert!(report.steps[1].handled, "点击被分发");
    assert!(report.steps[2].handled, "move_to 被分发");
    assert!(report.steps[3].handled, "hover 被分发");
    assert!(report.frames >= 1);
    for step in &report.steps {
        assert!(step.frames_after >= step.frames_before);
    }
    assert_eq!(session.state().count, 2);
    assert_eq!(session.state().log, vec![1, 2]);
    let after_script = session.capture().expect("脚本后捕获");
    assert_eq!(
        testing::diff_images(&after_second.image, &after_script.image).diff_pixels,
        0,
        "无目标输入不改变画面"
    );
}
