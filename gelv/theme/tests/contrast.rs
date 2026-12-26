//! 对比度检查：WCAG 数学、source-over 合成、完整矩阵与失败用例。

mod common;

use common::{
    assert_close, bundle_from, bundle_with_color_overrides, color_tokens, complete_bundle,
    strong_palette,
};
use gelv_theme::{
    ContrastCategory, ContrastCheck, ContrastLevel, ContrastPolicy, ContrastReport, ContrastStatus,
    ContrastThresholds, Srgb, ThemeError, ThemeProfile,
};

/// 在报告里按 (分类, 前景角色, 背景描述) 精确取出一条检查。
fn check<'a>(
    report: &'a ContrastReport,
    category: ContrastCategory,
    foreground: &str,
    background: &str,
) -> &'a ContrastCheck {
    report
        .checks()
        .iter()
        .find(|check| {
            check.category() == category
                && check.foreground() == foreground
                && check.background().to_string() == background
        })
        .unwrap_or_else(|| panic!("missing check: {category} {foreground} on {background}"))
}

/// 某一分类的检查数量。
fn count(report: &ContrastReport, category: ContrastCategory) -> usize {
    report
        .checks()
        .iter()
        .filter(|check| check.category() == category)
        .count()
}

/// 取准备失败的 `Contrast` 报告。
fn contrast_error(error: ThemeError) -> ContrastReport {
    match error {
        ThemeError::Contrast(report) => report,
        other => panic!("expected a contrast report, got: {other}"),
    }
}

#[test]
fn srgb_math_matches_wcag_and_source_over() {
    let black = Srgb::from_hex("#000000").expect("valid hex");
    let white = Srgb::from_hex("#ffffff").expect("valid hex");
    assert_close(black.relative_luminance(), 0.0);
    assert_close(white.relative_luminance(), 1.0);
    assert_close(black.contrast_ratio(white), 21.0);
    // 对比度与前后顺序无关。
    assert_close(white.contrast_ratio(black), 21.0);

    // WCAG 的经典临界值：#767676 对白色约 4.54:1 通过 4.5，#777777 约 4.48:1 不通过。
    let passing = Srgb::from_hex("#767676")
        .expect("valid hex")
        .contrast_ratio(white);
    assert!(
        passing > 4.53 && passing < 4.56,
        "unexpected ratio {passing}"
    );
    let failing = Srgb::from_hex("#777777")
        .expect("valid hex")
        .contrast_ratio(white);
    assert!(failing < 4.5, "unexpected ratio {failing}");

    // 带 alpha 的颜色解析到 0..=1 的 alpha。
    let half_black = Srgb::from_hex("#00000080").expect("valid hex");
    assert_close(half_black.a(), 128.0 / 255.0);
    // source-over：out = src * a + dst * (1 - a)。
    let composited = half_black.composite_over(white);
    assert_close(composited.r(), 127.0 / 255.0);
    assert_close(composited.a(), 1.0);
    // alpha = 0 的源不改变底色；alpha = 1 的源完全覆盖底色。
    let transparent = Srgb::from_hex("#ff000000").expect("valid hex");
    assert_eq!(transparent.composite_over(white), white);
    let opaque = Srgb::from_hex("#ff0000ff").expect("valid hex");
    let covered = opaque.composite_over(white);
    assert_close(covered.r(), 1.0);
    assert_close(covered.g(), 0.0);
    assert_close(covered.b(), 0.0);
    // 半透明红叠白：绿蓝通道各保留 (1 - a)。
    let half_red = Srgb::from_hex("#ff000080").expect("valid hex");
    let mixed = half_red.composite_over(white);
    assert_close(mixed.r(), 1.0);
    assert_close(mixed.g(), 127.0 / 255.0);
    assert_close(mixed.b(), 127.0 / 255.0);

    // 十六进制导出统一为小写 8 位。
    assert_eq!(
        Srgb::from_hex("#2D5BB8").expect("valid hex").to_hex(),
        "#2d5bb8ff"
    );
    assert_eq!(
        Srgb::from_hex("#2D5BB880").expect("valid hex").to_hex(),
        "#2d5bb880"
    );
    assert!(Srgb::from_hex("#12345").is_err());
    assert!(Srgb::from_hex("not-a-color").is_err());

    // 分量构造校验有限性与 0..=1，不夹取。
    let grey = Srgb::from_components(0.5, 0.5, 0.5, 1.0).expect("valid components");
    assert_eq!(grey.to_hex(), "#808080ff");
    assert!(Srgb::from_components(1.5, 0.0, 0.0, 1.0).is_err());
    assert!(Srgb::from_components(0.0, -0.1, 0.0, 1.0).is_err());
    assert!(Srgb::from_components(f64::NAN, 0.0, 0.0, 1.0).is_err());
    assert!(Srgb::from_components(0.0, 0.0, 0.0, f64::INFINITY).is_err());
}

