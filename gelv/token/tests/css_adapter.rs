//! 受限 CSS 自定义属性方言适配器的契约测试（tokens.md §3.4、§9）。
#![allow(clippy::float_cmp)]
#![allow(clippy::needless_raw_string_hashes)]

use gelv_token::{
    Color, CssAdapter, Duration, Easing, Elevation, FontFamily, FontStack, KvAdapter, Length,
    Number, RawValue, SignedLength, SourceLocation, SourceToken, Stage, TextStyle, Token,
    TokenStore,
};

const BG: Token<Color> = Token::new("color.bg.canvas");
const SPACE_3: Token<Length> = Token::new("space.3");
const FONT_UI: Token<FontStack> = Token::new("font.ui");
const TYPE_BODY: Token<TextStyle> = Token::new("type.body");
const ELEVATION_RAISED: Token<Elevation> = Token::new("elevation.raised");

/// 用内嵌文本构造 CSS 源。
fn css_source(content: &str) -> SourceToken {
    SourceToken::css_inline("theme", "inline-css", content)
}

/// tokens.md §3.4 的完整示例（把前置定义安排在引用之后以同时覆盖前向引用）。
const FULL_THEME: &str = r##"
/* 颜色、字体、标量与复合值。 */
:root {
    --type-body: text-style(
        font_family: var(--font-ui),
        font_size: 14dp,
        font_weight: 400,
        line_height: 22dp,
        tracking: 0dp
    );

    --elevation-raised: elevation(
        shadow: [
            shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact)),
            shadow-layer(offset_x: 0dp, offset_y: 4dp, blur: 12dp, spread: -2dp, color: var(--color-shadow-ambient))
        ],
        surface: var(--color-bg-raised),
        border: var(--color-border-subtle)
    );

    --font-ui: ["Inter", "Noto Sans SC", "sans-serif"];
    --color-bg-canvas: #FFFFFF;
    --color-bg-raised: #F8F8F8;
    --color-border-subtle: #00000014;
    --color-shadow-contact: #0000001F;
    --color-shadow-ambient: #00000014;

    --space-3: 8dp;
    --motion-duration-fast: 90ms;
    --motion-easing-standard: cubic-bezier(0.2, 0.0, 0.0, 1.0);
    --opacity-4: 0.5;
}
"##;

/// 完整示例里的三类值都能通过预热并转换成类型化对象。
#[test]
fn full_css_theme_prepares_into_typed_values() {
    let snapshot = TokenStore::new()
        .mount(css_source(FULL_THEME))
        .require(BG)
        .require(SPACE_3)
        .require(FONT_UI)
        .require(TYPE_BODY)
        .require(ELEVATION_RAISED)
        .require(Token::<Color>::new("color.bg.raised"))
        .require(Token::<Color>::new("color.border.subtle"))
        .require(Token::<Duration>::new("motion.duration.fast"))
        .require(Token::<Easing>::new("motion.easing.standard"))
        .require(Token::<Number>::new("opacity.4"))
        .prepare()
        .expect("the full CSS theme must prepare");

    let body = snapshot.get(TYPE_BODY);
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
    assert_eq!(body.tracking.dp(), 0.0);

    let elevation = snapshot.get(ELEVATION_RAISED);
    assert_eq!(elevation.shadow.len(), 2);
    assert_eq!(elevation.shadow[0].offset_y.dp(), 1.0);
    assert_eq!(elevation.shadow[0].blur.dp(), 2.0);
    assert_eq!(elevation.shadow[1].spread.dp(), -2.0);
    assert_eq!(elevation.shadow[1].color.a(), f64::from(0x14_u8) / 255.0);
    assert_eq!(
        elevation.surface,
        snapshot.get(Token::<Color>::new("color.bg.raised"))
    );
    assert_eq!(
        elevation.border,
        Some(snapshot.get(Token::<Color>::new("color.border.subtle")))
    );

    assert_eq!(snapshot.get(SPACE_3).dp(), 8.0);
    assert_eq!(
        snapshot
            .get(Token::<Duration>::new("motion.duration.fast"))
            .ms(),
        90.0
    );
    assert_eq!(snapshot.get(Token::<Number>::new("opacity.4")).get(), 0.5);
    let easing = snapshot.get(Token::<Easing>::new("motion.easing.standard"));
    assert_eq!(
        (easing.x1(), easing.y1(), easing.x2(), easing.y2()),
        (0.2, 0.0, 0.0, 1.0)
    );
    assert_eq!(snapshot.get(FONT_UI).families().len(), 3);
}

