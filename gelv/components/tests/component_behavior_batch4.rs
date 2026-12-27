//! 批 4 浮层与反馈真实窗口行为测试（ViewSession + 运行时浮层接线 B）：
//! Tooltip 悬停延迟 400ms/Esc 立即隐藏/离开立即隐藏；Popover 打开/外部点击唯一关闭消息/关闭协议（on_dismiss
//! 优先、否则 on_open_change(false)）/退场移除；Dialog 打开/安全区居中/宽度档（Sm/Md/Lg = 3/4/5 × space.10 +
//! 浮层内边距）/Esc 与遮罩点击策略/关闭协议；ToastHost push → 显示 → 动作（动作消息先于 ActionTriggered 移除）/
//! 关闭按钮（Dismissed）/超时（Timeout）/clear（HostCleared）/on_remove；Spinner 与 Progress 的几何与静态像素。
//! Dialog actions/关闭按钮、Menu 项激活、Popover 焦点移动与归还尚无本文件的真实窗口测试（浮层内容交互 hook 与内容内
//! ScrollArea 已由 m4-overlays-content / m4-overlay-followup 提供；见 API 审计记录的覆盖缺口清单）。一个测试二进制只启动一次 GPUI 应用。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::items_after_statements,
    clippy::needless_pass_by_value,
    clippy::similar_names,
    clippy::struct_excessive_bools,
    clippy::too_many_lines
)]

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

use gelv_components::box_model::FillWeight;
use gelv_components::{
    Box, Button, ControlSize, Dialog, DialogSize, DismissReason, Element, HStack, OverlayAlign,
    OverlayPlacement, OverlaySide, Popover, Progress, SizeRule, Spinner, StatusTone, Text, Toast,
    ToastEndReason, ToastHost, ToastHostState, ToastId, Tooltip, tokens,
};
use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::geometry::Rect;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{self, CapturedImage, InputScript, ViewCapture, ViewSession};
use gelv_ui::{ManualClock, MessageSender, Theme, UiScale};

thread_local! {
    /// UI 线程持有的 Toast 投递句柄（ToastHostState 非 Send；测试线程只经消息驱动）。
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

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Pressed,
    PopoverOpen(bool),
    PopoverDismiss(DismissReason),
    SetPopoverDismiss(bool),
    DialogOpen(bool),
    DialogDismiss(DismissReason),
    SetDialogDismiss(bool),
    SetDialogOutside(bool),
    SetDialogSize(DialogSize),
    ShowActionToast,
    ShowDismissibleToast,
    ShowSimpleToast,
    Undo,
    ToastRemoved(ToastId, ToastEndReason),
    ClearToasts,
}

#[derive(Clone)]
struct State {
    popover_open: bool,
    popover_use_dismiss: bool,
    dialog_open: bool,
    dialog_use_dismiss: bool,
    dialog_outside: bool,
    dialog_size: DialogSize,
    log: Vec<String>,
}

impl State {
    fn new() -> Self {
        Self {
            popover_open: false,
            popover_use_dismiss: true,
            dialog_open: false,
            dialog_use_dismiss: true,
            dialog_outside: true,
            dialog_size: DialogSize::Sm,
            log: Vec::new(),
        }
    }
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Pressed => {}
        Msg::PopoverOpen(open) => {
            state.popover_open = open;
            state.log.push(format!("popover-open:{open}"));
        }
        Msg::PopoverDismiss(reason) => {
            state.popover_open = false;
            state
                .log
                .push(format!("popover-dismiss:{}", reason.as_str()));
        }
        Msg::SetPopoverDismiss(use_dismiss) => state.popover_use_dismiss = use_dismiss,
        Msg::DialogOpen(open) => {
            state.dialog_open = open;
            state.log.push(format!("dialog-open:{open}"));
        }
        Msg::DialogDismiss(reason) => {
            state.dialog_open = false;
            state
                .log
                .push(format!("dialog-dismiss:{}", reason.as_str()));
        }
        Msg::SetDialogDismiss(use_dismiss) => state.dialog_use_dismiss = use_dismiss,
        Msg::SetDialogOutside(allow) => state.dialog_outside = allow,
        Msg::SetDialogSize(size) => state.dialog_size = size,
        Msg::ShowActionToast => toast_state().push(
            Toast::success("已保存成功")
                .action("撤销", Msg::Undo)
                .dismissible(true),
        ),
        Msg::ShowDismissibleToast => {
            toast_state().push(Toast::info("有新的更新").dismissible(true));
        }
        Msg::ShowSimpleToast => toast_state().push(Toast::warning("网络不稳定")),
        Msg::Undo => state.log.push("toast-action:undo".to_owned()),
        Msg::ToastRemoved(id, reason) => {
            state
                .log
                .push(format!("toast-removed:{}:{}", id.value(), reason.as_str()));
        }
        Msg::ClearToasts => toast_state().clear(),
    }
}

