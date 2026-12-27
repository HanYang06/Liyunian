//! M2 独立验收（二）：从设计文档独立抽取度量/排版/字体/抬升值并与真实 CSS、快照、清单核对。
#![allow(clippy::float_cmp)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::doc_markdown)]

mod m2_acceptance_support;

use std::collections::{BTreeMap, BTreeSet};

use gelv_theme::{ManifestValue, ThemeProfile};
use gelv_token::{Duration, Easing, Elevation, FontStack, Length, Number, TextStyle, Token};

use m2_acceptance_support::{
    call_parts, declaration_key, declarations, design_doc, documented_font_stacks, fenced_block,
    key_value_block, named_args, parse_dp, parse_easing, parse_font_stack, parse_ms, parse_number,
    read_file, real_catalog, repo_root, resolve_color, split_top_level, themes_dir,
    typography_roles_from_doc, var_ref,
};

/// 运行时构造的 key 转成 `'static` 字符串（测试进程内泄漏，量很小）。
fn leaked(key: &str) -> &'static str {
    Box::leak(key.to_owned().into_boxed_str())
}

/// theme-metrics / motion / overlays / layout-responsive 中全部标量初值，与 base.css、快照、清单三方一致。
#[test]
fn documented_scalar_metrics_match_base_css_snapshot_and_manifest() {
    let theme_metrics = design_doc("theme-metrics.md");
    let motion = design_doc("motion.md");
    let overlays = design_doc("overlays.md");
    let layout = design_doc("layout-responsive.md");
    let blocks = [
        (
            "space",
            fenced_block(&theme_metrics, "### 5.1 间距 space", "~~~text"),
        ),
        (
            "size",
            fenced_block(&theme_metrics, "### 5.2 控件、图标、命中区 size", "~~~text"),
        ),
        (
            "radius",
            fenced_block(&theme_metrics, "### 5.3 圆角 radius", "~~~text"),
        ),
        (
            "border",
            fenced_block(&theme_metrics, "### 5.4 线宽 border", "~~~text"),
        ),
        (
            "opacity",
            fenced_block(&theme_metrics, "### 5.5 opacity", "~~~text"),
        ),
        ("duration", fenced_block(&motion, "### 2.1 时长", "~~~text")),
        ("easing", fenced_block(&motion, "### 2.2 曲线", "~~~text")),
        (
            "layer",
            fenced_block(&overlays, "### 3.1 层 token", "~~~text"),
        ),
        (
            "layout",
            fenced_block(&layout, "### 10.1 尺寸类", "~~~text"),
        ),
    ];
    let mut documented = BTreeMap::new();
    for (category, block) in blocks {
        for (key, value) in key_value_block(block) {
            assert!(
                documented
                    .insert(key.clone(), (category, value.clone()))
                    .is_none(),
                "duplicate documented scalar {key}"
            );
        }
    }
    assert_eq!(
        documented.len(),
        50,
        "expected 50 documented scalar metrics"
    );

    let base_decls = declarations(&read_file(themes_dir().join("base.css")));
    let base_scalar_keys: BTreeSet<String> = base_decls
        .keys()
        .map(|name| declaration_key(name))
        .filter(|key| {
            !key.starts_with("font.") && !key.starts_with("type.") && !key.starts_with("elevation.")
        })
        .collect();
    let documented_keys: BTreeSet<String> = documented.keys().cloned().collect();
    assert_eq!(
        base_scalar_keys, documented_keys,
        "base.css scalars vs docs"
    );
    assert_eq!(base_scalar_keys.len(), 50);

    let catalog = real_catalog();
    let light = catalog.get(ThemeProfile::Light).expect("light");
    for (key, (category, doc_value)) in &documented {
        let name = key.replace('.', "-");
        let css_value = base_decls
            .get(&name)
            .unwrap_or_else(|| panic!("{key} must be declared in base.css"));
        match *category {
            "duration" => {
                let expected = parse_ms(doc_value);
                assert_eq!(parse_ms(css_value), expected, "{key}: base.css vs docs");
                let typed = light.snapshot().get(Token::<Duration>::new(leaked(key)));
                assert_eq!(typed.ms(), expected, "{key}: snapshot vs docs");
                match light.manifest().token(key).expect("manifest").value() {
                    ManifestValue::Duration { ms } => {
                        assert_eq!(*ms, expected, "{key}: manifest vs docs");
                    }
                    other => panic!("{key}: expected duration, got {other:?}"),
                }
            }
            "easing" => {
                let expected = parse_easing(doc_value);
                assert_eq!(parse_easing(css_value), expected, "{key}: base.css vs docs");
                let typed = light.snapshot().get(Token::<Easing>::new(leaked(key)));
                assert_eq!(
                    [typed.x1(), typed.y1(), typed.x2(), typed.y2()],
                    expected,
                    "{key}: snapshot vs docs"
                );
                match light.manifest().token(key).expect("manifest").value() {
                    ManifestValue::Easing { cubic_bezier } => {
                        assert_eq!(*cubic_bezier, expected, "{key}: manifest vs docs");
                    }
                    other => panic!("{key}: expected easing, got {other:?}"),
                }
            }
            "opacity" | "layer" => {
                let expected = parse_number(doc_value);
                assert_eq!(parse_number(css_value), expected, "{key}: base.css vs docs");
                let typed = light.snapshot().get(Token::<Number>::new(leaked(key)));
                assert_eq!(typed.get(), expected, "{key}: snapshot vs docs");
                match light.manifest().token(key).expect("manifest").value() {
                    ManifestValue::Number { value } => {
                        assert_eq!(*value, expected, "{key}: manifest vs docs");
                    }
                    other => panic!("{key}: expected number, got {other:?}"),
                }
            }
            "space" | "size" | "radius" | "border" | "layout" => {
                let expected = parse_dp(doc_value);
                assert_eq!(parse_dp(css_value), expected, "{key}: base.css vs docs");
                let typed = light.snapshot().get(Token::<Length>::new(leaked(key)));
                assert_eq!(typed.dp(), expected, "{key}: snapshot vs docs");
                match light.manifest().token(key).expect("manifest").value() {
                    ManifestValue::Length { dp } => {
                        assert_eq!(*dp, expected, "{key}: manifest vs docs");
                    }
                    other => panic!("{key}: expected length, got {other:?}"),
                }
            }
            other => panic!("unexpected category {other}"),
        }
    }
    // 文件里写的是文档的初值而不是某个被悄悄改过的数：抽几个最容易看漏的。
    assert_eq!(documented["space.0"].1, "0dp");
    assert_eq!(documented["radius.full"].1, "999dp");
    assert_eq!(documented["border.3"].1, "3dp");
    assert_eq!(documented["layer.toast"].1, "300");
    assert_eq!(documented["layout.breakpoint.expanded"].1, "1024dp");
    assert_eq!(documented["motion.duration.deliberate"].1, "320ms");
}

