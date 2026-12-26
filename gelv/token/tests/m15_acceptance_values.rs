//! M1.5 独立验收（引用、环、复合值字段错误与角色字段部分）。
#![allow(clippy::float_cmp)]
#![allow(clippy::needless_raw_string_hashes)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::doc_markdown)]

use gelv_token::{
    Color, Elevation, FontFamily, FontStack, Length, ShadowLayer, SourceToken, Stage, TextStyle,
    Token, TokenError, TokenStore,
};

const TYPE_BODY: Token<TextStyle> = Token::new("type.body");
const RAISED: Token<Elevation> = Token::new("elevation.raised");
const FONT_UI: Token<FontStack> = Token::new("font.ui");
const COLOR_BG_RAISED: Token<Color> = Token::new("color.bg.raised");
const COLOR_BORDER_SUBTLE: Token<Color> = Token::new("color.border.subtle");
const SHADOW_SL: Token<ShadowLayer> = Token::new("sl");

/// 内嵌 CSS 源。
fn css(content: &str) -> SourceToken {
    SourceToken::css_inline("css", "css", content)
}

/// 内嵌 JSON 源。
fn json(content: &str) -> SourceToken {
    SourceToken::json_inline("json", "json", content)
}

/// 内嵌 TOML 源。
fn toml(content: &str) -> SourceToken {
    SourceToken::toml_inline("toml", "toml", content)
}

