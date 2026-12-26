//! M1.5 独立验收：tokens.md §3.4–§3.7 与 §9 的复验与对抗用例。
//!
//! 本文件由 verifier 独立编写，不复用现有测试的夹具与断言；覆盖 CSS 方言读取、
//! JSON/TOML 形状、三适配器等价、引用与嵌套环、复合值字段错误、有符号长度、
//! 字体栈、真实 `themes/base.css`、缓存与快照替换、公开解析上下文以及文档示例。
#![allow(clippy::float_cmp)]
#![allow(clippy::needless_raw_string_hashes)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::doc_markdown)]

use gelv_token::{
    CssAdapter, KvAdapter, Length, RawValue, SourceLocation, SourceToken, Stage, Token, TokenError,
    TokenStore,
};

const SPACE_3: Token<Length> = Token::new("space.3");
const SPACE_X: Token<Length> = Token::new("space.x");

/// 内嵌 CSS 源，源标识固定为 `css`。
fn css(content: &str) -> SourceToken {
    SourceToken::css_inline("css", "css", content)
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

/// 按字符计数、CRLF 视作一次换行，算出 `byte_index` 处 1-based 的 `line L, column C`。
fn position_at(source: &str, byte_index: usize) -> String {
    let mut line = 1_usize;
    let mut column = 1_usize;
    let mut chars = source[..byte_index].chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                line += 1;
                column = 1;
            }
            '\n' => {
                line += 1;
                column = 1;
            }
            _ => column += 1,
        }
    }
    format!("line {line}, column {column}")
}

/// `needle` 第 `occurrence` 次（0-based）出现处的行列。
fn position_of(source: &str, needle: &str, occurrence: usize) -> String {
    let mut from = 0_usize;
    let mut index = 0_usize;
    for _ in 0..=occurrence {
        index = source[from..]
            .find(needle)
            .map(|offset| from + offset)
            .expect("needle must appear");
        from = index + needle.len();
    }
    position_at(source, index)
}

/// 文件末尾处的行列。
fn eof_position(source: &str) -> String {
    position_at(source, source.len())
}

