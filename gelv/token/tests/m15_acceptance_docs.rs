//! M1.5 独立验收（文档示例一致性、契约缺口复现与补充诊断快照）。
#![allow(clippy::float_cmp)]
#![allow(clippy::needless_raw_string_hashes)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::doc_markdown)]

use std::path::PathBuf;

use gelv_token::{
    Color, CssAdapter, Elevation, FontFamily, FontStack, KvAdapter, Length, Number, RawValue,
    SourceLocation, SourceToken, Stage, TextStyle, Token, TokenStore,
};

const TYPE_BODY: Token<TextStyle> = Token::new("type.body");
const RAISED: Token<Elevation> = Token::new("elevation.raised");
const FLAT: Token<Elevation> = Token::new("elevation.flat");
const FONT_UI: Token<FontStack> = Token::new("font.ui");
const COLOR_BG_CANVAS: Token<Color> = Token::new("color.bg.canvas");
const COLOR_BG_RAISED: Token<Color> = Token::new("color.bg.raised");
const COLOR_BORDER_SUBTLE: Token<Color> = Token::new("color.border.subtle");
const COLOR_SHADOW_CONTACT: Token<Color> = Token::new("color.shadow.contact");
const COLOR_SHADOW_AMBIENT: Token<Color> = Token::new("color.shadow.ambient");
const SPACE_3: Token<Length> = Token::new("space.3");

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

/// 读取设计文档 `docs/design/liyunian-gelv/<name>`。
fn design_doc(name: &str) -> String {
    std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("docs")
            .join("design")
            .join("liyunian-gelv")
            .join(name),
    )
    .unwrap_or_else(|error| panic!("cannot read {name}: {error}"))
}

/// 取 `doc` 中 `anchor` 之后第一个由 `fence` 包起来的代码块内容。
fn fenced_block<'a>(doc: &'a str, anchor: &str, fence: &str) -> &'a str {
    let start = doc
        .find(anchor)
        .unwrap_or_else(|| panic!("missing anchor `{anchor}`"));
    let rest = &doc[start..];
    let open = rest
        .find(fence)
        .unwrap_or_else(|| panic!("missing fence `{fence}`"));
    let content_start = open + fence.len();
    let end = rest[content_start..]
        .find("~~~")
        .expect("closing fence must exist");
    &rest[content_start..content_start + end]
}