/// 适配器把词法单元归一化成约定的 RawValue，并给出声明起始处的 origin。
#[test]
fn css_adapter_maps_lexical_forms_to_raw_values() {
    let source = r##"
:root {
    --space-3: 8dp;
    --negative: -2;
    --flag: true;
    --off: false;
    --hex: #0A141E;
    --ease: cubic-bezier(0.2,0.0,0.0,1.0);
    --ref: var(--space-3);
    --list: [1, 2.5, "a", var(--space-3)];
    --typed: shadow-layer(offset_x: -2dp, color: var(--color-shadow-contact));
    --string: "a \"quoted\" name";
}
"##;
    let batch = CssAdapter
        .read(&SourceLocation::inline("inline", source))
        .expect("CSS must be read");
    let by_key = |key: &str| {
        batch
            .entries
            .iter()
            .find(|entry| entry.key == key)
            .unwrap_or_else(|| panic!("missing {key}"))
    };
    assert_eq!(by_key("space.3").value, RawValue::String("8dp".to_owned()));
    assert_eq!(by_key("negative").value, RawValue::Number(-2.0));
    assert_eq!(by_key("flag").value, RawValue::Bool(true));
    assert_eq!(by_key("off").value, RawValue::Bool(false));
    assert_eq!(by_key("hex").value, RawValue::String("#0A141E".to_owned()));
    assert_eq!(
        by_key("ease").value,
        RawValue::String("cubic-bezier(0.2, 0.0, 0.0, 1.0)".to_owned())
    );
    assert_eq!(by_key("ref").value, RawValue::Ref("space.3".to_owned()));
    assert_eq!(
        by_key("list").value,
        RawValue::List(vec![
            RawValue::Number(1.0),
            RawValue::Number(2.5),
            RawValue::String("a".to_owned()),
            RawValue::Ref("space.3".to_owned()),
        ])
    );
    let RawValue::Typed { type_name, fields } = &by_key("typed").value else {
        panic!("expected a typed value");
    };
    assert_eq!(type_name, "shadow-layer");
    assert_eq!(
        fields.get("offset_x"),
        Some(&RawValue::String("-2dp".to_owned()))
    );
    assert_eq!(
        fields.get("color"),
        Some(&RawValue::Ref("color.shadow.contact".to_owned()))
    );
    assert_eq!(
        by_key("string").value,
        RawValue::String("a \"quoted\" name".to_owned())
    );
    assert_eq!(
        by_key("space.3").origin.as_deref(),
        Some("line 3, column 5")
    );
    assert_eq!(batch.diagnostics.len(), 0);
}

/// `--a-b` 映射 key 的 `a.b`；`--type-bodystrong` 与 `--type-body-strong` 是不同 key。
#[test]
fn declaration_names_map_hyphens_to_key_dots() {
    let source = r##":root {
    --type-bodystrong: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 600, line_height: 22dp, tracking: 0dp);
    --font-ui: ["Inter"];
    --type-body-strong: #FFFFFF;
    --space-3: 8dp;
}
"##;
    let batch = CssAdapter
        .read(&SourceLocation::inline("inline", source))
        .expect("CSS must be read");
    let keys: Vec<&str> = batch
        .entries
        .iter()
        .map(|entry| entry.key.as_str())
        .collect();
    assert_eq!(
        keys,
        vec!["font.ui", "space.3", "type.body.strong", "type.bodystrong",]
    );
}

