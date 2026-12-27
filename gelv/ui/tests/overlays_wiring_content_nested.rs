//! 浮层接线收尾：嵌套浮层真实窗口测试——Modal 内容里的 Popup 锚点相对其在内容内的 laid 触发者、
//! 在父浮层之上绘制/命中、外部点击只关闭嵌套且焦点归还内容内触发者、Esc/父层关闭连带（嵌套先关闭后模态）
//! 与焦点归还打开模态的按钮。一个测试二进制只启动一次 GPUI 应用。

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

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{Color, CssAdapter, KvAdapter, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::geometry::Rect;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::overlays::DismissReason;
use gelv_ui::semantics::Role;
use gelv_ui::testing::{self, CapturedImage, ViewCapture, ViewSession};
use gelv_ui::{
    Box, Element, HStack, InteractionState, ManualClock, MessageSender, Modal, OverlayAlign,
    OverlayPlacement, OverlaySide, Popup, Pressable, SizeRule, Theme, UiScale, VStack, tokens,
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

fn probe(capture: &ViewCapture, dp_x: f64, dp_y: f64) -> [u8; 3] {
    let scale = f64::from(capture.geometry.ui_scale());
    let x = (dp_x * scale).round() as u32;
    let y = (dp_y * scale).round() as u32;
    pixel_rgb(&capture.image, x, y)
}

fn rgb_near(actual: [u8; 3], expected: [u8; 3], tolerance: u8) -> bool {
    actual
        .iter()
        .zip(expected.iter())
        .all(|(a, e)| a.abs_diff(*e) <= tolerance)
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
    modal_open: bool,
    nested_open: bool,
    log: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    OpenModal(bool),
    ModalDismiss(DismissReason),
    OpenNested(bool),
    NestedDismiss(DismissReason),
    Nested,
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::OpenModal(open) => {
            state.modal_open = open;
            state.log.push(format!("modal-open:{open}"));
        }
        Msg::ModalDismiss(reason) => {
            state.modal_open = false;
            state.log.push(format!("modal-dismiss:{reason}"));
        }
        Msg::OpenNested(open) => {
            state.nested_open = open;
            state.log.push(format!("nested-open:{open}"));
        }
        Msg::NestedDismiss(reason) => {
            state.nested_open = false;
            state.log.push(format!("nested-dismiss:{reason}"));
        }
        Msg::Nested => state.log.push("nested".to_owned()),
    }
}

fn button<M: Clone + 'static>(label: &str, background: Token<Color>, message: M) -> Pressable<M> {
    Pressable::new(move |_state: InteractionState| -> Element<M> {
        Element::from(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_9))
                .height(SizeRule::fixed(tokens::SPACE_6))
                .background(background),
        )
    })
    .name(label)
    .role(Role::Button)
    .on_press(message)
}

/// 根 HStack：子 0 出流画布；子 1 16dp 垫盒；子 2 「打开模态」按钮（x=16..80）；子 3 Modal（键 root/3）。
/// Modal 内容 VStack 只含一个嵌套 Popup（声明键 root/3/0/0）：触发者按钮（内容局部 (0,0,64,24)）展开
/// 嵌套内容 VStack（按钮 64×24 → 表面 88×48）。
fn view(state: &State) -> Element<Msg> {
    let background = Box::new()
        .out_of_flow(tokens::SPACE_0, tokens::SPACE_0)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .background(tokens::BG_CANVAS);
    let spacer = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_5))
        .height(SizeRule::fixed(tokens::SPACE_6));
    let modal_control = button("打开模态", tokens::BG_SUBTLE, Msg::OpenModal(true));
    let nested_trigger = button("展开更多", tokens::BG_RAISED, Msg::OpenNested(true));
    let nested_content = VStack::new().child(button("嵌套按钮", tokens::BG_RAISED, Msg::Nested));
    let nested_popup = Popup::<Msg>::new(nested_trigger)
        .open(state.nested_open)
        .content(nested_content)
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::Start,
        ))
        .dismiss_on_outside_press(true)
        .focus_content(false)
        .on_open_change(Msg::OpenNested)
        .on_dismiss(Msg::NestedDismiss);
    let modal_content = VStack::new().child(nested_popup);
    let modal = Modal::<Msg>::new("标题", modal_content)
        .open(state.modal_open)
        .dismiss_on_escape(true)
        .dismiss_on_outside_press(false)
        .on_open_change(Msg::OpenModal)
        .on_dismiss(Msg::ModalDismiss);
    Element::from(
        HStack::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(background)
            .child(spacer)
            .child(modal_control)
            .child(modal),
    )
}

