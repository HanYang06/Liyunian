//! `m15_acceptance_values` 的 `diagnostics` 部分（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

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