/// 读取阶段的错误都带源、行列位置与可确定的 key，消息说明具体违规项。
#[test]
fn css_syntax_errors_fail_reading_with_position() {
    let cases: &[(&str, &str, Option<&str>)] = &[
        (
            "body { --space-3: 8dp; }",
            "only a single `:root` rule",
            None,
        ),
        (
            "@media (min-width: 1px) { :root { --space-3: 8dp; } }",
            "only a single `:root` rule",
            None,
        ),
        (
            ":root { --space-3: 8dp; }\n:root { --space-4: 12dp; }",
            "unexpected content after the `:root` rule",
            None,
        ),
        (
            ":root { --space-3: 8dp }",
            "must end with `;`",
            Some("space.3"),
        ),
        (":root { --space-3: ; }", "missing a value", Some("space.3")),
        (
            ":root { color: red; }",
            "only `--token-name: value;` declarations",
            None,
        ),
        (
            ":root { --space-3: 8dp, 16dp; }",
            "must end with `;`",
            Some("space.3"),
        ),
        (
            ":root { --space-3: calc(4dp + 4dp); }",
            "`calc()` is not supported",
            Some("space.3"),
        ),
        (
            ":root { --space-3: rgb(0, 0, 0); }",
            "`rgb()` is not supported",
            Some("space.3"),
        ),
        (
            ":root { --space-3: url(https://example.com/a); }",
            "`url()` is not supported",
            Some("space.3"),
        ),
        (
            ":root { --space-x: var(--space-3, 16dp); }",
            "fallback",
            Some("space.x"),
        ),
        (
            ":root { --space-x: 8dp !important; }",
            "must end with `;`",
            Some("space.x"),
        ),
        (
            ":root { --Space-3: 8dp; }",
            "invalid declaration name",
            None,
        ),
        (
            ":root { --space--3: 8dp; }",
            "invalid declaration name",
            None,
        ),
        (
            ":root { --space-3: 'Inter'; }",
            "unexpected character",
            Some("space.3"),
        ),
        (
            ":root { --space-3: Inter; }",
            "bare identifier",
            Some("space.3"),
        ),
        (
            ":root { --space-3: [8dp,]; }",
            "trailing comma",
            Some("space.3"),
        ),
        (
            ":root { --space-3: text-style(font_family: var(--font-ui),); }",
            "trailing comma",
            Some("space.3"),
        ),
        (
            ":root { --space-3: text-style(font_family: var(--font-ui), font_family: var(--font-ui)); }",
            "duplicate field",
            Some("space.3"),
        ),
        (
            ":root { --space-3: \"unterminated; }",
            "unterminated string",
            Some("space.3"),
        ),
        (":root { /* unterminated", "unterminated comment", None),
        (":root { --space-3: 8dp;", "unterminated `:root` rule", None),
        (
            ":root { --space-3: 8dp; --space-3: 16dp; }",
            "duplicate token key `space.3`",
            Some("space.3"),
        ),
        (
            ":root { --space-3: { a: 1 }; }",
            "unexpected character",
            Some("space.3"),
        ),
        ("", "only a single `:root` rule", None),
    ];
    for (source, expected, expected_key) in cases {
        let error = TokenStore::new()
            .mount(SourceToken::css_inline("bad", "bad", *source))
            .require(SPACE_3)
            .prepare()
            .unwrap_err();
        assert_eq!(error.stage(), Stage::Read, "{source:?}");
        assert_eq!(error.source(), Some("bad"), "{source:?}");
        assert_eq!(error.key(), *expected_key, "{source:?}");
        let location = error
            .location()
            .unwrap_or_else(|| panic!("missing location for {source:?}"));
        assert!(location.starts_with("line "), "{source:?}: {location}");
        assert!(
            error.message().contains(expected),
            "{source:?}: {:?} does not contain {expected:?}",
            error.message()
        );
    }
}

/// 位置指向出错的第一个字符：读取错误的行列可从快照与诊断核对。
#[test]
fn css_read_error_position_points_at_the_offending_token() {
    let error = TokenStore::new()
        .mount(SourceToken::css_inline(
            "bad",
            "bad",
            ":root {\n  --x: calc(1dp + 2dp);\n}\n",
        ))
        .require(Token::<Length>::new("x"))
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Read);
    assert_eq!(error.location(), Some("line 2, column 8"));

    let error = TokenStore::new()
        .mount(SourceToken::css_inline(
            "bad",
            "bad",
            ":root {\n  --space-3: 8dp\n}\n",
        ))
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    assert_eq!(error.location(), Some("line 3, column 1"));
    assert!(error.message().contains("must end with `;`"));
}