/// 按字符计算 1-based 行列。
fn position_of(source: &str, needle: &str) -> String {
    let index = source.find(needle).expect("needle must appear");
    let mut line = 1_usize;
    let mut column = 1_usize;
    for ch in source[..index].chars() {
        if ch == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    format!("line {line}, column {column}")
}

/// 断言诊断的阶段、key、字段路径、期望类型与原始值摘要。
fn assert_shape(
    error: &TokenError,
    stage: Stage,
    key: &str,
    path: Option<&str>,
    expected: &str,
    raw: &str,
) {
    assert_eq!(error.stage(), stage, "{error}");
    assert_eq!(error.key(), Some(key), "{error}");
    assert_eq!(error.field_path(), path, "{error}");
    assert_eq!(error.expected_type(), Some(expected), "{error}");
    assert_eq!(error.raw_summary(), Some(raw), "{error}");
}

/// §9.4 / §9.12：字段与列表项里的引用无论定义在前还是在后都解析到同一结果。
#[test]
fn field_and_list_references_resolve_in_both_declaration_orders() {
    let forward = r##":root {
    --type-body: text-style(tracking: var(--tracking-body), line_height: var(--line-height-body), font_weight: var(--weight-body), font_size: var(--size-body), font_family: var(--font-ui));
    --elevation-raised: elevation(border: var(--color-border-subtle), surface: var(--surface-alias), shadow: var(--shadow-list));
    --shadow-list: [var(--shadow-late), shadow-layer(offset_x: 1dp, offset_y: 2dp, blur: 3dp, spread: 1dp, color: var(--color-shadow-contact))];
    --shadow-late: var(--shadow-late-alias);
    --shadow-late-alias: shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact));
    --surface-alias: var(--color-bg-raised);
    --color-bg-raised: #101112;
    --color-border-subtle: #00000014;
    --color-shadow-contact: #0000001F;
    --font-ui: var(--font-ui-alias);
    --font-ui-alias: ["Inter", "Noto Sans SC", "sans-serif"];
    --size-body: 14dp;
    --weight-body: 400;
    --line-height-body: 22dp;
    --tracking-body: -0.5dp;
}"##;
    let backward = r##":root {
    --tracking-body: -0.5dp;
    --line-height-body: 22dp;
    --weight-body: 400;
    --size-body: 14dp;
    --font-ui-alias: ["Inter", "Noto Sans SC", "sans-serif"];
    --font-ui: var(--font-ui-alias);
    --color-shadow-contact: #0000001F;
    --color-border-subtle: #00000014;
    --color-bg-raised: #101112;
    --surface-alias: var(--color-bg-raised);
    --shadow-late-alias: shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact));
    --shadow-late: var(--shadow-late-alias);
    --shadow-list: [var(--shadow-late), shadow-layer(offset_x: 1dp, offset_y: 2dp, blur: 3dp, spread: 1dp, color: var(--color-shadow-contact))];
    --elevation-raised: elevation(border: var(--color-border-subtle), surface: var(--surface-alias), shadow: var(--shadow-list));
    --type-body: text-style(tracking: var(--tracking-body), line_height: var(--line-height-body), font_weight: var(--weight-body), font_size: var(--size-body), font_family: var(--font-ui));
}"##;
    let build = |text: &str| {
        TokenStore::new()
            .mount(css(text))
            .require(TYPE_BODY)
            .require(RAISED)
            .require(FONT_UI)
            .require(COLOR_BG_RAISED)
            .require(COLOR_BORDER_SUBTLE)
            .prepare()
            .expect("references must resolve in either declaration order")
    };
    let from_forward = build(forward);
    let from_backward = build(backward);
    assert_eq!(from_forward.get(TYPE_BODY), from_backward.get(TYPE_BODY));
    assert_eq!(from_forward.get(RAISED), from_backward.get(RAISED));
    assert_eq!(from_forward.get(FONT_UI), from_backward.get(FONT_UI));
    assert_eq!(
        from_forward.get(COLOR_BG_RAISED),
        from_backward.get(COLOR_BG_RAISED)
    );

    let body = from_forward.get(TYPE_BODY);
    let families: Vec<&str> = body
        .font_family
        .families()
        .iter()
        .map(FontFamily::name)
        .collect();
    assert_eq!(families, vec!["Inter", "Noto Sans SC", "sans-serif"]);
    assert_eq!(body.font_size.dp(), 14.0);
    assert_eq!(body.font_weight.value(), 400);
    assert_eq!(body.line_height.dp(), 22.0);
    assert_eq!(body.tracking.dp(), -0.5);
    assert_eq!(from_forward.get(FONT_UI), from_forward.get(FONT_UI));

    let raised = from_forward.get(RAISED);
    assert_eq!(raised.shadow.len(), 2);
    assert_eq!(raised.shadow[0].offset_x.dp(), 0.0);
    assert_eq!(raised.shadow[0].offset_y.dp(), 1.0);
    assert_eq!(raised.shadow[0].blur.dp(), 2.0);
    assert_eq!(raised.shadow[1].offset_x.dp(), 1.0);
    assert_eq!(raised.shadow[1].offset_y.dp(), 2.0);
    assert_eq!(raised.shadow[1].blur.dp(), 3.0);
    assert_eq!(raised.shadow[1].spread.dp(), 1.0);
    assert_eq!(raised.shadow[0].color.a(), 31.0 / 255.0);
    assert_eq!(raised.surface, from_forward.get(COLOR_BG_RAISED));
    assert_eq!(raised.surface.r(), f64::from(0x10_u8) / 255.0);
    assert_eq!(raised.border, Some(from_forward.get(COLOR_BORDER_SUBTLE)));
    assert_eq!(from_forward.get(COLOR_BORDER_SUBTLE).a(), 20.0 / 255.0);
}

