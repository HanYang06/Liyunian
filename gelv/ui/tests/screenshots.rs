#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::similar_names
)]
//! 真实窗口截图与几何基线：四 profile × 四有效 UiScale（100/125/150/200%）。
//!
//! 每个用例用公开 API 搭同一个 Box 场景（背景、边框、圆角、内边距、矩形裁剪、不裁剪溢出、
//! 圆角父容器里的方形子内容），在一个真实窗口里渲染并读回图像与几何，然后：
//! 1. 对 16 张截图与 16 份几何 JSON 做基准比较（更新用 GELV_UPDATE_BASELINES=1，需评审）；
//! 2. 断言语义几何不变量（border box = content + padding + border、clip 沿 padding box、
//!    有效裁剪是交集、物理像素取整规则）；
//! 3. 按几何计算的坐标采样像素，断言背景 / 边框 / 圆角外 / padding 区 / 裁剪内外 / 圆角父容器
//!    方形子内容泄漏等结果与真实主题 token 值一致。
//!
//! 失败时把实际图、差异图、几何 JSON 与报告写到 target/gelv-ui-failures/<case>/。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::testing::{
    self, CapturedImage, RenderCase, RenderedCase, diff_images, load_png, save_png,
};
use gelv_ui::{Box, SizeRule, Theme, UiScale, tokens};

const PROFILES: [ThemeProfile; 4] = [
    ThemeProfile::Light,
    ThemeProfile::Dark,
    ThemeProfile::LightHigh,
    ThemeProfile::DarkHigh,
];
const SCALES: [f32; 4] = [1.0, 1.25, 1.5, 2.0];
const VIEWPORT_LOGICAL_WIDTH: f64 = 1280.0;
const VIEWPORT_LOGICAL_HEIGHT: f64 = 800.0;

/// 基准目录：gelv/ui/tests/baselines。
fn baseline_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/baselines")
}

/// 失败诊断目录：<workspace>/target/gelv-ui-failures。
fn failure_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/gelv-ui-failures")
}

/// 用例名：<profile>-<scale 百分比整数>，如 light-100、dark-high-200。
fn case_name(profile: ThemeProfile, scale: UiScale) -> String {
    format!("{}-{:.0}", profile.name(), scale.effective() * 100.0)
}

/// 基线场景：四个盒子演示背景/边框/圆角/内距、padding box 裁剪、不裁剪溢出与圆角父容器里的方角子内容。
///
/// 布局（dp，外层 wrapper 位于 (24,24)、内距 24，内容原点 (48,48)；子项以 SPACE_10=96dp 的偏移排成 2×2）：
/// - 0.0.0 A：表面卡片（BG_SURFACE、BORDER_DEFAULT×BORDER_2、RADIUS_5、padding SPACE_4）；内含 accent 芯片。
/// - 0.0.1 B：裁剪溢出卡（BG_SUBTLE、BORDER_SUBTLE×BORDER_1、RADIUS_6、padding SPACE_3、clip=true）；
///   子项 96×32dp 从 (161,65) 延伸到右边 257dp，被裁在 padding box 右边 239dp。
/// - 0.0.2 D：圆角父盒（BG_RAISED、RADIUS_FULL → 48dp 圆、clip=true），左上角放 32×32dp 的 DANGER 子方块；
///   矩形裁剪不切圆角，子方块在圆角外仍可见。
/// - 0.0.3 C：同样式但 clip=false；子项从 (161,161) 延伸出父盒右边 240dp，可见。
fn scene() -> Box {
    let wrapper = Box::new()
        .offset(tokens::SPACE_6, tokens::SPACE_6)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .padding(tokens::SPACE_6);
    let card_a = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .padding(tokens::SPACE_4)
        .background(tokens::BG_SURFACE)
        .border(tokens::BORDER_DEFAULT, tokens::BORDER_2)
        .radius(tokens::RADIUS_5)
        .child(
            Box::new()
                .offset(tokens::SPACE_4, tokens::SPACE_4)
                .width(SizeRule::fixed(tokens::SPACE_8))
                .height(SizeRule::fixed(tokens::SPACE_7))
                .background(tokens::ACCENT_DEFAULT)
                .radius(tokens::RADIUS_3),
        );
    let overflow_child = || {
        Box::new()
            .offset(tokens::SPACE_3, tokens::SPACE_3)
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_7))
            .background(tokens::INFO_DEFAULT)
            .radius(tokens::RADIUS_2)
    };
    let card_b = Box::new()
        .offset(tokens::SPACE_10, tokens::SPACE_0)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .padding(tokens::SPACE_3)
        .background(tokens::BG_SUBTLE)
        .border(tokens::BORDER_SUBTLE, tokens::BORDER_1)
        .radius(tokens::RADIUS_6)
        .clip(true)
        .child(overflow_child());
    let card_d = Box::new()
        .offset(tokens::SPACE_0, tokens::SPACE_10)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .background(tokens::BG_RAISED)
        .radius(tokens::RADIUS_FULL)
        .clip(true)
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_7))
                .height(SizeRule::fixed(tokens::SPACE_7))
                .background(tokens::DANGER_DEFAULT),
        );
    let card_c = Box::new()
        .offset(tokens::SPACE_10, tokens::SPACE_10)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .padding(tokens::SPACE_3)
        .background(tokens::BG_SUBTLE)
        .border(tokens::BORDER_SUBTLE, tokens::BORDER_1)
        .radius(tokens::RADIUS_6)
        .clip(false)
        .child(overflow_child());
    Box::new().background(tokens::BG_CANVAS).child(
        wrapper
            .child(card_a)
            .child(card_b)
            .child(card_d)
            .child(card_c),
    )
}

