//! 引用检查：改名残留由本 crate 的原始扫描发现；引用合法性、环与类型以 `TokenStore` 为准。

mod common;

use common::{
    Tokens, base_tokens, bundle_from, bundle_with_color_overrides, color_tokens, elevation_value,
    json_source, palette_with, strong_palette, text_style,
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
    // 夹具 base 自带 20 条引用，加这条别名引用共 21 条。
    assert_eq!(report.checked(), 21);
}

#[test]
fn nested_references_inside_typed_composites_are_scanned() {
    // 复合值字段里的引用（阴影层颜色）藏在 `$type` 映射与列表里：同样要检查目标角色是否存在。
    let mut base = base_tokens();
    base.insert(
        "elevation.raised".to_owned(),
        elevation_value(
            "color.bg.raised",
            Some("color.border.subtle"),
            &[
                ("0dp", "1dp", "2dp", "0dp", "color.shadow.renamed"),
                ("0dp", "4dp", "12dp", "-2dp", "color.shadow.ambient"),
            ],
        ),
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
            target: "color.shadow.renamed".to_owned(),
            path: "$.shadow[0].color".to_owned(),
            source: "base".to_owned(),
        }]
    );
    assert!(report.to_string().contains("$.shadow[0].color"));
}

#[test]
fn nested_references_inside_plain_maps_are_still_scanned() {
    // 普通数组里的映射（不是 `$type` 复合值）仍按原路径扫描：`$[0].color`。
    let mut base = base_tokens();
    base.insert(
        "palette.probe".to_owned(),
        json!([{ "color": { "$ref": "color.ghost.role" } }]),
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
            key: "palette.probe".to_owned(),
            target: "color.ghost.role".to_owned(),
            path: "$[0].color".to_owned(),
            source: "base".to_owned(),
        }]
    );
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
    // 夹具 base 自带 20 条引用（type.* 7 条 + 四个 elevation 各含 1/4/4/4 条），再加 3 条别名引用。
    assert_eq!(theme.reference_report().checked(), 23);
    assert!(theme.reference_report().is_ok());
    assert_eq!(theme.reference_report().issues().len(), 0);
    assert!(theme.reference_report().to_string().contains("23"));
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
            // key 是发起需求的根 token；缺失的目标写在消息里。
            assert_eq!(token_error.key(), Some("space.3"));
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
        elevation_value(
            "color.bg.elevated",
            Some("color.border.subtle"),
            &[
                ("0dp", "1dp", "2dp", "0dp", "color.shadow.contact"),
                ("0dp", "4dp", "12dp", "-2dp", "color.shadow.ambient"),
            ],
        ),
    );
    let bundle = complete_with_base(&base);
    let report = references_error(
        bundle
            .prepare(ThemeProfile::Light)
            .expect_err("stale reference must fail"),
    );
    assert!(matches!(
        &report.issues()[0],
        ReferenceIssue::UnknownRoleTarget { key, target, path, .. }
            if key == "elevation.raised" && target == "color.bg.elevated" && path == "$.surface"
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
            // 顶层引用链在合并阶段解析，环报在 Merge；key 是发起需求的根 token。
            assert_eq!(token_error.stage(), Stage::Merge);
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
fn composite_field_type_error_is_a_token_error_with_field_path() {
    // 排版角色的字号写了 `px`：类型错误由 TokenStore 报出，带 key、期望类型与字段路径。
    let mut base = base_tokens();
    base.insert(
        "type.body".to_owned(),
        text_style("font.ui", "14px", 400, "22dp"),
    );
    let bundle = complete_with_base(&base);
    let error = bundle
        .prepare(ThemeProfile::Light)
        .expect_err("wrong composite field type must fail");
    match error {
        ThemeError::Token(token_error) => {
            assert_eq!(token_error.stage(), Stage::Prepare);
            assert_eq!(token_error.key(), Some("type.body"));
            assert_eq!(token_error.field_path(), Some("font_size"));
            assert_eq!(token_error.expected_type(), Some("TextStyle"));
            assert_eq!(token_error.source(), Some("base"));
            assert!(
                token_error.message().contains("dp"),
                "unexpected message: {}",
                token_error.message()
            );
        }
        other => panic!("expected a token error, got: {other}"),
    }
}

#[test]
fn composite_missing_field_is_a_token_error_with_field_path() {
    // 抬升配方缺少必填的 shadow 字段：字段路径指向 shadow。
    let mut base = base_tokens();
    base.insert(
        "elevation.raised".to_owned(),
        json!({ "$type": "elevation", "surface": { "$ref": "color.bg.raised" } }),
    );
    let bundle = complete_with_base(&base);
    let error = bundle
        .prepare(ThemeProfile::Light)
        .expect_err("missing composite field must fail");
    match error {
        ThemeError::Token(token_error) => {
            assert_eq!(token_error.stage(), Stage::Prepare);
            assert_eq!(token_error.key(), Some("elevation.raised"));
            assert_eq!(token_error.field_path(), Some("shadow"));
            assert_eq!(token_error.expected_type(), Some("Elevation"));
            assert!(token_error.message().contains("shadow"));
        }
        other => panic!("expected a token error, got: {other}"),
    }
}

#[test]
fn composite_tag_mismatch_is_a_token_error() {
    // 在 type.body 上写 elevation(...)：类型标签不符由 TokenStore 报出。
    let mut base = base_tokens();
    base.insert(
        "type.body".to_owned(),
        elevation_value("color.bg.canvas", None, &[]),
    );
    let bundle = complete_with_base(&base);
    let error = bundle
        .prepare(ThemeProfile::Light)
        .expect_err("typed tag mismatch must fail");
    match error {
        ThemeError::Token(token_error) => {
            assert_eq!(token_error.stage(), Stage::Prepare);
            assert_eq!(token_error.key(), Some("type.body"));
            assert_eq!(token_error.expected_type(), Some("TextStyle"));
            assert!(token_error.message().contains("text-style"));
            assert!(token_error.message().contains("elevation"));
        }
        other => panic!("expected a token error, got: {other}"),
    }
}

#[test]
fn font_stack_must_be_a_list_of_family_names() {
    // font.ui 写成裸字符串不是 FontStack：类型错误由 TokenStore 报出。
    let mut base = base_tokens();
    base.insert("font.ui".to_owned(), json!("Inter"));
    let bundle = complete_with_base(&base);
    let error = bundle
        .prepare(ThemeProfile::Light)
        .expect_err("bare string FontStack must fail");
    match error {
        ThemeError::Token(token_error) => {
            assert_eq!(token_error.stage(), Stage::Prepare);
            assert_eq!(token_error.key(), Some("font.ui"));
            assert_eq!(token_error.expected_type(), Some("FontStack"));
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