/// typography.md §3 的七个排版角色初值：base.css 的 text-style、快照与清单三方一致。
#[test]
fn documented_typography_roles_match_base_css_snapshot_and_manifest() {
    let base_decls = declarations(&read_file(themes_dir().join("base.css")));
    let doc_roles = typography_roles_from_doc();
    let catalog = real_catalog();
    let light = catalog.get(ThemeProfile::Light).expect("light");
    let manifest_families = |key: &str| -> Vec<String> {
        match light
            .manifest()
            .token(key)
            .unwrap_or_else(|| panic!("{key} not exported"))
            .value()
        {
            ManifestValue::FontStack { families } => families.clone(),
            other => panic!("{key}: expected font-stack, got {other:?}"),
        }
    };
    let ui_families = manifest_families("font.ui");
    let mono_families = manifest_families("font.mono");
    assert!(!ui_families.is_empty() && !mono_families.is_empty());

    // base.css 里的 type.* 集合与文档列出的七个角色完全相同。
    let type_keys: BTreeSet<String> = base_decls
        .keys()
        .filter(|name| name.starts_with("type-"))
        .map(|name| declaration_key(name))
        .collect();
    let doc_keys: BTreeSet<String> = doc_roles.iter().map(|(key, ..)| key.clone()).collect();
    assert_eq!(type_keys, doc_keys);
    assert_eq!(type_keys.len(), 7);

    for (key, font_size, line_height, font_weight, mono) in &doc_roles {
        let name = key.replace('.', "-");
        let raw = base_decls
            .get(&name)
            .unwrap_or_else(|| panic!("{key} must be declared in base.css"));
        let (call, inner) = call_parts(raw);
        assert_eq!(call, "text-style", "{key}");
        let fields = named_args(inner);
        let field_names: BTreeSet<&str> = fields.keys().map(String::as_str).collect();
        assert_eq!(
            field_names,
            BTreeSet::from([
                "font_family",
                "font_size",
                "font_weight",
                "line_height",
                "tracking"
            ]),
            "{key}: text-style must have exactly the five documented fields"
        );
        let expected_font_role = if *mono { "font.mono" } else { "font.ui" };
        assert_eq!(
            var_ref(fields.get("font_family").expect("font_family")),
            expected_font_role,
            "{key}"
        );
        assert_eq!(
            parse_dp(fields.get("font_size").expect("font_size")),
            *font_size,
            "{key}"
        );
        assert_eq!(
            parse_dp(fields.get("line_height").expect("line_height")),
            *line_height,
            "{key}"
        );
        assert_eq!(
            parse_number(fields.get("font_weight").expect("font_weight")),
            f64::from(*font_weight),
            "{key}"
        );
        assert_eq!(
            parse_dp(fields.get("tracking").expect("tracking")),
            0.0,
            "{key}"
        );

        let expected_families = if *mono { &mono_families } else { &ui_families };
        for profile in ThemeProfile::ALL {
            let theme = catalog.get(profile).expect("profile");
            let style = theme.snapshot().get(Token::<TextStyle>::new(leaked(key)));
            assert_eq!(style.font_size.dp(), *font_size, "{profile} {key}");
            assert_eq!(style.line_height.dp(), *line_height, "{profile} {key}");
            assert_eq!(style.font_weight.value(), *font_weight, "{profile} {key}");
            assert_eq!(style.tracking.dp(), 0.0, "{profile} {key}");
            let families: Vec<String> = style
                .font_family
                .families()
                .iter()
                .map(|family| family.name().to_owned())
                .collect();
            assert_eq!(&families, expected_families, "{profile} {key}");
            match theme
                .manifest()
                .token(key)
                .unwrap_or_else(|| panic!("{profile} {key} not exported"))
                .value()
            {
                ManifestValue::TextStyle {
                    font_family,
                    font_size: manifest_size,
                    font_weight: manifest_weight,
                    line_height: manifest_line_height,
                    tracking,
                } => {
                    assert_eq!(font_family, expected_families, "{profile} {key}");
                    assert_eq!(*manifest_size, *font_size, "{profile} {key}");
                    assert_eq!(*manifest_line_height, *line_height, "{profile} {key}");
                    assert_eq!(*manifest_weight, *font_weight, "{profile} {key}");
                    assert_eq!(*tracking, 0.0, "{profile} {key}");
                }
                other => panic!("{profile} {key}: expected text-style, got {other:?}"),
            }
        }
    }
    // 初值抽查：heading 22/32/600、body 14/22/400、code 13/20/400。
    let row = |key: &str| -> &(String, f64, f64, u16, bool) {
        doc_roles
            .iter()
            .find(|(candidate, ..)| candidate == key)
            .unwrap_or_else(|| panic!("{key} missing"))
    };
    assert_eq!(
        (
            row("type.heading").1,
            row("type.heading").2,
            row("type.heading").3
        ),
        (22.0, 32.0, 600)
    );
    assert_eq!(
        (row("type.body").1, row("type.body").2, row("type.body").3),
        (14.0, 22.0, 400)
    );
    assert_eq!(
        (row("type.code").1, row("type.code").2, row("type.code").3),
        (13.0, 20.0, 400)
    );
    assert!(row("type.code").4);
    assert!(!row("type.body").4);
}