fn view(state: &State) -> Element<Msg> {
    let background = Box::new()
        .out_of_flow(tokens::SPACE_0, tokens::SPACE_0)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .background(tokens::BG_CANVAS);
    let spacer = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_5))
        .height(SizeRule::fixed(tokens::SPACE_7));
    let tooltip = Tooltip::new(
        Button::primary("保存")
            .width(SizeRule::fixed(tokens::SPACE_10))
            .on_press(Msg::Pressed),
        "保存草稿",
    );
    let popover_trigger = Button::secondary("筛选")
        .width(SizeRule::fixed(tokens::SPACE_10))
        .on_press(Msg::Pressed);
    let mut popover = Popover::new(popover_trigger)
        .open(state.popover_open)
        .content(Text::body("按发件人筛选"))
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::Start,
        ))
        .dismiss_on_outside_press(true)
        .focus_content(false);
    popover = if state.popover_use_dismiss {
        popover.on_dismiss(Msg::PopoverDismiss)
    } else {
        popover.on_open_change(Msg::PopoverOpen)
    };
    let mut dialog = Dialog::new("删除这封邮件？")
        .open(state.dialog_open)
        .size(state.dialog_size)
        .dismiss_on_escape(true)
        .dismiss_on_outside_press(state.dialog_outside)
        .body(Text::body("删除后无法恢复。"));
    dialog = if state.dialog_use_dismiss {
        dialog.on_dismiss(Msg::DialogDismiss)
    } else {
        dialog.on_open_change(Msg::DialogOpen)
    };
    let toast_host = ToastHost::new(toast_state()).on_remove(Msg::ToastRemoved);
    let spinner = Spinner::new("加载中")
        .size(ControlSize::Md)
        .tone(StatusTone::Accent);
    let progress = Progress::new("上传进度")
        .value(0.5)
        .size(ControlSize::Md)
        .tone(StatusTone::Accent);

    HStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(background)
        .child(spacer)
        .child(tooltip)
        .child(popover)
        .child(dialog)
        .child(toast_host)
        .child(spinner)
        .child(progress)
        .into()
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

/// 读取 dp 坐标处的图像像素（UiScale::ONE 故 dp 与图像像素一一对应）。
fn probe(capture: &ViewCapture, dp_x: f64, dp_y: f64) -> [u8; 3] {
    let scale = f64::from(capture.geometry.ui_scale());
    let x = (dp_x * scale).round() as u32;
    let y = (dp_y * scale).round() as u32;
    pixel_rgb(&capture.image, x, y)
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

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.51
}

fn overlay_rect(capture: &ViewCapture, path: &str) -> Option<Rect> {
    capture
        .geometry
        .overlays()
        .iter()
        .find(|overlay| overlay.path == path)
        .map(|overlay| overlay.rect)
}

