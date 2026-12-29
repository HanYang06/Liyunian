//! `m15_acceptance_values` 的 `references` 部分（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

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
