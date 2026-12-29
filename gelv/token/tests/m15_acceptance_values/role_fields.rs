//! `m15_acceptance_values` 的 `role_fields` 部分（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// §3.6 / §9.11 / §9.12：活动栈自环的错误消息必须给出完整环链，至少以重复 key 结尾、不止一个 key。
/// 当前实现只打印被命中的单个 key（如 `reference cycle: shadows`），这是已上报的缺口。
#[test]
fn cycle_messages_list_a_closed_key_chain() {
    let cases: &[(&str, &str, &str)] = &[
        (
            ":root { --color-bg-raised: #FFFFFF; --elevation-raised: elevation(shadow: [var(--elevation-raised)], surface: var(--color-bg-raised)); }",
            "shadow[0]",
            "elevation.raised",
        ),
        (
            ":root { --color-bg-raised: #FFFFFF; --shadows: [var(--shadows)]; --elevation-raised: elevation(shadow: var(--shadows), surface: var(--color-bg-raised)); }",
            "shadow[0]",
            "shadows",
        ),
        (
            ":root { --color-bg-raised: #FFFFFF; --shadows: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--shadows))]; --elevation-raised: elevation(shadow: var(--shadows), surface: var(--color-bg-raised)); }",
            "shadow[0].color",
            "shadows",
        ),
        (
            ":root { --color-bg-raised: #FFFFFF; --sl: shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--sl)); --elevation-raised: elevation(shadow: [var(--sl)], surface: var(--color-bg-raised)); }",
            "shadow[0].color",
            "sl",
        ),
    ];
    for (source_text, expected_path, repeated_key) in cases {
        let error = TokenStore::new()
            .mount(css(source_text))
            .require(RAISED)
            .prepare()
            .unwrap_err();
        assert_eq!(error.stage(), Stage::Merge, "{source_text}");
        assert_eq!(error.key(), Some("elevation.raised"), "{source_text}");
        assert_eq!(error.field_path(), Some(*expected_path), "{source_text}");
        let chain = error
            .message()
            .split("reference cycle: ")
            .nth(1)
            .unwrap_or_else(|| panic!("missing cycle chain: {}", error.message()));
        let keys: Vec<&str> = chain.split(" -> ").map(str::trim).collect();
        assert!(
            keys.len() >= 2,
            "{source_text}: cycle chain must list more than one key, got `{chain}`"
        );
        assert_eq!(
            keys.first().copied(),
            keys.last().copied(),
            "{source_text}: cycle chain must close the loop, got `{chain}`"
        );
        assert_eq!(
            keys.first().copied(),
            Some(*repeated_key),
            "{source_text}: cycle chain `{chain}`"
        );
    }
}

