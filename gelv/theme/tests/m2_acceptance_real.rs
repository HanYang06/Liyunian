//! M2 独立验收（一）：真实主题无夹具 prepare、角色清单、真实 CSS 计数、颜色一致性与通过报告。
#![allow(clippy::float_cmp)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::doc_markdown)]

mod m2_acceptance_support;

use std::collections::BTreeSet;

use gelv_theme::{ManifestValue, RoleFamily, RoleInventory, RoleKind, RoleScope, ThemeProfile};
use gelv_token::{Color, Token};

use m2_acceptance_support::{
    declaration_key, declarations, parse_dp, parse_ms, parse_number, read_file, real_bundle,
    real_catalog, resolve_color, themes_dir,
};

/// 把运行时构造的 key 变成 `Token::new` 需要的 `'static` 字符串（测试进程内泄漏，量很小）。
fn leaked(key: &str) -> &'static str {
    Box::leak(key.to_owned().into_boxed_str())
}

/// 族、数量与种类：106 个必需角色、12 个族、42 个配色角色，全部有转换器且作用域符合规则。
#[test]
fn real_themes_prepare_without_fixture_and_inventory_is_complete() {
    let inventory = RoleInventory::standard();
    let counts = [
        (RoleFamily::Color, 42_usize),
        (RoleFamily::Space, 11),
        (RoleFamily::Size, 7),
        (RoleFamily::Radius, 7),
        (RoleFamily::Border, 3),
        (RoleFamily::Opacity, 7),
        (RoleFamily::Motion, 9),
        (RoleFamily::Layer, 4),
        (RoleFamily::Layout, 2),
        (RoleFamily::Font, 3),
        (RoleFamily::Type, 7),
        (RoleFamily::Elevation, 4),
    ];
    let mut total = 0_usize;
    for (family, expected) in counts {
        let actual = inventory.in_family(family).count();
        assert_eq!(actual, expected, "family {}", family.name());
        total += actual;
    }
    assert_eq!(total, 106);
    assert_eq!(inventory.len(), 106);
    assert!(!inventory.is_empty());

    let mut keys = BTreeSet::new();
    for role in inventory.iter() {
        assert!(
            gelv_token::is_valid_key(role.key()),
            "invalid role key {}",
            role.key()
        );
        assert_eq!(
            role.key().split('.').next(),
            Some(role.family().root()),
            "{}",
            role.key()
        );
        assert!(keys.insert(role.key()), "duplicate role key {}", role.key());
        assert!(
            role.kind().has_converter(),
            "{} has no converter",
            role.key()
        );
        match role.scope() {
            RoleScope::Profile => {
                assert_eq!(role.family(), RoleFamily::Color, "{}", role.key());
                assert_eq!(role.kind(), RoleKind::Color, "{}", role.key());
            }
            RoleScope::Shared => {
                assert_ne!(role.family(), RoleFamily::Color, "{}", role.key());
            }
        }
        let expected_kind = if role.key().starts_with("color.") {
            RoleKind::Color
        } else if role.key().starts_with("opacity.") || role.key().starts_with("layer.") {
            RoleKind::Number
        } else if role.key().starts_with("motion.duration.") {
            RoleKind::Duration
        } else if role.key().starts_with("motion.easing.") {
            RoleKind::Easing
        } else if role.key().starts_with("font.") {
            RoleKind::FontStack
        } else if role.key().starts_with("type.") {
            RoleKind::TextStyle
        } else if role.key().starts_with("elevation.") {
            RoleKind::Elevation
        } else {
            RoleKind::Length
        };
        assert_eq!(role.kind(), expected_kind, "{}", role.key());
    }
    assert_eq!(inventory.in_family(RoleFamily::Color).count(), 42);
    assert!(inventory.get("color.bg.canvas").is_some());
    assert!(inventory.get("border.hairline").is_none());

    // 真实 themes/：不带任何夹具、四个 profile 全部 prepare 成功。
    assert!(themes_dir().join("base.css").exists());
    let catalog = real_bundle()
        .prepare_all()
        .expect("real themes must prepare without any fixture");
    assert_eq!(catalog.iter().count(), 4);
    for profile in ThemeProfile::ALL {
        let theme = catalog
            .get(profile)
            .unwrap_or_else(|| panic!("{profile} missing"));
        assert_eq!(theme.profile(), profile);
        let manifest = theme.manifest();
        assert_eq!(manifest.profile(), profile);
        assert_eq!(manifest.tokens().len(), 106, "{profile}");
        assert_eq!(manifest.pending().len(), 0, "{profile}");
        assert!(manifest.is_complete(), "{profile}");
        let manifest_keys: BTreeSet<&str> = manifest
            .tokens()
            .iter()
            .map(gelv_theme::TokenEntry::key)
            .collect();
        assert_eq!(manifest_keys.len(), 106, "{profile}");
        let inventory_keys: BTreeSet<&str> = inventory.iter().map(|r| r.key()).collect();
        assert_eq!(manifest_keys, inventory_keys, "{profile}");
        assert_eq!(
            manifest
                .tokens()
                .iter()
                .filter(|t| t.family() == RoleFamily::Color)
                .count(),
            42,
            "{profile}"
        );
        // 语义规则 24 条通过；引用残留扫描 24 条引用通过（下方用独立解析核对 24）。
        assert!(theme.semantics_report().is_ok(), "{profile}");
        assert_eq!(theme.semantics_report().checked(), 24, "{profile}");
        assert!(theme.reference_report().is_ok(), "{profile}");
        assert!(theme.contrast_report().is_ok(), "{profile}");
        assert_eq!(theme.contrast_report().checks().len(), 265, "{profile}");
        assert_eq!(theme.contrast_report().exempt_count(), 13, "{profile}");
        assert_eq!(theme.contrast_report().failure_count(), 0, "{profile}");
    }
}

