//! 语义规则检查的失败用例：elevation 配对、border 角色、阴影颜色角色、层数与 `font_family` 引用。

mod common;

use common::{base_tokens, bundle_with_base_tokens, complete_bundle, elevation_value, text_style};
use gelv_theme::{SemanticRule, SemanticsReport, ThemeError, ThemeProfile};
use gelv_token::{Elevation, Token};
use serde_json::json;

/// 一个阴影层的夹具参数：`(offset_x, offset_y, blur, spread, color_role)`。
type LayerSpec<'a> = (&'a str, &'a str, &'a str, &'a str, &'a str);
/// 合法的两层阴影配方：接触层 + 环境层。
const TWO_LAYERS: [LayerSpec<'static>; 2] = [
    ("0dp", "1dp", "2dp", "0dp", "color.shadow.contact"),
    ("0dp", "4dp", "12dp", "-2dp", "color.shadow.ambient"),
];

/// 取准备失败的 `Semantics` 报告；其它错误类型直接让测试失败。
fn semantics_error(error: ThemeError) -> SemanticsReport {
    match error {
        ThemeError::Semantics(report) => report,
        other => panic!("expected a semantics report, got: {other}"),
    }
}

#[test]
fn complete_fixture_passes_all_semantic_rules() {
    let catalog = complete_bundle()
        .prepare_all()
        .expect("fixture passes semantics");
    for profile in ThemeProfile::ALL {
        let theme = catalog.get(profile).expect("profile is prepared");
        let report = theme.semantics_report();
        assert!(report.is_ok(), "{report}");
        // 4 个 surface + 3 个 border（flat 无 border）+ 6 个阴影颜色 + 4 个层数规则 + 7 个 font_family。
        assert_eq!(report.checked(), 24);
        assert_eq!(report.issues().len(), 0);
        assert!(report.is_empty());
        let text = report.to_string();
        assert!(text.contains("通过"));
        assert!(text.contains("24"));
    }
}

