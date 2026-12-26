//! M2 独立验收（四）：清单 schema/排序/106 角色/三类复合值/快照取值、catalog 顺序与可复现性。
#![allow(clippy::float_cmp)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::doc_markdown)]

mod m2_acceptance_support;

use std::collections::BTreeMap;

use gelv_theme::{
    ManifestValue, Role, RoleFamily, RoleInventory, RoleInventoryError, RoleKind, RoleScope,
    ThemeError, ThemeProfile,
};
use gelv_token::{
    Color, Duration, Easing, Elevation, FontFamily, FontStack, Length, Number, TextStyle, Token,
};
use serde_json::{Value, json};

use m2_acceptance_support::{
    RealTheme, add_declaration, documented_font_stacks, edit_once, real_bundle, real_catalog,
};

/// 运行时构造的 key 转成 `'static` 字符串（测试进程内泄漏，量很小）。
fn leaked(key: &str) -> &'static str {
    Box::leak(key.to_owned().into_boxed_str())
}

/// 0..=1 分量转两位小写十六进制。
fn channel(value: f64) -> u8 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let byte = (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    byte
}

/// 独立把 `gelv_token::Color` 转成 `#rrggbbaa`（不经过 `gelv_theme::Srgb`）。
fn color_hex(color: Color) -> String {
    format!(
        "#{:02x}{:02x}{:02x}{:02x}",
        channel(color.r()),
        channel(color.g()),
        channel(color.b()),
        channel(color.a())
    )
}

/// 把快照里的类型化值独立转换成清单期望的 JSON 形态。
fn expected_manifest_value(theme: &gelv_theme::PreparedTheme, role: &Role) -> Value {
    let key = role.key();
    let snapshot = theme.snapshot();
    match role.kind() {
        RoleKind::Color => {
            let color = snapshot.get(Token::<Color>::new(leaked(key)));
            json!({ "type": "color", "hex": color_hex(color) })
        }
        RoleKind::Length => {
            let length = snapshot.get(Token::<Length>::new(leaked(key)));
            json!({ "type": "length", "dp": length.dp() })
        }
        RoleKind::Number => {
            let number = snapshot.get(Token::<Number>::new(leaked(key)));
            json!({ "type": "number", "value": number.get() })
        }
        RoleKind::Duration => {
            let duration = snapshot.get(Token::<Duration>::new(leaked(key)));
            json!({ "type": "duration", "ms": duration.ms() })
        }
        RoleKind::Easing => {
            let easing = snapshot.get(Token::<Easing>::new(leaked(key)));
            json!({
                "type": "easing",
                "cubic_bezier": [easing.x1(), easing.y1(), easing.x2(), easing.y2()]
            })
        }
        RoleKind::FontFamily => {
            let family = snapshot.get(Token::<FontFamily>::new(leaked(key)));
            json!({ "type": "font-family", "name": family.name() })
        }
        RoleKind::FontStack => {
            let stack = snapshot.get(Token::<FontStack>::new(leaked(key)));
            let families: Vec<&str> = stack.families().iter().map(FontFamily::name).collect();
            json!({ "type": "font-stack", "families": families })
        }
        RoleKind::TextStyle => {
            let style = snapshot.get(Token::<TextStyle>::new(leaked(key)));
            let families: Vec<&str> = style
                .font_family
                .families()
                .iter()
                .map(FontFamily::name)
                .collect();
            json!({
                "type": "text-style",
                "font_family": families,
                "font_size": style.font_size.dp(),
                "font_weight": style.font_weight.value(),
                "line_height": style.line_height.dp(),
                "tracking": style.tracking.dp(),
            })
        }
        RoleKind::Elevation => {
            let elevation = snapshot.get(Token::<Elevation>::new(leaked(key)));
            let shadow: Vec<Value> = elevation
                .shadow
                .iter()
                .map(|layer| {
                    json!({
                        "offset_x": layer.offset_x.dp(),
                        "offset_y": layer.offset_y.dp(),
                        "blur": layer.blur.dp(),
                        "spread": layer.spread.dp(),
                        "color": color_hex(layer.color),
                    })
                })
                .collect();
            json!({
                "type": "elevation",
                "shadow": shadow,
                "surface": color_hex(elevation.surface),
                "border": elevation.border.map(color_hex),
            })
        }
    }
}