/// 词法合法但类型不合法的值在预热阶段失败，错误位置指向声明起始处。
#[test]
fn css_type_errors_are_prepare_errors_with_declaration_origin() {
    let error = TokenStore::new()
        .mount(SourceToken::css_inline(
            "theme",
            "theme",
            ":root {\n  --color-bg-canvas: #12345;\n}\n",
        ))
        .require(BG)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.key(), Some("color.bg.canvas"));
    assert_eq!(error.expected_type(), Some("Color"));
    assert_eq!(error.raw_summary(), Some("string \"#12345\""));
    assert_eq!(error.location(), Some("line 2, column 3"));
    assert_eq!(error.field_path(), None);

    let error = TokenStore::new()
        .mount(SourceToken::css_inline(
            "theme",
            "theme",
            ":root {\n  --space-3: -2dp;\n}\n",
        ))
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.expected_type(), Some("Length"));
    assert!(error.message().contains("must not be negative"));
    assert_eq!(error.location(), Some("line 2, column 3"));

    // 同一字面量作为 SignedLength 使用时合法。
    let snapshot = TokenStore::new()
        .mount(SourceToken::css_inline(
            "theme",
            "theme",
            ":root { --offset: -2dp; }\n",
        ))
        .require(Token::<SignedLength>::new("offset"))
        .prepare()
        .expect("signed length must accept a negative literal");
    assert_eq!(
        snapshot.get(Token::<SignedLength>::new("offset")).dp(),
        -2.0
    );
}

/// 未知类型化值函数能通过读取，但在预热时因类型不符失败。
#[test]
fn unknown_typed_function_fails_as_a_type_error() {
    let error = TokenStore::new()
        .mount(SourceToken::css_inline(
            "theme",
            "theme",
            ":root { --color-bg-canvas: foo(x: 1); }\n",
        ))
        .require(BG)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.key(), Some("color.bg.canvas"));
    assert_eq!(error.raw_summary(), Some("foo with 1 field(s)"));
    assert!(error.message().contains("expected a hex color string"));
}

/// 空 `:root {}` 合法并产生零条条目。
#[test]
fn empty_root_rule_is_valid() {
    let batch = CssAdapter
        .read(&SourceLocation::inline("empty", ":root { /* nothing */ }"))
        .expect("empty root rule must be read");
    assert_eq!(batch.entries.len(), 0);
}

/// 标量主题在 CSS、JSON 与 TOML 下预热出相同的类型化值。
#[test]
fn scalar_theme_is_equivalent_across_three_adapters() {
    let css_src = r##":root { --color-bg-canvas: #FFFFFF; --space-3: 8dp; --opacity-4: 0.5; --motion-duration-fast: 90ms; --motion-easing-standard: cubic-bezier(0.2, 0.0, 0.0, 1.0); --font-ui: ["Inter", "sans-serif"]; }"##;
    let json_src = r##"{"color":{"bg":{"canvas":"#FFFFFF"}},"space":{"3":"8dp"},"opacity":{"4":0.5},"motion":{"duration":{"fast":"90ms"},"easing":{"standard":"cubic-bezier(0.2, 0.0, 0.0, 1.0)"}},"font":{"ui":["Inter","sans-serif"]}}"##;
    let toml_src = r##"
[color.bg]
canvas = "#FFFFFF"
[space]
"3" = "8dp"
[opacity]
"4" = 0.5
[motion.duration]
fast = "90ms"
[motion.easing]
standard = "cubic-bezier(0.2, 0.0, 0.0, 1.0)"
[font]
ui = ["Inter", "sans-serif"]
"##;
    let opacity = Token::<Number>::new("opacity.4");
    let duration = Token::<Duration>::new("motion.duration.fast");
    let easing = Token::<Easing>::new("motion.easing.standard");
    let build = |source: SourceToken| {
        TokenStore::new()
            .mount(source)
            .require(BG)
            .require(SPACE_3)
            .require(FONT_UI)
            .require(opacity)
            .require(duration)
            .require(easing)
            .prepare()
            .expect("theme must prepare")
    };
    let from_css = build(SourceToken::css_inline("css", "css", css_src));
    let from_json = build(SourceToken::json_inline("json", "json", json_src));
    let from_toml = build(SourceToken::toml_inline("toml", "toml", toml_src));
    assert_eq!(from_css.get(BG), from_json.get(BG));
    assert_eq!(from_css.get(BG), from_toml.get(BG));
    assert_eq!(from_css.get(SPACE_3), from_json.get(SPACE_3));
    assert_eq!(from_css.get(SPACE_3), from_toml.get(SPACE_3));
    assert_eq!(from_css.get(opacity), from_toml.get(opacity));
    assert_eq!(from_json.get(duration), from_toml.get(duration));
    assert_eq!(from_css.get(easing), from_toml.get(easing));
    assert_eq!(from_css.get(FONT_UI), from_json.get(FONT_UI));
    assert_eq!(from_css.get(FONT_UI), from_toml.get(FONT_UI));
}

