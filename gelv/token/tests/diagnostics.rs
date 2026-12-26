//! token 错误的诊断消息快照。
#![allow(clippy::needless_raw_string_hashes)]
use gelv_token::{
    Color, Elevation, FontStack, Length, Number, SourceToken, TextStyle, Token, TokenStore,
};

const BG: Token<Color> = Token::new("color.bg.canvas");
const SPACE_3: Token<Length> = Token::new("space.3");
const CYCLE: Token<Number> = Token::new("cycle.a");
const REF_MISSING: Token<Color> = Token::new("ref.missing");

/// 缺少被需求 key 时的诊断快照。
#[test]
fn snapshot_missing_demanded_key() {
    let error = TokenStore::new()
        .mount(SourceToken::json_inline("base", "base", "{}"))
        .require(BG)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// 颜色字面量非法时的诊断快照。
#[test]
fn snapshot_invalid_color_literal() {
    let error = TokenStore::new()
        .mount(SourceToken::json_inline(
            "theme",
            "theme",
            r##"{"color":{"bg":{"canvas":"#12345"}}}"##,
        ))
        .require(BG)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// 值类型不符时的诊断快照。
#[test]
fn snapshot_wrong_type() {
    let error = TokenStore::new()
        .mount(SourceToken::json_inline(
            "base",
            "base",
            r##"{"space":{"3":80}}"##,
        ))
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// key 语法非法时的诊断快照。
#[test]
fn snapshot_invalid_key() {
    let error = TokenStore::new()
        .mount(SourceToken::json_inline(
            "base",
            "base",
            r##"{"Space":{"3":"8dp"}}"##,
        ))
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// JSON 对象内重复 key 时的诊断快照。
#[test]
fn snapshot_duplicate_json_key() {
    let error = TokenStore::new()
        .mount(SourceToken::json_inline(
            "base",
            "base",
            r##"{"space":{"3":"8dp","3":"16dp"}}"##,
        ))
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// 引用目标缺失时的诊断快照。
#[test]
fn snapshot_missing_reference_target() {
    let error = TokenStore::new()
        .mount(SourceToken::json_inline(
            "base",
            "base",
            r##"{"ref":{"missing":{"$ref":"no.such.key"}}}"##,
        ))
        .require(REF_MISSING)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// 引用成环时的诊断快照。
#[test]
fn snapshot_reference_cycle() {
    let error = TokenStore::new()
        .mount(SourceToken::json_inline(
            "base",
            "base",
            r##"{"cycle":{"a":{"$ref":"cycle.b"},"b":{"$ref":"cycle.a"}}}"##,
        ))
        .require(CYCLE)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// 对未预热句柄调用 `try_get` 时的诊断快照。
#[test]
fn snapshot_use_error() {
    let snapshot = TokenStore::new()
        .mount(SourceToken::json_inline(
            "base",
            "base",
            r##"{"color":{"bg":{"canvas":"#000000"}}}"##,
        ))
        .require(BG)
        .prepare()
        .expect("theme must prepare");
    let error = snapshot.try_get(SPACE_3).unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

const TYPE_BODY: Token<TextStyle> = Token::new("type.body");
const RAISED: Token<Elevation> = Token::new("elevation.raised");
const FONT_UI: Token<FontStack> = Token::new("font.ui");

/// CSS 下的复合值缺字段诊断快照：带 key、字段路径与原始值摘要。
#[test]
fn snapshot_missing_composite_field() {
    let error = TokenStore::new()
        .mount(SourceToken::css_inline(
            "theme",
            "theme",
            ":root {\n  --font-ui: [\"Inter\"];\n  --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp);\n}",
        ))
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// 嵌套字段类型不符的诊断快照：字段路径定位到 shadow[0].blur。
#[test]
fn snapshot_nested_field_type_mismatch() {
    let error = TokenStore::new()
        .mount(SourceToken::css_inline(
            "theme",
            "theme",
            ":root {\n  --color-shadow-contact: #0000001F;\n  --color-bg-raised: #FFFFFF;\n  --elevation-raised: elevation(shadow: [shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: -1dp, spread: 0dp, color: var(--color-shadow-contact))], surface: var(--color-bg-raised));\n}",
        ))
        .require(RAISED)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// 字段内引用环的诊断快照：合并阶段，带字段路径与 key 链。
#[test]
fn snapshot_nested_reference_cycle() {
    let error = TokenStore::new()
        .mount(SourceToken::css_inline(
            "theme",
            "theme",
            ":root {\n  --font-ui: var(--font-alt);\n  --font-alt: var(--font-ui);\n  --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp);\n}",
        ))
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// 字段内引用目标缺失的诊断快照：合并阶段，带字段路径与位置。
#[test]
fn snapshot_missing_reference_target_in_field() {
    let error = TokenStore::new()
        .mount(SourceToken::css_inline(
            "theme",
            "theme",
            ":root { --elevation-raised: elevation(shadow: [], surface: var(--color-missing)); }",
        ))
        .require(RAISED)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// 根类型标签不符的诊断快照：没有字段路径，原始值摘要显示类型标签与字段数。
#[test]
fn snapshot_typed_tag_mismatch() {
    let error = TokenStore::new()
        .mount(SourceToken::css_inline(
            "theme",
            "theme",
            ":root { --color-bg-raised: #FFFFFF; --type-body: elevation(shadow: [], surface: var(--color-bg-raised)); }",
        ))
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// `FontStack` 重复条目的诊断快照：字段路径带条目下标。
#[test]
fn snapshot_font_stack_duplicate_entry() {
    let error = TokenStore::new()
        .mount(SourceToken::css_inline(
            "theme",
            "theme",
            ":root { --font-ui: [\"Inter\", \"Inter\"]; }",
        ))
        .require(FONT_UI)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// CSS 读取错误的诊断快照：带源与行列位置，没有 key。
#[test]
fn snapshot_css_read_error() {
    let error = TokenStore::new()
        .mount(SourceToken::css_inline(
            "theme",
            "theme",
            ":root {\n  --space-3: calc(4dp + 4dp);\n}",
        ))
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// CSS 同源重复 key 的诊断快照。
#[test]
fn snapshot_css_duplicate_key() {
    let error = TokenStore::new()
        .mount(SourceToken::css_inline(
            "theme",
            "theme",
            ":root { --space-3: 8dp; --space-3: 16dp; }",
        ))
        .require(SPACE_3)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// 活动解析栈上的嵌套环快照：消息列出活动前缀与重复 key 的完整链。
#[test]
fn snapshot_nested_active_stack_cycle() {
    let error = TokenStore::new()
        .mount(SourceToken::css_inline(
            "theme",
            "theme",
            ":root {\n  --color-bg-raised: #FFFFFF;\n  --shadow-a: shadow-layer(offset_x: 0dp, offset_y: 1dp, blur: 2dp, spread: 0dp, color: var(--elevation-raised));\n  --elevation-raised: elevation(shadow: [var(--shadow-a)], surface: var(--color-bg-raised));\n}",
        ))
        .require(RAISED)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// 漏写 `$type` 的 text-style 展平出非法 key：读取阶段的坏 key 诊断快照。
#[test]
fn snapshot_missing_type_flattens_to_invalid_key() {
    let error = TokenStore::new()
        .mount(SourceToken::json_inline(
            "theme",
            "theme",
            r##"{"font":{"ui":["Inter"]},"type":{"body":{"font_family":{"$ref":"font.ui"},"font_size":"14dp","font_weight":400,"line_height":"22dp","tracking":"0dp"}}}"##,
        ))
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}

/// TOML 非有限浮点在读取阶段拒绝并带字节位置。
#[test]
fn snapshot_toml_non_finite_float() {
    let error = TokenStore::new()
        .mount(SourceToken::toml_inline(
            "theme",
            "theme",
            "opacity.5 = nan\n",
        ))
        .require(Token::<Number>::new("opacity.5"))
        .prepare()
        .unwrap_err();
    insta::assert_snapshot!(error.to_string());
}