/// 独立解析真实 CSS：base 恰好 64 条声明（64 个共享角色），四个 profile 各恰好 42 条配色声明，键集一一对应。
#[test]
fn real_css_declaration_counts_and_key_sets_match_inventory() {
    let inventory = RoleInventory::standard();
    let inventory_keys: BTreeSet<String> =
        inventory.iter().map(|role| role.key().to_owned()).collect();
    let color_keys: BTreeSet<String> = inventory
        .in_family(RoleFamily::Color)
        .map(|role| role.key().to_owned())
        .collect();
    let shared_keys: BTreeSet<String> = inventory
        .iter()
        .filter(|role| role.family() != RoleFamily::Color)
        .map(|role| role.key().to_owned())
        .collect();
    assert_eq!(color_keys.len(), 42);
    assert_eq!(shared_keys.len(), 64);

    let base_text = read_file(themes_dir().join("base.css"));
    let base_decls = declarations(&base_text);
    assert_eq!(base_decls.len(), 64, "base.css must hold 64 declarations");
    let base_keys: BTreeSet<String> = base_decls
        .keys()
        .map(|name| declaration_key(name))
        .collect();
    assert_eq!(base_keys.len(), 64);
    assert_eq!(
        base_keys, shared_keys,
        "base.css keys must equal the 64 shared roles"
    );
    assert!(!base_keys.iter().any(|key| key.starts_with("color.")));
    assert!(!base_decls.contains_key("border-hairline"));
    assert!(base_decls.contains_key("font-ui"));
    assert!(base_decls.contains_key("font-mono"));
    assert!(base_decls.contains_key("font-emoji"));

    for profile in ThemeProfile::ALL {
        let text = read_file(themes_dir().join(format!("{}.css", profile.name())));
        let decls = declarations(&text);
        assert_eq!(decls.len(), 42, "{profile} must declare 42 color roles");
        for name in decls.keys() {
            assert!(
                name.split('-').all(|segment| !segment.is_empty()
                    && segment
                        .bytes()
                        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())),
                "{profile}: declaration name `--{name}` must be lowercase ASCII/digits joined by single hyphens"
            );
        }
        let keys: BTreeSet<String> = decls.keys().map(|name| declaration_key(name)).collect();
        assert_eq!(
            keys, color_keys,
            "{profile} color roles must correspond one-to-one"
        );
        assert!(keys.iter().all(|key| key.starts_with("color.")));
        let mut union = base_keys.clone();
        union.extend(keys);
        assert_eq!(
            union, inventory_keys,
            "{profile}: base + profile must cover 106 roles"
        );
    }

    // 独立统计引用次数：base 20 条 var() 引用 + profile 4 条颜色别名引用 = 24。
    let count_refs = |decls: &std::collections::BTreeMap<String, String>| -> usize {
        decls
            .values()
            .map(|value| value.matches("var(").count())
            .sum()
    };
    assert_eq!(count_refs(&base_decls), 20);
    let catalog = real_catalog();
    for profile in ThemeProfile::ALL {
        let decls = declarations(&read_file(
            themes_dir().join(format!("{}.css", profile.name())),
        ));
        let expected_checked = count_refs(&base_decls) + count_refs(&decls);
        assert_eq!(expected_checked, 24, "{profile}");
        let theme = catalog.get(profile).expect("profile");
        assert_eq!(
            theme.reference_report().checked(),
            expected_checked,
            "{profile}: reference scan must see every var() reference"
        );
        assert_eq!(theme.reference_report().issues().len(), 0, "{profile}");
    }
}