/// 独立推出清单 value.type 名称。
fn expected_type_name(role: &Role) -> &'static str {
    match role.kind() {
        RoleKind::Color => "color",
        RoleKind::Length => "length",
        RoleKind::Number => "number",
        RoleKind::Duration => "duration",
        RoleKind::Easing => "easing",
        RoleKind::FontFamily => "font-family",
        RoleKind::FontStack => "font-stack",
        RoleKind::TextStyle => "text-style",
        RoleKind::Elevation => "elevation",
    }
}

/// 清单顶层字段顺序、schema/版本、106 个按 key 排序的角色、值与快照逐项一致。
#[test]
fn manifest_schema_order_roles_values_and_snapshot_agreement() {
    let inventory = RoleInventory::standard();
    let catalog = real_catalog();
    let documented_fonts = documented_font_stacks();
    for profile in ThemeProfile::ALL {
        let theme = catalog.get(profile).expect("profile prepared");
        let manifest = theme.manifest();
        assert_eq!(manifest.tokens().len(), 106, "{profile}");
        assert_eq!(manifest.pending().len(), 0, "{profile}");
        assert!(manifest.is_complete(), "{profile}");

        let value = manifest.to_json();
        let object = value.as_object().expect("manifest JSON must be an object");
        let field_order: Vec<&str> = object.keys().map(String::as_str).collect();
        assert_eq!(
            field_order,
            vec![
                "schema",
                "schema_version",
                "profile",
                "color_mode",
                "contrast",
                "complete",
                "tokens",
                "pending",
            ],
            "{profile}: manifest top-level field order"
        );
        assert_eq!(object["schema"], json!("gelv.theme.manifest"));
        assert_eq!(object["schema_version"], json!(1));
        assert_eq!(object["profile"], json!(profile.name()));
        assert_eq!(object["color_mode"], json!(profile.color_mode().name()));
        assert_eq!(object["contrast"], json!(profile.contrast().name()));
        assert_eq!(object["complete"], json!(true));
        assert_eq!(object["pending"], json!([]));
        let tokens = object["tokens"].as_array().expect("tokens array");
        assert_eq!(tokens.len(), 106, "{profile}");

        // tokens 按 key 严格升序、唯一，且每个条目键顺序为 key/family/value。
        let mut keys: Vec<&str> = Vec::with_capacity(tokens.len());
        let mut type_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
        for token in tokens {
            let token_object = token.as_object().expect("token must be an object");
            let token_fields: Vec<&str> = token_object.keys().map(String::as_str).collect();
            assert_eq!(token_fields, vec!["key", "family", "value"], "{profile}");
            let key = token["key"].as_str().expect("key string");
            keys.push(key);
            let role = inventory.get(key).unwrap_or_else(|| {
                panic!("{profile}: manifest token {key} is not a registered role")
            });
            assert_eq!(
                token["family"],
                json!(role.family().name()),
                "{profile} {key}"
            );
            let expected_value = expected_manifest_value(theme, role);
            assert_eq!(
                &token["value"], &expected_value,
                "{profile} {key}: manifest vs snapshot"
            );
            assert_eq!(
                token["value"]["type"],
                json!(expected_type_name(role)),
                "{profile} {key}"
            );
            *type_counts.entry(expected_type_name(role)).or_default() += 1;
            // 值与公开的 ManifestValue API 一致。
            let api_entry = manifest
                .token(key)
                .unwrap_or_else(|| panic!("{key} missing"));
            assert_eq!(api_entry.key(), key);
            assert_eq!(api_entry.family(), role.family());
            assert_eq!(
                &api_entry.value().to_json(),
                &expected_value,
                "{profile} {key} API"
            );
            assert_eq!(api_entry.value().type_name(), expected_type_name(role));
        }
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        assert_eq!(keys, sorted, "{profile}: tokens must be sorted by key");
        assert_eq!(keys.len(), 106);
        assert_eq!(
            type_counts.get("color").copied().unwrap_or(0),
            42,
            "{profile}"
        );
        assert_eq!(
            type_counts.get("length").copied().unwrap_or(0),
            30,
            "{profile}"
        );
        assert_eq!(
            type_counts.get("number").copied().unwrap_or(0),
            11,
            "{profile}"
        );
        assert_eq!(
            type_counts.get("duration").copied().unwrap_or(0),
            5,
            "{profile}"
        );
        assert_eq!(
            type_counts.get("easing").copied().unwrap_or(0),
            4,
            "{profile}"
        );
        assert_eq!(
            type_counts.get("font-stack").copied().unwrap_or(0),
            3,
            "{profile}"
        );
        assert_eq!(
            type_counts.get("text-style").copied().unwrap_or(0),
            7,
            "{profile}"
        );
        assert_eq!(
            type_counts.get("elevation").copied().unwrap_or(0),
            4,
            "{profile}"
        );
        assert_eq!(
            type_counts.len(),
            8,
            "{profile}: font-family is not used by the standard inventory"
        );

        // font-stack 三类：形态与 emoji 资产切换记录 §5 一致。
        for (key, expected_families) in &documented_fonts {
            let token = manifest
                .token(key)
                .unwrap_or_else(|| panic!("{key} missing"));
            let ManifestValue::FontStack { families } = token.value() else {
                panic!("{profile} {key}: expected FontStack manifest value");
            };
            assert_eq!(families, expected_families, "{profile} {key}");
            let json_value = token.value().to_json();
            assert_eq!(json_value["type"], json!("font-stack"));
            assert_eq!(json_value["families"], json!(expected_families));
        }
        // text-style 七类：形状与取值正确（font_family 是解析后的族名列表）。
        let ui_families = match manifest.token("font.ui").expect("font.ui").value() {
            ManifestValue::FontStack { families } => families.clone(),
            other => panic!("font.ui must be font-stack, got {other:?}"),
        };
        let mono_families = match manifest.token("font.mono").expect("font.mono").value() {
            ManifestValue::FontStack { families } => families.clone(),
            other => panic!("font.mono must be font-stack, got {other:?}"),
        };
        for (key, mono) in [
            ("type.heading", false),
            ("type.title", false),
            ("type.body", false),
            ("type.bodystrong", false),
            ("type.label", false),
            ("type.caption", false),
            ("type.code", true),
        ] {
            let expected_families = if mono { &mono_families } else { &ui_families };
            let json_value = manifest
                .token(key)
                .unwrap_or_else(|| panic!("{key} missing"))
                .value()
                .to_json();
            let fields: Vec<&str> = json_value
                .as_object()
                .expect("text-style object")
                .keys()
                .map(String::as_str)
                .collect();
            assert_eq!(
                fields,
                vec![
                    "type",
                    "font_family",
                    "font_size",
                    "font_weight",
                    "line_height",
                    "tracking",
                ],
                "{profile} {key}"
            );
            assert_eq!(json_value["type"], json!("text-style"), "{profile} {key}");
            assert_eq!(
                json_value["font_family"],
                json!(expected_families),
                "{profile} {key}"
            );
            assert!(
                json_value["font_size"].as_f64().is_some_and(|v| v > 0.0),
                "{profile} {key}"
            );
            assert!(
                json_value["line_height"].as_f64().is_some_and(|v| v > 0.0),
                "{profile} {key}"
            );
            assert!(
                json_value["font_weight"]
                    .as_u64()
                    .is_some_and(|w| (1..=1000).contains(&w)),
                "{profile} {key}"
            );
            assert!(json_value["tracking"].as_f64().is_some(), "{profile} {key}");
            let expected = [
                "type.heading",
                "type.title",
                "type.body",
                "type.bodystrong",
                "type.label",
                "type.caption",
                "type.code",
            ];
            assert!(expected.contains(&key));
        }
        // elevation 四类：shape、shadow 层字段、颜色格式、flat 无 border。
        for (key, expected_layers) in [
            ("elevation.flat", 0_usize),
            ("elevation.raised", 2),
            ("elevation.overlay", 2),
            ("elevation.modal", 2),
        ] {
            let json_value = manifest
                .token(key)
                .unwrap_or_else(|| panic!("{key} missing"))
                .value()
                .to_json();
            let fields: Vec<&str> = json_value
                .as_object()
                .expect("elevation object")
                .keys()
                .map(String::as_str)
                .collect();
            assert_eq!(
                fields,
                vec!["type", "shadow", "surface", "border"],
                "{profile} {key}"
            );
            assert_eq!(json_value["type"], json!("elevation"), "{profile} {key}");
            let shadow = json_value["shadow"].as_array().expect("shadow array");
            assert_eq!(shadow.len(), expected_layers, "{profile} {key}");
            for layer in shadow {
                let layer_fields: Vec<&str> = layer
                    .as_object()
                    .expect("shadow layer object")
                    .keys()
                    .map(String::as_str)
                    .collect();
                assert_eq!(
                    layer_fields,
                    vec!["offset_x", "offset_y", "blur", "spread", "color"],
                    "{profile} {key}"
                );
                let color = layer["color"].as_str().expect("shadow color string");
                assert_eq!(color.len(), 9, "{profile} {key}");
                assert_eq!(color, &color.to_ascii_lowercase(), "{profile} {key}");
                assert!(color.starts_with('#'), "{profile} {key}");
                assert!(
                    layer["blur"].as_f64().is_some_and(|v| v >= 0.0),
                    "{profile} {key}"
                );
            }
            let surface = json_value["surface"].as_str().expect("surface string");
            assert_eq!(surface.len(), 9, "{profile} {key}");
            assert_eq!(surface, &surface.to_ascii_lowercase(), "{profile} {key}");
            if key == "elevation.flat" {
                assert_eq!(json_value["border"], Value::Null, "{profile} {key}");
            } else {
                let border = json_value["border"].as_str().expect("border string");
                assert_eq!(border.len(), 9, "{profile} {key}");
                assert_eq!(border, &border.to_ascii_lowercase(), "{profile} {key}");
            }
        }

        // 公开 API 的 value 与 JSON 一致；未知 key（含调色板）不在清单里。
        assert!(manifest.token("palette.none").is_none());
        assert!(manifest.token("color.missing").is_none());
        let value_api = manifest.to_json();
        assert_eq!(value_api, manifest.to_json(), "{profile}");
    }
}

