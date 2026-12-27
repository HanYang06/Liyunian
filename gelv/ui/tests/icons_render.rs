//! 图标真实窗口渲染探针：14 图标 × 3 档 × 100%/200% × 四个主题，核对墨迹、tone 颜色、
//! 无裁切/无溢出、居中、描边物理宽度、缩放矢量重画与状态 tone。
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::collapsible_if,
    clippy::manual_midpoint,
    clippy::too_many_lines
)]

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::geometry::Point;
use gelv_ui::icons::{Icon, IconSize, icon_geometry};
use gelv_ui::testing::{self, IconProbeCase, IconProbeItem, IconProbeRendered};
use gelv_ui::{Theme, tokens};

const CELL_W: f64 = 44.0;
const CELL_H: f64 = 48.0;
const FIRST_X: f64 = 8.0;
const FIRST_Y: f64 = 12.0;
const PROFILES: [ThemeProfile; 4] = [
    ThemeProfile::Light,
    ThemeProfile::Dark,
    ThemeProfile::LightHigh,
    ThemeProfile::DarkHigh,
];

fn profile_slug(profile: ThemeProfile) -> &'static str {
    match profile {
        ThemeProfile::Light => "light",
        ThemeProfile::Dark => "dark",
        ThemeProfile::LightHigh => "light-high",
        ThemeProfile::DarkHigh => "dark-high",
    }
}

/// 14 个图标 × 3 档的网格：14 列（按词表顺序），3 行（Sm/Md/Lg），每个图标居中于 44×48dp 单元。
fn grid_items(theme: &Theme, tone: Token<Color>) -> Vec<IconProbeItem> {
    let mut items = Vec::new();
    for (row, size) in IconSize::ALL.into_iter().enumerate() {
        let side = size.dp(theme);
        for (col, icon) in Icon::ALL.into_iter().enumerate() {
            let x = FIRST_X + col as f64 * CELL_W + (CELL_W - side) / 2.0;
            let y = FIRST_Y + row as f64 * CELL_H + (CELL_H - side) / 2.0;
            items.push(IconProbeItem {
                icon,
                size,
                tone,
                origin: Point::new(x, y),
            });
        }
    }
    items
}

/// 状态 tone 用例：info/success/warning/error 各自使用语义状态前景色（Md 档）。
fn status_items(theme: &Theme) -> Vec<IconProbeItem> {
    let side = IconSize::Md.dp(theme);
    let entries = [
        (Icon::Info, tokens::INFO_DEFAULT),
        (Icon::Success, tokens::SUCCESS_DEFAULT),
        (Icon::Warning, tokens::WARNING_DEFAULT),
        (Icon::Error, tokens::TEXT_DANGER),
    ];
    entries
        .into_iter()
        .enumerate()
        .map(|(col, (icon, tone))| IconProbeItem {
            icon,
            size: IconSize::Md,
            tone,
            origin: Point::new(
                FIRST_X + col as f64 * CELL_W + (CELL_W - side) / 2.0,
                FIRST_Y + CELL_H + (CELL_H - side) / 2.0,
            ),
        })
        .collect()
}

struct CaseMeta {
    name: String,
    profile: ThemeProfile,
    theme: Theme,
    ui_scale: f64,
    background: Token<Color>,
    items: Vec<IconProbeItem>,
}

fn resolved_rgb(theme: &Theme, token: Token<Color>) -> [f64; 3] {
    let color = theme.snapshot().get(token);
    [color.r(), color.g(), color.b()]
}

fn bytes(rgb: [f64; 3]) -> [u8; 3] {
    [
        (rgb[0] * 255.0).round() as u8,
        (rgb[1] * 255.0).round() as u8,
        (rgb[2] * 255.0).round() as u8,
    ]
}

fn max_diff(left: [u8; 3], right: [u8; 3]) -> u8 {
    (0..3)
        .map(|channel| left[channel].abs_diff(right[channel]))
        .max()
        .unwrap_or(0)
}

