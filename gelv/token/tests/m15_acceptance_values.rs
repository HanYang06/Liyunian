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
#[path = "m15_acceptance_values/diagnostics.rs"]
mod diagnostics;
#[path = "m15_acceptance_values/references.rs"]
mod references;
#[path = "m15_acceptance_values/role_fields.rs"]
mod role_fields;