/// 注释在 `var()` 内等效空白：变量名前、名称后与紧邻名称处都接受注释。
#[test]
fn comments_are_trivia_inside_var_references() {
    let source = r##":root {
        --space-3: 8dp;
        --before: var(/*c*/--space-3);
        --after: var(--space-3 /*c*/);
        --tight: var(--space-3/*c*/);
        --both: var( /*a*/ --space-3 /*b*/ );
    }"##;
    let snapshot = TokenStore::new()
        .mount(SourceToken::css_inline("theme", "theme", source))
        .require(SPACE_3)
        .require(Token::<Length>::new("before"))
        .require(Token::<Length>::new("after"))
        .require(Token::<Length>::new("tight"))
        .require(Token::<Length>::new("both"))
        .prepare()
        .expect("comments inside var() must be treated as trivia");
    for key in ["before", "after", "tight", "both"] {
        assert_eq!(snapshot.get(Token::<Length>::new(key)).dp(), 8.0, "{key}");
    }

    // 注释之后的回退值仍然被拒绝，错误带映射后的声明 key。
    let error = TokenStore::new()
        .mount(SourceToken::css_inline(
            "bad",
            "bad",
            ":root { --space-x: var(--space-3/*c*/, 16dp); }",
        ))
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Read);
    assert_eq!(error.key(), Some("space.x"));
    assert!(error.message().contains("fallback"));
}

/// 可选 UTF-8 BOM 在读取源文本时统一剥除；CSS 内嵌源与文件都成立，JSON/TOML 也一致。
#[test]
fn optional_utf8_bom_is_stripped_before_parsing() {
    // CSS 内嵌源。
    let css = format!(
        "{}:root {{ --space-3: 8dp; --color-bg-canvas: #FFFFFF; }}",
        '\u{feff}'
    );
    let snapshot = TokenStore::new()
        .mount(SourceToken::css_inline("bom", "bom", css))
        .require(SPACE_3)
        .require(BG)
        .prepare()
        .expect("CSS with a leading BOM must prepare");
    assert_eq!(snapshot.get(SPACE_3).dp(), 8.0);

    // BOM 被剥除后列号从 `:root` 重新从 1 开始，声明内的读取错误仍带 key 与位置。
    let error = TokenStore::new()
        .mount(SourceToken::css_inline(
            "bad",
            "bad",
            "\u{feff}:root {\n  --x: calc(1dp + 2dp);\n}\n",
        ))
        .require(Token::<Length>::new("x"))
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Read);
    assert_eq!(error.key(), Some("x"));
    assert_eq!(error.location(), Some("line 2, column 8"));

    // CSS 文件开头带 BOM。
    let path = std::env::temp_dir().join(format!(
        "gelv-token-bom-{}-{}.css",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    std::fs::write(&path, "\u{feff}:root { --space-3: 8dp; }").expect("temp file must be written");
    let snapshot = TokenStore::new()
        .mount(SourceToken::css_file("bom", &path))
        .require(SPACE_3)
        .prepare()
        .expect("CSS file with a leading BOM must prepare");
    let _ = std::fs::remove_file(&path);
    assert_eq!(snapshot.get(SPACE_3).dp(), 8.0);

    // JSON 与 TOML 内嵌源同样剥除 BOM。
    let json = format!("{}{{\"space\":{{\"3\":\"8dp\"}}}}", '\u{feff}');
    let snapshot = TokenStore::new()
        .mount(SourceToken::json_inline("bom", "bom", json))
        .require(SPACE_3)
        .prepare()
        .expect("JSON with a leading BOM must prepare");
    assert_eq!(snapshot.get(SPACE_3).dp(), 8.0);
    let toml = format!("{}space.3 = \"8dp\"\n", '\u{feff}');
    let snapshot = TokenStore::new()
        .mount(SourceToken::toml_inline("bom", "bom", toml))
        .require(SPACE_3)
        .prepare()
        .expect("TOML with a leading BOM must prepare");
    assert_eq!(snapshot.get(SPACE_3).dp(), 8.0);
}
