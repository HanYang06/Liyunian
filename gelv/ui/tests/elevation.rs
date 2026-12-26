#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::float_cmp,
    clippy::similar_names
)]
//! 抬升与阴影的真实窗口验证：四 profile × 四有效 UiScale 的截图基线、像素探针与纯几何断言。
//!
//! 场景（dp，根铺满视口；用 token 嵌套偏移定位到绝对坐标）：
//! - 左上：`BG_SURFACE` 父面内的 `elevation.flat` 子盒（配对 canvas，无阴影、无边界）；
//! - 第一行：`elevation.raised`（x=224）、`elevation.overlay`（x=400）、`elevation.modal`（x=608），
//!   均 64×64dp、`RADIUS_6`、`clip(true)` 且含一个 accent 子块；各自带配对表面、边框与阴影；
//! - 第二行：带 `clip(true)` 的父容器（48,224，96×96dp，border 1dp、padding 8dp）里的
//!   `elevation.overlay` 子盒（65,241，64×64dp、自身也 `clip(true)`）：子盒阴影可见于父 padding 区，
//!   但越出父 padding box 的部分被祖先矩形 clip 裁掉；
//! - 第三行：一个同时写了 `.background(DANGER_DEFAULT)`、`.border(BORDER_STRONG, BORDER_2)` 与
//!   `.elevation(OVERLAY)` 的 48×48dp 卡片（48,352）：背景与边框颜色必须由等级配对覆盖，
//!   边框线宽 2dp 来自显式 `.border` 的线宽 token。
//!
//! 基线在 `tests/baselines/elevation/screenshots/<profile>-<scale>.png`；更新用
//! `GELV_UPDATE_ELEVATION_BASELINES=1 cargo test -p gelv-ui --test elevation`（需逐张审阅）。
//! 既有 16 张 `tests/baselines/screenshots/**` 基线不受本测试影响。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Length, Token};
use gelv_ui::geometry::{Point, Size};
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

/// 抬升基线根目录：`gelv/ui/tests/baselines/elevation`。
fn baseline_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/baselines/elevation")
}

/// 失败诊断目录：`<workspace>/target/gelv-ui-failures/elevation`。
fn failure_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/gelv-ui-failures/elevation")
}

/// 用例名：`<profile>-<scale 百分比整数>`。
fn case_name(profile: ThemeProfile, scale: UiScale) -> String {
    format!("{}-{:.0}", profile.name(), scale.effective() * 100.0)
}

/// 把子盒按若干 token 偏移嵌套定位到绝对 dp 坐标（每层偏移相对父 content 原点，父无 border/padding 时累加）。
fn at(xs: &[Token<Length>], ys: &[Token<Length>], child: Box) -> Box {
    let depth = xs.len().max(ys.len());
    let mut node = child;
    for index in (0..depth).rev() {
        let x = xs.get(index).copied().unwrap_or(tokens::SPACE_0);
        let y = ys.get(index).copied().unwrap_or(tokens::SPACE_0);
        node = Box::new().offset(x, y).child(node);
    }
    node
}

/// 嵌套定位后的最终盒子路径：根的子项 `root_index`，经过 `wrappers` 层包裹。
fn leaf_path(root_index: usize, wrappers: usize) -> String {
    format!("0.{root_index}{}", ".0".repeat(wrappers))
}

const RAISED_X: [Token<Length>; 3] = [tokens::SPACE_10, tokens::SPACE_10, tokens::SPACE_7];
const OVERLAY_X: [Token<Length>; 5] = [
    tokens::SPACE_10,
    tokens::SPACE_10,
    tokens::SPACE_10,
    tokens::SPACE_10,
    tokens::SPACE_5,
];
const MODAL_X: [Token<Length>; 7] = [
    tokens::SPACE_10,
    tokens::SPACE_10,
    tokens::SPACE_10,
    tokens::SPACE_10,
    tokens::SPACE_10,
    tokens::SPACE_10,
    tokens::SPACE_7,
];
const CLIP_Y: [Token<Length>; 3] = [tokens::SPACE_10, tokens::SPACE_10, tokens::SPACE_7];
const MISMATCH_Y: [Token<Length>; 4] = [
    tokens::SPACE_10,
    tokens::SPACE_10,
    tokens::SPACE_10,
    tokens::SPACE_9,
];
const ROW1_Y: [Token<Length>; 1] = [tokens::SPACE_8];
const START_XY: [Token<Length>; 1] = [tokens::SPACE_8];