/// 一个像素相对背景/目标 tone 的覆盖估计与残差（残差单位 0..1）。
fn coverage(pixel: [u8; 3], background: [f64; 3], tone: [f64; 3]) -> (f64, f64) {
    let color = [
        f64::from(pixel[0]) / 255.0,
        f64::from(pixel[1]) / 255.0,
        f64::from(pixel[2]) / 255.0,
    ];
    let delta = [
        tone[0] - background[0],
        tone[1] - background[1],
        tone[2] - background[2],
    ];
    let length2 = delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2];
    if length2 < 1e-9 {
        return (0.0, 1.0);
    }
    let offset = [
        color[0] - background[0],
        color[1] - background[1],
        color[2] - background[2],
    ];
    let alpha = ((offset[0] * delta[0] + offset[1] * delta[1] + offset[2] * delta[2]) / length2)
        .clamp(0.0, 1.0);
    let mut residual = 0.0_f64;
    for channel in 0..3 {
        let expected = background[channel] + alpha * delta[channel];
        residual = residual.max((color[channel] - expected).abs());
    }
    (alpha, residual)
}

struct Probe<'a> {
    image: &'a testing::CapturedImage,
    background: [f64; 3],
    background_bytes: [u8; 3],
    tone: [f64; 3],
    tone_bytes: [u8; 3],
}

impl Probe<'_> {
    fn pixel(&self, x: i32, y: i32) -> Option<[u8; 3]> {
        self.image
            .pixel(u32::try_from(x).ok()?, u32::try_from(y).ok()?)
            .map(|rgba| [rgba[0], rgba[1], rgba[2]])
    }

    fn coverage(&self, x: i32, y: i32) -> (f64, f64) {
        self.pixel(x, y).map_or((0.0, 0.0), |pixel| {
            coverage(pixel, self.background, self.tone)
        })
    }
}

