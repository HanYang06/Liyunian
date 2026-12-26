//! 复合值、嵌套引用与字段路径错误的契约测试（tokens.md §3.5–§3.7、§9）。
#![allow(clippy::float_cmp)]
#![allow(clippy::needless_raw_string_hashes)]
#![allow(clippy::too_many_lines)]

use gelv_token::{
    Color, Elevation, FontFamily, FontStack, Length, ShadowLayer, SourceToken, Stage, TextStyle,
    Token, TokenStore,
};

const TYPE_BODY: Token<TextStyle> = Token::new("type.body");
const RAISED: Token<Elevation> = Token::new("elevation.raised");
const FLAT: Token<Elevation> = Token::new("elevation.flat");
const SHADOW_CONTACT: Token<ShadowLayer> = Token::new("shadow.contact.sm");
const FONT_UI: Token<FontStack> = Token::new("font.ui");
const BG_RAISED: Token<Color> = Token::new("color.bg.raised");
const SPACE_3: Token<Length> = Token::new("space.3");

/// 内嵌 CSS 源。
fn css(content: &str) -> SourceToken {
    SourceToken::css_inline("theme", "inline-css", content)
}

/// 内嵌 JSON 源。
fn json(content: &str) -> SourceToken {
    SourceToken::json_inline("theme", "inline-json", content)
}

/// 内嵌 TOML 源。
fn toml(content: &str) -> SourceToken {
    SourceToken::toml_inline("theme", "inline-toml", content)
}

