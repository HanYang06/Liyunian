//! prepare 入口、快照取值、清单导出与 JSON/TOML 等价性。

mod common;

use std::collections::BTreeSet;

use common::{
    assert_close, base_tokens, bundle_from, bundle_with_color_overrides, color_tokens,
    complete_bundle, json_source, palette_with, strong_palette, toml_source,
};
use gelv_theme::{
    ColorMode, ContrastLevel, ManifestShadowLayer, ManifestValue, PreparedTheme, Role, RoleFamily,
    RoleInventory, RoleKind, RoleScope, Srgb, ThemeBundle, ThemeError, ThemeProfile, ThemeSource,
};
use gelv_token::{Color, Duration, Easing, Elevation, FontStack, Length, Number, TextStyle, Token};
use serde_json::{Value, json};

/// 四个 profile 都用强配色的 TOML 源组装主题输入，用于验证 JSON/TOML 等价。
fn toml_complete_bundle() -> ThemeBundle {
    ThemeProfile::ALL.into_iter().fold(
        ThemeBundle::new(toml_source("base", &base_tokens())),
        |bundle, profile| {
            let tokens = color_tokens(&strong_palette());
            bundle.with_profile(profile, toml_source(profile.name(), &tokens))
        },
    )
}

#[test]
fn profiles_expose_the_two_axes_and_stable_names() {
    assert_eq!(
        ThemeProfile::ALL.map(ThemeProfile::name),
        ["light", "dark", "light-high", "dark-high"]
    );
    for profile in ThemeProfile::ALL {
        assert_eq!(ThemeProfile::from_name(profile.name()), Some(profile));
        assert_eq!(profile.to_string(), profile.name());
    }
    assert_eq!(
        ThemeProfile::from_name("light-high"),
        Some(ThemeProfile::LightHigh)
    );
    assert_eq!(ThemeProfile::from_name("sepia"), None);
    assert_eq!(ThemeProfile::from_name("Light"), None);

    assert_eq!(ThemeProfile::Light.color_mode(), ColorMode::Light);
    assert_eq!(ThemeProfile::Dark.color_mode(), ColorMode::Dark);
    assert_eq!(ThemeProfile::LightHigh.color_mode(), ColorMode::Light);
    assert_eq!(ThemeProfile::DarkHigh.color_mode(), ColorMode::Dark);
    assert_eq!(ThemeProfile::Light.contrast(), ContrastLevel::Normal);
    assert_eq!(ThemeProfile::Dark.contrast(), ContrastLevel::Normal);
    assert_eq!(ThemeProfile::LightHigh.contrast(), ContrastLevel::High);
    assert_eq!(ThemeProfile::DarkHigh.contrast(), ContrastLevel::High);
    assert_eq!(ColorMode::Light.name(), "light");
    assert_eq!(ColorMode::Dark.name(), "dark");
    assert_eq!(ContrastLevel::Normal.name(), "normal");
    assert_eq!(ContrastLevel::High.name(), "high");
}

