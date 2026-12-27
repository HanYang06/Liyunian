//! 组件图标真实窗口测试（`ViewSession`）：Button 的 leading/trailing 图标与 IconButton 图标在运行时
//! 真实绘制（像素）、hover/pressed/disabled 状态下内容闭包 tone 的切换、禁用/加载不激活与忙态替代图标。
//! 一个测试二进制只启动一次 GPUI 应用（一个 `ViewSession`）。
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::manual_midpoint,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::sync::Arc;
use std::time::Duration;

use gelv_components::box_model::FillWeight;
use gelv_components::{
    Box, Button, ControlSize, Element, HStack, Icon, IconButton, SizeRule, VStack, tokens,
};
use gelv_theme::ThemeProfile;
use gelv_token::{Color, Length, Token};
use gelv_ui::geometry::Rect;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{CapturedImage, InputScript, ViewGeometry, ViewSession};
use gelv_ui::{ManualClock, MessageSender, Theme, UiScale};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    PrimaryIcon,
    SecondaryIcon,
    DisabledIcon,
    LeadingTrailing,
    DisabledButton,
    LoadingButton,
    SecondaryLeading,
}

#[derive(Clone, Default)]
struct AppState {
    log: Vec<&'static str>,
}

fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::PrimaryIcon => state.log.push("primary-icon"),
        Msg::SecondaryIcon => state.log.push("secondary-icon"),
        Msg::DisabledIcon => state.log.push("disabled-icon"),
        Msg::LeadingTrailing => state.log.push("leading-trailing"),
        Msg::DisabledButton => state.log.push("disabled-button"),
        Msg::LoadingButton => state.log.push("loading-button"),
        Msg::SecondaryLeading => state.log.push("secondary-leading"),
    }
}

fn spacer(width: Token<Length>, height: Token<Length>) -> Element<Msg> {
    Box::new()
        .width(SizeRule::fixed(width))
        .height(SizeRule::fixed(height))
        .into()
}

fn row(height: Token<Length>, children: Vec<Element<Msg>>) -> Element<Msg> {
    let mut stack = HStack::<Msg>::new().height(SizeRule::fixed(height));
    for child in children {
        stack = stack.child(child);
    }
    stack.into()
}

/// 五行控件：全部图标为 `Minus`（过盒中心的水平线，中心像素可作颜色探针）。
/// - 行 1：IconButton primary Lg / secondary Md / danger disabled Lg；
/// - 行 2：Button primary Lg 带 leading+trailing；
/// - 行 3：Button primary Lg disabled 带 leading；
/// - 行 4：Button secondary Lg loading 带 leading+trailing（忙态圆点替代图标）；
/// - 行 5：Button secondary Lg 带 leading（hover/pressed 下 tone 保持 Primary）。
fn view(_state: &AppState) -> Element<Msg> {
    VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(spacer(tokens::SPACE_0, tokens::SPACE_5))
        .child(row(
            tokens::CONTROL_LG,
            vec![
                spacer(tokens::SPACE_5, tokens::SPACE_0),
                IconButton::primary(Icon::Minus, "添加")
                    .size(ControlSize::Lg)
                    .on_press(Msg::PrimaryIcon)
                    .into(),
                spacer(tokens::SPACE_3, tokens::SPACE_0),
                IconButton::secondary(Icon::Minus, "通知")
                    .size(ControlSize::Md)
                    .on_press(Msg::SecondaryIcon)
                    .into(),
                spacer(tokens::SPACE_3, tokens::SPACE_0),
                IconButton::danger(Icon::Minus, "删除")
                    .size(ControlSize::Lg)
                    .disabled(true)
                    .on_press(Msg::DisabledIcon)
                    .into(),
            ],
        ))
        .child(spacer(tokens::SPACE_0, tokens::SPACE_3))
        .child(row(
            tokens::CONTROL_LG,
            vec![
                spacer(tokens::SPACE_5, tokens::SPACE_0),
                Button::primary("发")
                    .leading_icon(Icon::Minus)
                    .trailing_icon(Icon::Plus)
                    .size(ControlSize::Lg)
                    .on_press(Msg::LeadingTrailing)
                    .into(),
            ],
        ))
        .child(spacer(tokens::SPACE_0, tokens::SPACE_3))
        .child(row(
            tokens::CONTROL_LG,
            vec![
                spacer(tokens::SPACE_5, tokens::SPACE_0),
                Button::primary("禁")
                    .leading_icon(Icon::Minus)
                    .size(ControlSize::Lg)
                    .disabled(true)
                    .on_press(Msg::DisabledButton)
                    .into(),
            ],
        ))
        .child(spacer(tokens::SPACE_0, tokens::SPACE_3))
        .child(row(
            tokens::CONTROL_LG,
            vec![
                spacer(tokens::SPACE_5, tokens::SPACE_0),
                Button::secondary("载")
                    .leading_icon(Icon::Minus)
                    .trailing_icon(Icon::Plus)
                    .size(ControlSize::Lg)
                    .loading(true)
                    .on_press(Msg::LoadingButton)
                    .into(),
            ],
        ))
        .child(spacer(tokens::SPACE_0, tokens::SPACE_3))
        .child(row(
            tokens::CONTROL_LG,
            vec![
                spacer(tokens::SPACE_5, tokens::SPACE_0),
                Button::secondary("发")
                    .leading_icon(Icon::Minus)
                    .size(ControlSize::Lg)
                    .on_press(Msg::SecondaryLeading)
                    .into(),
            ],
        ))
        .into()
}