/// 真实 base.css 的四级 elevation 配方：独立解析的阴影层/surface/border 与快照、清单、四个 profile 一致。
#[test]
fn elevation_recipes_match_base_css_snapshot_and_manifest() {
    let base_decls = declarations(&read_file(themes_dir().join("base.css")));
    let catalog = real_catalog();
    let expectations: [(&str, &str, Option<&str>, usize); 4] = [
        ("elevation.flat", "color.bg.canvas", None, 0),
        (
            "elevation.raised",
            "color.bg.raised",
            Some("color.border.subtle"),
            2,
        ),
        (
            "elevation.overlay",
            "color.bg.overlay",
            Some("color.border.subtle"),
            2,
        ),
        (
            "elevation.modal",
            "color.bg.modal",
            Some("color.border.subtle"),
            2,
        ),
    ];
    let mut geometries: BTreeMap<String, Vec<[f64; 4]>> = BTreeMap::new();
    for (key, expected_surface, expected_border, expected_layers) in expectations {
        let name = key.replace('.', "-");
        let raw = base_decls
            .get(&name)
            .unwrap_or_else(|| panic!("{key} must be declared in base.css"));
        let (call, inner) = call_parts(raw);
        assert_eq!(call, "elevation", "{key}");
        let fields = named_args(inner);
        let field_names: BTreeSet<&str> = fields.keys().map(String::as_str).collect();
        let mut expected_field_names = BTreeSet::from(["shadow", "surface"]);
        if expected_border.is_some() {
            expected_field_names.insert("border");
        }
        assert_eq!(field_names, expected_field_names, "{key}: elevation fields");
        assert_eq!(
            var_ref(fields.get("surface").expect("surface")),
            expected_surface,
            "{key}: surface pairing"
        );
        match (expected_border, fields.get("border")) {
            (Some(role), Some(value)) => assert_eq!(var_ref(value), role, "{key}: border pairing"),
            (None, None) => {}
            other => panic!("{key}: unexpected border state {other:?}"),
        }
        let shadow_text = fields.get("shadow").expect("shadow");
        let list = shadow_text
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
            .unwrap_or_else(|| panic!("{key}: shadow must be a bracket list: {shadow_text}"));
        let raw_layers = split_top_level(list, ',');
        assert_eq!(raw_layers.len(), expected_layers, "{key}: layer count");
        let mut geometry = Vec::new();
        for (index, layer_text) in raw_layers.iter().enumerate() {
            let (layer_call, layer_inner) = call_parts(layer_text);
            assert_eq!(layer_call, "shadow-layer", "{key}[{index}]");
            let layer_fields = named_args(layer_inner);
            let layer_names: BTreeSet<&str> = layer_fields.keys().map(String::as_str).collect();
            assert_eq!(
                layer_names,
                BTreeSet::from(["offset_x", "offset_y", "blur", "spread", "color"]),
                "{key}[{index}]: shadow-layer fields"
            );
            let offset_x = parse_dp(layer_fields.get("offset_x").expect("offset_x"));
            let offset_y = parse_dp(layer_fields.get("offset_y").expect("offset_y"));
            let blur = parse_dp(layer_fields.get("blur").expect("blur"));
            let spread = parse_dp(layer_fields.get("spread").expect("spread"));
            assert!(blur >= 0.0, "{key}[{index}]: blur must be non-negative");
            let expected_color_role = if index == 0 {
                "color.shadow.contact"
            } else {
                "color.shadow.ambient"
            };
            assert_eq!(
                var_ref(layer_fields.get("color").expect("color")),
                expected_color_role,
                "{key}[{index}]: color role"
            );
            geometry.push([offset_x, offset_y, blur, spread]);
            // 每个 profile 的快照与清单都要对得上这一层的独立解析值与颜色。
            for profile in ThemeProfile::ALL {
                let theme = catalog.get(profile).expect("profile");
                let decls = declarations(&read_file(
                    themes_dir().join(format!("{}.css", profile.name())),
                ));
                let expected_color = resolve_color(&decls, expected_color_role);
                let elevation = theme.snapshot().get(Token::<Elevation>::new(leaked(key)));
                assert_eq!(elevation.shadow.len(), expected_layers, "{profile} {key}");
                let layer = &elevation.shadow[index];
                assert_eq!(
                    layer.offset_x.dp(),
                    offset_x,
                    "{profile} {key}[{index}].offset_x"
                );
                assert_eq!(
                    layer.offset_y.dp(),
                    offset_y,
                    "{profile} {key}[{index}].offset_y"
                );
                assert_eq!(layer.blur.dp(), blur, "{profile} {key}[{index}].blur");
                assert_eq!(layer.spread.dp(), spread, "{profile} {key}[{index}].spread");
                assert_eq!(
                    layer.color,
                    {
                        // 用独立解析出的分量构造 Gelv Color 不方便；直接比对分量。
                        let snapshot_color = layer.color;
                        assert!(
                            (snapshot_color.r() - expected_color.r).abs() < 1e-12,
                            "{profile} {key}[{index}].color.r"
                        );
                        assert!(
                            (snapshot_color.g() - expected_color.g).abs() < 1e-12,
                            "{profile} {key}[{index}].color.g"
                        );
                        assert!(
                            (snapshot_color.b() - expected_color.b).abs() < 1e-12,
                            "{profile} {key}[{index}].color.b"
                        );
                        assert!(
                            (snapshot_color.a() - expected_color.a).abs() < 1e-12,
                            "{profile} {key}[{index}].color.a"
                        );
                        snapshot_color
                    },
                    "{profile} {key}[{index}].color"
                );
                match theme
                    .manifest()
                    .token(key)
                    .unwrap_or_else(|| panic!("{profile} {key} not exported"))
                    .value()
                {
                    ManifestValue::Elevation {
                        shadow,
                        surface,
                        border,
                    } => {
                        assert_eq!(shadow.len(), expected_layers, "{profile} {key}");
                        let manifest_layer = &shadow[index];
                        assert_eq!(
                            manifest_layer.offset_x, offset_x,
                            "{profile} {key}[{index}]"
                        );
                        assert_eq!(
                            manifest_layer.offset_y, offset_y,
                            "{profile} {key}[{index}]"
                        );
                        assert_eq!(manifest_layer.blur, blur, "{profile} {key}[{index}]");
                        assert_eq!(manifest_layer.spread, spread, "{profile} {key}[{index}]");
                        assert_eq!(
                            manifest_layer.color,
                            expected_color.to_hex(),
                            "{profile} {key}[{index}]"
                        );
                        let expected_surface_color = resolve_color(&decls, expected_surface);
                        assert_eq!(
                            surface,
                            &expected_surface_color.to_hex(),
                            "{profile} {key}.surface"
                        );
                        match expected_border {
                            Some(role) => {
                                let expected_border_color = resolve_color(&decls, role);
                                assert_eq!(
                                    border.as_deref(),
                                    Some(expected_border_color.to_hex().as_str()),
                                    "{profile} {key}.border"
                                );
                            }
                            None => assert_eq!(border, &None, "{profile} {key}.border"),
                        }
                    }
                    other => panic!("{profile} {key}: expected elevation, got {other:?}"),
                }
            }
        }
        // 快照层的 surface/border 颜色与 profile 颜色一致（单独于逐层循环再核一次）。
        for profile in ThemeProfile::ALL {
            let theme = catalog.get(profile).expect("profile");
            let decls = declarations(&read_file(
                themes_dir().join(format!("{}.css", profile.name())),
            ));
            let elevation = theme.snapshot().get(Token::<Elevation>::new(leaked(key)));
            let expected_surface = resolve_color(&decls, expected_surface);
            assert!(
                (elevation.surface.r() - expected_surface.r).abs() < 1e-12,
                "{profile} {key}.surface.r"
            );
            assert!(
                (elevation.surface.g() - expected_surface.g).abs() < 1e-12,
                "{profile} {key}.surface.g"
            );
            assert!(
                (elevation.surface.b() - expected_surface.b).abs() < 1e-12,
                "{profile} {key}.surface.b"
            );
            assert!(
                (elevation.surface.a() - expected_surface.a).abs() < 1e-12,
                "{profile} {key}.surface.a"
            );
            match expected_border {
                Some(role) => {
                    let expected_border = resolve_color(&decls, role);
                    let border = elevation
                        .border
                        .unwrap_or_else(|| panic!("{profile} {key}: border must exist"));
                    assert!(
                        (border.r() - expected_border.r).abs() < 1e-12,
                        "{profile} {key}.border.r"
                    );
                    assert!(
                        (border.g() - expected_border.g).abs() < 1e-12,
                        "{profile} {key}.border.g"
                    );
                    assert!(
                        (border.b() - expected_border.b).abs() < 1e-12,
                        "{profile} {key}.border.b"
                    );
                    assert!(
                        (border.a() - expected_border.a).abs() < 1e-12,
                        "{profile} {key}.border.a"
                    );
                }
                None => assert!(
                    elevation.border.is_none(),
                    "{profile} {key}: flat has no border"
                ),
            }
        }
        geometries.insert(key.to_owned(), geometry);
    }
    // 四个等级的几何关系（base.css 注释声明，并由独立解析确认）：raised 两层、overlay=2×raised、modal=4×raised。
    assert_eq!(
        geometries["elevation.raised"],
        vec![[0.0, 1.0, 2.0, 0.0], [0.0, 4.0, 12.0, -2.0]]
    );
    assert_eq!(
        geometries["elevation.overlay"],
        vec![[0.0, 2.0, 4.0, 0.0], [0.0, 8.0, 24.0, -4.0]]
    );
    assert_eq!(
        geometries["elevation.modal"],
        vec![[0.0, 4.0, 8.0, 0.0], [0.0, 16.0, 48.0, -8.0]]
    );
    assert_eq!(geometries["elevation.flat"].len(), 0);
    for layer in [0_usize, 1] {
        let raised = geometries["elevation.raised"][layer];
        let overlay = geometries["elevation.overlay"][layer];
        let modal = geometries["elevation.modal"][layer];
        for position in [1_usize, 2] {
            assert_eq!(
                overlay[position],
                raised[position] * 2.0,
                "overlay=2x raised layer {layer}"
            );
            assert_eq!(
                modal[position],
                raised[position] * 4.0,
                "modal=4x raised layer {layer}"
            );
        }
        // 偏移只在垂直方向，spread 接触层为 0、环境层按比例收缩。
        assert_eq!(raised[0], 0.0);
        assert_eq!(overlay[0], 0.0);
        assert_eq!(modal[0], 0.0);
        if layer == 0 {
            assert_eq!(raised[3], 0.0);
        } else {
            assert_eq!(overlay[3], raised[3] * 2.0);
            assert_eq!(modal[3], raised[3] * 4.0);
            assert!(raised[3] < 0.0);
        }
    }
}

