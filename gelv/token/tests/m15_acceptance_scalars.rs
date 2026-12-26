//! M1.5 独立验收（有符号长度、字体栈、原始值摘要与公开解析上下文）。
#![allow(clippy::float_cmp)]
#![allow(clippy::needless_raw_string_hashes)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::doc_markdown)]

use std::collections::BTreeMap;

use gelv_token::{
    Color, FontFamily, FontStack, Length, ParseContext, RawValue, ShadowLayer, SignedLength,
    SourceToken, Stage, TextStyle, Token, TokenError, TokenStore, TokenValue, TokenValueError,
};

const TYPE_BODY: Token<TextStyle> = Token::new("type.body");
const FONT_UI: Token<FontStack> = Token::new("font.ui");
const FONT_MONO: Token<FontStack> = Token::new("font.mono");
const SPACE_3: Token<Length> = Token::new("space.3");
const SPACE_X: Token<Length> = Token::new("space.x");
const OFFSET_X: Token<SignedLength> = Token::new("offset.x");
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

/// 计算 `needle` 首次出现处 1-based 的 `line L, column C`。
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

/// 拼一份带基础字体角色的 `text-style` 源。
fn type_body_source(fields: &str) -> String {
    format!(":root {{ --font-ui: [\"Inter\"]; --type-body: text-style({fields}); }}")
}

