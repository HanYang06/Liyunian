//! 运行时图标（`IconGlyph`）真实窗口场景的共享夹具：场景布局、坐标与像素断言。
//! 由 `runtime_icon*.rs` 各测试入口经 `#[path = "support/icon_wiring.rs"] mod icon_wiring;` 引入
//! （放在子目录里，Cargo 不会把它当成独立测试目标）；每个测试二进制只建一个 `ViewSession`。
//!
//! 场景（全部用 token 解析出的 dp 定位，期望坐标也由 token 计算，不硬编码主题值）：
//! - 行 A（y=space.4..+icon.lg）：`IconGlyph(Minus)` 三档 Primary/Danger/Muted 横排，盒中心 y = 行中心；
//! - 行 B：`Pressable` 图标按钮（内容 `Frame` + 闭包内 `IconGlyph`，tone 随 hover/pressed/disabled 变）
//!   与禁用的 `Pressable` 图标按钮（tone Disabled），点击/释放走真实窗口输入；
//! - 行 C：`clip(true)` 的 `Frame` 内 `Plus`（只露左半）+ 未裁剪 `Plus` + 信息性 `IconGlyph(Info, accessible_name)`；
//! - 行 D：`Grid` 三列固定轨道内的三档图标；
//! - 行 E：`SplitPane` 两窗格内各一枚图标（第二窗格起点含半像素偏移）。
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::needless_pass_by_value,
    clippy::similar_names,
    clippy::too_many_arguments,
    clippy::too_many_lines
)]

use std::sync::Arc;
use std::time::Duration;

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Length, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::geometry::Rect;
use gelv_ui::icons::{Icon, IconGlyph, IconSize};
use gelv_ui::layout::{
    Frame, Grid, GridTrack, HStack, SplitDirection, SplitPane, SplitRatio, SplitState,
};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::{PixelBounds, Role};
use gelv_ui::testing::{self, CapturedImage, InputScript, ViewCapture, ViewSession};
use gelv_ui::typography::TextTone;
use gelv_ui::{
    Box, CrossAxis, Element, InteractionState, MainAxis, ManualClock, MessageSender, Pressable,
    SizeRule, Theme, UiScale, tokens,
};

/// 页面状态：只记录被激活的控件名（验证 Pressable 图标按钮的命中/禁用行为）。
#[derive(Clone, Default)]
pub(crate) struct AppState {
    /// 激活日志（按发生顺序）。
    log: Vec<&'static str>,
}

/// 页面消息：两个 `Pressable` 的激活消息。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Msg {
    /// 图标按钮被激活。
    IconButton,
    /// 禁用图标按钮（不应被激活）。
    DisabledIcon,
}

fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::IconButton => state.log.push("icon-button"),
        Msg::DisabledIcon => state.log.push("disabled-icon"),
    }
}

/// 固定 dp 的空盒（行内占位/行间间隔）。
fn spacer(width: Token<Length>, height: Token<Length>) -> Element<Msg> {
    Box::new()
        .width(SizeRule::fixed(width))
        .height(SizeRule::fixed(height))
        .into()
}

/// 图标按钮的内容闭包：tone 由 `InteractionState` 决定（默认 OnAccent、悬停 Danger、按下 Primary、禁用 Disabled）。
fn icon_button_content(state: InteractionState) -> Element<Msg> {
    let tone = if state.disabled() {
        TextTone::Disabled
    } else if state.pressed() {
        TextTone::Primary
    } else if state.hovered() {
        TextTone::Danger
    } else {
        TextTone::OnAccent
    };
    Frame::<Msg>::row()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::CONTROL_LG))
        .background(tokens::ACCENT_DEFAULT)
        .justify(MainAxis::Center)
        .align(CrossAxis::Center)
        .child(IconGlyph::new(Icon::Minus).size(IconSize::Lg).tone(tone))
        .into()
}

/// 禁用图标按钮的内容闭包：方形表面居中一枚 Lg 图标，tone 仅 Disabled。
fn disabled_icon_button_content(state: InteractionState) -> Element<Msg> {
    let tone = if state.disabled() {
        TextTone::Disabled
    } else {
        TextTone::OnAccent
    };
    Frame::<Msg>::row()
        .width(SizeRule::fixed(tokens::CONTROL_LG))
        .height(SizeRule::fixed(tokens::CONTROL_LG))
        .background(tokens::BG_SURFACE)
        .justify(MainAxis::Center)
        .align(CrossAxis::Center)
        .child(IconGlyph::new(Icon::Minus).size(IconSize::Lg).tone(tone))
        .into()
}

