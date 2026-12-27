//! 浮层接线 B 阶段真实窗口测试：Popup（打开/定位/进场/外部点击唯一关闭消息/退场移除/重开）、
//! Modal（scrim 合成/内容表面/安全区居中/外部点击策略/背景拦截/Esc 关闭/退场）、Tooltip（悬停延迟/
//! 进场/墨迹/Esc 立即隐藏/离开立即隐藏）、Toast（投递/进场/表面/悬停暂停/恢复超时/移除回调/关闭按钮/
//! 动作/来源日志）、层序（模态遮罩盖住下层弹层、模态关闭后弹层仍在）。一个测试二进制只启动一次 GPUI 应用。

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
use gelv_ui::overlays::{DismissReason, ToastEndReason, ToastHostState, ToastId, ToastSpec};
use gelv_ui::testing::{self, CapturedImage, ViewCapture, ViewSession};
use gelv_ui::{
    Box, Element, HStack, ManualClock, MessageSender, Modal, OverlayAlign, OverlayPlacement,
    OverlaySide, Popup, SizeRule, Theme, ToastHost, Tooltip, UiScale, tokens,
};

thread_local! {
    /// UI 线程持有的 Toast 投递句柄（`ToastHostState` 非 Send；测试线程只经消息驱动）。
    static TOAST: RefCell<Option<ToastHostState<Msg>>> = const { RefCell::new(None) };
}

/// 取（必要时创建）当前 UI 线程的 Toast 投递句柄。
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

fn rgba_of(theme: &Theme, token: Token<Color>) -> [f64; 4] {
    let color = theme.snapshot().get(token);
    [color.r(), color.g(), color.b(), color.a()]
}