fn verify_item(
    meta: &CaseMeta,
    case: &IconProbeRendered,
    item: &IconProbeItem,
    failures: &mut Vec<String>,
    evidence: &mut Vec<String>,
) {
    let label = format!(
        "{}/{} {} {:?} @{}%",
        meta.name,
        profile_slug(meta.profile),
        item.icon.name(),
        item.size,
        (meta.ui_scale * 100.0).round() as i32
    );
    let scale = meta.ui_scale;
    let side_dp = item.size.dp(&meta.theme);
    let ox = (item.origin.x * scale).round() as i32;
    let oy = (item.origin.y * scale).round() as i32;
    let side = (side_dp * scale).round() as i32;
    if ((item.origin.x * scale) - f64::from(ox)).abs() > 1e-6
        || ((item.origin.y * scale) - f64::from(oy)).abs() > 1e-6
    {
        failures.push(format!("{label}: 探针网格不在整物理像素上"));
        return;
    }
    let background = resolved_rgb(&meta.theme, meta.background);
    let tone = resolved_rgb(&meta.theme, item.tone);
    let probe = Probe {
        image: &case.image,
        background,
        background_bytes: bytes(background),
        tone,
        tone_bytes: bytes(tone),
    };
    // 背景像素（图像左上附近）必须等于主题背景色。
    if let Some(pixel) = probe.pixel(1, 1) {
        if max_diff(pixel, probe.background_bytes) > 1 {
            failures.push(format!(
                "{label}: 背景像素 {pixel:?} 不等于主题背景 {:?}",
                probe.background_bytes
            ));
        }
    }
    let length2 = {
        let d = [
            tone[0] - background[0],
            tone[1] - background[1],
            tone[2] - background[2],
        ];
        d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
    };
    if length2 < 1e-6 {
        failures.push(format!(
            "{label}: tone 与背景相同（{}），无法核对墨迹",
            item.tone.key()
        ));
        return;
    }
    let geometry = icon_geometry(item.icon);
    let bounds = geometry.ink_bounds;
    let unit = f64::from(side) / 24.0;
    let expected_left = f64::from(ox) + bounds.min_x * unit;
    let expected_right = f64::from(ox) + bounds.max_x * unit;
    let expected_top = f64::from(oy) + bounds.min_y * unit;
    let expected_bottom = f64::from(oy) + bounds.max_y * unit;
    let mut ink_count = 0usize;
    let mut ink_min_x = i32::MAX;
    let mut ink_max_x = i32::MIN;
    let mut ink_min_y = i32::MAX;
    let mut ink_max_y = i32::MIN;
    let mut max_alpha = 0.0_f64;
    let mut max_residual = 0.0_f64;
    let mut exact_tone = 0usize;
    let mut outside_ink: Option<(i32, i32, [u8; 3])> = None;
    for y in oy..oy + side {
        for x in ox..ox + side {
            let Some(pixel) = probe.pixel(x, y) else {
                failures.push(format!("{label}: 探针盒越出图像 ({x},{y})"));
                return;
            };
            let difference = max_diff(pixel, probe.background_bytes);
            let (alpha, residual) = coverage(pixel, background, tone);
            if difference > 24 {
                ink_count += 1;
                ink_min_x = ink_min_x.min(x);
                ink_max_x = ink_max_x.max(x);
                ink_min_y = ink_min_y.min(y);
                ink_max_y = ink_max_y.max(y);
                max_alpha = max_alpha.max(alpha);
                max_residual = max_residual.max(residual);
                if max_diff(pixel, probe.tone_bytes) <= 3 {
                    exact_tone += 1;
                }
                let cx = f64::from(x) + 0.5;
                let cy = f64::from(y) + 0.5;
                if cx < expected_left - 2.0
                    || cx > expected_right + 2.0
                    || cy < expected_top - 2.0
                    || cy > expected_bottom + 2.0
                {
                    outside_ink = Some((x, y, pixel));
                }
            }
        }
    }
    let tolerance = if scale > 1.5 { 1.6 } else { 2.1 };
    if ink_count < 4 {
        failures.push(format!("{label}: 墨迹像素太少（{ink_count}），疑似未绘制"));
        return;
    }
    if let Some((x, y, pixel)) = outside_ink {
        failures.push(format!(
            "{label}: 墨迹溢出几何外接范围（像素 ({x},{y})={pixel:?}，期望框 x[{expected_left:.2},{expected_right:.2}] y[{expected_top:.2},{expected_bottom:.2}]）"
        ));
    }
    // 无裁切/无溢出：图标盒外 2px 环带必须仍是背景色（内容区外不画任何东西）。
    'ring: for y in oy - 2..oy + side + 2 {
        for x in ox - 2..ox + side + 2 {
            if x >= ox && x < ox + side && y >= oy && y < oy + side {
                continue;
            }
            if let Some(pixel) = probe.pixel(x, y) {
                if max_diff(pixel, probe.background_bytes) > 12 {
                    failures.push(format!(
                        "{label}: 图标盒外出现墨迹（像素 ({x},{y})={pixel:?}）"
                    ));
                    break 'ring;
                }
            }
        }
    }
    // 关键线外接范围（物理像素）与实测墨迹外接范围对照（同时验证不被画布裁切）。
    let ink_left = f64::from(ink_min_x);
    let ink_right = f64::from(ink_max_x + 1);
    let ink_top = f64::from(ink_min_y);
    let ink_bottom = f64::from(ink_max_y + 1);
    for (axis, measured, expected) in [
        ("左", ink_left, expected_left),
        ("右", ink_right, expected_right),
        ("上", ink_top, expected_top),
        ("下", ink_bottom, expected_bottom),
    ] {
        if (measured - expected).abs() > tolerance {
            failures.push(format!(
                "{label}: 墨迹{axis}缘 {measured:.2} 偏离几何期望 {expected:.2}（容差 {tolerance}px）"
            ));
        }
    }
    // 居中：实测墨迹外接范围中心与盒中心（= 画布中心 (12,12)）对照。
    let box_center_x = f64::from(ox) + f64::from(side) / 2.0;
    let box_center_y = f64::from(oy) + f64::from(side) / 2.0;
    let measured_center_x = (ink_left + ink_right) / 2.0;
    let measured_center_y = (ink_top + ink_bottom) / 2.0;
    if (measured_center_x - box_center_x).abs() > 1.25
        || (measured_center_y - box_center_y).abs() > 1.25
    {
        failures.push(format!(
            "{label}: 光学中心漂移（实测 ({measured_center_x:.2},{measured_center_y:.2})，盒中心 ({box_center_x:.2},{box_center_y:.2})）"
        ));
    }
    // tone 正确性：墨迹像素必须落在背景→tone 的 sRGB 线性混合线上；200% 时应有满覆盖的纯 tone 像素。
    if max_residual > 0.16 {
        failures.push(format!(
            "{label}: 墨迹颜色偏离背景→tone（{}）混合线（最大残差 {:.3}）",
            item.tone.key(),
            max_residual
        ));
    }
    if scale > 1.5 {
        if max_alpha < 0.9 {
            failures.push(format!(
                "{label}: 200% 时墨迹最大覆盖率仅 {max_alpha:.2}（应接近 1，疑似被拉伸/模糊）"
            ));
        }
        if exact_tone == 0 {
            failures.push(format!(
                "{label}: 200% 时没有任何像素达到目标 tone {:?}",
                probe.tone_bytes
            ));
        }
    } else if max_alpha < 0.4 {
        failures.push(format!(
            "{label}: 100% 时墨迹最大覆盖率仅 {max_alpha:.2}（过淡）"
        ));
    }
    // minus 的描边物理宽度：中心列覆盖积分 ≈ max(1, 2 × side / 24) 物理像素，不细于 1px。
    if item.icon == Icon::Minus {
        let center_x = ox + side / 2;
        let mut thickness = 0.0_f64;
        let mut partial = 0usize;
        for y in oy..oy + side {
            let (alpha, _) = probe.coverage(center_x, y);
            thickness += alpha;
            if alpha > 0.05 && alpha < 0.95 {
                partial += 1;
            }
        }
        let expected = (2.0 * f64::from(side) / 24.0).max(1.0);
        if thickness < 1.0 || (thickness - expected).abs() > 0.75 {
            failures.push(format!(
                "{label}: minus 描边物理宽度积分 {thickness:.2}px，期望 {expected:.2}px（不得细于 1px）"
            ));
        }
        if partial > 2 {
            failures.push(format!(
                "{label}: minus 边缘部分覆盖像素 {partial} 个（应 ≤ 2，边缘应清晰）"
            ));
        }
        evidence.push(format!(
            "{label}: stroke={thickness:.2}px (expected {expected:.2})"
        ));
    }
    evidence.push(format!(
        "{label}: ink_px={ink_count} max_alpha={max_alpha:.2} max_residual={max_residual:.3} exact_tone={exact_tone}"
    ));
}