/// §9.4 / §9.11 / §9.12：顶层、字段与列表内的引用环都以合并阶段错误报告，带根 key 与字段路径。
#[test]
fn reference_cycles_are_merge_errors_with_key_and_field_path() {
    // 顶层自环与两跳环：消息给出完整 key 链。
    let source = ":root { --a: var(--a); }";
    let error = TokenStore::new()
        .mount(css(source))
        .require(Token::<Length>::new("a"))
        .prepare()
        .unwrap_err();
    assert_shape(&error, Stage::Merge, "a", None, "Length", "reference \"a\"");
    assert!(
        error.message().contains("reference cycle: a -> a"),
        "{}",
        error.message()
    );
    assert_eq!(
        error.location().map(str::to_owned),
        Some(position_of(source, "--a"))
    );

    let source = ":root { --a: var(--b); --b: var(--a); }";
    let error = TokenStore::new()
        .mount(css(source))
        .require(Token::<Length>::new("a"))
        .prepare()
        .unwrap_err();
    assert_shape(&error, Stage::Merge, "a", None, "Length", "reference \"a\"");
    assert!(
        error.message().contains("reference cycle: a -> b -> a"),
        "{}",
        error.message()
    );

    // 跨源顶层环：最后一条存在条目的原始值、源和位置进入诊断。
    let base = ":root { --a: var(--b); }";
    let overlay = ":root { --b: var(--a); }";
    let error = TokenStore::new()
        .mount(css(base))
        .mount(SourceToken::css_inline("overlay", "overlay", overlay))
        .require(Token::<Length>::new("a"))
        .prepare()
        .unwrap_err();
    assert_shape(&error, Stage::Merge, "a", None, "Length", "reference \"a\"");
    assert_eq!(error.source(), Some("overlay"));
    assert_eq!(
        error.location().map(str::to_owned),
        Some(position_of(overlay, "--b"))
    );
    assert!(
        error.message().contains("reference cycle: a -> b -> a"),
        "{}",
        error.message()
    );

    // 字段别名环：font.ui -> font.alt -> font.ui，根是 type.body。
    let source = ":root { --font-ui: var(--font-alt); --font-alt: var(--font-ui); --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp); }";
    let error = TokenStore::new()
        .mount(css(source))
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
            .contains("reference cycle: font.ui -> font.alt -> font.ui"),
        "{}",
        error.message()
    );
    assert_eq!(
        error.location().map(str::to_owned),
        Some(position_of(source, "--type-body"))
    );

    // JSON 字段别名环与 CSS 同形。
    let json_cycle = r##"{"font":{"ui":{"$ref":"font.alt"},"alt":{"$ref":"font.ui"}},"type":{"body":{"$type":"text-style","font_family":{"$ref":"font.ui"},"font_size":"14dp","font_weight":400,"line_height":"22dp","tracking":"0dp"}}}"##;
    let error = TokenStore::new()
        .mount(json(json_cycle))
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
    assert_eq!(error.source(), Some("json"));
    assert_eq!(error.location(), None);
    assert!(
        error
            .message()
            .contains("reference cycle: font.ui -> font.alt -> font.ui"),
        "{}",
        error.message()
    );

    // 字段引用回到根 token 的别名。
    let source = ":root { --color-bg-raised: #FFFFFF; --elevation-alias: var(--elevation-raised); --elevation-raised: elevation(shadow: [], surface: var(--elevation-alias)); }";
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
    assert!(error.message().contains("reference cycle"));
    assert!(error.message().contains("elevation.alias"));
    assert!(error.message().contains("elevation.raised"));

    // 列表项直接引用正在转换的根。
    let source = ":root { --color-bg-raised: #FFFFFF; --elevation-raised: elevation(shadow: [var(--elevation-raised)], surface: var(--color-bg-raised)); }";
    let error = TokenStore::new()
        .mount(css(source))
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
    assert!(error.message().contains("reference cycle"));
    assert!(error.message().contains("elevation.raised"));

    // 列表 token 自环（经 shadow 字段引用进入活动栈），错误定位到列表项。
    let source = ":root { --color-bg-raised: #FFFFFF; --shadows: [var(--shadows)]; --elevation-raised: elevation(shadow: var(--shadows), surface: var(--color-bg-raised)); }";
    let error = TokenStore::new()
        .mount(css(source))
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
    assert!(error.message().contains("reference cycle"));

    // 列表 token 的字段引用回列表本身：路径 shadow[0].color。
    let source = ":root { --color-bg-raised: #FFFFFF; --shadows: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--shadows))]; --elevation-raised: elevation(shadow: var(--shadows), surface: var(--color-bg-raised)); }";
    let error = TokenStore::new()
        .mount(css(source))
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
    assert!(error.message().contains("reference cycle"));
    assert!(error.message().contains("shadows"));

    // 经列表项引用进入的复合值 key 也在活动栈上：shadow-layer 的 color 引用回它自己。
    let source = ":root { --color-bg-raised: #FFFFFF; --sl: shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--sl)); --elevation-raised: elevation(shadow: [var(--sl)], surface: var(--color-bg-raised)); }";
    let error = TokenStore::new()
        .mount(css(source))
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
    assert!(error.message().contains("reference cycle"));
    assert!(error.message().contains("sl"));
}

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
/// 用基础字体角色拼一份 `text-style` 源。
fn type_body_source(fields: &str) -> String {
    format!(":root {{ --font-ui: [\"Inter\"]; --type-body: text-style({fields}); }}")
}