/// §9.11：引用目标缺失、目标 key 非法都在合并阶段报告，带根 key 与字段路径。
#[test]
fn missing_or_invalid_reference_targets_are_merge_errors() {
    // 顶层直接引用缺失目标。
    let source = ":root { --a: var(--missing); }";
    let error = TokenStore::new()
        .mount(css(source))
        .require(Token::<Length>::new("a"))
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Merge,
        "a",
        None,
        "Length",
        "reference \"missing\"",
    );
    assert!(
        error
            .message()
            .contains("reference target `missing` is missing (reached from `a`)"),
        "{}",
        error.message()
    );
    assert_eq!(error.source(), Some("css"));
    assert_eq!(
        error.location().map(str::to_owned),
        Some(position_of(source, "--a"))
    );

    // 顶层引用目标 key 语法非法（JSON 才能写出）。
    let error = TokenStore::new()
        .mount(json(r##"{"a":{"$ref":"Bad.Key"}}"##))
        .require(Token::<Length>::new("a"))
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Merge,
        "a",
        None,
        "Length",
        "reference \"Bad.Key\"",
    );
    assert!(
        error
            .message()
            .contains("reference target `Bad.Key` is not a valid token key")
    );
    assert_eq!(error.source(), Some("json"));
    assert_eq!(error.location(), None);

    // 顶层引用目标缺失（TOML）。
    let error = TokenStore::new()
        .mount(toml("a = { \"$ref\" = \"missing\" }\n"))
        .require(Token::<Length>::new("a"))
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Merge,
        "a",
        None,
        "Length",
        "reference \"missing\"",
    );
    assert_eq!(error.source(), Some("toml"));
    assert_eq!(error.location(), None);

    // 跨源顶层别名链断在最后一条存在条目（overlay 的 --b）。
    let base = ":root { --a: var(--b); }";
    let overlay = ":root { --b: var(--color-missing); }";
    let error = TokenStore::new()
        .mount(css(base))
        .mount(SourceToken::css_inline("overlay", "overlay", overlay))
        .require(Token::<Color>::new("a"))
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Merge,
        "a",
        None,
        "Color",
        "reference \"color.missing\"",
    );
    assert_eq!(error.source(), Some("overlay"));
    assert_eq!(
        error.location().map(str::to_owned),
        Some(position_of(overlay, "--b"))
    );
    assert!(
        error
            .message()
            .contains("reference target `color.missing` is missing"),
        "{}",
        error.message()
    );

    // 字段里的直接引用目标缺失（CSS）：路径 surface，根是 elevation.raised。
    let source =
        ":root { --elevation-raised: elevation(shadow: [], surface: var(--color-missing)); }";
    let error = TokenStore::new()
        .mount(css(source))
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Merge,
        "elevation.raised",
        Some("surface"),
        "Elevation",
        "elevation with 2 field(s)",
    );
    assert_eq!(error.source(), Some("css"));
    assert_eq!(
        error.location().map(str::to_owned),
        Some(position_of(source, "--elevation-raised"))
    );
    assert!(
        error
            .message()
            .contains("reference target `color.missing` is missing"),
        "{}",
        error.message()
    );

    // 字段里的别名链断在目标：color.alias -> color.missing。
    let alias_source = ":root { --elevation-raised: elevation(shadow: [], surface: var(--color-alias)); --color-alias: var(--color-missing); }";
    let error = TokenStore::new()
        .mount(css(alias_source))
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Merge);
    assert_eq!(error.key(), Some("elevation.raised"));
    assert_eq!(error.field_path(), Some("surface"));
    assert_eq!(error.expected_type(), Some("Elevation"));
    assert!(
        error
            .message()
            .contains("reference target `color.missing` is missing"),
        "{}",
        error.message()
    );

    // 列表项引用缺失目标（JSON）。
    let list_missing = r##"{"color":{"bg":{"raised":"#FFFFFF"}},"elevation":{"raised":{"$type":"elevation","shadow":[{"$ref":"missing.sl"}],"surface":{"$ref":"color.bg.raised"}}}}"##;
    let error = TokenStore::new()
        .mount(json(list_missing))
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Merge,
        "elevation.raised",
        Some("shadow[0]"),
        "Elevation",
        "elevation with 2 field(s)",
    );
    assert!(
        error
            .message()
            .contains("reference target `missing.sl` is missing"),
        "{}",
        error.message()
    );

    // 列表项引用目标 key 非法（JSON）。
    let list_invalid = r##"{"color":{"bg":{"raised":"#FFFFFF"}},"elevation":{"raised":{"$type":"elevation","shadow":[{"$ref":"Bad.Key"}],"surface":{"$ref":"color.bg.raised"}}}}"##;
    let error = TokenStore::new()
        .mount(json(list_invalid))
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Merge,
        "elevation.raised",
        Some("shadow[0]"),
        "Elevation",
        "elevation with 2 field(s)",
    );
    assert!(
        error
            .message()
            .contains("reference target `Bad.Key` is not a valid token key"),
        "{}",
        error.message()
    );

    // 经列表项引用进入的 shadow-layer，其 color 引用缺失目标：路径 shadow[0].color。
    let nested = ":root { --color-bg-raised: #FFFFFF; --sl: shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-missing)); --elevation-raised: elevation(shadow: [var(--sl)], surface: var(--color-bg-raised)); }";
    let error = TokenStore::new()
        .mount(css(nested))
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Merge,
        "elevation.raised",
        Some("shadow[0].color"),
        "Elevation",
        "elevation with 2 field(s)",
    );
    assert!(
        error
            .message()
            .contains("reference target `color.missing` is missing"),
        "{}",
        error.message()
    );

    // 字体角色字段追链到缺失目标：路径 font_family。
    let font_missing = ":root { --font-ui: var(--font-missing); --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp); }";
    let error = TokenStore::new()
        .mount(css(font_missing))
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Merge,
        "type.body",
        Some("font_family"),
        "TextStyle",
        "text-style with 5 field(s)",
    );
    assert!(
        error
            .message()
            .contains("reference target `font.missing` is missing"),
        "{}",
        error.message()
    );

    // 语义角色字段里的非法引用目标 key（JSON）：路径 surface。
    let invalid_role = r##"{"elevation":{"raised":{"$type":"elevation","shadow":[],"surface":{"$ref":"Bad.Key"}}}}"##;
    let error = TokenStore::new()
        .mount(json(invalid_role))
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Merge,
        "elevation.raised",
        Some("surface"),
        "Elevation",
        "elevation with 2 field(s)",
    );
    assert!(
        error
            .message()
            .contains("reference target `Bad.Key` is not a valid token key"),
        "{}",
        error.message()
    );
}