#[test]
fn default_thresholds_match_the_design_document() {
    let normal = ContrastThresholds::wcag(ContrastLevel::Normal);
    assert_close(normal.text(), 4.5);
    assert_close(normal.graphics(), 3.0);
    assert_eq!(normal.disabled_text(), None);
    let high = ContrastThresholds::wcag(ContrastLevel::High);
    assert_close(high.text(), 7.0);
    assert_close(high.graphics(), 4.5);
    assert_eq!(high.disabled_text(), None);

    let policy = ContrastPolicy::wcag();
    assert_eq!(policy, ContrastPolicy::default());
    assert_eq!(policy.thresholds(ContrastLevel::Normal), normal);
    assert_eq!(policy.thresholds(ContrastLevel::High), high);
    // 自定义某一档的门槛。
    let strict = policy.with_level(
        ContrastLevel::Normal,
        ContrastThresholds::new(4.5, 3.0, Some(3.0)),
    );
    assert_eq!(
        strict.thresholds(ContrastLevel::Normal).disabled_text(),
        Some(3.0)
    );
    assert_eq!(strict.thresholds(ContrastLevel::High), high);
}

#[test]
fn all_four_profiles_pass_the_complete_matrix() {
    let catalog = complete_bundle()
        .prepare_all()
        .expect("synthetic fixture must satisfy every threshold");
    for profile in ThemeProfile::ALL {
        let theme = catalog.get(profile).expect("every profile is prepared");
        assert_eq!(theme.profile(), profile);
        let report = theme.contrast_report();
        assert_eq!(report.profile(), profile);
        assert!(report.is_ok(), "{report}");
        assert_eq!(report.failure_count(), 0);
        assert!(report.failures().next().is_none());
        // 矩阵规模：每个表面 42 项 × 6，加填充文字 10、焦点环额外 2、禁用表面 1。
        assert_eq!(report.checks().len(), 265, "profile {profile}");
        assert_eq!(report.exempt_count(), 13, "profile {profile}");
        // 分类数量。
        assert_eq!(count(report, ContrastCategory::Text), 24);
        assert_eq!(count(report, ContrastCategory::Emphasis), 30);
        assert_eq!(count(report, ContrastCategory::Border), 18);
        assert_eq!(count(report, ContrastCategory::FocusRing), 38);
        assert_eq!(count(report, ContrastCategory::StateText), 120);
        assert_eq!(count(report, ContrastCategory::FilledText), 10);
        assert_eq!(count(report, ContrastCategory::SelectionText), 6);
        assert_eq!(count(report, ContrastCategory::SelectionHighlight), 6);
        assert_eq!(count(report, ContrastCategory::DisabledText), 13);
        // 每条检查的门槛与状态一致。
        let text_limit = if profile.contrast() == ContrastLevel::High {
            7.0
        } else {
            4.5
        };
        let graphics_limit = if profile.contrast() == ContrastLevel::High {
            4.5
        } else {
            3.0
        };
        for check in report.checks() {
            assert_eq!(check.profile(), profile);
            match check.status() {
                ContrastStatus::Pass => {
                    let required = check.required().expect("a passing check has a threshold");
                    assert!(check.ratio() + 1e-9 >= required, "{check}");
                    let expected = if matches!(
                        check.category(),
                        ContrastCategory::Border
                            | ContrastCategory::FocusRing
                            | ContrastCategory::SelectionHighlight
                    ) {
                        graphics_limit
                    } else {
                        text_limit
                    };
                    assert_close(required, expected);
                }
                ContrastStatus::Exempt => {
                    assert_eq!(check.category(), ContrastCategory::DisabledText);
                    assert_eq!(check.required(), None);
                }
                ContrastStatus::Fail => panic!("unexpected failure: {check}"),
            }
        }
        // 抽样核对关键配对。
        let state = check(
            report,
            ContrastCategory::StateText,
            "color.text.primary",
            "color.bg.surface + color.state.selected + color.state.hover",
        );
        assert_eq!(state.status(), ContrastStatus::Pass);
        assert_eq!(state.background().surface(), "color.bg.surface");
        assert_eq!(
            state.background().layers(),
            &["color.state.selected", "color.state.hover"]
        );
        let ring_offset = check(
            report,
            ContrastCategory::FocusRing,
            "color.focus.ring",
            "color.focus.ringoffset",
        );
        assert_eq!(ring_offset.required(), Some(graphics_limit));
        let selection = check(
            report,
            ContrastCategory::SelectionText,
            "color.selection.text",
            "color.bg.surface + color.selection.background",
        );
        assert_eq!(selection.status(), ContrastStatus::Pass);
        let disabled = check(
            report,
            ContrastCategory::DisabledText,
            "color.text.disabled",
            "color.bg.disabled",
        );
        assert_eq!(disabled.status(), ContrastStatus::Exempt);
        assert_eq!(disabled.required(), None);
        let text = report.to_string();
        assert!(text.contains("通过"));
        assert!(text.contains(profile.name()));
    }
    assert!(catalog.to_json_pretty().contains("gelv.theme.catalog"));
}