/// 清单与 catalog 的 JSON 文本可复现，catalog 顺序固定为 light、dark、light-high、dark-high。
#[test]
fn manifest_and_catalog_json_are_reproducible_and_ordered() {
    let catalog = real_catalog();
    let catalog_json = catalog.to_json();
    let object = catalog_json.as_object().expect("catalog object");
    let fields: Vec<&str> = object.keys().map(String::as_str).collect();
    assert_eq!(fields, vec!["schema", "schema_version", "themes"]);
    assert_eq!(object["schema"], json!("gelv.theme.catalog"));
    assert_eq!(object["schema_version"], json!(1));
    let themes = object["themes"].as_array().expect("themes array");
    assert_eq!(themes.len(), 4);
    let expected_profiles = ["light", "dark", "light-high", "dark-high"];
    for (index, expected) in expected_profiles.iter().enumerate() {
        assert_eq!(themes[index]["profile"], json!(expected), "catalog order");
    }
    let iter_order: Vec<&'static str> =
        catalog.iter().map(|theme| theme.profile().name()).collect();
    assert_eq!(
        iter_order,
        vec!["light", "dark", "light-high", "dark-high"],
        "catalog iter order"
    );
    for profile in ThemeProfile::ALL {
        let theme = catalog.get(profile).expect("profile prepared");
        let themes_index = expected_profiles
            .iter()
            .position(|name| *name == profile.name())
            .expect("profile in order");
        assert_eq!(
            themes[themes_index],
            theme.manifest().to_json(),
            "{profile}: catalog theme must equal manifest"
        );
    }
    // 文本三种输出互相一致且可重复解析。
    let pretty = catalog.to_json_pretty();
    let compact = catalog.to_json_compact();
    assert_eq!(
        pretty,
        catalog.to_json_pretty(),
        "pretty output must be deterministic"
    );
    assert_eq!(
        serde_json::from_str::<Value>(&pretty).expect("pretty JSON parses"),
        catalog_json
    );
    assert_eq!(
        serde_json::from_str::<Value>(&compact).expect("compact JSON parses"),
        catalog_json
    );
    assert_eq!(compact, catalog_json.to_string());
    assert_eq!(catalog_json, catalog.to_json());
    assert!(compact.len() < pretty.len());

    // 新 bundle 分别准备单个 profile 与 prepare_all：同一 profile 的清单文本完全一致。
    let fresh = real_bundle().prepare_all().expect("fresh catalog");
    assert_eq!(
        fresh.to_json_pretty(),
        pretty,
        "prepare_all must be reproducible across bundles"
    );
    for profile in ThemeProfile::ALL {
        let single = real_bundle()
            .prepare(profile)
            .unwrap_or_else(|error| panic!("{profile} must prepare: {error}"));
        let from_catalog = fresh.get(profile).expect("profile");
        assert_eq!(
            single.manifest().to_json_pretty(),
            from_catalog.manifest().to_json_pretty(),
            "{profile}: single prepare vs prepare_all"
        );
        let pretty_manifest = from_catalog.manifest().to_json_pretty();
        assert_eq!(
            serde_json::from_str::<Value>(&pretty_manifest).expect("manifest pretty parses"),
            from_catalog.manifest().to_json()
        );
        assert_eq!(
            from_catalog.manifest().to_json_compact(),
            from_catalog.manifest().to_json().to_string()
        );
    }
}

