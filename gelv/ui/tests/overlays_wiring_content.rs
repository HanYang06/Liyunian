//! 浮层内容接线真实窗口测试：Popup/Modal 内容子树经运行时 RuntimeHook 挂载（内容内 Pressable 可点击/键盘
//! 激活、身份跨重建稳定），Modal 初始焦点/焦点陷阱 Tab 循环/Shift+Tab/Esc 关闭归还触发者焦点，
//! 非模态 Popup focus_content(true) 初始焦点移入 / Tab 离开关闭并继续 / 触发者 opener 归还。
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
    popup_open: bool,
    modal_open: bool,
    log: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    OpenPopup(bool),
    PopupDismiss(DismissReason),
    OpenModal(bool),
    ModalDismiss(DismissReason),
    A,
    B,
    X,
    Y,
    Tail,
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::OpenPopup(open) => {
            state.popup_open = open;
            state.log.push(format!("popup-open:{open}"));
        }
        Msg::PopupDismiss(reason) => {
            state.popup_open = false;
            state.log.push(format!("popup-dismiss:{reason}"));
        }
        Msg::OpenModal(open) => {
            state.modal_open = open;
            state.log.push(format!("modal-open:{open}"));
        }
        Msg::ModalDismiss(reason) => {
            state.modal_open = false;
            state.log.push(format!("modal-dismiss:{reason}"));
        }
        Msg::A => state.log.push("a".to_owned()),
        Msg::B => state.log.push("b".to_owned()),
        Msg::X => state.log.push("x".to_owned()),
        Msg::Y => state.log.push("y".to_owned()),
        Msg::Tail => state.log.push("tail".to_owned()),
    }
}

/// 固定 64×24dp 的按钮内容（状态层表面 BG_RAISED；焦点环由运行时画在 border box 外 4dp 环带）。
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

/// 根 HStack（填满视口）：子 0 出流画布；子 1 16dp 垫盒；子 2 「打开模态」按钮（x=16..80）；
/// 子 3 Popup（键 root/3，触发者按钮在 x=80..144；内容 64×52 两枚按钮）；子 4 尾按钮（x=144..208，
/// Tab 离开 Popup 后的下一个窗口目标）；子 5 Modal（键 root/5，内容 64×52 两枚按钮）。
fn view(state: &State) -> Element<Msg> {
    let background = Box::new()
        .out_of_flow(tokens::SPACE_0, tokens::SPACE_0)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .background(tokens::BG_CANVAS);
    let spacer = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_5))
        .height(SizeRule::fixed(tokens::SPACE_7));
    let modal_control = button("打开模态", tokens::BG_SUBTLE, Msg::OpenModal(true));
    let tail = button("尾按钮", tokens::INFO_DEFAULT, Msg::Tail);
    let popup_trigger = button("打开弹层", tokens::ACCENT_DEFAULT, Msg::OpenPopup(true));
    let popup_content = VStack::new()
        .gap(tokens::SPACE_2)
        .child(button("弹层按钮甲", tokens::BG_RAISED, Msg::A))
        .child(button("弹层按钮乙", tokens::BG_RAISED, Msg::B));
    let popup = Popup::<Msg>::new(popup_trigger)
        .open(state.popup_open)
        .content(popup_content)
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::Start,
        ))
        .dismiss_on_outside_press(true)
        .focus_content(true)
        .on_open_change(Msg::OpenPopup)
        .on_dismiss(Msg::PopupDismiss);
    let modal_content = VStack::new()
        .gap(tokens::SPACE_2)
        .child(button("模态按钮甲", tokens::BG_RAISED, Msg::X))
        .child(button("模态按钮乙", tokens::BG_RAISED, Msg::Y));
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
            .child(popup)
            .child(tail)
            .child(modal),
    )
}