/// §3.4：文件结构、声明名、值语法与未闭合结构的读取错误都带精确的行列位置。
#[test]
fn css_syntax_errors_are_read_errors_with_exact_positions() {
    let cases: &[(&str, &str, &str, usize)] = &[
        (
            "body { --space-3: 8dp; }",
            "only a single `:root` rule",
            "body",
            0,
        ),
        (
            ":root:hover { --space-3: 8dp; }",
            "expected `:root` followed by `{`",
            ":root",
            0,
        ),
        (
            "@import url(a.css);",
            "only a single `:root` rule",
            "@import",
            0,
        ),
        (
            "@media (min-width: 1px) {}",
            "only a single `:root` rule",
            "@media",
            0,
        ),
        (
            ":root {}\n:root {}",
            "unexpected content after the `:root` rule",
            ":root",
            1,
        ),
        (
            ":root {} trailing",
            "unexpected content after the `:root` rule",
            "trailing",
            0,
        ),
        (":root { --space-3: 8dp }", "must end with `;`", "}", 0),
        (":root { --space-3: ; }", "missing a value", ";", 0),
        (
            ":root { color: red; }",
            "only `--token-name: value;` declarations",
            "color",
            0,
        ),
        (
            ":root { --space-3: 8dp, 16dp; }",
            "must end with `;`",
            ", 16dp",
            0,
        ),
        (
            ":root { --space-x: 8dp !important; }",
            "must end with `;`",
            "!",
            0,
        ),
        (
            ":root { --space-x: 8dp!important; }",
            "must end with `;`",
            "!",
            0,
        ),
        (
            ":root { --Space-3: 8dp; }",
            "invalid declaration name `--Space-3`",
            "--Space-3",
            0,
        ),
        (
            ":root { --space_3: 8dp; }",
            "invalid declaration name `--space_3`",
            "--space_3",
            0,
        ),
        (
            ":root { --space.3: 8dp; }",
            "invalid declaration name `--space.3`",
            "--space.3",
            0,
        ),
        (
            ":root { --space--3: 8dp; }",
            "invalid declaration name `--space--3`",
            "--space--3",
            0,
        ),
        (
            ":root { --space-3-: 8dp; }",
            "invalid declaration name `--space-3-`",
            "--space-3-",
            0,
        ),
        (
            ":root { --: 8dp; }",
            "invalid declaration name `--`",
            "--:",
            0,
        ),
        (
            ":root { --space-3 8dp; }",
            "expected `:` after declaration name",
            "8dp",
            0,
        ),
        (
            ":root { --space-3: 8dp; --space-3: 16dp; }",
            "duplicate token key `space.3`",
            "--space-3",
            1,
        ),
        (
            ":root { --space-3: { a: 1 }; }",
            "unexpected character `{` in a value",
            "{ a",
            0,
        ),
        (
            ":root { --space-3: [8dp, 16dp,]; }",
            "trailing comma",
            "]",
            0,
        ),
        (
            ":root { --space-3: [8dp 16dp]; }",
            "expected `,` or `]` in list",
            "16dp",
            0,
        ),
        (
            ":root { --space-3: 'x'; }",
            "unexpected character `'`",
            "'x'",
            0,
        ),
        (
            ":root { --space-3: 8dp 16dp; }",
            "must end with `;`",
            "16dp",
            0,
        ),
        (
            ":root { --space-3: var(--space-3, 16dp); }",
            "does not accept a fallback value",
            ", 16dp",
            0,
        ),
        (
            ":root { --space-3: var(--space-3,); }",
            "does not accept a fallback value",
            ",)",
            0,
        ),
        (":root { /* open", "unterminated comment", "/*", 0),
        ("/* open", "unterminated comment", "/*", 0),
        (":root { --space-3: [8dp", "unterminated list", "[8dp", 0),
        (
            ":root {\n  --space-3: \"abc\n}",
            "string literals cannot span lines",
            "\"abc",
            0,
        ),
        (
            ":root { --space-3: \"unterminated; }",
            "unterminated string literal",
            "\"unterminated",
            0,
        ),
    ];
    for (source_text, expected_message, needle, occurrence) in cases {
        let error = read_error(css(source_text), "css");
        assert!(
            error.message().contains(expected_message),
            "{source_text:?}: {:?} does not contain {expected_message:?}",
            error.message()
        );
        assert_eq!(
            error.location().map(str::to_owned),
            Some(position_of(source_text, needle, *occurrence)),
            "{source_text:?}: {}",
            error.message()
        );
    }

    // 文件提前结束指向文件末尾；未闭合结构指向开头。
    for (source_text, expected_message) in [
        (":root", "expected `{` after `:root`"),
        (":root { --space-3: 8dp;", "unterminated `:root` rule"),
        (":root { --space-3:", "missing a value"),
        ("", "only a single `:root` rule"),
    ] {
        let error = read_error(css(source_text), "css");
        assert!(
            error.message().contains(expected_message),
            "{source_text:?}: {}",
            error.message()
        );
        assert_eq!(
            error.location().map(str::to_owned),
            Some(eof_position(source_text)),
            "{source_text:?}"
        );
    }
    let unterminated = ":root {\n  --space-3: 8dp;\n  /* open";
    let error = read_error(css(unterminated), "css");
    assert_eq!(
        error.location().map(str::to_owned),
        Some(position_of(unterminated, "/*", 0))
    );
    assert_eq!(position_of(unterminated, "/*", 0), "line 3, column 3");
}

