//! key、覆盖、引用与引用环的固定种子属性测试。
#![allow(clippy::float_cmp)]

use std::fmt::Write as _;

use gelv_token::{Number, SourceToken, Stage, Token, TokenStore, is_valid_key};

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
            Err(error) => prop_assert_eq!(error.stage(), Stage::Prepare),
            Ok(_) => prop_assert!(false, "a cycle must never prepare"),
        }
    }
}