/// 一个带圆角、clip 与小内容的抬升盒子（64×64dp，圆角 16dp）。
fn elevation_card(level: Token<gelv_token::Elevation>) -> Box {
    Box::new()
        .width(SizeRule::fixed(tokens::SPACE_9))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .radius(tokens::RADIUS_6)
        .clip(true)
        .elevation(level)
        .child(
            Box::new()
                .offset(tokens::SPACE_5, tokens::SPACE_5)
                .width(SizeRule::fixed(tokens::SPACE_2))
                .height(SizeRule::fixed(tokens::SPACE_2))
                .background(tokens::ACCENT_DEFAULT),
        )
}

/// 基线场景（见模块文档）。
fn scene() -> Box {
    // 0.0：BG_SURFACE 父面 + 内部 flat 子盒（64×64dp 在 (64,64)）。
    let flat_parent = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .background(tokens::BG_SURFACE)
        .child(
            Box::new()
                .offset(tokens::SPACE_5, tokens::SPACE_5)
                .width(SizeRule::fixed(tokens::SPACE_9))
                .height(SizeRule::fixed(tokens::SPACE_9))
                .radius(tokens::RADIUS_6)
                .elevation(tokens::ELEVATION_FLAT),
        );
    // 0.4：带 clip 的父容器与内部 overlay 子盒。
    let clipped_parent = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .padding(tokens::SPACE_3)
        .border(tokens::BORDER_SUBTLE, tokens::BORDER_1)
        .background(tokens::BG_SUBTLE)
        .clip(true)
        .child(
            Box::new()
                .offset(tokens::SPACE_3, tokens::SPACE_3)
                .width(SizeRule::fixed(tokens::SPACE_9))
                .height(SizeRule::fixed(tokens::SPACE_9))
                .radius(tokens::RADIUS_5)
                .clip(true)
                .elevation(tokens::ELEVATION_OVERLAY),
        );
    // 0.5：显式背景/边框色与 elevation 同时存在——配对颜色必须胜出；线宽 token 2dp 生效。
    let mismatch_card = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_8))
        .height(SizeRule::fixed(tokens::SPACE_8))
        .radius(tokens::RADIUS_4)
        .background(tokens::DANGER_DEFAULT)
        .border(tokens::BORDER_STRONG, tokens::BORDER_2)
        .elevation(tokens::ELEVATION_OVERLAY);
    Box::new()
        .background(tokens::BG_CANVAS)
        .child(at(&START_XY, &START_XY, flat_parent))
        .child(at(
            &RAISED_X,
            &ROW1_Y,
            elevation_card(tokens::ELEVATION_RAISED),
        ))
        .child(at(
            &OVERLAY_X,
            &ROW1_Y,
            elevation_card(tokens::ELEVATION_OVERLAY),
        ))
        .child(at(
            &MODAL_X,
            &ROW1_Y,
            elevation_card(tokens::ELEVATION_MODAL),
        ))
        .child(at(&START_XY, &CLIP_Y, clipped_parent))
        .child(at(&START_XY, &MISMATCH_Y, mismatch_card))
}

