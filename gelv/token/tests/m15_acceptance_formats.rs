//! M1.5 独立验收（格式与三适配器部分）：JSON/TOML 形状、展平边界、等价源与多源覆盖。
#![allow(clippy::float_cmp)]
#![allow(clippy::needless_raw_string_hashes)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::doc_markdown)]

use gelv_token::{
    Color, Duration, Easing, Elevation, FontFamily, FontStack, FontWeight, Length, Number,
    ShadowLayer, SignedLength, SourceToken, Stage, TextStyle, Token, TokenError, TokenStore,
};

const TYPE_BODY: Token<TextStyle> = Token::new("type.body");
const TYPE_CODE: Token<TextStyle> = Token::new("type.code");
const RAISED: Token<Elevation> = Token::new("elevation.raised");
const FLAT: Token<Elevation> = Token::new("elevation.flat");
const FONT_UI: Token<FontStack> = Token::new("font.ui");
const FONT_MONO: Token<FontStack> = Token::new("font.mono");
const SPACE_3: Token<Length> = Token::new("space.3");
const COLOR_BG_RAISED: Token<Color> = Token::new("color.bg.raised");
const COLOR_BG_CANVAS: Token<Color> = Token::new("color.bg.canvas");
const COLOR_ALIAS: Token<Color> = Token::new("color.alias");
const COLOR_BORDER_SUBTLE: Token<Color> = Token::new("color.border.subtle");
const COLOR_SHADOW_CONTACT: Token<Color> = Token::new("color.shadow.contact");
const COLOR_SHADOW_AMBIENT: Token<Color> = Token::new("color.shadow.ambient");
const SHADOW_CONTACT: Token<ShadowLayer> = Token::new("shadow.contact.sm");
const SHADOW_AMBIENT: Token<ShadowLayer> = Token::new("shadow.ambient.sm");
const OPACITY_4: Token<Number> = Token::new("opacity.4");
const DURATION_FAST: Token<Duration> = Token::new("motion.duration.fast");
const EASING_STANDARD: Token<Easing> = Token::new("motion.easing.standard");
const OFFSET_X: Token<SignedLength> = Token::new("offset.x");
const SIZE_BODY: Token<Length> = Token::new("size.body");
const WEIGHT_BODY: Token<FontWeight> = Token::new("weight.body");
const LINE_BODY: Token<Length> = Token::new("line.body");
const TRACK_BODY: Token<SignedLength> = Token::new("track.body");

/// 内嵌 CSS 源，源标识固定为 `css`。
fn css(content: &str) -> SourceToken {
    SourceToken::css_inline("css", "css", content)
}

/// 内嵌 JSON 源，源标识固定为 `json`。
fn json(content: &str) -> SourceToken {
    SourceToken::json_inline("json", "json", content)
}

/// 内嵌 TOML 源，源标识固定为 `toml`。
fn toml(content: &str) -> SourceToken {
    SourceToken::toml_inline("toml", "toml", content)
}

/// 期望读取阶段失败，并核对源标识。
fn read_error(source: SourceToken, source_id: &str) -> TokenError {
    let error = TokenStore::new()
        .mount(source)
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Read, "{error}");
    assert_eq!(error.source(), Some(source_id), "{error}");
    error
}

/// 断言诊断对象的阶段、key、字段路径、期望类型与原始值摘要。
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

