#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines
)]
//! 真实窗口像素探针：半透明 `color.state.*` 状态层必须按 **sRGB 编码值上的 source-over** 落在屏幕上。
//!
//! 场景把每个状态层单独（或按 selected → hover / pressed 顺序嵌套）叠在不同中性表面上，
//! 然后从真实 GPUI 窗口 `render_to_image` 读回物理像素。期望值由测试自己独立实现
//! `out = src * a + dst * (1 - a)`（不调用 crate 内部的 `color.rs`）；同时计算“如果 GPU 在线性
//! 空间混合会得到什么”，断言实测值贴近 sRGB 结果而不是线性结果。
//!
//! 探针点取每个 48dp 实心方块的中心，避开圆角、边框与抗锯齿边；允许每通道 ±1 的 8 位量化/HSL
//! 往返舍入误差。路径出处与结论见 `docs/notes/2026-12-26/2026-12-26-metrics-color.md`。

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::testing::{self, RenderCase};
use gelv_ui::{Box, SizeRule, Theme, UiScale, tokens};

/// 四个主题 profile。
const PROFILES: [ThemeProfile; 4] = [
    ThemeProfile::Light,
    ThemeProfile::Dark,
    ThemeProfile::LightHigh,
    ThemeProfile::DarkHigh,
];

/// 单个像素探针：在 `cell_path` 方块的中心取样，方块底色为 `base`，从下到上叠 `layers`。
struct Probe {
    cell_path: &'static str,
    base: Token<Color>,
    layers: &'static [Token<Color>],
    label: &'static str,
}

/// 九个 48dp 方块：表面、画布、内嵌面与浮起面；状态层覆盖 hover/pressed/selected/disabled 与嵌套组合。
const PROBES: [Probe; 9] = [
    Probe {
        cell_path: "0.0.0",
        base: tokens::BG_SURFACE,
        layers: &[tokens::STATE_HOVER],
        label: "surface + state.hover",
    },
    Probe {
        cell_path: "0.0.1",
        base: tokens::BG_SURFACE,
        layers: &[tokens::STATE_PRESSED],
        label: "surface + state.pressed",
    },
    Probe {
        cell_path: "0.0.2",
        base: tokens::BG_SURFACE,
        layers: &[tokens::STATE_SELECTED],
        label: "surface + state.selected",
    },
    Probe {
        cell_path: "0.0.3",
        base: tokens::BG_SURFACE,
        layers: &[tokens::STATE_DISABLED],
        label: "surface + state.disabled",
    },
    Probe {
        cell_path: "0.0.4",
        base: tokens::BG_SURFACE,
        layers: &[tokens::STATE_SELECTED, tokens::STATE_HOVER],
        label: "surface + state.selected + state.hover",
    },
    Probe {
        cell_path: "0.0.5",
        base: tokens::BG_SURFACE,
        layers: &[tokens::STATE_SELECTED, tokens::STATE_PRESSED],
        label: "surface + state.selected + state.pressed",
    },
    Probe {
        cell_path: "0.0.6",
        base: tokens::BG_CANVAS,
        layers: &[tokens::STATE_HOVER],
        label: "canvas + state.hover",
    },
    Probe {
        cell_path: "0.0.7",
        base: tokens::BG_SUBTLE,
        layers: &[tokens::STATE_SELECTED],
        label: "subtle + state.selected",
    },
    Probe {
        cell_path: "0.0.8",
        base: tokens::BG_RAISED,
        layers: &[],
        label: "raised（不透明对照）",
    },
];

/// 48dp 的实心方块：可选地嵌套 `layers`，每层与父块同尺寸、同原点。
fn cell(
    x: Token<gelv_token::Length>,
    y: Token<gelv_token::Length>,
    base: Token<Color>,
    layers: &[Token<Color>],
) -> Box {
    fn layer(background: Token<Color>) -> Box {
        Box::new()
            .width(SizeRule::fixed(tokens::SPACE_8))
            .height(SizeRule::fixed(tokens::SPACE_8))
            .background(background)
    }
    // 父块先画，后续子层按 layers 顺序依次画在上面（同尺寸、同原点，最终像素是最上层覆盖结果）。
    let mut node = layer(base);
    for background in layers {
        node = node.child(layer(*background));
    }
    node.offset(x, y)
}