#[test]
fn ordinary_profile_passes_while_high_contrast_rejects_seven_to_one_shortfall() {
    // #555555 在全部常规档合成上都 ≥ 4.5，但达不到高对比档的 7:1。
    let bundle = bundle_from(|profile| {
        let mut palette = strong_palette();
        if profile == ThemeProfile::Light || profile == ThemeProfile::LightHigh {
            palette.insert("color.text.secondary", "#555555");
        }
        color_tokens(&palette)
    });
    let light = bundle
        .prepare(ThemeProfile::Light)
        .expect("ordinary thresholds must still pass");
    assert!(light.contrast_report().is_ok());
    assert!(
        light
            .contrast_report()
            .checks()
            .iter()
            .filter(|check| check.foreground() == "color.text.secondary")
            .all(|check| check.status() == ContrastStatus::Pass)
    );

    let report = contrast_error(
        bundle
            .prepare(ThemeProfile::LightHigh)
            .expect_err("high contrast thresholds must reject 5x:1 secondary text"),
    );
    assert_eq!(report.profile(), ThemeProfile::LightHigh);
    assert!(report.failure_count() > 0);
    for failure in report.failures() {
        assert_eq!(failure.foreground(), "color.text.secondary");
        assert_eq!(failure.status(), ContrastStatus::Fail);
        assert_close(failure.required().expect("failures have a threshold"), 7.0);
        assert!(failure.ratio() < 7.0);
        assert_eq!(failure.profile(), ThemeProfile::LightHigh);
    }
    // 同一套检查在常规档确实通过 4.5。
    let normal_check = check(
        light.contrast_report(),
        ContrastCategory::Text,
        "color.text.secondary",
        "color.bg.surface",
    );
    assert!(normal_check.ratio() >= 4.5);
    // 未改动的 dark profile 不受影响。
    assert!(bundle.prepare(ThemeProfile::Dark).is_ok());
    let text = report.to_string();
    assert!(text.contains("light-high"));
    assert!(text.contains("color.text.secondary"));
    assert!(text.contains("7.00"));
}

#[test]
fn state_layer_failure_reports_source_over_composited_background() {
    // hover 状态层几乎涂黑：常规表面上的正文通过，但叠上 hover 后不通过。
    let bundle = bundle_with_color_overrides(&[("color.state.hover", "#000000e6")]);
    let report = contrast_error(
        bundle
            .prepare(ThemeProfile::Dark)
            .expect_err("state layer failure must fail prepare"),
    );
    assert_eq!(report.profile(), ThemeProfile::Dark);
    let direct = check(
        &report,
        ContrastCategory::Text,
        "color.text.primary",
        "color.bg.surface",
    );
    assert_eq!(direct.status(), ContrastStatus::Pass);

    let failing = check(
        &report,
        ContrastCategory::StateText,
        "color.text.primary",
        "color.bg.surface + color.state.hover",
    );
    assert_eq!(failing.status(), ContrastStatus::Fail);
    assert_close(failing.required().expect("text threshold"), 4.5);
    assert!(failing.ratio() < 4.5);
    assert_eq!(failing.background().surface(), "color.bg.surface");
    assert_eq!(failing.background().layers(), &["color.state.hover"]);
    // 背景呈现色确实是 source-over 的合成结果。
    let white = Srgb::from_hex("#ffffff").expect("valid hex");
    let expected = Srgb::from_hex("#000000e6")
        .expect("valid hex")
        .composite_over(white);
    assert_eq!(failing.background_color().to_hex(), expected.to_hex());
    // 报告可读并且列出失败项。
    let text = report.to_string();
    assert!(text.contains("未达门槛"));
    assert!(text.contains("state-text"));
    assert!(text.contains("color.state.hover"));
    assert!(text.contains("color.text.primary"));
    // 失败项全部可以通过迭代器取出。
    assert_eq!(report.failure_count(), report.failures().count());
    assert!(report.failures().all(ContrastCheck::is_failure));
}