/// §3.5：JSON 读取阶段的错误形状、坏 key、重复 key 与非法对象。
#[test]
fn json_read_errors_cover_shape_syntax_and_keys() {
    let cases: &[(&str, &str, Option<&str>, Option<&str>)] = &[
        (
            r##"{"space":{"3":"8dp","3":"16dp"}}"##,
            "duplicate key `3`",
            None,
            Some("line "),
        ),
        (
            r##"{"space.3":"8dp","space":{"3":"16dp"}}"##,
            "duplicate token key",
            Some("space.3"),
            None,
        ),
        (
            r##"{"a":{"b":1},"a.b":2}"##,
            "duplicate token key",
            Some("a.b"),
            None,
        ),
        (
            "[1, 2]",
            "must have an object/table at the top level",
            None,
            None,
        ),
        (
            "\"just a string\"",
            "must have an object/table at the top level",
            None,
            None,
        ),
        (
            r##"{"$ref":"a.b"}"##,
            "cannot be a reference itself",
            None,
            None,
        ),
        (
            r##"{"$type":"elevation","shadow":[]}"##,
            "cannot be a typed value itself",
            None,
            None,
        ),
        (
            r##"{"x":null}"##,
            "null is not a token value",
            Some("x"),
            None,
        ),
        (
            r##"{"x":{"$type":1}}"##,
            "`$type` must be a string",
            Some("x"),
            None,
        ),
        (
            r##"{"x":{"$type":"TextStyle"}}"##,
            "lowercase type tag",
            Some("x"),
            None,
        ),
        (
            r##"{"x":{"$type":""}}"##,
            "lowercase type tag",
            Some("x"),
            None,
        ),
        (
            r##"{"x":{"$type":"text-style","$ref":"y"}}"##,
            "`$ref`",
            Some("x"),
            None,
        ),
        (
            r##"{"x":{"$ref":"y","extra":1}}"##,
            "only the `$ref` key",
            Some("x"),
            None,
        ),
        (
            r##"{"x":{"$ref":1}}"##,
            "`$ref` must be a string",
            Some("x"),
            None,
        ),
        (
            r##"{"Space":{"3":"8dp"}}"##,
            "invalid token key syntax",
            Some("Space.3"),
            None,
        ),
        (
            r##"{"space-3":"8dp"}"##,
            "invalid token key syntax",
            Some("space-3"),
            None,
        ),
        (
            r##"{"space":{"":"8dp"}}"##,
            "invalid token key syntax",
            Some("space."),
            None,
        ),
        (
            r##"{"space":{"3":"8dp"}} garbage"##,
            "invalid JSON",
            None,
            Some("line "),
        ),
        (
            r##"{"font":{"ui":["Inter"]},"type":{"body":{"$type":"text-style","font_family":{"$ref":"font.ui"},"font_size":"14dp","font_weight":400,"line_height":"22dp","tracking":"0dp","tracking":"1dp"}}}"##,
            "duplicate key `tracking`",
            None,
            Some("line "),
        ),
    ];
    for (content, expected_message, expected_key, location_prefix) in cases {
        let error = read_error(json(content), "json");
        assert!(
            error.message().contains(expected_message),
            "{content}: {:?} does not contain {expected_message:?}",
            error.message()
        );
        assert_eq!(error.key(), *expected_key, "{content}");
        match location_prefix {
            Some(prefix) => assert!(
                error
                    .location()
                    .is_some_and(|location| location.starts_with(prefix)),
                "{content}: {:?}",
                error.location()
            ),
            None => assert_eq!(error.location(), None, "{content}"),
        }
    }
}

/// §3.5：TOML 的重复 key、日期时间、坏 key 与重复字段都是读取错误。
#[test]
fn toml_read_errors_cover_duplicates_datetimes_and_keys() {
    let duplicate = "[space]\n\"3\" = \"8dp\"\n\"3\" = \"16dp\"\n";
    let error = read_error(toml(duplicate), "toml");
    assert!(
        error.message().contains("invalid TOML"),
        "{}",
        error.message()
    );
    assert!(
        error
            .location()
            .is_some_and(|location| location.starts_with("bytes ")),
        "{:?}",
        error.location()
    );

    let datetime = "num.x = 1979-05-27T07:32:00Z\n";
    let error = read_error(toml(datetime), "toml");
    assert!(
        error
            .message()
            .contains("TOML datetime values are not token values"),
        "{}",
        error.message()
    );
    assert_eq!(error.location(), None);

    let bad_key = "Space-3 = \"8dp\"\n";
    let error = read_error(toml(bad_key), "toml");
    assert!(error.message().contains("invalid token key syntax"));
    assert_eq!(error.key(), Some("Space-3"));

    let duplicate_field = "[font]\nui = [\"Inter\"]\n[type.body]\n\"$type\" = \"text-style\"\nfont_family = { \"$ref\" = \"font.ui\" }\nfont_size = \"14dp\"\nfont_weight = 400\nline_height = \"22dp\"\ntracking = \"0dp\"\ntracking = \"1dp\"\n";
    let error = read_error(toml(duplicate_field), "toml");
    assert!(
        error.message().contains("invalid TOML"),
        "{}",
        error.message()
    );
}