#[test]
#[allow(clippy::too_many_lines)]
fn prepare_all_yields_four_snapshots_with_typed_values() {
    let catalog = complete_bundle()
        .prepare_all()
        .expect("complete synthetic fixture must prepare");
    let order: Vec<ThemeProfile> = catalog.iter().map(PreparedTheme::profile).collect();
    assert_eq!(order, ThemeProfile::ALL.to_vec());
    assert_eq!(
        catalog.to_json()["themes"].as_array().map(Vec::len),
        Some(4)
    );

    for profile in ThemeProfile::ALL {
        let theme = catalog
            .get(profile)
            .expect("every profile is in the catalog");
        assert_eq!(theme.profile(), profile);
        assert!(theme.contrast_report().is_ok());
        assert!(theme.reference_report().is_ok());
        assert!(theme.semantics_report().is_ok());
        // 夹具 base 共有 20 条引用（type.* 7 条与四个 elevation 的 1+4+4+4 条）。
        assert_eq!(theme.reference_report().checked(), 20);
        // 语义规则：4 个 surface + 3 个 border + 6 个阴影颜色 + 4 个层数规则 + 7 个 font_family = 24。
        assert_eq!(theme.semantics_report().checked(), 24);
        let snapshot = theme.snapshot();
        // 颜色：四 profile 的合成配色相同。
        assert_eq!(
            snapshot.get(Token::<Color>::new("color.bg.surface")),
            Color::from_hex("#ffffff").expect("valid hex")
        );
        assert_eq!(
            snapshot.get(Token::<Color>::new("color.state.hover")),
            Color::from_hex("#0000000f").expect("valid hex")
        );
        // 长度。
        assert_close(snapshot.get(Token::<Length>::new("space.3")).dp(), 8.0);
        assert_close(
            snapshot.get(Token::<Length>::new("size.hit.min")).dp(),
            24.0,
        );
        assert_close(
            snapshot.get(Token::<Length>::new("radius.full")).dp(),
            999.0,
        );
        assert_close(snapshot.get(Token::<Length>::new("border.1")).dp(), 1.0);
        assert_close(
            snapshot
                .get(Token::<Length>::new("layout.breakpoint.expanded"))
                .dp(),
            1024.0,
        );
        // 数字与层级。
        assert_close(snapshot.get(Token::<Number>::new("opacity.4")).get(), 0.5);
        assert_close(snapshot.get(Token::<Number>::new("layer.base")).get(), 0.0);
        assert_close(
            snapshot.get(Token::<Number>::new("layer.toast")).get(),
            300.0,
        );
        // 时长与缓动。
        assert_close(
            snapshot
                .get(Token::<Duration>::new("motion.duration.fast"))
                .ms(),
            90.0,
        );
        assert_close(
            snapshot
                .get(Token::<Duration>::new("motion.duration.deliberate"))
                .ms(),
            320.0,
        );
        let easing = snapshot.get(Token::<Easing>::new("motion.easing.enter"));
        assert_close(easing.x1(), 0.0);
        assert_close(easing.y1(), 0.0);
        assert_close(easing.x2(), 0.2);
        assert_close(easing.y2(), 1.0);
        // 字体栈：有序回退链直接来自快照。
        let ui_stack = snapshot.get(Token::<FontStack>::new("font.ui"));
        let ui_families: Vec<&str> = ui_stack
            .families()
            .iter()
            .map(gelv_token::FontFamily::name)
            .collect();
        assert_eq!(ui_families, vec!["Inter", "Noto Sans SC", "sans-serif"]);
        // 排版角色：复合字段来自类型化转换。
        let body = snapshot.get(Token::<TextStyle>::new("type.body"));
        assert_close(body.font_size.dp(), 14.0);
        assert_close(body.line_height.dp(), 22.0);
        assert_close(body.tracking.dp(), 0.0);
        assert_eq!(body.font_weight.value(), 400);
        let body_families: Vec<&str> = body
            .font_family
            .families()
            .iter()
            .map(gelv_token::FontFamily::name)
            .collect();
        assert_eq!(body_families, vec!["Inter", "Noto Sans SC", "sans-serif"]);
        // 抬升配方：阴影层与解析后的 surface/border 颜色。
        let raised = snapshot.get(Token::<Elevation>::new("elevation.raised"));
        assert_eq!(raised.shadow.len(), 2);
        assert_close(raised.shadow[0].offset_y.dp(), 1.0);
        assert_close(raised.shadow[1].spread.dp(), -2.0);
        assert_eq!(Srgb::from_color(raised.surface).to_hex(), "#ffffffff");
        assert_eq!(
            raised
                .border
                .map(|border| Srgb::from_color(border).to_hex()),
            Some("#4a4a4aff".to_owned())
        );
        let flat = snapshot.get(Token::<Elevation>::new("elevation.flat"));
        assert_eq!(flat.shadow.len(), 0);
        assert_eq!(flat.border, None);
        // into_snapshot 保留快照。
        let owned = theme.clone().into_snapshot();
        assert_eq!(
            owned.get(Token::<Color>::new("color.bg.canvas")),
            Color::from_hex("#f4f4f6").expect("valid hex")
        );
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn manifest_covers_every_role_and_exports_composite_shapes() {
    let theme = complete_bundle()
        .prepare(ThemeProfile::Light)
        .expect("fixture prepares");
    let manifest = theme.manifest();
    assert_eq!(manifest.profile(), ThemeProfile::Light);
    // 106 个必需角色全部已类型化导出，没有待接入角色。
    assert_eq!(manifest.tokens().len(), 106);
    assert_eq!(manifest.pending().len(), 0);
    assert!(manifest.is_complete());

    let inventory = RoleInventory::standard();
    let expected: BTreeSet<&str> = inventory.iter().map(|role| role.key()).collect();
    let actual: BTreeSet<&str> = manifest
        .tokens()
        .iter()
        .map(gelv_theme::TokenEntry::key)
        .collect();
    assert_eq!(actual, expected);
    // 导出顺序按 key 字典序。
    assert!(
        manifest
            .tokens()
            .windows(2)
            .all(|pair| pair[0].key() < pair[1].key())
    );
    // 复合角色不再 pending，按 key 取得到。
    for key in [
        "font.ui",
        "font.mono",
        "font.emoji",
        "type.body",
        "type.bodystrong",
        "elevation.raised",
    ] {
        assert!(manifest.token(key).is_some(), "{key} must be exported");
    }
    // 值来自快照的转换结果。
    assert_eq!(
        manifest.token("color.bg.canvas").expect("canvas").value(),
        &ManifestValue::Color {
            hex: "#f4f4f6ff".to_owned()
        }
    );
    assert_eq!(
        manifest.token("color.bg.scrim").expect("scrim").value(),
        &ManifestValue::Color {
            hex: "#00000066".to_owned()
        }
    );
    assert_eq!(
        manifest.token("space.3").expect("space.3").value(),
        &ManifestValue::Length { dp: 8.0 }
    );
    assert_eq!(
        manifest.token("opacity.4").expect("opacity.4").value(),
        &ManifestValue::Number { value: 0.5 }
    );
    assert_eq!(
        manifest.token("layer.toast").expect("layer.toast").value(),
        &ManifestValue::Number { value: 300.0 }
    );
    assert_eq!(
        manifest
            .token("motion.duration.fast")
            .expect("fast")
            .value(),
        &ManifestValue::Duration { ms: 90.0 }
    );
    assert_eq!(
        manifest
            .token("motion.easing.standard")
            .expect("standard")
            .value(),
        &ManifestValue::Easing {
            cubic_bezier: [0.2, 0.0, 0.0, 1.0]
        }
    );
    assert_eq!(
        manifest.token("space.3").expect("space.3").family(),
        RoleFamily::Space
    );
    // 复合值来自类型化快照：字体回退链、排版角色与抬升配方。
    let ui_families = vec![
        "Inter".to_owned(),
        "Noto Sans SC".to_owned(),
        "sans-serif".to_owned(),
    ];
    assert_eq!(
        manifest.token("font.ui").expect("font.ui").value(),
        &ManifestValue::FontStack {
            families: ui_families.clone()
        }
    );
    assert_eq!(
        manifest.token("type.body").expect("type.body").value(),
        &ManifestValue::TextStyle {
            font_family: ui_families,
            font_size: 14.0,
            font_weight: 400,
            line_height: 22.0,
            tracking: 0.0,
        }
    );
    assert_eq!(
        manifest.token("type.code").expect("type.code").value(),
        &ManifestValue::TextStyle {
            font_family: vec![
                "JetBrains Mono".to_owned(),
                "Noto Sans SC".to_owned(),
                "monospace".to_owned(),
            ],
            font_size: 13.0,
            font_weight: 400,
            line_height: 20.0,
            tracking: 0.0,
        }
    );
    assert_eq!(
        manifest.token("font.emoji").expect("font.emoji").value(),
        &ManifestValue::FontStack {
            families: vec!["Noto Color Emoji".to_owned(), "Segoe UI Emoji".to_owned(),],
        }
    );
    assert_eq!(
        manifest.token("elevation.flat").expect("flat").value(),
        &ManifestValue::Elevation {
            shadow: Vec::new(),
            surface: "#f4f4f6ff".to_owned(),
            border: None,
        }
    );
    assert_eq!(
        manifest.token("elevation.raised").expect("raised").value(),
        &ManifestValue::Elevation {
            shadow: vec![
                ManifestShadowLayer {
                    offset_x: 0.0,
                    offset_y: 1.0,
                    blur: 2.0,
                    spread: 0.0,
                    color: "#00000026".to_owned(),
                },
                ManifestShadowLayer {
                    offset_x: 0.0,
                    offset_y: 4.0,
                    blur: 12.0,
                    spread: -2.0,
                    color: "#00000014".to_owned(),
                },
            ],
            surface: "#ffffffff".to_owned(),
            border: Some("#4a4a4aff".to_owned()),
        }
    );
    assert_eq!(
        manifest.token("elevation.modal").expect("modal").value(),
        &ManifestValue::Elevation {
            shadow: vec![
                ManifestShadowLayer {
                    offset_x: 0.0,
                    offset_y: 4.0,
                    blur: 8.0,
                    spread: 0.0,
                    color: "#00000026".to_owned(),
                },
                ManifestShadowLayer {
                    offset_x: 0.0,
                    offset_y: 16.0,
                    blur: 48.0,
                    spread: -8.0,
                    color: "#00000014".to_owned(),
                },
            ],
            surface: "#ffffffff".to_owned(),
            border: Some("#4a4a4aff".to_owned()),
        }
    );
    // 清单不包含原料 token。
    assert!(manifest.token("palette.brand.500").is_none());
}

#[test]
#[allow(clippy::too_many_lines)]
fn manifest_json_is_stable_machine_readable_and_reproducible() {
    let theme = complete_bundle()
        .prepare(ThemeProfile::Light)
        .expect("fixture prepares");
    let value = theme.manifest().to_json();
    assert_eq!(value["schema"], json!("gelv.theme.manifest"));
    assert_eq!(value["schema_version"], json!(1));
    assert_eq!(value["profile"], json!("light"));
    assert_eq!(value["color_mode"], json!("light"));
    assert_eq!(value["contrast"], json!("normal"));
    assert_eq!(value["complete"], json!(true));
    // 顶层字段集合稳定。
    let keys: BTreeSet<&str> = value
        .as_object()
        .expect("manifest is an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        BTreeSet::from([
            "schema",
            "schema_version",
            "profile",
            "color_mode",
            "contrast",
            "complete",
            "tokens",
            "pending",
        ])
    );
    let tokens = value["tokens"].as_array().expect("tokens is an array");
    assert_eq!(tokens.len(), 106);
    let token_keys: Vec<&str> = tokens
        .iter()
        .map(|token| token["key"].as_str().expect("key is a string"))
        .collect();
    let mut sorted = token_keys.clone();
    sorted.sort_unstable();
    assert_eq!(token_keys, sorted, "tokens must be sorted by key");
    // 每种值类型的 JSON 形状固定。
    let find = |key: &str| -> &Value {
        tokens
            .iter()
            .find(|token| token["key"] == json!(key))
            .unwrap_or_else(|| panic!("token {key} must be exported"))
    };
    assert_eq!(
        find("space.3"),
        &json!({
            "key": "space.3",
            "family": "space",
            "value": { "type": "length", "dp": 8.0 }
        })
    );
    assert_eq!(
        find("color.bg.canvas"),
        &json!({
            "key": "color.bg.canvas",
            "family": "color",
            "value": { "type": "color", "hex": "#f4f4f6ff" }
        })
    );
    assert_eq!(
        find("opacity.4"),
        &json!({
            "key": "opacity.4",
            "family": "opacity",
            "value": { "type": "number", "value": 0.5 }
        })
    );
    assert_eq!(
        find("motion.duration.fast"),
        &json!({
            "key": "motion.duration.fast",
            "family": "motion",
            "value": { "type": "duration", "ms": 90.0 }
        })
    );
    assert_eq!(
        find("motion.easing.standard"),
        &json!({
            "key": "motion.easing.standard",
            "family": "motion",
            "value": { "type": "easing", "cubic_bezier": [0.2, 0.0, 0.0, 1.0] }
        })
    );
    assert_eq!(
        find("layer.base"),
        &json!({
            "key": "layer.base",
            "family": "layer",
            "value": { "type": "number", "value": 0.0 }
        })
    );
    // 复合角色的 `value.type` 形态：font-stack / text-style / elevation。
    assert_eq!(
        find("font.ui"),
        &json!({
            "key": "font.ui",
            "family": "font",
            "value": {
                "type": "font-stack",
                "families": ["Inter", "Noto Sans SC", "sans-serif"]
            }
        })
    );
    assert_eq!(
        find("type.body"),
        &json!({
            "key": "type.body",
            "family": "type",
            "value": {
                "type": "text-style",
                "font_family": ["Inter", "Noto Sans SC", "sans-serif"],
                "font_size": 14.0,
                "font_weight": 400,
                "line_height": 22.0,
                "tracking": 0.0
            }
        })
    );
    assert_eq!(
        find("elevation.raised"),
        &json!({
            "key": "elevation.raised",
            "family": "elevation",
            "value": {
                "type": "elevation",
                "shadow": [
                    { "offset_x": 0.0, "offset_y": 1.0, "blur": 2.0, "spread": 0.0, "color": "#00000026" },
                    { "offset_x": 0.0, "offset_y": 4.0, "blur": 12.0, "spread": -2.0, "color": "#00000014" }
                ],
                "surface": "#ffffffff",
                "border": "#4a4a4aff"
            }
        })
    );
    assert_eq!(
        find("elevation.flat"),
        &json!({
            "key": "elevation.flat",
            "family": "elevation",
            "value": {
                "type": "elevation",
                "shadow": [],
                "surface": "#f4f4f6ff",
                "border": null
            }
        })
    );
    // 标准清单全部角色都有转换器：pending 恒为空数组，complete 为 true。
    let pending = value["pending"].as_array().expect("pending is an array");
    assert_eq!(pending.len(), 0);

    // 紧凑、缩进输出来自同一个 JSON 值，解析回去完全一致。
    let compact = theme.manifest().to_json_compact();
    let pretty = theme.manifest().to_json_pretty();
    assert_eq!(
        serde_json::from_str::<Value>(&compact).expect("compact JSON"),
        value
    );
    assert_eq!(
        serde_json::from_str::<Value>(&pretty).expect("pretty JSON"),
        value
    );
    assert!(pretty.contains("\n  \"schema\""));
    // 重新准备得到字节级相同的清单。
    let again = complete_bundle()
        .prepare(ThemeProfile::Light)
        .expect("fixture prepares again");
    assert_eq!(again.manifest().to_json_compact(), compact);

    // 高对比暗色 profile 的元数据来自 profile 轴。
    let high = complete_bundle()
        .prepare(ThemeProfile::DarkHigh)
        .expect("fixture prepares")
        .manifest()
        .to_json();
    assert_eq!(high["profile"], json!("dark-high"));
    assert_eq!(high["color_mode"], json!("dark"));
    assert_eq!(high["contrast"], json!("high"));
}