/// §3.7 / §9.14：SignedLength 只用于允许负号的字段；普通 Length 仍拒绝负值（含 `-0dp`），二者是不同句柄类型。
#[test]
fn signed_length_and_length_are_separate_types() {
    let source = r##":root {
    --color-sh: #0000001F;
    --font-ui: ["Inter"];
    --sl: shadow-layer(offset_x: -1.5dp, offset_y: -0dp, blur: 0dp, spread: -2dp, color: var(--color-sh));
    --tracking-body: -0.25dp;
    --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: var(--tracking-body));
    --offset-x: -2dp;
    --zero-offset: -0dp;
}"##;
    let zero = Token::<SignedLength>::new("zero.offset");
    let snapshot = TokenStore::new()
        .mount(css(source))
        .require(SHADOW_SL)
        .require(TYPE_BODY)
        .require(OFFSET_X)
        .require(zero)
        .prepare()
        .expect("signed fields accept negative dp");
    let layer = snapshot.get(SHADOW_SL);
    assert_eq!(layer.offset_x.dp(), -1.5);
    assert_eq!(layer.offset_y.dp(), 0.0);
    assert_eq!(layer.blur.dp(), 0.0);
    assert_eq!(layer.spread.dp(), -2.0);
    assert_eq!(snapshot.get(TYPE_BODY).tracking.dp(), -0.25);
    assert_eq!(snapshot.get(OFFSET_X).dp(), -2.0);
    assert_eq!(snapshot.get(zero).dp(), 0.0);

    // 普通 Length 拒绝负值与 `-0dp`，错误带 key、期望类型、原始值摘要与声明位置。
    for literal in ["-2dp", "-0dp"] {
        let source_text = format!(":root {{ --space-x: {literal}; }}");
        let error = TokenStore::new()
            .mount(css(&source_text))
            .require(SPACE_X)
            .prepare()
            .unwrap_err();
        let expected_raw = format!("string \"{literal}\"");
        assert_shape(
            &error,
            Stage::Prepare,
            "space.x",
            None,
            "Length",
            &expected_raw,
        );
        assert!(
            error.message().contains("must not be negative"),
            "{literal}: {}",
            error.message()
        );
        assert_eq!(
            error.location().map(str::to_owned),
            Some(position_of(&source_text, "--space-x"))
        );
    }
    for source in [
        json(r##"{"space":{"3":"-2dp"}}"##),
        toml("[space]\n\"3\" = \"-2dp\"\n"),
    ] {
        let error = TokenStore::new()
            .mount(source)
            .require(SPACE_3)
            .prepare()
            .unwrap_err();
        assert_shape(
            &error,
            Stage::Prepare,
            "space.3",
            None,
            "Length",
            "string \"-2dp\"",
        );
    }

    // font_size 也不接受负值；tracking 接受。
    let source = type_body_source(
        "font_family: var(--font-ui), font_size: -1dp, font_weight: 400, line_height: 22dp, tracking: 0dp",
    );
    let error = TokenStore::new()
        .mount(css(&source))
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
    assert!(error.message().contains("must not be negative"));

    // 同一 key 以 Length 与 SignedLength 两种句柄需求时直接拒绝：二者类型不同。
    let error = TokenStore::new()
        .mount(css(":root { --x: 1dp; }"))
        .require(Token::<Length>::new("x"))
        .require(Token::<SignedLength>::new("x"))
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.key(), Some("x"));
    assert!(
        error.message().contains("different types"),
        "{}",
        error.message()
    );
    assert!(error.message().contains("Length"));
    assert!(error.message().contains("SignedLength"));

    // 用错句柄类型读取：Use 阶段错误，期望类型显示 Length。
    let wrong_type = snapshot
        .try_get(Token::<Length>::new("offset.x"))
        .unwrap_err();
    assert_eq!(wrong_type.stage(), Stage::Use);
    assert_eq!(wrong_type.key(), Some("offset.x"));
    assert_eq!(wrong_type.expected_type(), Some("Length"));

    // SignedLength 有自己的 TYPE_NAME：缺失需求时的期望类型是 SignedLength。
    let missing = TokenStore::new()
        .mount(css(":root {}"))
        .require(Token::<SignedLength>::new("missing.offset"))
        .prepare()
        .unwrap_err();
    assert_eq!(missing.stage(), Stage::Prepare);
    assert_eq!(missing.key(), Some("missing.offset"));
    assert_eq!(missing.expected_type(), Some("SignedLength"));

    // JSON/TOML 用 "-2dp" 表达同一字面量，三适配器结果一致。
    let from_json = TokenStore::new()
        .mount(json(r##"{"offset":{"x":"-2dp"}}"##))
        .require(OFFSET_X)
        .prepare()
        .expect("JSON signed length");
    let from_toml = TokenStore::new()
        .mount(toml("[offset]\nx = \"-2dp\"\n"))
        .require(OFFSET_X)
        .prepare()
        .expect("TOML signed length");
    assert_eq!(from_json.get(OFFSET_X), from_toml.get(OFFSET_X));
    assert_eq!(from_json.get(OFFSET_X), snapshot.get(OFFSET_X));
}

/// §3.7 / §9.15：FontStack 保持顺序与通用族名；非法列表给出 key、条目下标或字段路径。
#[test]
fn font_stack_preserves_order_and_reports_invalid_entries() {
    let css_order = r##":root {
    --font-ui: ["Noto Sans SC", "Inter", "sans-serif", "system-ui"];
    --font-mono: ["Microsoft YaHei", "思源黑体", "monospace"];
    --font-odd: ["Inter", "inter", " Inter"];
}"##;
    let snapshot = TokenStore::new()
        .mount(css(css_order))
        .require(FONT_UI)
        .require(FONT_MONO)
        .require(Token::<FontStack>::new("font.odd"))
        .prepare()
        .expect("valid ordered font stacks");
    let names = |stack: &FontStack| -> Vec<String> {
        stack
            .families()
            .iter()
            .map(|family| family.name().to_owned())
            .collect()
    };
    assert_eq!(
        names(&snapshot.get(FONT_UI)),
        vec!["Noto Sans SC", "Inter", "sans-serif", "system-ui"]
    );
    assert_eq!(
        names(&snapshot.get(FONT_MONO)),
        vec!["Microsoft YaHei", "思源黑体", "monospace"]
    );
    // 重复按字符串完全相等判定：大小写不同、带前导空格都不算重复。
    assert_eq!(
        names(&snapshot.get(Token::<FontStack>::new("font.odd"))),
        vec!["Inter", "inter", " Inter"]
    );

    // JSON 与 TOML 的同一列表结果相同。
    let from_json = TokenStore::new()
        .mount(json(
            r##"{"font":{"ui":["Noto Sans SC","Inter","sans-serif","system-ui"]}}"##,
        ))
        .require(FONT_UI)
        .prepare()
        .expect("JSON font stack");
    let from_toml = TokenStore::new()
        .mount(toml(
            "[font]\nui = [\"Noto Sans SC\", \"Inter\", \"sans-serif\", \"system-ui\"]\n",
        ))
        .require(FONT_UI)
        .prepare()
        .expect("TOML font stack");
    assert_eq!(snapshot.get(FONT_UI), from_json.get(FONT_UI));
    assert_eq!(snapshot.get(FONT_UI), from_toml.get(FONT_UI));

    // 根 token 的非法列表。
    let cases: &[(&str, Option<&str>, &str, &str)] = &[
        (
            ":root { --font-ui: \"Inter\"; }",
            None,
            "FontStack",
            "string \"Inter\"",
        ),
        (
            ":root { --font-ui: []; }",
            None,
            "at least one font family",
            "list of 0 item(s)",
        ),
        (
            ":root { --font-ui: [\"Inter\", 4]; }",
            Some("[1]"),
            "font family name strings",
            "list of 2 item(s)",
        ),
        (
            ":root { --font-ui: [\"Inter\", []]; }",
            Some("[1]"),
            "font family name strings",
            "list of 2 item(s)",
        ),
        (
            ":root { --font-ui: [\"Inter\", true]; }",
            Some("[1]"),
            "font family name strings",
            "list of 2 item(s)",
        ),
        (
            ":root { --f: \"Inter\"; --font-ui: [var(--f)]; }",
            Some("[0]"),
            "got reference \"f\"",
            "list of 1 item(s)",
        ),
        (
            ":root { --font-ui: [\"Inter\", \"\"]; }",
            Some("[1]"),
            "must not be empty",
            "list of 2 item(s)",
        ),
        (
            ":root { --font-ui: [\"Inter\", \"   \"]; }",
            Some("[1]"),
            "must not be empty",
            "list of 2 item(s)",
        ),
        (
            ":root { --font-ui: [\"Inter\", \"\t\"]; }",
            Some("[1]"),
            "must not be empty",
            "list of 2 item(s)",
        ),
        (
            ":root { --font-ui: [\"Inter\", \"Inter\"]; }",
            Some("[1]"),
            "duplicate font family `Inter`",
            "list of 2 item(s)",
        ),
        (
            ":root { --font-ui: [\"A\", \"B\", \"A\"]; }",
            Some("[2]"),
            "duplicate font family `A`",
            "list of 3 item(s)",
        ),
    ];
    for (source_text, expected_path, expected_message, expected_raw) in cases {
        // CSS 字符串里 `\t` 不是合法转义；用真实制表符替换测试里的反斜杠 t。
        let materialized = source_text.replace("\\t", "\t");
        let error = TokenStore::new()
            .mount(css(&materialized))
            .require(FONT_UI)
            .prepare()
            .unwrap_err();
        assert_shape(
            &error,
            Stage::Prepare,
            "font.ui",
            *expected_path,
            "FontStack",
            expected_raw,
        );
        assert!(
            error.message().contains(expected_message),
            "{source_text}: {:?} does not contain {expected_message:?}",
            error.message()
        );
        assert_eq!(error.source(), Some("css"));
        assert_eq!(
            error.location().map(str::to_owned),
            Some(position_of(&materialized, "--font-ui")),
            "{source_text}"
        );
    }

    // JSON 里的普通对象项保留为 Map，在下标路径报错。
    let error = TokenStore::new()
        .mount(json(r##"{"font":{"ui":["Inter",{"a":1}]}}"##))
        .require(FONT_UI)
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Prepare,
        "font.ui",
        Some("[1]"),
        "FontStack",
        "list of 2 item(s)",
    );
    assert!(
        error.message().contains("got map with 1 entries"),
        "{}",
        error.message()
    );

    // 经 text-style 字段引用时，下标接在字段名之后：font_family[2]。
    let field_source = ":root { --font-ui: [\"Inter\", \"Noto\", \"Inter\"]; --type-body: text-style(font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp, tracking: 0dp); }";
    let error = TokenStore::new()
        .mount(css(field_source))
        .require(TYPE_BODY)
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Prepare,
        "type.body",
        Some("font_family[2]"),
        "TextStyle",
        "text-style with 5 field(s)",
    );
    assert!(
        error.message().contains("duplicate font family `Inter`"),
        "{}",
        error.message()
    );
    assert!(
        error
            .message()
            .contains("after resolving references to `font.ui`"),
        "{}",
        error.message()
    );
    assert_eq!(
        error.location().map(str::to_owned),
        Some(position_of(field_source, "--type-body"))
    );

    // FontFamily 仍是单个字体族名，不承载链。
    let family = Token::<FontFamily>::new("family");
    let family_snapshot = TokenStore::new()
        .mount(css(":root { --family: \"Microsoft YaHei\"; }"))
        .require(family)
        .prepare()
        .expect("single font family");
    assert_eq!(family_snapshot.get(family).name(), "Microsoft YaHei");
    let empty = TokenStore::new()
        .mount(css(":root { --family: \"  \"; }"))
        .require(family)
        .prepare()
        .unwrap_err();
    assert_eq!(empty.stage(), Stage::Prepare);
    assert_eq!(empty.key(), Some("family"));
    assert_eq!(empty.expected_type(), Some("FontFamily"));
    assert!(empty.message().contains("must not be empty"));
    let wrong = TokenStore::new()
        .mount(json(r##"{"family":1}"##))
        .require(family)
        .prepare()
        .unwrap_err();
    assert_eq!(wrong.stage(), Stage::Prepare);
    assert_eq!(wrong.expected_type(), Some("FontFamily"));
    assert!(
        wrong
            .message()
            .contains("expected a font family name string")
    );
}

/// §3.3：原始值摘要是确定性的单行文本，超过 160 字符截断并以省略号结尾。
#[test]
fn raw_value_summaries_and_truncation_match_contract() {
    assert_eq!(RawValue::Bool(true).summary(), "bool true");
    assert_eq!(RawValue::Bool(false).summary(), "bool false");
    assert_eq!(RawValue::Number(1.5).summary(), "number 1.5");
    assert_eq!(RawValue::String("x".to_owned()).summary(), "string \"x\"");
    assert_eq!(
        RawValue::String("x\"y".to_owned()).summary(),
        "string \"x\\\"y\""
    );
    assert_eq!(
        RawValue::List(vec![RawValue::Number(1.0), RawValue::Number(2.0)]).summary(),
        "list of 2 item(s)"
    );
    assert_eq!(
        RawValue::Ref("a.b".to_owned()).summary(),
        "reference \"a.b\""
    );
    let map: BTreeMap<String, RawValue> = [("a".to_owned(), RawValue::Number(1.0))]
        .into_iter()
        .collect();
    assert_eq!(RawValue::Map(map.clone()).summary(), "map with 1 entries");
    assert_eq!(
        RawValue::Typed {
            type_name: "text-style".to_owned(),
            fields: map,
        }
        .summary(),
        "text-style with 1 field(s)"
    );

    // `string "` 占 8 个字符、结尾引号占 1 个字符：151 个 a 恰好 160，152 个 a 超出并截断。
    let exact = RawValue::String("a".repeat(151)).summary();
    assert_eq!(exact.chars().count(), 160);
    assert!(!exact.contains('…'));
    let over = RawValue::String("a".repeat(152)).summary();
    assert_eq!(over.chars().count(), 161);
    assert!(over.ends_with('…'));
    assert_eq!(over, RawValue::String("a".repeat(300)).summary());
    assert!(over.starts_with("string \"aaa"));

    // 诊断里的原始值摘要来自同一摘要函数。
    let long = "b".repeat(200);
    let error = TokenStore::new()
        .mount(css(&format!(":root {{ --color-bg-canvas: \"{long}\"; }}")))
        .require(Token::<Color>::new("color.bg.canvas"))
        .prepare()
        .unwrap_err();
    let raw = error.raw_summary().expect("raw summary must be present");
    assert_eq!(raw, RawValue::String(long).summary());
    assert_eq!(raw.chars().count(), 161);
    assert!(raw.ends_with('…'));
}

/// 一个只用于验证“转换器能拿到解析上下文”的自定义值类型：列表项可以是引用。
#[derive(Debug, Clone, PartialEq)]
struct LengthList(Vec<Length>);

impl TokenValue for LengthList {
    const TYPE_NAME: &'static str = "LengthList";

    fn from_raw(raw: &RawValue, ctx: &ParseContext<'_>) -> Result<Self, TokenValueError> {
        let RawValue::List(items) = raw else {
            return Err(TokenValueError::new(format!(
                "expected a list, got {}",
                raw.summary()
            )));
        };
        let mut lengths = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            lengths.push(ctx.item(index).parse::<Length>(item)?);
        }
        Ok(Self(lengths))
    }
}

/// §3.6：`ParseContext` 的公开 API（key/field/item/resolve/parse/parse_role/detached）与自定义转换器的引用解析。
#[test]
fn parse_context_public_contract_and_custom_converter() {
    let ctx = ParseContext::detached("probe.key");
    assert_eq!(ctx.key(), "probe.key");
    let literal = RawValue::String("8dp".to_owned());
    assert_eq!(ctx.parse::<Length>(&literal).expect("literal").dp(), 8.0);
    let resolved = ctx
        .resolve(&literal)
        .expect("a literal is already resolved");
    assert_eq!(resolved.key, "probe.key");
    assert_eq!(resolved.value, &literal);

    // 独立上下文里解析引用返回引用错误，不执行转换。
    let reference = RawValue::Ref("other".to_owned());
    let error = ctx.resolve(&reference).unwrap_err();
    assert!(error.is_reference());
    assert_eq!(error.path(), None);
    assert!(
        error
            .message()
            .contains("cannot be resolved without a token table"),
        "{}",
        error.message()
    );
    let error = ctx.parse::<Length>(&reference).unwrap_err();
    assert!(error.is_reference());
    let error = ctx.parse_role::<Color>(&reference).unwrap_err();
    assert!(error.is_reference());

    // 语义角色字段先要求本身是引用：独立上下文里字面量也是值错误。
    let error = ctx
        .parse_role::<Color>(&RawValue::String("#FFFFFF".to_owned()))
        .unwrap_err();
    assert!(!error.is_reference());
    assert!(
        error.message().contains("must reference a token"),
        "{}",
        error.message()
    );

    // field 与 item 只累积相对路径前缀，不改变根 key。
    let nested = ctx.field("shadow").item(0).field("blur");
    assert_eq!(nested.key(), "probe.key");
    let error = nested
        .parse::<Length>(&RawValue::String("bad".to_owned()))
        .unwrap_err();
    assert!(!error.is_reference());
    assert_eq!(error.path(), Some("shadow[0].blur"));

    // 自定义 TokenValue 通过上下文解析列表项引用：前向/后向与混合字面量都成立。
    let custom = Token::<LengthList>::new("sizes");
    let source = r##":root {
    --sizes: [var(--size-a), 14dp, var(--size-b)];
    --size-a: 8dp;
    --size-b: 12dp;
}"##;
    let snapshot = TokenStore::new()
        .mount(css(source))
        .require(custom)
        .prepare()
        .expect("custom converter must resolve list item references");
    let values: Vec<f64> = snapshot
        .get(custom)
        .0
        .iter()
        .map(|length| length.dp())
        .collect();
    assert_eq!(values, vec![8.0, 14.0, 12.0]);

    // 列表项引用目标的值类型不符：错误带列表下标路径与最终 key 说明。
    let bad = Token::<LengthList>::new("sizes");
    let error = TokenStore::new()
        .mount(css(":root { --sizes: [4dp, var(--bad)]; --bad: 4px; }"))
        .require(bad)
        .prepare()
        .unwrap_err();
    assert_shape(
        &error,
        Stage::Prepare,
        "sizes",
        Some("[1]"),
        "LengthList",
        "list of 2 item(s)",
    );
    assert!(
        error
            .message()
            .contains("after resolving references to `bad`"),
        "{}",
        error.message()
    );

    // 列表项引用缺失目标：合并阶段，字段路径为列表下标。
    let missing = Token::<LengthList>::new("sizes");
    let error = TokenStore::new()
        .mount(css(":root { --sizes: [4dp, var(--missing)]; }"))
        .require(missing)
        .prepare()
        .unwrap_err();
    assert_eq!(error.stage(), Stage::Merge);
    assert_eq!(error.key(), Some("sizes"));
    assert_eq!(error.field_path(), Some("[1]"));
    assert!(
        error
            .message()
            .contains("reference target `missing` is missing"),
        "{}",
        error.message()
    );
}