fn build_cases() -> (Vec<RenderCase>, BTreeMap<String, Theme>) {
    let mut cases = Vec::new();
    let mut themes = BTreeMap::new();
    for profile in PROFILES {
        let theme = testing::repository_theme(profile).expect("仓库真实主题必须能准备");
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

fn token_dp(theme: &Theme, token: Token<Length>) -> f64 {
    theme.snapshot().get(token).dp()
}

fn token_rgb(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

fn rgb_sum(color: [u8; 3]) -> u32 {
    u32::from(color[0]) + u32::from(color[1]) + u32::from(color[2])
}

fn sample(
    image: &CapturedImage,
    x: i32,
    y: i32,
    label: &str,
    failures: &mut Vec<String>,
) -> Option<[u8; 3]> {
    if x < 0
        || y < 0
        || x >= i32::try_from(image.width()).unwrap_or(i32::MAX)
        || y >= i32::try_from(image.height()).unwrap_or(i32::MAX)
    {
        failures.push(format!("{label}: 采样点越界 ({x},{y})"));
        return None;
    }
    let pixel = image.pixel(x as u32, y as u32)?;
    Some([pixel[0], pixel[1], pixel[2]])
}

fn expect_color(
    image: &CapturedImage,
    x: i32,
    y: i32,
    expected: [u8; 3],
    label: &str,
    failures: &mut Vec<String>,
) {
    if let Some(actual) = sample(image, x, y, label, failures)
        && actual != expected
    {
        failures.push(format!(
            "{label}: 期望 {expected:?} 实际 {actual:?} 于 px=({x},{y})"
        ));
    }
}

/// 在给定像素列上按若干 dp 偏移向下采样；至少一个采样点要严格比画布暗（可见阴影）。
fn expect_shadow_below(
    image: &CapturedImage,
    effective: f64,
    bb: gelv_ui::testing::PixelRect,
    canvas: [u8; 3],
    label: &str,
    failures: &mut Vec<String>,
) {
    let x = bb.x + bb.width / 2;
    let mut saw_darker = false;
    for dp in [0.0_f64, 1.0, 2.0, 4.0] {
        let y = bb.y + bb.height + (dp * effective).round() as i32;
        if let Some(actual) = sample(image, x, y, label, failures) {
            if rgb_sum(actual) < rgb_sum(canvas) {
                saw_darker = true;
            }
        }
    }
    if !saw_darker {
        failures.push(format!(
            "{label}: 盒下方 0/1/2/4dp 处都没有比画布更暗的阴影像素"
        ));
    }
}

fn node<'a>(
    report: &'a gelv_ui::testing::GeometryReport,
    path: &str,
    failures: &mut Vec<String>,
) -> Option<&'a gelv_ui::testing::NodeGeometry> {
    match report.node(path) {
        Some(node) => Some(node),
        None => {
            failures.push(format!("缺少几何节点 {path}"));
            None
        }
    }
}

/// 校验一个用例：几何、像素探针、阴影可见性/裁剪/缩放，以及截图基线。
#[allow(clippy::too_many_lines)]
fn verify_case(
    case: &RenderedCase,
    session: &testing::RenderSession,
    theme: &Theme,
    update: bool,
    baseline_root: &Path,
    failures: &mut Vec<String>,
    scale_deltas: &mut BTreeMap<(String, u32), u32>,
) {
    let effective = f64::from(case.ui_scale.effective());
    let report = &case.geometry;
    let image = &case.image;
    let canvas = token_rgb(theme, tokens::BG_CANVAS);
    let surface = token_rgb(theme, tokens::BG_SURFACE);
    let subtle = token_rgb(theme, tokens::BG_SUBTLE);
    let border = token_rgb(theme, tokens::BORDER_SUBTLE);

    if !approx(
        f64::from(report.system_scale),
        f64::from(session.system_scale),
    ) {
        failures.push(format!("系统缩放元数据不符: {:?}", report.system_scale));
    }
    // 画布远处不受任何阴影影响的像素必须精确等于 canvas 色。
    let far_x = (400.0 * effective).round() as i32;
    let far_y = (450.0 * effective).round() as i32;
    expect_color(image, far_x, far_y, canvas, "远处画布", failures);

    // ---- flat：配对 canvas、无边界、无阴影 ----
    let Some(flat_parent) = node(report, &leaf_path(0, 1), failures) else {
        return;
    };
    let Some(flat_child) = node(report, &leaf_path(0, 2), failures) else {
        return;
    };
    let fp_bb = flat_parent.physical.border_box;
    let fc_bb = flat_child.physical.border_box;
    if flat_child.physical.border_width_px != 0 {
        failures.push(format!(
            "flat 不应有边框，实际 {}px",
            flat_child.physical.border_width_px
        ));
    }
    // 父面留白处与 flat 子盒四周应保持父面颜色（无阴影外溢）。
    let gap_x = fp_bb.x + (8.0 * effective).round() as i32;
    let mid_y = fp_bb.y + fp_bb.height / 2;
    expect_color(
        image,
        gap_x,
        mid_y,
        surface,
        "flat 左侧父面（无阴影）",
        failures,
    );
    let below_flat_y = fc_bb.y + fc_bb.height + (6.0 * effective).round() as i32;
    expect_color(
        image,
        fc_bb.x + fc_bb.width / 2,
        below_flat_y,
        surface,
        "flat 下方父面（无阴影）",
        failures,
    );
    expect_color(
        image,
        fc_bb.x + fc_bb.width / 2,
        fc_bb.y + fc_bb.height / 2,
        canvas,
        "flat 内部为配对 canvas",
        failures,
    );
    expect_color(
        image,
        fp_bb.x + (6.0 * effective).round() as i32,
        fp_bb.y + (6.0 * effective).round() as i32,
        surface,
        "flat 父面角部",
        failures,
    );

    // ---- raised / overlay / modal：配对表面 + 边框 + 阴影 ----
    let cards = [
        (
            leaf_path(1, RAISED_X.len().max(ROW1_Y.len())),
            "raised",
            tokens::BG_RAISED,
        ),
        (
            leaf_path(2, OVERLAY_X.len().max(ROW1_Y.len())),
            "overlay",
            tokens::BG_OVERLAY,
        ),
        (
            leaf_path(3, MODAL_X.len().max(ROW1_Y.len())),
            "modal",
            tokens::BG_MODAL,
        ),
    ];
    for (path, label, surface_token) in cards {
        let Some(card) = node(report, &path, failures) else {
            return;
        };
        let bb = card.physical.border_box;
        let card_surface = token_rgb(theme, surface_token);
        // 配对表面：中心像素等于该等级的 surface token。
        expect_color(
            image,
            bb.x + bb.width / 2,
            bb.y + bb.height / 2,
            card_surface,
            &format!("{label} 配对表面"),
            failures,
        );
        // 配对边界：等级带 border（BORDER_SUBTLE），顶边直边中心取边框色；宽至少 1 物理像素。
        let expected_border_px =
            ((token_dp(theme, tokens::BORDER_1) * effective).round() as i32).max(1);
        if card.physical.border_width_px != expected_border_px {
            failures.push(format!(
                "{label} 边框物理线宽期望 {expected_border_px} 实际 {}",
                card.physical.border_width_px
            ));
        }
        expect_color(
            image,
            bb.x + bb.width / 2,
            bb.y + card.physical.border_width_px / 2,
            border,
            &format!("{label} 配对边框环"),
            failures,
        );
        // 边界与表面必须不同：暗色/高对比下靠表面色调与边界共同辨识层级。
        if card_surface == border {
            failures.push(format!("{label}: 配对表面与边界同色，无法区分层级"));
        }
        if card_surface != canvas {
            // 暗色与普通亮色下表面本身也与画布不同。
        } else if border == canvas {
            failures.push(format!(
                "{label}: 表面等于画布且边界也等于画布，层级不可辨识"
            ));
        }
        // 圆角 16dp：夹到半边长并取整。
        let raw_radius = (token_dp(theme, tokens::RADIUS_6) * effective).round() as i32;
        let expected_radius_px = raw_radius.min(bb.width.min(bb.height) / 2);
        if card.physical.radius_px != expected_radius_px {
            failures.push(format!(
                "{label} 圆角物理半径期望 {expected_radius_px} 实际 {}",
                card.physical.radius_px
            ));
        }
        // 圆角外左上角（包围盒角落）不得被盒子的表面色填满；阴影尊重圆角。
        if let Some(corner) = sample(image, bb.x, bb.y, &format!("{label} 圆角外角"), failures)
            && corner == card_surface
        {
            failures.push(format!(
                "{label}: 圆角外左上角被表面色填满（阴影/背景未遵守圆角）"
            ));
        }
        // 阴影画在 border box 之外：底部有可见阴影，且不影响本盒边框盒尺寸（64dp）。
        let expected_size = (token_dp(theme, tokens::SPACE_9) * effective).round() as i32;
        if (bb.width - expected_size).abs() > 1 || (bb.height - expected_size).abs() > 1 {
            failures.push(format!(
                "{label} 边框盒应保持 64dp 尺寸（{expected_size}px），实际 {}×{}",
                bb.width, bb.height
            ));
        }
        expect_shadow_below(
            image,
            effective,
            bb,
            canvas,
            &format!("{label} 阴影"),
            failures,
        );
        // 本盒 clip(true) 不裁自己的阴影：上面 4 个采样行都在自身 border box 外，实测已见暗化。
        if label == "raised" {
            // 12dp 下方作为缩放一致性采样的固定逻辑偏移（只在亮色 profile 上做跨缩放比较）。
            let x = bb.x + bb.width / 2;
            let y = bb.y + bb.height + (12.0_f64 * effective).round() as i32;
            if let Some(actual) = sample(image, x, y, "raised 12dp 阴影", failures) {
                let delta = rgb_sum(canvas).saturating_sub(rgb_sum(actual));
                let percent = (case.ui_scale.effective() * 100.0).round() as u32;
                scale_deltas.insert((case.profile.clone(), percent), delta);
            }
        }
    }

    // ---- 祖先 clip：子盒阴影在父 padding 内可见，越出父 padding box 被矩形裁掉 ----
    let Some(clip_parent) = node(
        report,
        &leaf_path(4, CLIP_Y.len().max(START_XY.len())),
        failures,
    ) else {
        return;
    };
    let Some(clip_child) = node(
        report,
        &leaf_path(4, CLIP_Y.len().max(START_XY.len()) + 1),
        failures,
    ) else {
        return;
    };
    let cp_bb = clip_parent.physical.border_box;
    let cc_bb = clip_child.physical.border_box;
    // 子盒右侧 4dp、垂直中心：在父 padding box 内，阴影使 BG_SUBTLE 变暗。
    let inner_probe_x = cc_bb.x + cc_bb.width + (4.0 * effective).round() as i32;
    let inner_probe_y = cc_bb.y + cc_bb.height / 2;
    if let Some(actual) = sample(
        image,
        inner_probe_x,
        inner_probe_y,
        "clip 内子阴影",
        failures,
    ) {
        if rgb_sum(actual) >= rgb_sum(subtle) {
            failures.push(format!(
                "父 padding 区内子盒右侧应有可见阴影：实际 {actual:?}，BG_SUBTLE={subtle:?}"
            ));
        }
    }
    // 父盒外侧：阴影被祖先矩形 clip 裁掉，必须回到 canvas 色（无泄露）。
    for dp in [3.0_f64, 8.0, 16.0] {
        let outside_x = cp_bb.x + cp_bb.width + (dp * effective).round() as i32;
        expect_color(
            image,
            outside_x,
            inner_probe_y,
            canvas,
            &format!("父容器 clip 外 {dp}dp"),
            failures,
        );
    }
    // 子盒自身 clip(true) 不裁自己的阴影：上面的 inner_probe 位于子盒自身 border box 之外。
    // 父容器 clip 矩形等于 padding box。
    if clip_parent.clip_rect != Some(clip_parent.padding_box) {
        failures.push("clip 父容器 clip_rect 必须等于 padding box".to_string());
    }
    // 子盒自己也 clip(true)：有效裁剪是父 padding box 与子自身 padding box 的交集。
    let expected_child_clip = clip_parent
        .clip_rect
        .zip(clip_child.clip_rect)
        .and_then(|(parent, child)| parent.intersect(&child));
    if clip_child.effective_clip != expected_child_clip {
        failures.push(format!(
            "clip 子盒 effective_clip 应为父与自身 clip 的交集: 期望 {expected_child_clip:?} 实际 {:?}",
            clip_child.effective_clip
        ));
    }

    // ---- 配对优先：显式背景/边框色被 elevation 覆盖，线宽 token 生效 ----
    let Some(mismatch) = node(
        report,
        &leaf_path(5, MISMATCH_Y.len().max(START_XY.len())),
        failures,
    ) else {
        return;
    };
    let mm_bb = mismatch.physical.border_box;
    expect_color(
        image,
        mm_bb.x + mm_bb.width / 2,
        mm_bb.y + mm_bb.height / 2,
        token_rgb(theme, tokens::BG_OVERLAY),
        "elevation 配对背景覆盖显式 background",
        failures,
    );
    let expected_thick_border_px =
        ((token_dp(theme, tokens::BORDER_2) * effective).round() as i32).max(1);
    if mismatch.physical.border_width_px != expected_thick_border_px {
        failures.push(format!(
            "显式 .border 线宽 token 应生效（{expected_thick_border_px}px），实际 {}px",
            mismatch.physical.border_width_px
        ));
    }
    expect_color(
        image,
        mm_bb.x + mm_bb.width / 2,
        mm_bb.y + mismatch.physical.border_width_px / 2,
        token_rgb(theme, tokens::BORDER_SUBTLE),
        "elevation 配对边框色覆盖显式 border 颜色",
        failures,
    );
    expect_shadow_below(image, effective, mm_bb, canvas, "配对覆盖卡阴影", failures);

    // ---- 截图基线比较 / 更新 ----
    let shot_path = baseline_root
        .join("screenshots")
        .join(format!("{}.png", case.name));
    if update {
        if let Err(error) = save_png(&shot_path, image) {
            failures.push(format!("写入抬升截图基线失败: {error}"));
        }
    } else {
        match load_png(&shot_path) {
            Ok(expected) => {
                let diff = diff_images(&expected, image);
                if !diff.same_size || diff.diff_pixels > 0 {
                    failures.push(format!(
                        "抬升截图基线不一致: same_size={} diff_pixels={} max_channel_diff={}",
                        diff.same_size, diff.diff_pixels, diff.max_channel_diff
                    ));
                }
            }
            Err(error) => failures.push(format!("读取抬升截图基线失败: {error}")),
        }
    }
}

fn write_manifest(session: &testing::RenderSession, baseline_root: &Path) {
    let manifest = serde_json::json!({
        "runner": format!("Windows 11；窗口 scale_factor={}（125% 显示）", session.system_scale),
        "logical_viewport": [1280.0, 800.0],
        "profiles": ["light", "dark", "light-high", "dark-high"],
        "ui_scales": [1.0, 1.25, 1.5, 2.0],
        "fonts": "assets/fonts/ 动态扫描全部 TTF（开窗前注册）",
        "scene": "flat 在 BG_SURFACE 父面内；raised/overlay/modal 64×64dp 圆角 16dp clip 各含一个 accent 子块；祖先 clip 容器内含 overlay 子盒",
        "notes": "同机同配置逐字节零容差；阴影按逻辑 dp × 应用缩放交给 GPUI BoxShadow，由 D3D11 路径按系统 DPI 重算；换 runner 需重建并逐张评审。",
    });
    let path = baseline_root.join("manifest.json");
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(
        path,
        format!(
            "{}\n",
            serde_json::to_string_pretty(&manifest).expect("manifest 可序列化")
        ),
    );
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
    let _ = fs::write(dir.join("report.txt"), failures.join("\n"));
}

#[test]
fn four_profiles_by_four_scales_elevation_baselines_and_probes() {
    let update = std::env::var_os("GELV_UPDATE_ELEVATION_BASELINES").is_some();
    let (cases, themes) = build_cases();
    assert_eq!(cases.len(), 16, "四 profile × 四缩放");
    let session = testing::render_cases(cases).expect("真实窗口渲染会话必须成功");
    let baselines = baseline_root();
    if update {
        fs::create_dir_all(baselines.join("screenshots")).expect("创建抬升截图基线目录");
        write_manifest(&session, &baselines);
    }
    let mut all_failures: Vec<String> = Vec::new();
    let mut scale_deltas: BTreeMap<(String, u32), u32> = BTreeMap::new();
    for case in &session.cases {
        let theme = themes.get(&case.name).expect("用例主题存在");
        let mut failures = Vec::new();
        verify_case(
            case,
            &session,
            theme,
            update,
            &baselines,
            &mut failures,
            &mut scale_deltas,
        );
        if !failures.is_empty() {
            fail_case(case, &failures, &baselines);
            for failure in failures {
                all_failures.push(format!("[{}] {failure}", case.name));
            }
        }
    }
    // 缩放一致性：同一 profile 在 100/125/150/200% 下，12dp 处的阴影深度应同量级（按逻辑单位重算）。
    for profile in ["light", "light-high"] {
        let mut deltas = Vec::new();
        for scale in [100_u32, 125, 150, 200] {
            if let Some(delta) = scale_deltas.get(&(profile.to_string(), scale)) {
                deltas.push((scale, *delta));
            }
        }
        if let (Some((_, min)), Some((_, max))) = (
            deltas.iter().min_by_key(|(_, delta)| *delta),
            deltas.iter().max_by_key(|(_, delta)| *delta),
        ) {
            if *min < 3 {
                all_failures.push(format!(
                    "{profile}: 12dp 处阴影深度过小（deltas={deltas:?}）"
                ));
            }
            if *max > min.saturating_mul(3).max(min + 8) {
                all_failures.push(format!(
                    "{profile}: 12dp 处阴影深度跨缩放不一致（deltas={deltas:?}）"
                ));
            }
        }
    }
    if std::env::var_os("GELV_ELEVATION_DEBUG").is_some() {
        println!("shadow deltas: {scale_deltas:?}");
    }
    assert!(
        all_failures.is_empty(),
        "{} 处抬升校验失败（诊断产物在 {}）:\n{}",
        all_failures.len(),
        failure_root().display(),
        all_failures.join("\n")
    );
    println!(
        "16 个抬升用例（4 profile × 4 UiScale）阴影截图基线、像素探针与裁剪断言全部通过；系统缩放 {}",
        session.system_scale
    );
}

/// 纯几何：elevation 不改变 border box 尺寸/位置/命中矩形；配对边框按 Box 规则取宽度与内缩。
#[test]
fn elevation_keeps_border_box_and_hit_rect_and_applies_paired_border_rules() {
    let theme = testing::repository_theme(ThemeProfile::Light).expect("主题可准备");
    let viewport = Size::new(400.0, 300.0);
    let make = |extra: Box| {
        Box::new().child(
            extra
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_10))
                .padding(tokens::SPACE_4)
                .radius(tokens::RADIUS_5),
        )
    };
    let plain = make(Box::new()).layout(&theme, viewport);
    let raised = make(Box::new().elevation(tokens::ELEVATION_RAISED)).layout(&theme, viewport);
    // 外部布局尺寸、位置与命中不变（阴影不进几何）。
    assert_eq!(
        plain.children[0].geometry.border_box,
        raised.children[0].geometry.border_box
    );
    assert_eq!(
        plain.children[0].geometry.hit_rect,
        raised.children[0].geometry.hit_rect
    );
    let hit_plain = plain
        .hit_test(Point::new(10.0, 10.0))
        .expect("命中")
        .geometry
        .border_box;
    let hit_raised = raised
        .hit_test(Point::new(10.0, 10.0))
        .expect("命中")
        .geometry
        .border_box;
    assert_eq!(hit_plain, hit_raised);
    // raised 带配对边界：线宽默认 border.1 = 1dp，padding box 相对 border box 内缩 1dp。
    let raise_geom = &raised.children[0].geometry;
    assert!(approx(raise_geom.padding_box.origin.x, 1.0));
    assert!(approx(raise_geom.padding_box.size.width, 94.0));
    assert!(approx(raise_geom.content_box.origin.x, 1.0 + 12.0));
    assert!(approx(
        raise_geom.content_box.size.width,
        96.0 - 2.0 * (1.0 + 12.0)
    ));
    // 显式 `.border(_, BORDER_3)` 的线宽 token 用于配对边框宽度（颜色仍由等级配对）。
    let thick = Box::new()
        .border(tokens::BORDER_DEFAULT, tokens::BORDER_3)
        .elevation(tokens::ELEVATION_OVERLAY)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .padding(tokens::SPACE_4);
    let layout = Box::new().child(thick).layout(&theme, viewport);
    let geom = &layout.children[0].geometry;
    assert!(approx(geom.padding_box.origin.x, 3.0));
    assert!(approx(geom.content_box.origin.x, 3.0 + 12.0));
    // flat 没有配对边界：即使配置了 .border，也不画边框、线宽为 0（不影响内容内缩）。
    let flat = make(
        Box::new()
            .background(tokens::BG_CANVAS)
            .border(tokens::BORDER_DEFAULT, tokens::BORDER_2)
            .elevation(tokens::ELEVATION_FLAT),
    );
    let layout = flat.layout(&theme, viewport);
    let geom = &layout.children[0].geometry;
    assert!(approx(geom.padding_box.origin.x, 0.0));
    assert!(approx(geom.padding_box.size.width, 96.0));
    assert!(approx(geom.content_box.origin.x, 12.0));
    // 同输入同结果：重复排布得到相同几何与命中。
    let again = make(Box::new().elevation(tokens::ELEVATION_RAISED)).layout(&theme, viewport);
    assert_eq!(raised.children[0].geometry, again.children[0].geometry);
}