fn build_cases() -> (Vec<RenderCase>, BTreeMap<String, Theme>) {
    let mut cases = Vec::new();
    let mut themes = BTreeMap::new();
    for profile in PROFILES {
        let theme = testing::repository_theme(profile).expect("仓库真实主题必须能 prepare");
        for scale in SCALES {
            let ui_scale = UiScale::new(scale).expect("测试缩放必须合法");
            let name = case_name(profile, ui_scale);
            themes.insert(name.clone(), theme.clone());
            cases.push(RenderCase {
                name,
                theme: theme.clone(),
                ui_scale,
                scene: scene(),
            });
        }
    }
    (cases, themes)
}

fn approx(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() < 1e-6
}

fn expect_rect(
    node: &gelv_ui::testing::NodeGeometry,
    field: &str,
    actual: gelv_ui::geometry::Rect,
    expected: (f64, f64, f64, f64),
    failures: &mut Vec<String>,
) {
    let ok = approx(actual.origin.x, expected.0)
        && approx(actual.origin.y, expected.1)
        && approx(actual.size.width, expected.2)
        && approx(actual.size.height, expected.3);
    if !ok {
        failures.push(format!(
            "{} {field} 期望 ({}, {}, {}, {}) 实际 ({}, {}, {}, {})",
            node.path,
            expected.0,
            expected.1,
            expected.2,
            expected.3,
            actual.origin.x,
            actual.origin.y,
            actual.size.width,
            actual.size.height
        ));
    }
}

fn expect_px(
    node: &gelv_ui::testing::NodeGeometry,
    field: &str,
    actual: gelv_ui::testing::PixelRect,
    dp: (f64, f64, f64, f64),
    effective: f64,
    failures: &mut Vec<String>,
) {
    let expected_x = (dp.0 * effective).round() as i32;
    let expected_y = (dp.1 * effective).round() as i32;
    let expected_right = ((dp.0 + dp.2) * effective).round() as i32;
    let expected_bottom = ((dp.1 + dp.3) * effective).round() as i32;
    let expected = (
        expected_x,
        expected_y,
        (expected_right - expected_x).max(0),
        (expected_bottom - expected_y).max(0),
    );
    if (actual.x, actual.y, actual.width, actual.height) != expected {
        failures.push(format!(
            "{} {field} 物理像素期望 {:?} 实际 ({}, {}, {}, {})",
            node.path, expected, actual.x, actual.y, actual.width, actual.height
        ));
    }
}

fn dp_token(theme: &Theme, token: Token<gelv_token::Length>) -> f64 {
    theme.snapshot().get(token).dp()
}