/// 字体回退链与 emoji 资产切换记录 §5 / 字体资产：顺序、打包字体存在性、许可证文本与权重文件。
#[test]
fn font_stacks_match_asset_switch_note_and_asset_licenses() {
    let base_decls = declarations(&read_file(themes_dir().join("base.css")));
    let documented = documented_font_stacks();
    let catalog = real_catalog();
    let light = catalog.get(ThemeProfile::Light).expect("light");
    for (key, expected) in &documented {
        let name = key.replace('.', "-");
        let css_value = base_decls
            .get(&name)
            .unwrap_or_else(|| panic!("{key} must be declared in base.css"));
        let css_stack = parse_font_stack(css_value);
        assert_eq!(
            &css_stack, expected,
            "{key}: base.css vs emoji asset switch note"
        );
        let manifest_stack = match light
            .manifest()
            .token(key)
            .unwrap_or_else(|| panic!("{key} not exported"))
            .value()
        {
            ManifestValue::FontStack { families } => families.clone(),
            other => panic!("{key}: expected font-stack, got {other:?}"),
        };
        assert_eq!(
            &manifest_stack, expected,
            "{key}: manifest vs emoji asset switch note"
        );
        let snapshot = light.snapshot().get(Token::<FontStack>::new(leaked(key)));
        let snapshot_names: Vec<String> = snapshot
            .families()
            .iter()
            .map(|family| family.name().to_owned())
            .collect();
        assert_eq!(
            &snapshot_names, expected,
            "{key}: snapshot vs emoji asset switch note"
        );
        let unique: BTreeSet<&String> = expected.iter().collect();
        assert_eq!(
            unique.len(),
            expected.len(),
            "{key}: duplicate family names"
        );
        assert_ne!(expected.len(), 0);
        for family in expected {
            assert!(
                !family.trim().is_empty()
                    && !family.contains('/')
                    && !family.contains(".ttf")
                    && !family.contains("SemiBold")
                    && !family.contains("Medium"),
                "{key}: `{family}` must be a family name, not a path/file/weight suffix"
            );
        }
    }
    let ui = &documented["font.ui"];
    let mono = &documented["font.mono"];
    let emoji = &documented["font.emoji"];
    assert_eq!((ui.len(), mono.len(), emoji.len()), (10, 11, 9));
    let ui_prefix: Vec<&str> = ui[..5].iter().map(String::as_str).collect();
    assert_eq!(
        ui_prefix,
        vec![
            "Inter",
            "Noto Sans SC",
            "Noto Sans Math",
            "Noto Sans Symbols 2",
            "Noto Emoji",
        ]
    );
    let mono_prefix: Vec<&str> = mono[..5].iter().map(String::as_str).collect();
    assert_eq!(
        mono_prefix,
        vec![
            "JetBrains Mono",
            "Noto Sans SC",
            "Noto Sans Math",
            "Noto Sans Symbols 2",
            "Noto Emoji",
        ]
    );
    let emoji_prefix: Vec<&str> = emoji[..5].iter().map(String::as_str).collect();
    assert_eq!(
        emoji_prefix,
        vec![
            "Twemoji Mozilla",
            "Noto Emoji",
            "Noto Sans Symbols 2",
            "Noto Sans Math",
            "Noto Sans SC",
        ]
    );
    assert_eq!(ui.last().map(String::as_str), Some("sans-serif"));
    assert_eq!(mono.last().map(String::as_str), Some("monospace"));
    assert_eq!(emoji.last().map(String::as_str), Some("sans-serif"));

    // 打包字体在前，系统缺字回退只出现在打包字体之后。
    let bundled_order = [
        "Inter",
        "Noto Sans SC",
        "Noto Sans Math",
        "Noto Sans Symbols 2",
        "Twemoji Mozilla",
        "Noto Emoji",
        "JetBrains Mono",
    ];
    let system_fallbacks = [
        "Segoe UI Symbol",
        "Segoe UI Emoji",
        "Microsoft YaHei UI",
        "SimSun-ExtB",
        "Consolas",
    ];
    for stack in [ui, mono, emoji] {
        let first_system = stack
            .iter()
            .position(|family| system_fallbacks.contains(&family.as_str()));
        let last_bundled = stack
            .iter()
            .rposition(|family| bundled_order.contains(&family.as_str()));
        if let (Some(system), Some(bundled)) = (first_system, last_bundled) {
            assert!(
                system > bundled,
                "system fallback must come after every bundled family: {stack:?}"
            );
        }
        assert!(
            first_system.is_some(),
            "each stack keeps a documented system fallback"
        );
    }

    // 字体资产：每个打包族都有字体文件与许可证文本（OFL 1.1，或 Twemoji 的 Apache-2.0 + CC-BY-4.0）；
    // 系统回退族没有被打包成资产。
    let assets = repo_root().join("assets").join("fonts");
    let asset_map = [
        ("Inter", "inter", 3_usize),
        ("Noto Sans SC", "noto-sans-sc", 3),
        ("Noto Sans Math", "noto-sans-math", 1),
        ("Noto Sans Symbols 2", "noto-sans-symbols-2", 1),
        ("Twemoji Mozilla", "twemoji-mozilla", 1),
        ("Noto Emoji", "noto-emoji", 1),
        ("JetBrains Mono", "jetbrains-mono", 3),
    ];
    let mut mapped_dirs = BTreeSet::new();
    let mut total_font_files = 0_usize;
    for (family, dir_name, expected_ttf) in asset_map {
        assert!(bundled_order.contains(&family));
        mapped_dirs.insert(dir_name);
        let dir = assets.join(dir_name);
        assert!(
            dir.is_dir(),
            "missing asset dir {} for {family}",
            dir.display()
        );
        let mut ttf_files = Vec::new();
        let mut text_files: BTreeMap<String, String> = BTreeMap::new();
        for entry in std::fs::read_dir(&dir).expect("asset dir readable") {
            let path = entry.expect("dir entry").path();
            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_owned();
            let extension = path.extension().and_then(|value| value.to_str());
            if extension == Some("ttf") {
                let metadata = std::fs::metadata(&path).expect("font metadata");
                assert!(
                    metadata.len() > 100_000,
                    "{family}: {} looks too small",
                    path.display()
                );
                let bytes = std::fs::read(&path).expect("font bytes");
                let magic = &bytes[..4.min(bytes.len())];
                assert!(
                    magic == [0x00, 0x01, 0x00, 0x00]
                        || magic == b"OTTO"
                        || magic == b"true"
                        || magic == b"ttcf",
                    "{family}: {} does not start with a recognized sfnt magic",
                    path.display()
                );
                ttf_files.push(file_name);
                total_font_files += 1;
            } else if matches!(extension, Some("txt" | "md")) {
                text_files.insert(file_name, read_file(&path));
            }
        }
        assert_eq!(
            ttf_files.len(),
            expected_ttf,
            "{family}: expected {expected_ttf} TTF files, got {ttf_files:?}"
        );
        if family == "Twemoji Mozilla" {
            // Twemoji Mozilla 不是 OFL 字体：构建代码 Apache-2.0、图形 CC-BY 4.0，必须随附署名与两份完整许可。
            let license = text_files
                .get("LICENSE.md")
                .unwrap_or_else(|| panic!("{family}: missing LICENSE.md in {}", dir.display()));
            assert!(
                license.contains("Apache License, Version 2.0"),
                "{family}: LICENSE.md must carry the Apache-2.0 code notice"
            );
            assert!(
                license.contains("CC-BY-4.0") && license.contains("Attribution 4.0 International"),
                "{family}: LICENSE.md must carry the CC-BY-4.0 visual design notice"
            );
            let apache = text_files
                .get("Apache-2.0.txt")
                .unwrap_or_else(|| panic!("{family}: missing full Apache-2.0.txt text"));
            assert!(
                apache.contains("Apache License") && apache.contains("Version 2.0, January 2004"),
                "{family}: Apache-2.0.txt must carry the full Apache License 2.0 text"
            );
            let cc_by = text_files
                .get("CC-BY-4.0.txt")
                .unwrap_or_else(|| panic!("{family}: missing full CC-BY-4.0.txt text"));
            assert!(
                cc_by.contains("Attribution 4.0 International")
                    && cc_by.contains("Creative Commons"),
                "{family}: CC-BY-4.0.txt must carry the full CC BY 4.0 legal code"
            );
            let attribution = text_files
                .get("ATTRIBUTION.md")
                .unwrap_or_else(|| panic!("{family}: missing ATTRIBUTION.md"));
            assert!(
                attribution.contains("Twemoji")
                    && attribution.contains("CC BY 4.0")
                    && attribution.contains("Apache License"),
                "{family}: ATTRIBUTION.md must name Twemoji, CC BY 4.0 and Apache-2.0"
            );
            assert!(
                !text_files.contains_key("OFL.txt") && !text_files.contains_key("LICENSE.txt"),
                "{family}: Twemoji Mozilla is not OFL-licensed"
            );
        } else {
            let mut license_ok = false;
            for (file_name, text) in &text_files {
                if file_name == "LICENSE.txt" || file_name == "OFL.txt" {
                    let lower = text.to_ascii_lowercase();
                    assert!(
                        lower.contains("open font license") && lower.contains("1.1"),
                        "{family}: {file_name} must carry the OFL 1.1 license text"
                    );
                    license_ok = true;
                }
            }
            assert!(
                license_ok,
                "{family}: missing OFL license file in {}",
                dir.display()
            );
        }
    }
    assert!(
        !assets.join("noto-color-emoji").exists(),
        "Noto Color Emoji (CBDT/CBLC) must not ship: GPUI 0.3.0 cannot rasterize it"
    );
    assert_eq!(
        total_font_files, 13,
        "expected 13 bundled TTF files in total"
    );
    let actual_dirs: BTreeSet<String> = std::fs::read_dir(&assets)
        .expect("assets/fonts readable")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| assets.join(name).is_dir())
        .collect();
    let expected_dirs: BTreeSet<String> =
        mapped_dirs.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        actual_dirs, expected_dirs,
        "asset family directories must match the seven bundled families"
    );
    for system in system_fallbacks {
        assert!(
            !bundled_order.contains(&system),
            "{system} is a system fallback, not a bundled family"
        );
    }
    // 排版角色需要的 400/500/600 字重文件：UI 拉丁/中文与 Mono 各三档。
    for (dir_name, files) in [
        (
            "inter",
            [
                "Inter-Regular.ttf",
                "Inter-Medium.ttf",
                "Inter-SemiBold.ttf",
            ],
        ),
        (
            "noto-sans-sc",
            [
                "NotoSansSC-Regular.ttf",
                "NotoSansSC-Medium.ttf",
                "NotoSansSC-SemiBold.ttf",
            ],
        ),
        (
            "jetbrains-mono",
            [
                "JetBrainsMono-Regular.ttf",
                "JetBrainsMono-Medium.ttf",
                "JetBrainsMono-SemiBold.ttf",
            ],
        ),
    ] {
        for file in files {
            assert!(
                assets.join(dir_name).join(file).is_file(),
                "missing weight file {dir_name}/{file}"
            );
        }
    }
}