/// 场景：根为画布，wrapper 偏移 24dp；9 个方块按单令牌坐标排成 3×3（每格 48dp）。
fn scene() -> Box {
    let cells = [
        cell(
            tokens::SPACE_0,
            tokens::SPACE_0,
            tokens::BG_SURFACE,
            &[tokens::STATE_HOVER],
        ),
        cell(
            tokens::SPACE_8,
            tokens::SPACE_0,
            tokens::BG_SURFACE,
            &[tokens::STATE_PRESSED],
        ),
        cell(
            tokens::SPACE_10,
            tokens::SPACE_0,
            tokens::BG_SURFACE,
            &[tokens::STATE_SELECTED],
        ),
        cell(
            tokens::SPACE_0,
            tokens::SPACE_8,
            tokens::BG_SURFACE,
            &[tokens::STATE_DISABLED],
        ),
        cell(
            tokens::SPACE_8,
            tokens::SPACE_8,
            tokens::BG_SURFACE,
            &[tokens::STATE_SELECTED, tokens::STATE_HOVER],
        ),
        cell(
            tokens::SPACE_10,
            tokens::SPACE_8,
            tokens::BG_SURFACE,
            &[tokens::STATE_SELECTED, tokens::STATE_PRESSED],
        ),
        cell(
            tokens::SPACE_0,
            tokens::SPACE_10,
            tokens::BG_CANVAS,
            &[tokens::STATE_HOVER],
        ),
        cell(
            tokens::SPACE_8,
            tokens::SPACE_10,
            tokens::BG_SUBTLE,
            &[tokens::STATE_SELECTED],
        ),
        cell(tokens::SPACE_10, tokens::SPACE_10, tokens::BG_RAISED, &[]),
    ];
    Box::new().background(tokens::BG_CANVAS).child(
        Box::new()
            .offset(tokens::SPACE_6, tokens::SPACE_6)
            .children(cells),
    )
}

/// 读取 token 的 RGBA 分量（0..=1）。
fn color_components(theme: &Theme, token: Token<Color>) -> [f64; 4] {
    let color = theme.snapshot().get(token);
    [color.r(), color.g(), color.b(), color.a()]
}

/// 测试自己实现的 sRGB 编码值 source-over：前景叠在不透明底色上（`out = src * a + dst * (1 - a)`）。
fn over_srgb(backdrop: [f64; 4], layer: [f64; 4]) -> [f64; 4] {
    let alpha = layer[3];
    [
        layer[0] * alpha + backdrop[0] * (1.0 - alpha),
        layer[1] * alpha + backdrop[1] * (1.0 - alpha),
        layer[2] * alpha + backdrop[2] * (1.0 - alpha),
        1.0,
    ]
}

/// 假设 GPU 在线性空间混合时的对照结果（先把 sRGB 编码值线性化，混合后再编码回去）。
fn over_linear(backdrop: [f64; 4], layer: [f64; 4]) -> [f64; 4] {
    let alpha = layer[3];
    let blend = |src: f64, dst: f64| {
        let src_linear = srgb_to_linear(src);
        let dst_linear = srgb_to_linear(dst);
        linear_to_srgb(src_linear * alpha + dst_linear * (1.0 - alpha))
    };
    [
        blend(layer[0], backdrop[0]),
        blend(layer[1], backdrop[1]),
        blend(layer[2], backdrop[2]),
        1.0,
    ]
}

