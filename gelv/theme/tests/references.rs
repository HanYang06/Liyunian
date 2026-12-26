//! 引用检查：改名残留由本 crate 的原始扫描发现；引用合法性、环与类型以 `TokenStore` 为准。

mod common;

use common::{
    Tokens, base_tokens, bundle_from, bundle_with_color_overrides, color_tokens, json_source,
    palette_with, strong_palette,
};
use gelv_theme::{ReferenceIssue, ThemeBundle, ThemeError, ThemeProfile};
use gelv_token::Stage;
use serde_json::json;

/// 用给定 base 与四个完整 profile 组装主题输入。
fn complete_with_base(base: &Tokens) -> ThemeBundle {
    ThemeProfile::ALL.into_iter().fold(
        ThemeBundle::new(json_source("base", base)),
        |bundle, profile| {
            bundle.with_profile(
                profile,
                json_source(profile.name(), &color_tokens(&strong_palette())),
            )
        },
    )
}

/// 取准备失败的 `References` 报告。
fn references_error(error: ThemeError) -> gelv_theme::ReferenceReport {
    match error {
        ThemeError::References(report) => report,
        other => panic!("expected a reference report, got: {other}"),
    }
}

#[test]
fn unknown_role_reference_is_reported_even_for_non_demanded_alias() {
    // palette.alias 不在 demand 里，TokenStore 不会解析它；改名残留由原始扫描发现。
    let mut base = base_tokens();
    base.insert(
        "palette.alias".to_owned(),
        json!({ "$ref": "color.text.tertiary" }),
    );
    let bundle = complete_with_base(&base);
    let error = bundle
        .prepare(ThemeProfile::Light)
        .expect_err("an unknown role target must fail");
    let report = references_error(error);
    assert!(!report.is_ok());
    assert_eq!(
        report.issues(),
        &[ReferenceIssue::UnknownRoleTarget {
            key: "palette.alias".to_owned(),
            target: "color.text.tertiary".to_owned(),
            path: "$".to_owned(),
            source: "base".to_owned(),
        }]
    );
    let text = report.to_string();
    assert!(text.contains("palette.alias"));
    assert!(text.contains("color.text.tertiary"));
    assert!(text.contains("改名"));
    // 扫描计数至少包含这条问题引用。
    assert!(report.checked() >= 22);
}

#[test]
fn nested_references_inside_lists_and_maps_are_scanned() {
    // 复合值的引用藏在列表元素与映射字段里：同样要检查目标角色是否存在。
    let mut base = base_tokens();
    base.insert(
        "elevation.raised".to_owned(),
        json!([
            { "$type": "shadow-layer", "color": { "$ref": "color.shadow.contact" } },
            { "$type": "elevation-pairing", "surface": { "$ref": "color.bg.renamed" } }
        ]),
    );
    let bundle = complete_with_base(&base);
    let report = references_error(
        bundle
            .prepare(ThemeProfile::Light)
            .expect_err("nested residue must fail"),
    );
    assert_eq!(
        report.issues(),
        &[ReferenceIssue::UnknownRoleTarget {
            key: "elevation.raised".to_owned(),
            target: "color.bg.renamed".to_owned(),
            path: "$[1].surface".to_owned(),
            source: "base".to_owned(),
        }]
    );
    assert!(report.to_string().contains("$[1].surface"));
}

#[test]
fn legacy_camelcase_target_is_caught_as_rename_residue() {
    // token key 只允许小写；旧文档里的 color.text.onAccent 如果残留为引用目标，会被当成未登记角色。
    let mut base = base_tokens();
    base.insert(
        "palette.alias".to_owned(),
        json!({ "$ref": "color.text.onAccent" }),
    );
    let bundle = complete_with_base(&base);
    let report = references_error(
        bundle
            .prepare(ThemeProfile::Light)
            .expect_err("legacy target must fail"),
    );
    assert_eq!(
        report.issues(),
        &[ReferenceIssue::UnknownRoleTarget {
            key: "palette.alias".to_owned(),
            target: "color.text.onAccent".to_owned(),
            path: "$".to_owned(),
            source: "base".to_owned(),
        }]
    );
}

#[test]
fn registered_role_and_palette_references_pass_and_are_counted() {
    // 指向已登记角色或非语义原料的引用都合法；扫描计数包含夹具里的全部引用。
    let mut base = base_tokens();
    base.insert("palette.brand.500".to_owned(), json!("#00306f"));
    base.insert(
        "palette.alias".to_owned(),
        json!({ "$ref": "elevation.raised" }),
    );
    base.insert(
        "palette.copy".to_owned(),
        json!({ "$ref": "palette.brand.500" }),
    );
    base.insert(
        "palette.surface".to_owned(),
        json!({ "$ref": "color.bg.surface" }),
    );
    let bundle = complete_with_base(&base);
    let theme = bundle
        .prepare(ThemeProfile::Light)
        .expect("registered role and palette references must pass");
    // 夹具 base 自带 21 条引用（type.* 7 条 + 四个 elevation 各含 2/4/4/4 条），再加 3 条别名引用。
    assert_eq!(theme.reference_report().checked(), 24);
    assert!(theme.reference_report().is_ok());
    assert_eq!(theme.reference_report().issues().len(), 0);
    assert!(theme.reference_report().to_string().contains("24"));
}

