//! key、覆盖、引用与引用环的固定种子属性测试。
#![allow(clippy::float_cmp)]

use std::fmt::Write as _;

use gelv_token::{Number, SourceToken, Stage, TextStyle, Token, TokenStore, is_valid_key};

#[allow(clippy::wildcard_imports)]
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};

const VALUE: Token<Number> = Token::new("num.value");
const CHAIN: Token<Number> = Token::new("chain.0");

/// 固定测试种子与用例数，保证属性测试可复现。
fn config() -> Config {
    Config {
        cases: 128,
        rng_seed: RngSeed::Fixed(0x5eed_1234),
        failure_persistence: None,
        ..Config::default()
    }
}

/// 构造 `length` 跳引用链的 JSON，末端指向 `value`。
fn chain_source(length: usize, value: i32) -> String {
    let mut entries = String::new();
    for index in 0..length {
        if !entries.is_empty() {
            entries.push(',');
        }
        let _ = write!(
            entries,
            "\"chain.{index}\":{{\"$ref\":\"chain.{}\"}}",
            index + 1
        );
    }
    if !entries.is_empty() {
        entries.push(',');
    }
    let _ = write!(entries, "\"chain.{length}\":{value}");
    format!("{{{entries}}}")
}

proptest! {
    #![proptest_config(config())]

    // 随机生成的多段合法 key 都必须被接受。
    #[test]
    fn generated_valid_keys_are_accepted(segments in prop::collection::vec("[a-z0-9]{1,8}", 1..6)) {
        prop_assert!(is_valid_key(&segments.join(".")));
    }

    // 任意含大写、下划线、空格或连字符的 key 都必须被拒绝。
    #[test]
    fn invalid_characters_make_a_key_invalid(
        first in "[a-z0-9]{1,6}",
        bad in "[A-Z_ -]",
        last in "[a-z0-9]{1,6}"
    ) {
        let candidate = format!("{first}{bad}{last}");
        prop_assert!(!is_valid_key(&candidate));
    }

    // 无论多少源、值如何变化，最终值总是最后一个源的值。
    #[test]
    fn later_sources_always_win(
        values in prop::collection::vec(-10_000_i32..10_000, 1..6),
    ) {
        let mut store = TokenStore::new();
        for (index, value) in values.iter().enumerate() {
            store = store.mount(SourceToken::json_inline(
                format!("source-{index}"),
                format!("source-{index}"),
                format!("{{\"num\":{{\"value\":{value}}}}}"),
            ));
        }
        let snapshot = store.require(VALUE).prepare().expect("theme must prepare");
        prop_assert_eq!(snapshot.get(VALUE).get(), f64::from(*values.last().unwrap()));
    }

    // 长度任意的引用链都必须解析到末端字面量。
    #[test]
    fn reference_chains_resolve_to_the_last_literal(depth in 0_usize..8, value in -1_000_i32..1_000) {
        let snapshot = TokenStore::new()
            .mount(SourceToken::json_inline("chain", "chain", chain_source(depth, value)))
            .require(CHAIN)
            .prepare()
            .expect("chain must resolve");
        prop_assert_eq!(snapshot.get(CHAIN).get(), f64::from(value));
    }

    // 各种长度的引用环都必须在预热阶段被拒绝。
    #[test]
    fn reference_cycles_are_always_rejected(depth in 1_usize..8) {
        let mut entries = String::new();
        for index in 0..=depth {
            if index > 0 {
                entries.push(',');
            }
            let target = if index == depth { 0 } else { index + 1 };
            let _ = write!(
                entries,
                "\"cycle.{index}\":{{\"$ref\":\"cycle.{target}\"}}"
            );
        }
        let source = format!("{{{entries}}}");
        let result = TokenStore::new()
            .mount(SourceToken::json_inline("cycle", "cycle", source))
            .require(Token::<Number>::new("cycle.0"))
            .prepare();
        match result {
            Err(error) => prop_assert_eq!(error.stage(), Stage::Merge),
            Ok(_) => prop_assert!(false, "a cycle must never prepare"),
        }
    }
}
const TYPE_BODY: Token<TextStyle> = Token::new("type.body");