fn rgb_of(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

/// 按 dp 坐标（向下取整到物理像素）取颜色，返回 RGB；越界时记录失败。
fn sample_dp(
    image: &CapturedImage,
    effective: f64,
    x_dp: f64,
    y_dp: f64,
    label: &str,
    failures: &mut Vec<String>,
) -> Option<[u8; 3]> {
    let x = (x_dp * effective).floor() as i64;
    let y = (y_dp * effective).floor() as i64;
    if x < 0 || y < 0 || x >= i64::from(image.width()) || y >= i64::from(image.height()) {
        failures.push(format!(
            "{label} 采样点越界: dp=({x_dp},{y_dp}) -> px=({x},{y})"
        ));
        return None;
    }
    let pixel = image.pixel(x as u32, y as u32)?;
    Some([pixel[0], pixel[1], pixel[2]])
}

fn expect_color(
    image: &CapturedImage,
    effective: f64,
    theme: &Theme,
    token: Token<Color>,
    x_dp: f64,
    y_dp: f64,
    label: &str,
    failures: &mut Vec<String>,
) {
    let expected = rgb_of(theme, token);
    if let Some(actual) = sample_dp(image, effective, x_dp, y_dp, label, failures)
        && actual != expected
    {
        failures.push(format!(
            "{label}: 期望 {:?}（{}）实际 {:?} 于 dp=({x_dp},{y_dp})",
            expected,
            token.key(),
            actual
        ));
    }
}

fn expect_pixel_color(
    image: &CapturedImage,
    x: u32,
    y: u32,
    expected: [u8; 3],
    label: &str,
    failures: &mut Vec<String>,
) {
    match image.pixel(x, y) {
        Some(pixel) => {
            let actual = [pixel[0], pixel[1], pixel[2]];
            if actual != expected {
                failures.push(format!(
                    "{label}: 期望 {expected:?} 实际 {actual:?} 于 px=({x},{y})"
                ));
            }
        }
        None => failures.push(format!("{label}: 像素越界 ({x},{y})")),
    }
}

fn render_px_rect(rect: gelv_ui::geometry::Rect, effective: f64) -> gelv_ui::testing::PixelRect {
    let x = (rect.origin.x * effective).round() as i32;
    let y = (rect.origin.y * effective).round() as i32;
    let right = (rect.right() * effective).round() as i32;
    let bottom = (rect.bottom() * effective).round() as i32;
    gelv_ui::testing::PixelRect {
        x,
        y,
        width: (right - x).max(0),
        height: (bottom - y).max(0),
    }
}

/// 校验一个用例：几何、物理取整、像素探针与基准（截图 + 几何 JSON）。
fn verify_case(
    case: &RenderedCase,
    session: &testing::RenderSession,
    theme: &Theme,
    update: bool,
    baseline_root: &Path,
    failures: &mut Vec<String>,
) {
    let effective = f64::from(case.ui_scale.effective());
    let system = f64::from(session.system_scale);
    let app_scale = effective / system;
    let s0 = dp_token(theme, tokens::SPACE_0);
    let s3 = dp_token(theme, tokens::SPACE_3);
    let s4 = dp_token(theme, tokens::SPACE_4);
    let s6 = dp_token(theme, tokens::SPACE_6);
    let s7 = dp_token(theme, tokens::SPACE_7);
    let s8 = dp_token(theme, tokens::SPACE_8);
    let s10 = dp_token(theme, tokens::SPACE_10);
    let b1 = dp_token(theme, tokens::BORDER_1);
    let b2 = dp_token(theme, tokens::BORDER_2);
    let r2 = dp_token(theme, tokens::RADIUS_2);
    let r3 = dp_token(theme, tokens::RADIUS_3);
    let r5 = dp_token(theme, tokens::RADIUS_5);
    let r6 = dp_token(theme, tokens::RADIUS_6);
    let r_full = dp_token(theme, tokens::RADIUS_FULL);
    let report = &case.geometry;
    if case.profile != theme.profile().name() {
        failures.push(format!("profile 元数据不符: {}", case.profile));
    }
    if !approx(f64::from(report.ui_scale), effective)
        || !approx(f64::from(report.system_scale), system)
    {
        failures.push(format!("缩放元数据不符: {:?}", report.ui_scale));
    }
    let expected_image = (
        (VIEWPORT_LOGICAL_WIDTH * system).round() as u32,
        (VIEWPORT_LOGICAL_HEIGHT * system).round() as u32,
    );
    if (case.image.width(), case.image.height()) != expected_image {
        failures.push(format!(
            "图像尺寸期望 {:?} 实际 ({}, {})",
            expected_image,
            case.image.width(),
            case.image.height()
        ));
    }
    if (report.image_size.0, report.image_size.1) != expected_image {
        failures.push(format!("几何报告图像尺寸不符: {:?}", report.image_size));
    }
    let root_w_dp = VIEWPORT_LOGICAL_WIDTH / app_scale;
    let root_h_dp = VIEWPORT_LOGICAL_HEIGHT / app_scale;
    let Some(root) = report.node("0") else {
        failures.push("缺少根节点 0".to_string());
        return;
    };
    expect_rect(
        root,
        "border_box",
        root.border_box,
        (s0, s0, root_w_dp, root_h_dp),
        failures,
    );
    let Some(wrapper) = report.node("0.0") else {
        failures.push("缺少 wrapper 节点 0.0".to_string());
        return;
    };
    let origin = s6 + s6;
    expect_rect(
        wrapper,
        "border_box",
        wrapper.border_box,
        (s6, s6, s10, s10),
        failures,
    );
    expect_rect(
        wrapper,
        "content_box",
        wrapper.content_box,
        (origin, origin, s10 - 2.0 * s6, s10 - 2.0 * s6),
        failures,
    );
    // ---- A：表面卡片 + 内距 + 边框 + 圆角 + 芯片 ----
    let Some(card_a) = report.node("0.0.0") else {
        failures.push("缺少 A 节点 0.0.0".to_string());
        return;
    };
    let a_x = origin;
    let a_y = origin;
    expect_rect(
        card_a,
        "border_box",
        card_a.border_box,
        (a_x, a_y, s10, s10),
        failures,
    );
    expect_rect(
        card_a,
        "padding_box",
        card_a.padding_box,
        (a_x + b2, a_y + b2, s10 - 2.0 * b2, s10 - 2.0 * b2),
        failures,
    );
    expect_rect(
        card_a,
        "content_box",
        card_a.content_box,
        (
            a_x + b2 + s4,
            a_y + b2 + s4,
            s10 - 2.0 * b2 - 2.0 * s4,
            s10 - 2.0 * b2 - 2.0 * s4,
        ),
        failures,
    );
    if card_a.clip || card_a.clip_rect.is_some() || card_a.effective_clip.is_some() {
        failures.push("A 不应裁剪，也不应被裁剪".to_string());
    }
    if card_a.background.as_deref() != Some(tokens::BG_SURFACE.key())
        || card_a.border_color.as_deref() != Some(tokens::BORDER_DEFAULT.key())
    {
        failures.push(format!(
            "A 的 token 记录不符: {:?} / {:?}",
            card_a.background, card_a.border_color
        ));
    }
    if !approx(card_a.border_width, b2) || !approx(card_a.padding, s4) || !approx(card_a.radius, r5)
    {
        failures.push(format!(
            "A 的边框/内距/圆角不符: {}/{}/{}",
            card_a.border_width, card_a.padding, card_a.radius
        ));
    }
    let a_bb = card_a.physical.border_box;
    let a_bpx = card_a.physical.border_width_px;
    if a_bpx != (b2 * effective).round() as i32 || a_bpx < 1 {
        failures.push(format!("A 的边框物理线宽不符: {a_bpx}"));
    }
    let Some(chip) = report.node("0.0.0.0") else {
        failures.push("缺少 A 芯片节点 0.0.0.0".to_string());
        return;
    };
    let chip_x = a_x + b2 + s4 + s4;
    let chip_y = a_y + b2 + s4 + s4;
    expect_rect(
        chip,
        "border_box",
        chip.border_box,
        (chip_x, chip_y, s8, s7),
        failures,
    );
    if !approx(chip.radius, r3) || chip.background.as_deref() != Some(tokens::ACCENT_DEFAULT.key())
    {
        failures.push(format!(
            "芯片 token 记录不符: radius={} bg={:?}",
            chip.radius, chip.background
        ));
    }
    expect_px(
        chip,
        "border_box",
        chip.physical.border_box,
        (chip_x, chip_y, s8, s7),
        effective,
        failures,
    );
    // ---- B：裁剪溢出（padding box 边界）----
    let b_x = origin + s10;
    let Some(card_b) = report.node("0.0.1") else {
        failures.push("缺少 B 节点 0.0.1".to_string());
        return;
    };
    expect_rect(
        card_b,
        "border_box",
        card_b.border_box,
        (b_x, origin, s10, s10),
        failures,
    );
    expect_rect(
        card_b,
        "padding_box",
        card_b.padding_box,
        (b_x + b1, origin + b1, s10 - 2.0 * b1, s10 - 2.0 * b1),
        failures,
    );
    expect_rect(
        card_b,
        "content_box",
        card_b.content_box,
        (
            b_x + b1 + s3,
            origin + b1 + s3,
            s10 - 2.0 * b1 - 2.0 * s3,
            s10 - 2.0 * b1 - 2.0 * s3,
        ),
        failures,
    );
    if !card_b.clip || card_b.clip_rect != Some(card_b.padding_box) {
        failures.push(format!(
            "B 的裁剪矩形必须等于 padding box: {:?}",
            card_b.clip_rect
        ));
    }
    if card_b.effective_clip != Some(card_b.padding_box) {
        failures.push(format!(
            "B 的有效裁剪应是自身 padding box: {:?}",
            card_b.effective_clip
        ));
    }
    if !approx(card_b.radius, r6) || !approx(card_b.padding, s3) || !approx(card_b.border_width, b1)
    {
        failures.push("B 的边框/内距/圆角不符".to_string());
    }
    let b_child_x = b_x + b1 + s3 + s3;
    let b_child_y = origin + b1 + s3 + s3;
    let Some(b_child) = report.node("0.0.1.0") else {
        failures.push("缺少 B 子节点 0.0.1.0".to_string());
        return;
    };
    expect_rect(
        b_child,
        "border_box",
        b_child.border_box,
        (b_child_x, b_child_y, s10, s7),
        failures,
    );
    if b_child.clip_rect.is_some() {
        failures.push("B 子项自身不裁剪".to_string());
    }
    if b_child.effective_clip != Some(card_b.padding_box) {
        failures.push(format!(
            "B 子项的有效裁剪应是父 padding box: {:?}",
            b_child.effective_clip
        ));
    }
    if b_child.background.as_deref() != Some(tokens::INFO_DEFAULT.key()) {
        failures.push(format!("B 子项背景 token 不符: {:?}", b_child.background));
    }
    if !approx(b_child.radius, r2) {
        failures.push(format!("B 子项圆角不符: {}", b_child.radius));
    }
    // ---- D：圆角父容器 + 方形子内容（clip 只沿矩形边界）----
    let d_x = origin;
    let d_y = origin + s10;
    let Some(card_d) = report.node("0.0.2") else {
        failures.push("缺少 D 节点 0.0.2".to_string());
        return;
    };
    expect_rect(
        card_d,
        "border_box",
        card_d.border_box,
        (d_x, d_y, s10, s10),
        failures,
    );
    if !approx(card_d.radius, r_full.min(s10.min(s10) / 2.0)) {
        failures.push(format!("D 的圆角应夹到半边长: {}", card_d.radius));
    }
    if !card_d.clip || card_d.clip_rect != Some(card_d.padding_box) {
        failures.push("D 的裁剪矩形必须等于 padding box".to_string());
    }
    let Some(d_child) = report.node("0.0.2.0") else {
        failures.push("缺少 D 子节点 0.0.2.0".to_string());
        return;
    };
    expect_rect(
        d_child,
        "border_box",
        d_child.border_box,
        (d_x, d_y, s7, s7),
        failures,
    );
    if d_child.effective_clip != Some(card_d.padding_box) {
        failures.push("D 子项的有效裁剪应是父 padding box（矩形）".to_string());
    }
    // ---- C：不裁剪溢出 ----
    let c_x = origin + s10;
    let c_y = origin + s10;
    let Some(card_c) = report.node("0.0.3") else {
        failures.push("缺少 C 节点 0.0.3".to_string());
        return;
    };
    expect_rect(
        card_c,
        "border_box",
        card_c.border_box,
        (c_x, c_y, s10, s10),
        failures,
    );
    if card_c.clip || card_c.clip_rect.is_some() || card_c.effective_clip.is_some() {
        failures.push("C 不应裁剪，也不应被裁剪".to_string());
    }
    let c_child_x = c_x + b1 + s3 + s3;
    let c_child_y = c_y + b1 + s3 + s3;
    let Some(c_child) = report.node("0.0.3.0") else {
        failures.push("缺少 C 子节点 0.0.3.0".to_string());
        return;
    };
    expect_rect(
        c_child,
        "border_box",
        c_child.border_box,
        (c_child_x, c_child_y, s10, s7),
        failures,
    );
    if c_child.effective_clip.is_some() {
        failures.push("C 子项不应被裁剪".to_string());
    }
    // ---- 所有节点的物理取整与不变量 ----
    for node in &report.nodes {
        let dp = (
            node.border_box.origin.x,
            node.border_box.origin.y,
            node.border_box.size.width,
            node.border_box.size.height,
        );
        expect_px(
            node,
            "physical.border_box",
            node.physical.border_box,
            dp,
            effective,
            failures,
        );
        let pdp = (
            node.padding_box.origin.x,
            node.padding_box.origin.y,
            node.padding_box.size.width,
            node.padding_box.size.height,
        );
        expect_px(
            node,
            "physical.padding_box",
            node.physical.padding_box,
            pdp,
            effective,
            failures,
        );
        let lhs_w = node.border_box.size.width;
        let rhs_w = node.content_box.size.width + 2.0 * (node.border_width + node.padding);
        let lhs_h = node.border_box.size.height;
        let rhs_h = node.content_box.size.height + 2.0 * (node.border_width + node.padding);
        if !approx(lhs_w, rhs_w) || !approx(lhs_h, rhs_h) {
            failures.push(format!(
                "{} border box 不等于 content+padding+border（{lhs_w}×{lhs_h} vs {rhs_w}×{rhs_h}）",
                node.path
            ));
        }
        if node.clip && node.clip_rect != Some(node.padding_box) {
            failures.push(format!("{} clip_rect 必须等于 padding box", node.path));
        }
        if !node.clip && node.clip_rect.is_some() {
            failures.push(format!("{} 未开启 clip 却有 clip_rect", node.path));
        }
        if node.physical.border_width_px != (node.border_width * effective).round() as i32 {
            failures.push(format!("{} 物理边框线宽不符", node.path));
        }
        let expected_radius_px = ((node.radius * effective).round() as i32).min(
            node.physical
                .border_box
                .width
                .min(node.physical.border_box.height)
                / 2,
        );
        if node.physical.radius_px != expected_radius_px {
            failures.push(format!("{} 物理圆角不符", node.path));
        }
        if let Some(clip) = node.effective_clip {
            let expected = render_px_rect(clip, effective);
            if node.physical.effective_clip != Some(expected) {
                failures.push(format!("{} 物理有效裁剪不符", node.path));
            }
        } else if node.physical.effective_clip.is_some() {
            failures.push(format!("{} 不应有物理有效裁剪", node.path));
        }
    }
    // ---- 像素探针（坐标由几何推导出的物理像素）----
    let image = &case.image;
    expect_color(
        image,
        effective,
        theme,
        tokens::BG_CANVAS,
        600.0,
        400.0,
        "canvas 背景",
        failures,
    );
    expect_color(
        image,
        effective,
        theme,
        tokens::BG_SURFACE,
        125.0,
        120.0,
        "A 内容区背景",
        failures,
    );
    expect_color(
        image,
        effective,
        theme,
        tokens::BG_SURFACE,
        56.0,
        100.0,
        "A padding 区背景",
        failures,
    );
    expect_color(
        image,
        effective,
        theme,
        tokens::ACCENT_DEFAULT,
        chip_x + s8 / 2.0,
        chip_y + s7 / 2.0,
        "A 芯片中心",
        failures,
    );
    // A 的圆角外：左上角像素应为画布色（父级圆角背景没覆盖）。
    match image.pixel(a_bb.x.max(0) as u32, a_bb.y.max(0) as u32) {
        Some(pixel) => {
            let actual = [pixel[0], pixel[1], pixel[2]];
            let expected = rgb_of(theme, tokens::BG_CANVAS);
            if actual != expected {
                failures.push(format!(
                    "A 圆角外像素应为画布色 {expected:?} 实际 {actual:?}"
                ));
            }
        }
        None => failures.push("A 圆角像素采样越界".to_string()),
    }
    // A 顶边直边的边框环颜色（避开圆角与芯片）。
    let a_border_x = (a_bb.x + a_bb.width / 2).max(0) as u32;
    let a_border_y = (a_bb.y + a_bpx / 2).max(0) as u32;
    expect_pixel_color(
        image,
        a_border_x,
        a_border_y,
        rgb_of(theme, tokens::BORDER_DEFAULT),
        "A 顶边边框环",
        failures,
    );
    // B：边框环保持边框色（子项裁在 padding box 内，不盖边框）；padding 内可见子项；盒外被裁。
    let b_bb = card_b.physical.border_box;
    let b_border_y = (81.0 * effective).floor() as i32;
    let b_border_x = b_bb.x + b_bb.width - 1;
    let b_inside_x = card_b.physical.padding_box.x + card_b.physical.padding_box.width - 3;
    expect_pixel_color(
        image,
        b_border_x.max(0) as u32,
        b_border_y.max(0) as u32,
        rgb_of(theme, tokens::BORDER_SUBTLE),
        "B 右边框环（子项不得盖住）",
        failures,
    );
    expect_pixel_color(
        image,
        b_inside_x.max(0) as u32,
        b_border_y.max(0) as u32,
        rgb_of(theme, tokens::INFO_DEFAULT),
        "B padding 内的子项颜色",
        failures,
    );
    expect_color(
        image,
        effective,
        theme,
        tokens::BG_CANVAS,
        b_x + s10 + 6.0,
        81.0,
        "B 盒外被裁到画布",
        failures,
    );
    // C：同样位置的溢出子项不被裁剪，盖在盒外。
    expect_color(
        image,
        effective,
        theme,
        tokens::INFO_DEFAULT,
        c_x + s10 + 6.0,
        c_y + 33.0,
        "C 盒外溢出的子项（未裁剪）",
        failures,
    );
    expect_color(
        image,
        effective,
        theme,
        tokens::INFO_DEFAULT,
        200.0,
        177.0,
        "C 盒内子项颜色",
        failures,
    );
    // D：圆角父容器的左上角像素被方形子内容占据（矩形 clip 不切圆角）；圆内远离子项处是父背景。
    let d_bb = card_d.physical.border_box;
    expect_pixel_color(
        image,
        d_bb.x.max(0) as u32,
        d_bb.y.max(0) as u32,
        rgb_of(theme, tokens::DANGER_DEFAULT),
        "D 圆角外的方形子内容（矩形裁剪）",
        failures,
    );
    expect_color(
        image,
        effective,
        theme,
        tokens::BG_RAISED,
        d_x + 48.0,
        d_y + 6.0,
        "D 圆内顶部父背景",
        failures,
    );
    expect_color(
        image,
        effective,
        theme,
        tokens::DANGER_DEFAULT,
        d_x + 12.0,
        d_y + 12.0,
        "D 子方块内部",
        failures,
    );
    // ---- 基准比较 / 更新 ----
    let shot_path = baseline_root
        .join("screenshots")
        .join(format!("{}.png", case.name));
    let geometry_path = baseline_root
        .join("geometry")
        .join(format!("{}.json", case.name));
    if update {
        if let Err(error) = save_png(&shot_path, image) {
            failures.push(format!("写入截图基准失败: {error}"));
        }
        let text = serde_json::to_string_pretty(&report.to_json()).expect("几何 JSON 可序列化");
        if let Err(error) = fs::write(&geometry_path, format!("{text}\n")) {
            failures.push(format!("写入几何基准失败: {error}"));
        }
    } else {
        match load_png(&shot_path) {
            Ok(expected) => {
                let diff = diff_images(&expected, image);
                if !diff.same_size || diff.diff_pixels > 0 {
                    failures.push(format!(
                        "截图基准不一致: same_size={} diff_pixels={} max_channel_diff={}",
                        diff.same_size, diff.diff_pixels, diff.max_channel_diff
                    ));
                }
            }
            Err(error) => failures.push(format!("读取截图基准失败: {error}")),
        }
        match fs::read_to_string(&geometry_path) {
            Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
                Ok(expected) => {
                    let actual = report.to_json();
                    if expected != actual {
                        failures.push("几何基准 JSON 不一致".to_string());
                    }
                }
                Err(error) => failures.push(format!("解析几何基准失败: {error}")),
            },
            Err(error) => failures.push(format!("读取几何基准失败: {error}")),
        }
    }
}