/// 文档与实现一致性：tokens.md、elevation.md、typography.md 的示例主题都能 prepare 且相互一致。
#[test]
fn documentation_examples_prepare_and_agree() {
    let tokens_doc = design_doc("tokens.md");
    let full_css = fenced_block(&tokens_doc, "**完整示例。**", "~~~css");
    let full_json = fenced_block(&tokens_doc, "下面是 §3.4 示例的 JSON 等价写法：", "~~~json");
    let full_toml = fenced_block(&tokens_doc, "等价的 TOML：", "~~~toml");
    let short_css = fenced_block(
        &tokens_doc,
        "引用按合并后的整张 key 表解析，与声明顺序无关；下面的写法同样合法：",
        "~~~css",
    );
    let duration = Token::<gelv_token::Duration>::new("motion.duration.fast");
    let easing = Token::<gelv_token::Easing>::new("motion.easing.standard");
    let opacity = Token::<Number>::new("opacity.4");
    let build = |source: SourceToken| {
        TokenStore::new()
            .mount(source)
            .require(TYPE_BODY)
            .require(RAISED)
            .require(FONT_UI)
            .require(COLOR_BG_CANVAS)
            .require(COLOR_BG_RAISED)
            .require(COLOR_BORDER_SUBTLE)
            .require(COLOR_SHADOW_CONTACT)
            .require(COLOR_SHADOW_AMBIENT)
            .require(SPACE_3)
            .require(duration)
            .require(easing)
            .require(opacity)
            .prepare()
            .expect("documentation example must prepare")
    };
    let from_css = build(css(full_css));
    let from_json = build(json(full_json));
    let from_toml = build(toml(full_toml));
    assert_eq!(from_css.get(TYPE_BODY), from_json.get(TYPE_BODY));
    assert_eq!(from_css.get(TYPE_BODY), from_toml.get(TYPE_BODY));
    assert_eq!(from_css.get(RAISED), from_json.get(RAISED));
    assert_eq!(from_css.get(RAISED), from_toml.get(RAISED));
    assert_eq!(from_css.get(FONT_UI), from_json.get(FONT_UI));
    assert_eq!(from_css.get(FONT_UI), from_toml.get(FONT_UI));
    assert_eq!(
        from_css.get(COLOR_BG_RAISED),
        from_json.get(COLOR_BG_RAISED)
    );
    assert_eq!(
        from_css.get(COLOR_BG_RAISED),
        from_toml.get(COLOR_BG_RAISED)
    );
    assert_eq!(from_css.get(SPACE_3), from_json.get(SPACE_3));
    assert_eq!(from_css.get(SPACE_3), from_toml.get(SPACE_3));
    assert_eq!(from_css.get(duration), from_toml.get(duration));
    assert_eq!(from_css.get(easing), from_json.get(easing));
    assert_eq!(from_css.get(opacity), from_toml.get(opacity));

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
    assert_eq!(body.tracking.dp(), 0.0);
    let raised = from_css.get(RAISED);
    assert_eq!(raised.shadow.len(), 2);
    assert_eq!(raised.shadow[0].offset_y.dp(), 1.0);
    assert_eq!(raised.shadow[0].blur.dp(), 2.0);
    assert_eq!(raised.shadow[1].spread.dp(), -2.0);
    assert_eq!(raised.shadow[1].color, from_css.get(COLOR_SHADOW_AMBIENT));
    assert_eq!(raised.surface, from_css.get(COLOR_BG_RAISED));
    assert_eq!(raised.border, Some(from_css.get(COLOR_BORDER_SUBTLE)));

    // 前向引用示例：elevation.raised 写在 color.bg.raised 之前，仍能解析。
    let short = TokenStore::new()
        .mount(css(short_css))
        .require(RAISED)
        .require(COLOR_BG_RAISED)
        .prepare()
        .expect("the forward-reference snippet must prepare");
    let short_raised = short.get(RAISED);
    assert_eq!(short_raised.shadow.len(), 0);
    assert_eq!(short_raised.border, None);
    assert_eq!(short_raised.surface.r(), 1.0);

    // elevation.md 与 typography.md 的示例片段和 tokens.md 示例组合后一致。
    let elevation_doc = design_doc("elevation.md");
    let elevation_css = fenced_block(&elevation_doc, "规范写法（示意，不是最终数值）：", "~~~css");
    let elevation_json = fenced_block(
        &elevation_doc,
        "JSON/TOML 的等价写法用 `$type` 与 `$ref`：",
        "~~~json",
    );
    let typography_doc = design_doc("typography.md");
    let typography_fragment = fenced_block(
        &typography_doc,
        "角色在主题文件里写成带类型标签的复合值",
        "~~~css",
    );
    let typography_css = format!(":root {{\n{typography_fragment}\n}}");
    let composed = TokenStore::new()
        .mount(css(full_css))
        .mount(css(elevation_css))
        .mount(css(&typography_css))
        .require(TYPE_BODY)
        .require(RAISED)
        .require(FLAT)
        .require(FONT_UI)
        .require(COLOR_BG_CANVAS)
        .prepare()
        .expect("documentation snippets must compose");
    assert_eq!(composed.get(TYPE_BODY), from_css.get(TYPE_BODY));
    assert_eq!(composed.get(RAISED), from_css.get(RAISED));
    let flat = composed.get(FLAT);
    assert_eq!(flat.shadow.len(), 0);
    assert_eq!(flat.border, None);
    assert_eq!(flat.surface, from_css.get(COLOR_BG_CANVAS));
    let with_json = TokenStore::new()
        .mount(css(full_css))
        .mount(json(elevation_json))
        .require(RAISED)
        .prepare()
        .expect("elevation.md JSON snippet must prepare");
    assert_eq!(with_json.get(RAISED), from_css.get(RAISED));
}

