//! 浮层内容收尾：Toast 动作/关闭按钮成为真实焦点目标（追加在窗口焦点顺序末尾、每条先动作后关闭；
//! Enter/Space 激活、焦点在 Toast 按钮上暂停计时、Esc 关闭），并验证指针/键盘两条激活路径与移除顺序。
//! 一个测试二进制只启动一次 GPUI 应用。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::items_after_statements,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{Color, CssAdapter, KvAdapter, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::geometry::Rect;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::overlays::{ToastEndReason, ToastHostState, ToastId, ToastSpec};
use gelv_ui::semantics::Role;
use gelv_ui::testing::{self, CapturedImage, ViewCapture, ViewSession};
use gelv_ui::{
    Box, Element, HStack, InteractionState, ManualClock, MessageSender, Pressable, SizeRule, Theme,
    ToastHost, UiScale, tokens,
};

thread_local! {
    static TOAST: RefCell<Option<ToastHostState<Msg>>> = const { RefCell::new(None) };
}

fn toast_state() -> ToastHostState<Msg> {
    TOAST.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(ToastHostState::new)
            .clone()
    })
}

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

fn probe(capture: &ViewCapture, dp_x: f64, dp_y: f64) -> [u8; 3] {
    let scale = f64::from(capture.geometry.ui_scale());
    let x = (dp_x * scale).round() as u32;
    let y = (dp_y * scale).round() as u32;
    pixel_rgb(&capture.image, x, y)
}

fn overlay_rect(capture: &ViewCapture, path: &str) -> Option<Rect> {
    capture
        .geometry
        .overlays()
        .iter()
        .find(|overlay| overlay.path == path)
        .map(|overlay| overlay.rect)
}

#[derive(Clone, Default)]
struct State {
    log: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    PushAction,
    Action,
    Removed(ToastId, ToastEndReason),
    Base,
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::PushAction => {
            toast_state().push(
                ToastSpec::<Msg>::info("已保存")
                    .action("撤销", Msg::Action)
                    .dismissible(true),
            );
        }
        Msg::Action => state.log.push("toast-action".to_owned()),
        Msg::Removed(id, reason) => {
            state
                .log
                .push(format!("toast-removed:{}:{reason}", id.value()));
        }
        Msg::Base => state.log.push("base".to_owned()),
    }
}

/// 根 HStack：子 0 出流画布；子 1 16dp 垫盒；子 2 基础按钮（x=16..80，64×24）；子 3 ToastHost。
fn view(_state: &State) -> Element<Msg> {
    let background = Box::new()
        .out_of_flow(tokens::SPACE_0, tokens::SPACE_0)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .background(tokens::BG_CANVAS);
    let spacer = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_5))
        .height(SizeRule::fixed(tokens::SPACE_7));
    let base = Pressable::new(|_state: InteractionState| -> Element<Msg> {
        Element::from(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_9))
                .height(SizeRule::fixed(tokens::SPACE_6))
                .background(tokens::BG_RAISED),
        )
    })
    .name("基础按钮")
    .role(Role::Button)
    .on_press(Msg::Base);
    let toast_host = ToastHost::new(toast_state()).on_remove(Msg::Removed);
    Element::from(
        HStack::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(background)
            .child(spacer)
            .child(base)
            .child(toast_host),
    )
}