fn theme() -> Theme {
    let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
    let bundle = gelv_theme::ThemeBundle::from_theme_dir(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes"),
        &adapter,
    );
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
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

/// 读 (x_dp, y_dp) 的物理像素（本测试 UiScale = 100%，物理像素 = dp 取整）。
fn pixel(image: &CapturedImage, x_dp: f64, y_dp: f64) -> [u8; 3] {
    let x = x_dp.round().max(0.0) as u32;
    let y = y_dp.round().max(0.0) as u32;
    let value = image.pixel(x, y).expect("像素坐标落在图像内");
    [value[0], value[1], value[2]]
}

/// 中心像素应近似等于期望色（Lg 24dp 图标在 100% 下描边 2 物理像素，中心像素完整覆盖）。
fn assert_probe(image: &CapturedImage, x_dp: f64, y_dp: f64, expected: [u8; 3], label: &str) {
    let actual = pixel(image, x_dp, y_dp);
    let diff = max_diff(actual, expected);
    assert!(
        diff <= 4,
        "{label}: dp ({x_dp}, {y_dp}) 像素 {actual:?} 偏离期望 {expected:?}（差 {diff}）"
    );
}

/// 在 dp 矩形内找最接近 `target` 的像素；细描边（Md 20dp 在 100% 下描边 1.67px）允许抗锯齿混合。
fn assert_ink(
    image: &CapturedImage,
    rect: (f64, f64, f64, f64),
    target: [u8; 3],
    background: [u8; 3],
    label: &str,
) {
    let x0 = rect.0.floor().max(0.0) as u32;
    let y0 = rect.1.floor().max(0.0) as u32;
    let x1 = (rect.2.ceil().max(0.0) as u32).min(image.width());
    let y1 = (rect.3.ceil().max(0.0) as u32).min(image.height());
    let mut best_diff = u8::MAX;
    let mut best_pixel = [0_u8; 3];
    for y in y0..y1 {
        for x in x0..x1 {
            let Some(value) = image.pixel(x, y) else {
                continue;
            };
            let px = [value[0], value[1], value[2]];
            let diff = max_diff(px, target);
            if diff < best_diff {
                best_diff = diff;
                best_pixel = px;
            }
        }
    }
    let distance = i32::from(max_diff(target, background));
    let tolerance = (f64::from(distance) * 0.45).round().max(10.0) as u8;
    assert!(
        best_diff <= tolerance,
        "{label}: 区域 {rect:?} 内最接近 {target:?} 的像素 {best_pixel:?} 差 {best_diff} > 容差 {tolerance}（背景 {background:?}）"
    );
}

/// 收集几何中指定尺寸、位于给定区域的 Box 节点（用于定位依赖文本宽度的 trailing 图标/忙态槽）。
fn boxes_of_size(
    geometry: &ViewGeometry,
    side: f64,
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
) -> Vec<Rect> {
    geometry
        .nodes()
        .iter()
        .map(|node| node.border_box)
        .filter(|rect| {
            (rect.size.width - side).abs() < 0.01
                && (rect.size.height - side).abs() < 0.01
                && rect.origin.x >= x_min
                && rect.origin.x <= x_max
                && rect.origin.y >= y_min
                && rect.origin.y <= y_max
        })
        .collect()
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

#[test]
fn component_icons_render_and_follow_state_over_real_window() {
    let host_theme = theme();
    let space_3 = host_theme.snapshot().get(tokens::SPACE_3).dp();
    let space_5 = host_theme.snapshot().get(tokens::SPACE_5).dp();
    let padding_x = host_theme.snapshot().get(tokens::SPACE_4).dp();
    let control_md = host_theme.snapshot().get(tokens::CONTROL_MD).dp();
    let control_lg = host_theme.snapshot().get(tokens::CONTROL_LG).dp();
    let icon_lg = host_theme.snapshot().get(tokens::ICON_LG).dp();
    let icon_md = host_theme.snapshot().get(tokens::ICON_MD).dp();
    let bg_surface = rgb(&host_theme, tokens::BG_SURFACE);
    let text_primary = rgb(&host_theme, tokens::TEXT_PRIMARY);
    let text_onaccent = rgb(&host_theme, tokens::TEXT_ONACCENT);
    let text_disabled = rgb(&host_theme, tokens::TEXT_DISABLED);
    assert!(
        (control_md - 32.0).abs() < 1e-9 && (control_lg - 40.0).abs() < 1e-9,
        "控件高度 token 初值"
    );
    assert!(
        (icon_lg - 24.0).abs() < 1e-9 && (icon_md - 20.0).abs() < 1e-9,
        "图标槽 token 初值"
    );

    let row1_y = space_5;
    let row2_y = row1_y + control_lg + space_3;
    let row3_y = row2_y + control_lg + space_3;
    let row4_y = row3_y + control_lg + space_3;
    let row5_y = row4_y + control_lg + space_3;
    let row_center = |row_y: f64| row_y + control_lg / 2.0;
    // 行 1：IconButton primary Lg（x=space.5..+40）、secondary Md（再 +space.3，32dp 高在 40 行内垂直居中）、danger disabled Lg。
    let primary_icon_x = space_5 + control_lg / 2.0;
    let secondary_box_x = space_5 + control_lg + space_3;
    let secondary_icon_x = secondary_box_x + control_md / 2.0;
    let disabled_icon_box_x = secondary_box_x + control_md + space_3;
    let disabled_icon_x = disabled_icon_box_x + control_lg / 2.0;
    // 行 2/3/5：Button 左内边距后紧跟 leading 图标。
    let leading_icon_x = space_5 + padding_x + icon_lg / 2.0;

    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        host_theme.clone(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        AppState::default(),
        view,
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");
    let initial = session.capture().expect("初始捕获");
    let image = &initial.image;
    // 行 1：三个 IconButton 的图标像素与 tone。
    assert_probe(
        image,
        primary_icon_x,
        row_center(row1_y),
        text_onaccent,
        "primary IconButton 图标 tone OnAccent",
    );
    assert_ink(
        image,
        (
            secondary_icon_x - icon_md / 2.0,
            row_center(row1_y) - icon_md / 2.0,
            secondary_icon_x + icon_md / 2.0,
            row_center(row1_y) + icon_md / 2.0,
        ),
        text_primary,
        bg_surface,
        "secondary IconButton 图标 tone Primary",
    );
    assert_probe(
        image,
        disabled_icon_x,
        row_center(row1_y),
        text_disabled,
        "danger disabled IconButton 图标 tone Disabled",
    );
    // 行 2：primary Button leading + trailing 图标都在 primary 表面内以 OnAccent 绘制。
    assert_probe(
        image,
        leading_icon_x,
        row_center(row2_y),
        text_onaccent,
        "Button leading_icon 像素 tone OnAccent",
    );
    let trailing_nodes = boxes_of_size(
        &initial.geometry,
        icon_lg,
        leading_icon_x + 1.0,
        300.0,
        row2_y,
        row2_y + control_lg,
    );
    assert_eq!(
        trailing_nodes.len(),
        1,
        "行 2 Button 的 24dp trailing 图标槽应唯一"
    );
    let trailing = trailing_nodes[0];
    let trailing_x = trailing.origin.x + icon_lg / 2.0;
    let trailing_y = trailing.origin.y + icon_lg / 2.0;
    assert!(
        trailing.origin.x > leading_icon_x + icon_lg
            && trailing.origin.y >= row2_y
            && trailing.origin.y + icon_lg <= row2_y + control_lg,
        "trailing 图标槽 {trailing:?} 应位于 leading 图标右侧且行内"
    );
    assert_probe(
        image,
        trailing_x,
        trailing_y,
        text_onaccent,
        "Button trailing_icon 像素 tone OnAccent",
    );
    // 行 3：disabled Button 的 leading 图标 tone Disabled。
    assert_probe(
        image,
        leading_icon_x,
        row_center(row3_y),
        text_disabled,
        "disabled Button leading_icon tone Disabled",
    );
    // 行 4：loading Button 的忙态圆点替代 leading（24dp 槽内 8dp 圆点），且不绘制 trailing 图标。
    let busy_box_x = space_5 + padding_x;
    let busy_rect = (
        busy_box_x,
        row4_y + (control_lg - icon_lg) / 2.0,
        busy_box_x + icon_lg,
        row4_y + (control_lg + icon_lg) / 2.0,
    );
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (u32::MAX, 0_u32, u32::MAX, 0_u32);
    for y in (busy_rect.1.ceil() as u32)..(busy_rect.3.floor() as u32) {
        for x in (busy_rect.0.ceil() as u32)..(busy_rect.2.floor() as u32) {
            let value = image.pixel(x, y).expect("像素在图像内");
            let px = [value[0], value[1], value[2]];
            if max_diff(px, bg_surface) > 24 {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    assert!(
        min_x <= max_x && min_y <= max_y,
        "loading Button 的忙态槽内应有可见圆点墨迹"
    );
    let busy_width = f64::from(max_x - min_x + 1);
    let busy_height = f64::from(max_y - min_y + 1);
    assert!(
        busy_width <= 10.0 && busy_height <= 10.0,
        "loading 忙态圆点应约 8dp（不是 24dp 图标）：墨迹宽 {busy_width} 高 {busy_height}"
    );
    let loading_slots = boxes_of_size(
        &initial.geometry,
        icon_lg,
        space_5,
        300.0,
        row4_y,
        row4_y + control_lg,
    );
    assert_eq!(
        loading_slots.len(),
        1,
        "loading Button 只有忙态槽（无 trailing 图标）：{loading_slots:?}"
    );
    // 行 5：secondary Button 的 leading 图标 tone Primary（bg.surface 上）。
    assert_probe(
        image,
        leading_icon_x,
        row_center(row5_y),
        text_primary,
        "secondary Button leading_icon tone Primary",
    );

    // ===== IconButton primary：hover/pressed 下图标保持 OnAccent，释放激活一次 =====
    run(
        &mut session,
        InputScript::new().hover(primary_icon_x, row_center(row1_y)),
    );
    let hovered = session.capture().expect("悬停捕获");
    assert_probe(
        &hovered.image,
        primary_icon_x,
        row_center(row1_y),
        text_onaccent,
        "hover primary IconButton 图标仍 OnAccent",
    );
    run(
        &mut session,
        InputScript::new().pointer_down(primary_icon_x, row_center(row1_y)),
    );
    let pressed = session.capture().expect("按下捕获");
    assert_probe(
        &pressed.image,
        primary_icon_x,
        row_center(row1_y),
        text_onaccent,
        "pressed primary IconButton 图标仍 OnAccent",
    );
    run(
        &mut session,
        InputScript::new().pointer_up(primary_icon_x, row_center(row1_y)),
    );
    retry_until_log(&mut session, &["primary-icon"], |session| {
        run(
            session,
            InputScript::new()
                .pointer_down(primary_icon_x, row_center(row1_y))
                .pointer_up(primary_icon_x, row_center(row1_y)),
        );
    });
    assert_eq!(
        session.state().log,
        vec!["primary-icon"],
        "primary IconButton 释放激活一次"
    );

    // ===== secondary IconButton 点击激活：图标在状态层之上仍为 Primary =====
    run(
        &mut session,
        InputScript::new().click(secondary_icon_x, row_center(row1_y)),
    );
    retry_until_log(
        &mut session,
        &["primary-icon", "secondary-icon"],
        |session| {
            run(
                session,
                InputScript::new().click(secondary_icon_x, row_center(row1_y)),
            );
        },
    );
    assert_eq!(
        session.state().log,
        vec!["primary-icon", "secondary-icon"],
        "secondary IconButton 点击激活一次"
    );
    let after_secondary = session.capture().expect("secondary 点击后捕获");
    assert_ink(
        &after_secondary.image,
        (
            secondary_icon_x - icon_md / 2.0,
            row_center(row1_y) - icon_md / 2.0,
            secondary_icon_x + icon_md / 2.0,
            row_center(row1_y) + icon_md / 2.0,
        ),
        text_primary,
        bg_surface,
        "点击后 secondary IconButton 图标仍 Primary",
    );

    // ===== disabled IconButton：点击不激活、不改变 tone =====
    run(
        &mut session,
        InputScript::new().click(disabled_icon_x, row_center(row1_y)),
    );
    assert_eq!(
        session.state().log,
        vec!["primary-icon", "secondary-icon"],
        "disabled IconButton 点击不激活"
    );
    let after_disabled = session.capture().expect("disabled 点击后捕获");
    assert_probe(
        &after_disabled.image,
        disabled_icon_x,
        row_center(row1_y),
        text_disabled,
        "disabled IconButton 点击后仍 Disabled",
    );

    // ===== Button primary leading+trailing：hover/pressed 图标不变，释放激活一次，重建后仍在 =====
    run(
        &mut session,
        InputScript::new().hover(leading_icon_x, row_center(row2_y)),
    );
    let button_hover = session.capture().expect("按钮悬停捕获");
    assert_probe(
        &button_hover.image,
        leading_icon_x,
        row_center(row2_y),
        text_onaccent,
        "hover Button leading 图标仍 OnAccent",
    );
    assert_probe(
        &button_hover.image,
        trailing_x,
        trailing_y,
        text_onaccent,
        "hover Button trailing 图标仍 OnAccent",
    );
    run(
        &mut session,
        InputScript::new().pointer_down(leading_icon_x, row_center(row2_y)),
    );
    let button_pressed = session.capture().expect("按钮按下捕获");
    assert_probe(
        &button_pressed.image,
        leading_icon_x,
        row_center(row2_y),
        text_onaccent,
        "pressed Button leading 图标仍 OnAccent",
    );
    assert_probe(
        &button_pressed.image,
        trailing_x,
        trailing_y,
        text_onaccent,
        "pressed Button trailing 图标仍 OnAccent",
    );
    run(
        &mut session,
        InputScript::new().pointer_up(leading_icon_x, row_center(row2_y)),
    );
    retry_until_log(
        &mut session,
        &["primary-icon", "secondary-icon", "leading-trailing"],
        |session| {
            run(
                session,
                InputScript::new()
                    .pointer_down(leading_icon_x, row_center(row2_y))
                    .pointer_up(leading_icon_x, row_center(row2_y)),
            );
        },
    );
    assert_eq!(
        session.state().log,
        vec!["primary-icon", "secondary-icon", "leading-trailing"],
        "Button 在 leading 图标上释放激活一次"
    );
    let after_button = session.capture().expect("按钮激活后捕获");
    assert_probe(
        &after_button.image,
        leading_icon_x,
        row_center(row2_y),
        text_onaccent,
        "重建后 Button leading 图标仍在",
    );
    assert_probe(
        &after_button.image,
        trailing_x,
        trailing_y,
        text_onaccent,
        "重建后 Button trailing 图标仍在",
    );

    // ===== disabled Button：点击不激活，图标保持 Disabled =====
    run(
        &mut session,
        InputScript::new().click(space_5 + 24.0, row_center(row3_y)),
    );
    assert_eq!(
        session.state().log,
        vec!["primary-icon", "secondary-icon", "leading-trailing"],
        "disabled Button 点击不激活"
    );
    let after_disabled_button = session.capture().expect("disabled 按钮捕获");
    assert_probe(
        &after_disabled_button.image,
        leading_icon_x,
        row_center(row3_y),
        text_disabled,
        "disabled Button 点击后仍 Disabled",
    );

    // ===== loading Button：点击不激活，忙态圆点仍在 =====
    run(
        &mut session,
        InputScript::new().click(space_5 + 24.0, row_center(row4_y)),
    );
    assert_eq!(
        session.state().log,
        vec!["primary-icon", "secondary-icon", "leading-trailing"],
        "loading Button 点击不激活"
    );
    let after_loading = session.capture().expect("loading 按钮捕获");
    let busy_center = pixel(
        &after_loading.image,
        busy_box_x + icon_lg / 2.0,
        row_center(row4_y),
    );
    assert!(
        max_diff(busy_center, bg_surface) > 24,
        "loading 点击后忙态圆点仍可见：{busy_center:?} vs {bg_surface:?}"
    );

    // ===== secondary Button leading：hover/pressed 下 tone 保持 Primary，释放激活一次 =====
    run(
        &mut session,
        InputScript::new().hover(leading_icon_x, row_center(row5_y)),
    );
    let secondary_hover = session.capture().expect("secondary 按钮悬停捕获");
    assert_probe(
        &secondary_hover.image,
        leading_icon_x,
        row_center(row5_y),
        text_primary,
        "hover secondary Button 图标仍 Primary",
    );
    run(
        &mut session,
        InputScript::new().pointer_down(leading_icon_x, row_center(row5_y)),
    );
    let secondary_pressed = session.capture().expect("secondary 按钮按下捕获");
    assert_probe(
        &secondary_pressed.image,
        leading_icon_x,
        row_center(row5_y),
        text_primary,
        "pressed secondary Button 图标仍 Primary",
    );
    run(
        &mut session,
        InputScript::new().pointer_up(leading_icon_x, row_center(row5_y)),
    );
    retry_until_log(
        &mut session,
        &[
            "primary-icon",
            "secondary-icon",
            "leading-trailing",
            "secondary-leading",
        ],
        |session| {
            run(
                session,
                InputScript::new()
                    .pointer_down(leading_icon_x, row_center(row5_y))
                    .pointer_up(leading_icon_x, row_center(row5_y)),
            );
        },
    );
    assert_eq!(
        session.state().log,
        vec![
            "primary-icon",
            "secondary-icon",
            "leading-trailing",
            "secondary-leading"
        ],
        "secondary Button 在 leading 图标上释放激活一次"
    );
}