/// 用两个颜色角色拼一份 `elevation` 源。
fn elevation_source(fields: &str) -> String {
    format!(
        ":root {{ --color-bg: #FFFFFF; --color-sh: #0000001F; --elevation-raised: elevation({fields}); }}"
    )
}

/// §3.7 / §9.11：TextStyle 字段缺失、未知、类型不符都在预热阶段报告，带根 key、字段路径、期望类型、原始值摘要与声明位置。
#[test]
fn text_style_field_errors_report_path_expected_raw_and_location() {
    let base = "font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp";
    let cases: Vec<(String, Option<&str>, &str, &str)> = vec![
        (
            "font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp".to_owned(),
            Some("tracking"),
            "missing required field `tracking`",
            "text-style with 4 field(s)",
        ),
        (
            format!("{base}, extra: 1"),
            Some("extra"),
            "unknown field `extra`",
            "text-style with 6 field(s)",
        ),
        (
            "font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, extra: 1"
                .to_owned(),
            Some("extra"),
            "unknown field `extra`",
            "text-style with 5 field(s)",
        ),
        (
            base.replace("font_size: 14dp", "font_size: 14px"),
            Some("font_size"),
            "`dp` unit",
            "text-style with 5 field(s)",
        ),
        (
            base.replace("font_weight: 400", "font_weight: \"400\""),
            Some("font_weight"),
            "numeric font weight",
            "text-style with 5 field(s)",
        ),
        (
            base.replace("font_weight: 400", "font_weight: 0"),
            Some("font_weight"),
            "1..=1000",
            "text-style with 5 field(s)",
        ),
        (
            base.replace("line_height: 22dp", "line_height: -1dp"),
            Some("line_height"),
            "must not be negative",
            "text-style with 5 field(s)",
        ),
        (
            base.replace("tracking: 0dp", "tracking: \"0\""),
            Some("tracking"),
            "`dp` unit",
            "text-style with 5 field(s)",
        ),
    ];
    for (fields, expected_path, expected_message, expected_raw) in cases {
        let source = type_body_source(&fields);
        let error = TokenStore::new()
            .mount(css(&source))
            .require(TYPE_BODY)
            .prepare()
            .unwrap_err();
        assert_shape(
            &error,
            Stage::Prepare,
            "type.body",
            expected_path,
            "TextStyle",
            expected_raw,
        );
        assert!(
            error.message().contains(expected_message),
            "{fields}: {:?} does not contain {expected_message:?}",
            error.message()
        );
        assert_eq!(error.source(), Some("css"));
        assert_eq!(
            error.location().map(str::to_owned),
            Some(position_of(&source, "--type-body")),
            "{fields}"
        );
    }

    // 字段值经引用解析后类型不符：说明注明最终 key。
    let source = ":root { --font-ui: [\"Inter\"]; --bad-size: #FFFFFF; --type-body: text-style(font_family: var(--font-ui), font_size: var(--bad-size), font_weight: 400, line_height: 22dp, tracking: 0dp); }";
    let error = TokenStore::new()
        .mount(css(source))
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Prepare,
        "type.body",
        Some("font_size"),
        "TextStyle",
        "text-style with 5 field(s)",
    );
    assert!(error.message().contains("`dp` unit"), "{}", error.message());
    assert!(
        error
            .message()
            .contains("after resolving references to `bad.size`"),
        "{}",
        error.message()
    );

    // 空字段列表在词法上成立，因缺少必需字段在预热失败。
    let source = ":root { --type-body: text-style(); }";
    let error = TokenStore::new()
        .mount(css(source))
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Prepare,
        "type.body",
        Some("font_family"),
        "TextStyle",
        "text-style with 0 field(s)",
    );
    assert!(
        error
            .message()
            .contains("missing required field `font_family`")
    );

    // 根类型标签不符：无字段路径，消息给出期望标签与实际标签。
    let source = ":root { --color-bg: #FFFFFF; --type-body: elevation(shadow: [], surface: var(--color-bg)); }";
    let error = TokenStore::new()
        .mount(css(source))
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Prepare,
        "type.body",
        None,
        "TextStyle",
        "elevation with 2 field(s)",
    );
    assert!(
        error
            .message()
            .contains("expected a `text-style` value, got typed value `elevation`"),
        "{}",
        error.message()
    );
    assert_eq!(
        error.location().map(str::to_owned),
        Some(position_of(source, "--type-body"))
    );

    // 根不是类型化值：字符串、列表、数字与顶层别名。
    let root_cases: &[(&str, &str, &str, &str)] = &[
        (
            ":root { --type-body: \"text-style\"; }",
            "string \"text-style\"",
            "expected a `text-style` value, got string",
            "--type-body",
        ),
        (
            ":root { --type-body: []; }",
            "list of 0 item(s)",
            "expected a `text-style` value, got list of 0 item(s)",
            "--type-body",
        ),
        (
            ":root { --type-body: 14; }",
            "number 14",
            "expected a `text-style` value, got number 14",
            "--type-body",
        ),
        (
            ":root { --alias: \"x\"; --type-body: var(--alias); }",
            "string \"x\"",
            "after resolving references to `alias`",
            "--alias",
        ),
    ];
    for (source_text, expected_raw, expected_message, needle) in root_cases {
        let error = TokenStore::new()
            .mount(css(source_text))
            .require(TYPE_BODY)
            .prepare()
            .unwrap_err();
        assert_shape(
            &error,
            Stage::Prepare,
            "type.body",
            None,
            "TextStyle",
            expected_raw,
        );
        assert!(
            error.message().contains(expected_message),
            "{source_text}: {:?} does not contain {expected_message:?}",
            error.message()
        );
        assert_eq!(
            error.location().map(str::to_owned),
            Some(position_of(source_text, needle)),
            "{source_text}"
        );
    }
}