/// 已上报缺口（§7 / §3.4）：合法声明名内可确定 key 的读取错误应带映射后的 token key。
#[test]
fn css_read_errors_carry_the_mapped_declaration_key() {
    let cases = [
        (
            ":root { --space-3: 8dp; --space-3: 16dp; }",
            "duplicate token key `space.3`",
        ),
        (
            ":root { --space-3: calc(4dp + 4dp); }",
            "`calc()` is not supported",
        ),
        (":root { --space-3: ; }", "missing a value"),
        (":root { --space-3: 8dp }", "must end with `;`"),
    ];
    for (source_text, expected_message) in cases {
        let error = TokenStore::new()
            .mount(css(source_text))
            .require(SPACE_3)
            .prepare()
            .unwrap_err();
        assert_eq!(error.stage(), Stage::Read, "{source_text}");
        assert!(
            error.message().contains(expected_message),
            "{source_text}: {:?} does not contain {expected_message:?}",
            error.message()
        );
        assert_eq!(
            error.key(),
            Some("space.3"),
            "{source_text}: a read error inside a mapped declaration must carry the mapped key, got {error}"
        );
    }
    // 声明名本身不合法时没有可映射的 key（§7）。
    let error = TokenStore::new()
        .mount(css(":root { --Space-3: 8dp; }"))
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Read);
    assert_eq!(error.key(), None);
}

/// 已上报缺口（§3.3 / §3.5）：TOML 的 nan/inf 不是有限 Number，应在读取阶段拒绝。
#[test]
fn toml_non_finite_floats_are_read_errors() {
    for literal in ["nan", "inf", "-inf", "+inf", "-nan"] {
        let source_text = format!("num.x = {literal}\n");
        let error = TokenStore::new()
            .mount(toml(&source_text))
            .require(Token::<Number>::new("num.x"))
            .prepare()
            .unwrap_err();
        assert_eq!(
            error.stage(),
            Stage::Read,
            "{literal} must be rejected while reading, got {error}"
        );
        assert_eq!(error.source(), Some("toml"), "{literal}");
    }
}

/// 已上报缺口（lead 决定接受可选 UTF-8 BOM）：BOM 开头的 CSS 源应正常读取并 prepare。
#[test]
fn css_utf8_bom_is_accepted() {
    let source_text = "\u{feff}:root { --space-3: 8dp; }";
    let batch = CssAdapter
        .read(&SourceLocation::inline("bom", source_text))
        .expect("a UTF-8 BOM at the start of a CSS source must be accepted");
    let entry = batch
        .entries
        .iter()
        .find(|entry| entry.key == "space.3")
        .expect("space.3 must be read");
    assert_eq!(entry.value, RawValue::String("8dp".to_owned()));
    let snapshot = TokenStore::new()
        .mount(css(source_text))
        .require(SPACE_3)
        .prepare()
        .expect("a BOM theme must prepare");
    assert_eq!(snapshot.get(SPACE_3).dp(), 8.0);
}

/// lead 裁决（key 语法优先）：TextStyle 漏写 `$type` 时展平出带下划线的非法 key，读取阶段报坏 key。
#[test]
fn json_text_style_without_type_fails_reading_on_illegal_flattened_key() {
    let source = r##"{"font":{"ui":["Inter"]},"type":{"body":{"font_family":{"$ref":"font.ui"},"font_size":"14dp","font_weight":400,"line_height":"22dp","tracking":"0dp"}}}"##;
    let error = TokenStore::new()
        .mount(json(source))
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Read, "{error}");
    assert_eq!(error.key(), Some("type.body.font_family"), "{error}");
    assert!(
        error.message().contains("invalid token key syntax"),
        "{error}"
    );
    assert_eq!(error.source(), Some("json"));
}

/// §9.16 补充诊断快照：列表项引用缺失目标（合并阶段）的完整显示。
#[test]
fn snapshot_acceptance_list_item_missing_reference_target() {
    let error = TokenStore::new()
        .mount(json(r##"{"color":{"bg":{"raised":"#FFFFFF"}},"elevation":{"raised":{"$type":"elevation","shadow":[{"$ref":"missing.sl"}],"surface":{"$ref":"color.bg.raised"}}}}"##))
        .require(RAISED)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}