/// §3.5 / §9.10：`$type` 未知标签与字段内普通对象在预热阶段失败；缺 `$type` 时按普通对象展平。
#[test]
fn typed_objects_unknown_tags_and_flatten_boundaries() {
    let unknown = r##"{"color":{"bg":{"canvas":{"$type":"nope-style","a":1}}}}"##;
    let error = TokenStore::new()
        .mount(json(unknown))
        .require(COLOR_BG_CANVAS)
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Prepare,
        "color.bg.canvas",
        None,
        "Color",
        "nope-style with 1 field(s)",
    );
    assert!(error.message().contains("nope-style with 1 field(s)"));

    let nested_map = r##"{"font":{"ui":["Inter"]},"type":{"body":{"$type":"text-style","font_family":{"$ref":"font.ui"},"font_size":{"a":1},"font_weight":400,"line_height":"22dp","tracking":"0dp"}}}"##;
    let error = TokenStore::new()
        .mount(json(nested_map))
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
    assert!(error.message().contains("map with 1 entries"));

    // 漏写 `$type` 的 elevation 对象被展平成点分 key：复合 key 缺失按预热报，
    // 展平后的子 key 是普通 token。TextStyle 的字段名带下划线，漏写 `$type` 时
    // 展平即得到非法 key（读取错误），与 §3.5 表格里“预热 / type.body 缺失”的
    // 示例不一致；该契约矛盾已上报，这里只用字段名合法的 elevation 取证。
    let missing_type = r##"{"color":{"bg":{"raised":"#FFFFFF"}},"elevation":{"raised":{"shadow":[],"surface":{"$ref":"color.bg.raised"}}}}"##;
    let error = TokenStore::new()
        .mount(json(missing_type))
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.key(), Some("elevation.raised"));
    assert_eq!(error.expected_type(), Some("Elevation"));
    assert_eq!(error.field_path(), None);
    assert!(error.message().contains("required token is missing"));
    let flattened = TokenStore::new()
        .mount(json(missing_type))
        .require(Token::<Color>::new("elevation.raised.surface"))
        .prepare()
        .expect("the plain object must flatten to dotted keys");
    assert_eq!(
        flattened
            .get(Token::<Color>::new("elevation.raised.surface"))
            .r(),
        1.0
    );

    for source in [
        json(
            r##"{"font":{"ui":["Inter"]},"type":{"body":{"$type":"text-style","font_family":{"$ref":"font.ui"},"font_size":"14dp","font_weight":400,"line_height":"22dp","tracking":"0dp"}}}"##,
        ),
        css(
            r##":root { --font-ui: ["Inter"]; --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp); }"##,
        ),
    ] {
        let error = TokenStore::new()
            .mount(source)
            .require(Token::<Length>::new("type.body.font_size"))
            .prepare()
            .unwrap_err();
        assert_eq!(error.stage(), Stage::Prepare);
        assert_eq!(error.key(), Some("type.body.font_size"));
        assert!(error.message().contains("required token is missing"));
    }
}