/// §3.7 / §9.11：Elevation 与 ShadowLayer 的字段错误带嵌套路径（如 shadow[0].offset_x）。
#[test]
fn elevation_and_shadow_layer_field_errors_report_nested_paths() {
    let cases: &[(&str, &str, &str, &str)] = &[
        (
            "surface: var(--color-bg)",
            "shadow",
            "missing required field `shadow`",
            "elevation with 1 field(s)",
        ),
        (
            "shadow: []",
            "surface",
            "missing required field `surface`",
            "elevation with 1 field(s)",
        ),
        (
            "shadow: [], surface: var(--color-bg), extra: 1",
            "extra",
            "unknown field `extra`",
            "elevation with 3 field(s)",
        ),
        (
            "shadow: shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-sh)), surface: var(--color-bg)",
            "shadow",
            "expected a list, got shadow-layer with 5 field(s)",
            "elevation with 2 field(s)",
        ),
        (
            "shadow: [8dp], surface: var(--color-bg)",
            "shadow[0]",
            "expected a `shadow-layer` value, got string \"8dp\"",
            "elevation with 2 field(s)",
        ),
        (
            "shadow: [text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp)], surface: var(--color-bg)",
            "shadow[0]",
            "expected a `shadow-layer` value, got typed value `text-style`",
            "elevation with 2 field(s)",
        ),
        (
            "shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, color: var(--color-sh))], surface: var(--color-bg)",
            "shadow[0].spread",
            "missing required field `spread`",
            "elevation with 2 field(s)",
        ),
        (
            "shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: -1dp, spread: 0dp, color: var(--color-sh))], surface: var(--color-bg)",
            "shadow[0].blur",
            "must not be negative",
            "elevation with 2 field(s)",
        ),
        (
            "shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-sh), foo: 1)], surface: var(--color-bg)",
            "shadow[0].foo",
            "unknown field `foo`",
            "elevation with 2 field(s)",
        ),
        (
            "shadow: [shadow-layer(offset_x: 0px, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-sh))], surface: var(--color-bg)",
            "shadow[0].offset_x",
            "`dp` unit",
            "elevation with 2 field(s)",
        ),
        (
            "shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: #0000001F)], surface: var(--color-bg)",
            "shadow[0].color",
            "must reference a token",
            "elevation with 2 field(s)",
        ),
    ];
    for (fields, expected_path, expected_message, expected_raw) in cases {
        let source = elevation_source(fields);
        let error = TokenStore::new()
            .mount(css(&source))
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
            error.message().contains(expected_message),
            "{fields}: {:?} does not contain {expected_message:?}",
            error.message()
        );
        assert_eq!(error.source(), Some("css"));
        assert_eq!(
            error.location().map(str::to_owned),
            Some(position_of(&source, "--elevation-raised")),
            "{fields}"
        );
    }

    // 直接需求 shadow-layer token：字段错误同样带路径与原始值摘要。
    let layer_cases: &[(&str, &str, &str, &str)] = &[
        (
            "offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-sh), extra: 1",
            "extra",
            "unknown field `extra`",
            "shadow-layer with 6 field(s)",
        ),
        (
            "offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-sh)",
            "offset_x",
            "missing required field `offset_x`",
            "shadow-layer with 4 field(s)",
        ),
        (
            "offset_x: 0dp, offset_y: 1dp, blur: -2dp, spread: 0dp, color: var(--color-sh)",
            "blur",
            "must not be negative",
            "shadow-layer with 5 field(s)",
        ),
        (
            "offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: #0000001F",
            "color",
            "must reference a token",
            "shadow-layer with 5 field(s)",
        ),
    ];
    for (fields, expected_path, expected_message, expected_raw) in layer_cases {
        let source = format!(":root {{ --color-sh: #0000001F; --sl: shadow-layer({fields}); }}");
        let error = TokenStore::new()
            .mount(css(&source))
            .require(SHADOW_SL)
            .prepare()
            .unwrap_err();
        assert_shape(
            &error,
            Stage::Prepare,
            "sl",
            Some(expected_path),
            "ShadowLayer",
            expected_raw,
        );
        assert!(
            error.message().contains(expected_message),
            "{fields}: {}",
            error.message()
        );
        assert_eq!(
            error.location().map(str::to_owned),
            Some(position_of(&source, "--sl")),
            "{fields}"
        );
    }
    let source = ":root { --sl: \"x\"; }";
    let error = TokenStore::new()
        .mount(css(source))
        .require(SHADOW_SL)
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Prepare,
        "sl",
        None,
        "ShadowLayer",
        "string \"x\"",
    );
    assert!(
        error
            .message()
            .contains("expected a `shadow-layer` value, got string"),
        "{}",
        error.message()
    );
}