/// 生成带任意深度字段引用环的 CSS 主题：font.n0 -> ... -> font.n{depth} -> font.n0。
fn nested_font_cycle(depth: usize) -> String {
    let mut css = String::from(":root {\n");
    css.push_str(
        "  --type-body: text-style(font_family: var(--font-n0), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp);\n",
    );
    for index in 0..depth {
        let _ = writeln!(css, "  --font-n{index}: var(--font-n{});", index + 1);
    }
    let _ = writeln!(css, "  --font-n{depth}: var(--font-n0);");
    css.push_str("}\n");
    css
}

/// `TextStyle` 的必需字段与对应的合法 JSON 字段文本。
const TEXT_STYLE_FIELDS: &[(&str, &str)] = &[
    ("font_family", "\"font_family\":{\"$ref\":\"font.ui\"}"),
    ("font_size", "\"font_size\":\"14dp\""),
    ("font_weight", "\"font_weight\":400"),
    ("line_height", "\"line_height\":\"22dp\""),
    ("tracking", "\"tracking\":\"0dp\""),
];

/// 用所有 `TextStyle` 字段构造 JSON 主题；可省略一个字段或把某个字段替换成指定原始值文本。
fn text_style_theme(
    omit: Option<usize>,
    override_field: Option<usize>,
    replacement: &str,
) -> String {
    let mut fields = Vec::new();
    for (index, (_, field)) in TEXT_STYLE_FIELDS.iter().enumerate() {
        if Some(index) == omit {
            continue;
        }
        if Some(index) == override_field {
            let name = TEXT_STYLE_FIELDS[index].0;
            fields.push(format!("\"{name}\":{replacement}"));
        } else {
            fields.push((*field).to_owned());
        }
    }
    format!(
        "{{\"font\":{{\"ui\":[\"Inter\"]}},\"type\":{{\"body\":{{\"$type\":\"text-style\",{}}}}}}}",
        fields.join(",")
    )
}

proptest! {
    #![proptest_config(config())]

    // 任意深度的字段引用环都被拒绝，错误带根 key 与 font_family 字段路径。
    #[test]
    fn nested_field_cycles_are_always_rejected(depth in 1_usize..8) {
        let source = nested_font_cycle(depth);
        let result = TokenStore::new()
            .mount(SourceToken::css_inline("cycle", "cycle", source))
            .require(TYPE_BODY)
            .prepare();
        match result {
            Err(error) => {
                prop_assert_eq!(error.stage(), Stage::Merge);
                prop_assert_eq!(error.key(), Some("type.body"));
                prop_assert_eq!(error.field_path(), Some("font_family"));
                prop_assert!(error.message().contains("reference cycle"), "{}", error.message());
                prop_assert!(error.message().contains("font.n0"), "{}", error.message());
            }
            Ok(_) => prop_assert!(false, "a nested cycle must never prepare"),
        }
    }

    // 任意一个必需字段缺失时，错误路径指向那个字段。
    #[test]
    fn omitted_composite_field_is_always_reported_by_path(index in 0_usize..5) {
        let source = text_style_theme(Some(index), None, "");
        let result = TokenStore::new()
            .mount(SourceToken::json_inline("missing", "missing", source))
            .require(TYPE_BODY)
            .prepare();
        let expected = TEXT_STYLE_FIELDS[index].0;
        match result {
            Err(error) => {
                prop_assert_eq!(error.stage(), Stage::Prepare);
                prop_assert_eq!(error.key(), Some("type.body"));
                prop_assert_eq!(error.field_path(), Some(expected));
                prop_assert!(
                    error.message().contains("missing required field"),
                    "{}",
                    error.message()
                );
            }
            Ok(_) => prop_assert!(false, "a missing field must never prepare"),
        }
    }

    // 任意一个字段的原始值类型不符时，错误路径指向那个字段。
    #[test]
    fn wrong_composite_field_type_is_always_reported_by_path(index in 0_usize..5) {
        let source = text_style_theme(None, Some(index), "true");
        let result = TokenStore::new()
            .mount(SourceToken::json_inline("wrong", "wrong", source))
            .require(TYPE_BODY)
            .prepare();
        let expected = TEXT_STYLE_FIELDS[index].0;
        match result {
            Err(error) => {
                prop_assert_eq!(error.stage(), Stage::Prepare);
                prop_assert_eq!(error.key(), Some("type.body"));
                prop_assert_eq!(error.field_path(), Some(expected));
            }
            Ok(_) => prop_assert!(false, "a wrong field type must never prepare"),
        }
    }
}