/// §3.7 / §9.13：语义角色字段只接受引用；内联字面量即使类型相符也被拒绝，目标是引用链时追到最终值。
#[test]
fn semantic_role_fields_must_be_token_references() {
    let text_style_cases: &[(&str, &str)] = &[
        (
            ":root { --type-body: text-style(font_family: \"Inter\", font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp); }",
            "must reference a token",
        ),
        (
            ":root { --type-body: text-style(font_family: [\"Inter\"], font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp); }",
            "must reference a token",
        ),
    ];
    for (source_text, expected) in text_style_cases {
        let error = TokenStore::new()
            .mount(css(source_text))
            .require(TYPE_BODY)
            .prepare()
            .unwrap_err();
        assert_shape(
            &error,
            Stage::Prepare,
            "type.body",
            Some("font_family"),
            "TextStyle",
            "text-style with 5 field(s)",
        );
        assert!(
            error.message().contains(expected),
            "{source_text}: {}",
            error.message()
        );
    }

    let elevation_cases: &[(&str, &str, &str, &str)] = &[
        (
            ":root { --elevation-raised: elevation(shadow: [], surface: #FFFFFF); }",
            "surface",
            "must reference a token",
            "elevation with 2 field(s)",
        ),
        (
            ":root { --color-bg: #FFFFFF; --elevation-raised: elevation(shadow: [], surface: var(--color-bg), border: #00000014); }",
            "border",
            "must reference a token",
            "elevation with 3 field(s)",
        ),
        (
            ":root { --color-bg: #FFFFFF; --elevation-raised: elevation(shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: #0000001F)], surface: var(--color-bg)); }",
            "shadow[0].color",
            "must reference a token",
            "elevation with 2 field(s)",
        ),
    ];
    for (source_text, expected_path, expected, expected_raw) in elevation_cases {
        let error = TokenStore::new()
            .mount(css(source_text))
            .require(RAISED)
            .prepare()
            .unwrap_err();
        assert_shape(
            &error,
            Stage::Prepare,
            "elevation.raised",
            Some(expected_path),
            "Elevation",
            expected_raw,
        );
        assert!(
            error.message().contains(expected),
            "{source_text}: {}",
            error.message()
        );
    }

    // 角色引用追到错误类型的最终值：字段路径失败，说明注明最终 key。
    let font_wrong = ":root { --space-3: 8dp; --type-body: text-style(font_family: var(--space-3), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp); }";
    let error = TokenStore::new()
        .mount(css(font_wrong))
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.key(), Some("type.body"));
    assert_eq!(error.field_path(), Some("font_family"));
    assert!(error.message().contains("FontStack"), "{}", error.message());
    assert!(
        error
            .message()
            .contains("after resolving references to `space.3`"),
        "{}",
        error.message()
    );

    let surface_wrong = ":root { --font-ui: [\"Inter\"]; --elevation-raised: elevation(shadow: [], surface: var(--font-ui)); }";
    let error = TokenStore::new()
        .mount(css(surface_wrong))
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.key(), Some("elevation.raised"));
    assert_eq!(error.field_path(), Some("surface"));
    assert!(
        error.message().contains("expected a hex color string"),
        "{}",
        error.message()
    );
    assert!(
        error
            .message()
            .contains("after resolving references to `font.ui`"),
        "{}",
        error.message()
    );

    // 角色引用指向复合值本身：类型错误在字段路径报告。
    let to_typed = ":root { --font-ui: [\"Inter\"]; --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp); --elevation-raised: elevation(shadow: [], surface: var(--type-body)); }";
    let error = TokenStore::new()
        .mount(css(to_typed))
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.key(), Some("elevation.raised"));
    assert_eq!(error.field_path(), Some("surface"));
    assert!(
        error.message().contains(
            "expected a hex color string (#RRGGBB or #RRGGBBAA), got text-style with 5 field(s)"
        ),
        "{}",
        error.message()
    );
    assert!(
        error
            .message()
            .contains("after resolving references to `type.body`"),
        "{}",
        error.message()
    );

    // 角色引用经别名链解析成功；border 引用普通的颜色 token 即可（语义分组由主题检查负责）。
    let ok = ":root { --color-bg-raised: #123456; --color-alias: var(--color-bg-raised); --color-border-subtle: #00000014; --elevation-raised: elevation(shadow: [], surface: var(--color-alias), border: var(--color-border-subtle)); }";
    let snapshot = TokenStore::new()
        .mount(css(ok))
        .require(RAISED)
        .require(COLOR_BORDER_SUBTLE)
        .prepare()
        .expect("role references through an alias chain must resolve");
    let raised = snapshot.get(RAISED);
    assert_eq!(raised.surface.r(), f64::from(0x12_u8) / 255.0);
    assert_eq!(raised.surface.g(), f64::from(0x34_u8) / 255.0);
    assert_eq!(raised.surface.b(), f64::from(0x56_u8) / 255.0);
    assert_eq!(raised.border, Some(snapshot.get(COLOR_BORDER_SUBTLE)));
}