/// §3.5：TOML 内联表、表数组与点分 key 等价；JSON 嵌套 `$ref` 可读。
#[test]
fn toml_inline_tables_table_arrays_and_dotted_keys_are_equivalent() {
    let inline_array = r##"
[color.bg]
raised = "#FFFFFF"
[color.shadow]
contact = "#0000001F"
[elevation.raised]
"$type" = "elevation"
surface = { "$ref" = "color.bg.raised" }
shadow = [ { "$type" = "shadow-layer", offset_x = "0dp", offset_y = "1dp", blur = "2dp", spread = "-2dp", color = { "$ref" = "color.shadow.contact" } } ]
"##;
    let array_of_tables = r##"
[color.bg]
raised = "#FFFFFF"
[color.shadow]
contact = "#0000001F"
[elevation.raised]
"$type" = "elevation"
surface = { "$ref" = "color.bg.raised" }
[[elevation.raised.shadow]]
"$type" = "shadow-layer"
offset_x = "0dp"
offset_y = "1dp"
blur = "2dp"
spread = "-2dp"
color = { "$ref" = "color.shadow.contact" }
"##;
    let css_form = r##":root { --color-bg-raised: #FFFFFF; --color-shadow-contact: #0000001F; --elevation-raised: elevation(shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: -2dp, color: var(--color-shadow-contact))], surface: var(--color-bg-raised)); }"##;
    let build = |source: SourceToken| {
        TokenStore::new()
            .mount(source)
            .require(RAISED)
            .prepare()
            .expect("equivalent forms must prepare")
    };
    let from_css = build(css(css_form));
    let from_inline = build(toml(inline_array));
    let from_tables = build(toml(array_of_tables));
    assert_eq!(from_css.get(RAISED), from_inline.get(RAISED));
    assert_eq!(from_css.get(RAISED), from_tables.get(RAISED));
    let raised = from_css.get(RAISED);
    assert_eq!(raised.shadow.len(), 1);
    assert_eq!(raised.shadow[0].spread.dp(), -2.0);

    let dotted = toml("space.3 = \"8dp\"\nmotion.duration.fast = \"90ms\"\n");
    let snapshot = TokenStore::new()
        .mount(dotted)
        .require(SPACE_3)
        .require(DURATION_FAST)
        .prepare()
        .expect("TOML dotted keys must map to the same token keys");
    assert_eq!(snapshot.get(SPACE_3).dp(), 8.0);
    assert_eq!(snapshot.get(DURATION_FAST).ms(), 90.0);

    let nested_ref =
        r##"{"color":{"alias":{"$ref":"color.bg.raised"},"bg":{"raised":"#010203"}}}"##;
    let snapshot = TokenStore::new()
        .mount(json(nested_ref))
        .require(COLOR_ALIAS)
        .require(COLOR_BG_RAISED)
        .prepare()
        .expect("a $ref nested in a plain object must resolve");
    assert_eq!(snapshot.get(COLOR_ALIAS), snapshot.get(COLOR_BG_RAISED));
}