#[test]
fn overlay_content_mounts_pressables_focus_and_keyboard() {
    let theme = theme();
    let canvas = rgb_of(&theme, tokens::BG_CANVAS);
    let raised = rgb_of(&theme, tokens::BG_RAISED);
    let ring = rgb_of(&theme, tokens::FOCUS_RING);
    let overlay_surface = rgb_of(&theme, tokens::BG_OVERLAY);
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
    assert!(overlay_rect(&initial, "root/3").is_none(), "初始无 Popup");
    assert!(overlay_rect(&initial, "root/5").is_none(), "初始无 Modal");
    // 基础树：子 2 按钮在 (16,0,64,32)，Popup 触发者按钮在 (80,0,64,32)。
    let trigger = initial
        .geometry
        .node("/3/c")
        .expect("Popup 触发者几何")
        .border_box;
    assert!(
        (trigger.origin.x - 80.0).abs() < 0.51 && (trigger.origin.y).abs() < 0.51,
        "Popup 触发者位置：{trigger:?}"
    );
    let trigger_center = (trigger.origin.x + 32.0, trigger.origin.y + 16.0);

    // ===== 1) Popup：点触发者打开 → 内容内首个按钮获得初始焦点（焦点环像素）→ Enter 激活 → 重建保持 =====
    session
        .run_script(&testing::InputScript::new().click(trigger_center.0, trigger_center.1))
        .expect("点击 Popup 触发者");
    assert!(
        session.state().log.contains(&"popup-open:true".to_owned()),
        "触发者 Pressable 激活发打开消息：{:?}",
        session.state().log
    );
    let _ = session.capture().expect("打开首帧捕获");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Popup 进场");
    let popup_shown = session.capture().expect("Popup 显示捕获");
    let popup_rect = overlay_rect(&popup_shown, "root/3").expect("Popup 已登记");
    assert!(
        (popup_rect.origin.x - 80.0).abs() < 0.51 && (popup_rect.origin.y - 28.0).abs() < 0.51,
        "Popup Bottom/Start 定位相对触发者 (80,0,64,24)（下方间距 4dp → y=28）：{popup_rect:?}"
    );
    assert!(
        (popup_rect.size.width - 88.0).abs() < 0.51 && (popup_rect.size.height - 76.0).abs() < 0.51,
        "Popup 内容 64×52 + 内边距 12×2 = 88×76：{popup_rect:?}"
    );
    let inner = (popup_rect.origin.x + 12.0, popup_rect.origin.y + 12.0);
    // 按钮甲：内容局部 (0,0,64,24) → 窗口 (inner.x, inner.y, 64, 24)；焦点环在 border box 外 4dp 环带。
    let a_ring = (inner.0 - 3.0, inner.1 + 12.0);
    let b_ring = (inner.0 - 3.0, inner.1 + 28.0 + 12.0);
    assert_eq!(
        probe(&popup_shown, a_ring.0, a_ring.1),
        ring,
        "Popup 内容首个按钮获得初始焦点（focus_content(true) → 内容内焦点环像素）"
    );
    assert_eq!(
        probe(&popup_shown, inner.0 + 32.0, inner.1 + 12.0),
        raised,
        "Popup 内容按钮表面（运行时 laid 内容场景绘制）"
    );
    assert_eq!(
        probe(&popup_shown, b_ring.0, b_ring.1),
        overlay_surface,
        "第二个按钮无焦点环"
    );

    // Enter 键盘激活焦点按钮甲 → 消息 → 重建（父层仍 open → 内容保持、身份稳定、焦点保持在按钮甲）。
    session
        .run_script(&testing::InputScript::new().key("enter"))
        .expect("Enter 激活按钮甲");
    assert!(
        session.state().log.contains(&"a".to_owned()),
        "Enter 激活消息：{:?}",
        session.state().log
    );
    let after_enter = session.capture().expect("Enter 后捕获");
    assert_eq!(
        overlay_rect(&after_enter, "root/3"),
        Some(popup_rect),
        "重建后 Popup 内容保持"
    );
    assert_eq!(
        probe(&after_enter, a_ring.0, a_ring.1),
        ring,
        "重建后焦点仍在按钮甲（身份稳定）"
    );

    // 指针点击内容内按钮乙 → 命中/聚焦/激活 → 消息 b，焦点环移到乙。
    let b_center = (inner.0 + 32.0, inner.1 + 28.0 + 12.0);
    session
        .run_script(&testing::InputScript::new().click(b_center.0, b_center.1))
        .expect("点击内容内按钮乙");
    assert!(
        session.state().log.contains(&"b".to_owned()),
        "指针点击激活消息：{:?}",
        session.state().log
    );
    let after_click = session.capture().expect("点击按钮乙后捕获");
    assert_ne!(
        probe(&after_click, b_ring.0, b_ring.1),
        ring,
        "指针聚焦不绘制焦点环（focus-visible）"
    );
    assert_eq!(
        probe(&after_click, a_ring.0, a_ring.1),
        overlay_surface,
        "按钮甲焦点环移走（键盘焦点转到按钮乙）"
    );
    // 按钮乙上 Enter 再次激活（焦点目标切换后键盘激活仍可定位到内容树内目标）。
    session
        .run_script(&testing::InputScript::new().key("enter"))
        .expect("Enter 激活按钮乙");
    let log = &session.state().log;
    assert_eq!(
        log.iter().filter(|line| *line == "b").count(),
        2,
        "按钮乙两次激活：{log:?}"
    );

    // 非模态 Popup：Tab 离开（内部有 opener）→ 关闭（Programmatic）+ 焦点继续到窗口下一个目标。
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 离开 Popup");
    let log = &session.state().log;
    assert!(
        log.contains(&"popup-dismiss:programmatic".to_owned()),
        "Tab 离开非模态浮层按 Programmatic 关闭：{log:?}"
    );
    assert_eq!(
        log.iter()
            .filter(|line| line.starts_with("popup-dismiss"))
            .count(),
        1,
        "关闭消息唯一"
    );
    assert!(!session.state().popup_open, "Popup 关闭");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Popup 退场");
    let after_tab = session.capture().expect("Tab 离开后捕获");
    assert!(
        overlay_rect(&after_tab, "root/3").is_none(),
        "Popup 退场移除"
    );
    // 焦点继续到窗口下一个 Tab 停靠点：Popup 之后的尾按钮（基础树 (144,0,64,24)）。
    assert_eq!(
        probe(&after_tab, 141.0, 12.0),
        ring,
        "Tab 离开 Popup 后焦点继续到下一个窗口目标（尾按钮焦点环）"
    );
    assert_eq!(probe(&after_tab, away_x, away_y), canvas, "画布恢复");

    // ===== 2) Modal：点击模态按钮打开 → 初始焦点 = 内容首个可聚焦项（按钮甲）→ trap 循环 → Esc 归还 =====
    session
        .run_script(&testing::InputScript::new().click(48.0, 16.0))
        .expect("点击打开模态按钮");
    assert!(
        session.state().log.contains(&"modal-open:true".to_owned()),
        "模态控制按钮激活发打开消息：{:?}",
        session.state().log
    );
    let _ = session.capture().expect("Modal 首帧捕获");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Modal 进场");
    let modal_shown = session.capture().expect("Modal 显示捕获");
    let modal_rect = overlay_rect(&modal_shown, "root/5").expect("Modal 已登记");
    assert!(
        (modal_rect.size.width - 88.0).abs() < 0.51 && (modal_rect.size.height - 76.0).abs() < 0.51,
        "Modal 内容 64×52 + 内边距 12×2 = 88×76：{modal_rect:?}"
    );
    let expected_x = 16.0 + (viewport.width - 32.0 - 88.0) / 2.0;
    let expected_y = 16.0 + (viewport.height - 32.0 - 76.0) / 2.0;
    assert!(
        (modal_rect.origin.x - expected_x).abs() < 0.51
            && (modal_rect.origin.y - expected_y).abs() < 0.51,
        "Modal 在安全区居中：期望 ({expected_x},{expected_y})，实际 {modal_rect:?}"
    );
    let m_inner = (modal_rect.origin.x + 12.0, modal_rect.origin.y + 12.0);
    let x_ring = (m_inner.0 - 3.0, m_inner.1 + 12.0);
    let y_ring = (m_inner.0 - 3.0, m_inner.1 + 28.0 + 12.0);
    assert_eq!(
        probe(&modal_shown, x_ring.0, x_ring.1),
        ring,
        "Modal 初始焦点 = 内容首个可聚焦项（按钮甲焦点环）"
    );
    assert_eq!(
        probe(&modal_shown, m_inner.0 + 32.0, m_inner.1 + 12.0),
        raised,
        "Modal 内容按钮表面"
    );
    assert_ne!(
        probe(&modal_shown, away_x, away_y),
        canvas,
        "Modal 遮罩覆盖背景"
    );
    // 初始焦点在内容里：模态内 Tab 循环而非离开（焦点陷阱）。
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Modal 内 Tab");
    let after_tab1 = session.capture().expect("Modal Tab 后捕获");
    assert_eq!(
        probe(&after_tab1, y_ring.0, y_ring.1),
        ring,
        "Tab 在模态内容内移到按钮乙"
    );
    assert_eq!(
        probe(&after_tab1, x_ring.0, x_ring.1),
        rgb_of(&session_theme(), tokens::BG_MODAL),
        "按钮甲焦点环移走"
    );
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Modal 内 Tab 循环");
    let after_tab2 = session.capture().expect("Modal Tab 循环捕获");
    assert_eq!(
        probe(&after_tab2, x_ring.0, x_ring.1),
        ring,
        "Tab 在陷阱内循环回按钮甲"
    );
    session
        .run_script(&testing::InputScript::new().key("shift-tab"))
        .expect("Modal 内 Shift+Tab");
    let after_shift = session.capture().expect("Shift+Tab 后捕获");
    assert_eq!(
        probe(&after_shift, y_ring.0, y_ring.1),
        ring,
        "Shift+Tab 逆序到按钮乙"
    );
    // 键盘激活按钮乙（Enter）→ 消息 y，模态保持打开。
    session
        .run_script(&testing::InputScript::new().key("enter"))
        .expect("Enter 激活按钮乙");
    assert!(
        session.state().log.contains(&"y".to_owned()),
        "Modal 内容按钮键盘激活：{:?}",
        session.state().log
    );
    let after_enter = session.capture().expect("Enter 后捕获");
    assert_eq!(
        overlay_rect(&after_enter, "root/5"),
        Some(modal_rect),
        "激活后 Modal 保持打开"
    );

    // 背景拦截：dismiss_on_outside_press(false) 时点击遮罩不产生消息、Modal 仍在、焦点不变。
    let log_before_mask = session.state().log.clone();
    session
        .run_script(&testing::InputScript::new().click(away_x, away_y))
        .expect("点击遮罩");
    assert_eq!(session.state().log, log_before_mask, "遮罩点击不产生消息");
    assert!(session.state().modal_open, "Modal 保持打开");
    let after_mask = session.capture().expect("遮罩点击后捕获");
    assert_eq!(overlay_rect(&after_mask, "root/5"), Some(modal_rect));
    assert_eq!(
        probe(&after_mask, y_ring.0, y_ring.1),
        ring,
        "遮罩点击后焦点仍在按钮乙"
    );

    // Esc：焦点在模态 trap 作用域内 → KeyDispatcher 产生 DismissOverlay(Escape) → 唯一关闭消息、
    // 焦点归还 opener（打开模态的按钮）→ 基础树焦点环回到模态控制按钮。
    session
        .run_script(&testing::InputScript::new().key("escape"))
        .expect("Esc 关闭 Modal");
    let log = &session.state().log;
    assert!(
        log.contains(&"modal-dismiss:escape".to_owned()),
        "Esc 关闭原因（焦点在模态作用域内走 KeyDispatcher）：{log:?}"
    );
    assert_eq!(
        log.iter()
            .filter(|line| line.starts_with("modal-dismiss"))
            .count(),
        1,
        "Modal 关闭消息唯一"
    );
    assert!(!session.state().modal_open, "Esc 后父层关闭 Modal");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Modal 退场");
    let after_esc = session.capture().expect("Esc 后捕获");
    assert!(
        overlay_rect(&after_esc, "root/5").is_none(),
        "Modal 退场移除"
    );
    assert_eq!(
        probe(&after_esc, away_x, away_y),
        canvas,
        "遮罩移除恢复画布"
    );
    assert_eq!(
        probe(&after_esc, m_inner.0 + 32.0, m_inner.1 + 12.0),
        canvas,
        "Modal 内容移除"
    );
    assert_eq!(
        probe(&after_esc, 13.0, 12.0),
        ring,
        "Modal 关闭后焦点归还 opener（打开它的模态控制按钮焦点环）"
    );
}

/// 便捷地取仓库主题（同一份 Light）。
fn session_theme() -> Theme {
    theme()
}