/// 场景视图：根为铺满视口的 `Frame` 列（`bg.canvas`），五行子项依次按 token 间距排列。
pub(crate) fn view(_state: &AppState) -> Element<Msg> {
    let icon_button = Pressable::new(icon_button_content)
        .role(Role::Button)
        .name("图标按钮")
        .on_press(Msg::IconButton)
        .focus_radius(tokens::RADIUS_3);
    let disabled_button = Pressable::new(disabled_icon_button_content)
        .role(Role::Button)
        .name("禁用图标按钮")
        .disabled(true)
        .on_press(Msg::DisabledIcon)
        .focus_radius(tokens::RADIUS_3);

    // 行 A：space.5(16) + icon.lg + space.3(8) + icon.md + space.3(8) + icon.sm。
    let row_a = HStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::ICON_LG))
        .align(CrossAxis::Center)
        .child(spacer(tokens::SPACE_5, tokens::ICON_LG))
        .child(
            IconGlyph::new(Icon::Minus)
                .size(IconSize::Lg)
                .tone(TextTone::Primary),
        )
        .child(spacer(tokens::SPACE_3, tokens::ICON_LG))
        .child(
            IconGlyph::new(Icon::Minus)
                .size(IconSize::Md)
                .tone(TextTone::Danger),
        )
        .child(spacer(tokens::SPACE_3, tokens::ICON_LG))
        .child(
            IconGlyph::new(Icon::Minus)
                .size(IconSize::Sm)
                .tone(TextTone::Muted),
        );

    // 行 B：space.5(16) + 图标按钮(space.10×control.lg) + space.3(8) + 禁用图标按钮(control.lg 方形)。
    let row_b = HStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::CONTROL_LG))
        .align(CrossAxis::Center)
        .child(spacer(tokens::SPACE_5, tokens::CONTROL_LG))
        .child(icon_button)
        .child(spacer(tokens::SPACE_3, tokens::CONTROL_LG))
        .child(disabled_button);

    // 行 C：裁剪框(space.4×icon.lg) + space.3 + 未裁剪框(icon.lg 方形) + space.3 + 信息性图标(Lg)。
    let clipped = Frame::<Msg>::row()
        .width(SizeRule::fixed(tokens::SPACE_4))
        .height(SizeRule::fixed(tokens::ICON_LG))
        .clip(true)
        .child(
            IconGlyph::new(Icon::Plus)
                .size(IconSize::Lg)
                .tone(TextTone::Primary),
        );
    let unclipped = Frame::<Msg>::row()
        .width(SizeRule::fixed(tokens::ICON_LG))
        .height(SizeRule::fixed(tokens::ICON_LG))
        .child(
            IconGlyph::new(Icon::Plus)
                .size(IconSize::Lg)
                .tone(TextTone::Primary),
        );
    let row_c = HStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::ICON_LG))
        .child(clipped)
        .child(spacer(tokens::SPACE_3, tokens::ICON_LG))
        .child(unclipped)
        .child(spacer(tokens::SPACE_3, tokens::ICON_LG))
        .child(
            IconGlyph::new(Icon::Info)
                .size(IconSize::Lg)
                .tone(TextTone::Secondary)
                .accessible_name("信息提示"),
        );

    // 行 D：Grid 三列固定 icon.lg 轨道、列 gap space.3；Minus/Check/Plus 各占一格。
    let row_d = Grid::<Msg>::new()
        .columns([
            GridTrack::fixed(tokens::ICON_LG),
            GridTrack::fixed(tokens::ICON_LG),
            GridTrack::fixed(tokens::ICON_LG),
        ])
        .column_gap(tokens::SPACE_3)
        .child(
            IconGlyph::new(Icon::Minus)
                .size(IconSize::Lg)
                .tone(TextTone::Primary),
        )
        .child(
            IconGlyph::new(Icon::Check)
                .size(IconSize::Lg)
                .tone(TextTone::Danger),
        )
        .child(
            IconGlyph::new(Icon::Plus)
                .size(IconSize::Lg)
                .tone(TextTone::Muted),
        );

    // 行 E：SplitPane（96×icon.lg）两窗格各一枚 Md 图标（贴窗格左上，第二窗格含半像素偏移）。
    let row_e = SplitPane::<Msg>::new(
        SplitDirection::Horizontal,
        SplitState::new(SplitRatio::HALF),
    )
    .width(SizeRule::fixed(tokens::SPACE_10))
    .height(SizeRule::fixed(tokens::ICON_LG))
    .first(
        IconGlyph::new(Icon::Minus)
            .size(IconSize::Md)
            .tone(TextTone::Primary),
    )
    .second(
        IconGlyph::new(Icon::Check)
            .size(IconSize::Md)
            .tone(TextTone::Danger),
    );

    Frame::<Msg>::column()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .background(tokens::BG_CANVAS)
        .child(spacer(tokens::SPACE_0, tokens::SPACE_4))
        .child(row_a)
        .child(spacer(tokens::SPACE_0, tokens::SPACE_3))
        .child(row_b)
        .child(spacer(tokens::SPACE_0, tokens::SPACE_3))
        .child(row_c)
        .child(spacer(tokens::SPACE_0, tokens::SPACE_3))
        .child(row_d)
        .child(spacer(tokens::SPACE_0, tokens::SPACE_3))
        .child(row_e)
        .into()
}