/// 三格式对同一类错误给出一致的阶段、key、字段路径、期望类型、原始值摘要与消息；位置只有 CSS 有。
macro_rules! assert_three_format_error {
    ($css:expr, $json:expr, $toml:expr, $token:expr, $stage:expr, $key:expr, $path:expr, $expected:expr, $raw:expr) => {{
        let errors = [
            TokenStore::new()
                .mount(css($css))
                .require($token)
                .prepare()
                .unwrap_err(),
            TokenStore::new()
                .mount(json($json))
                .require($token)
                .prepare()
                .unwrap_err(),
            TokenStore::new()
                .mount(toml($toml))
                .require($token)
                .prepare()
                .unwrap_err(),
        ];
        for error in &errors {
            assert_shape(error, $stage, $key, $path, $expected, $raw);
        }
        assert_eq!(errors[0].source(), Some("css"));
        assert_eq!(errors[1].source(), Some("json"));
        assert_eq!(errors[2].source(), Some("toml"));
        assert!(
            errors[0]
                .location()
                .is_some_and(|location| location.starts_with("line ")),
            "{}",
            errors[0]
        );
        assert_eq!(errors[1].location(), None);
        assert_eq!(errors[2].location(), None);
        assert_eq!(errors[1].message(), errors[0].message());
        assert_eq!(errors[2].message(), errors[0].message());
        errors
    }};
}