#[test]
fn icon_rendering_through_real_window_passes_pixel_probes() {
    let mut cases: Vec<IconProbeCase> = Vec::new();
    let mut metas: Vec<CaseMeta> = Vec::new();
    for profile in PROFILES {
        let theme = testing::repository_theme(profile).expect("仓库真实主题必须能准备");
        let grid = grid_items(&theme, tokens::TEXT_PRIMARY);
        let status = status_items(&theme);
        let entries: [(&str, f64, Token<Color>, Vec<IconProbeItem>); 3] = [
            ("all-100", 1.0, tokens::BG_CANVAS, grid.clone()),
            ("all-200", 2.0, tokens::BG_CANVAS, grid),
            ("status-200", 2.0, tokens::BG_SURFACE, status),
        ];
        for (suffix, scale, background, items) in entries {
            let name = format!("{}-{suffix}", profile_slug(profile));
            metas.push(CaseMeta {
                name: name.clone(),
                profile,
                theme: theme.clone(),
                ui_scale: scale,
                background,
                items: items.clone(),
            });
            cases.push(IconProbeCase {
                name,
                theme: theme.clone(),
                ui_scale: gelv_ui::UiScale::new(scale as f32).expect("测试缩放必须合法"),
                background,
                items,
            });
        }
    }
    // 缩放同构用例：同一 16dp 图标行在 100% 与 200% 下各渲染一次（同一会话，单应用运行）。
    let light_theme =
        testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题必须能准备");
    let iso_items: Vec<IconProbeItem> = grid_items(&light_theme, tokens::TEXT_PRIMARY)
        .into_iter()
        .filter(|item| item.size == IconSize::Sm)
        .collect();
    for (name, scale) in [("iso-100", 1.0), ("iso-200", 2.0)] {
        metas.push(CaseMeta {
            name: name.to_string(),
            profile: ThemeProfile::Light,
            theme: light_theme.clone(),
            ui_scale: scale,
            background: tokens::BG_CANVAS,
            items: iso_items.clone(),
        });
        cases.push(IconProbeCase {
            name: name.to_string(),
            theme: light_theme.clone(),
            ui_scale: gelv_ui::UiScale::new(scale as f32).expect("测试缩放必须合法"),
            background: tokens::BG_CANVAS,
            items: iso_items.clone(),
        });
    }
    let session = testing::render_icon_probes(cases).expect("真实窗口图标探针必须成功");
    assert_eq!(session.cases.len(), metas.len());
    let mut failures: Vec<String> = Vec::new();
    let mut evidence: Vec<String> = Vec::new();
    for (meta, case) in metas.iter().zip(&session.cases) {
        if meta.name != case.name {
            failures.push(format!(
                "用例顺序错位：期望 {}，实际 {}",
                meta.name, case.name
            ));
            continue;
        }
        assert_eq!(case.ui_scale.effective(), meta.ui_scale as f32);
        for item in &meta.items {
            verify_item(meta, case, item, &mut failures, &mut evidence);
        }
    }
    // 同一图标 16dp@100%（16px）与 16dp@200%（32px）物理像素同构：32px 按 2×2 覆盖平均降采样后
    // 与 16px 的覆盖图一致（矢量重画而非位图拉伸），墨迹覆盖面积比应≈4。
    let iso_100 = session
        .cases
        .iter()
        .find(|case| case.name == "iso-100")
        .expect("iso-100 用例存在");
    let iso_200 = session
        .cases
        .iter()
        .find(|case| case.name == "iso-200")
        .expect("iso-200 用例存在");
    let background = resolved_rgb(&light_theme, tokens::BG_CANVAS);
    let tone = resolved_rgb(&light_theme, tokens::TEXT_PRIMARY);
    let probe_100 = Probe {
        image: &iso_100.image,
        background,
        background_bytes: bytes(background),
        tone,
        tone_bytes: bytes(tone),
    };
    let probe_200 = Probe {
        image: &iso_200.image,
        background,
        background_bytes: bytes(background),
        tone,
        tone_bytes: bytes(tone),
    };
    let side_dp = IconSize::Sm.dp(&light_theme);
    for (col, icon) in Icon::ALL.into_iter().enumerate() {
        let x = FIRST_X + col as f64 * CELL_W + (CELL_W - side_dp) / 2.0;
        let y = FIRST_Y + (CELL_H - side_dp) / 2.0;
        let ox1 = (x * 1.0).round() as i32;
        let oy1 = (y * 1.0).round() as i32;
        let side1 = (side_dp * 1.0).round() as i32;
        let ox2 = (x * 2.0).round() as i32;
        let oy2 = (y * 2.0).round() as i32;
        let side2 = (side_dp * 2.0).round() as i32;
        let mut coverage_100 = vec![0.0_f64; (side1 * side1) as usize];
        let mut coverage_200 = vec![0.0_f64; (side2 * side2) as usize];
        for yy in 0..side1 {
            for xx in 0..side1 {
                coverage_100[(yy * side1 + xx) as usize] = probe_100.coverage(ox1 + xx, oy1 + yy).0;
            }
        }
        for yy in 0..side2 {
            for xx in 0..side2 {
                coverage_200[(yy * side2 + xx) as usize] = probe_200.coverage(ox2 + xx, oy2 + yy).0;
            }
        }
        let area1: f64 = coverage_100.iter().sum();
        let area2: f64 = coverage_200.iter().sum();
        let ratio = area2 / area1.max(1e-9);
        if !(3.4..=4.6).contains(&ratio) {
            failures.push(format!(
                "{}: 200%/100% 墨迹覆盖面积比 {ratio:.2}（应≈4，矢量等比放大）",
                icon.name()
            ));
        }
        let mut mean_diff = 0.0_f64;
        let mut max_diff_value = 0.0_f64;
        for yy in 0..side1 {
            for xx in 0..side1 {
                let mut sum = 0.0;
                for dy in 0..2 {
                    for dx in 0..2 {
                        sum += coverage_200[(((yy * 2 + dy) * side2) + (xx * 2 + dx)) as usize];
                    }
                }
                let downsampled = sum / 4.0;
                let reference = coverage_100[(yy * side1 + xx) as usize];
                let diff = (downsampled - reference).abs();
                mean_diff += diff;
                max_diff_value = max_diff_value.max(diff);
            }
        }
        mean_diff /= f64::from(side1 * side1);
        if mean_diff > 0.08 || max_diff_value > 0.5 {
            failures.push(format!(
                "{}: 16dp@100% 与 16dp@200% 覆盖图不同构（平均差 {mean_diff:.3}，最大差 {max_diff_value:.2}）",
                icon.name()
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "图标渲染探针失败 {} 项：\n{}",
        failures.len(),
        failures.join("\n")
    );
    // 证据摘录：描边宽度积分与省去逐项噪声后的摘要（失败时打印；通过时不要求输出）。
    let _ = evidence;
}