fn rgb(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

fn max_diff(left: [u8; 3], right: [u8; 3]) -> u8 {
    (0..3)
        .map(|i| left[i].abs_diff(right[i]))
        .max()
        .unwrap_or(0)
}

/// 读 (x_dp, y_dp) 的物理像素（物理坐标 = dp × 有效 UiScale；窗口逻辑视口按系统 DPI 还原）。
fn pixel_dp(image: &CapturedImage, ui_scale: f32, x_dp: f64, y_dp: f64) -> [u8; 3] {
    let scale = f64::from(ui_scale);
    let x = (x_dp * scale).round().max(0.0) as u32;
    let y = (y_dp * scale).round().max(0.0) as u32;
    let value = image.pixel(x, y).expect("像素坐标落在图像内");
    [value[0], value[1], value[2]]
}

/// 单个物理像素与期望色的最大通道差不超过 `tolerance`。
fn assert_probe(
    image: &CapturedImage,
    ui_scale: f32,
    x_dp: f64,
    y_dp: f64,
    expected: [u8; 3],
    tolerance: u8,
    label: &str,
) {
    let actual = pixel_dp(image, ui_scale, x_dp, y_dp);
    let diff = max_diff(actual, expected);
    assert!(
        diff <= tolerance,
        "{label}: dp ({x_dp}, {y_dp}) 像素 {actual:?} 偏离期望 {expected:?}（差 {diff} > {tolerance}）"
    );
}

/// 在 dp 矩形 `(x0, y0, x1, y1)` 覆盖的物理像素里找与 `target` 最接近的像素。
fn closest_in_rect(
    image: &CapturedImage,
    ui_scale: f32,
    rect: (f64, f64, f64, f64),
    target: [u8; 3],
) -> (u8, [u8; 3]) {
    let scale = f64::from(ui_scale);
    let x0 = (rect.0 * scale).floor().max(0.0) as u32;
    let y0 = (rect.1 * scale).floor().max(0.0) as u32;
    let x1 = ((rect.2 * scale).ceil().max(0.0) as u32).min(image.width());
    let y1 = ((rect.3 * scale).ceil().max(0.0) as u32).min(image.height());
    let mut best_diff = u8::MAX;
    let mut best_pixel = [0_u8; 3];
    for y in y0..y1 {
        for x in x0..x1 {
            let Some(value) = image.pixel(x, y) else {
                continue;
            };
            let pixel = [value[0], value[1], value[2]];
            let diff = max_diff(pixel, target);
            if diff < best_diff {
                best_diff = diff;
                best_pixel = pixel;
            }
        }
    }
    (best_diff, best_pixel)
}

/// 区域内有该 tone 的墨迹：最近像素与 `target` 的差不超过 `0.45 × 目标到背景的距离`（至少 10）。
/// 细描边在 100% 缩放下可能只部分覆盖像素（抗锯齿混合），因此用相对容差而不是要求纯色。
fn assert_ink(
    image: &CapturedImage,
    ui_scale: f32,
    rect: (f64, f64, f64, f64),
    target: [u8; 3],
    background: [u8; 3],
    label: &str,
) -> [u8; 3] {
    let distance = i32::from(max_diff(target, background));
    assert!(
        distance > 24,
        "{label}: 目标色 {target:?} 与背景色 {background:?} 太接近，无法核对墨迹"
    );
    let tolerance = (f64::from(distance) * 0.45).round().max(10.0) as u8;
    let (diff, pixel) = closest_in_rect(image, ui_scale, rect, target);
    assert!(
        diff <= tolerance,
        "{label}: 区域 {rect:?} 内最接近 {target:?} 的像素 {pixel:?} 差 {diff} > 容差 {tolerance}（背景 {background:?}）"
    );
    pixel
}

/// 区域覆盖的全部物理像素都必须等于 `expected`（± `tolerance`）；用于证明图标不越界/被裁剪掉。
fn assert_rect_uniform(
    image: &CapturedImage,
    ui_scale: f32,
    rect: (f64, f64, f64, f64),
    expected: [u8; 3],
    tolerance: u8,
    label: &str,
) {
    let scale = f64::from(ui_scale);
    let x0 = (rect.0 * scale).ceil().max(0.0) as u32;
    let y0 = (rect.1 * scale).ceil().max(0.0) as u32;
    let x1 = ((rect.2 * scale).floor().max(0.0) as u32).min(image.width());
    let y1 = ((rect.3 * scale).floor().max(0.0) as u32).min(image.height());
    assert!(
        x1 > x0 && y1 > y0,
        "{label}: 检查区域为空（缩放 {ui_scale}）"
    );
    for y in y0..y1 {
        for x in x0..x1 {
            let value = image.pixel(x, y).expect("像素在图像内");
            let pixel = [value[0], value[1], value[2]];
            let diff = max_diff(pixel, expected);
            assert!(
                diff <= tolerance,
                "{label}: 物理像素 ({x}, {y}) = {pixel:?} 偏离期望 {expected:?}（差 {diff} > {tolerance}）"
            );
        }
    }
}

/// 真实窗口状态驱动：执行 `script` 后捕获，若 `settled` 不成立就等待 30ms 并重派同一输入脚本再捕获
/// （最多 5 次）。`run_script` 的空闲判定可能在通知驱动的重绘落下之前返回；此外真实窗口偶发失去激活
/// 会由运行时的 WindowBlur 清空指针 hover/pressed 状态，画面回到静止态。这里只重派幂等的状态输入
/// （`hover`/`pointer_down`/`move_to`）；激活次数、消息副作用另由 `session.state().log` 单独断言。
/// 若状态确实无法建立，最后一次捕获仍交给调用方断言并以实际像素失败。
fn drive_until(
    session: &mut ViewSession<AppState, Msg>,
    mut script: impl FnMut() -> InputScript,
    mut settled: impl FnMut(&CapturedImage) -> bool,
) -> ViewCapture {
    session.run_script(&script()).expect("输入脚本应成功");
    let mut last = session.capture().expect("状态切换后捕获");
    for _ in 0..5 {
        if settled(&last.image) {
            return last;
        }
        std::thread::sleep(Duration::from_millis(30));
        session
            .run_script(&script())
            .expect("重试状态输入脚本应成功");
        last = session.capture().expect("再次捕获状态切换后的帧");
    }
    last
}

/// 激活日志断言辅助：真实窗口偶发失活会清空指针状态，使一次按下→释放/点击丢失；在日志长度还未达到
/// 期望时重派同一尝试（已达成或超出期望则不再重试，避免重复激活掩盖真实缺陷）。
fn retry_until_log(
    session: &mut ViewSession<AppState, Msg>,
    expected: &[&'static str],
    mut attempt: impl FnMut(&mut ViewSession<AppState, Msg>),
) {
    for _ in 0..4 {
        if session.state().log == expected {
            return;
        }
        if session.state().log.len() >= expected.len() {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
        attempt(session);
    }
}
fn run(session: &mut ViewSession<AppState, Msg>, script: InputScript) {
    session.run_script(&script).expect("输入脚本应成功");
}

/// 运行完整图标场景：`profile` × 有效 `ui_scale`（1.0 / 1.25 / 1.5 / 2.0）。
pub(crate) fn run_scene(profile: ThemeProfile, ui_scale: f32) {
    let theme = testing::repository_theme(profile).expect("仓库真实主题必须能准备");
    let scale = |token: Token<Length>| -> f64 { theme.snapshot().get(token).dp() };
    let space_3 = scale(tokens::SPACE_3);
    let space_4 = scale(tokens::SPACE_4);
    let space_5 = scale(tokens::SPACE_5);
    let space_10 = scale(tokens::SPACE_10);
    let icon_sm = scale(tokens::ICON_SM);
    let icon_md = scale(tokens::ICON_MD);
    let icon_lg = scale(tokens::ICON_LG);
    let control_lg = scale(tokens::CONTROL_LG);
    let border_1 = scale(tokens::BORDER_1);
    let canvas = rgb(&theme, tokens::BG_CANVAS);
    let text_primary = rgb(&theme, tokens::TEXT_PRIMARY);
    let text_secondary = rgb(&theme, tokens::TEXT_SECONDARY);
    let text_danger = rgb(&theme, tokens::TEXT_DANGER);
    let text_muted = rgb(&theme, tokens::TEXT_MUTED);
    let text_onaccent = rgb(&theme, tokens::TEXT_ONACCENT);
    let text_disabled = rgb(&theme, tokens::TEXT_DISABLED);
    let label = format!("{profile:?} @{:.0}%", ui_scale * 100.0);

    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        theme,
        UiScale::new(ui_scale).expect("测试缩放必须合法"),
        ReducedMotion::Reduced,
        clock,
        AppState::default(),
        view,
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");
    assert!(session.state().log.is_empty(), "{label}: 初始无激活");
    let initial = session.capture().expect("初始捕获");
    let image = &initial.image;
    let geometry = &initial.geometry;
    assert!(
        (geometry.ui_scale() - ui_scale).abs() < 1e-6,
        "{label}: 捕获记录的有效 UiScale 应为 {ui_scale}"
    );

    // ===== 行 A：三档图标尺寸/tone/居中，互不越界 =====
    let row_a_y = space_4;
    let center_y = row_a_y + icon_lg / 2.0;
    for (x0, side, tone, name) in [
        (space_5, icon_lg, text_primary, "Lg/Primary"),
        (
            space_5 + icon_lg + space_3,
            icon_md,
            text_danger,
            "Md/Danger",
        ),
        (
            space_5 + icon_lg + space_3 + icon_md + space_3,
            icon_sm,
            text_muted,
            "Sm/Muted",
        ),
    ] {
        let y0 = center_y - side / 2.0;
        // Minus 是过 (12,12) 的水平线：盒中心像素应接近 tone（大档纯色；小档细描边部分覆盖）。
        let (diff, pixel) = closest_in_rect(
            image,
            ui_scale,
            (
                x0 + side * 0.25,
                y0 + side * 0.25,
                x0 + side * 0.75,
                y0 + side * 0.75,
            ),
            tone,
        );
        let distance = i32::from(max_diff(tone, canvas));
        let tolerance = (f64::from(distance) * 0.45).round().max(10.0) as u8;
        assert!(
            diff <= tolerance,
            "{label} 行 A {name}: 盒中心区域最近 {tone:?} 的像素 {pixel:?} 差 {diff} > {tolerance}"
        );
    }
    // 顶部间隔与行 A 左侧 spacer 都是画布底色（图标没有向上/向左溢出）。
    assert_rect_uniform(
        image,
        ui_scale,
        (0.0, 0.0, space_5 + icon_lg, space_4 - 0.5),
        canvas,
        2,
        &format!("{label} 行 A 上方"),
    );
    assert_rect_uniform(
        image,
        ui_scale,
        (0.5, row_a_y + 0.5, space_5 - 0.5, row_a_y + icon_lg - 0.5),
        canvas,
        2,
        &format!("{label} 行 A 左侧 spacer"),
    );
    // 行 A 最右 Sm 盒右侧的剩余空间（HStack 固定宽 space_10=96 之外）也是画布底色。
    let row_a_right = space_5 + icon_lg + space_3 + icon_md + space_3 + icon_sm;
    assert_rect_uniform(
        image,
        ui_scale,
        (
            row_a_right + 0.5,
            row_a_y + 0.5,
            row_a_right + space_3 - 0.5,
            row_a_y + icon_lg - 0.5,
        ),
        canvas,
        2,
        &format!("{label} 行 A 右侧"),
    );

    // ===== 行 B：Pressable 内容闭包 tone（初始 OnAccent / hover Danger / pressed Primary / disabled Disabled）=====
    let row_b_y = row_a_y + icon_lg + space_3;
    let row_b_center = row_b_y + control_lg / 2.0;
    let button_icon_x = space_5 + space_10 / 2.0;
    let disabled_icon_x = space_5 + space_10 + space_3 + control_lg / 2.0;
    assert_probe(
        image,
        ui_scale,
        button_icon_x,
        row_b_center,
        text_onaccent,
        4,
        &format!("{label} 图标按钮初始 tone OnAccent"),
    );
    assert_probe(
        image,
        ui_scale,
        disabled_icon_x,
        row_b_center,
        text_disabled,
        4,
        &format!("{label} 禁用图标按钮 tone Disabled"),
    );

    // 真实窗口偶发失活会由 WindowBlur 清空指针 hover/pressed；每一步都允许重派幂等的状态输入（hover/
    // pointer_down/move_to）后再捕获，激活次数另以 `session.state().log` 断言。
    let hover_script = || InputScript::new().hover(button_icon_x, row_b_center);
    let hovered = drive_until(&mut session, hover_script, |image| {
        max_diff(
            pixel_dp(image, ui_scale, button_icon_x, row_b_center),
            text_danger,
        ) <= 4
    });
    assert_probe(
        &hovered.image,
        ui_scale,
        button_icon_x,
        row_b_center,
        text_danger,
        4,
        &format!("{label} 悬停图标 tone Danger"),
    );
    assert_eq!(
        session.state().log,
        Vec::<&'static str>::new(),
        "{label}: 悬停不激活"
    );

    let press_script = || InputScript::new().pointer_down(button_icon_x, row_b_center);
    let pressed = drive_until(&mut session, press_script, |image| {
        max_diff(
            pixel_dp(image, ui_scale, button_icon_x, row_b_center),
            text_primary,
        ) <= 4
    });
    assert_probe(
        &pressed.image,
        ui_scale,
        button_icon_x,
        row_b_center,
        text_primary,
        4,
        &format!("{label} 按下图标 tone Primary"),
    );
    assert_eq!(
        session.state().log,
        Vec::<&'static str>::new(),
        "{label}: 按下未释放不激活"
    );

    run(
        &mut session,
        InputScript::new().pointer_up(button_icon_x, row_b_center),
    );
    retry_until_log(&mut session, &["icon-button"], |session| {
        run(
            session,
            InputScript::new()
                .pointer_down(button_icon_x, row_b_center)
                .pointer_up(button_icon_x, row_b_center),
        );
    });
    assert_eq!(
        session.state().log,
        vec!["icon-button"],
        "{label}: 在图标按钮内释放激活一次"
    );
    // 释放后的视觉状态是 hover（指针仍在按钮内）；若窗口此刻失活清空了指针状态，用幂等的 hover 重新建立。
    let released = drive_until(&mut session, hover_script, |image| {
        max_diff(
            pixel_dp(image, ui_scale, button_icon_x, row_b_center),
            text_danger,
        ) <= 4
    });
    // 重建后图标仍在原位置、tone 随闭包重求值。
    assert_probe(
        &released.image,
        ui_scale,
        button_icon_x,
        row_b_center,
        text_danger,
        4,
        &format!("{label} 释放后重建图标仍绘制（hover tone Danger）"),
    );
    assert_probe(
        &released.image,
        ui_scale,
        disabled_icon_x,
        row_b_center,
        text_disabled,
        4,
        &format!("{label} 重建后禁用图标仍在"),
    );

    let away_script = || InputScript::new().move_to(600.0, 300.0);
    let left = drive_until(&mut session, away_script, |image| {
        max_diff(
            pixel_dp(image, ui_scale, button_icon_x, row_b_center),
            text_onaccent,
        ) <= 4
    });
    assert_probe(
        &left.image,
        ui_scale,
        button_icon_x,
        row_b_center,
        text_onaccent,
        4,
        &format!("{label} 移出后图标 tone 回到 OnAccent"),
    );

    // 禁用图标按钮：点击（move → down → up）不激活、不发消息、图标保持 Disabled。
    run(
        &mut session,
        InputScript::new().click(disabled_icon_x, row_b_center),
    );
    assert_eq!(
        session.state().log,
        vec!["icon-button"],
        "{label}: 禁用图标按钮点击不激活"
    );
    // 把指针移到空白处（幂等）再取帧，确认画面反映最新状态且两枚图标色调不变。
    let after_disabled = drive_until(&mut session, away_script, |image| {
        max_diff(
            pixel_dp(image, ui_scale, button_icon_x, row_b_center),
            text_onaccent,
        ) <= 4
            && max_diff(
                pixel_dp(image, ui_scale, disabled_icon_x, row_b_center),
                text_disabled,
            ) <= 4
    });
    assert_probe(
        &after_disabled.image,
        ui_scale,
        disabled_icon_x,
        row_b_center,
        text_disabled,
        4,
        &format!("{label} 禁用点击后图标仍为 Disabled"),
    );
    assert_probe(
        &after_disabled.image,
        ui_scale,
        button_icon_x,
        row_b_center,
        text_onaccent,
        4,
        &format!("{label} 禁用点击不影响另一按钮"),
    );

    // 再点正常图标按钮：再次激活一次（重建 + 焦点环不影响图标像素）；视觉按 hover 状态取帧。
    run(
        &mut session,
        InputScript::new().click(button_icon_x, row_b_center),
    );
    retry_until_log(&mut session, &["icon-button", "icon-button"], |session| {
        run(
            session,
            InputScript::new().click(button_icon_x, row_b_center),
        );
    });
    assert_eq!(
        session.state().log,
        vec!["icon-button", "icon-button"],
        "{label}: 再次点击激活一次"
    );
    let clicked = drive_until(&mut session, hover_script, |image| {
        max_diff(
            pixel_dp(image, ui_scale, button_icon_x, row_b_center),
            text_danger,
        ) <= 4
    });
    assert_probe(
        &clicked.image,
        ui_scale,
        button_icon_x,
        row_b_center,
        text_danger,
        4,
        &format!("{label} 点击后在按钮内 hover tone Danger"),
    );
    assert_probe(
        &clicked.image,
        ui_scale,
        disabled_icon_x,
        row_b_center,
        text_disabled,
        4,
        &format!("{label} 点击后禁用图标不受影响"),
    );

    // ===== 行 C：裁剪（只露左半）/ 未裁剪（左右墨迹都在）/ 信息性图标墨迹 =====
    let row_c_y = row_b_y + control_lg + space_3;
    // 裁剪框内（x ∈ [0, space.4]）有 Primary 墨迹（Plus 左臂）。
    assert_ink(
        image,
        ui_scale,
        (0.5, row_c_y + 0.5, space_4 - 0.5, row_c_y + icon_lg - 0.5),
        text_primary,
        canvas,
        &format!("{label} 裁剪框内 Plus 左臂墨迹"),
    );
    // 裁剪框右缘之外（裁剪框右缘到 spacer 右侧，space.4..space.4+space.3）必须是画布底色：右半未绘制。
    assert_rect_uniform(
        image,
        ui_scale,
        (
            space_4 + 0.5,
            row_c_y + 0.5,
            space_4 + space_3 - 0.5,
            row_c_y + icon_lg - 0.5,
        ),
        canvas,
        2,
        &format!("{label} 裁剪框右侧无越界墨迹"),
    );
    // 未裁剪 Plus（盒 x = space.4+space.3 .. +icon.lg）左右两半都有墨迹。
    let plus_x = space_4 + space_3;
    assert_ink(
        image,
        ui_scale,
        (
            plus_x + 0.5,
            row_c_y + 0.5,
            plus_x + icon_lg * 0.45,
            row_c_y + icon_lg - 0.5,
        ),
        text_primary,
        canvas,
        &format!("{label} 未裁剪 Plus 左半"),
    );
    assert_ink(
        image,
        ui_scale,
        (
            plus_x + icon_lg * 0.55,
            row_c_y + 0.5,
            plus_x + icon_lg - 0.5,
            row_c_y + icon_lg - 0.5,
        ),
        text_primary,
        canvas,
        &format!("{label} 未裁剪 Plus 右半"),
    );
    // 信息性 IconGlyph（Info，Secondary tone）真实绘制：盒内有 Secondary 色调墨迹。
    let info_x = plus_x + icon_lg + space_3;
    assert_ink(
        image,
        ui_scale,
        (
            info_x + 0.5,
            row_c_y + 0.5,
            info_x + icon_lg - 0.5,
            row_c_y + icon_lg - 0.5,
        ),
        text_secondary,
        canvas,
        &format!("{label} 信息性 Info 图标墨迹"),
    );
    // 语义树（runtime-uia 已接）：场景里只有信息性图标（Info + accessible_name）进入语义树，是唯一一个
    // Role::Image 节点（装饰性图标都不产生语义节点）；名称取可访问名称、无动作、不可聚焦，bounds 取图标
    // 最终 border box 按有效 UiScale 换算的物理像素。
    let snapshot = initial
        .semantics
        .as_ref()
        .expect("ViewCapture.semantics 应由运行时语义构建填好");
    let images: Vec<&gelv_ui::semantics::NodeSnapshot> = snapshot
        .nodes()
        .iter()
        .filter(|node| node.role == Role::Image)
        .collect();
    assert_eq!(
        images.len(),
        1,
        "{label} 仅信息性图标进入语义树（装饰性图标不存在）"
    );
    let icon_node = images[0];
    assert_eq!(
        icon_node.name.as_deref(),
        Some("信息提示"),
        "{label} 图标 Image 名称取 accessible_name"
    );
    assert!(icon_node.actions.is_empty(), "{label} 图标 Image 无动作");
    assert!(
        !icon_node.states.disabled && !icon_node.states.focused,
        "{label} 图标 Image 不可聚焦且非禁用"
    );
    assert_eq!(
        icon_node.bounds,
        Some(PixelBounds::from_dp(
            Rect::new(info_x, row_c_y, icon_lg, icon_lg),
            UiScale::new(ui_scale).expect("测试缩放必须合法"),
        )),
        "{label} 图标语义 bounds = 最终 border box 的物理像素"
    );
    assert!(
        snapshot
            .nodes()
            .iter()
            .all(|node| node.role != Role::Image || node.id == icon_node.id),
        "{label} 不应有其他 Image 语义节点"
    );
    // 未裁剪框与信息图标之间 spacer 是画布底色（两图标都不越界）。
    assert_rect_uniform(
        image,
        ui_scale,
        (
            plus_x + icon_lg + 0.5,
            row_c_y + 0.5,
            plus_x + icon_lg + space_3 - 0.5,
            row_c_y + icon_lg - 0.5,
        ),
        canvas,
        2,
        &format!("{label} 行 C 图标间 spacer"),
    );

    // ===== 行 D：Grid 三列固定轨道内的图标位置 =====
    let row_d_y = row_c_y + icon_lg + space_3;
    let row_d_center = row_d_y + icon_lg / 2.0;
    assert_probe(
        image,
        ui_scale,
        icon_lg / 2.0,
        row_d_center,
        text_primary,
        4,
        &format!("{label} Grid 列 0 Minus 中心"),
    );
    let grid_col1 = icon_lg + space_3;
    let grid_col2 = (icon_lg + space_3) * 2.0;
    assert_ink(
        image,
        ui_scale,
        (
            grid_col1 + 0.5,
            row_d_y + 0.5,
            grid_col1 + icon_lg - 0.5,
            row_d_y + icon_lg - 0.5,
        ),
        text_danger,
        canvas,
        &format!("{label} Grid 列 1 Check 墨迹"),
    );
    assert_ink(
        image,
        ui_scale,
        (
            grid_col2 + 0.5,
            row_d_y + 0.5,
            grid_col2 + icon_lg - 0.5,
            row_d_y + icon_lg - 0.5,
        ),
        text_muted,
        canvas,
        &format!("{label} Grid 列 2 Plus 墨迹"),
    );
    // 列间 gap（col0 盒右缘到 col1 左缘）是画布底色：图标不跨列。
    assert_rect_uniform(
        image,
        ui_scale,
        (
            icon_lg + 0.5,
            row_d_y + 0.5,
            grid_col1 - 0.5,
            row_d_y + icon_lg - 0.5,
        ),
        canvas,
        2,
        &format!("{label} Grid 列间 gap"),
    );

    // ===== 行 E：SplitPane 两窗格内的图标位置（第二窗格起点 = (space.10 - border.1)/2 + border.1）=====
    let row_e_y = row_d_y + icon_lg + space_3;
    let first_pane_w = (space_10 - border_1) / 2.0;
    let second_x = first_pane_w + border_1;
    // 第一窗格：Md 图标贴窗格左上 → 盒 x∈[0, icon.md]，y∈[row_e_y, row_e_y+icon.md]（行高 icon.lg，图标顶对齐）。
    assert_ink(
        image,
        ui_scale,
        (0.5, row_e_y + 0.5, icon_md - 0.5, row_e_y + icon_md - 0.5),
        text_primary,
        canvas,
        &format!("{label} SplitPane 第一窗格 Minus 墨迹"),
    );
    // 第二窗格：贴第二窗格左上（起点含半像素），Check 墨迹在第二窗格左部（不会被分隔条吞掉）。
    assert_ink(
        image,
        ui_scale,
        (
            second_x + 0.5,
            row_e_y + 0.5,
            second_x + icon_md - 0.5,
            row_e_y + icon_md - 0.5,
        ),
        text_danger,
        canvas,
        &format!("{label} SplitPane 第二窗格 Check 墨迹"),
    );
    // 窗格右侧（行 E 的 y 范围里 x > second_x+icon.md 直到 space.10 之后）无墨迹：Check 只在第二窗格左部。
    assert_rect_uniform(
        image,
        ui_scale,
        (
            second_x + icon_md + 0.5,
            row_e_y + 0.5,
            space_10 + 8.0,
            row_e_y + icon_lg - 0.5,
        ),
        canvas,
        2,
        &format!("{label} SplitPane 图标右侧留白"),
    );
}