#[test]
fn catalog_exports_all_four_manifests_in_stable_order() {
    let catalog = complete_bundle().prepare_all().expect("fixture prepares");
    let value = catalog.to_json();
    assert_eq!(value["schema"], json!("gelv.theme.catalog"));
    assert_eq!(value["schema_version"], json!(1));
    let themes = value["themes"].as_array().expect("themes is an array");
    assert_eq!(themes.len(), 4);
    assert_eq!(
        themes
            .iter()
            .map(|theme| theme["profile"].as_str().expect("profile is a string"))
            .collect::<Vec<_>>(),
        vec!["light", "dark", "light-high", "dark-high"]
    );
    assert_eq!(themes[0]["contrast"], json!("normal"));
    assert_eq!(themes[2]["contrast"], json!("high"));
    assert_eq!(themes[3]["color_mode"], json!("dark"));
    let compact = catalog.to_json_compact();
    let pretty = catalog.to_json_pretty();
    assert_eq!(
        serde_json::from_str::<Value>(&compact).expect("compact JSON"),
        value
    );
    assert_eq!(
        serde_json::from_str::<Value>(&pretty).expect("pretty JSON"),
        value
    );
    assert_eq!(catalog.iter().count(), 4);
}

#[test]
fn json_and_toml_sources_produce_identical_results() {
    let json_catalog = complete_bundle()
        .prepare_all()
        .expect("JSON fixture prepares");
    let toml_catalog = toml_complete_bundle()
        .prepare_all()
        .expect("TOML fixture prepares");
    for profile in ThemeProfile::ALL {
        let json_theme = json_catalog.get(profile).expect("JSON theme");
        let toml_theme = toml_catalog.get(profile).expect("TOML theme");
        assert_eq!(json_theme.manifest(), toml_theme.manifest());
        assert_eq!(json_theme.contrast_report(), toml_theme.contrast_report());
        assert_eq!(json_theme.reference_report(), toml_theme.reference_report());
        assert_eq!(
            json_theme
                .snapshot()
                .get(Token::<Color>::new("color.bg.canvas")),
            toml_theme
                .snapshot()
                .get(Token::<Color>::new("color.bg.canvas"))
        );
    }
    assert_eq!(
        json_catalog.to_json_compact(),
        toml_catalog.to_json_compact()
    );
}