/// 调色板/非语义命名空间不进清单；额外登记的角色可以流入 prepare 与清单。
#[test]
fn palette_tokens_stay_out_and_extra_registered_role_flows_through() {
    // 调色板与别名原料放非语义命名空间：允许声明、不导出、不计入角色。
    let mut theme = RealTheme::load();
    theme.base = add_declaration(&theme.base, "--palette-m2-check: #123456;");
    theme.base = add_declaration(&theme.base, "--palette-alias: var(--color-accent-default);");
    let prepared = theme
        .bundle()
        .prepare(ThemeProfile::Light)
        .expect("palette tokens are allowed in base");
    let manifest = prepared.manifest();
    assert_eq!(manifest.tokens().len(), 106, "palette must not be exported");
    assert!(manifest.token("palette.m2.check").is_none());
    assert!(manifest.token("palette.alias").is_none());
    assert!(manifest.is_complete());
    // 调色板里的别名引用也被引用扫描计入（base 20 + 1 = 21，加 profile 4 = 25）。
    assert_eq!(prepared.reference_report().checked(), 25);
    assert!(prepared.reference_report().is_ok());
    assert_eq!(prepared.semantics_report().checked(), 24);
    assert_eq!(prepared.contrast_report().checks().len(), 265);

    // 追加一个已登记的共享角色：未声明时缺角色失败，声明后 107 个角色导出；标准清单不认识它。
    let extended = RoleInventory::standard()
        .try_with_extra(Role::new(
            "space.11",
            RoleFamily::Space,
            RoleKind::Length,
            RoleScope::Shared,
        ))
        .expect("extra role is valid");
    assert_eq!(extended.len(), 107);
    let error = RealTheme::load()
        .bundle()
        .with_inventory(extended.clone())
        .prepare(ThemeProfile::Light)
        .expect_err("space.11 must be declared when it is registered");
    let ThemeError::Roles(report) = error else {
        panic!("expected Roles error, got {error:?}");
    };
    assert!(
        report.issues().iter().any(|issue| matches!(
            issue,
            gelv_theme::RoleIssue::Missing {
                key: "space.11",
                scope: RoleScope::Shared,
                ..
            }
        )),
        "missing space.11: {report}"
    );

    let mut theme = RealTheme::load();
    theme.base = add_declaration(&theme.base, "--space-11: 128dp;");
    let prepared = theme
        .bundle()
        .with_inventory(extended)
        .prepare(ThemeProfile::Light)
        .expect("space.11 declared and registered");
    let manifest = prepared.manifest();
    assert_eq!(manifest.tokens().len(), 107);
    assert!(manifest.is_complete());
    match manifest
        .token("space.11")
        .expect("space.11 exported")
        .value()
    {
        ManifestValue::Length { dp } => assert_eq!(*dp, 128.0),
        other => panic!("space.11 must export as length, got {other:?}"),
    }
    let json = manifest.to_json();
    let tokens = json["tokens"].as_array().expect("tokens");
    let keys: Vec<&str> = tokens
        .iter()
        .map(|token| token["key"].as_str().expect("key"))
        .collect();
    assert!(keys.contains(&"space.11"));
    assert!(
        keys.windows(2).all(|pair| pair[0] < pair[1]),
        "tokens stay sorted"
    );

    // 同一份带 space.11 的 base 用标准清单准备：space.11 是未登记角色。
    let mut theme = RealTheme::load();
    theme.base = add_declaration(&theme.base, "--space-11: 128dp;");
    let error = theme
        .bundle()
        .prepare(ThemeProfile::Light)
        .expect_err("unregistered space.11 must be rejected by the standard inventory");
    let ThemeError::Roles(report) = error else {
        panic!("expected Roles error, got {error:?}");
    };
    assert!(
        report.issues().iter().any(|issue| matches!(
            issue,
            gelv_theme::RoleIssue::UnknownRole { key, family: RoleFamily::Space, .. } if key == "space.11"
        )),
        "unknown space.11: {report}"
    );

    // try_with_extra 自身的校验：坏 key、族不匹配、重复。
    let standard = RoleInventory::standard();
    let invalid = standard
        .clone()
        .try_with_extra(Role::new(
            "Space.11",
            RoleFamily::Space,
            RoleKind::Length,
            RoleScope::Shared,
        ))
        .expect_err("invalid key");
    assert!(matches!(
        invalid,
        RoleInventoryError::InvalidKey { key: "Space.11" }
    ));
    assert!(invalid.to_string().contains("Space.11"));
    let mismatch = standard
        .clone()
        .try_with_extra(Role::new(
            "size.big",
            RoleFamily::Space,
            RoleKind::Length,
            RoleScope::Shared,
        ))
        .expect_err("family mismatch");
    assert!(matches!(
        mismatch,
        RoleInventoryError::FamilyMismatch {
            key: "size.big",
            family: RoleFamily::Space
        }
    ));
    let duplicate = standard
        .clone()
        .try_with_extra(Role::new(
            "space.3",
            RoleFamily::Space,
            RoleKind::Length,
            RoleScope::Shared,
        ))
        .expect_err("duplicate");
    assert!(matches!(
        duplicate,
        RoleInventoryError::DuplicateKey { key: "space.3" }
    ));

    // 扩展清单若删掉一个标准角色，则不再要求它；但语义/对比度检查按存在的角色跳过。
    // 这里只验证标准清单本身的稳定性，不构造残缺清单，避免误把跳过逻辑当成验收。
    let _ = edit_once;
}