/// 同一份主题的 CSS 写法；复合值写在被引用角色之前，覆盖前向引用。
const EQUIV_CSS: &str = r##"
:root {
    --type-body: text-style(
        font_family: var(--font-ui),
        font_size: 14dp,
        font_weight: 400,
        line_height: 22dp,
        tracking: -0.5dp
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
    --color-bg-raised: #F8F8F8;
    --color-border-subtle: #00000014;
    --color-shadow-contact: #0000001F;
    --color-shadow-ambient: #00000014;
}
"##;

/// 同一份主题的 JSON 等价写法。
const EQUIV_JSON: &str = r##"
{
  "font": { "ui": ["Inter", "Noto Sans SC", "sans-serif"] },
  "color": {
    "bg": { "raised": "#F8F8F8" },
    "border": { "subtle": "#00000014" },
    "shadow": { "contact": "#0000001F", "ambient": "#00000014" }
  },
  "type": {
    "body": {
      "$type": "text-style",
      "font_family": { "$ref": "font.ui" },
      "font_size": "14dp",
      "font_weight": 400,
      "line_height": "22dp",
      "tracking": "-0.5dp"
    }
  },
  "elevation": {
    "raised": {
      "$type": "elevation",
      "shadow": [
        { "$type": "shadow-layer", "offset_x": "0dp", "offset_y": "1dp", "blur": "2dp", "spread": "0dp", "color": { "$ref": "color.shadow.contact" } },
        { "$type": "shadow-layer", "offset_x": "0dp", "offset_y": "4dp", "blur": "12dp", "spread": "-2dp", "color": { "$ref": "color.shadow.ambient" } }
      ],
      "surface": { "$ref": "color.bg.raised" },
      "border": { "$ref": "color.border.subtle" }
    }
  }
}
"##;

/// 同一份主题的 TOML 等价写法；用 TOML 的表数组表示阴影列表。
const EQUIV_TOML: &str = r##"
[font]
ui = ["Inter", "Noto Sans SC", "sans-serif"]

[color.bg]
raised = "#F8F8F8"

[color.border]
subtle = "#00000014"

[color.shadow]
contact = "#0000001F"
ambient = "#00000014"

[type.body]
"$type" = "text-style"
font_family = { "$ref" = "font.ui" }
font_size = "14dp"
font_weight = 400
line_height = "22dp"
tracking = "-0.5dp"

[elevation.raised]
"$type" = "elevation"
surface = { "$ref" = "color.bg.raised" }
border = { "$ref" = "color.border.subtle" }

[[elevation.raised.shadow]]
"$type" = "shadow-layer"
offset_x = "0dp"
offset_y = "1dp"
blur = "2dp"
spread = "0dp"
color = { "$ref" = "color.shadow.contact" }

[[elevation.raised.shadow]]
"$type" = "shadow-layer"
offset_x = "0dp"
offset_y = "4dp"
blur = "12dp"
spread = "-2dp"
color = { "$ref" = "color.shadow.ambient" }
"##;

/// 用一份源构建并返回三个复合值的快照。
fn build_snapshot(source: SourceToken) -> gelv_token::ThemeSnapshot {
    TokenStore::new()
        .mount(source)
        .require(TYPE_BODY)
        .require(RAISED)
        .require(FONT_UI)
        .require(BG_RAISED)
        .prepare()
        .expect("theme must prepare")
}

/// CSS、JSON 与 TOML 的等价复合值主题预热出相同的类型化值。
#[test]
fn css_json_and_toml_composites_are_equivalent() {
    let from_css = build_snapshot(css(EQUIV_CSS));
    let from_json = build_snapshot(json(EQUIV_JSON));
    let from_toml = build_snapshot(toml(EQUIV_TOML));
    assert_eq!(from_css.get(TYPE_BODY), from_json.get(TYPE_BODY));
    assert_eq!(from_css.get(TYPE_BODY), from_toml.get(TYPE_BODY));
    assert_eq!(from_css.get(RAISED), from_json.get(RAISED));
    assert_eq!(from_css.get(RAISED), from_toml.get(RAISED));
    assert_eq!(from_css.get(FONT_UI), from_toml.get(FONT_UI));
    assert_eq!(from_css.get(BG_RAISED), from_json.get(BG_RAISED));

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
    assert_eq!(body.tracking.dp(), -0.5);

    let elevation = from_css.get(RAISED);
    assert_eq!(elevation.shadow.len(), 2);
    assert_eq!(elevation.shadow[0].offset_x.dp(), 0.0);
    assert_eq!(elevation.shadow[0].offset_y.dp(), 1.0);
    assert_eq!(elevation.shadow[0].blur.dp(), 2.0);
    assert_eq!(elevation.shadow[1].spread.dp(), -2.0);
    assert_eq!(elevation.shadow[0].color.a(), f64::from(0x1F_u8) / 255.0);
    assert_eq!(elevation.surface, from_css.get(BG_RAISED));
    assert!(elevation.border.is_some());
}

/// 复合值字段与列表项里的引用前向、后向都能解析；跨源别名追到覆盖后的值。
#[test]
fn composite_fields_and_list_items_follow_references_across_sources() {
    let base = css(r##"
:root {
    --shadow-contact-sm: shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact));
    --shadow-ambient-sm: shadow-layer(offset_x: 0dp, offset_y: 4dp, blur: 12dp, spread: -2dp, color: var(--color-shadow-ambient));
    --shadow-layers: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact)), var(--shadow-ambient-sm)];
    --elevation-raised: elevation(shadow: var(--shadow-layers), surface: var(--color-alias));
    --color-alias: var(--color-bg-raised);
    --color-bg-raised: #111111;
    --color-shadow-contact: #0000001F;
    --color-shadow-ambient: #00000014;
}
"##);
    let overlay = css(r##":root { --color-bg-raised: #222222; }"##);
    let snapshot = TokenStore::new()
        .mount(base)
        .mount(overlay)
        .require(RAISED)
        .require(SHADOW_CONTACT)
        .require(BG_RAISED)
        .prepare()
        .expect("references must resolve forward, backward and across sources");
    let elevation = snapshot.get(RAISED);
    assert_eq!(elevation.shadow.len(), 2);
    assert_eq!(elevation.shadow[0], snapshot.get(SHADOW_CONTACT));
    assert_eq!(elevation.shadow[1].offset_y.dp(), 4.0);
    // surface 经 color.alias 追到被后挂载源覆盖后的 color.bg.raised。
    assert_eq!(elevation.surface, snapshot.get(BG_RAISED));
    assert_eq!(snapshot.get(BG_RAISED).r(), f64::from(0x22_u8) / 255.0);
}

/// 字体角色可以经引用链解析；shadow 列表项可以引用独立的 shadow-layer token。
#[test]
fn font_chain_and_shadow_layer_tokens_resolve() {
    let source = css(r##"
:root {
    --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp);
    --font-ui: var(--font-primary);
    --font-primary: ["Inter", "sans-serif"];
}
"##);
    let snapshot = TokenStore::new()
        .mount(source)
        .require(TYPE_BODY)
        .prepare()
        .expect("font chain must resolve");
    let body = snapshot.get(TYPE_BODY);
    let names: Vec<&str> = body
        .font_family
        .families()
        .iter()
        .map(FontFamily::name)
        .collect();
    assert_eq!(names, vec!["Inter", "sans-serif"]);
}