/// 四个 profile 的 42 个颜色角色：独立解析 CSS（含同文件 `var()` 别名）后与快照、清单三方一致。
#[test]
fn profile_colors_match_snapshot_and_manifest_one_to_one() {
    let inventory = RoleInventory::standard();
    let color_keys: Vec<String> = inventory
        .in_family(RoleFamily::Color)
        .map(|role| role.key().to_owned())
        .collect();
    let catalog = real_catalog();
    let mut resolved: Vec<(
        ThemeProfile,
        std::collections::BTreeMap<String, m2_acceptance_support::Rgba>,
    )> = Vec::new();
    for profile in ThemeProfile::ALL {
        let decls = declarations(&read_file(
            themes_dir().join(format!("{}.css", profile.name())),
        ));
        let theme = catalog.get(profile).expect("profile");
        let mut profile_colors = std::collections::BTreeMap::new();
        for key in &color_keys {
            let expected = resolve_color(&decls, key);
            // 快照里的类型化颜色。
            let snapshot = theme.snapshot().get(Token::<Color>::new(leaked(key)));
            assert!(
                (snapshot.r() - expected.r).abs() < 1e-12
                    && (snapshot.g() - expected.g).abs() < 1e-12
                    && (snapshot.b() - expected.b).abs() < 1e-12
                    && (snapshot.a() - expected.a).abs() < 1e-12,
                "{profile} {key}: snapshot {snapshot:?} != independent CSS {expected:?}"
            );
            // 清单里的规范化小写 #rrggbbaa。
            let entry = theme
                .manifest()
                .token(key)
                .unwrap_or_else(|| panic!("{profile} {key} not in manifest"));
            match entry.value() {
                ManifestValue::Color { hex } => {
                    assert_eq!(hex, &expected.to_hex(), "{profile} {key}");
                    assert_eq!(hex.len(), 9, "{profile} {key}");
                    assert_eq!(hex, &hex.to_ascii_lowercase(), "{profile} {key}");
                }
                other => panic!("{profile} {key}: expected color manifest value, got {other:?}"),
            }
            profile_colors.insert(key.clone(), expected);
        }
        assert_eq!(profile_colors.len(), 42, "{profile}");
        // 文档写明的同文件别名关系：反相等价于各自目标角色。
        for (alias, target) in [
            ("color.text.inverse", "color.bg.surface"),
            ("color.text.onaccent", "color.accent.onaccent"),
            ("color.text.danger", "color.danger.default"),
            ("color.focus.ringoffset", "color.bg.surface"),
        ] {
            assert_eq!(
                profile_colors.get(alias),
                profile_colors.get(target),
                "{profile}: {alias} must resolve to {target}"
            );
        }
        resolved.push((profile, profile_colors));
    }
    // 四个 profile 确实在配色上不同（不是复制了同一份值）。
    let by_profile = |profile: ThemeProfile| -> &std::collections::BTreeMap<String, m2_acceptance_support::Rgba> {
        &resolved
            .iter()
            .find(|(candidate, _)| *candidate == profile)
            .expect("profile collected")
            .1
    };
    for (left, right) in [
        (ThemeProfile::Light, ThemeProfile::Dark),
        (ThemeProfile::Light, ThemeProfile::LightHigh),
        (ThemeProfile::Dark, ThemeProfile::DarkHigh),
    ] {
        let differing = by_profile(left)
            .iter()
            .zip(by_profile(right).iter())
            .filter(|(a, b)| a.1 != b.1)
            .count();
        assert!(
            differing >= 20,
            "{left} vs {right} must differ in colors, only {differing}"
        );
    }
    // 颜色键集在四个 profile 之间一一对应（独立解析而不是只看清单）。
    let first_keys: BTreeSet<&String> = by_profile(ThemeProfile::Light).keys().collect();
    for profile in ThemeProfile::ALL {
        let keys: BTreeSet<&String> = by_profile(profile).keys().collect();
        assert_eq!(keys, first_keys, "{profile}");
    }
    // 独立核对几个真实值的字面量（防止解析器自洽地读错）。
    let light = declarations(&read_file(themes_dir().join("light.css")));
    let bg = resolve_color(&light, "color.bg.canvas");
    assert_eq!(bg.to_hex(), "#f2f0ebff");
    assert_eq!(parse_dp("8dp"), 8.0);
    assert_eq!(parse_ms("90ms"), 90.0);
    assert_eq!(parse_number("0.72"), 0.72);
}