#[test]
fn selected_then_hover_and_pressed_combinations_are_checked_in_order() {
    // selected 在下、hover/pressed 在上：两个组合都必须按顺序合成并受检。
    let bundle = bundle_with_color_overrides(&[
        ("color.state.selected", "#00306fb3"),
        ("color.state.hover", "#000000cc"),
        ("color.state.pressed", "#000000e6"),
    ]);
    let report = contrast_error(
        bundle
            .prepare(ThemeProfile::Light)
            .expect_err("selected+hover failure must fail prepare"),
    );
    let selected_hover = check(
        &report,
        ContrastCategory::StateText,
        "color.text.muted",
        "color.bg.raised + color.state.selected + color.state.hover",
    );
    assert_eq!(selected_hover.status(), ContrastStatus::Fail);
    assert_eq!(
        selected_hover.background().layers(),
        &["color.state.selected", "color.state.hover"]
    );
    let selected_pressed = check(
        &report,
        ContrastCategory::StateText,
        "color.text.muted",
        "color.bg.raised + color.state.selected + color.state.pressed",
    );
    assert_eq!(selected_pressed.status(), ContrastStatus::Fail);
    assert_eq!(
        selected_pressed.background().layers(),
        &["color.state.selected", "color.state.pressed"]
    );

    // 合成顺序：先 selected 再 hover。
    let white = Srgb::from_hex("#ffffff").expect("valid hex");
    let expected = Srgb::from_hex("#000000cc")
        .expect("valid hex")
        .composite_over(
            Srgb::from_hex("#00306fb3")
                .expect("valid hex")
                .composite_over(white),
        );
    assert_eq!(
        selected_hover.background_color().to_hex(),
        expected.to_hex()
    );
    // 顺序反了会得到不同颜色（说明这里确实按层序合成而不是任意组合）。
    let reversed = Srgb::from_hex("#00306fb3")
        .expect("valid hex")
        .composite_over(
            Srgb::from_hex("#000000cc")
                .expect("valid hex")
                .composite_over(white),
        );
    assert_ne!(
        selected_hover.background_color().to_hex(),
        reversed.to_hex()
    );
}

#[test]
fn border_and_focus_ring_failures_respect_their_thresholds() {
    // 边框：中等灰在常规档满足图形 3:1，在高对比档达不到 4.5:1。
    let bundle = bundle_from(|profile| {
        let mut palette = strong_palette();
        if profile == ThemeProfile::Light || profile == ThemeProfile::LightHigh {
            palette.insert("color.border.subtle", "#808080");
        }
        color_tokens(&palette)
    });
    let light = bundle
        .prepare(ThemeProfile::Light)
        .expect("normal graphics 3:1 holds");
    let border = check(
        light.contrast_report(),
        ContrastCategory::Border,
        "color.border.subtle",
        "color.bg.surface",
    );
    assert_eq!(border.status(), ContrastStatus::Pass);
    assert_close(border.required().expect("graphics threshold"), 3.0);
    let report = contrast_error(
        bundle
            .prepare(ThemeProfile::LightHigh)
            .expect_err("high contrast border must reach 4.5:1"),
    );
    let failures: Vec<&ContrastCheck> = report
        .failures()
        .filter(|check| check.category() == ContrastCategory::Border)
        .collect();
    assert_ne!(failures.len(), 0);
    for failure in failures {
        assert_eq!(failure.foreground(), "color.border.subtle");
        assert_close(failure.required().expect("graphics threshold"), 4.5);
        assert!(failure.ratio() < 4.5);
    }

    // 焦点环：浅灰在常规档连 3:1 都达不到。
    let bundle = bundle_with_color_overrides(&[("color.focus.ring", "#aaaaaa")]);
    let report = contrast_error(
        bundle
            .prepare(ThemeProfile::Light)
            .expect_err("focus ring must fail"),
    );
    let failing = check(
        &report,
        ContrastCategory::FocusRing,
        "color.focus.ring",
        "color.bg.surface",
    );
    assert_eq!(failing.status(), ContrastStatus::Fail);
    assert_close(failing.required().expect("graphics threshold"), 3.0);
    assert!(failing.ratio() < 3.0);
    assert!(
        report
            .failures()
            .any(|check| check.background().to_string().contains("color.state.hover"))
    );

    // 焦点环与偏移间隙色必须可区分：两者同色时焦点环检查失败。
    let bundle = bundle_with_color_overrides(&[("color.focus.ringoffset", "#002f6c")]);
    let report = contrast_error(
        bundle
            .prepare(ThemeProfile::Light)
            .expect_err("ring offset must fail"),
    );
    let offset = check(
        &report,
        ContrastCategory::FocusRing,
        "color.focus.ring",
        "color.focus.ringoffset",
    );
    assert_eq!(offset.status(), ContrastStatus::Fail);
    assert_close(offset.ratio(), 1.0);
}