/// §9.1：同一份完整主题用 CSS、JSON 与 TOML 表达，预热出完全相同的类型化值。
#[test]
fn rich_theme_is_equivalent_across_css_json_and_toml() {
    let css_text = r##"
:root {
    /* 复合值写在被引用 token 之前，覆盖前向引用；字段顺序也与声明顺序不同。 */
    --type-body: text-style(tracking: var(--track-body), line_height: var(--line-body), font_weight: var(--weight-body), font_size: var(--size-body), font_family: var(--font-ui));
    --type-code: text-style(font_family: var(--font-mono), font_size: 13dp, font_weight: 400, line_height: 20dp, tracking: 0dp);
    --elevation-raised: elevation(shadow: var(--shadow-list), surface: var(--color-alias), border: var(--color-border-subtle));
    --elevation-flat: elevation(shadow: [], surface: var(--color-bg-canvas));
    --shadow-list: [var(--shadow-contact-sm), var(--shadow-ambient-sm)];
    --shadow-contact-sm: shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact));
    --shadow-ambient-sm: shadow-layer(offset_x: -1dp, offset_y: 4dp, blur: 12dp, spread: -2dp, color: var(--color-shadow-ambient));
    --color-alias: var(--color-bg-raised);
    --color-bg-raised: #F8F8F8;
    --color-bg-canvas: #FFFFFF;
    --color-border-subtle: #00000014;
    --color-shadow-contact: #0000001F;
    --color-shadow-ambient: #00000014;
    --font-ui: ["Inter", "Noto Sans SC", "sans-serif"];
    --font-mono: ["JetBrains Mono", "Noto Sans SC", "monospace"];
    --size-body: 14dp;
    --weight-body: 400;
    --line-body: 22dp;
    --track-body: -0.25dp;
    --space-3: 8dp;
    --space-6: 24dp;
    --opacity-4: 0.5;
    --motion-duration-fast: 90ms;
    --motion-easing-standard: cubic-bezier(0.2, 0.0, 0.0, 1.0);
    --offset-x: -2dp;
}
"##;
    let json_text = r##"
{
  "type": {
    "body": {
      "$type": "text-style",
      "font_family": { "$ref": "font.ui" },
      "font_size": { "$ref": "size.body" },
      "font_weight": { "$ref": "weight.body" },
      "line_height": { "$ref": "line.body" },
      "tracking": { "$ref": "track.body" }
    },
    "code": {
      "$type": "text-style",
      "font_family": { "$ref": "font.mono" },
      "font_size": "13dp",
      "font_weight": 400,
      "line_height": "20dp",
      "tracking": "0dp"
    }
  },
  "elevation": {
    "raised": {
      "$type": "elevation",
      "shadow": { "$ref": "shadow.list" },
      "surface": { "$ref": "color.alias" },
      "border": { "$ref": "color.border.subtle" }
    },
    "flat": {
      "$type": "elevation",
      "shadow": [],
      "surface": { "$ref": "color.bg.canvas" }
    }
  },
  "shadow": {
    "list": [ { "$ref": "shadow.contact.sm" }, { "$ref": "shadow.ambient.sm" } ],
    "contact": {
      "sm": {
        "$type": "shadow-layer",
        "offset_x": "0dp",
        "offset_y": "1dp",
        "blur": "2dp",
        "spread": "0dp",
        "color": { "$ref": "color.shadow.contact" }
      }
    },
    "ambient": {
      "sm": {
        "$type": "shadow-layer",
        "offset_x": "-1dp",
        "offset_y": "4dp",
        "blur": "12dp",
        "spread": "-2dp",
        "color": { "$ref": "color.shadow.ambient" }
      }
    }
  },
  "color": {
    "alias": { "$ref": "color.bg.raised" },
    "bg": { "raised": "#F8F8F8", "canvas": "#FFFFFF" },
    "border": { "subtle": "#00000014" },
    "shadow": { "contact": "#0000001F", "ambient": "#00000014" }
  },
  "font": {
    "ui": ["Inter", "Noto Sans SC", "sans-serif"],
    "mono": ["JetBrains Mono", "Noto Sans SC", "monospace"]
  },
  "size.body": "14dp",
  "weight.body": 400,
  "line.body": "22dp",
  "track.body": "-0.25dp",
  "space": { "3": "8dp", "6": "24dp" },
  "opacity.4": 0.5,
  "motion": {
    "duration": { "fast": "90ms" },
    "easing": { "standard": "cubic-bezier(0.2, 0.0, 0.0, 1.0)" }
  },
  "offset.x": "-2dp"
}
"##;
    let toml_text = r##"
size.body = "14dp"
weight.body = 400
line.body = "22dp"
track.body = "-0.25dp"
offset.x = "-2dp"

[type.body]
"$type" = "text-style"
font_family = { "$ref" = "font.ui" }
font_size = { "$ref" = "size.body" }
font_weight = { "$ref" = "weight.body" }
line_height = { "$ref" = "line.body" }
tracking = { "$ref" = "track.body" }

[type.code]
"$type" = "text-style"
font_family = { "$ref" = "font.mono" }
font_size = "13dp"
font_weight = 400
line_height = "20dp"
tracking = "0dp"