fn fail_case(case: &RenderedCase, failures: &[String], baseline_root: &Path) {
    let dir = failure_root().join(&case.name);
    let _ = save_png(dir.join("actual.png"), &case.image);
    if let Ok(expected) = load_png(
        baseline_root
            .join("screenshots")
            .join(format!("{}.png", case.name)),
    ) {
        let diff = diff_images(&expected, &case.image);
        let _ = save_png(dir.join("diff.png"), &diff.diff_image);
    }
    let _ = fs::write(
        dir.join("geometry.json"),
        serde_json::to_string_pretty(&case.geometry.to_json()).expect("几何 JSON 可序列化"),
    );
    let _ = fs::write(dir.join("report.txt"), failures.join("\n"));
}

fn run(update: bool) {
    let (cases, themes) = build_cases();
    assert_eq!(cases.len(), 16, "四 profile × 四缩放");
    let session = testing::render_cases(cases).expect("真实窗口渲染会话必须成功");
    assert!(session.first_frame_ms > 0.0, "首帧耗时必须有读数");
    assert!(approx(
        session.viewport_logical.width,
        VIEWPORT_LOGICAL_WIDTH
    ));
    assert!(approx(
        session.viewport_logical.height,
        VIEWPORT_LOGICAL_HEIGHT
    ));
    let baselines = baseline_root();
    if update {
        fs::create_dir_all(baselines.join("screenshots")).expect("创建截图基准目录");
        fs::create_dir_all(baselines.join("geometry")).expect("创建几何基准目录");
        let manifest = serde_json::json!({
            "runner": format!("Windows 11；窗口 scale_factor={}（125% 显示）", session.system_scale),
            "logical_viewport": [VIEWPORT_LOGICAL_WIDTH, VIEWPORT_LOGICAL_HEIGHT],
            "profiles": ["light", "dark", "light-high", "dark-high"],
            "ui_scales": [1.0, 1.25, 1.5, 2.0],
            "fonts": "assets/fonts/ 动态扫描全部 TTF（当前 7 族 13 个，开窗前注册）",
            "notes": "同机同配置下逐字节比较（零容差）；跨机器/GPU/驱动时在固定 runner 重建基准后按 README 的容差策略比较。",
        });
        fs::write(
            baselines.join("manifest.json"),
            format!(
                "{}\n",
                serde_json::to_string_pretty(&manifest).expect("manifest 可序列化")
            ),
        )
        .expect("写入 baseline manifest");
    }
    let mut all_failures: Vec<String> = Vec::new();
    for case in &session.cases {
        let theme = themes.get(&case.name).expect("用例主题存在");
        let mut failures = Vec::new();
        verify_case(case, &session, theme, update, &baselines, &mut failures);
        if !failures.is_empty() {
            fail_case(case, &failures, &baselines);
            for failure in &failures {
                all_failures.push(format!("[{}] {failure}", case.name));
            }
        }
    }
    assert!(
        all_failures.is_empty(),
        "{} 处基线校验失败（诊断产物在 {}）:\n{}",
        all_failures.len(),
        failure_root().display(),
        all_failures.join("\n")
    );
    println!(
        "16 个用例（4 profile × 4 UiScale）基线、几何不变量与像素探针全部通过；首帧 {:.1} ms；系统缩放 {}",
        session.first_frame_ms, session.system_scale
    );
}

#[test]
fn four_profiles_by_four_scales_match_baselines() {
    let update = std::env::var_os("GELV_UPDATE_BASELINES").is_some();
    run(update);
}

/// 四 profile 都能用仓库真实主题准备出主题对象（不弹窗，快速核对）。
#[test]
fn repository_themes_prepare_for_all_profiles() {
    for profile in PROFILES {
        let theme = testing::repository_theme(profile).expect("真实主题必须能准备");
        assert_eq!(theme.profile(), profile);
    }
}