#[test]
fn elevation_surface_must_pair_with_its_level() {
    // 每个等级都换成不符合配对的表面角色：必须报 ElevationSurfacePairing，且 key/路径/规则正确。
    let cases: [(&str, &str, &str); 4] = [
        ("elevation.flat", "color.bg.canvas", "color.bg.raised"),
        ("elevation.raised", "color.bg.raised", "color.bg.surface"),
        ("elevation.overlay", "color.bg.overlay", "color.bg.surface"),
        ("elevation.modal", "color.bg.modal", "color.bg.surface"),
    ];
    for (key, expected, wrong) in cases {
        let mut base = base_tokens();
        let (border, layers): (Option<&str>, &[LayerSpec<'_>]) = if key == "elevation.flat" {
            (None, &[])
        } else {
            (Some("color.border.subtle"), &TWO_LAYERS)
        };
        base.insert(key.to_owned(), elevation_value(wrong, border, layers));
        let error = bundle_with_base_tokens(&base)
            .prepare(ThemeProfile::Light)
            .expect_err("surface pairing must fail");
        // 独立错误变体：不是 Roles / References / Token / Contrast。
        let report = semantics_error(error);
        assert_eq!(report.issues().len(), 1, "{report}");
        let issue = &report.issues()[0];
        assert_eq!(issue.key, key);
        assert_eq!(issue.path, "surface");
        assert_eq!(issue.rule, SemanticRule::ElevationSurfacePairing);
        assert!(issue.detail.contains(expected), "{}", issue.detail);
        assert!(issue.detail.contains(wrong), "{}", issue.detail);
        let text = report.to_string();
        assert!(text.contains("语义检查失败"), "{text}");
        assert!(text.contains(key));
        assert!(text.contains("surface"));
        assert!(text.contains("elevation-surface-pairing"));
    }
}

#[test]
fn elevation_border_must_reference_a_border_role() {
    // border 指向非边框角色（color.bg.raised）：即使颜色可解析，也违反语义规则。
    let mut base = base_tokens();
    base.insert(
        "elevation.raised".to_owned(),
        elevation_value("color.bg.raised", Some("color.bg.raised"), &TWO_LAYERS),
    );
    let report = semantics_error(
        bundle_with_base_tokens(&base)
            .prepare(ThemeProfile::Light)
            .expect_err("border role must fail"),
    );
    assert_eq!(report.issues().len(), 1, "{report}");
    let issue = &report.issues()[0];
    assert_eq!(issue.key, "elevation.raised");
    assert_eq!(issue.path, "border");
    assert_eq!(issue.rule, SemanticRule::ElevationBorderRole);
    assert!(issue.detail.contains("color.bg.raised"));
    assert!(issue.detail.contains("color.border.*"));

    // border 指向调色板原料（值合法但不是登记角色）：同样报 ElevationBorderRole。
    let mut base = base_tokens();
    base.insert("palette.border".to_owned(), json!("#4a4a4a"));
    base.insert(
        "elevation.overlay".to_owned(),
        elevation_value("color.bg.overlay", Some("palette.border"), &TWO_LAYERS),
    );
    let report = semantics_error(
        bundle_with_base_tokens(&base)
            .prepare(ThemeProfile::Light)
            .expect_err("palette border must fail"),
    );
    assert_eq!(report.issues().len(), 1, "{report}");
    assert_eq!(report.issues()[0].rule, SemanticRule::ElevationBorderRole);
    assert!(report.issues()[0].detail.contains("palette.border"));
}

#[test]
fn border_stays_optional_for_flat_and_non_flat() {
    // flat 可以带边框；raised 可以不带边框。两种都合法。
    let mut base = base_tokens();
    base.insert(
        "elevation.flat".to_owned(),
        elevation_value("color.bg.canvas", Some("color.border.subtle"), &[]),
    );
    base.insert(
        "elevation.raised".to_owned(),
        elevation_value("color.bg.raised", None, &TWO_LAYERS),
    );
    let theme = bundle_with_base_tokens(&base)
        .prepare(ThemeProfile::Light)
        .expect("border is optional");
    let snapshot = theme.snapshot();
    let flat = snapshot.get(Token::<Elevation>::new("elevation.flat"));
    assert!(flat.border.is_some(), "flat may carry a border");
    let raised = snapshot.get(Token::<Elevation>::new("elevation.raised"));
    assert_eq!(raised.border, None, "raised may omit its border");
    // 语义规则计数不变：flat 的 border 仍算一条规则，raised 无 border 则不计数。
    assert_eq!(theme.semantics_report().checked(), 24);
    assert!(theme.semantics_report().is_ok());
}

#[test]
fn shadow_color_must_be_a_registered_color_role() {
    // 阴影颜色指向调色板原料：TokenStore 能把值转成颜色，但语义规则要求引用登记过的 color.* 角色。
    let mut base = base_tokens();
    base.insert("palette.shadow.custom".to_owned(), json!("#00000033"));
    base.insert(
        "elevation.raised".to_owned(),
        elevation_value(
            "color.bg.raised",
            Some("color.border.subtle"),
            &[
                ("0dp", "1dp", "2dp", "0dp", "palette.shadow.custom"),
                ("0dp", "4dp", "12dp", "-2dp", "color.shadow.ambient"),
            ],
        ),
    );
    let report = semantics_error(
        bundle_with_base_tokens(&base)
            .prepare(ThemeProfile::Light)
            .expect_err("palette shadow color must fail"),
    );
    assert_eq!(report.issues().len(), 1, "{report}");
    let issue = &report.issues()[0];
    assert_eq!(issue.key, "elevation.raised");
    assert_eq!(issue.path, "shadow[0].color");
    assert_eq!(issue.rule, SemanticRule::ShadowColorRole);
    assert!(issue.detail.contains("palette.shadow.custom"));
    assert!(issue.detail.contains("color.*"));

    // 允许引用现有颜色语义角色（不只限 color.shadow.*）：换成 color.text.primary 仍合法。
    let mut base = base_tokens();
    base.insert(
        "elevation.raised".to_owned(),
        elevation_value(
            "color.bg.raised",
            Some("color.border.subtle"),
            &[
                ("0dp", "1dp", "2dp", "0dp", "color.shadow.contact"),
                ("0dp", "4dp", "12dp", "-2dp", "color.text.primary"),
            ],
        ),
    );
    let theme = bundle_with_base_tokens(&base)
        .prepare(ThemeProfile::Light)
        .expect("existing semantic color roles are allowed as shadow colors");
    assert!(theme.semantics_report().is_ok());
}

#[test]
fn flat_must_not_have_shadow_layers() {
    let mut base = base_tokens();
    base.insert(
        "elevation.flat".to_owned(),
        elevation_value(
            "color.bg.canvas",
            None,
            &[("0dp", "1dp", "2dp", "0dp", "color.shadow.contact")],
        ),
    );
    let report = semantics_error(
        bundle_with_base_tokens(&base)
            .prepare(ThemeProfile::Light)
            .expect_err("flat shadow layers must fail"),
    );
    assert_eq!(report.issues().len(), 1, "{report}");
    let issue = &report.issues()[0];
    assert_eq!(issue.key, "elevation.flat");
    assert_eq!(issue.path, "shadow");
    assert_eq!(issue.rule, SemanticRule::FlatShadowLayers);
    assert!(issue.detail.contains("flat"));
    assert!(issue.detail.contains("实际有 1 层"));
}

#[test]
fn non_flat_elevations_need_at_least_two_shadow_layers() {
    let cases: [(&str, &str, &[LayerSpec<'_>]); 3] = [
        ("elevation.raised", "color.bg.raised", &TWO_LAYERS[..1]),
        ("elevation.overlay", "color.bg.overlay", &TWO_LAYERS[..1]),
        ("elevation.modal", "color.bg.modal", &[]),
    ];
    for (key, surface, layers) in cases {
        let mut base = base_tokens();
        base.insert(
            key.to_owned(),
            elevation_value(surface, Some("color.border.subtle"), layers),
        );
        let report = semantics_error(
            bundle_with_base_tokens(&base)
                .prepare(ThemeProfile::Light)
                .expect_err("layer count must fail"),
        );
        assert_eq!(report.issues().len(), 1, "{report}");
        let issue = &report.issues()[0];
        assert_eq!(issue.key, key);
        assert_eq!(issue.path, "shadow");
        assert_eq!(issue.rule, SemanticRule::MinimumShadowLayers);
        assert!(issue.detail.contains("至少需要 2 层"));
        assert!(
            issue
                .detail
                .contains(&format!("实际有 {} 层", layers.len())),
            "{}",
            issue.detail
        );
    }
}

#[test]
fn font_family_must_reference_a_font_role() {
    // font_family 指向一个不在清单里的 FontStack 原料：类型转换成功，但不能算作 font.* 角色。
    let mut base = base_tokens();
    base.insert("palette.stack".to_owned(), json!(["Inter", "sans-serif"]));
    base.insert(
        "type.body".to_owned(),
        text_style("palette.stack", "14dp", 400, "22dp"),
    );
    let report = semantics_error(
        bundle_with_base_tokens(&base)
            .prepare(ThemeProfile::Light)
            .expect_err("font_family role must fail"),
    );
    assert_eq!(report.issues().len(), 1, "{report}");
    let issue = &report.issues()[0];
    assert_eq!(issue.key, "type.body");
    assert_eq!(issue.path, "font_family");
    assert_eq!(issue.rule, SemanticRule::FontFamilyRole);
    assert!(issue.detail.contains("palette.stack"));
    assert!(issue.detail.contains("font.*"));

    // 每个 type.* 角色都要受检：换成 type.code 指向调色板同样报错。
    let mut base = base_tokens();
    base.insert(
        "palette.mono".to_owned(),
        json!(["JetBrains Mono", "monospace"]),
    );
    base.insert(
        "type.code".to_owned(),
        text_style("palette.mono", "13dp", 400, "20dp"),
    );
    let report = semantics_error(
        bundle_with_base_tokens(&base)
            .prepare(ThemeProfile::Light)
            .expect_err("type.code font_family must fail"),
    );
    assert_eq!(report.issues().len(), 1, "{report}");
    assert_eq!(report.issues()[0].key, "type.code");
    assert_eq!(report.issues()[0].rule, SemanticRule::FontFamilyRole);
}

#[test]
fn elevation_alias_is_followed_when_checking_semantics() {
    // modal 别名指向 raised：类型化值合法（两层阴影），但 surface 沿别名追到 raised 的原始值后不再配对。
    let mut base = base_tokens();
    base.insert(
        "elevation.modal".to_owned(),
        json!({ "$ref": "elevation.raised" }),
    );
    let report = semantics_error(
        bundle_with_base_tokens(&base)
            .prepare(ThemeProfile::Light)
            .expect_err("alias pairing must fail"),
    );
    assert_eq!(report.issues().len(), 1, "{report}");
    let issue = &report.issues()[0];
    assert_eq!(issue.key, "elevation.modal");
    assert_eq!(issue.path, "surface");
    assert_eq!(issue.rule, SemanticRule::ElevationSurfacePairing);
    assert!(issue.detail.contains("color.bg.modal"));
    assert!(issue.detail.contains("color.bg.raised"));
}

#[test]
fn all_semantic_issues_are_reported_sorted_and_displayable() {
    let mut base = base_tokens();
    base.insert("palette.stack".to_owned(), json!(["Inter"]));
    base.insert(
        "type.body".to_owned(),
        text_style("palette.stack", "14dp", 400, "22dp"),
    );
    base.insert("palette.shadow.custom".to_owned(), json!("#00000033"));
    base.insert(
        "elevation.raised".to_owned(),
        elevation_value(
            "color.bg.raised",
            Some("color.bg.surface"),
            &[("0dp", "1dp", "2dp", "0dp", "palette.shadow.custom")],
        ),
    );
    let error = bundle_with_base_tokens(&base)
        .prepare(ThemeProfile::Light)
        .expect_err("semantic issues must fail");
    // std::error::Error 链保留语义报告本身。
    let source = std::error::Error::source(&error).expect("semantics report is the error source");
    assert!(source.to_string().contains("语义检查失败"));
    let report = semantics_error(error);
    // 按 (key, 字段路径, 规则) 排序，一次报出全部问题而不短路。
    let summary: Vec<(&str, &str, SemanticRule)> = report
        .issues()
        .iter()
        .map(|issue| (issue.key, issue.path.as_str(), issue.rule))
        .collect();
    assert_eq!(
        summary,
        vec![
            (
                "elevation.raised",
                "border",
                SemanticRule::ElevationBorderRole
            ),
            (
                "elevation.raised",
                "shadow",
                SemanticRule::MinimumShadowLayers,
            ),
            (
                "elevation.raised",
                "shadow[0].color",
                SemanticRule::ShadowColorRole,
            ),
            ("type.body", "font_family", SemanticRule::FontFamilyRole),
        ]
    );
    // 规则评估次数：4 surface + 3 border + 5 阴影颜色（raised 改成 1 层）+ 4 层数 + 7 font_family = 23。
    // 只统计实际评估的规则，失败项也计数。
    assert_eq!(report.checked(), 23);
    let text = report.to_string();
    for expected in [
        "语义检查失败",
        "elevation-border-role",
        "minimum-shadow-layers",
        "shadow-color-role",
        "font-family-role",
    ] {
        assert!(text.contains(expected), "missing {expected} in {text}");
    }
}

#[test]
fn rule_names_and_display_are_stable() {
    for (rule, name) in [
        (
            SemanticRule::ElevationSurfacePairing,
            "elevation-surface-pairing",
        ),
        (SemanticRule::ElevationBorderRole, "elevation-border-role"),
        (SemanticRule::ShadowColorRole, "shadow-color-role"),
        (SemanticRule::FlatShadowLayers, "flat-shadow-layers"),
        (SemanticRule::MinimumShadowLayers, "minimum-shadow-layers"),
        (SemanticRule::FontFamilyRole, "font-family-role"),
    ] {
        assert_eq!(rule.name(), name);
        assert_eq!(rule.to_string(), name);
    }
}
