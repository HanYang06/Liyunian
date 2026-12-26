//! 角色清单检查的失败用例：缺角色、profile 不完整、未登记角色、改名残留与禁止键。

mod common;

use common::{
    Tokens, base_tokens, bundle_from, color_tokens, json_source, palette_with, strong_palette,
};
use gelv_theme::{RoleFamily, RoleIssue, RoleScope, ThemeBundle, ThemeError, ThemeProfile};
use serde_json::json;

/// 取准备失败的 `Roles` 报告；其它错误类型直接让测试失败。
fn roles_error(error: ThemeError) -> gelv_theme::RoleReport {
    match error {
        ThemeError::Roles(report) => report,
        other => panic!("expected a role report, got: {other}"),
    }
}

#[test]
fn each_profile_missing_one_color_role_fails_prepare() {
    // theme-metrics §9：四个 profile 都只缺一个语义角色时，prepare 必须失败。
    for missing in ThemeProfile::ALL {
        let bundle = bundle_from(|profile| {
            let mut tokens = color_tokens(&palette_with(&[]));
            if profile == missing {
                tokens.remove("color.bg.canvas");
            }
            tokens
        });
        let error = bundle
            .prepare(missing)
            .expect_err("a profile missing one color role must not prepare");
        let report = roles_error(error);
        assert_eq!(report.len(), 1, "profile {missing}: {report}");
        assert_eq!(
            report.issues(),
            &[RoleIssue::Missing {
                profile: missing,
                key: "color.bg.canvas",
                scope: RoleScope::Profile,
            }]
        );
        // 缺角色不是回退：整套准备同样失败。
        assert!(matches!(bundle.prepare_all(), Err(ThemeError::Roles(_))));
    }
}

#[test]
fn missing_shared_and_composite_roles_are_reported_sorted_by_key() {
    let mut base = base_tokens();
    base.remove("space.3");
    // 复合角色同样必须在原始条目里存在，即使类型化 demand 还没接入。
    base.remove("elevation.raised");
    let bundle = ThemeBundle::new(json_source("base", &base));
    let bundle = ThemeProfile::ALL
        .into_iter()
        .fold(bundle, |bundle, profile| {
            bundle.with_profile(
                profile,
                json_source(profile.name(), &color_tokens(&strong_palette())),
            )
        });
    let report = roles_error(
        bundle
            .prepare(ThemeProfile::Light)
            .expect_err("roles must be complete"),
    );
    assert_eq!(
        report.issues(),
        &[
            RoleIssue::Missing {
                profile: ThemeProfile::Light,
                key: "elevation.raised",
                scope: RoleScope::Shared,
            },
            RoleIssue::Missing {
                profile: ThemeProfile::Light,
                key: "space.3",
                scope: RoleScope::Shared,
            },
        ]
    );
}

#[test]
fn color_role_declared_only_in_base_does_not_count_for_the_profile() {
    // base 给了 color.bg.canvas，但 dark profile 没有自己声明：合并后有值也不接受。
    let mut base = base_tokens();
    base.insert("color.bg.canvas".to_owned(), json!("#f4f4f6"));
    let full = color_tokens(&palette_with(&[]));
    let mut dark = full.clone();
    dark.remove("color.bg.canvas");
    let bundle = ThemeBundle::new(json_source("base", &base))
        .with_profile(ThemeProfile::Light, json_source("light", &full))
        .with_profile(ThemeProfile::Dark, json_source("dark", &dark))
        .with_profile(ThemeProfile::LightHigh, json_source("light-high", &full))
        .with_profile(ThemeProfile::DarkHigh, json_source("dark-high", &full));
    let report = roles_error(
        bundle
            .prepare(ThemeProfile::Dark)
            .expect_err("profile must declare its colors"),
    );
    assert_eq!(
        report.issues(),
        &[RoleIssue::NotDeclaredInProfile {
            profile: ThemeProfile::Dark,
            key: "color.bg.canvas",
        }]
    );
    // 其它 profile 不受影响。
    assert!(bundle.prepare(ThemeProfile::Light).is_ok());
}

#[test]
fn renamed_role_leaves_missing_and_unknown_residue() {
    // 模拟把 color.text.muted 改名成 color.text.tertiary，但只改了一个 profile。
    let bundle = bundle_from(|profile| {
        let mut tokens = color_tokens(&palette_with(&[]));
        if profile == ThemeProfile::Light {
            tokens.remove("color.text.muted");
            tokens.insert("color.text.tertiary".to_owned(), json!("#2b2b2b"));
        }
        tokens
    });
    let error = bundle
        .prepare(ThemeProfile::Light)
        .expect_err("rename residue must fail");
    let report = roles_error(error);
    assert_eq!(
        report.issues(),
        &[
            RoleIssue::Missing {
                profile: ThemeProfile::Light,
                key: "color.text.muted",
                scope: RoleScope::Profile,
            },
            RoleIssue::UnknownRole {
                source: "light".to_owned(),
                profile: Some(ThemeProfile::Light),
                key: "color.text.tertiary".to_owned(),
                family: RoleFamily::Color,
            },
        ]
    );
    let text = report.to_string();
    assert!(text.contains("color.text.muted"));
    assert!(text.contains("color.text.tertiary"));
    assert!(text.contains("改名"));
    // 其它 profile 仍各自完整。
    assert!(bundle.prepare(ThemeProfile::Dark).is_ok());
}