/// flat 允许空阴影列表并省略 border；省略 border 转换成 `None`。
#[test]
fn flat_elevation_has_empty_shadow_and_no_border() {
    let source = css(
        r##":root { --color-bg-raised: #FFFFFF; --elevation-flat: elevation(shadow: [], surface: var(--color-bg-raised)); }"##,
    );
    let snapshot = TokenStore::new()
        .mount(source)
        .require(FLAT)
        .prepare()
        .expect("flat elevation must prepare");
    let flat = snapshot.get(FLAT);
    assert_eq!(flat.shadow.len(), 0);
    assert_eq!(flat.border, None);
    assert_eq!(flat.surface.r(), 1.0);
}

/// 缺少必需字段：key、字段路径、原始值摘要与位置一起报出。
#[test]
fn missing_field_reports_key_path_and_raw_summary() {
    let source = css(r##"
:root {
    --font-ui: ["Inter"];
    --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp);
}
"##);
    let error = TokenStore::new()
        .mount(source)
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.key(), Some("type.body"));
    assert_eq!(error.field_path(), Some("tracking"));
    assert_eq!(error.expected_type(), Some("TextStyle"));
    assert_eq!(error.raw_summary(), Some("text-style with 4 field(s)"));
    assert!(
        error
            .message()
            .contains("missing required field `tracking`")
    );
    assert_eq!(error.source(), Some("theme"));
    assert_eq!(error.location(), Some("line 4, column 5"));
}

/// 未知字段按字段路径报错，未知字段优先于缺失字段检查。
#[test]
fn unknown_field_reports_its_path() {
    let source = css(r##"
:root {
    --font-ui: ["Inter"];
    --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, extra: 1);
}
"##);
    let error = TokenStore::new()
        .mount(source)
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.field_path(), Some("extra"));
    assert!(error.message().contains("unknown field `extra`"));

    let source = css(
        r##":root { --font-ui: ["Inter"]; --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp, extra: 1); }"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_eq!(error.field_path(), Some("extra"));
}

