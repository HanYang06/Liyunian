//! 动效与反馈收尾真实窗口行为测试（全动效；`ReducedMotion::Full`）：
//! - Spinner/Progress 不定进度：受控时钟推进 60ms（240ms 周期的 1/4）后动画区域像素改变，推进满一周期回到
//!   同一画面（相位 0）；
//! - TextArea 内部滚动：AutoGrow 超过最大行数后输入叶/控件外框高度固定不变；滚轮改变内容区域像素、滚回
//!   顶部恢复；聚焦后 Ctrl+End 光标跟随滚动；
//! - Toast 按钮：悬停/按下状态层按 `fast`（90ms）过渡（半程既非静止底色也非终态，证明非二值）；按下不激活，
//!   命中区内释放激活一次；拖出/按钮外释放取消且不激活；空格键键盘激活与指针一致、只发一次动作消息。
//!
//! 一个测试二进制只启动一次 GPUI 应用：全部场景在同一 `ViewSession` 内顺序执行。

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
    ControlSize, Element, HStack, Progress, SizeRule, Spinner, StatusTone, TextArea,
    TextAreaHeight, TextInputState, Toast, ToastEndReason, ToastHost, ToastHostState, ToastId,
    tokens,
};
use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::geometry::Rect;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::{NodeSnapshot, PixelBounds, Role, Snapshot};
use gelv_ui::testing::{self, CapturedImage, InputScript, ViewCapture, ViewSession};
use gelv_ui::{Frame, ManualClock, MessageSender, Theme, UiScale};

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
    SetText(String),
    ShowToast,
    Undo,
    ToastRemoved(ToastId, ToastEndReason),
}

#[derive(Clone)]
struct State {
    input: TextInputState,
    log: Vec<String>,
}

impl State {
    fn new() -> Self {
        Self {
            input: TextInputState::multiline(),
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
        Msg::SetText(text) => state.input.set_text(&text),
        Msg::ShowToast => toast_state().push(
            Toast::success("已保存成功")
                .action("撤销", Msg::Undo)
                .dismissible(true),
        ),
        Msg::Undo => state.log.push("toast-action:undo".to_owned()),
        Msg::ToastRemoved(id, reason) => {
            state
                .log
                .push(format!("toast-removed:{}:{}", id.value(), reason.as_str()));
        }
    }
}

fn view(state: &State) -> Element<Msg> {
    let spinner = Spinner::new("加载中")
        .size(ControlSize::Md)
        .tone(StatusTone::Accent);
    let progress = Progress::new("上传进度")
        .indeterminate(true)
        .size(ControlSize::Md)
        .tone(StatusTone::Accent);
    let area =
        TextArea::<Msg>::new("正文", state.input.clone()).height(TextAreaHeight::auto_grow(2, 4));
    let host = ToastHost::new(toast_state()).on_remove(Msg::ToastRemoved);
    Frame::<Msg>::column()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .padding(tokens::SPACE_4)
        .gap(tokens::SPACE_4)
        .background(tokens::BG_CANVAS)
        .child(
            HStack::<Msg>::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .gap(tokens::SPACE_4)
                .child(spinner)
                .child(progress),
        )
        .child(area)
        .child(host)
        .into()
}

fn theme() -> Theme {
    testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题")
}

fn rgb(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

fn rgba(theme: &Theme, token: Token<Color>) -> [f64; 4] {
    let color = theme.snapshot().get(token);
    [color.r(), color.g(), color.b(), color.a()]
}

/// sRGB 编码值上的 source-over：前景叠在不透明底色上。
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

fn node_rect(capture: &ViewCapture, path: &str) -> Rect {
    capture
        .geometry
        .node(path)
        .unwrap_or_else(|| panic!("缺少几何路径 {path}"))
        .border_box
}

fn overlay_rect(capture: &ViewCapture, path: &str) -> Option<Rect> {
    capture
        .geometry
        .overlays()
        .iter()
        .find(|overlay| overlay.path == path)
        .map(|overlay| overlay.rect)
}

fn by_name<'a>(snapshot: &'a Snapshot, role: Role, name: &str) -> &'a NodeSnapshot {
    snapshot
        .nodes()
        .iter()
        .find(|node| node.role == role && node.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("缺少 {role:?} 节点「{name}」"))
}

fn bounds_of(node: &NodeSnapshot) -> PixelBounds {
    node.bounds
        .unwrap_or_else(|| panic!("节点 {:?} 没有 bounds", node.name))
}