#[test]
fn profile_overrides_base_and_later_mounts_win() {
    // base 声明了共享与配色角色；profile 覆盖共享刻度与配色角色，后者必须生效。
    let mut base = base_tokens();
    base.insert("color.bg.canvas".to_owned(), json!("#000000"));
    let full = color_tokens(&strong_palette());
    let mut light = full.clone();
    light.insert("space.3".to_owned(), json!("4dp"));
    light.insert("radius.2".to_owned(), json!("6dp"));
    let bundle = ThemeBundle::new(json_source("base", &base))
        .with_profile(ThemeProfile::Light, json_source("light", &light))
        .with_profile(ThemeProfile::Dark, json_source("dark", &full))
        .with_profile(ThemeProfile::LightHigh, json_source("light-high", &full))
        .with_profile(ThemeProfile::DarkHigh, json_source("dark-high", &full));

    let light_theme = bundle.prepare(ThemeProfile::Light).expect("light prepares");
    assert_close(
        light_theme
            .snapshot()
            .get(Token::<Length>::new("space.3"))
            .dp(),
        4.0,
    );
    assert_close(
        light_theme
            .snapshot()
            .get(Token::<Length>::new("radius.2"))
            .dp(),
        6.0,
    );
    // profile 覆盖了 base 的配色（base 黑色只是被覆盖的旧值）。
    assert_eq!(
        light_theme
            .snapshot()
            .get(Token::<Color>::new("color.bg.canvas")),
        Color::from_hex("#f4f4f6").expect("valid hex")
    );
    assert_eq!(
        light_theme
            .manifest()
            .token("space.3")
            .expect("space.3")
            .value(),
        &ManifestValue::Length { dp: 4.0 }
    );

    // 未覆盖的 profile 使用 base 的共享值，配色仍是它自己的 #f4f4f6。
    let dark_theme = bundle.prepare(ThemeProfile::Dark).expect("dark prepares");
    assert_close(
        dark_theme
            .snapshot()
            .get(Token::<Length>::new("space.3"))
            .dp(),
        8.0,
    );
    assert_close(
        dark_theme
            .snapshot()
            .get(Token::<Length>::new("radius.2"))
            .dp(),
        4.0,
    );
    assert_eq!(
        dark_theme
            .snapshot()
            .get(Token::<Color>::new("color.bg.canvas")),
        Color::from_hex("#f4f4f6").expect("valid hex")
    );
    // prepare_all 也能通过（覆盖值都在对比度门槛内）。
    bundle.prepare_all().expect("all four profiles prepare");
}