[elevation.raised]
"$type" = "elevation"
shadow = { "$ref" = "shadow.list" }
surface = { "$ref" = "color.alias" }
border = { "$ref" = "color.border.subtle" }

[elevation.flat]
"$type" = "elevation"
shadow = []
surface = { "$ref" = "color.bg.canvas" }

[shadow]
list = [ { "$ref" = "shadow.contact.sm" }, { "$ref" = "shadow.ambient.sm" } ]

[shadow.contact.sm]
"$type" = "shadow-layer"
offset_x = "0dp"
offset_y = "1dp"
blur = "2dp"
spread = "0dp"
color = { "$ref" = "color.shadow.contact" }

[shadow.ambient.sm]
"$type" = "shadow-layer"
offset_x = "-1dp"
offset_y = "4dp"
blur = "12dp"
spread = "-2dp"
color = { "$ref" = "color.shadow.ambient" }

[color]
alias = { "$ref" = "color.bg.raised" }

[color.bg]
raised = "#F8F8F8"
canvas = "#FFFFFF"

[color.border]
subtle = "#00000014"

[color.shadow]
contact = "#0000001F"
ambient = "#00000014"

[font]
ui = ["Inter", "Noto Sans SC", "sans-serif"]
mono = ["JetBrains Mono", "Noto Sans SC", "monospace"]

[space]
"3" = "8dp"
"6" = "24dp"

[opacity]
"4" = 0.5

[motion.duration]
fast = "90ms"