/// 字段类型不符、`$type` 不符、列表项或列表本身形状不符都在对应路径报错。
#[test]
fn field_and_nested_type_mismatches_report_field_paths() {
    // 字段类型不符：长度单位错误。
    let source = css(
        r##":root { --font-ui: ["Inter"]; --type-body: text-style(font_family: var(--font-ui), font_size: 14px, font_weight: 400, line_height: 22dp, tracking: 0dp); }"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.key(), Some("type.body"));
    assert_eq!(error.field_path(), Some("font_size"));
    assert!(error.message().contains("`dp` unit"));

    // 字重必须是数字。
    let source = css(
        r##":root { --font-ui: ["Inter"]; --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: "400", line_height: 22dp, tracking: 0dp); }"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_eq!(error.field_path(), Some("font_weight"));

    // 嵌套阴影层的 blur 必须非负。
    let source = css(
        r##":root { --color-shadow-contact: #0000001F; --color-bg-raised: #FFFFFF; --elevation-raised: elevation(shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: -1dp, spread: 0dp, color: var(--color-shadow-contact))], surface: var(--color-bg-raised)); }"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.field_path(), Some("shadow[0].blur"));
    assert_eq!(error.key(), Some("elevation.raised"));
    assert!(error.message().contains("must not be negative"));

    // 列表项不是 shadow-layer 复合值。
    let source = css(
        r##":root { --color-shadow-contact: #0000001F; --color-bg-raised: #FFFFFF; --elevation-raised: elevation(shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact)), 8dp], surface: var(--color-bg-raised)); }"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.field_path(), Some("shadow[1]"));
    assert!(error.message().contains("expected a `shadow-layer` value"));

    // shadow 字段不是列表。
    let source = css(
        r##":root { --color-shadow-contact: #0000001F; --color-bg-raised: #FFFFFF; --elevation-raised: elevation(shadow: shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--color-shadow-contact)), surface: var(--color-bg-raised)); }"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.field_path(), Some("shadow"));
    assert!(error.message().contains("expected a list"));

    // 根类型标签不符：路径为空，消息给出期望标签与实际标签。
    let source = css(
        r##":root { --font-ui: ["Inter"]; --color-bg-raised: #FFFFFF; --type-body: elevation(shadow: [], surface: var(--color-bg-raised)); }"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.field_path(), None);
    assert_eq!(error.raw_summary(), Some("elevation with 2 field(s)"));
    assert!(
        error
            .message()
            .contains("expected a `text-style` value, got typed value `elevation`")
    );

    // JSON 列表项缺少 `$type`：字段路径指向列表项。
    let source = json(
        r##"{"color":{"bg":{"raised":"#FFFFFF"},"shadow":{"contact":"#0000001F"}},"elevation":{"raised":{"$type":"elevation","shadow":[{"offset_x":"0dp","offset_y":"1dp","blur":"2dp","spread":"0dp","color":{"$ref":"color.shadow.contact"}}],"surface":{"$ref":"color.bg.raised"}}}}"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.field_path(), Some("shadow[0]"));
    assert!(
        error
            .message()
            .contains("expected a `shadow-layer` value, got map with 5 entries")
    );
}

/// 语义角色字段只接受引用；引用目标的值必须能按字段类型转换。
#[test]
fn semantic_role_fields_require_references_of_the_right_type() {
    // 字体角色字段内联字面量被拒绝。
    let source = css(
        r##":root { --type-body: text-style(font_family: "Inter", font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp); }"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_eq!(error.field_path(), Some("font_family"));
    assert!(error.message().contains("must reference a token"));

    // 阴影颜色、surface 与 border 不能内联色值。
    let source = css(
        r##":root { --color-bg-raised: #FFFFFF; --elevation-raised: elevation(shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: #0000001F)], surface: var(--color-bg-raised), border: #00000014); }"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.field_path(), Some("shadow[0].color"));
    assert!(error.message().contains("must reference a token"));

    let source = css(r##":root { --elevation-raised: elevation(shadow: [], surface: #FFFFFF); }"##);
    let error = TokenStore::new()
        .mount(source)
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.field_path(), Some("surface"));
    assert!(error.message().contains("must reference a token"));

    let source = css(
        r##":root { --color-bg-raised: #FFFFFF; --elevation-raised: elevation(shadow: [], surface: var(--color-bg-raised), border: #00000014); }"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.field_path(), Some("border"));

    // 引用目标类型不符：font_family 指向长度，surface 指向字体栈。
    let source = css(
        r##":root { --space-3: 8dp; --type-body: text-style(font_family: var(--space-3), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp); }"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.field_path(), Some("font_family"));
    assert!(error.message().contains("FontStack"));

    let source = css(
        r##":root { --font-ui: ["Inter"]; --elevation-raised: elevation(shadow: [], surface: var(--font-ui)); }"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.field_path(), Some("surface"));
    assert!(error.message().contains("expected a hex color string"));

    // 引用目标缺失属于合并阶段错误，带字段路径与根 key。
    let source = css(
        r##":root { --elevation-raised: elevation(shadow: [], surface: var(--color-missing)); }"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Merge);
    assert_eq!(error.key(), Some("elevation.raised"));
    assert_eq!(error.field_path(), Some("surface"));
    assert_eq!(error.raw_summary(), Some("elevation with 2 field(s)"));
    assert!(
        error
            .message()
            .contains("reference target `color.missing` is missing")
    );
    assert!(error.message().contains("reached from `elevation.raised`"));
    assert_eq!(error.source(), Some("theme"));
    assert_eq!(error.location(), Some("line 1, column 9"));

    // JSON 字段里的非法引用目标 key。
    let source = json(
        r##"{"elevation":{"raised":{"$type":"elevation","shadow":[],"surface":{"$ref":"Bad.Key"}}}}"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Merge);
    assert_eq!(error.field_path(), Some("surface"));
    assert!(error.message().contains("not a valid token key"));
}

/// 字段内的引用链成环时，错误带根 key 与字段路径，消息列出 key 链。
#[test]
fn nested_reference_cycles_are_rejected_with_field_paths() {
    let source = css(r##"
:root {
    --font-ui: var(--font-alt);
    --font-alt: var(--font-ui);
    --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp);
}
"##);
    let error = TokenStore::new()
        .mount(source)
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Merge);
    assert_eq!(error.key(), Some("type.body"));
    assert_eq!(error.field_path(), Some("font_family"));
    assert!(
        error
            .message()
            .contains("reference cycle: font.ui -> font.alt -> font.ui")
    );
    assert_eq!(error.raw_summary(), Some("text-style with 5 field(s)"));

    // 阴影列表项引用回正在转换的 elevation 本身：活动解析栈能发现这个环。
    let source = css(
        r##":root { --color-bg-raised: #FFFFFF; --elevation-raised: elevation(shadow: [var(--elevation-raised)], surface: var(--color-bg-raised)); }"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Merge);
    assert_eq!(error.key(), Some("elevation.raised"));
    assert_eq!(error.field_path(), Some("shadow[0]"));
    assert!(
        error
            .message()
            .contains("reference cycle: elevation.raised -> elevation.raised")
    );

    // 活动栈前缀与字段引用链组成完整环：elevation.raised -> shadow.a -> elevation.raised。
    let source = css(r##":root {
            --color-bg-raised: #FFFFFF;
            --shadow-a: shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--elevation-raised));
            --elevation-raised: elevation(shadow: [var(--shadow-a)], surface: var(--color-bg-raised));
        }"##);
    let error = TokenStore::new()
        .mount(source)
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Merge);
    assert_eq!(error.key(), Some("elevation.raised"));
    assert_eq!(error.field_path(), Some("shadow[0].color"));
    assert!(
        error
            .message()
            .contains("reference cycle: elevation.raised -> shadow.a -> elevation.raised"),
        "{}",
        error.message()
    );

    // 顶层别名环仍然是合并阶段错误，字段路径为空。
    let source = css(
        r##":root { --elevation-raised: var(--elevation-alias); --elevation-alias: var(--elevation-raised); }"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Merge);
    assert_eq!(error.key(), Some("elevation.raised"));
    assert_eq!(error.field_path(), None);
    assert!(
        error
            .message()
            .contains("reference cycle: elevation.raised -> elevation.alias -> elevation.raised")
    );
}

/// `FontStack` 的校验规则与条目下标路径。
#[test]
fn font_stack_validation_and_error_paths() {
    let cases: &[(&str, Option<&str>, &str)] = &[
        (r##":root { --font-ui: "Inter"; }"##, None, "FontStack"),
        (
            r##":root { --font-ui: []; }"##,
            None,
            "at least one font family",
        ),
        (
            r##":root { --font-ui: ["Inter", ""]; }"##,
            Some("[1]"),
            "must not be empty",
        ),
        (
            r##":root { --font-ui: ["Inter", "  "]; }"##,
            Some("[1]"),
            "must not be empty",
        ),
        (
            r##":root { --font-ui: ["Inter", "Inter"]; }"##,
            Some("[1]"),
            "duplicate font family `Inter`",
        ),
        (
            r##":root { --font-ui: ["Inter", 4]; }"##,
            Some("[1]"),
            "font family name strings",
        ),
    ];
    for (source, path, expected) in cases {
        let error = TokenStore::new()
            .mount(css(source))
            .require(FONT_UI)
            .prepare()
            .unwrap_err();
        assert_eq!(error.stage(), Stage::Prepare, "{source}");
        assert_eq!(error.key(), Some("font.ui"), "{source}");
        assert_eq!(error.field_path(), *path, "{source}");
        assert_eq!(error.expected_type(), Some("FontStack"), "{source}");
        assert!(
            error.message().contains(expected),
            "{source}: {}",
            error.message()
        );
    }

    // 字体角色字段引用带坏条目的 FontStack 时，路径带字段前缀与条目下标。
    let source = css(
        r##":root { --font-ui: ["Inter", ""]; --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp); }"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.key(), Some("type.body"));
    assert_eq!(error.field_path(), Some("font_family[1]"));
    assert!(error.message().contains("must not be empty"));
    assert!(
        error
            .message()
            .contains("after resolving references to `font.ui`")
    );
}

/// 普通嵌套对象仍展平；带 `$type` 的复合对象成为整个值；缺少 `$type` 时需求 key 缺失。
#[test]
fn json_and_toml_flatten_plain_objects_but_keep_typed_values() {
    // 带 `$type` 的对象不展平：type.body 是一个完整的复合 token。
    let source = json(
        r##"{"font":{"ui":["Inter"]},"type":{"body":{"$type":"text-style","font_family":{"$ref":"font.ui"},"font_size":"14dp","font_weight":400,"line_height":"22dp","tracking":"0dp"}}}"##,
    );
    let snapshot = TokenStore::new()
        .mount(source)
        .require(TYPE_BODY)
        .prepare()
        .expect("typed object must stay whole");
    assert_eq!(snapshot.get(TYPE_BODY).font_size.dp(), 14.0);

    // 漏写 `$type` 的 text-style 按普通对象展平，font_family 变成含下划线的非法 key，读取阶段失败。
    let source = json(
        r##"{"font":{"ui":["Inter"]},"type":{"body":{"font_family":{"$ref":"font.ui"},"font_size":"14dp","font_weight":400,"line_height":"22dp","tracking":"0dp"}}}"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Read);
    assert_eq!(error.key(), Some("type.body.font_family"));
    assert!(error.message().contains("invalid token key syntax"));
    assert_eq!(error.source(), Some("theme"));

    // 漏写 `$type` 的 elevation 展平出的 key 都合法，但需求句柄指向的复合 key 不存在，预热报缺失。
    let source = json(
        r##"{"color":{"bg":{"raised":"#FFFFFF"}},"elevation":{"raised":{"shadow":[],"surface":{"$ref":"color.bg.raised"}}}}"##,
    );
    let error = TokenStore::new()
        .mount(source)
        .require(RAISED)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.key(), Some("elevation.raised"));
    assert_eq!(error.expected_type(), Some("Elevation"));
    assert!(error.message().contains("required token is missing"));

    // TOML 的普通表同样展平；带 `$type` 的表保持复合值。
    let source = toml(
        r##"
[space]
"3" = "8dp"

[elevation.flat]
"$type" = "elevation"
shadow = []
surface = { "$ref" = "color.bg.canvas" }

[color.bg]
canvas = "#FFFFFF"
"##,
    );
    let snapshot = TokenStore::new()
        .mount(source)
        .require(SPACE_3)
        .require(FLAT)
        .prepare()
        .expect("TOML typed table must prepare");
    assert_eq!(snapshot.get(SPACE_3).dp(), 8.0);
    assert_eq!(snapshot.get(FLAT).shadow.len(), 0);
}

/// JSON/TOML 的 `$type`/`$ref` 对象形状不合法时是读取错误，并带上已展平的 key。
#[test]
fn malformed_typed_and_reference_objects_fail_reading() {
    let cases: &[(&str, &str, Option<&str>)] = &[
        (
            r##"{"x":{"$type":1}}"##,
            "`$type` must be a string",
            Some("x"),
        ),
        (
            r##"{"x":{"$type":"TextStyle"}}"##,
            "lowercase type tag",
            Some("x"),
        ),
        (
            r##"{"x":{"$type":"text-style","$ref":"y"}}"##,
            "`$ref`",
            Some("x"),
        ),
        (
            r##"{"$type":"elevation","shadow":[]}"##,
            "typed value itself",
            None,
        ),
        (
            r##"{"x":{"$ref":1}}"##,
            "`$ref` must be a string",
            Some("x"),
        ),
        (
            r##"{"x":{"$ref":"y","extra":1}}"##,
            "only the `$ref` key",
            Some("x"),
        ),
        (
            r##"{"a":{"b":{"$ref":1}}}"##,
            "`$ref` must be a string",
            Some("a.b"),
        ),
    ];
    for (content, expected, expected_key) in cases {
        let error = TokenStore::new()
            .mount(json(content))
            .require(TYPE_BODY)
            .prepare()
            .unwrap_err();
        assert_eq!(error.stage(), Stage::Read, "{content}");
        assert_eq!(error.key(), *expected_key, "{content}");
        assert!(
            error.message().contains(expected),
            "{content}: {}",
            error.message()
        );
    }
}

/// 顶层别名可以指向复合 token；解析后得到同一个值。
#[test]
fn top_level_alias_to_composite_resolves() {
    let source = css(
        r##":root { --color-bg: #FFFFFF; --elevation-raised: elevation(shadow: [], surface: var(--color-bg)); --elevation-alias: var(--elevation-raised); }"##,
    );
    let alias = Token::<Elevation>::new("elevation.alias");
    let snapshot = TokenStore::new()
        .mount(source)
        .require(RAISED)
        .require(alias)
        .prepare()
        .expect("alias must prepare");
    assert_eq!(snapshot.get(alias), snapshot.get(RAISED));
}