/// §3.4：全部列出的 CSS 原生函数与算术/转义/大写关键字都在读取阶段失败，并指向函数首字符。
#[test]
fn css_forbidden_functions_and_non_dialect_forms_are_rejected() {
    const FORBIDDEN: &[&str] = &[
        "calc",
        "min",
        "max",
        "clamp",
        "env",
        "attr",
        "url",
        "rgb",
        "rgba",
        "hsl",
        "hsla",
        "hwb",
        "lab",
        "lch",
        "oklab",
        "oklch",
        "color",
        "color-mix",
        "linear-gradient",
        "radial-gradient",
        "conic-gradient",
        "repeating-linear-gradient",
        "repeating-radial-gradient",
        "repeating-conic-gradient",
    ];
    for name in FORBIDDEN {
        let source_text = format!(":root {{ --space-x: {name}(1, 2); }}");
        let error = read_error(css(&source_text), "css");
        let expected = format!("`{name}()` is not supported");
        assert!(
            error.message().contains(&expected),
            "{name}: {}",
            error.message()
        );
        assert_eq!(
            error.location().map(str::to_owned),
            Some(position_of(&source_text, &format!("{name}("), 0)),
            "{name}"
        );
    }

    let cases: &[(&str, &str, &str)] = &[
        (
            ":root { --space-x: var(--space-3, 16dp); }",
            "fallback",
            ", 16dp",
        ),
        (
            ":root { --space-x: var(var(--space-3)); }",
            "expects a single `--token-name` variable name",
            "var(--space-3",
        ),
        (
            ":root { --space-x: Var(--space-3); }",
            "`Var(` is not a supported function",
            "Var(",
        ),
        (
            ":root { --space-x: var (--space-3); }",
            "bare identifier `var` is not a value",
            "var ",
        ),
        (
            ":root { --space-x: cubic-bezier/*c*/(1, 2, 3, 4); }",
            "bare identifier `cubic-bezier`",
            "cubic-bezier",
        ),
        (":root { --space-x: 4 + 4; }", "must end with `;`", "+"),
        (
            ":root { --space-x: \"a\\41b\"; }",
            "unsupported string escape",
            "\\41",
        ),
        (
            ":root { @media x; }",
            "only `--token-name: value;` declarations",
            "@media",
        ),
        (
            ":root { --space-x: TRUE; }",
            "bare identifier `TRUE`",
            "TRUE",
        ),
        (
            ":root { --space-x: Text-Style(); }",
            "`Text-Style(` is not a supported function",
            "Text-Style(",
        ),
        (":root { --space-x: +5; }", "unexpected character `+`", "+5"),
        (":root { --space-x: .5; }", "unexpected character `.`", ".5"),
        (
            ":root { --space-x: 5.; }",
            "expected digits after `.`",
            "5.",
        ),
        (":root { --space-x: -; }", "invalid number literal", "-;"),
        (":root { --space-x: 1e3; }", "must end with `;`", "3;"),
        (":root { --space-x: 8/*c*/dp; }", "must end with `;`", "dp;"),
        (
            ":root { --space-x: 8dp/*c*/ 16dp; }",
            "must end with `;`",
            "16dp",
        ),
        (
            ":root { --space-x: #; }",
            "expected hexadecimal digits after `#`",
            "#;",
        ),
    ];
    for (source_text, expected_message, needle) in cases {
        let error = read_error(css(source_text), "css");
        assert!(
            error.message().contains(expected_message),
            "{source_text:?}: {:?} does not contain {expected_message:?}",
            error.message()
        );
        assert_eq!(
            error.location().map(str::to_owned),
            Some(position_of(source_text, needle, 0)),
            "{source_text:?}: {}",
            error.message()
        );
    }

    let overflow = format!(":root {{ --space-x: {}; }}", "9".repeat(400));
    let error = read_error(css(&overflow), "css");
    assert!(error.message().contains("number literal must be finite"));
}

