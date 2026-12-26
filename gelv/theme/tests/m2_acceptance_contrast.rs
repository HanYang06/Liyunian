//! M2 独立验收（三）：用独立 WCAG/sRGB 计算逐条核对真实主题 265 项对比度矩阵、门槛与状态层合成。
#![allow(clippy::float_cmp)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::doc_markdown)]

mod m2_acceptance_support;

use std::collections::{BTreeMap, BTreeSet};

use gelv_theme::{
    ContrastBackground, ContrastCategory, ContrastLevel, ContrastPolicy, ContrastStatus,
    ContrastThresholds, Srgb, ThemeError, ThemeProfile,
};

use m2_acceptance_support::{
    Rgba, declarations, read_file, real_bundle, real_catalog, resolve_color, themes_dir,
};

const SURFACES: [&str; 6] = [
    "color.bg.canvas",
    "color.bg.surface",
    "color.bg.subtle",
    "color.bg.raised",
    "color.bg.overlay",
    "color.bg.modal",
];
const TEXT: [&str; 4] = [
    "color.text.primary",
    "color.text.secondary",
    "color.text.muted",
    "color.text.danger",
];
const EMPHASIS: [&str; 5] = [
    "color.accent.default",
    "color.danger.default",
    "color.warning.default",
    "color.success.default",
    "color.info.default",
];
const BORDERS: [&str; 3] = [
    "color.border.subtle",
    "color.border.default",
    "color.border.strong",
];
const STATES: [&[&str]; 5] = [
    &["color.state.hover"],
    &["color.state.pressed"],
    &["color.state.selected"],
    &["color.state.selected", "color.state.hover"],
    &["color.state.selected", "color.state.pressed"],
];
const FILLED: [(&str, &[&str]); 6] = [
    (
        "color.text.onaccent",
        &[
            "color.accent.default",
            "color.accent.hover",
            "color.accent.pressed",
        ],
    ),
    (
        "color.danger.on",
        &[
            "color.danger.default",
            "color.danger.hover",
            "color.danger.pressed",
        ],
    ),
    ("color.text.inverse", &["color.accent.default"]),
    ("color.warning.on", &["color.warning.default"]),
    ("color.success.on", &["color.success.default"]),
    ("color.info.on", &["color.info.default"]),
];
const FOCUS_RING: &str = "color.focus.ring";
const SELECTION_BACKGROUND: &str = "color.selection.background";
const SELECTION_TEXT: &str = "color.selection.text";
const DISABLED_TEXT: &str = "color.text.disabled";
const DISABLED_SURFACE: &str = "color.bg.disabled";
const STATE_DISABLED: &str = "color.state.disabled";

/// 背景描述的规范字符串，与 `ContrastBackground` 的 `Display` 一致。
fn layered(surface: &str, layers: &[&str]) -> String {
    let mut text = surface.to_owned();
    for layer in layers {
        text.push_str(" + ");
        text.push_str(layer);
    }
    text
}

