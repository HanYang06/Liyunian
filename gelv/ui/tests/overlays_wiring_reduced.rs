//! 浮层接线 B 阶段真实窗口测试（减少动态效果 ReducedMotion::Reduced）：Popup 打开即完全显示、
//! 外部点击后无需推进时钟即移除；Modal 遮罩即满不透明、Esc 关闭立即移除；Tooltip 悬停延迟到点即完全
//! 显示、离开立即隐藏。一个测试二进制只启动一次 GPUI 应用。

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
use gelv_ui::testing::{self, CapturedImage, ViewCapture, ViewSession};
use gelv_ui::{
    Box, Element, HStack, ManualClock, MessageSender, Modal, OverlayAlign, OverlayPlacement,
    OverlaySide, Popup, SizeRule, Theme, Tooltip, UiScale, tokens,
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

/// 读取 dp 坐标处的图像像素（UiScale::ONE 下图像像素 = dp）。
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

fn count_non_background(
    capture: &ViewCapture,
    rect: Rect,
    background: [u8; 3],
    tolerance: u8,
) -> usize {
    let scale = f64::from(capture.geometry.ui_scale());
    let x0 = ((rect.origin.x + 3.0) * scale).ceil() as u32;
    let y0 = ((rect.origin.y + 3.0) * scale).ceil() as u32;
    let x1 = ((rect.right() - 3.0) * scale).floor() as u32;
    let y1 = ((rect.bottom() - 3.0) * scale).floor() as u32;
    let mut count = 0;
    for y in y0..y1.min(capture.image.height()) {
        for x in x0..x1.min(capture.image.width()) {
            let pixel = pixel_rgb(&capture.image, x, y);
            if pixel
                .iter()
                .zip(background.iter())
                .any(|(a, b)| a.abs_diff(*b) > tolerance)
            {
                count += 1;
            }
        }
    }
    count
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
    }
}

/// 根 HStack（填满视口）：子 0 出流画布背景；子 1 16dp 前导垫盒；子 2 Popup；子 3 Tooltip；子 4 Modal。
fn view(state: &State) -> Element<Msg> {
    let background = Box::new()
        .out_of_flow(tokens::SPACE_0, tokens::SPACE_0)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .background(tokens::BG_CANVAS);
    let spacer = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_5))
        .height(SizeRule::fixed(tokens::SPACE_7));
    let popup_trigger = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_9))
        .height(SizeRule::fixed(tokens::SPACE_7))
        .background(tokens::ACCENT_DEFAULT);
    let popup_content = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .background(tokens::DANGER_DEFAULT);
    let tooltip_trigger = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_9))
        .height(SizeRule::fixed(tokens::SPACE_7))
        .background(tokens::INFO_DEFAULT);
    let modal_content = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .background(tokens::SUCCESS_DEFAULT);
    let popup = Popup::<Msg>::new(popup_trigger)
        .open(state.popup_open)
        .content(popup_content)
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::Start,
        ))
        .dismiss_on_outside_press(true)
        .on_open_change(Msg::OpenPopup)
        .on_dismiss(Msg::PopupDismiss);
    let tooltip = Tooltip::<Msg>::new(tooltip_trigger, "提示文本");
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
            .child(popup)
            .child(tooltip)
            .child(modal),
    )
}