/// §3.4：行列按字符计数；CRLF 与制表符各自只算一个位置单位。
#[test]
fn css_positions_count_characters_tabs_and_crlf() {
    let chinese = ":root { --space-x: \"中文\" extra; }";
    let error = read_error(css(chinese), "css");
    assert!(error.message().contains("must end with `;`"));
    assert_eq!(error.location(), Some("line 1, column 25"));
    // 按字符而不是字节：如果按字节计，`中文` 会让列号多出 4。
    assert_eq!(
        chinese[..chinese.find("extra").expect("extra")]
            .chars()
            .count()
            + 1,
        25
    );

    let crlf = ":root {\r\n  --space-x: calc(1dp);\r\n}\r\n";
    let error = read_error(css(crlf), "css");
    assert!(error.message().contains("`calc()` is not supported"));
    assert_eq!(error.location(), Some("line 2, column 14"));
    assert_eq!(position_of(crlf, "calc(", 0), "line 2, column 14");

    let tabbed = ":root {\n\t--space-x: calc(1dp);\n}";
    let error = read_error(css(tabbed), "css");
    assert_eq!(error.location(), Some("line 2, column 13"));
    assert_eq!(position_of(tabbed, "calc(", 0), "line 2, column 13");
}

/// §3.4：可选的原生函数返回值都归一化成约定的 `RawValue`，声明 origin 指向声明名起点。
#[test]
fn css_adapter_normalizes_values_and_declaration_origins() {
    let source_text = r##"/* 头部注释 */
:root {
    --bool-true: true;
    --bool-false: false;
    --negative: -2;
    --decimal: 0.72;
    --dimension: -2.5dp;
    --hex: #0a141e;
    --hex-alpha: #0000001F;
    --empty-string: "";
    --escaped: "a \"quote\" and \\ backslash";
    --comment-in-string: "a/*keep*/b";
    --ease: cubic-bezier( 0.20,/*c*/-0.5 , 1,2 );
    --ref: var( /*c*/ --space-3 /*c*/ );
    --list: [[], [1, -2.5, true, "x"], [var(--space-3)]];
    --typed: text-style(tracking: -0.5dp, font_family: var(--font-ui), font_size: 14dp, font_weight: 400, line_height: 22dp);
    --nested-typed: foo(a: bar(b: -1), c: [shadow-layer(offset_x: -1dp, offset_y: 0dp, blur: 2dp, spread: -1dp, color: var(--color-shadow-contact))]);
    --space-3: 8dp;
}
"##;
    let batch = CssAdapter
        .read(&SourceLocation::inline("inline", source_text))
        .expect("the value forms must read");
    assert_eq!(batch.diagnostics.len(), 0);
    let value = |key: &str| -> &RawValue {
        &batch
            .entries
            .iter()
            .find(|entry| entry.key == key)
            .unwrap_or_else(|| panic!("missing {key}"))
            .value
    };
    assert_eq!(value("bool.true"), &RawValue::Bool(true));
    assert_eq!(value("bool.false"), &RawValue::Bool(false));
    assert_eq!(value("negative"), &RawValue::Number(-2.0));
    assert_eq!(value("decimal"), &RawValue::Number(0.72));
    assert_eq!(value("dimension"), &RawValue::String("-2.5dp".to_owned()));
    assert_eq!(value("hex"), &RawValue::String("#0a141e".to_owned()));
    assert_eq!(
        value("hex.alpha"),
        &RawValue::String("#0000001F".to_owned())
    );
    assert_eq!(value("empty.string"), &RawValue::String(String::new()));
    assert_eq!(
        value("escaped"),
        &RawValue::String("a \"quote\" and \\ backslash".to_owned())
    );
    assert_eq!(
        value("comment.in.string"),
        &RawValue::String("a/*keep*/b".to_owned())
    );
    assert_eq!(
        value("ease"),
        &RawValue::String("cubic-bezier(0.20, -0.5, 1, 2)".to_owned())
    );
    assert_eq!(value("ref"), &RawValue::Ref("space.3".to_owned()));
    assert_eq!(
        value("list"),
        &RawValue::List(vec![
            RawValue::List(Vec::new()),
            RawValue::List(vec![
                RawValue::Number(1.0),
                RawValue::Number(-2.5),
                RawValue::Bool(true),
                RawValue::String("x".to_owned()),
            ]),
            RawValue::List(vec![RawValue::Ref("space.3".to_owned())]),
        ])
    );
    let RawValue::Typed { type_name, fields } = value("typed") else {
        panic!("typed must be a typed value");
    };
    assert_eq!(type_name, "text-style");
    assert_eq!(fields.len(), 5);
    assert_eq!(
        fields.get("tracking"),
        Some(&RawValue::String("-0.5dp".to_owned()))
    );
    assert_eq!(
        fields.get("font_family"),
        Some(&RawValue::Ref("font.ui".to_owned()))
    );
    let RawValue::Typed { type_name, fields } = value("nested.typed") else {
        panic!("nested typed must be a typed value");
    };
    assert_eq!(type_name, "foo");
    let Some(RawValue::Typed {
        type_name: inner_name,
        ..
    }) = fields.get("a")
    else {
        panic!("nested foo must keep its typed child");
    };
    assert_eq!(inner_name, "bar");
    assert_eq!(value("space.3"), &RawValue::String("8dp".to_owned()));

    let origin = |key: &str| -> Option<&str> {
        batch
            .entries
            .iter()
            .find(|entry| entry.key == key)
            .and_then(|entry| entry.origin.as_deref())
    };
    assert_eq!(
        origin("space.3"),
        Some(position_of(source_text, "--space-3:", 0).as_str())
    );
    assert_eq!(
        origin("bool.true"),
        Some(position_of(source_text, "--bool-true", 0).as_str())
    );
    assert_eq!(
        origin("typed"),
        Some(position_of(source_text, "--typed", 0).as_str())
    );
    // 条目按 key 排序，保证适配器结果确定。
    let keys: Vec<&str> = batch
        .entries
        .iter()
        .map(|entry| entry.key.as_str())
        .collect();
    let mut sorted = keys.clone();
    sorted.sort_unstable();
    assert_eq!(keys, sorted);

    // 空规则与仅注释的规则合法，产生零条条目；无空白写法同样可读。
    let empty = CssAdapter
        .read(&SourceLocation::inline("empty", ":root { /* nothing */ }"))
        .expect("empty root rule");
    assert_eq!(empty.entries.len(), 0);
    let compact = CssAdapter
        .read(&SourceLocation::inline("compact", ":root{--space-3:8dp;}"))
        .expect("compact form");
    assert_eq!(compact.entries.len(), 1);
    assert_eq!(
        compact.entries[0].origin.as_deref(),
        Some("line 1, column 7")
    );
}