fn node_rect(capture: &ViewCapture, path: &str) -> Rect {
    capture
        .geometry
        .node(path)
        .unwrap_or_else(|| panic!("缺少几何路径 {path}"))
        .border_box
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

/// 悬停 Tooltip 到完整显示：重新“离开→悬停”，核对 399ms 未显示、400ms 到点登记、150ms 进场后可见；
/// 真实桌面指针事件清掉合成悬停时重试（最多 6 次）。返回进场完成后的捕获。
fn hover_tooltip_until_visible(
    session: &mut ViewSession<State, Msg>,
    away: (f64, f64),
    tip: (f64, f64),
) -> ViewCapture {
    for _ in 0..6 {
        session
            .run_script(
                &InputScript::new()
                    .move_to(away.0, away.1)
                    .move_to(tip.0, tip.1),
            )
            .expect("离开再悬停 Tooltip 触发者");
        let hovered = session.capture().expect("悬停后捕获");
        assert!(
            overlay_rect(&hovered, "root/2").is_none(),
            "悬停延迟未到不显示 Tooltip"
        );
        session
            .advance_clock(Duration::from_millis(399))
            .expect("推进 399ms");
        let still_delayed = session.capture().expect("399ms 捕获");
        assert!(
            overlay_rect(&still_delayed, "root/2").is_none(),
            "399ms 仍不显示（延迟 400ms）"
        );
        session
            .advance_clock(Duration::from_millis(1))
            .expect("推进到 400ms");
        let opening = session.capture().expect("Tooltip 打开首帧捕获");
        if overlay_rect(&opening, "root/2").is_none() {
            eprintln!("Tooltip 未在 400ms 登记（真实指针事件打断悬停），重新悬停重试");
            continue;
        }
        session
            .advance_clock(Duration::from_millis(150))
            .expect("推进 Tooltip 进场");
        let shown = session.capture().expect("Tooltip 显示捕获");
        if overlay_rect(&shown, "root/2").is_some() {
            return shown;
        }
        eprintln!("Tooltip 进场期间被真实指针事件隐藏，重新悬停重试");
    }
    panic!("Tooltip 显示重试耗尽（真实指针事件持续打断）");
}

#[test]
fn batch4_overlays_and_feedback_behave_over_real_window() {
    let theme = testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题");
    let canvas = rgb_of(&theme, tokens::BG_CANVAS);
    let accent = rgb_of(&theme, tokens::ACCENT_DEFAULT);
    let bg_subtle = rgb_of(&theme, tokens::BG_SUBTLE);
    let border_subtle = rgb_of(&theme, tokens::BORDER_SUBTLE);
    let overlay_surface = rgb_of(&theme, tokens::BG_OVERLAY);
    let modal_surface = rgb_of(&theme, tokens::BG_MODAL);
    let scrim_rgba = rgba_of(&theme, tokens::BG_SCRIM);
    let space10 = theme.snapshot().get(tokens::SPACE_10).dp();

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

    // ---- A. 基础层与静态反馈组件（Spinner/Progress） ----
    let initial = session.capture().expect("初始捕获");
    assert!(
        initial.geometry.overlays().is_empty(),
        "初始无浮层：{:?}",
        initial.geometry.overlays()
    );
    let viewport = node_rect(&initial, "/").size;
    let away_x = viewport.width * 0.2;
    let away_y = viewport.height * 0.55;
    assert_eq!(probe(&initial, away_x, away_y), canvas, "初始画布");
    // 浮层触发者占浮层节点同一槽位的内容段 `/c`（元素身份规则；与 overlays_wiring 的 `/2/c`、`/3/c` 同一约定）。
    let tooltip_trigger = node_rect(&initial, "/2/c");
    assert!(
        close(tooltip_trigger.origin.x, 16.0)
            && close(tooltip_trigger.origin.y, 0.0)
            && close(tooltip_trigger.size.width, 96.0)
            && close(tooltip_trigger.size.height, 32.0),
        "Tooltip 触发者应在 (16,0) 96×32：{tooltip_trigger:?}"
    );
    let popover_trigger = node_rect(&initial, "/3/c");
    assert!(
        close(popover_trigger.origin.x, 112.0)
            && close(popover_trigger.origin.y, 0.0)
            && close(popover_trigger.size.width, 96.0)
            && close(popover_trigger.size.height, 32.0),
        "Popover 触发者应在 (112,0) 96×32：{popover_trigger:?}"
    );
    // Spinner Md：20dp 圆环轨道（边框 2dp 低干扰轨道色 border.subtle）+ 4dp 中心点（强调色）
    // + 运行时叠加的旋转强调弧（相位 0 在右上象限，不覆盖左侧边框/中心/环内探针）。
    let ring = node_rect(&initial, "/6/c");
    assert!(
        close(ring.size.width, 20.0) && close(ring.size.height, 20.0),
        "Spinner Md 环 20dp：{ring:?}"
    );
    let dot = node_rect(&initial, "/6/c/0");
    assert!(
        close(dot.size.width, 4.0) && close(dot.size.height, 4.0),
        "Spinner 中心点 4dp：{dot:?}"
    );
    let ring_center = (ring.origin.x + 10.0, ring.origin.y + 10.0);
    assert!(
        close(ring_center.0, dot.origin.x + 2.0) && close(ring_center.1, dot.origin.y + 2.0),
        "Spinner 中心点居中：ring={ring:?} dot={dot:?}"
    );
    assert_eq!(
        probe(&initial, ring_center.0, ring_center.1),
        accent,
        "Spinner 中心点语气色"
    );
    assert_eq!(
        probe(&initial, ring.origin.x + 1.0, ring_center.1),
        border_subtle,
        "Spinner 圆环轨道边框（border.subtle）"
    );
    assert_eq!(
        probe(&initial, ring.origin.x + 5.0, ring_center.1),
        canvas,
        "Spinner 环内（点与边之间）为画布"
    );
    // Progress：Md 轨道 4dp（space.2）、宽 Fill 剩余；0.5 值为等宽两段（强调填充/轨道底色）。
    let track = node_rect(&initial, "/7/c/0");
    assert!(
        close(track.size.height, 4.0),
        "Progress Md 轨道 4dp：{track:?}"
    );
    assert!(
        close(track.origin.x, ring.origin.x + ring.size.width),
        "Progress 紧随 Spinner：track={track:?} ring={ring:?}"
    );
    assert!(
        close(track.size.width, viewport.width - track.origin.x),
        "Progress 轨道填满剩余宽度：{track:?} 视口 {viewport:?}"
    );
    let filled = node_rect(&initial, "/7/c/0/0");
    let rest = node_rect(&initial, "/7/c/0/1");
    assert!(
        close(filled.size.width, track.size.width / 2.0)
            && close(rest.size.width, track.size.width / 2.0),
        "0.5 值分为等宽两段：filled={filled:?} rest={rest:?} track={track:?}"
    );
    let mid_y = track.origin.y + track.size.height / 2.0;
    assert_eq!(
        probe(&initial, track.origin.x + track.size.width * 0.25, mid_y),
        accent,
        "进度 25% 处为强调填充"
    );
    assert_eq!(
        probe(&initial, track.origin.x + track.size.width * 0.75, mid_y),
        bg_subtle,
        "进度 75% 处为轨道底色"
    );

    // ---- B. Tooltip：悬停 400ms 延迟 → 进场 150ms → 墨迹 → Esc 立即隐藏 → 离开立即隐藏 ----
    // 真实桌面指针事件可能清掉合成悬停（真实窗口环境时序）；每次尝试重新“离开→悬停”并重新核对
    // 399ms 未到 / 400ms 到点 / 进场完成，重试耗尽才算失败。
    let tip_center = (
        tooltip_trigger.origin.x + tooltip_trigger.size.width / 2.0,
        tooltip_trigger.origin.y + tooltip_trigger.size.height / 2.0,
    );
    let tip_shown = hover_tooltip_until_visible(&mut session, (away_x, away_y), tip_center);
    let tip_rect = overlay_rect(&tip_shown, "root/2").expect("Tooltip 仍在");
    assert!(
        close(tip_rect.origin.y, tooltip_trigger.bottom() + 4.0),
        "Tooltip 位于触发者下方间距 4dp：{tip_rect:?}"
    );
    assert!(
        close(tip_rect.origin.x + tip_rect.size.width / 2.0, tip_center.0),
        "Tooltip 底部居中对齐触发者：{tip_rect:?}"
    );
    assert_eq!(
        probe(&tip_shown, tip_rect.origin.x + 5.0, tip_rect.origin.y + 5.0),
        overlay_surface,
        "Tooltip 表面（bg.overlay）"
    );
    let tip_ink = count_non_background(&tip_shown, tip_rect, overlay_surface, 24);
    assert!(tip_ink > 10, "Tooltip 内应有提示文本墨迹（{tip_ink} 像素）");
    let log_before_tip_escape = session.state().log.clone();
    session
        .run_script(&InputScript::new().key("escape"))
        .expect("Esc 隐藏 Tooltip");
    let tip_hidden = session.capture().expect("Esc 后捕获");
    assert_eq!(
        session.state().log,
        log_before_tip_escape,
        "隐藏 Tooltip 不产生消息"
    );
    assert!(
        overlay_rect(&tip_hidden, "root/2").is_none(),
        "Esc 立即隐藏 Tooltip"
    );
    assert_eq!(
        probe(
            &tip_hidden,
            tip_rect.origin.x + tip_rect.size.width / 2.0,
            tip_rect.origin.y + tip_rect.size.height / 2.0
        ),
        canvas,
        "Tooltip 隐藏后恢复画布"
    );
    // 离开触发者解除抑制 → 再次悬停 → 延迟后显示 → 离开立即隐藏。
    let tip_again = hover_tooltip_until_visible(&mut session, (away_x, away_y), tip_center);
    assert!(
        overlay_rect(&tip_again, "root/2").is_some(),
        "再次悬停后 Tooltip 显示"
    );
    session
        .run_script(&InputScript::new().move_to(away_x, away_y))
        .expect("离开触发者");
    let tip_left = session.capture().expect("离开后捕获");
    assert!(
        overlay_rect(&tip_left, "root/2").is_none(),
        "离开触发者立即隐藏 Tooltip"
    );

    // ---- C. Popover：打开 → 外部点击 on_dismiss(OutsidePress) 唯一消息 → 退场移除 → on_open_change 协议 ----
    session.sender().send(Msg::PopoverOpen(true));
    let pop_open = session.capture().expect("Popover 打开首帧");
    assert_eq!(
        session.state().log,
        vec!["popover-open:true".to_owned()],
        "打开日志"
    );
    let popover_rect = overlay_rect(&pop_open, "root/3").expect("Popover 应已登记");
    assert!(
        close(popover_rect.origin.x, 112.0) && close(popover_rect.origin.y, 36.0),
        "Popover Bottom/Start 定位 (112,36)：{popover_rect:?}"
    );
    let pop_surface = (
        popover_rect.origin.x + popover_rect.size.width / 2.0,
        popover_rect.bottom() - 4.0,
    );
    assert_eq!(
        probe(&pop_open, pop_surface.0, pop_surface.1),
        canvas,
        "Popover 进场首帧不可见"
    );
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Popover 进场");
    let pop_entered = session.capture().expect("Popover 进场完成");
    assert_eq!(
        probe(&pop_entered, pop_surface.0, pop_surface.1),
        overlay_surface,
        "Popover 表面（bg.overlay）"
    );
    assert_eq!(
        overlay_rect(&pop_entered, "root/3"),
        Some(popover_rect),
        "Popover 矩形稳定"
    );
    let pop_ink = count_non_background(&pop_entered, popover_rect, overlay_surface, 24);
    assert!(pop_ink > 10, "Popover 内应有内容文本墨迹（{pop_ink} 像素）");
    session
        .run_script(&InputScript::new().click(away_x, away_y))
        .expect("Popover 外部点击");
    assert!(
        session
            .state()
            .log
            .contains(&"popover-dismiss:outside-press".to_owned()),
        "外部点击原因：{:?}",
        session.state().log
    );
    assert!(!session.state().popover_open, "外部点击让父层关闭 Popover");
    assert_eq!(
        session
            .state()
            .log
            .iter()
            .filter(|line| line.starts_with("popover-dismiss"))
            .count(),
        1,
        "同一次关闭只发一条消息"
    );
    let pop_closing = session.capture().expect("Popover Closing 捕获");
    assert_eq!(
        overlay_rect(&pop_closing, "root/3"),
        Some(popover_rect),
        "Closing 期间仍绘制"
    );
    session
        .advance_clock(Duration::from_millis(100))
        .expect("推进 Popover 退场");
    let pop_gone = session.capture().expect("Popover 移除后捕获");
    assert!(
        overlay_rect(&pop_gone, "root/3").is_none(),
        "退场结束应移除"
    );
    assert_eq!(
        probe(&pop_gone, pop_surface.0, pop_surface.1),
        canvas,
        "Popover 移除后恢复画布"
    );
    // 无 on_dismiss：关闭请求走 on_open_change(false)。
    session.sender().send(Msg::SetPopoverDismiss(false));
    let _ = session.capture().expect("切换关闭协议");
    session.sender().send(Msg::PopoverOpen(true));
    let _ = session.capture().expect("重开 Popover 首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Popover 重开进场");
    let pop_reopened = session.capture().expect("Popover 重开后捕获");
    assert_eq!(
        overlay_rect(&pop_reopened, "root/3"),
        Some(popover_rect),
        "重开后矩形一致"
    );
    let dismiss_before = session
        .state()
        .log
        .iter()
        .filter(|line| line.starts_with("popover-dismiss"))
        .count();
    session
        .run_script(&InputScript::new().click(away_x, away_y))
        .expect("Popover 外部点击（on_open_change）");
    assert!(
        session
            .state()
            .log
            .contains(&"popover-open:false".to_owned()),
        "未设 on_dismiss 时关闭发 on_open_change(false)：{:?}",
        session.state().log
    );
    assert_eq!(
        session
            .state()
            .log
            .iter()
            .filter(|line| line.starts_with("popover-dismiss"))
            .count(),
        dismiss_before,
        "不额外发 on_dismiss"
    );
    assert!(!session.state().popover_open, "父层写回 open=false");
    session
        .advance_clock(Duration::from_millis(100))
        .expect("推进 Popover 第二次退场");
    let pop_gone2 = session.capture().expect("Popover 第二次移除后捕获");
    assert!(
        overlay_rect(&pop_gone2, "root/3").is_none(),
        "第二次退场移除"
    );

    // ---- D. Dialog：Sm 宽度/安全区居中/Esc on_dismiss → on_open_change → Md 遮罩策略 → Lg 宽度 ----
    // D1：on_dismiss + Esc，Sm 档。
    session.sender().send(Msg::DialogOpen(true));
    let _ = session.capture().expect("Dialog 打开首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Dialog 进场");
    let dlg_entered = session.capture().expect("Dialog 进场完成捕获");
    let sm_rect = overlay_rect(&dlg_entered, "root/4").expect("Dialog 应已登记");
    assert!(
        close(sm_rect.size.width, 3.0 * space10 + 24.0),
        "Sm 宽度 = 3×space.10 + 浮层内边距 24dp：{sm_rect:?} space.10={space10}"
    );
    let expected_x = 16.0 + (viewport.width - 32.0 - sm_rect.size.width) / 2.0;
    let expected_y = 16.0 + (viewport.height - 32.0 - sm_rect.size.height) / 2.0;
    assert!(
        close(sm_rect.origin.x, expected_x) && close(sm_rect.origin.y, expected_y),
        "Dialog 应在安全区居中：期望 ({expected_x},{expected_y})，实际 {sm_rect:?}"
    );
    assert_eq!(
        probe(
            &dlg_entered,
            sm_rect.origin.x + sm_rect.size.width / 2.0,
            sm_rect.bottom() - 8.0
        ),
        modal_surface,
        "Dialog 表面（elevation.modal 配对 bg.modal）"
    );
    assert_rgb_near(
        probe(&dlg_entered, away_x, away_y),
        over_srgb(canvas, scrim_rgba),
        3,
        "遮罩叠在画布上的 sRGB source-over 颜色",
    );
    let log_before_esc = session.state().log.clone();
    session
        .run_script(&InputScript::new().key("escape"))
        .expect("Esc 关闭 Dialog");
    assert!(
        session
            .state()
            .log
            .contains(&"dialog-dismiss:escape".to_owned()),
        "Esc 关闭原因：{:?}",
        session.state().log
    );
    assert_eq!(
        session.state().log.len(),
        log_before_esc.len() + 1,
        "Esc 只新增一条关闭消息"
    );
    assert!(!session.state().dialog_open, "Esc 后父层关闭 Dialog");
    let dlg_closing = session.capture().expect("Dialog Closing 捕获");
    assert_eq!(
        overlay_rect(&dlg_closing, "root/4"),
        Some(sm_rect),
        "Dialog Closing 仍绘制"
    );
    session
        .advance_clock(Duration::from_millis(100))
        .expect("推进 Dialog 退场");
    let dlg_gone = session.capture().expect("Dialog 移除后捕获");
    assert!(
        overlay_rect(&dlg_gone, "root/4").is_none(),
        "Dialog 退场结束移除"
    );
    assert_eq!(
        probe(&dlg_gone, away_x, away_y),
        canvas,
        "遮罩移除后恢复画布"
    );
    assert!(
        dlg_gone.geometry.overlays().is_empty(),
        "Dialog 移除后无浮层：{:?}",
        dlg_gone.geometry.overlays()
    );
    // D2：无 on_dismiss，Esc 走 on_open_change(false)。
    session.sender().send(Msg::SetDialogDismiss(false));
    session.sender().send(Msg::DialogOpen(true));
    let _ = session.capture().expect("Dialog 二次打开首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Dialog 二次进场");
    let dlg_opened2 = session.capture().expect("Dialog 二次进场完成");
    assert!(
        overlay_rect(&dlg_opened2, "root/4").is_some(),
        "Dialog 再次登记"
    );
    let dismiss_before = session
        .state()
        .log
        .iter()
        .filter(|line| line.starts_with("dialog-dismiss"))
        .count();
    session
        .run_script(&InputScript::new().key("escape"))
        .expect("Esc 关闭 Dialog（on_open_change）");
    assert!(
        session
            .state()
            .log
            .contains(&"dialog-open:false".to_owned()),
        "未设 on_dismiss 时发 on_open_change(false)：{:?}",
        session.state().log
    );
    assert_eq!(
        session
            .state()
            .log
            .iter()
            .filter(|line| line.starts_with("dialog-dismiss"))
            .count(),
        dismiss_before,
        "不额外发 on_dismiss"
    );
    assert!(!session.state().dialog_open, "父层写回 open=false");
    session
        .advance_clock(Duration::from_millis(100))
        .expect("推进 Dialog 二次退场");
    let dlg_gone2 = session.capture().expect("Dialog 二次移除后捕获");
    assert!(
        overlay_rect(&dlg_gone2, "root/4").is_none(),
        "Dialog 二次退场移除"
    );
    // D3：Md 宽度 + 遮罩点击禁用（不关闭、不发消息）→ Esc 关闭。
    // 注：运行时的 dismiss_on_outside_press / dismiss_on_escape 选项在浮层打开时捕获；打开期间改属性
    // 不生效，需关闭重开（组件属性由父层传回；真实窗口按先关后改验证）。
    session.sender().send(Msg::SetDialogDismiss(true));
    session.sender().send(Msg::SetDialogOutside(false));
    session.sender().send(Msg::SetDialogSize(DialogSize::Md));
    session.sender().send(Msg::DialogOpen(true));
    let _ = session.capture().expect("Dialog 三次打开首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Dialog 三次进场");
    let dlg_opened3 = session.capture().expect("Dialog 三次进场完成");
    let md_rect = overlay_rect(&dlg_opened3, "root/4").expect("Md Dialog 几何");
    assert!(
        close(md_rect.size.width, 4.0 * space10 + 24.0),
        "Md 宽度 = 4×space.10 + 24dp：{md_rect:?}"
    );
    let log_before_mask = session.state().log.clone();
    session
        .run_script(&InputScript::new().click(away_x, away_y))
        .expect("点击遮罩（dismiss_on_outside_press=false）");
    assert_eq!(
        session.state().log,
        log_before_mask,
        "禁用外部点击时不产生消息"
    );
    assert!(session.state().dialog_open, "禁用外部点击时保持打开");
    let after_mask = session.capture().expect("遮罩点击后捕获");
    assert_eq!(
        overlay_rect(&after_mask, "root/4"),
        Some(md_rect),
        "遮罩点击后 Dialog 仍在"
    );
    session
        .run_script(&InputScript::new().key("escape"))
        .expect("Esc 关闭 Md Dialog");
    assert!(
        session
            .state()
            .log
            .contains(&"dialog-dismiss:escape".to_owned()),
        "Md Esc 关闭原因：{:?}",
        session.state().log
    );
    session
        .advance_clock(Duration::from_millis(100))
        .expect("推进 Dialog 三次退场");
    let dlg_gone3 = session.capture().expect("Dialog 三次移除后捕获");
    assert!(
        overlay_rect(&dlg_gone3, "root/4").is_none(),
        "Dialog 三次退场移除"
    );
    // D3b：关闭后改为允许遮罩点击（选项在打开时捕获，重开后生效）→ 遮罩点击按 OutsidePress 关闭。
    session.sender().send(Msg::SetDialogOutside(true));
    let _ = session.capture().expect("允许外部点击后捕获");
    session.sender().send(Msg::DialogOpen(true));
    let _ = session.capture().expect("允许遮罩点击的 Dialog 打开首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进允许遮罩点击的 Dialog 进场");
    let dlg_opened3b = session.capture().expect("允许遮罩点击的 Dialog 进场完成");
    assert_eq!(
        overlay_rect(&dlg_opened3b, "root/4"),
        Some(md_rect),
        "重开后 Md 矩形一致"
    );
    let log_before_click = session.state().log.clone();
    session
        .run_script(&InputScript::new().click(away_x, away_y))
        .expect("点击遮罩（允许）");
    assert!(
        session
            .state()
            .log
            .contains(&"dialog-dismiss:outside-press".to_owned()),
        "外部点击原因：{:?}",
        session.state().log
    );
    assert_eq!(
        session.state().log.len(),
        log_before_click.len() + 1,
        "遮罩点击只发一条关闭消息"
    );
    assert!(!session.state().dialog_open, "允许外部点击时关闭 Dialog");
    session
        .advance_clock(Duration::from_millis(100))
        .expect("推进遮罩点击后的 Dialog 退场");
    let dlg_gone3b = session.capture().expect("遮罩点击后移除捕获");
    assert!(
        overlay_rect(&dlg_gone3b, "root/4").is_none(),
        "遮罩点击后 Dialog 移除"
    );
    // D4：Lg 宽度最大；Esc 关闭。
    session.sender().send(Msg::SetDialogSize(DialogSize::Lg));
    session.sender().send(Msg::DialogOpen(true));
    let _ = session.capture().expect("Lg 打开首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Lg 进场");
    let dlg_opened4 = session.capture().expect("Lg 进场完成");
    let lg_rect = overlay_rect(&dlg_opened4, "root/4").expect("Lg Dialog 几何");
    assert!(
        close(lg_rect.size.width, 5.0 * space10 + 24.0),
        "Lg 宽度 = 5×space.10 + 24dp：{lg_rect:?}"
    );
    assert!(
        lg_rect.size.width > md_rect.size.width && md_rect.size.width > sm_rect.size.width,
        "宽度档递增：Sm={sm_rect:?} Md={md_rect:?} Lg={lg_rect:?}"
    );
    session
        .run_script(&InputScript::new().key("escape"))
        .expect("Esc 关闭 Lg Dialog");
    assert!(
        session
            .state()
            .log
            .contains(&"dialog-dismiss:escape".to_owned()),
        "Lg Esc 关闭原因：{:?}",
        session.state().log
    );
    session
        .advance_clock(Duration::from_millis(100))
        .expect("推进 Lg 退场");
    let dlg_gone4 = session.capture().expect("Lg 移除后捕获");
    assert!(
        dlg_gone4.geometry.overlays().is_empty(),
        "Dialog 全部移除：{:?}",
        dlg_gone4.geometry.overlays()
    );

    // ---- E. ToastHost：push → 显示 → 动作/关闭/超时/clear → on_remove ----
    // 动作 + 关闭按钮 Toast（id=1）：点动作 → 动作消息先于 ActionTriggered 移除。
    session.sender().send(Msg::ShowActionToast);
    let _ = session.capture().expect("投递动作 Toast 首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进动作 Toast 进场");
    let action_toast = session.capture().expect("动作 Toast 显示捕获");
    let first_rect = overlay_rect(&action_toast, "toast-item:1").expect("Toast 1 几何");
    assert!(
        close(first_rect.right(), viewport.width - 16.0)
            && close(first_rect.bottom(), viewport.height - 16.0),
        "Toast 在 bottom-end 安全区 16dp：{first_rect:?}，视口 {viewport:?}"
    );
    let first_surface = (
        first_rect.origin.x + first_rect.size.width / 2.0,
        first_rect.bottom() - 4.0,
    );
    assert_eq!(
        probe(&action_toast, first_surface.0, first_surface.1),
        overlay_surface,
        "Toast 表面（bg.overlay）"
    );
    let toast_ink = count_non_background(&action_toast, first_rect, overlay_surface, 24);
    assert!(
        toast_ink > 20,
        "Toast 内应有消息文本墨迹（{toast_ink} 像素）"
    );
    let action_center = (
        first_rect.origin.x + 12.0 + 32.0,
        first_rect.bottom() - 12.0 - 14.0,
    );
    session
        .run_script(&InputScript::new().click(action_center.0, action_center.1))
        .expect("点击 Toast 动作按钮");
    assert!(
        session
            .state()
            .log
            .contains(&"toast-action:undo".to_owned()),
        "动作按钮立即发动作消息：{:?}",
        session.state().log
    );
    assert!(
        !session
            .state()
            .log
            .iter()
            .any(|line| line.starts_with("toast-removed:1")),
        "动作后先退场，退场完成前不通知 Removed：{:?}",
        session.state().log
    );
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进动作 Toast 退场");
    let after_action = session.capture().expect("动作后移除捕获");
    let action_index = session
        .state()
        .log
        .iter()
        .position(|line| line == "toast-action:undo")
        .expect("动作消息存在");
    let removed_index = session
        .state()
        .log
        .iter()
        .position(|line| line == "toast-removed:1:action-triggered")
        .expect("ActionTriggered 移除通知存在");
    assert!(
        action_index < removed_index,
        "动作消息先于移除消息：{:?}",
        session.state().log
    );
    assert!(
        overlay_rect(&after_action, "toast-item:1").is_none(),
        "动作后 Toast 1 移除"
    );
    // 可关闭 Toast（id=2）：点关闭按钮 → Dismissed，不触发动作消息。
    session.sender().send(Msg::ShowDismissibleToast);
    let _ = session.capture().expect("投递关闭 Toast 首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进关闭 Toast 进场");
    let dismiss_toast = session.capture().expect("关闭 Toast 显示捕获");
    let second_rect = overlay_rect(&dismiss_toast, "toast-item:2").expect("Toast 2 几何");
    let close_center = (second_rect.right() - 24.0, second_rect.origin.y + 24.0);
    let action_before = session
        .state()
        .log
        .iter()
        .filter(|line| *line == "toast-action:undo")
        .count();
    session
        .run_script(&InputScript::new().click(close_center.0, close_center.1))
        .expect("点击 Toast 关闭按钮");
    let action_after = session
        .state()
        .log
        .iter()
        .filter(|line| *line == "toast-action:undo")
        .count();
    assert_eq!(action_after, action_before, "关闭按钮不触发动作消息");
    assert!(
        !session
            .state()
            .log
            .iter()
            .any(|line| line.starts_with("toast-removed:2")),
        "关闭按钮先进入退场：{:?}",
        session.state().log
    );
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进关闭 Toast 退场");
    let after_close = session.capture().expect("关闭后移除捕获");
    assert!(
        session
            .state()
            .log
            .contains(&"toast-removed:2:dismissed".to_owned()),
        "关闭按钮按 Dismissed 通知：{:?}",
        session.state().log
    );
    assert!(
        overlay_rect(&after_close, "toast-item:2").is_none(),
        "关闭后 Toast 2 移除"
    );
    // 无动作 Toast（id=3）：4s 超时 → Removed(Timeout)。
    session.sender().send(Msg::ShowSimpleToast);
    let _ = session.capture().expect("投递超时 Toast 首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进超时 Toast 进场");
    let simple_toast = session.capture().expect("超时 Toast 显示捕获");
    assert!(
        overlay_rect(&simple_toast, "toast-item:3").is_some(),
        "Toast 3 应显示"
    );
    session
        .advance_clock(Duration::from_millis(3800))
        .expect("推进 3.8s");
    let still_shown = session.capture().expect("3.8s 后捕获");
    assert!(
        overlay_rect(&still_shown, "toast-item:3").is_some(),
        "剩余时长未到仍可见"
    );
    assert!(
        !session
            .state()
            .log
            .iter()
            .any(|line| line.starts_with("toast-removed:3")),
        "未到 4s 不通知移除：{:?}",
        session.state().log
    );
    session
        .advance_clock(Duration::from_millis(100))
        .expect("推进到超时");
    let timing_out = session.capture().expect("超时退场捕获");
    assert!(
        overlay_rect(&timing_out, "toast-item:3").is_some(),
        "超时后进入退场仍绘制"
    );
    assert!(
        !session
            .state()
            .log
            .iter()
            .any(|line| line.starts_with("toast-removed:3")),
        "退场完成前不通知 Removed：{:?}",
        session.state().log
    );
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进超时 Toast 退场");
    let toast_gone = session.capture().expect("超时移除后捕获");
    assert!(
        session
            .state()
            .log
            .contains(&"toast-removed:3:timeout".to_owned()),
        "超时按 Timeout 通知：{:?}",
        session.state().log
    );
    assert!(
        overlay_rect(&toast_gone, "toast-item:3").is_none(),
        "超时 Toast 移除"
    );
    assert_eq!(
        probe(&toast_gone, first_surface.0, first_surface.1),
        canvas,
        "Toast 移除后恢复画布"
    );
    // 宿主清理（id=4）：clear() 立即按 HostCleared 移除并通知。
    session.sender().send(Msg::ShowSimpleToast);
    let _ = session.capture().expect("投递待清理 Toast 首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进待清理 Toast 进场");
    let fourth_toast = session.capture().expect("待清理 Toast 显示捕获");
    let fourth_rect = overlay_rect(&fourth_toast, "toast-item:4").expect("Toast 4 几何");
    assert!(fourth_rect.size.width > 0.0, "Toast 4 有尺寸");
    session.sender().send(Msg::ClearToasts);
    let cleared = session.capture().expect("清理后捕获");
    assert!(
        session
            .state()
            .log
            .contains(&"toast-removed:4:host-cleared".to_owned()),
        "宿主清理按 HostCleared 通知：{:?}",
        session.state().log
    );
    assert!(
        cleared.geometry.overlays().is_empty(),
        "全部 Toast 移除后无浮层：{:?}",
        cleared.geometry.overlays()
    );
    assert_eq!(
        probe(&cleared, first_surface.0, first_surface.1),
        canvas,
        "清理后恢复画布"
    );
}