/// §9.1 / §9.11：CSS、JSON、TOML 的同类字段错误与引用错误结果一致。
#[test]
fn three_adapters_agree_on_error_stage_key_path_expected_and_raw() {
    // 缺少必需字段 tracking。
    assert_three_format_error!(
        ":root { --font-ui: [\"Inter\"]; --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp); }",
        r##"{"font":{"ui":["Inter"]},"type":{"body":{"$type":"text-style","font_family":{"$ref":"font.ui"},"font_size":"14dp","font_weight":400,"line_height":"22dp"}}}"##,
        "[font]\nui = [\"Inter\"]\n[type.body]\n\"$type\" = \"text-style\"\nfont_family = { \"$ref\" = \"font.ui\" }\nfont_size = \"14dp\"\nfont_weight = 400\nline_height = \"22dp\"\n",
        TYPE_BODY,
        Stage::Prepare,
        "type.body",
        Some("tracking"),
        "TextStyle",
        "text-style with 4 field(s)"
    );

    // 嵌套字段类型不符：shadow[0].blur 为负。
    assert_three_format_error!(
        ":root { --color-sh: #0000001F; --color-bg: #FFFFFF; --elevation-raised: elevation(shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: -1dp, spread: 0dp, color: var(--color-sh))], surface: var(--color-bg)); }",
        r##"{"color":{"sh":"#0000001F","bg":"#FFFFFF"},"elevation":{"raised":{"$type":"elevation","shadow":[{"$type":"shadow-layer","offset_x":"0dp","offset_y":"1dp","blur":"-1dp","spread":"0dp","color":{"$ref":"color.sh"}}],"surface":{"$ref":"color.bg"}}}}"##,
        "[color]\nsh = \"#0000001F\"\nbg = \"#FFFFFF\"\n[elevation.raised]\n\"$type\" = \"elevation\"\nsurface = { \"$ref\" = \"color.bg\" }\n[[elevation.raised.shadow]]\n\"$type\" = \"shadow-layer\"\noffset_x = \"0dp\"\noffset_y = \"1dp\"\nblur = \"-1dp\"\nspread = \"0dp\"\ncolor = { \"$ref\" = \"color.sh\" }\n",
        RAISED,
        Stage::Prepare,
        "elevation.raised",
        Some("shadow[0].blur"),
        "Elevation",
        "elevation with 2 field(s)"
    );

    // 根类型标签不符。
    assert_three_format_error!(
        ":root { --color-bg: #FFFFFF; --type-body: elevation(shadow: [], surface: var(--color-bg)); }",
        r##"{"color":{"bg":"#FFFFFF"},"type":{"body":{"$type":"elevation","shadow":[],"surface":{"$ref":"color.bg"}}}}"##,
        "[color]\nbg = \"#FFFFFF\"\n[type.body]\n\"$type\" = \"elevation\"\nshadow = []\nsurface = { \"$ref\" = \"color.bg\" }\n",
        TYPE_BODY,
        Stage::Prepare,
        "type.body",
        None,
        "TextStyle",
        "elevation with 2 field(s)"
    );

    // 列表项引用缺失目标：合并阶段，路径 shadow[0]。
    assert_three_format_error!(
        ":root { --color-bg: #FFFFFF; --elevation-raised: elevation(shadow: [var(--missing-sl)], surface: var(--color-bg)); }",
        r##"{"color":{"bg":"#FFFFFF"},"elevation":{"raised":{"$type":"elevation","shadow":[{"$ref":"missing.sl"}],"surface":{"$ref":"color.bg"}}}}"##,
        "[color]\nbg = \"#FFFFFF\"\n[elevation.raised]\n\"$type\" = \"elevation\"\nsurface = { \"$ref\" = \"color.bg\" }\nshadow = [ { \"$ref\" = \"missing.sl\" } ]\n",
        RAISED,
        Stage::Merge,
        "elevation.raised",
        Some("shadow[0]"),
        "Elevation",
        "elevation with 2 field(s)"
    );

    // 字段内的字体角色别名环：合并阶段，消息相同。
    let cycle_errors = assert_three_format_error!(
        ":root { --font-ui: var(--font-alt); --font-alt: var(--font-ui); --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp); }",
        r##"{"font":{"ui":{"$ref":"font.alt"},"alt":{"$ref":"font.ui"}},"type":{"body":{"$type":"text-style","font_family":{"$ref":"font.ui"},"font_size":"14dp","font_weight":400,"line_height":"22dp","tracking":"0dp"}}}"##,
        "[font]\nui = { \"$ref\" = \"font.alt\" }\nalt = { \"$ref\" = \"font.ui\" }\n[type.body]\n\"$type\" = \"text-style\"\nfont_family = { \"$ref\" = \"font.ui\" }\nfont_size = \"14dp\"\nfont_weight = 400\nline_height = \"22dp\"\ntracking = \"0dp\"\n",
        TYPE_BODY,
        Stage::Merge,
        "type.body",
        Some("font_family"),
        "TextStyle",
        "text-style with 5 field(s)"
    );
    for error in &cycle_errors {
        assert!(
            error
                .message()
                .contains("reference cycle: font.ui -> font.alt -> font.ui"),
            "{}",
            error.message()
        );
    }
}