/// sRGB 编码值 → 线性值（精确分段曲线）。
fn srgb_to_linear(encoded: f64) -> f64 {
    if encoded <= 0.04045 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

/// 线性值 → sRGB 编码值（精确分段曲线）。
fn linear_to_srgb(linear: f64) -> f64 {
    if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// 把 0..=1 分量量化为 8 位通道（与像素读回的舍入一致：round 半值远离零）。
fn quantize(components: [f64; 4]) -> [u8; 3] {
    [
        (components[0] * 255.0).round() as u8,
        (components[1] * 255.0).round() as u8,
        (components[2] * 255.0).round() as u8,
    ]
}

/// 三通道最大绝对差。
fn max_diff(left: [u8; 3], right: [u8; 3]) -> u8 {
    (0..3)
        .map(|i| left[i].abs_diff(right[i]))
        .max()
        .unwrap_or(0)
}

/// 三通道绝对差之和（用来比较实测更接近哪套混合结果）。
fn sum_diff(left: [u8; 3], right: [u8; 3]) -> u32 {
    (0..3).map(|i| u32::from(left[i].abs_diff(right[i]))).sum()
}

#[test]
fn state_layers_blend_in_srgb_encoded_space_on_gpu() {
    let ui_scale = UiScale::new(1.25).expect("测试缩放必须合法");
    let cases: Vec<RenderCase> = PROFILES
        .into_iter()
        .map(|profile| RenderCase {
            name: format!("{}-color", profile.name()),
            theme: testing::repository_theme(profile).expect("仓库真实主题必须能 prepare"),
            ui_scale,
            scene: scene(),
        })
        .collect();
    let session = testing::render_cases(cases).expect("真实窗口渲染必须成功");
    let mut failures: Vec<String> = Vec::new();
    let mut evidence: Vec<String> = Vec::new();
    for case in &session.cases {
        let theme = PROFILES
            .into_iter()
            .find(|profile| profile.name() == case.profile)
            .map(|profile| testing::repository_theme(profile).expect("仓库真实主题必须能 prepare"))
            .expect("用例的 profile 必须属于四个主题之一");
        for probe in &PROBES {
            let Some(node) = case.geometry.node(probe.cell_path) else {
                failures.push(format!("{} 缺少几何节点 {}", case.profile, probe.cell_path));
                continue;
            };
            let border_box = node.physical.border_box;
            let x = (border_box.x + border_box.width / 2) as u32;
            let y = (border_box.y + border_box.height / 2) as u32;
            let Some(pixel) = case.image.pixel(x, y) else {
                failures.push(format!(
                    "{} {} 采样点越界 ({x},{y})",
                    case.profile, probe.label
                ));
                continue;
            };
            let base = color_components(&theme, probe.base);
            if (base[3] - 1.0).abs() > 1e-9 {
                failures.push(format!(
                    "{} 的底色 {} 不是不透明色",
                    probe.label,
                    probe.base.key()
                ));
            }
            let mut srgb = base;
            let mut linear = base;
            for layer_token in probe.layers {
                let layer = color_components(&theme, *layer_token);
                if layer[3] <= 0.0 || layer[3] >= 1.0 {
                    failures.push(format!(
                        "{} 的状态层 {} 应为半透明，alpha={}",
                        probe.label,
                        layer_token.key(),
                        layer[3]
                    ));
                }
                srgb = over_srgb(srgb, layer);
                linear = over_linear(linear, layer);
            }
            let expected = quantize(srgb);
            let linear_expected = quantize(linear);
            let actual = [pixel[0], pixel[1], pixel[2]];
            let tolerance = max_diff(expected, linear_expected);
            let delta = max_diff(actual, expected);
            evidence.push(format!(
                "{} | {} | 实测 {:?} | sRGB 期望 {:?} | 线性对照 {:?} | 最大偏差 {} | 线性差 {}",
                case.profile, probe.label, actual, expected, linear_expected, delta, tolerance
            ));
            if delta > 1 {
                failures.push(format!(
                    "{} {}: 实测 {:?} 与 sRGB source-over 期望 {:?} 相差 {}（允许 ≤1）",
                    case.profile, probe.label, actual, expected, delta
                ));
            }
            if pixel[3] != 255 {
                failures.push(format!(
                    "{} {}: 窗口像素 alpha 应为 255，实际 {}",
                    case.profile, probe.label, pixel[3]
                ));
            }
            // 当线性空间混合与 sRGB 编码值混合的差异足够大（≥3 个 8 位单位）时，
            // 实测必须更接近 sRGB 结果，证明混合确实发生在编码值上。
            if tolerance >= 3 && sum_diff(actual, expected) >= sum_diff(actual, linear_expected) {
                failures.push(format!(
                    "{} {}: 实测 {:?} 更接近线性空间对照 {:?} 而不是 sRGB 期望 {:?}",
                    case.profile, probe.label, actual, linear_expected, expected
                ));
            }
        }
    }
    for line in &evidence {
        println!("{line}");
    }
    assert!(
        failures.is_empty(),
        "sRGB source-over 像素探针失败:\n{}",
        failures.join("\n")
    );
}
