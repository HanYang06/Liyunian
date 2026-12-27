//! 浮层内容收尾真实窗口测试（Toast 视觉）：Toast 动作/关闭按钮的 hover 状态层像素（表面 + state.hover
//! 叠层）与键盘焦点环（窗口级、随焦点在 动作 → 关闭 之间移动），以及焦点环不影响静止按钮背景。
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
use std::time::{Duration, Instant};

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

/// 把半透明状态层 token 以 sRGB 编码值 source-over 叠在给定底色上（与状态层合成同口径）。
fn blend(theme: &Theme, under: [u8; 3], token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let alpha = color.a();
    let channel = |value: u8, over: f64| {
        (f64::from(value) * (1.0 - alpha) + over * 255.0 * alpha)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [
        channel(under[0], color.r()),
        channel(under[1], color.g()),
        channel(under[2], color.b()),
    ]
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

fn near(actual: [u8; 3], expected: [u8; 3], tolerance: u8) -> bool {
    actual
        .iter()
        .zip(expected.iter())
        .all(|(a, e)| a.abs_diff(*e) <= tolerance)
}

#[derive(Clone, Default)]
struct State {
    log: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Push,
    Action,
    Removed(ToastId, ToastEndReason),
    Base,
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Push => {
            toast_state().push(
                ToastSpec::<Msg>::info("已保存")
                    .action("撤销", Msg::Action)
                    .dismissible(true),
            );
        }
        Msg::Action => state.log.push("action".to_owned()),
        Msg::Removed(id, reason) => {
            state.log.push(format!("removed:{}:{reason}", id.value()));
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
    let host = ToastHost::new(toast_state()).on_remove(Msg::Removed);
    Element::from(
        HStack::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(background)
            .child(spacer)
            .child(base)
            .child(host),
    )
}

#[test]
fn toast_buttons_draw_hover_state_layer_and_window_focus_ring() {
    let theme = theme();
    let overlay_surface = rgb_of(&theme, tokens::BG_OVERLAY);
    let hover_fill = blend(&theme, overlay_surface, tokens::STATE_HOVER);
    let ring = rgb_of(&theme, tokens::FOCUS_RING);
    // 动作按钮（左下 64×28）/ 关闭按钮（右上 24×24）与 overlays_wiring::toast_*_rect 同一布局口径。
    let action_rect = |toast: Rect| {
        Rect::new(
            toast.origin.x + 12.0,
            toast.origin.y + toast.size.height - 12.0 - 28.0,
            64.0,
            28.0,
        )
    };
    let close_rect = |toast: Rect| {
        Rect::new(
            toast.origin.x + toast.size.width - 12.0 - 24.0,
            toast.origin.y + 12.0,
            24.0,
            24.0,
        )
    };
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
    let _ = session.capture().expect("初始捕获");
    session.sender().send(Msg::Push);
    let pushed = session.capture().expect("投递 Toast");
    let toast = overlay_rect(&pushed, "toast-item:1").expect("Toast 1 可见");
    let action = action_rect(toast);
    let close = close_rect(toast);
    let action_probe = (action.origin.x + 56.0, action.origin.y + 14.0);
    let close_probe = (close.origin.x + 21.0, close.origin.y + 12.0);
    assert!(
        near(
            probe(&pushed, action_probe.0, action_probe.1),
            overlay_surface,
            3
        ),
        "静止动作按钮区域 = Toast overlay 表面：实际 {:?} 期望 {overlay_surface:?}",
        probe(&pushed, action_probe.0, action_probe.1)
    );

    // 悬停动作按钮：按钮区域叠 state.hover（表面 = color.bg.overlay + color.state.hover）。
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let _ = session
            .run_script(
                &testing::InputScript::new().hover(action.origin.x + 32.0, action.origin.y + 14.0),
            )
            .expect("悬停动作按钮");
        let capture = session.capture().expect("悬停捕获");
        let actual = probe(&capture, action_probe.0, action_probe.1);
        if near(actual, hover_fill, 3) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "光标悬停动作按钮未出现 state.hover 背景：实际 {actual:?} 期望 {hover_fill:?}（动作按钮 {action:?}）"
        );
        std::thread::sleep(Duration::from_millis(5));
    }

    // 悬停关闭按钮：关闭按钮出现 state.hover，动作按钮恢复表面底色。
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let _ = session
            .run_script(
                &testing::InputScript::new().hover(close.origin.x + 12.0, close.origin.y + 12.0),
            )
            .expect("悬停关闭按钮");
        let capture = session.capture().expect("关闭悬停捕获");
        let close_pixel = probe(&capture, close_probe.0, close_probe.1);
        let action_pixel = probe(&capture, action_probe.0, action_probe.1);
        if near(close_pixel, hover_fill, 3) && near(action_pixel, overlay_surface, 3) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "悬停关闭按钮未出现预期状态层：close={close_pixel:?}（期望 {hover_fill:?}） action={action_pixel:?}（期望 {overlay_surface:?}）"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    // 指针移出 Toast：悬停状态清除，按钮恢复表面底色。
    session
        .run_script(&testing::InputScript::new().move_to(8.0, 300.0))
        .expect("移出 Toast");
    let cleared = session.capture().expect("移出后捕获");
    assert!(
        near(
            probe(&cleared, close_probe.0, close_probe.1),
            overlay_surface,
            3
        ),
        "移出后关闭按钮恢复表面底色：{:?}",
        probe(&cleared, close_probe.0, close_probe.1)
    );

    // 键盘焦点环：Tab 1 → 基础按钮；Tab 2 → Toast 动作按钮（窗口级焦点环）；Tab 3 → 关闭按钮。
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 到基础按钮");
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 到动作按钮");
    let action_focus = session.capture().expect("动作按钮聚焦捕获");
    let action_ring_probe = (action.origin.x - 3.0, action.origin.y + 14.0);
    assert_eq!(
        probe(&action_focus, action_ring_probe.0, action_ring_probe.1),
        ring,
        "动作按钮获得键盘焦点环（窗口级）"
    );
    assert!(
        near(
            probe(&action_focus, action_probe.0, action_probe.1),
            overlay_surface,
            3
        ),
        "焦点环不改变静止按钮背景：{:?}",
        probe(&action_focus, action_probe.0, action_probe.1)
    );
    let close_ring_probe = (close.origin.x - 3.0, close.origin.y + 12.0);
    assert_ne!(
        probe(&action_focus, close_ring_probe.0, close_ring_probe.1),
        ring,
        "关闭按钮尚未聚焦时无焦点环"
    );
    assert!(
        session.state().log.is_empty(),
        "Tab 不激活按钮：{:?}",
        session.state().log
    );

    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 到关闭按钮");
    let close_focus = session.capture().expect("关闭按钮聚焦捕获");
    assert_eq!(
        probe(&close_focus, close_ring_probe.0, close_ring_probe.1),
        ring,
        "关闭按钮获得键盘焦点环（窗口级）"
    );
    assert_ne!(
        probe(&close_focus, action_ring_probe.0, action_ring_probe.1),
        ring,
        "焦点移到关闭按钮后动作按钮焦点环消失"
    );
    assert!(
        session.state().log.is_empty(),
        "焦点移动不激活按钮：{:?}",
        session.state().log
    );

    // Enter 激活聚焦的关闭按钮 → Dismissed 移除（既有键盘路径保持）。
    session
        .run_script(&testing::InputScript::new().key("enter"))
        .expect("Enter 关闭 Toast");
    assert!(
        session
            .state()
            .log
            .iter()
            .any(|line| line == "removed:1:dismissed"),
        "关闭按钮 Enter → Removed(Dismissed)：{:?}",
        session.state().log
    );
    let gone = session.capture().expect("移除后捕获");
    assert!(
        overlay_rect(&gone, "toast-item:1").is_none(),
        "Toast 1 已移除"
    );
    assert!(gone.geometry.overlays().is_empty(), "无 Toast 残留");
}