[motion.easing]
standard = "cubic-bezier(0.2, 0.0, 0.0, 1.0)"
"##;
    let space_6 = Token::<Length>::new("space.6");
    let build = |source: SourceToken| {
        TokenStore::new()
            .mount(source)
            .require(TYPE_BODY)
            .require(TYPE_CODE)
            .require(RAISED)
            .require(FLAT)
            .require(SHADOW_CONTACT)
            .require(SHADOW_AMBIENT)
            .require(FONT_UI)
            .require(FONT_MONO)
            .require(COLOR_ALIAS)
            .require(COLOR_BG_RAISED)
            .require(COLOR_BG_CANVAS)
            .require(COLOR_BORDER_SUBTLE)
            .require(COLOR_SHADOW_CONTACT)
            .require(COLOR_SHADOW_AMBIENT)
            .require(SPACE_3)
            .require(space_6)
            .require(OPACITY_4)
            .require(DURATION_FAST)
            .require(EASING_STANDARD)
            .require(OFFSET_X)
            .require(SIZE_BODY)
            .require(WEIGHT_BODY)
            .require(LINE_BODY)
            .require(TRACK_BODY)
            .prepare()
            .expect("the rich theme must prepare")
    };
    let from_css = build(css(css_text));
    let from_json = build(json(json_text));
    let from_toml = build(toml(toml_text));
    macro_rules! same {
        ($token:expr) => {{
            let token = $token;
            assert_eq!(
                from_css.get(token),
                from_json.get(token),
                "CSS vs JSON: {}",
                token.key()
            );
            assert_eq!(
                from_css.get(token),
                from_toml.get(token),
                "CSS vs TOML: {}",
                token.key()
            );
        }};
    }
    same!(TYPE_BODY);
    same!(TYPE_CODE);
    same!(RAISED);
    same!(FLAT);
    same!(SHADOW_CONTACT);
    same!(SHADOW_AMBIENT);
    same!(FONT_UI);
    same!(FONT_MONO);
    same!(COLOR_ALIAS);
    same!(COLOR_BG_RAISED);
    same!(COLOR_BG_CANVAS);
    same!(COLOR_BORDER_SUBTLE);
    same!(COLOR_SHADOW_CONTACT);
    same!(COLOR_SHADOW_AMBIENT);
    same!(SPACE_3);
    same!(space_6);
    same!(OPACITY_4);
    same!(DURATION_FAST);
    same!(EASING_STANDARD);
    same!(OFFSET_X);
    same!(SIZE_BODY);
    same!(WEIGHT_BODY);
    same!(LINE_BODY);
    same!(TRACK_BODY);

    // 显式核对语义值，避免三份写法同时出错仍被判等价。
    let body = from_css.get(TYPE_BODY);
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
    assert_eq!(body.tracking.dp(), -0.25);
    assert_eq!(from_css.get(TYPE_CODE).font_family, from_css.get(FONT_MONO));

    let raised = from_css.get(RAISED);
    assert_eq!(raised.shadow.len(), 2);
    assert_eq!(raised.shadow[0], from_css.get(SHADOW_CONTACT));
    assert_eq!(raised.shadow[1], from_css.get(SHADOW_AMBIENT));
    assert_eq!(raised.shadow[0].offset_y.dp(), 1.0);
    assert_eq!(raised.shadow[0].blur.dp(), 2.0);
    assert_eq!(raised.shadow[1].offset_x.dp(), -1.0);
    assert_eq!(raised.shadow[1].offset_y.dp(), 4.0);
    assert_eq!(raised.shadow[1].blur.dp(), 12.0);
    assert_eq!(raised.shadow[1].spread.dp(), -2.0);
    assert_eq!(raised.surface, from_css.get(COLOR_BG_RAISED));
    assert_eq!(raised.surface, from_css.get(COLOR_ALIAS));
    assert_eq!(raised.border, Some(from_css.get(COLOR_BORDER_SUBTLE)));
    assert_eq!(from_css.get(COLOR_SHADOW_CONTACT).a(), 31.0 / 255.0);
    assert_eq!(from_css.get(COLOR_SHADOW_AMBIENT).a(), 20.0 / 255.0);

    let flat = from_css.get(FLAT);
    assert_eq!(flat.shadow.len(), 0);
    assert_eq!(flat.border, None);
    assert_eq!(flat.surface, from_css.get(COLOR_BG_CANVAS));

    assert_eq!(from_css.get(SPACE_3).dp(), 8.0);
    assert_eq!(from_css.get(space_6).dp(), 24.0);
    assert_eq!(from_css.get(OPACITY_4).get(), 0.5);
    assert_eq!(from_css.get(DURATION_FAST).ms(), 90.0);
    let easing = from_css.get(EASING_STANDARD);
    assert_eq!(
        (easing.x1(), easing.y1(), easing.x2(), easing.y2()),
        (0.2, 0.0, 0.0, 1.0)
    );
    assert_eq!(from_css.get(OFFSET_X).dp(), -2.0);
}