#[test]
fn nested_popup_in_modal_content_anchors_stacks_and_closes_with_parent() {
    let theme = theme();
    let canvas = rgb_of(&theme, tokens::BG_CANVAS);
    let raised = rgb_of(&theme, tokens::BG_RAISED);
    let ring = rgb_of(&theme, tokens::FOCUS_RING);
    let mut session = ViewSession::new(
        theme,
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::new(ManualClock::new()),
        State::default(),
        view,
        update,
    )
    .expect("ViewSession 应能打开真实窗口并稳定首帧");
    let initial = session.capture().expect("初始捕获");
    let viewport = initial.geometry.node("/").expect("根几何").border_box.size;
    let away_x = viewport.width * 0.2;
    let away_y = viewport.height * 0.5;
    assert!(initial.geometry.overlays().is_empty(), "初始无浮层");

    // 打开模态（点基础按钮 (16,0,64,24) 中心 (48,12)）：初始焦点 = 内容里首个可聚焦项（嵌套触发者按钮）。
    session
        .run_script(&testing::InputScript::new().click(48.0, 12.0))
        .expect("点击打开模态按钮");
    assert!(
        session.state().log.contains(&"modal-open:true".to_owned()),
        "打开模态消息：{:?}",
        session.state().log
    );
    let _ = session.capture().expect("Modal 首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Modal 进场");
    let modal_shown = session.capture().expect("Modal 显示捕获");
    let modal_rect = overlay_rect(&modal_shown, "root/3").expect("Modal 已登记");
    assert!(
        (modal_rect.size.width - 88.0).abs() < 0.51 && (modal_rect.size.height - 48.0).abs() < 0.51,
        "Modal 内容 64×24 + 内边距 12×2 = 88×48：{modal_rect:?}"
    );
    let inner = (modal_rect.origin.x + 12.0, modal_rect.origin.y + 12.0);
    let trigger_ring = (inner.0 - 3.0, inner.1 + 12.0);
    assert_eq!(
        probe(&modal_shown, trigger_ring.0, trigger_ring.1),
        ring,
        "Modal 初始焦点 = 内容内的嵌套触发者按钮（焦点环）"
    );
    assert!(
        overlay_rect(&modal_shown, "root/3/0/0").is_none(),
        "嵌套 Popup 尚未打开"
    );

    // Enter 激活嵌套触发者 → 嵌套 Popup 打开（父层状态 nested_open=true）。
    session
        .run_script(&testing::InputScript::new().key("enter"))
        .expect("Enter 激活嵌套触发者");
    assert!(
        session.state().log.contains(&"nested-open:true".to_owned()),
        "嵌套 Popup 打开消息：{:?}",
        session.state().log
    );
    let _ = session.capture().expect("嵌套打开首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进嵌套 Popup 进场");
    let nested_shown = session.capture().expect("嵌套 Popup 显示捕获");
    let nested_rect = overlay_rect(&nested_shown, "root/3/0/0").expect("嵌套 Popup 已登记");
    assert!(
        overlay_rect(&nested_shown, "root/3") == Some(modal_rect),
        "父 Modal 仍在宿主"
    );
    // 锚点 = 模态内容内触发者窗口矩形 (inner.x, inner.y, 64, 24) → 下方间距 4dp；尺寸 = 内容 64×24 + 24。
    assert!(
        (nested_rect.origin.x - inner.0).abs() < 0.51
            && (nested_rect.origin.y - (inner.1 + 28.0)).abs() < 0.51,
        "嵌套 Popup 锚定在内容内触发者下方：期望 ({},{}), 实际 {nested_rect:?}",
        inner.0,
        inner.1 + 28.0
    );
    assert!(
        (nested_rect.size.width - 88.0).abs() < 0.51
            && (nested_rect.size.height - 48.0).abs() < 0.51,
        "嵌套 Popup 内容 64×24 + 内边距 12×2 = 88×48：{nested_rect:?}"
    );
    let nested_button = (
        nested_rect.origin.x + 12.0 + 32.0,
        nested_rect.origin.y + 12.0 + 12.0,
    );
    assert_eq!(
        probe(&nested_shown, nested_button.0, nested_button.1),
        raised,
        "嵌套 Popup 内容按钮绘制在父浮层之上"
    );
    assert!(
        rgb_near(
            probe(&nested_shown, trigger_ring.0, trigger_ring.1),
            ring,
            4
        ),
        "focus_content(false) 时焦点仍在模态内容的嵌套触发者（焦点环被嵌套表面阴影轻微混色）"
    );
    // 几何顺序：父 Modal 在嵌套 Popup 之前（嵌套绘制在父之上）。
    let paths: Vec<&str> = nested_shown
        .geometry
        .overlays()
        .iter()
        .map(|overlay| overlay.path.as_str())
        .collect();
    let modal_index = paths
        .iter()
        .position(|path| *path == "root/3")
        .expect("父 Modal 几何");
    let nested_index = paths
        .iter()
        .position(|path| *path == "root/3/0/0")
        .expect("嵌套 Popup 几何");
    assert!(
        modal_index < nested_index,
        "层序：父 Modal 在前、嵌套 Popup 在后（之上）：{paths:?}"
    );

    // 点击嵌套内容按钮 → 命中嵌套内容 laid 树 → 激活消息 nested；焦点进入嵌套内容。
    session
        .run_script(&testing::InputScript::new().click(nested_button.0, nested_button.1))
        .expect("点击嵌套内容按钮");
    assert!(
        session.state().log.contains(&"nested".to_owned()),
        "嵌套内容按钮激活：{:?}",
        session.state().log
    );
    let nested_clicked = session.capture().expect("嵌套按钮点击后捕获");
    assert!(
        overlay_rect(&nested_clicked, "root/3/0/0").is_some(),
        "嵌套 Popup 保持打开"
    );

    // 外部点击（远离两浮层）：只关闭嵌套 Popup（OutsidePress），父 Modal 保持打开，焦点归还内容内触发者。
    let log_before = session.state().log.clone();
    session
        .run_script(&testing::InputScript::new().click(away_x, away_y))
        .expect("外部点击关闭嵌套 Popup");
    let log = &session.state().log;
    assert!(
        log.contains(&"nested-dismiss:outside-press".to_owned()),
        "嵌套 Popup 按 OutsidePress 关闭：{log:?}"
    );
    assert!(
        !log.iter().any(|line| line.starts_with("modal-dismiss")),
        "外部点击不关闭父 Modal：{log:?}"
    );
    assert!(session.state().modal_open, "父 Modal 仍打开");
    assert!(!session.state().nested_open, "嵌套 Popup 关闭");
    assert_eq!(log.len(), log_before.len() + 1, "只新增一条关闭消息");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进嵌套退场");
    let nested_gone = session.capture().expect("嵌套退场后捕获");
    assert!(
        overlay_rect(&nested_gone, "root/3/0/0").is_none(),
        "嵌套 Popup 退场移除"
    );
    assert_eq!(
        overlay_rect(&nested_gone, "root/3"),
        Some(modal_rect),
        "父 Modal 仍在"
    );
    // 归还得焦点但 focus-visible 取决于来源（指针聚焦后可由程序化归还而不画环）；焦点确已回到模态内容内
    // 触发者由随后 Enter 在该触发者上重新打开嵌套证明。这里只断言触发者表面仍绘制。
    assert_eq!(
        probe(&nested_gone, inner.0 + 32.0, inner.1 + 12.0),
        raised,
        "Modal 内容内触发者仍在（焦点已归还，等待 Enter 验证）"
    );

    // Enter 再次打开嵌套；随后 Esc（焦点在模态 trap 作用域内）关闭父 Modal 并连带关闭嵌套：
    // 先发嵌套的 Programmatic 关闭消息、再发 Modal 的 Escape 关闭消息；焦点归还打开 Modal 的基础按钮。
    session
        .run_script(&testing::InputScript::new().key("enter"))
        .expect("Enter 再次打开嵌套");
    let _ = session.capture().expect("嵌套再次打开首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进嵌套再次进场");
    let reopened = session.capture().expect("嵌套再次显示捕获");
    assert!(
        overlay_rect(&reopened, "root/3/0/0").is_some(),
        "嵌套 Popup 再次打开"
    );
    let log_before_escape = session.state().log.clone();
    session
        .run_script(&testing::InputScript::new().key("escape"))
        .expect("Esc 关闭模态及嵌套");
    let log = &session.state().log;
    assert!(
        log.contains(&"modal-dismiss:escape".to_owned()),
        "Esc 关闭 Modal（Escape）：{log:?}"
    );
    assert!(
        log.contains(&"nested-dismiss:programmatic".to_owned()),
        "父 Modal 关闭连带子浮层（Programmatic）：{log:?}"
    );
    let nested_idx = log
        .iter()
        .position(|line| line == "nested-dismiss:programmatic")
        .expect("嵌套关闭消息");
    let modal_idx = log
        .iter()
        .position(|line| line == "modal-dismiss:escape")
        .expect("Modal 关闭消息");
    assert!(
        nested_idx < modal_idx,
        "子浮层先关闭、父浮层后关闭：{log:?}"
    );
    assert_eq!(
        log.len(),
        log_before_escape.len() + 2,
        "连带关闭各发一条消息"
    );
    assert!(
        !session.state().modal_open && !session.state().nested_open,
        "两者关闭"
    );
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进退场");
    let all_gone = session.capture().expect("全部关闭后捕获");
    assert!(
        overlay_rect(&all_gone, "root/3").is_none(),
        "Modal 退场移除"
    );
    assert!(
        overlay_rect(&all_gone, "root/3/0/0").is_none(),
        "嵌套 Popup 退场移除"
    );
    assert_eq!(probe(&all_gone, away_x, away_y), canvas, "画布恢复");
    assert_eq!(
        probe(&all_gone, 13.0, 12.0),
        ring,
        "Modal 关闭后焦点归还 opener（打开 Modal 的基础按钮焦点环）"
    );
}