#[test]
fn missing_reference_target_is_a_token_error() {
    // 指向非角色命名空间且目标不存在：原始扫描不越俎代庖，由 TokenStore 的引用解析报错。
    let mut base = base_tokens();
    base.insert("space.3".to_owned(), json!({ "$ref": "palette.ghost" }));
    let bundle = complete_with_base(&base);
    let error = bundle
        .prepare(ThemeProfile::Light)
        .expect_err("missing target must fail");
    match error {
        ThemeError::Token(token_error) => {
            assert_eq!(token_error.stage(), Stage::Merge);
            assert_eq!(token_error.key(), Some("palette.ghost"));
            assert!(token_error.message().contains("palette.ghost"));
            assert!(token_error.message().contains("space.3"));
        }
        other => panic!("expected a token error, got: {other}"),
    }
}

#[test]
fn missing_role_target_is_reported_as_role_failure_first() {
    // 角色引用指向一个已删除的角色名：角色阶段先报缺角色，改名残留清单以它为准。
    let bundle = bundle_from(|_| {
        let mut palette = palette_with(&[]);
        palette.remove("color.bg.raised");
        palette.insert("color.bg.elevated", "#ffffff");
        color_tokens(&palette)
    });
    let error = bundle
        .prepare(ThemeProfile::Light)
        .expect_err("renamed role must fail");
    match error {
        ThemeError::Roles(report) => {
            // 旧角色缺失 + 新角色未登记 + 指向旧角色的引用存在，但角色阶段先报。
            assert!(report.issues().iter().any(|issue| matches!(
                issue,
                gelv_theme::RoleIssue::Missing {
                    key: "color.bg.raised",
                    ..
                }
            )));
            assert!(report
                .issues()
                .iter()
                .any(|issue| matches!(issue, gelv_theme::RoleIssue::UnknownRole { key, .. } if key == "color.bg.elevated")));
        }
        other => panic!("expected a role report, got: {other}"),
    }
    // 只改引用不改角色：引用残留由 rename 扫描报出。
    let mut base = base_tokens();
    base.insert(
        "elevation.raised".to_owned(),
        json!([
            { "$type": "elevation-pairing", "surface": { "$ref": "color.bg.elevated" } }
        ]),
    );
    let bundle = complete_with_base(&base);
    let report = references_error(
        bundle
            .prepare(ThemeProfile::Light)
            .expect_err("stale reference must fail"),
    );
    assert!(matches!(
        &report.issues()[0],
        ReferenceIssue::UnknownRoleTarget { key, target, .. }
            if key == "elevation.raised" && target == "color.bg.elevated"
    ));
}

#[test]
fn reference_cycle_is_a_token_error() {
    let mut base = base_tokens();
    base.insert("space.3".to_owned(), json!({ "$ref": "space.4" }));
    base.insert("space.4".to_owned(), json!({ "$ref": "space.3" }));
    let bundle = complete_with_base(&base);
    let error = bundle
        .prepare(ThemeProfile::Light)
        .expect_err("cycle must fail");
    match error {
        ThemeError::Token(token_error) => {
            assert_eq!(token_error.stage(), Stage::Prepare);
            assert!(token_error.message().contains("cycle"));
            assert!(token_error.message().contains("space.3"));
            assert!(token_error.message().contains("space.4"));
            assert_eq!(token_error.key(), Some("space.3"));
        }
        other => panic!("expected a token error, got: {other}"),
    }
}

#[test]
fn wrong_type_is_a_token_error_with_key_and_expected_type() {
    // 长度角色写了颜色值：角色存在、引用没问题，类型错误由 TokenStore 报出。
    let mut base = base_tokens();
    base.insert("space.3".to_owned(), json!("#ffffff"));
    let bundle = complete_with_base(&base);
    let error = bundle
        .prepare(ThemeProfile::Light)
        .expect_err("wrong type must fail");
    match error {
        ThemeError::Token(token_error) => {
            assert_eq!(token_error.stage(), Stage::Prepare);
            assert_eq!(token_error.key(), Some("space.3"));
            assert_eq!(token_error.expected_type(), Some("Length"));
            assert_eq!(token_error.source(), Some("base"));
        }
        other => panic!("expected a token error, got: {other}"),
    }

    // 颜色角色写了非法颜色：报 Color 类型错误，且错误信息带 key 与期望类型。
    let bundle = bundle_with_color_overrides(&[("color.bg.canvas", "#GGGGGG")]);
    let error = bundle
        .prepare(ThemeProfile::Dark)
        .expect_err("invalid color must fail");
    match error {
        ThemeError::Token(token_error) => {
            assert_eq!(token_error.stage(), Stage::Prepare);
            assert_eq!(token_error.key(), Some("color.bg.canvas"));
            assert_eq!(token_error.expected_type(), Some("Color"));
            assert_eq!(token_error.source(), Some("dark"));
        }
        other => panic!("expected a token error, got: {other}"),
    }
}

#[test]
fn missing_source_file_is_a_source_error() {
    let base = gelv_theme::ThemeSource::json_file("base", "definitely/missing/base.json");
    let profile = gelv_theme::ThemeSource::json_inline("light", "light.json", "{}");
    let bundle = ThemeBundle::new(base).with_profile(ThemeProfile::Light, profile);
    let error = bundle
        .prepare(ThemeProfile::Light)
        .expect_err("missing file must fail");
    match error {
        ThemeError::Source {
            source,
            message,
            position,
        } => {
            assert_eq!(source, "base");
            assert!(message.contains("cannot read"));
            assert_eq!(position, None);
        }
        other => panic!("expected a source error, got: {other}"),
    }
}