#[test]
fn selection_text_and_highlight_failures_are_reported() {
    // 选区文字太浅：在选区背景（叠在表面后）上不通过文本门槛。
    let bundle = bundle_with_color_overrides(&[("color.selection.text", "#666666")]);
    let report = contrast_error(
        bundle
            .prepare(ThemeProfile::Light)
            .expect_err("selection text must fail"),
    );
    let failing = check(
        &report,
        ContrastCategory::SelectionText,
        "color.selection.text",
        "color.bg.surface + color.selection.background",
    );
    assert_eq!(failing.status(), ContrastStatus::Fail);
    assert_close(failing.required().expect("text threshold"), 4.5);
    assert!(failing.ratio() < 4.5);
    // 选区背景带 alpha 时先叠到表面：背景呈现色是合成结果。
    let white = Srgb::from_hex("#ffffff").expect("valid hex");
    let expected = Srgb::from_hex("#002f6c")
        .expect("valid hex")
        .composite_over(white);
    let alpha_check = check(
        &report,
        ContrastCategory::SelectionText,
        "color.selection.text",
        "color.bg.canvas + color.selection.background",
    );
    let canvas = Srgb::from_hex("#f4f4f6").expect("valid hex");
    assert_eq!(
        alpha_check.background_color().to_hex(),
        expected.composite_over(canvas).to_hex()
    );

    // 选区背景与表面同色：选区高亮本身不可辨，且选区文字也失去对比。
    let bundle = bundle_with_color_overrides(&[("color.selection.background", "#fefefe")]);
    let report = contrast_error(
        bundle
            .prepare(ThemeProfile::Light)
            .expect_err("selection highlight must fail"),
    );
    let highlight = check(
        &report,
        ContrastCategory::SelectionHighlight,
        "color.selection.background",
        "color.bg.surface",
    );
    assert_eq!(highlight.status(), ContrastStatus::Fail);
    assert_close(highlight.required().expect("graphics threshold"), 3.0);
    assert!(highlight.ratio() < 1.1);
    assert!(
        report
            .failures()
            .any(|check| check.category() == ContrastCategory::SelectionText)
    );
}

#[test]
fn emphasis_and_filled_text_failures_are_reported() {
    // 强调色变浅：作为前景落在表面上不通过，同时 onaccent 文字落在填充色上也不通过。
    let bundle = bundle_with_color_overrides(&[("color.accent.default", "#7aa7ff")]);
    let report = contrast_error(
        bundle
            .prepare(ThemeProfile::Light)
            .expect_err("emphasis must fail"),
    );
    let emphasis = check(
        &report,
        ContrastCategory::Emphasis,
        "color.accent.default",
        "color.bg.surface",
    );
    assert_eq!(emphasis.status(), ContrastStatus::Fail);
    assert_close(emphasis.required().expect("text threshold"), 4.5);
    assert!(emphasis.ratio() < 4.5);
    let filled = check(
        &report,
        ContrastCategory::FilledText,
        "color.text.onaccent",
        "color.accent.default",
    );
    assert_eq!(filled.status(), ContrastStatus::Fail);
    assert_close(filled.required().expect("text threshold"), 4.5);
    let inverse = check(
        &report,
        ContrastCategory::FilledText,
        "color.text.inverse",
        "color.accent.default",
    );
    assert_eq!(inverse.status(), ContrastStatus::Fail);
    // 每个失败项都是这些前景之一。
    assert!(report.failures().all(|check| matches!(
        check.foreground(),
        "color.accent.default" | "color.text.onaccent" | "color.text.inverse"
    )));
}