/// §3.7：token 运行时只保证角色字段是引用、目标存在且能转换为字段类型；语义分组留给主题检查。
#[test]
fn runtime_does_not_enforce_semantic_role_name_groups() {
    let source = r##":root {
    --surface-color: #ABCDEF;
    --shadow-color: #010203;
    --my-stack: ["Inter", "sans-serif"];
    --my-sl: shadow-layer(offset_x: 0dp, offset_y: 0dp, blur: 1dp, spread: 0dp, color: var(--shadow-color));
    --elevation-raised: elevation(shadow: [var(--my-sl)], surface: var(--surface-color));
    --type-body: text-style(font_family: var(--my-stack), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp);
}"##;
    let snapshot = TokenStore::new()
        .mount(css(source))
        .require(RAISED)
        .require(TYPE_BODY)
        .prepare()
        .expect("runtime only checks reference shape, existence and field type");
    let raised = snapshot.get(RAISED);
    assert_eq!(raised.surface.r(), f64::from(0xAB_u8) / 255.0);
    assert_eq!(raised.shadow[0].color.b(), f64::from(0x03_u8) / 255.0);
    assert_eq!(raised.border, None);
    let body = snapshot.get(TYPE_BODY);
    let families: Vec<&str> = body
        .font_family
        .families()
        .iter()
        .map(FontFamily::name)
        .collect();
    assert_eq!(families, vec!["Inter", "sans-serif"]);
}