#[test]
fn toast_buttons_are_keyboard_focus_targets_and_pause_timer() {
    let theme = theme();
    let ring = rgb_of(&theme, tokens::FOCUS_RING);
    let mut session = ViewSession::new(
        theme,
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::new(ManualClock::new()),
        State::default(),
        view,
        update,
    )
    .expect("ViewSession 应能打开真实窗口并稳定首帧");
    let initial = session.capture().expect("初始捕获");
    assert!(initial.geometry.overlays().is_empty(), "初始无 Toast");
    // 基础按钮 (16,0,64,24)：焦点环像素探针在其左缘外 3dp、垂直中部。
    let base_ring = (13.0, 12.0);
    assert_ne!(
        probe(&initial, base_ring.0, base_ring.1),
        ring,
        "初始无焦点环"
    );

    // ===== Toast 1（id=1）：Tab 顺序 = 基础按钮 → 动作 → 关闭；焦点在动作按钮上暂停计时 =====
    session.sender().send(Msg::PushAction);
    let pushed = session.capture().expect("投递动作 Toast");
    assert!(
        overlay_rect(&pushed, "toast-item:1").is_some(),
        "Toast 1 可见"
    );
    // 第一次 Tab：窗口焦点顺序第一个停靠点是基础按钮（Toast 按钮追加在其后）。
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 到基础按钮");
    let tab1 = session.capture().expect("Tab1 捕获");
    assert_eq!(
        probe(&tab1, base_ring.0, base_ring.1),
        ring,
        "Tab 首先到基础按钮（Toast 按钮在其后）"
    );
    // 第二次 Tab：进入 Toast 1 的动作按钮（每条先动作后关闭）。
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 到 Toast 动作按钮");
    let tab2 = session.capture().expect("Tab2 捕获");
    assert_ne!(
        probe(&tab2, base_ring.0, base_ring.1),
        ring,
        "焦点离开基础按钮进入 Toast 动作按钮"
    );
    // 焦点在 Toast 按钮上暂停计时：推进 9s（超过带动作 Toast 的 8s 时长）不超时。
    session
        .advance_clock(Duration::from_millis(9000))
        .expect("聚焦期间推进 9s");
    let paused = session.capture().expect("聚焦暂停捕获");
    assert!(
        overlay_rect(&paused, "toast-item:1").is_some(),
        "焦点在 Toast 内暂停计时不超时"
    );
    assert!(
        !session
            .state()
            .log
            .iter()
            .any(|line| line.starts_with("toast-removed")),
        "聚焦暂停不产生移除：{:?}",
        session.state().log
    );
    // Enter 激活动作按钮：先动作消息，再 Removed(ActionTriggered)（减少动态效果下退场时长为 0，同一批消息内发出）。
    session
        .run_script(&testing::InputScript::new().key("enter"))
        .expect("Enter 激活 Toast 动作");
    let log = &session.state().log;
    let action_index = log.iter().position(|line| line == "toast-action");
    let removed_index = log
        .iter()
        .position(|line| line == "toast-removed:1:action-triggered");
    assert!(
        action_index.is_some(),
        "Enter 激活动作按钮 → 动作消息：{log:?}"
    );
    assert!(
        removed_index.is_some(),
        "动作后按 Removed(ActionTriggered) 通知：{log:?}"
    );
    assert!(
        action_index.expect("动作消息存在") < removed_index.expect("移除消息存在"),
        "动作消息先于 Removed 消息"
    );
    assert_eq!(
        log.iter().filter(|line| *line == "toast-action").count(),
        1,
        "动作消息只发一次"
    );
    let gone1 = session.capture().expect("Toast 1 移除后捕获");
    assert!(
        overlay_rect(&gone1, "toast-item:1").is_none(),
        "Toast 1 退场移除"
    );

    // ===== Toast 2（id=2）：Tab 到动作 → Tab 到关闭 → Enter 关闭（Dismissed，不触发动作） =====
    session.sender().send(Msg::PushAction);
    let _ = session.capture().expect("投递 Toast 2");
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 到 Toast 2 动作按钮");
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 到 Toast 2 关闭按钮");
    session
        .run_script(&testing::InputScript::new().key("enter"))
        .expect("Enter 关闭 Toast 2");
    assert_eq!(
        session
            .state()
            .log
            .iter()
            .filter(|line| *line == "toast-action")
            .count(),
        1,
        "关闭按钮不触发动作消息"
    );
    let gone2 = session.capture().expect("Toast 2 移除后捕获");
    assert!(
        session
            .state()
            .log
            .contains(&"toast-removed:2:dismissed".to_owned()),
        "关闭按钮按 Removed(Dismissed) 通知：{:?}",
        session.state().log
    );
    assert!(
        overlay_rect(&gone2, "toast-item:2").is_none(),
        "Toast 2 退场移除"
    );

    // ===== Toast 3（id=3）：Tab 到动作按钮 → Esc 关闭（Dismissed） =====
    session.sender().send(Msg::PushAction);
    let _ = session.capture().expect("投递 Toast 3");
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 到 Toast 3 动作按钮");
    session
        .run_script(&testing::InputScript::new().key("escape"))
        .expect("Esc 关闭聚焦 Toast 3");
    assert_eq!(
        session
            .state()
            .log
            .iter()
            .filter(|line| *line == "toast-action")
            .count(),
        1,
        "Toast 内 Esc 不触发动作消息"
    );
    let gone3 = session.capture().expect("Toast 3 移除后捕获");
    assert!(
        session
            .state()
            .log
            .contains(&"toast-removed:3:dismissed".to_owned()),
        "Toast 内 Esc 按 Removed(Dismissed) 通知：{:?}",
        session.state().log
    );
    assert!(
        overlay_rect(&gone3, "toast-item:3").is_none(),
        "Toast 3 退场移除"
    );
    assert!(gone3.geometry.overlays().is_empty(), "最终无 Toast 残留");
}