#[test]
fn translucent_foreground_and_fill_are_composited_before_measuring() {
    // 半透明正文：先叠到背景上再算对比度，不能按不透明黑计算。
    let bundle = bundle_with_color_overrides(&[("color.text.primary", "#00000080")]);
    let report = contrast_error(
        bundle
            .prepare(ThemeProfile::Light)
            .expect_err("half-transparent text must fail"),
    );
    let failing = check(
        &report,
        ContrastCategory::Text,
        "color.text.primary",
        "color.bg.surface",
    );
    assert_eq!(failing.status(), ContrastStatus::Fail);
    let expected = Srgb::from_hex("#00000080")
        .expect("valid hex")
        .composite_over(Srgb::from_hex("#ffffff").expect("valid hex"));
    assert_eq!(failing.foreground_color().to_hex(), expected.to_hex());
    assert!(failing.ratio() < 4.5);

    // 半透明填充色：对每个内容表面分别合成后检查 onaccent 文字，而不是把 alpha 直接忽略。
    let bundle = bundle_with_color_overrides(&[("color.accent.default", "#00306fcc")]);
    let theme = bundle
        .prepare(ThemeProfile::Light)
        .expect("translucent accent fill still passes with enough contrast");
    let report = theme.contrast_report();
    assert_eq!(count(report, ContrastCategory::FilledText), 20);
    for surface in [
        "color.bg.canvas",
        "color.bg.surface",
        "color.bg.subtle",
        "color.bg.raised",
        "color.bg.overlay",
        "color.bg.modal",
    ] {
        let background = format!("{surface} + color.accent.default");
        let filled = check(
            report,
            ContrastCategory::FilledText,
            "color.text.onaccent",
            &background,
        );
        assert_eq!(filled.status(), ContrastStatus::Pass);
        assert_eq!(filled.background().layers(), &["color.accent.default"]);
        // 呈现色 = 半透明填充叠在该表面上。
        let base = check(
            report,
            ContrastCategory::Text,
            "color.text.primary",
            surface,
        );
        assert_eq!(base.background().to_string(), surface);
    }
    assert!(report.is_ok(), "{report}");
}

#[test]
fn disabled_text_is_measured_but_exempt_by_default_and_can_be_strictened() {
    // 禁用文字几乎与表面同色：默认只测量并列出（Exempt），不让 prepare 失败。
    let bundle = bundle_with_color_overrides(&[("color.text.disabled", "#fafafa")]);
    let theme = bundle
        .prepare(ThemeProfile::Light)
        .expect("disabled checks are exempt by default");
    let report = theme.contrast_report();
    assert!(report.is_ok());
    assert_eq!(report.exempt_count(), 13);
    for check in report
        .checks()
        .iter()
        .filter(|check| check.category() == ContrastCategory::DisabledText)
    {
        assert_eq!(check.status(), ContrastStatus::Exempt);
        assert_eq!(check.required(), None);
        assert!(!check.is_failure());
    }
    let on_disabled_surface = check(
        report,
        ContrastCategory::DisabledText,
        "color.text.disabled",
        "color.bg.disabled",
    );
    assert!(on_disabled_surface.ratio() < 1.3);
    let on_state = check(
        report,
        ContrastCategory::DisabledText,
        "color.text.disabled",
        "color.bg.surface + color.state.disabled",
    );
    assert_eq!(on_state.background().layers(), &["color.state.disabled"]);
    assert!(on_state.ratio() < 1.3);
    // 禁用态不计入失败数量。
    assert_eq!(report.failure_count(), 0);
    assert_eq!(report.checks().len(), 265);

    // 显式给禁用态设门槛后，同样的主题会因为禁用文字不达标而失败。
    let strict = ContrastPolicy::wcag().with_level(
        ContrastLevel::Normal,
        ContrastThresholds::new(4.5, 3.0, Some(3.0)),
    );
    let bundle = bundle.with_contrast_policy(strict);
    let report = contrast_error(
        bundle
            .prepare(ThemeProfile::Light)
            .expect_err("strict disabled threshold must fail"),
    );
    assert!(report.failure_count() > 0);
    assert!(
        report
            .failures()
            .all(|check| check.category() == ContrastCategory::DisabledText)
    );
    for failure in report.failures() {
        assert_eq!(failure.status(), ContrastStatus::Fail);
        assert_close(failure.required().expect("strict disabled threshold"), 3.0);
        assert!(failure.ratio() < 3.0);
    }
}