/// §3.4 注释等效空白：`var(--space-3/*c*/)` 应与 `var(--space-3 /*c*/)`、`var(/*c*/--space-3)` 等价。
/// 当前实现在读取阶段拒绝它（parse_var 把注释当成变量名的一部分），这是已上报的 bug。
#[test]
fn css_comment_adjacent_to_var_name_is_equivalent_to_whitespace() {
    let spaced = ":root { --space-3: 8dp; --space-x: var(--space-3 /*c*/); }";
    let leading = ":root { --space-3: 8dp; --space-x: var(/*c*/ --space-3); }";
    let adjacent = ":root { --space-3: 8dp; --space-x: var(--space-3/*c*/); }";
    for source_text in [spaced, leading, adjacent] {
        let batch = CssAdapter
            .read(&SourceLocation::inline("inline", source_text))
            .unwrap_or_else(|error| panic!("{source_text:?} must read: {error}"));
        let entry = batch
            .entries
            .iter()
            .find(|entry| entry.key == "space.x")
            .unwrap_or_else(|| panic!("missing space.x in {source_text:?}"));
        assert_eq!(entry.value, RawValue::Ref("space.3".to_owned()));
        let snapshot = TokenStore::new()
            .mount(css(source_text))
            .require(SPACE_3)
            .require(SPACE_X)
            .prepare()
            .unwrap_or_else(|error| panic!("{source_text:?} must prepare: {error}"));
        assert_eq!(snapshot.get(SPACE_X).dp(), 8.0);
    }
}