/// 由 color-surfaces §6 与本任务口径独立列出的 265 项矩阵（不含实现代码）。
fn expected_matrix() -> Vec<(ContrastCategory, &'static str, String)> {
    let mut matrix = Vec::new();
    for surface in SURFACES {
        for foreground in TEXT {
            matrix.push((ContrastCategory::Text, foreground, surface.to_owned()));
        }
        for foreground in EMPHASIS {
            matrix.push((ContrastCategory::Emphasis, foreground, surface.to_owned()));
        }
        for foreground in BORDERS {
            matrix.push((ContrastCategory::Border, foreground, surface.to_owned()));
        }
        matrix.push((ContrastCategory::FocusRing, FOCUS_RING, surface.to_owned()));
        matrix.push((
            ContrastCategory::SelectionText,
            SELECTION_TEXT,
            layered(surface, &[SELECTION_BACKGROUND]),
        ));
        matrix.push((
            ContrastCategory::SelectionHighlight,
            SELECTION_BACKGROUND,
            surface.to_owned(),
        ));
        for layers in STATES {
            let background = layered(surface, layers);
            matrix.push((ContrastCategory::FocusRing, FOCUS_RING, background.clone()));
            for foreground in TEXT {
                matrix.push((ContrastCategory::StateText, foreground, background.clone()));
            }
        }
        matrix.push((
            ContrastCategory::DisabledText,
            DISABLED_TEXT,
            surface.to_owned(),
        ));
        matrix.push((
            ContrastCategory::DisabledText,
            DISABLED_TEXT,
            layered(surface, &[STATE_DISABLED]),
        ));
    }
    for (foreground, fills) in FILLED {
        for fill in fills {
            // 真实主题里这些填充色都不带 alpha（下方测试先断言），因此背景就是角色本身。
            matrix.push((ContrastCategory::FilledText, foreground, (*fill).to_owned()));
        }
    }
    matrix.push((
        ContrastCategory::FocusRing,
        FOCUS_RING,
        "color.focus.ringoffset".to_owned(),
    ));
    matrix.push((
        ContrastCategory::FocusRing,
        FOCUS_RING,
        DISABLED_SURFACE.to_owned(),
    ));
    matrix.push((
        ContrastCategory::DisabledText,
        DISABLED_TEXT,
        DISABLED_SURFACE.to_owned(),
    ));
    matrix
}

/// 按矩阵分类取门槛（默认 WCAG 策略，禁用文字无硬门槛）。
fn expected_required(category: ContrastCategory, level: ContrastLevel) -> Option<f64> {
    let thresholds = ContrastThresholds::wcag(level);
    match category {
        ContrastCategory::Border
        | ContrastCategory::FocusRing
        | ContrastCategory::SelectionHighlight => Some(thresholds.graphics()),
        ContrastCategory::DisabledText => thresholds.disabled_text(),
        ContrastCategory::Text
        | ContrastCategory::Emphasis
        | ContrastCategory::StateText
        | ContrastCategory::FilledText
        | ContrastCategory::SelectionText => Some(thresholds.text()),
    }
}

/// 独立计算一条检查的前景/背景呈现色与比值。
fn independent_measure(
    decls: &BTreeMap<String, String>,
    foreground: &str,
    background: &ContrastBackground,
) -> (Rgba, Rgba, f64) {
    let background_color = match background {
        ContrastBackground::Role(role) => resolve_color(decls, role),
        ContrastBackground::Layered { surface, layers } => {
            let mut result = resolve_color(decls, surface);
            for layer in layers {
                result = resolve_color(decls, layer).composite_over(result);
            }
            result
        }
    };
    let foreground_color = resolve_color(decls, foreground).composite_over(background_color);
    let ratio = foreground_color.contrast_ratio(background_color);
    (foreground_color, background_color, ratio)
}