#[test]
fn unknown_role_in_base_and_in_profile_is_reported() {
    // base 里塞一个未登记角色：报在 base 源上，profile 为 None。
    let mut base = base_tokens();
    base.insert("color.accent.subtle".to_owned(), json!("#335588"));
    let full = color_tokens(&palette_with(&[]));
    let bundle = ThemeBundle::new(json_source("base", &base))
        .with_profile(ThemeProfile::Light, json_source("light", &full))
        .with_profile(ThemeProfile::Dark, json_source("dark", &full))
        .with_profile(ThemeProfile::LightHigh, json_source("light-high", &full))
        .with_profile(ThemeProfile::DarkHigh, json_source("dark-high", &full));
    let report = roles_error(
        bundle
            .prepare(ThemeProfile::Light)
            .expect_err("unknown role must fail"),
    );
    assert_eq!(
        report.issues(),
        &[RoleIssue::UnknownRole {
            source: "base".to_owned(),
            profile: None,
            key: "color.accent.subtle".to_owned(),
            family: RoleFamily::Color,
        }]
    );
    let text = report.to_string();
    assert!(text.contains("shared:base"));
    assert!(text.contains("palette.*"));

    // profile 源里塞一个未登记角色：报在对应 profile 上。
    let bundle = bundle_from(|profile| {
        let mut tokens = color_tokens(&palette_with(&[]));
        if profile == ThemeProfile::Dark {
            tokens.insert("motion.duration.medium".to_owned(), json!("120ms"));
        }
        tokens
    });
    let report = roles_error(
        bundle
            .prepare(ThemeProfile::Dark)
            .expect_err("unknown role must fail"),
    );
    assert_eq!(
        report.issues(),
        &[RoleIssue::UnknownRole {
            source: "dark".to_owned(),
            profile: Some(ThemeProfile::Dark),
            key: "motion.duration.medium".to_owned(),
            family: RoleFamily::Motion,
        }]
    );
    assert!(report.to_string().contains("profile:dark"));
}

#[test]
fn border_hairline_is_forbidden_in_kv() {
    // base 里写 border.hairline：它是渲染适配层的保留语义，不属于 KV。
    let mut base = base_tokens();
    base.insert("border.hairline".to_owned(), json!("1dp"));
    let full = color_tokens(&palette_with(&[]));
    let bundle = ThemeBundle::new(json_source("base", &base))
        .with_profile(ThemeProfile::Light, json_source("light", &full))
        .with_profile(ThemeProfile::Dark, json_source("dark", &full))
        .with_profile(ThemeProfile::LightHigh, json_source("light-high", &full))
        .with_profile(ThemeProfile::DarkHigh, json_source("dark-high", &full));
    let report = roles_error(
        bundle
            .prepare(ThemeProfile::Light)
            .expect_err("hairline must be forbidden"),
    );
    assert_eq!(report.len(), 1);
    match &report.issues()[0] {
        RoleIssue::ForbiddenKey {
            source,
            profile,
            key,
            reason,
        } => {
            assert_eq!(source, "base");
            assert_eq!(*profile, None);
            assert_eq!(key, "border.hairline");
            assert!(reason.contains("1 物理像素"));
        }
        other => panic!("expected ForbiddenKey, got {other:?}"),
    }

    // 写在 profile 源里同样被拒绝。
    let bundle = bundle_from(|profile| {
        let mut tokens = color_tokens(&palette_with(&[]));
        if profile == ThemeProfile::Light {
            tokens.insert("border.hairline".to_owned(), json!("1dp"));
        }
        tokens
    });
    let report = roles_error(
        bundle
            .prepare(ThemeProfile::Light)
            .expect_err("hairline must be forbidden"),
    );
    assert!(matches!(
        &report.issues()[0],
        RoleIssue::ForbiddenKey {
            profile: Some(ThemeProfile::Light),
            ..
        }
    ));
    assert!(report.to_string().contains("border.hairline"));
}

#[test]
fn palette_and_other_namespaces_are_allowed_and_not_exported() {
    // 调色板等原料放在非语义命名空间：允许声明，也允许引用已登记角色；但不能混进语义族命名空间。
    let mut base = base_tokens();
    base.insert("palette.brand.500".to_owned(), json!("#00306f"));
    base.insert("custom.experiment".to_owned(), json!(true));
    base.insert(
        "palette.alias".to_owned(),
        json!({ "$ref": "color.bg.surface" }),
    );
    let full: Tokens = color_tokens(&palette_with(&[]));
    let bundle = ThemeBundle::new(json_source("base", &base))
        .with_profile(ThemeProfile::Light, json_source("light", &full));
    let theme = bundle
        .prepare(ThemeProfile::Light)
        .expect("palette tokens must not break prepare");
    // 原料不进入导出清单。
    assert!(theme.manifest().token("palette.brand.500").is_none());
    assert!(theme.manifest().token("custom.experiment").is_none());
    assert!(theme.manifest().token("palette.alias").is_none());
    // 清单只含角色清单里的 key。
    assert!(
        theme
            .manifest()
            .tokens()
            .iter()
            .all(|entry| bundle.inventory().get(entry.key()).is_some())
    );
}