/// sRGB 编码值上的 source-over：前景叠在不透明底色上（out = src * a + dst * (1 - a)）。
fn over_srgb(backdrop: [u8; 3], layer: [f64; 4]) -> [u8; 3] {
    let alpha = layer[3];
    let channel = |index: usize| -> u8 {
        ((layer[index] * alpha + f64::from(backdrop[index]) / 255.0 * (1.0 - alpha)) * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [channel(0), channel(1), channel(2)]
}

fn pixel_rgb(image: &CapturedImage, x: u32, y: u32) -> [u8; 3] {
    let pixel = image.pixel(x, y).expect("像素坐标落在图像内");
    [pixel[0], pixel[1], pixel[2]]
}

/// 读取 dp 坐标处的图像像素（图像像素 = dp × 有效缩放；测试用 UiScale::ONE 故一一对应）。
fn probe(capture: &ViewCapture, dp_x: f64, dp_y: f64) -> [u8; 3] {
    let scale = f64::from(capture.geometry.ui_scale());
    let x = (dp_x * scale).round() as u32;
    let y = (dp_y * scale).round() as u32;
    pixel_rgb(&capture.image, x, y)
}

/// ViewSession 输入脚本坐标口径就是 dp（`dispatch_step` 内部按 app_scale 换算成窗口逻辑像素；
/// 与浮层几何/布局同一 dp 坐标），这里保留转换点以便显式标注。
fn script_dp(_capture: &ViewCapture, dp: f64) -> f64 {
    dp
}

fn overlay_rect(capture: &ViewCapture, path: &str) -> Option<Rect> {
    capture
        .geometry
        .overlays()
        .iter()
        .find(|overlay| overlay.path == path)
        .map(|overlay| overlay.rect)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.51
}

fn assert_rgb_near(actual: [u8; 3], expected: [u8; 3], tolerance: u8, what: &str) {
    let ok = actual
        .iter()
        .zip(expected.iter())
        .all(|(a, e)| a.abs_diff(*e) <= tolerance);
    assert!(
        ok,
        "{what}: 期望 {expected:?}，实际 {actual:?}（容差 {tolerance}）"
    );
}

/// 统计矩形内部（去掉 3dp 边框区）与背景色不同（任一通道差超过 tolerance）的像素数。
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
    PushInfo(&'static str),
    PushAction,
    ToastAction,
    ToastRemoved(ToastId, ToastEndReason),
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
        Msg::PushInfo(text) => {
            toast_state().push(ToastSpec::<Msg>::info(text));
        }
        Msg::PushAction => {
            toast_state().push(
                ToastSpec::<Msg>::info("已保存")
                    .action("撤销", Msg::ToastAction)
                    .dismissible(true),
            );
        }
        Msg::ToastAction => {
            state.log.push("toast-action".to_owned());
        }
        Msg::ToastRemoved(id, reason) => {
            state
                .log
                .push(format!("toast-removed:{}:{reason}", id.value()));
        }
    }
}

/// 根 HStack（填满视口）：
/// - 子 0：出流背景盒（铺满视口，画布色）；
/// - 子 1：16dp 前导垫盒（把触发者推入安全区：锚点 x=16）；
/// - 子 2：Popup（键 `root/2`，触发者 64×32 在 (16,0)；内容 96×64 危险色；Bottom/Start）；
/// - 子 3：Tooltip（键 `root/3`，触发者 64×32 在 (80,0)）；
/// - 子 4：Modal（键 `root/4`，内容 96×64 成功色；不允许外部点击关闭，Esc 允许）；
/// - 子 5：ToastHost（键 `root/5`）。
fn view(state: &State) -> Element<Msg> {
    let toast_state = toast_state();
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
    let toast_host = ToastHost::new(toast_state).on_remove(Msg::ToastRemoved);

    Element::from(
        HStack::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(background)
            .child(spacer)
            .child(popup)
            .child(tooltip)
            .child(modal)
            .child(toast_host),
    )
}

#[test]
fn overlays_wiring_real_window_popup_modal_tooltip_toast() {
    let theme = theme();
    let canvas = rgb_of(&theme, tokens::BG_CANVAS);
    let accent = rgb_of(&theme, tokens::ACCENT_DEFAULT);
    let danger = rgb_of(&theme, tokens::DANGER_DEFAULT);
    let success = rgb_of(&theme, tokens::SUCCESS_DEFAULT);
    let overlay_surface = rgb_of(&theme, tokens::BG_OVERLAY);
    let scrim_rgba = rgba_of(&theme, tokens::BG_SCRIM);

    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        theme.clone(),
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::clone(&clock),
        State::default(),
        view,
        update,
    )
    .expect("ViewSession 应能打开真实窗口并稳定首帧");

    // ---- A. 初始：只有基础层（画布 + 触发者），无浮层几何 ----
    let initial = session.capture().expect("初始捕获");
    assert!(initial.geometry.overlays().is_empty(), "初始无浮层");
    // dp 视口 = 填满视口的根 Box 的 border box 尺寸（窗口逻辑视口按系统缩放换算成 dp）。
    let viewport = initial.geometry.node("/").expect("根几何").border_box.size;
    let center_x = viewport.width / 2.0;
    let center_y = viewport.height / 2.0;
    let away_x = viewport.width * 0.2;
    let away_y = viewport.height * 0.55;
    assert_eq!(probe(&initial, center_x, center_y), canvas, "初始画布");
    assert_eq!(probe(&initial, away_x, away_y), canvas, "初始左侧画布");
    // 触发者几何：Popup 触发者在 (16,0) 64×32；Tooltip 触发者紧跟其右 (80,0)。
    let popup_trigger = initial
        .geometry
        .node("/2/0")
        .expect("Popup 触发者几何")
        .border_box;
    assert!(
        close(popup_trigger.origin.x, 16.0)
            && close(popup_trigger.origin.y, 0.0)
            && close(popup_trigger.size.width, 64.0)
            && close(popup_trigger.size.height, 32.0),
        "Popup 触发者应在 (16,0) 64×32：{popup_trigger:?}"
    );
    assert_eq!(probe(&initial, 40.0, 16.0), accent, "Popup 触发者强调色");
    let tooltip_trigger = initial
        .geometry
        .node("/3/0")
        .expect("Tooltip 触发者几何")
        .border_box;
    assert!(
        close(tooltip_trigger.origin.x, 80.0) && close(tooltip_trigger.origin.y, 0.0),
        "Tooltip 触发者应在 (80,0)：{tooltip_trigger:?}"
    );

    // ---- B. Popup：打开（进场首帧不可见）→ 150ms 后可见 → 外部点击唯一关闭 → 退场移除 → 重开 ----
    session.sender().send(Msg::OpenPopup(true));
    let opened = session.capture().expect("打开 Popup 后捕获");
    assert!(
        session.state().log == vec!["popup-open:true".to_owned()],
        "打开日志：{:?}",
        session.state().log
    );
    let popup_rect = overlay_rect(&opened, "root/2").expect("Popup 应已登记到宿主");
    assert!(
        close(popup_rect.origin.x, 16.0) && close(popup_rect.origin.y, 36.0),
        "Popup Bottom/Start 定位：锚点 (16,0,64,32) 下方间距 4dp → (16,36)：{popup_rect:?}"
    );
    assert!(
        close(popup_rect.size.width, 120.0) && close(popup_rect.size.height, 88.0),
        "Popup 尺寸 = 内容 96×64 + 内边距 12×2 = 120×88：{popup_rect:?}"
    );
    let popup_center = (
        popup_rect.origin.x + popup_rect.size.width / 2.0,
        popup_rect.origin.y + popup_rect.size.height / 2.0,
    );
    assert_eq!(
        probe(&opened, popup_center.0, popup_center.1),
        canvas,
        "进场首帧（进度 0）Popup 不可见"
    );

    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Popup 进场");
    let entered = session.capture().expect("Popup 进场完成捕获");
    assert_eq!(
        probe(&entered, popup_center.0, popup_center.1),
        danger,
        "进场完成后 Popup 内容危险色"
    );
    assert_eq!(
        overlay_rect(&entered, "root/2"),
        Some(popup_rect),
        "Popup 矩形稳定"
    );

    // 点击外部（远离浮层的画布点）：唯一关闭消息 → 状态 open=false，Closing 仍绘制。
    let click_x = script_dp(&entered, away_x);
    let click_y = script_dp(&entered, away_y);
    session
        .run_script(&testing::InputScript::new().click(click_x, click_y))
        .expect("外部点击脚本");
    assert!(
        session
            .state()
            .log
            .contains(&"popup-dismiss:outside-press".to_owned())
    );
    assert!(!session.state().popup_open, "外部点击应让父层关闭 Popup");
    let dismiss_count = session
        .state()
        .log
        .iter()
        .filter(|line| line.starts_with("popup-dismiss"))
        .count();
    assert_eq!(dismiss_count, 1, "同一次关闭只发一条消息");
    let closing = session.capture().expect("关闭中捕获");
    assert_eq!(
        overlay_rect(&closing, "root/2"),
        Some(popup_rect),
        "Closing 期间仍绘制"
    );
    assert_eq!(
        probe(&closing, popup_center.0, popup_center.1),
        danger,
        "Closing 起点仍完全显示"
    );
    session
        .advance_clock(Duration::from_millis(100))
        .expect("推进 Popup 退场");
    let closed = session.capture().expect("退场移除后捕获");
    assert!(overlay_rect(&closed, "root/2").is_none(), "退场结束应移除");
    assert_eq!(
        probe(&closed, popup_center.0, popup_center.1),
        canvas,
        "移除后恢复画布"
    );

    // 重开：父层再次 open=true 应重新打开（awaiting_reopen 已由 open=false 清除）。
    session.sender().send(Msg::OpenPopup(true));
    let _ = session.capture().expect("重开 Popup 首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进重开进场");
    let reopened = session.capture().expect("重开后捕获");
    assert_eq!(
        probe(&reopened, popup_center.0, popup_center.1),
        danger,
        "重开后 Popup 再次可见"
    );
    assert_eq!(
        session
            .state()
            .log
            .iter()
            .filter(|line| line.starts_with("popup-dismiss"))
            .count(),
        1,
        "重开不产生额外关闭消息"
    );

    // ---- C. 在 Popup 之上开 Modal：层序（遮罩盖住弹层）、安全区居中、内容表面、背景拦截、Esc 关闭 ----
    session.sender().send(Msg::OpenModal(true));
    let _ = session.capture().expect("打开 Modal 首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Modal 进场");
    let modal_open = session.capture().expect("Modal 进场完成捕获");
    let modal_rect = overlay_rect(&modal_open, "root/4").expect("Modal 应已登记");
    let expected_modal_x = 16.0 + (viewport.width - 32.0 - 120.0) / 2.0;
    let expected_modal_y = 16.0 + (viewport.height - 32.0 - 88.0) / 2.0;
    assert!(
        close(modal_rect.origin.x, expected_modal_x)
            && close(modal_rect.origin.y, expected_modal_y)
            && close(modal_rect.size.width, 120.0)
            && close(modal_rect.size.height, 88.0),
        "Modal 应在安全区居中：期望 ({expected_modal_x},{expected_modal_y},120,88)，实际 {modal_rect:?}"
    );
    let modal_center = (
        modal_rect.origin.x + modal_rect.size.width / 2.0,
        modal_rect.origin.y + modal_rect.size.height / 2.0,
    );
    assert_eq!(
        probe(&modal_open, modal_center.0, modal_center.1),
        success,
        "Modal 内容成功色"
    );
    let scrim_over_canvas = over_srgb(canvas, scrim_rgba);
    assert_rgb_near(
        probe(&modal_open, away_x, away_y),
        scrim_over_canvas,
        3,
        "遮罩叠在画布上的 sRGB source-over 颜色",
    );
    // 下层 Popup 仍在：遮罩盖住它 → Popup 中心像素 = scrim over danger（而不是 danger）。
    assert_eq!(
        overlay_rect(&modal_open, "root/2"),
        Some(popup_rect),
        "下层 Popup 仍在宿主"
    );
    let scrim_over_danger = over_srgb(danger, scrim_rgba);
    let popup_under_scrim = probe(&modal_open, popup_center.0, popup_center.1);
    assert_rgb_near(
        popup_under_scrim,
        scrim_over_danger,
        3,
        "层序：模态遮罩盖住下层 Popup",
    );
    assert_ne!(popup_under_scrim, danger, "下层 Popup 不应盖过遮罩");

    // 背景拦截：Modal dismiss_on_outside_press=false 时点击遮罩不关闭、不发消息（后台 inert）。
    let log_before_click = session.state().log.clone();
    let mask_x = script_dp(&modal_open, away_x);
    let mask_y = script_dp(&modal_open, away_y);
    session
        .run_script(&testing::InputScript::new().click(mask_x, mask_y))
        .expect("遮罩点击脚本");
    assert_eq!(session.state().log, log_before_click, "遮罩点击不产生消息");
    assert!(
        session.state().modal_open,
        "不允许外部点击时 Modal 保持打开"
    );
    let after_mask_click = session.capture().expect("遮罩点击后捕获");
    assert_eq!(overlay_rect(&after_mask_click, "root/4"), Some(modal_rect));
    assert_eq!(overlay_rect(&after_mask_click, "root/2"), Some(popup_rect));

    // Esc（焦点尚无可聚焦目标时的运行时兜底）：关闭最上层模态 → 唯一消息 → 遮罩与 Modal 退场。
    let log_before_escape = session.state().log.clone();
    session
        .run_script(&testing::InputScript::new().key("escape"))
        .expect("Esc 脚本");
    let log_after_escape = &session.state().log;
    assert!(
        log_after_escape.contains(&"modal-dismiss:escape".to_owned()),
        "Esc 关闭原因：{log_after_escape:?}"
    );
    assert!(!session.state().modal_open, "Esc 后父层关闭 Modal");
    assert_eq!(
        log_after_escape
            .iter()
            .filter(|line| line.starts_with("modal-dismiss"))
            .count(),
        1,
        "Esc 只产生一条 Modal 关闭消息"
    );
    assert_eq!(
        log_after_escape
            .iter()
            .filter(|line| line.starts_with("popup-dismiss"))
            .count(),
        1,
        "Esc 不关闭不属于 Modal 子树的 Popup"
    );
    assert_eq!(
        log_after_escape.len(),
        log_before_escape.len() + 1,
        "Esc 只新增一条消息日志"
    );
    let modal_closing = session.capture().expect("Modal Closing 捕获");
    assert_eq!(
        overlay_rect(&modal_closing, "root/4"),
        Some(modal_rect),
        "Modal Closing 仍绘制"
    );
    session
        .advance_clock(Duration::from_millis(100))
        .expect("推进 Modal 退场");
    let modal_gone = session.capture().expect("Modal 移除后捕获");
    assert!(
        overlay_rect(&modal_gone, "root/4").is_none(),
        "Modal 退场结束移除"
    );
    assert_eq!(
        overlay_rect(&modal_gone, "root/2"),
        Some(popup_rect),
        "Popup 仍在"
    );
    assert_eq!(
        probe(&modal_gone, modal_center.0, modal_center.1),
        canvas,
        "Modal 移除后中心恢复画布"
    );
    assert_eq!(
        probe(&modal_gone, popup_center.0, popup_center.1),
        danger,
        "遮罩移除后下层 Popup 恢复显示"
    );

    // 关闭仍在的 Popup：再次外部点击（唯一关闭消息 → 退场移除）。
    let close_x = script_dp(&modal_gone, away_x);
    let close_y = script_dp(&modal_gone, away_y);
    session
        .run_script(&testing::InputScript::new().click(close_x, close_y))
        .expect("关闭 Popup 的外部点击");
    assert_eq!(
        session
            .state()
            .log
            .iter()
            .filter(|line| line.starts_with("popup-dismiss"))
            .count(),
        2,
        "第二次外部点击新增一条关闭消息"
    );
    session
        .advance_clock(Duration::from_millis(100))
        .expect("推进 Popup 第二次退场");
    let all_closed = session.capture().expect("全部关闭后捕获");
    assert!(
        all_closed.geometry.overlays().is_empty(),
        "弹层全部移除：{:?}",
        all_closed.geometry.overlays()
    );
    assert_eq!(probe(&all_closed, popup_center.0, popup_center.1), canvas);

    // ---- D. Tooltip：悬停 400ms 延迟 → 进场 150ms → 文本墨迹 → Esc 立即隐藏 → 离开后再进出 ----
    let tooltip_center = (
        tooltip_trigger.origin.x + tooltip_trigger.size.width / 2.0,
        tooltip_trigger.origin.y + tooltip_trigger.size.height / 2.0,
    );
    let tip_x = script_dp(&all_closed, tooltip_center.0);
    let tip_y = script_dp(&all_closed, tooltip_center.1);
    let away_logical_x = script_dp(&all_closed, away_x);
    let away_logical_y = script_dp(&all_closed, away_y);
    session
        .run_script(&testing::InputScript::new().move_to(tip_x, tip_y))
        .expect("悬停 Tooltip 触发者");
    let hovered = session.capture().expect("悬停后捕获");
    assert!(
        overlay_rect(&hovered, "root/3").is_none(),
        "悬停延迟未到不显示 Tooltip"
    );
    session
        .advance_clock(Duration::from_millis(399))
        .expect("推进 399ms");
    let still_delayed = session.capture().expect("399ms 捕获");
    assert!(
        overlay_rect(&still_delayed, "root/3").is_none(),
        "399ms 仍不显示（延迟 400ms）"
    );
    session
        .advance_clock(Duration::from_millis(1))
        .expect("推进到 400ms");
    let tooltip_opening = session.capture().expect("Tooltip 打开首帧捕获");
    let tooltip_rect = overlay_rect(&tooltip_opening, "root/3").expect("400ms 后 Tooltip 登记");
    assert!(
        close(tooltip_rect.origin.y, tooltip_trigger.bottom() + 4.0),
        "Tooltip 位于触发者下方间距 4dp：{tooltip_rect:?}"
    );
    assert!(
        close(
            tooltip_rect.origin.x + tooltip_rect.size.width / 2.0,
            tooltip_center.0
        ),
        "Tooltip 底部居中对齐触发者：{tooltip_rect:?}"
    );
    assert!(
        tooltip_rect.size.width >= 16.0 && tooltip_rect.size.height >= 16.0,
        "Tooltip 含 8dp 内边距：{tooltip_rect:?}"
    );
    assert_eq!(
        probe(
            &tooltip_opening,
            tooltip_rect.origin.x + tooltip_rect.size.width / 2.0,
            tooltip_rect.origin.y + 3.0
        ),
        canvas,
        "Tooltip 进场首帧不可见"
    );
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Tooltip 进场");
    let tooltip_shown = session.capture().expect("Tooltip 显示捕获");
    let tooltip_rect = overlay_rect(&tooltip_shown, "root/3").expect("Tooltip 仍在");
    assert_eq!(
        probe(
            &tooltip_shown,
            tooltip_rect.origin.x + tooltip_rect.size.width / 2.0,
            tooltip_rect.origin.y + 3.0
        ),
        overlay_surface,
        "Tooltip 表面（elevation.overlay 配对背景）"
    );
    let ink = count_non_background(&tooltip_shown, tooltip_rect, overlay_surface, 24);
    assert!(ink > 20, "Tooltip 内应有提示文本墨迹（{ink} 像素）");

    // Esc 立即隐藏（不产生消息）。
    let log_before_tip_escape = session.state().log.clone();
    session
        .run_script(&testing::InputScript::new().key("escape"))
        .expect("Esc 隐藏 Tooltip");
    let tooltip_hidden = session.capture().expect("Esc 后捕获");
    assert_eq!(
        session.state().log,
        log_before_tip_escape,
        "隐藏 Tooltip 不产生消息"
    );
    assert!(
        overlay_rect(&tooltip_hidden, "root/3").is_none(),
        "Esc 立即隐藏 Tooltip"
    );
    assert_eq!(
        probe(
            &tooltip_hidden,
            tooltip_rect.origin.x + tooltip_rect.size.width / 2.0,
            tooltip_rect.origin.y + tooltip_rect.size.height / 2.0
        ),
        canvas,
        "Tooltip 隐藏后恢复画布"
    );

    // 离开触发者（解除抑制）→ 再次悬停 → 延迟后显示 → 离开立即隐藏。
    session
        .run_script(
            &testing::InputScript::new()
                .move_to(away_logical_x, away_logical_y)
                .move_to(tip_x, tip_y),
        )
        .expect("离开再悬停脚本");
    session
        .advance_clock(Duration::from_millis(400))
        .expect("再次推进悬停延迟");
    let _ = session.capture().expect("再次显示首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("再次推进 Tooltip 进场");
    let tooltip_again = session.capture().expect("再次显示捕获");
    assert!(
        overlay_rect(&tooltip_again, "root/3").is_some(),
        "离开后再次悬停应再次显示"
    );
    session
        .run_script(&testing::InputScript::new().move_to(away_logical_x, away_logical_y))
        .expect("离开触发者");
    let tooltip_gone = session.capture().expect("离开后捕获");
    assert!(
        overlay_rect(&tooltip_gone, "root/3").is_none(),
        "离开触发者立即隐藏 Tooltip（不等退场）"
    );

    // ---- E. Toast：投递 → 进场 → 表面 → 悬停暂停 / 恢复超时 → 移除回调 → 关闭按钮 → 动作 ----
    session.sender().send(Msg::PushInfo("已保存成功"));
    let _ = session.capture().expect("投递 Toast 首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Toast 进场");
    let toast_shown = session.capture().expect("Toast 显示捕获");
    let toast_rect = overlay_rect(&toast_shown, "toast-item:1").expect("Toast 1 几何");
    assert!(
        close(toast_rect.right(), viewport.width - 16.0)
            && close(toast_rect.bottom(), viewport.height - 16.0),
        "Toast 在 bottom-end 安全区：{toast_rect:?}，视口 {viewport:?}"
    );
    let toast_surface_probe = (
        toast_rect.origin.x + toast_rect.size.width / 2.0,
        toast_rect.bottom() - 4.0,
    );
    assert_eq!(
        probe(&toast_shown, toast_surface_probe.0, toast_surface_probe.1),
        overlay_surface,
        "Toast 表面（elevation.overlay 配对背景）"
    );
    let toast_ink = count_non_background(&toast_shown, toast_rect, overlay_surface, 24);
    assert!(
        toast_ink > 20,
        "Toast 内应有消息文本墨迹（{toast_ink} 像素）"
    );

    // 悬停暂停：指针移到 Toast 表面 → 4s 也不超时。
    let toast_hover_x = script_dp(&toast_shown, toast_surface_probe.0);
    let toast_hover_y = script_dp(&toast_shown, toast_surface_probe.1);
    session
        .run_script(&testing::InputScript::new().move_to(toast_hover_x, toast_hover_y))
        .expect("悬停 Toast");
    session
        .advance_clock(Duration::from_millis(4000))
        .expect("悬停期间推进 4s");
    let paused = session.capture().expect("悬停暂停捕获");
    assert!(
        overlay_rect(&paused, "toast-item:1").is_some(),
        "悬停暂停期间 Toast 不超时"
    );
    assert!(
        !session
            .state()
            .log
            .iter()
            .any(|line| line.starts_with("toast-removed")),
        "悬停暂停不触发移除：{:?}",
        session.state().log
    );

    // 离开 Toast → 恢复剩余时长：3.8s 仍可见，再 100ms 超时 → Removed(Timeout)。
    session
        .run_script(&testing::InputScript::new().move_to(away_logical_x, away_logical_y))
        .expect("离开 Toast");
    session
        .advance_clock(Duration::from_millis(3800))
        .expect("恢复后推进 3.8s");
    let resumed = session.capture().expect("恢复计时捕获");
    assert!(
        overlay_rect(&resumed, "toast-item:1").is_some(),
        "剩余时长未到仍可见"
    );
    assert!(
        !session
            .state()
            .log
            .iter()
            .any(|line| line.starts_with("toast-removed")),
        "剩余时长未到不触发移除"
    );
    session
        .advance_clock(Duration::from_millis(100))
        .expect("推进到超时");
    let timing_out = session.capture().expect("超时进入退场后捕获");
    assert!(
        overlay_rect(&timing_out, "toast-item:1").is_some(),
        "超时后进入退场（旧矩形沿用，Removed 待退场完成才通知）"
    );
    assert!(
        !session
            .state()
            .log
            .iter()
            .any(|line| line.starts_with("toast-removed")),
        "退场完成前不通知 Removed：{:?}",
        session.state().log
    );
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Toast 退场");
    let toast_gone = session.capture().expect("Toast 移除后捕获");
    assert!(
        session
            .state()
            .log
            .contains(&"toast-removed:1:timeout".to_owned()),
        "超时按 Removed(Timeout) 通知：{:?}",
        session.state().log
    );
    assert!(
        overlay_rect(&toast_gone, "toast-item:1").is_none(),
        "超时退场后 Toast 移除"
    );
    assert_eq!(
        probe(&toast_gone, toast_surface_probe.0, toast_surface_probe.1),
        canvas,
        "Toast 移除后恢复画布"
    );

    // 带动作 + 关闭按钮的 Toast（id=2）：点关闭按钮 → Removed(Dismissed)，不发动作消息。
    session.sender().send(Msg::PushAction);
    let _ = session.capture().expect("投递动作 Toast 首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进动作 Toast 进场");
    let action_toast = session.capture().expect("动作 Toast 显示捕获");
    let action_rect = overlay_rect(&action_toast, "toast-item:2").expect("Toast 2 几何");
    let close_center = (action_rect.right() - 24.0, action_rect.origin.y + 24.0);
    let close_logical = (
        script_dp(&action_toast, close_center.0),
        script_dp(&action_toast, close_center.1),
    );
    session
        .run_script(&testing::InputScript::new().click(close_logical.0, close_logical.1))
        .expect("点击 Toast 关闭按钮");
    assert!(
        !session
            .state()
            .log
            .iter()
            .any(|line| line.starts_with("toast-removed:2")),
        "关闭按钮先进入退场，退场完成前不通知 Removed：{:?}",
        session.state().log
    );
    assert!(
        !session.state().log.contains(&"toast-action".to_owned()),
        "关闭按钮不触发动作消息"
    );
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Toast 2 退场");
    let after_close = session.capture().expect("Toast 2 移除后捕获");
    assert!(
        session
            .state()
            .log
            .contains(&"toast-removed:2:dismissed".to_owned()),
        "关闭按钮按 Removed(Dismissed) 通知：{:?}",
        session.state().log
    );
    assert!(
        overlay_rect(&after_close, "toast-item:2").is_none(),
        "关闭后 Toast 2 移除"
    );

    // 再次带动作 Toast（id=3）：点动作按钮 → 先动作消息，再 Removed(ActionTriggered)。
    session.sender().send(Msg::PushAction);
    let _ = session.capture().expect("投递第二个动作 Toast 首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进第二个动作 Toast 进场");
    let action_toast = session.capture().expect("第二个动作 Toast 显示捕获");
    let action_rect = overlay_rect(&action_toast, "toast-item:3").expect("Toast 3 几何");
    let action_center = (
        action_rect.origin.x + 12.0 + 32.0,
        action_rect.bottom() - 12.0 - 14.0,
    );
    let action_logical = (
        script_dp(&action_toast, action_center.0),
        script_dp(&action_toast, action_center.1),
    );
    session
        .run_script(&testing::InputScript::new().click(action_logical.0, action_logical.1))
        .expect("点击 Toast 动作按钮");
    assert!(
        session
            .state()
            .log
            .iter()
            .any(|line| line == "toast-action"),
        "动作按钮立即发一次动作消息：{:?}",
        session.state().log
    );
    assert!(
        !session
            .state()
            .log
            .iter()
            .any(|line| line.starts_with("toast-removed:3")),
        "动作后进入退场，退场完成前不通知 Removed：{:?}",
        session.state().log
    );
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Toast 3 退场");
    let final_capture = session.capture().expect("最终捕获");
    let log = &session.state().log;
    let action_index = log.iter().position(|line| line == "toast-action");
    let removed_index = log
        .iter()
        .position(|line| line == "toast-removed:3:action-triggered");
    assert!(
        removed_index.is_some(),
        "动作后按 Removed(ActionTriggered) 通知：{log:?}"
    );
    assert!(
        action_index.expect("动作消息存在") < removed_index.expect("移除消息存在"),
        "动作消息先于移除消息"
    );
    assert!(
        overlay_rect(&final_capture, "toast-item:3").is_none(),
        "动作后 Toast 3 移除"
    );
    assert!(
        final_capture.geometry.overlays().is_empty(),
        "最终无浮层残留：{:?}",
        final_capture.geometry.overlays()
    );
}
