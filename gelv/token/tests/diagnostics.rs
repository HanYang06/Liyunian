//! token 错误的诊断消息快照。
#![allow(clippy::needless_raw_string_hashes)]
use gelv_token::{Color, Length, Number, SourceToken, Token, TokenStore};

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