/// §3.2 / §9.3：跨格式多源覆盖在原始值层发生，之后才统一解析引用并转换。
#[test]
fn overrides_apply_last_wins_across_formats_before_resolution() {
    let base = css(r##"
:root {
    --space-3: 8dp;
    --color-bg-raised: #111111;
    --color-alias: var(--color-bg-raised);
    --color-shadow-contact: #0000001F;
    --shadow-contact: shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact));
    --elevation-raised: elevation(shadow: [var(--shadow-contact)], surface: var(--color-alias));
    --font-ui: ["Inter"];
    --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp);
}
"##);
    let middle = json(
        r##"{"space":{"3":"12dp"},"color":{"bg":{"raised":"#222222"},"shadow":{"contact":"#FFFFFF"}},"font":{"ui":["Overridden UI","sans-serif"]}}"##,
    );
    let last = toml(
        r##"
[color.bg]
raised = "#333333"

[shadow]
contact = { "$type" = "shadow-layer", offset_x = "1dp", offset_y = "2dp", blur = "3dp", spread = "-1dp", color = { "$ref" = "color.shadow.contact" } }
"##,
    );
    let shadow_contact = Token::<ShadowLayer>::new("shadow.contact");
    let snapshot = TokenStore::new()
        .mount(base)
        .mount(middle)
        .mount(last)
        .require(SPACE_3)
        .require(COLOR_BG_RAISED)
        .require(COLOR_ALIAS)
        .require(shadow_contact)
        .require(RAISED)
        .require(FONT_UI)
        .require(TYPE_BODY)
        .prepare()
        .expect("cross-format overrides are legal and must prepare");

    // 后挂载覆盖先挂载。
    assert_eq!(snapshot.get(SPACE_3).dp(), 12.0);
    assert_eq!(
        snapshot.get(COLOR_BG_RAISED).r(),
        f64::from(0x33_u8) / 255.0
    );
    assert_eq!(snapshot.get(COLOR_ALIAS), snapshot.get(COLOR_BG_RAISED));
    // 别名与字段引用追到覆盖后的最终值：surface 经 color.alias 得到 TOML 的 #333333。
    let raised = snapshot.get(RAISED);
    assert_eq!(raised.surface, snapshot.get(COLOR_BG_RAISED));
    assert_eq!(raised.surface.r(), f64::from(0x33_u8) / 255.0);
    assert_eq!(raised.border, None);
    assert_eq!(raised.shadow.len(), 1);
    // shadow.contact 被 TOML 源整体覆盖；其 color 字段又指向被 JSON 源覆盖的 color.shadow.contact。
    assert_eq!(raised.shadow[0], snapshot.get(shadow_contact));
    assert_eq!(raised.shadow[0].offset_x.dp(), 1.0);
    assert_eq!(raised.shadow[0].offset_y.dp(), 2.0);
    assert_eq!(raised.shadow[0].blur.dp(), 3.0);
    assert_eq!(raised.shadow[0].spread.dp(), -1.0);
    assert_eq!(raised.shadow[0].color.a(), 1.0);
    // type.body 的字体角色引用追到 JSON 源覆盖后的 font.ui。
    let body = snapshot.get(TYPE_BODY);
    let families: Vec<&str> = body
        .font_family
        .families()
        .iter()
        .map(FontFamily::name)
        .collect();
    assert_eq!(families, vec!["Overridden UI", "sans-serif"]);
    assert_eq!(snapshot.get(FONT_UI), body.font_family);
}

/// §9.2：嵌套对象与点分 key 等价，JSON 与 TOML 都如此。
#[test]
fn nested_objects_and_dotted_keys_flatten_to_the_same_tokens() {
    let json_nested =
        r##"{"space":{"3":"8dp"},"opacity":{"4":0.5},"font":{"ui":["Inter","sans-serif"]}}"##;
    let json_dotted = r##"{"space.3":"8dp","opacity.4":0.5,"font.ui":["Inter","sans-serif"]}"##;
    let toml_nested = "[space]\n\"3\" = \"8dp\"\n[opacity]\n\"4\" = 0.5\n[font]\nui = [\"Inter\", \"sans-serif\"]\n";
    let toml_dotted = "space.3 = \"8dp\"\nopacity.4 = 0.5\nfont.ui = [\"Inter\", \"sans-serif\"]\n";
    let build = |source: SourceToken| {
        TokenStore::new()
            .mount(source)
            .require(SPACE_3)
            .require(OPACITY_4)
            .require(FONT_UI)
            .prepare()
            .expect("both spellings must prepare")
    };
    let nested_json = build(json(json_nested));
    let dotted_json = build(json(json_dotted));
    let nested_toml = build(toml(toml_nested));
    let dotted_toml = build(toml(toml_dotted));
    for other in [&dotted_json, &nested_toml, &dotted_toml] {
        assert_eq!(nested_json.get(SPACE_3), other.get(SPACE_3));
        assert_eq!(nested_json.get(OPACITY_4), other.get(OPACITY_4));
        assert_eq!(nested_json.get(FONT_UI), other.get(FONT_UI));
    }
    assert_eq!(nested_json.get(SPACE_3).dp(), 8.0);
    assert_eq!(nested_json.get(OPACITY_4).get(), 0.5);
}