/// 两幅图在给定 dp 矩形内是否有任何像素不同。
fn region_differs(left: &CapturedImage, right: &CapturedImage, rect: Rect, scale: f64) -> bool {
    let x0 = (rect.origin.x * scale).round().max(0.0) as u32;
    let y0 = (rect.origin.y * scale).round().max(0.0) as u32;
    let x1 = ((rect.origin.x + rect.size.width) * scale).round() as u32;
    let y1 = ((rect.origin.y + rect.size.height) * scale).round() as u32;
    for y in y0..y1.min(left.height()) {
        for x in x0..x1.min(left.width()) {
            if pixel_rgb(left, x, y) != pixel_rgb(right, x, y) {
                return true;
            }
        }
    }
    false
}

/// 两幅图在给定 dp 矩形内是否逐像素相同。
fn region_same(left: &CapturedImage, right: &CapturedImage, rect: Rect, scale: f64) -> bool {
    !region_differs(left, right, rect, scale)
}

const BLANK: (f64, f64) = (1200.0, 700.0);

#[test]
fn motion_and_feedback_behave_over_real_window() {
    let host_theme = theme();
    let line_height = gelv_ui::typography::resolve_text_style(
        &host_theme,
        gelv_ui::TextRole::Body,
        gelv_ui::TextTone::Primary,
    )
    .line_height;
    let overlay_surface = rgb(&host_theme, tokens::BG_OVERLAY);
    let bg_subtle = rgb(&host_theme, tokens::BG_SUBTLE);
    let accent = rgb(&host_theme, tokens::ACCENT_DEFAULT);
    let state_hover = rgba(&host_theme, tokens::STATE_HOVER);
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        host_theme.clone(),
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::clone(&clock),
        State::new(),
        view,
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");

    // ---- A. Spinner / Progress 不定进度：受控时钟驱动的相位与静态/循环端点 ---- =>
    let initial = session.capture().expect("初始捕获");
    let scale = f64::from(initial.geometry.ui_scale());
    let spinner_rect = node_rect(&initial, "/0/0/c");
    let progress_track = node_rect(&initial, "/0/1/c/0");
    assert!(
        (spinner_rect.size.width - 20.0).abs() < 0.51
            && (spinner_rect.size.height - 20.0).abs() < 0.51,
        "Spinner Md 环 20dp：{spinner_rect:?}"
    );
    assert!(
        (progress_track.size.height - 4.0).abs() < 0.51,
        "Progress Md 轨道 4dp：{progress_track:?}"
    );
    let initial_snapshot = initial.semantics.as_ref().expect("初始语义快照");
    assert!(
        by_name(initial_snapshot, Role::Progress, "加载中")
            .states
            .busy,
        "Spinner 的 Role::Progress 节点带 busy 状态"
    );
    assert!(
        !by_name(initial_snapshot, Role::Progress, "上传进度")
            .states
            .busy,
        "Progress 节点不写 busy"
    );
    // 相位 0：Spinner 旋转弧在右上象限、Progress 不定段在左端 1/3（与静态分段一致）。
    let mid_y = progress_track.origin.y + progress_track.size.height / 2.0;
    assert_eq!(
        probe(
            &initial,
            progress_track.origin.x + progress_track.size.width * 0.10,
            mid_y
        ),
        accent,
        "不定进度相位 0 左端强调段"
    );
    assert_eq!(
        probe(
            &initial,
            progress_track.origin.x + progress_track.size.width * 0.80,
            mid_y
        ),
        bg_subtle,
        "不定进度相位 0 右侧轨道底色"
    );
    // 60ms = 240ms（motion.duration.slow）的 1/4：两个动画区域都改变像素。
    session
        .advance_clock(Duration::from_millis(60))
        .expect("推进 60ms");
    let quarter = session.capture().expect("60ms 捕获");
    assert!(
        region_differs(&initial.image, &quarter.image, spinner_rect, scale),
        "Spinner 弧段随相位旋转（60ms 后区域像素改变）"
    );
    assert!(
        region_differs(&initial.image, &quarter.image, progress_track, scale),
        "Progress 不定段随相位滑动（60ms 后轨道像素改变）"
    );
    // 再推进 180ms（共 240ms = 一周期）：相位回到 0，两个区域逐像素恢复。
    session
        .advance_clock(Duration::from_millis(180))
        .expect("推进到 240ms");
    let full_cycle = session.capture().expect("240ms 捕获");
    assert!(
        region_same(&initial.image, &full_cycle.image, spinner_rect, scale),
        "Spinner 一周期后回到相位 0 的同一画面"
    );
    assert!(
        region_same(&initial.image, &full_cycle.image, progress_track, scale),
        "Progress 不定段一周期后回到相位 0"
    );

    // ---- B. TextArea 内部滚动：高度不随内容增长、滚轮/光标跟随改变内容区域像素 ---- =>
    let empty = session.capture().expect("空文本域捕获");
    let empty_leaf = bounds_of(by_name(
        empty.semantics.as_ref().expect("语义快照"),
        Role::MultilineTextInput,
        "正文",
    ));
    assert!(
        (empty_leaf.height - 2.0 * line_height).abs() < 1.0,
        "AutoGrow(2,4) 空内容按最小 2 行：{}",
        empty_leaf.height
    );
    let empty_control = node_rect(&empty, "/1/1");
    assert!(
        (empty_control.size.height - (2.0 * line_height + 10.0)).abs() < 1.0,
        "初始外框高 = 2 行输入叶 + 上下 padding/边框：{}",
        empty_control.size.height
    );
    // 写入 8 行：输入叶夹到最大 4 行，外框高度保持 4 行 + 10dp（不随内容继续增长）。
    session
        .sender()
        .send(Msg::SetText("一\n二\n三\n四\n五\n六\n七\n八".to_owned()));
    let filled = session.capture().expect("写入 8 行后捕获");
    let filled_snapshot = filled.semantics.clone().expect("语义快照");
    let filled_leaf = bounds_of(by_name(&filled_snapshot, Role::MultilineTextInput, "正文"));
    assert!(
        (filled_leaf.height - 4.0 * line_height).abs() < 1.0,
        "AutoGrow(2,4) 8 行内容夹到最大 4 行：{}",
        filled_leaf.height
    );
    let filled_control = node_rect(&filled, "/1/1");
    assert!(
        (filled_control.size.height - (4.0 * line_height + 10.0)).abs() < 1.0,
        "8 行内容外框高 = 4 行 + padding/边框（不随内容增长）：{}",
        filled_control.size.height
    );
    assert_eq!(
        session.state().input.text(),
        "一\n二\n三\n四\n五\n六\n七\n八"
    );
    // 文本输入可交互区域：语义 bounds（物理像素）→ dp 矩形（与控件外框内边距内缩 4dp 对应）。
    let content_rect = Rect::new(
        filled_leaf.x / scale,
        filled_leaf.y / scale,
        filled_leaf.width / scale,
        filled_leaf.height / scale,
    );
    let center_x = content_rect.origin.x + content_rect.size.width / 2.0;
    let center_y = content_rect.origin.y + content_rect.size.height / 2.0;
    // 初始显示前 4 行（顶部）；滚轮向下 4 行 → 内容区域像素改变；向上滚回 → 恢复顶部画面。
    let parked = {
        session
            .run_script(&InputScript::new().move_to(BLANK.0, BLANK.1))
            .expect("移开指针");
        session.capture().expect("顶部画面捕获")
    };
    session
        .run_script(&InputScript::new().scroll(center_x, center_y, 4.0 * line_height))
        .expect("滚轮向下滚动文本域内部");
    let scrolled = session.capture().expect("内部滚动后捕获");
    assert!(
        region_differs(&parked.image, &scrolled.image, content_rect, scale),
        "滚轮滚动文本域内部改变可见文本像素"
    );
    assert!(
        (node_rect(&scrolled, "/1/1").size.height - filled_control.size.height).abs() < 0.01,
        "内部滚动不改变外框高度"
    );
    session
        .run_script(&InputScript::new().scroll(center_x, center_y, -8.0 * line_height))
        .expect("滚轮向上滚回顶部");
    let back_top = session.capture().expect("滚回顶部捕获");
    assert!(
        region_same(&parked.image, &back_top.image, content_rect, scale),
        "滚回顶部恢复原画面（内容偏移回到 0）"
    );
    // 光标跟随：点击聚焦后 Ctrl+End 到文末，内部滚动让末行可见（内容区域像素改变，外框高度不变）。
    session
        .run_script(&InputScript::new().click(center_x, center_y))
        .expect("点击聚焦文本域");
    session
        .run_script(&InputScript::new().key("ctrl-end"))
        .expect("Ctrl+End 到文末");
    let caret_end = session.capture().expect("光标跟随后捕获");
    assert!(
        region_differs(&parked.image, &caret_end.image, content_rect, scale),
        "Ctrl+End 后内部滚动显示末行（区域像素改变）"
    );
    assert!(
        (node_rect(&caret_end, "/1/1").size.height - filled_control.size.height).abs() < 0.01,
        "光标跟随滚动不改变外框高度"
    );
    let after_type = session.state().input.text();
    assert_eq!(after_type, "一\n二\n三\n四\n五\n六\n七\n八");

    // ---- C. Toast 按钮：状态层过渡非二值、释放激活一次、拖出取消、键盘一致 ---- =>
    session.sender().send(Msg::ShowToast);
    let _ = session.capture().expect("投递 Toast 首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Toast 进场");
    let shown = session.capture().expect("Toast 显示捕获");
    let toast_rect = overlay_rect(&shown, "toast-item:1").expect("Toast 1 几何");
    let action_rect = Rect::new(
        toast_rect.origin.x + 12.0,
        toast_rect.bottom() - 12.0 - 28.0,
        64.0,
        28.0,
    );
    let action_center = (
        action_rect.origin.x + action_rect.size.width / 2.0,
        action_rect.origin.y + action_rect.size.height / 2.0,
    );
    // 按钮底部（动作标签文字下方）的状态层背景探针位置。
    let bg_probe = (
        action_rect.origin.x + action_rect.size.width / 2.0,
        action_rect.origin.y + action_rect.size.height - 3.0,
    );
    assert_eq!(
        probe(&shown, bg_probe.0, bg_probe.1),
        overlay_surface,
        "Toast 动作按钮静止时无状态层背景（露出表面）"
    );
    assert_eq!(session.state().log, Vec::<String>::new());
    // 悬停：fast（90ms）过渡；45ms 半程既非静止底色也非终态（非二值），再 45ms 到终态。
    session
        .run_script(&InputScript::new().move_to(action_center.0, action_center.1))
        .expect("悬停 Toast 动作按钮");
    session
        .advance_clock(Duration::from_millis(45))
        .expect("悬停过渡半程");
    let hover_mid = session.capture().expect("悬停半程捕获");
    let mid_pixel = probe(&hover_mid, bg_probe.0, bg_probe.1);
    let full_hover = over_srgb(overlay_surface, state_hover);
    assert_ne!(mid_pixel, overlay_surface, "悬停过渡半程已离开静止底色");
    assert_ne!(mid_pixel, full_hover, "悬停过渡半程尚未到终态（非二值）");
    session
        .advance_clock(Duration::from_millis(45))
        .expect("悬停过渡到点");
    let hover_done = session.capture().expect("悬停到点捕获");
    assert_rgb_near(
        probe(&hover_done, bg_probe.0, bg_probe.1),
        full_hover,
        2,
        "悬停到点 = color.state.hover 叠在 bg.overlay 上",
    );
    assert!(session.state().log.is_empty(), "悬停不产生消息");
    // 按下：只显示 pressed（不激活）；45ms 半程 pressed 权重介于 0/1 之间；释放前动作消息仍为空。
    session
        .run_script(&InputScript::new().pointer_down(action_center.0, action_center.1))
        .expect("按下 Toast 动作按钮");
    assert!(
        session.state().log.is_empty(),
        "按下不激活（激活在命中区内释放时发生）：{:?}",
        session.state().log
    );
    session
        .advance_clock(Duration::from_millis(45))
        .expect("按下过渡半程");
    let pressed_mid = session.capture().expect("按下半程捕获");
    let pressed_mid_pixel = probe(&pressed_mid, bg_probe.0, bg_probe.1);
    assert_ne!(pressed_mid_pixel, full_hover, "按下过渡半程离开悬停终态");
    assert!(
        session.state().log.is_empty(),
        "按住不激活：{:?}",
        session.state().log
    );
    // 命中区内释放：激活一次动作消息，随后 150ms 退场并通知 ActionTriggered。
    session
        .run_script(&InputScript::new().pointer_up(action_center.0, action_center.1))
        .expect("在按钮内释放");
    assert_eq!(
        session
            .state()
            .log
            .iter()
            .filter(|line| *line == "toast-action:undo")
            .count(),
        1,
        "命中区内释放激活一次动作消息：{:?}",
        session.state().log
    );
    assert!(
        !session
            .state()
            .log
            .iter()
            .any(|line| line.starts_with("toast-removed:1")),
        "激活后退场完成前不通知 Removed：{:?}",
        session.state().log
    );
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Toast 1 退场");
    let removed = session.capture().expect("Toast 1 移除后捕获");
    assert!(overlay_rect(&removed, "toast-item:1").is_none());
    assert!(
        session
            .state()
            .log
            .contains(&"toast-removed:1:action-triggered".to_owned()),
        "动作激活按 ActionTriggered 移除：{:?}",
        session.state().log
    );
    // 拖出取消：按下后移到按钮外释放 → 不激活；拖出后再回按钮释放也不激活（需重新按下）。
    session.sender().send(Msg::ShowToast);
    let _ = session.capture().expect("投递 Toast 2 首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Toast 2 进场");
    let shown2 = session.capture().expect("Toast 2 显示捕获");
    let toast2 = overlay_rect(&shown2, "toast-item:2").expect("Toast 2 几何");
    let action2 = (toast2.origin.x + 12.0 + 32.0, toast2.bottom() - 12.0 - 14.0);
    let undo_before = session
        .state()
        .log
        .iter()
        .filter(|line| *line == "toast-action:undo")
        .count();
    session
        .run_script(&InputScript::new().pointer_down(action2.0, action2.1))
        .expect("按下 Toast 2 动作");
    session
        .run_script(&InputScript::new().move_to(BLANK.0, BLANK.1))
        .expect("拖出按钮");
    session
        .run_script(&InputScript::new().move_to(action2.0, action2.1))
        .expect("拖回按钮");
    session
        .run_script(&InputScript::new().pointer_up(action2.0, action2.1))
        .expect("释放（拖出已取消）");
    assert_eq!(
        session
            .state()
            .log
            .iter()
            .filter(|line| *line == "toast-action:undo")
            .count(),
        undo_before,
        "拖出取消后不再激活（回到按钮释放也不激活）：{:?}",
        session.state().log
    );
    let still2 = session.capture().expect("取消后 Toast 2 仍在");
    assert!(
        overlay_rect(&still2, "toast-item:2").is_some(),
        "取消不关闭 Toast"
    );
    // 重新按下并在按钮外（Toast 表面）释放：同样取消。
    session
        .run_script(&InputScript::new().pointer_down(action2.0, action2.1))
        .expect("再次按下");
    session
        .run_script(&InputScript::new().pointer_up(
            toast2.origin.x + toast2.size.width / 2.0,
            toast2.origin.y + 4.0,
        ))
        .expect("按钮外释放");
    assert_eq!(
        session
            .state()
            .log
            .iter()
            .filter(|line| *line == "toast-action:undo")
            .count(),
        undo_before,
        "按钮外释放取消不激活"
    );
    // 正常点击（按下 + 命中区内释放）才激活一次。
    session
        .run_script(&InputScript::new().click(action2.0, action2.1))
        .expect("正常点击 Toast 2 动作");
    let undo_after = session
        .state()
        .log
        .iter()
        .filter(|line| *line == "toast-action:undo")
        .count();
    assert_eq!(undo_after, undo_before + 1, "正常点击只激活一次");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Toast 2 退场");
    let removed2 = session.capture().expect("Toast 2 移除后捕获");
    assert!(overlay_rect(&removed2, "toast-item:2").is_none());
    // 键盘一致：焦点在文本域时 Tab 进入 Toast 动作按钮，空格激活一次（与指针同一消息）。
    session
        .run_script(&InputScript::new().click(center_x, center_y))
        .expect("重新聚焦文本域");
    session.sender().send(Msg::ShowToast);
    let _ = session.capture().expect("投递 Toast 3 首帧");
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Toast 3 进场");
    let _ = session.capture().expect("Toast 3 显示捕获");
    session
        .run_script(&InputScript::new().key("tab"))
        .expect("Tab 进入 Toast 动作按钮");
    let undo_key_before = session
        .state()
        .log
        .iter()
        .filter(|line| *line == "toast-action:undo")
        .count();
    session
        .run_script(&InputScript::new().key("space"))
        .expect("空格激活 Toast 动作");
    let undo_key_after = session
        .state()
        .log
        .iter()
        .filter(|line| *line == "toast-action:undo")
        .count();
    assert_eq!(
        undo_key_after,
        undo_key_before + 1,
        "键盘空格与指针一致、只激活一次：{:?}",
        session.state().log
    );
    session
        .advance_clock(Duration::from_millis(150))
        .expect("推进 Toast 3 退场");
    let _ = session.capture().expect("Toast 3 移除后捕获");
    drop(session);
}