#[test]
fn overlays_wiring_reduced_motion_is_immediate() {
    let theme = theme();
    let canvas = rgb_of(&theme, tokens::BG_CANVAS);
    let danger = rgb_of(&theme, tokens::DANGER_DEFAULT);
    let success_color = rgb_of(&theme, tokens::SUCCESS_DEFAULT);
    let overlay_surface = rgb_of(&theme, tokens::BG_OVERLAY);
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
    let viewport = initial.geometry.node("/").expect("根几何").border_box.size;
    let away_x = viewport.width * 0.2;
    let away_y = viewport.height * 0.55;
    assert_eq!(
        probe(&initial, viewport.width / 2.0, viewport.height / 2.0),
        canvas
    );
    let trigger = initial
        .geometry
        .node("/2/c")
        .expect("Popup 触发者几何")
        .border_box;
    assert!((trigger.origin.x - 16.0).abs() < 0.01 && (trigger.origin.y).abs() < 0.01);

    // Popup：打开后无需推进时钟即完全显示（减少动态效果进场立即完成）。
    session.sender().send(Msg::OpenPopup(true));
    let opened = session.capture().expect("打开 Popup 后捕获");
    let popup_rect = overlay_rect(&opened, "root/2").expect("Popup 应已登记");
    assert!(
        (popup_rect.origin.x - 16.0).abs() < 0.51 && (popup_rect.origin.y - 36.0).abs() < 0.51,
        "Popup 定位：{popup_rect:?}"
    );
    assert!(
        (popup_rect.size.width - 120.0).abs() < 0.51
            && (popup_rect.size.height - 88.0).abs() < 0.51,
        "Popup 尺寸：{popup_rect:?}"
    );
    let popup_center = (
        popup_rect.origin.x + popup_rect.size.width / 2.0,
        popup_rect.origin.y + popup_rect.size.height / 2.0,
    );
    assert_eq!(
        probe(&opened, popup_center.0, popup_center.1),
        danger,
        "减少动态效果下打开首帧即完全显示（不透明）"
    );

    // 外部点击：消息唯一；退场立即完成，不再推进时钟即移除。
    session
        .run_script(&testing::InputScript::new().click(away_x, away_y))
        .expect("外部点击脚本");
    assert!(
        session
            .state()
            .log
            .contains(&"popup-dismiss:outside-press".to_owned())
    );
    assert_eq!(
        session
            .state()
            .log
            .iter()
            .filter(|line| line.starts_with("popup-dismiss"))
            .count(),
        1
    );
    let closed = session.capture().expect("点击后捕获");
    assert!(
        overlay_rect(&closed, "root/2").is_none(),
        "减少动态效果下退场立即完成并移除"
    );
    assert_eq!(
        probe(&closed, popup_center.0, popup_center.1),
        canvas,
        "移除后恢复画布"
    );

    // Tooltip：悬停延迟 400ms 到点即完全显示（进场立即完成）；离开立即隐藏。
    let tip_trigger = initial
        .geometry
        .node("/3/c")
        .expect("Tooltip 触发者几何")
        .border_box;
    let tip_x = tip_trigger.origin.x + tip_trigger.size.width / 2.0;
    let tip_y = tip_trigger.origin.y + tip_trigger.size.height / 2.0;
    session
        .run_script(&testing::InputScript::new().move_to(tip_x, tip_y))
        .expect("悬停 Tooltip 触发者");
    let hovered = session.capture().expect("悬停后捕获");
    assert!(
        overlay_rect(&hovered, "root/3").is_none(),
        "悬停延迟未到不显示 Tooltip"
    );
    session
        .advance_clock(Duration::from_millis(400))
        .expect("推进悬停延迟");
    let shown = session.capture().expect("Tooltip 显示捕获");
    let tooltip_rect = overlay_rect(&shown, "root/3").expect("400ms 到点 Tooltip 登记");
    assert!(
        (tooltip_rect.origin.y - (tip_trigger.bottom() + 4.0)).abs() < 0.51,
        "Tooltip 位于触发者下方间距 4dp：{tooltip_rect:?}"
    );
    assert!(
        (tooltip_rect.origin.x + tooltip_rect.size.width / 2.0 - tip_x).abs() < 0.51,
        "Tooltip 底部居中对齐触发者：{tooltip_rect:?}"
    );
    let surface_probe = (
        tooltip_rect.origin.x + tooltip_rect.size.width / 2.0,
        tooltip_rect.origin.y + 3.0,
    );
    assert_eq!(
        probe(&shown, surface_probe.0, surface_probe.1),
        overlay_surface,
        "减少动态效果下 Tooltip 到点即完全显示"
    );
    let ink = count_non_background(&shown, tooltip_rect, overlay_surface, 24);
    assert!(ink > 20, "Tooltip 内应有提示文本墨迹（{ink} 像素）");
    session
        .run_script(&testing::InputScript::new().move_to(away_x, away_y))
        .expect("离开 Tooltip 触发者");
    let hidden = session.capture().expect("离开后捕获");
    assert!(
        overlay_rect(&hidden, "root/3").is_none(),
        "离开立即隐藏 Tooltip"
    );

    // Modal：Esc 关闭立即移除，无需推进时钟；遮罩在打开首帧即满不透明。
    session.sender().send(Msg::OpenModal(true));
    let modal_open = session.capture().expect("打开 Modal 后捕获");
    let modal_rect = overlay_rect(&modal_open, "root/4").expect("Modal 应已登记");
    let modal_center = (
        modal_rect.origin.x + modal_rect.size.width / 2.0,
        modal_rect.origin.y + modal_rect.size.height / 2.0,
    );
    assert_eq!(
        probe(&modal_open, modal_center.0, modal_center.1),
        success_color,
        "Modal 内容成功色"
    );
    let scrim_pixel = probe(&modal_open, away_x, away_y);
    assert_ne!(
        scrim_pixel, canvas,
        "减少动态效果下遮罩首帧即满不透明（可探测到差异）"
    );
    session
        .run_script(&testing::InputScript::new().key("escape"))
        .expect("Esc 关闭 Modal");
    assert!(
        session
            .state()
            .log
            .contains(&"modal-dismiss:escape".to_owned()),
        "Esc 关闭原因：{:?}",
        session.state().log
    );
    let modal_closed = session.capture().expect("Esc 后捕获");
    assert!(
        overlay_rect(&modal_closed, "root/4").is_none(),
        "减少动态效果下 Esc 后立即移除"
    );
    assert_eq!(
        probe(&modal_closed, away_x, away_y),
        canvas,
        "Modal 移除后恢复画布"
    );
    assert_eq!(probe(&modal_closed, modal_center.0, modal_center.1), canvas);
}