#[test]
fn missing_profile_and_unreadable_source_are_distinct_errors() {
    let light_only = ThemeBundle::new(json_source("base", &base_tokens())).with_profile(
        ThemeProfile::Light,
        json_source("light", &color_tokens(&palette_with(&[]))),
    );
    assert_eq!(
        light_only
            .prepare(ThemeProfile::Dark)
            .expect_err("dark is not configured"),
        ThemeError::MissingProfile(ThemeProfile::Dark)
    );
    assert_eq!(
        light_only
            .prepare_all()
            .expect_err("prepare_all needs all profiles"),
        ThemeError::MissingProfile(ThemeProfile::Dark)
    );
    // 错误可读地指出缺的是哪个 profile。
    assert!(
        ThemeError::MissingProfile(ThemeProfile::DarkHigh)
            .to_string()
            .contains("dark-high")
    );

    let unreadable = ThemeBundle::new(ThemeSource::json_file(
        "base",
        "definitely/missing/base.json",
    ))
    .with_profile(
        ThemeProfile::Light,
        json_source("light", &color_tokens(&palette_with(&[]))),
    );
    match unreadable
        .prepare(ThemeProfile::Light)
        .expect_err("missing file must fail")
    {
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

#[test]
fn extra_registered_role_flows_through_prepare_and_manifest() {
    let mut base = base_tokens();
    base.insert("radius.card".to_owned(), json!("10dp"));
    let inventory = RoleInventory::standard()
        .try_with_extra(Role::new(
            "radius.card",
            RoleFamily::Radius,
            RoleKind::Length,
            RoleScope::Shared,
        ))
        .expect("extra role is valid");
    let bundle = ThemeBundle::new(json_source("base", &base))
        .with_profile(
            ThemeProfile::Light,
            json_source("light", &color_tokens(&palette_with(&[]))),
        )
        .with_inventory(inventory);
    assert_eq!(bundle.inventory().len(), 107);
    let theme = bundle
        .prepare(ThemeProfile::Light)
        .expect("extended inventory prepares");
    assert_eq!(
        theme
            .manifest()
            .token("radius.card")
            .expect("radius.card")
            .value(),
        &ManifestValue::Length { dp: 10.0 }
    );
    assert_eq!(theme.manifest().tokens().len(), 107);
    assert_eq!(theme.manifest().pending().len(), 0);
    // 额外登记的非颜色角色不改变对比度矩阵规模。
    assert_eq!(theme.contrast_report().checks().len(), 265);

    // 不登记就直接写进源里：仍然是未登记角色错误。
    let bundle = ThemeBundle::new(json_source("base", &base)).with_profile(
        ThemeProfile::Light,
        json_source("light", &color_tokens(&palette_with(&[]))),
    );
    match bundle
        .prepare(ThemeProfile::Light)
        .expect_err("unregistered role must fail")
    {
        ThemeError::Roles(report) => {
            assert!(report.issues().iter().any(|issue| matches!(
                issue,
                gelv_theme::RoleIssue::UnknownRole { key, family: RoleFamily::Radius, .. } if key == "radius.card"
            )));
        }
        other => panic!("expected a role report, got: {other}"),
    }
}

#[test]
fn prepare_all_fails_without_returning_partial_catalog() {
    // 只让 dark-high 的正文不达标：prepare_all 整体失败并指出是哪个 profile。
    let bundle = bundle_from(|profile| {
        let mut palette = strong_palette();
        if profile == ThemeProfile::DarkHigh {
            palette.insert("color.text.primary", "#bbbbbb");
        }
        color_tokens(&palette)
    });
    let error = bundle
        .prepare_all()
        .expect_err("dark-high must fail contrast");
    match error {
        ThemeError::Contrast(report) => {
            assert_eq!(report.profile(), ThemeProfile::DarkHigh);
            assert!(report.failure_count() > 0);
            assert!(
                report
                    .failures()
                    .all(|check| check.foreground() == "color.text.primary")
            );
        }
        other => panic!("expected a contrast report, got: {other}"),
    }
    // 其它 profile 单独准备仍然成功。
    assert!(bundle.prepare(ThemeProfile::Light).is_ok());
    assert!(bundle.prepare(ThemeProfile::Dark).is_ok());
    assert!(bundle.prepare(ThemeProfile::LightHigh).is_ok());
}

#[test]
fn theme_dir_loader_assembles_base_and_all_four_profiles() {
    // 用 JSON 适配器验证 `themes/` 目录装配：文件名固定为 base.css 与 <profile>.css；
    // CSS 适配器就绪后同一个入口只需换适配器。
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock is after the epoch")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("gelv-theme-dir-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp theme dir");
    std::fs::write(
        dir.join("base.css"),
        common::nest(&base_tokens()).to_string(),
    )
    .expect("write base.css");
    for profile in ThemeProfile::ALL {
        let tokens = color_tokens(&strong_palette());
        std::fs::write(
            dir.join(format!("{}.css", profile.name())),
            common::nest(&tokens).to_string(),
        )
        .expect("write profile css");
    }
    let adapter: std::sync::Arc<dyn gelv_token::KvAdapter> =
        std::sync::Arc::new(gelv_token::JsonAdapter);
    let bundle = ThemeBundle::from_theme_dir(&dir, &adapter);
    assert_eq!(bundle.base().id(), "base");
    for profile in ThemeProfile::ALL {
        let source = bundle
            .profile_source(profile)
            .expect("from_theme_dir configures every profile");
        assert_eq!(source.id(), profile.name());
        assert_eq!(
            source.location(),
            &gelv_token::SourceLocation::file(dir.join(format!("{}.css", profile.name())))
        );
    }
    let catalog = bundle.prepare_all().expect("directory bundle prepares");
    assert_eq!(catalog.iter().count(), 4);
    assert_eq!(
        catalog
            .get(ThemeProfile::Light)
            .expect("light is prepared")
            .snapshot()
            .get(Token::<Color>::new("color.bg.canvas")),
        Color::from_hex("#f4f4f6").expect("valid hex")
    );

    // 缺 profile 文件时错误指出是哪份源。
    std::fs::remove_file(dir.join("light.css")).expect("remove light.css");
    match bundle
        .prepare(ThemeProfile::Light)
        .expect_err("missing profile file must fail")
    {
        ThemeError::Source { source, .. } => assert_eq!(source, "light"),
        other => panic!("expected a source error, got: {other}"),
    }
    std::fs::remove_dir_all(&dir).expect("clean up temp theme dir");
}
#[test]
fn base_only_color_override_still_allows_each_profile_with_its_own_value() {
    // 仅用于确认颜色被 profile 覆盖而非被 base 固定。
    let mut base = base_tokens();
    base.insert("color.text.primary".to_owned(), json!("#ff0000"));
    let full = color_tokens(&strong_palette());
    let bundle = ThemeBundle::new(json_source("base", &base))
        .with_profile(ThemeProfile::Light, json_source("light", &full))
        .with_profile(ThemeProfile::Dark, json_source("dark", &full))
        .with_profile(ThemeProfile::LightHigh, json_source("light-high", &full))
        .with_profile(ThemeProfile::DarkHigh, json_source("dark-high", &full));
    let theme = bundle
        .prepare(ThemeProfile::Light)
        .expect("profile value wins");
    assert_eq!(
        theme
            .snapshot()
            .get(Token::<Color>::new("color.text.primary")),
        Color::from_hex("#000000").expect("valid hex")
    );
    assert_eq!(
        theme
            .manifest()
            .token("color.text.primary")
            .expect("primary")
            .value(),
        &ManifestValue::Color {
            hex: "#000000ff".to_owned()
        }
    );
}

#[test]
fn manifest_golden_snapshot_for_the_light_profile() {
    // 锁定导出 JSON 的完整形态：字段名、顺序、键排序、数值表示与复合值形态。
    let theme = complete_bundle()
        .prepare(ThemeProfile::Light)
        .expect("fixture prepares");
    insta::assert_snapshot!("manifest_light", theme.manifest().to_json_pretty());
}

#[test]
fn a_failing_profile_does_not_affect_siblings_and_errors_are_displayable() {
    let bundle = bundle_with_color_overrides(&[("color.text.primary", "#dddddd")]);
    let error = bundle
        .prepare(ThemeProfile::LightHigh)
        .expect_err("light primary text cannot pass");
    let display = error.to_string();
    assert!(display.contains("对比度检查失败"));
    assert!(display.contains("light-high"));
    assert!(display.contains("color.text.primary"));
    // std::error::Error 链保留报告本身。
    let source = std::error::Error::source(&error).expect("contrast report is the error source");
    assert!(source.to_string().contains("light-high"));
}