/// 真实四 profile：矩阵成员、门槛、状态、呈现色与比值全部独立复算一致。
#[test]
fn real_theme_contrast_matrix_matches_independent_wcag_and_source_over() {
    let catalog = real_catalog();
    let expected = expected_matrix();
    assert_eq!(expected.len(), 265, "matrix must contain 265 checks");
    // 每个 profile 的填充色都是不透明十六进制（否则矩阵里的背景形态会变成叠在表面上的层）。
    for profile in ThemeProfile::ALL {
        let decls = declarations(&read_file(
            themes_dir().join(format!("{}.css", profile.name())),
        ));
        for (_, fills) in FILLED {
            for fill in fills {
                assert_eq!(
                    resolve_color(&decls, fill).a,
                    1.0,
                    "{profile}: fill {fill} must be opaque for the matrix shape below"
                );
            }
        }
    }
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    for (category, _, _) in &expected {
        *counts.entry(category.name()).or_default() += 1;
    }
    assert_eq!(counts.get("text").copied().unwrap_or(0), 24, "TEXT x SURF");
    assert_eq!(
        counts.get("emphasis").copied().unwrap_or(0),
        30,
        "EMPHASIS x SURF"
    );
    assert_eq!(
        counts.get("border").copied().unwrap_or(0),
        18,
        "BORDER x SURF"
    );
    assert_eq!(
        counts.get("focus-ring").copied().unwrap_or(0),
        38,
        "focus ring on SURF/STATE/extras"
    );
    assert_eq!(
        counts.get("state-text").copied().unwrap_or(0),
        120,
        "TEXT x STATE"
    );
    assert_eq!(
        counts.get("filled-text").copied().unwrap_or(0),
        10,
        "FILLED pairs"
    );
    assert_eq!(
        counts.get("selection-text").copied().unwrap_or(0),
        6,
        "selection text x SURF"
    );
    assert_eq!(
        counts.get("selection-highlight").copied().unwrap_or(0),
        6,
        "selection bg x SURF"
    );
    assert_eq!(
        counts.get("disabled-text").copied().unwrap_or(0),
        13,
        "disabled text checks"
    );

    for profile in ThemeProfile::ALL {
        let decls = declarations(&read_file(
            themes_dir().join(format!("{}.css", profile.name())),
        ));
        let theme = catalog.get(profile).expect("profile prepared");
        let report = theme.contrast_report();
        assert_eq!(report.profile(), profile);
        assert_eq!(report.checks().len(), 265, "{profile}");
        assert_eq!(report.exempt_count(), 13, "{profile}");
        assert_eq!(report.failure_count(), 0, "{profile}: {report}");
        assert!(report.is_ok(), "{profile}");

        // 矩阵成员集合与独立列表一一对应（含重复计数）。
        let expected_keys: BTreeSet<(ContrastCategory, &'static str, String)> =
            expected.iter().cloned().collect();
        assert_eq!(
            expected_keys.len(),
            265,
            "independent matrix must not contain duplicates"
        );
        let report_keys: BTreeSet<(ContrastCategory, &'static str, String)> = report
            .checks()
            .iter()
            .map(|check| {
                (
                    check.category(),
                    check.foreground(),
                    check.background().to_string(),
                )
            })
            .collect();
        assert_eq!(
            report_keys.len(),
            265,
            "{profile}: report has duplicate checks"
        );
        let missing: Vec<_> = expected_keys.difference(&report_keys).collect();
        let extra: Vec<_> = report_keys.difference(&expected_keys).collect();
        assert!(missing.is_empty(), "{profile}: missing checks {missing:?}");
        assert!(extra.is_empty(), "{profile}: unexpected checks {extra:?}");

        let level = profile.contrast();
        let text_threshold = if level == ContrastLevel::High {
            7.0
        } else {
            4.5
        };
        let graphics_threshold = if level == ContrastLevel::High {
            4.5
        } else {
            3.0
        };
        let mut category_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
        for check in report.checks() {
            assert_eq!(check.profile(), profile);
            *category_counts.entry(check.category().name()).or_default() += 1;
            let required = expected_required(check.category(), level);
            if let Some(limit) = required {
                let expected_limit = match check.category() {
                    ContrastCategory::Border
                    | ContrastCategory::FocusRing
                    | ContrastCategory::SelectionHighlight => graphics_threshold,
                    _ => text_threshold,
                };
                assert_eq!(limit, expected_limit, "{profile} {check}");
                assert_eq!(check.required(), Some(expected_limit), "{profile} {check}");
                assert_ne!(check.status(), ContrastStatus::Exempt, "{profile} {check}");
            } else {
                assert_eq!(
                    check.category(),
                    ContrastCategory::DisabledText,
                    "{profile} {check}"
                );
                assert_eq!(check.required(), None, "{profile} {check}");
                assert_eq!(check.status(), ContrastStatus::Exempt, "{profile} {check}");
            }

            let (independent_foreground, independent_background, independent_ratio) =
                independent_measure(&decls, check.foreground(), check.background());
            assert!(
                (check.ratio() - independent_ratio).abs() < 1e-9,
                "{profile} {check}: reported ratio {} != independent {independent_ratio}",
                check.ratio()
            );
            assert_eq!(
                check.background_color().to_hex(),
                independent_background.to_hex(),
                "{profile} {check}: background color"
            );
            assert_eq!(
                check.foreground_color().to_hex(),
                independent_foreground.to_hex(),
                "{profile} {check}: foreground color"
            );
            assert!(
                (check.background_color().r() - independent_background.r).abs() < 1e-9
                    && (check.background_color().g() - independent_background.g).abs() < 1e-9
                    && (check.background_color().b() - independent_background.b).abs() < 1e-9
                    && (check.background_color().a() - independent_background.a).abs() < 1e-9,
                "{profile} {check}: background components"
            );
            assert!(
                (check.foreground_color().r() - independent_foreground.r).abs() < 1e-9
                    && (check.foreground_color().g() - independent_foreground.g).abs() < 1e-9
                    && (check.foreground_color().b() - independent_foreground.b).abs() < 1e-9
                    && (check.foreground_color().a() - independent_foreground.a).abs() < 1e-9,
                "{profile} {check}: foreground components"
            );
            match check.required() {
                None => assert_eq!(check.status(), ContrastStatus::Exempt, "{profile} {check}"),
                Some(limit) => {
                    let expected_status = if independent_ratio + 1e-9 >= limit {
                        ContrastStatus::Pass
                    } else {
                        ContrastStatus::Fail
                    };
                    assert_eq!(
                        check.status(),
                        expected_status,
                        "{profile} {check}: independent ratio {independent_ratio} vs limit {limit}"
                    );
                    assert!(
                        independent_ratio + 1e-9 >= limit,
                        "{profile} {check}: real theme must pass"
                    );
                }
            }
            assert_eq!(check.is_failure(), check.status() == ContrastStatus::Fail);
        }
        for (name, count) in &counts {
            assert_eq!(
                category_counts.get(name),
                Some(count),
                "{profile}: category {name}"
            );
        }
        // README 声称的最紧文本余量与独立复算一致（两位小数）：light 4.62、dark 4.76、light-high 8.68、dark-high 7.15。
        let mut tightest_text = f64::INFINITY;
        for check in report.checks() {
            if check.required() == Some(text_threshold) {
                tightest_text = tightest_text.min(check.ratio());
            }
        }
        let expected_tightest = match profile {
            ThemeProfile::Light => 4.62,
            ThemeProfile::Dark => 4.76,
            ThemeProfile::LightHigh => 8.68,
            ThemeProfile::DarkHigh => 7.15,
        };
        let rounded = (tightest_text * 100.0).round() / 100.0;
        assert_eq!(
            rounded, expected_tightest,
            "{profile}: tightest text ratio {tightest_text} does not match the documented margin"
        );
        assert!(
            tightest_text >= text_threshold,
            "{profile}: margin must be positive"
        );
        // 状态层顺序真实生效：selected 再 hover 与 hover 再 selected 的合成结果不同（至少 light 上）。
        if profile == ThemeProfile::Light {
            let surface = "color.bg.canvas";
            let selected_then_hover = resolve_color(&decls, "color.state.hover").composite_over(
                resolve_color(&decls, "color.state.selected")
                    .composite_over(resolve_color(&decls, surface)),
            );
            let hover_then_selected = resolve_color(&decls, "color.state.selected").composite_over(
                resolve_color(&decls, "color.state.hover")
                    .composite_over(resolve_color(&decls, surface)),
            );
            assert_ne!(selected_then_hover.to_hex(), hover_then_selected.to_hex());
            let reported = report
                .checks()
                .iter()
                .find(|check| {
                    check.category() == ContrastCategory::StateText
                        && check.foreground() == "color.text.primary"
                        && check.background().to_string()
                            == "color.bg.canvas + color.state.selected + color.state.hover"
                })
                .expect("selected then hover check must exist");
            assert_eq!(
                reported.background_color().to_hex(),
                selected_then_hover.to_hex()
            );
        }
    }
}

/// 默认 WCAG 门槛常量：常规 4.5/3、高对比 7/4.5、禁用态无硬门槛。
#[test]
fn default_thresholds_match_design_and_srgb_math_is_independent() {
    let normal = ContrastThresholds::wcag(ContrastLevel::Normal);
    assert_eq!(normal.text(), 4.5);
    assert_eq!(normal.graphics(), 3.0);
    assert_eq!(normal.disabled_text(), None);
    let high = ContrastThresholds::wcag(ContrastLevel::High);
    assert_eq!(high.text(), 7.0);
    assert_eq!(high.graphics(), 4.5);
    assert_eq!(high.disabled_text(), None);
    let policy = ContrastPolicy::wcag();
    assert_eq!(policy.thresholds(ContrastLevel::Normal), normal);
    assert_eq!(policy.thresholds(ContrastLevel::High), high);
    assert_eq!(ContrastPolicy::default(), policy);

    // 独立 WCAG 数值：黑白 21、原色权重、source-over 公式。
    let black = Srgb::from_hex("#000000").expect("black");
    let white = Srgb::from_hex("#ffffff").expect("white");
    assert!((black.contrast_ratio(white) - 21.0).abs() < 1e-12);
    assert!((white.contrast_ratio(black) - 21.0).abs() < 1e-12);
    assert!((black.relative_luminance() - 0.0).abs() < 1e-12);
    assert!((white.relative_luminance() - 1.0).abs() < 1e-12);
    let pure = |hex: &str| Srgb::from_hex(hex).expect("valid hex");
    assert!((pure("#ff0000").relative_luminance() - 0.2126).abs() < 1e-12);
    assert!((pure("#00ff00").relative_luminance() - 0.7152).abs() < 1e-12);
    assert!((pure("#0000ff").relative_luminance() - 0.0722).abs() < 1e-12);
    let half_black = pure("#00000080");
    let composited = half_black.composite_over(white);
    let expected_channel = 1.0 - 128.0 / 255.0;
    assert!((composited.r() - expected_channel).abs() < 1e-12);
    assert!((composited.g() - expected_channel).abs() < 1e-12);
    assert!((composited.b() - expected_channel).abs() < 1e-12);
    assert!((composited.a() - 1.0).abs() < 1e-12);
    assert_eq!(half_black.to_hex(), "#00000080");
    assert_eq!(white.to_hex(), "#ffffffff");
    assert_eq!(pure("#AbCdEf").to_hex(), "#abcdefFF".to_ascii_lowercase());
    assert!(Srgb::from_hex("#fff").is_err());
    assert!(Srgb::from_hex("#12345").is_err());
    for bad in [-0.1_f64, 1.1, f64::NAN, f64::INFINITY] {
        assert!(Srgb::from_components(bad, 0.0, 0.0, 1.0).is_err(), "{bad}");
    }
    assert!(Srgb::from_components(0.0, 0.0, 0.0, 1.0).is_ok());
}

/// 高对比门槛真实生效：把高对比门槛套到常规 profile 会失败；把常规门槛套到高对比 profile 仍通过。
#[test]
fn high_contrast_thresholds_are_applied_per_profile() {
    // 常规 profile 改用高对比门槛 → Light/Dark 都应报 Contrast 错误。
    let strict = ContrastPolicy::wcag().with_level(
        ContrastLevel::Normal,
        ContrastThresholds::wcag(ContrastLevel::High),
    );
    let strict_bundle = real_bundle().with_contrast_policy(strict);
    for profile in [ThemeProfile::Light, ThemeProfile::Dark] {
        let error = strict_bundle
            .prepare(profile)
            .expect_err("normal profile must fail under 7:1/4.5 thresholds");
        let ThemeError::Contrast(report) = error else {
            panic!("{profile}: expected Contrast error, got {error:?}");
        };
        assert_eq!(report.profile(), profile);
        assert_eq!(report.checks().len(), 265);
        assert_eq!(report.exempt_count(), 13);
        assert!(!report.is_ok(), "{profile}");
        // 独立预测失败项：按高对比门槛重新判定。
        let decls = declarations(&read_file(
            themes_dir().join(format!("{}.css", profile.name())),
        ));
        let expected = expected_matrix();
        let mut expected_failures = BTreeSet::new();
        for (category, foreground, background) in &expected {
            let background_enum = background_from_string(background);
            let (_, _, ratio) = independent_measure(&decls, foreground, &background_enum);
            if let Some(limit) = expected_required(*category, ContrastLevel::High)
                && ratio + 1e-9 < limit
            {
                expected_failures.insert((*category, *foreground, background.clone()));
            }
        }
        assert!(
            !expected_failures.is_empty(),
            "{profile}: high thresholds must exclude something"
        );
        let reported_failures: BTreeSet<(ContrastCategory, &'static str, String)> = report
            .failures()
            .map(|check| {
                (
                    check.category(),
                    check.foreground(),
                    check.background().to_string(),
                )
            })
            .collect();
        assert_eq!(
            reported_failures, expected_failures,
            "{profile}: failure set under high thresholds"
        );
        for check in report.failures() {
            assert_ne!(
                check.category(),
                ContrastCategory::DisabledText,
                "{profile}"
            );
            let expected_limit = match check.category() {
                ContrastCategory::Border
                | ContrastCategory::FocusRing
                | ContrastCategory::SelectionHighlight => 4.5,
                _ => 7.0,
            };
            assert_eq!(check.required(), Some(expected_limit), "{profile} {check}");
            assert_eq!(check.status(), ContrastStatus::Fail, "{profile} {check}");
            assert!(check.ratio() + 1e-9 < expected_limit, "{profile} {check}");
        }
    }
    // LightHigh 明确在 7:1/4.5 下通过（默认策略）；给高对比档套回常规门槛也通过。
    let light_high = real_bundle()
        .prepare(ThemeProfile::LightHigh)
        .expect("high contrast profile passes default 7:1/4.5");
    for check in light_high.contrast_report().checks() {
        match check.category() {
            ContrastCategory::Border
            | ContrastCategory::FocusRing
            | ContrastCategory::SelectionHighlight => {
                assert_eq!(check.required(), Some(4.5), "{check}");
            }
            ContrastCategory::DisabledText => assert_eq!(check.required(), None, "{check}"),
            _ => assert_eq!(check.required(), Some(7.0), "{check}"),
        }
    }
    let relaxed = ContrastPolicy::wcag().with_level(
        ContrastLevel::High,
        ContrastThresholds::wcag(ContrastLevel::Normal),
    );
    let relaxed_bundle = real_bundle().with_contrast_policy(relaxed);
    for profile in [ThemeProfile::LightHigh, ThemeProfile::DarkHigh] {
        let theme = relaxed_bundle
            .prepare(profile)
            .expect("high profile also passes with normal thresholds");
        let report = theme.contrast_report();
        assert_eq!(report.failure_count(), 0);
        for check in report.checks() {
            if check.category() == ContrastCategory::DisabledText {
                assert_eq!(check.required(), None);
            } else if matches!(
                check.category(),
                ContrastCategory::Border
                    | ContrastCategory::FocusRing
                    | ContrastCategory::SelectionHighlight
            ) {
                assert_eq!(check.required(), Some(3.0), "{check}");
            } else {
                assert_eq!(check.required(), Some(4.5), "{check}");
            }
        }
    }
}

/// 把 `ContrastBackground` 的字符串描述还原为枚举值，供独立复算失败项使用。
fn background_from_string(text: &str) -> ContrastBackground {
    let mut parts = text.split(" + ");
    let first = parts.next().expect("background role").trim();
    let layers: Vec<&str> = parts.collect();
    if layers.is_empty() {
        let role: &'static str = match first {
            "color.bg.canvas" => "color.bg.canvas",
            "color.bg.surface" => "color.bg.surface",
            "color.bg.subtle" => "color.bg.subtle",
            "color.bg.raised" => "color.bg.raised",
            "color.bg.overlay" => "color.bg.overlay",
            "color.bg.modal" => "color.bg.modal",
            "color.bg.disabled" => "color.bg.disabled",
            "color.accent.default" => "color.accent.default",
            "color.accent.hover" => "color.accent.hover",
            "color.accent.pressed" => "color.accent.pressed",
            "color.danger.default" => "color.danger.default",
            "color.danger.hover" => "color.danger.hover",
            "color.danger.pressed" => "color.danger.pressed",
            "color.warning.default" => "color.warning.default",
            "color.success.default" => "color.success.default",
            "color.info.default" => "color.info.default",
            "color.focus.ringoffset" => "color.focus.ringoffset",
            other => panic!("unexpected Role background {other}"),
        };
        ContrastBackground::Role(role)
    } else {
        let surface: &'static str = match first {
            "color.bg.canvas" => "color.bg.canvas",
            "color.bg.surface" => "color.bg.surface",
            "color.bg.subtle" => "color.bg.subtle",
            "color.bg.raised" => "color.bg.raised",
            "color.bg.overlay" => "color.bg.overlay",
            "color.bg.modal" => "color.bg.modal",
            other => panic!("unexpected Layered surface {other}"),
        };
        let layers: Vec<&'static str> = layers
            .iter()
            .map(|layer| match layer.trim() {
                "color.state.hover" => "color.state.hover",
                "color.state.pressed" => "color.state.pressed",
                "color.state.selected" => "color.state.selected",
                "color.state.disabled" => "color.state.disabled",
                "color.selection.background" => "color.selection.background",
                other => panic!("unexpected layer {other}"),
            })
            .collect();
        ContrastBackground::Layered { surface, layers }
    }
}

/// 禁用态默认只测量不判阈值；给 `disabled_text` 设值后成为硬门槛。
#[test]
fn disabled_text_is_measured_exempt_by_default_and_can_be_strictened() {
    let catalog = real_catalog();
    for profile in ThemeProfile::ALL {
        let theme = catalog.get(profile).expect("profile");
        let report = theme.contrast_report();
        let disabled: Vec<_> = report
            .checks()
            .iter()
            .filter(|check| check.category() == ContrastCategory::DisabledText)
            .collect();
        assert_eq!(disabled.len(), 13, "{profile}");
        for check in disabled {
            assert_eq!(check.foreground(), DISABLED_TEXT);
            assert_eq!(check.required(), None, "{profile} {check}");
            assert_eq!(check.status(), ContrastStatus::Exempt, "{profile} {check}");
            assert!(
                check.ratio() >= 1.0 && check.ratio() <= 21.0,
                "{profile} {check}"
            );
            assert!(!check.is_failure());
        }
        assert_eq!(report.exempt_count(), 13);
    }

    // 给禁用文字设 21:1 的硬门槛：真实主题原有的 13 项全部变成失败，其它项不受影响。
    let strict = ContrastPolicy::wcag().with_level(
        ContrastLevel::Normal,
        ContrastThresholds::new(4.5, 3.0, Some(21.0)),
    );
    let error = real_bundle()
        .with_contrast_policy(strict)
        .prepare(ThemeProfile::Light)
        .expect_err("disabled text must become a hard gate when disabled_text is set");
    let ThemeError::Contrast(report) = error else {
        panic!("expected Contrast error, got {error:?}");
    };
    assert_eq!(report.checks().len(), 265);
    assert_eq!(
        report.exempt_count(),
        0,
        "setting a disabled threshold removes exemptions"
    );
    assert_eq!(
        report.failure_count(),
        13,
        "only the 13 disabled checks fail at 21:1"
    );
    for check in report.failures() {
        assert_eq!(check.category(), ContrastCategory::DisabledText, "{check}");
        assert_eq!(check.required(), Some(21.0), "{check}");
        assert_eq!(check.status(), ContrastStatus::Fail, "{check}");
        assert!(check.ratio() + 1e-9 < 21.0, "{check}");
    }
    for check in report.checks() {
        if check.category() != ContrastCategory::DisabledText {
            assert_eq!(check.status(), ContrastStatus::Pass, "{check}");
        }
    }

    // 设一个所有禁用项都能过的门槛（0.0）：变为 Pass，不再是 Exempt。
    let trivial = ContrastPolicy::wcag().with_level(
        ContrastLevel::Normal,
        ContrastThresholds::new(4.5, 3.0, Some(0.0)),
    );
    let theme = real_bundle()
        .with_contrast_policy(trivial)
        .prepare(ThemeProfile::Light)
        .expect("disabled text passes a 0.0 threshold");
    let report = theme.contrast_report();
    assert_eq!(report.exempt_count(), 0);
    assert_eq!(report.failure_count(), 0);
    let disabled: Vec<_> = report
        .checks()
        .iter()
        .filter(|check| check.category() == ContrastCategory::DisabledText)
        .collect();
    assert_eq!(disabled.len(), 13);
    for check in disabled {
        assert_eq!(check.required(), Some(0.0));
        assert_eq!(check.status(), ContrastStatus::Pass);
    }
}

/// 真实主题改一个颜色即可让对比度失败，且失败项报告结构与独立预测一致。
#[test]
fn breaking_a_real_color_theme_fails_contrast_with_readable_failures() {
    let mut theme = m2_acceptance_support::RealTheme::load();
    // 把正文主色改成与底布相同（light.canvas = #f2f0eb）：正文在任何表面上都不可读。
    theme.light = m2_acceptance_support::edit_once(
        &theme.light,
        "--color-text-primary: #1d1b18;",
        "--color-text-primary: #f2f0eb;",
    );
    let error = theme
        .bundle()
        .prepare(ThemeProfile::Light)
        .expect_err("low-contrast primary text must fail prepare");
    let ThemeError::Contrast(report) = error else {
        panic!("expected Contrast error, got {error:?}");
    };
    assert_eq!(report.profile(), ThemeProfile::Light);
    assert_eq!(report.checks().len(), 265);
    assert!(report.failure_count() > 0);
    // 独立预测：只改了一个颜色角色，失败集必须全部涉及 color.text.primary。
    for check in report.failures() {
        assert_eq!(
            check.foreground(),
            "color.text.primary",
            "unexpected failure {check}"
        );
        assert_eq!(check.status(), ContrastStatus::Fail, "{check}");
    }
    // 文本分类在 canvas 上的失败存在。
    let canvas_failure = report
        .failures()
        .find(|check| {
            check.category() == ContrastCategory::Text
                && check.foreground() == "color.text.primary"
                && check.background().to_string() == "color.bg.canvas"
        })
        .expect("primary text on canvas must fail");
    assert_eq!(canvas_failure.ratio(), 1.0);
    assert_eq!(canvas_failure.required(), Some(4.5));
    let display = canvas_failure.to_string();
    assert!(
        display.contains("[light/text] color.text.primary"),
        "{display}"
    );
    assert!(display.contains("color.bg.canvas"), "{display}");
    assert!(display.contains("1.00:1"), "{display}");
    assert!(display.contains("4.50:1"), "{display}");
    assert!(display.contains("fail"), "{display}");
    assert!(
        report.to_string().contains("对比度检查失败：[light]"),
        "{report}"
    );
}
