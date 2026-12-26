//! 内置 CSS 适配器：读取受限的 CSS 自定义属性方言。
//!
//! 方言只有一个 `:root` 规则、扁平的 `--token-name: value;` 声明、
//! `var(--token-name)` 引用、`cubic-bezier(...)` 缓动、方括号列表与带字段的
//! 类型化值函数。适配器只做词法与归一化，不解释 token 类型语义。

use std::collections::{BTreeMap, HashSet};

use crate::adapter::{KvAdapter, SourceLocation};
use crate::error::AdapterError;
use crate::key::is_valid_key;
use crate::raw::{KvBatch, KvEntry, RawValue, is_valid_type_tag};

/// 读取阶段直接拒绝的 CSS 原生函数；它们不属于主题方言。
const FORBIDDEN_FUNCTIONS: &[&str] = &[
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

/// 内置 CSS 适配器。
///
/// 它读取受限的 CSS 自定义属性方言并归一化为扁平的 key -> `RawValue` 表；
/// 语法规则与错误位置见 `docs/design/liyunian-gelv/tokens.md` §3.4。
#[derive(Debug, Clone, Copy, Default)]
pub struct CssAdapter;

impl KvAdapter for CssAdapter {
    fn read(&self, location: &SourceLocation) -> Result<KvBatch, AdapterError> {
        let text = location.read_text()?;
        let mut parser = Parser::new(&text);
        let entries = parser.parse_root()?;
        Ok(KvBatch {
            entries,
            diagnostics: Vec::new(),
        })
    }
}

/// 源码中的行列位置；行列从 1 开始，列按字符计数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Position {
    /// 行号。
    line: usize,
    /// 列号。
    column: usize,
}

/// 一次解析的可变状态：字符缓冲与当前行列。
struct Parser {
    /// 源文本的字符序列；按字符而不是字节定位，列号因此对中文稳定。
    chars: Vec<char>,
    /// 下一个待读字符的下标。
    pos: usize,
    /// 当前位置的行号。
    line: usize,
    /// 当前位置的列号。
    column: usize,
}

impl Parser {
    /// 为一段文本创建解析器。
    fn new(text: &str) -> Self {
        Self {
            chars: text.chars().collect(),
            pos: 0,
            line: 1,
            column: 1,
        }
    }

    /// 当前行列。
    fn position(&self) -> Position {
        Position {
            line: self.line,
            column: self.column,
        }
    }

    /// 构造带行列位置的读取错误。
    fn error(position: Position, message: impl Into<String>) -> AdapterError {
        AdapterError::invalid(message).with_position(format!(
            "line {}, column {}",
            position.line, position.column
        ))
    }

    /// 查看当前字符而不消费。
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    /// 查看下一个字符而不消费。
    fn peek_next(&self) -> Option<char> {
        self.chars.get(self.pos + 1).copied()
    }

    /// 判断当前位置是否以给定字面量开头。
    fn at_literal(&self, literal: &str) -> bool {
        literal
            .chars()
            .enumerate()
            .all(|(offset, ch)| self.chars.get(self.pos + offset) == Some(&ch))
    }

    /// 消费一个字符并维护行列；CRLF 视为一次换行。
    fn bump(&mut self) -> Option<char> {
        let ch = *self.chars.get(self.pos)?;
        self.pos += 1;
        match ch {
            '\r' => {
                if self.chars.get(self.pos) == Some(&'\n') {
                    self.pos += 1;
                }
                self.line += 1;
                self.column = 1;
            }
            '\n' => {
                self.line += 1;
                self.column = 1;
            }
            _ => self.column += 1,
        }
        Some(ch)
    }

    /// 跳过空白与注释；未闭合的注释在开头位置报错。
    fn skip_trivia(&mut self) -> Result<(), AdapterError> {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\r' | '\n') => {
                    self.bump();
                }
                Some('/') if self.peek_next() == Some('*') => {
                    let start = self.position();
                    self.bump();
                    self.bump();
                    loop {
                        match self.peek() {
                            None => {
                                return Err(Self::error(
                                    start,
                                    "unterminated comment (missing `*/`)",
                                ));
                            }
                            Some('*') if self.peek_next() == Some('/') => {
                                self.bump();
                                self.bump();
                                break;
                            }
                            Some(_) => {
                                self.bump();
                            }
                        }
                    }
                }
                _ => break,
            }
        }
        Ok(())
    }

    /// 解析整份源：唯一一个 `:root` 规则与其中的扁平声明。
    fn parse_root(&mut self) -> Result<Vec<KvEntry>, AdapterError> {
        self.skip_trivia()?;
        let start = self.position();
        if !self.at_literal(":root") {
            return Err(Self::error(
                start,
                "only a single `:root` rule is allowed; selectors and at-rules are not supported",
            ));
        }
        for _ in 0..5 {
            self.bump();
        }
        if let Some(ch) = self.peek()
            && !(ch.is_whitespace() || ch == '{' || ch == '/')
        {
            return Err(Self::error(start, "expected `:root` followed by `{`"));
        }
        self.skip_trivia()?;
        let brace_pos = self.position();
        if self.peek() != Some('{') {
            return Err(Self::error(brace_pos, "expected `{` after `:root`"));
        }
        self.bump();
        let mut seen: HashSet<String> = HashSet::new();
        let mut entries: Vec<KvEntry> = Vec::new();
        loop {
            self.skip_trivia()?;
            match self.peek() {
                None => {
                    return Err(Self::error(
                        self.position(),
                        "unterminated `:root` rule: expected `}`",
                    ));
                }
                Some('}') => {
                    self.bump();
                    break;
                }
                Some(_) => {
                    entries.push(self.parse_declaration(&mut seen)?);
                }
            }
        }
        self.skip_trivia()?;
        if self.peek().is_some() {
            return Err(Self::error(
                self.position(),
                "unexpected content after the `:root` rule; a source may contain only one `:root` rule",
            ));
        }
        entries.sort_by(|left, right| left.key.cmp(&right.key));
        Ok(entries)
    }

    /// 解析一条 `--token-name: value;` 声明并映射成 key。
    fn parse_declaration(&mut self, seen: &mut HashSet<String>) -> Result<KvEntry, AdapterError> {
        let start = self.position();
        if !(self.peek() == Some('-') && self.peek_next() == Some('-')) {
            return Err(Self::error(
                start,
                "only `--token-name: value;` declarations are allowed inside `:root`",
            ));
        }
        self.bump();
        self.bump();
        let mut name = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
                name.push(ch);
                self.bump();
            } else {
                break;
            }
        }
        let valid = !name.is_empty()
            && name.split('-').all(|segment| {
                !segment.is_empty()
                    && segment
                        .bytes()
                        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            });
        if !valid {
            return Err(Self::error(
                start,
                format!(
                    "invalid declaration name `--{name}`: use lowercase ASCII letters and digits joined by single hyphens"
                ),
            ));
        }
        let key = name.replace('-', ".");
        self.skip_trivia()
            .map_err(|error| error.with_key(key.as_str()))?;
        let colon_pos = self.position();
        if self.peek() != Some(':') {
            return Err(Self::error(
                colon_pos,
                format!("expected `:` after declaration name `--{name}`"),
            )
            .with_key(key));
        }
        self.bump();
        self.skip_trivia()
            .map_err(|error| error.with_key(key.as_str()))?;
        if matches!(self.peek(), None | Some(';' | '}')) {
            return Err(Self::error(
                self.position(),
                format!("declaration `--{name}` is missing a value"),
            )
            .with_key(key));
        }
        let value = self
            .parse_value()
            .map_err(|error| error.with_key(key.as_str()))?;
        self.skip_trivia()
            .map_err(|error| error.with_key(key.as_str()))?;
        let semi_pos = self.position();
        if self.peek() != Some(';') {
            return Err(Self::error(
                semi_pos,
                format!("declaration `--{name}` must end with `;`"),
            )
            .with_key(key));
        }
        self.bump();
        if !seen.insert(key.clone()) {
            return Err(Self::error(
                start,
                format!("duplicate token key `{key}` in the same source"),
            )
            .with_key(key));
        }
        let origin = format!("line {}, column {}", start.line, start.column);
        Ok(KvEntry::new(key, value).with_origin(origin))
    }

    /// 解析一个值位置的词法单元。
    fn parse_value(&mut self) -> Result<RawValue, AdapterError> {
        let start = self.position();
        let Some(ch) = self.peek() else {
            return Err(Self::error(start, "expected a value"));
        };
        match ch {
            '"' => self.parse_string(),
            '[' => self.parse_list(),
            '#' => self.parse_hash(),
            '-' | '0'..='9' => self.parse_number_or_dimension(),
            'a'..='z' | 'A'..='Z' => self.parse_identifier_or_function(),
            _ => Err(Self::error(
                start,
                format!("unexpected character `{ch}` in a value"),
            )),
        }
    }

    /// 解析双引号字符串；只支持引号与反斜杠两种转义。
    fn parse_string(&mut self) -> Result<RawValue, AdapterError> {
        let start = self.position();
        self.bump();
        let mut text = String::new();
        loop {
            match self.peek() {
                None => return Err(Self::error(start, "unterminated string literal")),
                Some('\n' | '\r') => {
                    return Err(Self::error(start, "string literals cannot span lines"));
                }
                Some('"') => {
                    self.bump();
                    return Ok(RawValue::String(text));
                }
                Some('\\') => {
                    let escape_pos = self.position();
                    self.bump();
                    match self.peek() {
                        Some('"') => {
                            text.push('"');
                            self.bump();
                        }
                        Some('\\') => {
                            text.push('\\');
                            self.bump();
                        }
                        Some(other) => {
                            return Err(Self::error(
                                escape_pos,
                                format!(
                                    "unsupported string escape `\\{other}`; only quote and backslash can be escaped"
                                ),
                            ));
                        }
                        None => return Err(Self::error(start, "unterminated string literal")),
                    }
                }
                Some(ch) => {
                    text.push(ch);
                    self.bump();
                }
            }
        }
    }

    /// 解析 `#` 开头的十六进制颜色记号，结果是原文 String。
    fn parse_hash(&mut self) -> Result<RawValue, AdapterError> {
        let start = self.position();
        self.bump();
        let mut digits = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_ascii_alphanumeric() {
                digits.push(ch);
                self.bump();
            } else {
                break;
            }
        }
        if digits.is_empty() {
            return Err(Self::error(start, "expected hexadecimal digits after `#`"));
        }
        Ok(RawValue::String(format!("#{digits}")))
    }

    /// 扫描十进制数字字面量，把原文字符追加到 `raw` 并返回数值。
    fn scan_number(&mut self, raw: &mut String) -> Result<f64, AdapterError> {
        let start = self.position();
        if self.peek() == Some('-') {
            raw.push('-');
            self.bump();
        }
        let digits_start = raw.len();
        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() {
                raw.push(ch);
                self.bump();
            } else {
                break;
            }
        }
        if raw.len() == digits_start {
            return Err(Self::error(start, "invalid number literal"));
        }
        if self.peek() == Some('.') {
            raw.push('.');
            self.bump();
            let fraction_start = raw.len();
            while let Some(ch) = self.peek() {
                if ch.is_ascii_digit() {
                    raw.push(ch);
                    self.bump();
                } else {
                    break;
                }
            }
            if raw.len() == fraction_start {
                return Err(Self::error(
                    start,
                    "invalid number literal: expected digits after `.`",
                ));
            }
        }
        let value: f64 = raw
            .parse()
            .map_err(|_| Self::error(start, "invalid number literal"))?;
        if !value.is_finite() {
            return Err(Self::error(start, "number literal must be finite"));
        }
        Ok(value)
    }

    /// 解析数值与带单位字面量；数字加字母成为原文字符串。
    fn parse_number_or_dimension(&mut self) -> Result<RawValue, AdapterError> {
        let mut raw = String::new();
        let value = self.scan_number(&mut raw)?;
        if let Some(ch) = self.peek()
            && ch.is_ascii_alphabetic()
        {
            while let Some(letter) = self.peek() {
                if letter.is_ascii_alphabetic() {
                    raw.push(letter);
                    self.bump();
                } else {
                    break;
                }
            }
            return Ok(RawValue::String(raw));
        }
        Ok(RawValue::Number(value))
    }

    /// 解析布尔关键字或函数调用。
    fn parse_identifier_or_function(&mut self) -> Result<RawValue, AdapterError> {
        let start = self.position();
        let mut name = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_ascii_alphanumeric() || ch == '-' {
                name.push(ch);
                self.bump();
            } else {
                break;
            }
        }
        if self.peek() == Some('(') {
            return self.parse_function(&name, start);
        }
        match name.as_str() {
            "true" => Ok(RawValue::Bool(true)),
            "false" => Ok(RawValue::Bool(false)),
            _ => Err(Self::error(
                start,
                format!("bare identifier `{name}` is not a value; strings need double quotes"),
            )),
        }
    }

    /// 按函数名分派：`var`、`cubic-bezier` 或带字段的类型化值函数。
    fn parse_function(&mut self, name: &str, start: Position) -> Result<RawValue, AdapterError> {
        match name {
            "var" => self.parse_var(),
            "cubic-bezier" => self.parse_cubic_bezier(),
            _ if FORBIDDEN_FUNCTIONS.contains(&name) => Err(Self::error(
                start,
                format!("the CSS function `{name}()` is not supported in this dialect"),
            )),
            _ => {
                if !is_valid_type_tag(name) {
                    return Err(Self::error(
                        start,
                        format!(
                            "`{name}(` is not a supported function; exposed type names must be lowercase kebab-case"
                        ),
                    ));
                }
                self.parse_typed_value(name)
            }
        }
    }

    /// 解析 `var(--token-name)` 引用；不接受回退值或第二个参数。
    fn parse_var(&mut self) -> Result<RawValue, AdapterError> {
        self.bump();
        self.skip_trivia()?;
        let arg_pos = self.position();
        let mut name = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_whitespace() || ch == ',' || ch == ')' || ch == '/' {
                break;
            }
            name.push(ch);
            self.bump();
        }
        if !name.starts_with("--") || name.len() <= 2 {
            return Err(Self::error(
                arg_pos,
                "var() expects a single `--token-name` variable name",
            ));
        }
        let key = name[2..].replace('-', ".");
        if !is_valid_key(&key) {
            return Err(Self::error(
                arg_pos,
                format!("invalid variable name `{name}` inside `var()`"),
            ));
        }
        self.skip_trivia()?;
        match self.peek() {
            Some(')') => {
                self.bump();
                Ok(RawValue::Ref(key))
            }
            Some(',') => Err(Self::error(
                self.position(),
                "`var()` does not accept a fallback value",
            )),
            _ => Err(Self::error(
                self.position(),
                "expected `)` after variable name",
            )),
        }
    }

    /// 解析 `cubic-bezier(a, b, c, d)` 并归一化成规范字符串。
    fn parse_cubic_bezier(&mut self) -> Result<RawValue, AdapterError> {
        self.bump();
        let mut numbers: Vec<String> = Vec::with_capacity(4);
        for index in 0..4 {
            self.skip_trivia()?;
            let number_pos = self.position();
            match self.peek() {
                Some(ch) if ch == '-' || ch.is_ascii_digit() => {}
                _ => {
                    return Err(Self::error(
                        number_pos,
                        "cubic-bezier() needs exactly four comma-separated numbers",
                    ));
                }
            }
            let mut raw = String::new();
            let _number = self.scan_number(&mut raw)?;
            numbers.push(raw);
            self.skip_trivia()?;
            if index < 3 {
                if self.peek() != Some(',') {
                    return Err(Self::error(
                        self.position(),
                        "cubic-bezier() needs exactly four comma-separated numbers",
                    ));
                }
                self.bump();
            } else if self.peek() == Some(')') {
                self.bump();
            } else {
                return Err(Self::error(
                    self.position(),
                    "cubic-bezier() needs exactly four comma-separated numbers",
                ));
            }
        }
        Ok(RawValue::String(format!(
            "cubic-bezier({})",
            numbers.join(", ")
        )))
    }

    /// 解析 `[value, value, ...]` 列表。
    fn parse_list(&mut self) -> Result<RawValue, AdapterError> {
        let start = self.position();
        self.bump();
        let mut items: Vec<RawValue> = Vec::new();
        self.skip_trivia()?;
        if self.peek() == Some(']') {
            self.bump();
            return Ok(RawValue::List(items));
        }
        loop {
            match self.peek() {
                None => return Err(Self::error(start, "unterminated list: expected `]`")),
                Some(']') => return Err(Self::error(self.position(), "expected a value in list")),
                Some(_) => {}
            }
            items.push(self.parse_value()?);
            self.skip_trivia()?;
            match self.peek() {
                Some(',') => {
                    self.bump();
                    self.skip_trivia()?;
                    match self.peek() {
                        Some(']') => {
                            return Err(Self::error(
                                self.position(),
                                "trailing comma is not allowed in a list",
                            ));
                        }
                        None => return Err(Self::error(start, "unterminated list: expected `]`")),
                        Some(_) => {}
                    }
                }
                Some(']') => {
                    self.bump();
                    break;
                }
                None => return Err(Self::error(start, "unterminated list: expected `]`")),
                Some(_) => return Err(Self::error(self.position(), "expected `,` or `]` in list")),
            }
        }
        Ok(RawValue::List(items))
    }

    /// 解析 `type-name(field: value, ...)` 类型化值函数。
    fn parse_typed_value(&mut self, type_name: &str) -> Result<RawValue, AdapterError> {
        self.bump();
        let mut fields: BTreeMap<String, RawValue> = BTreeMap::new();
        self.skip_trivia()?;
        if self.peek() == Some(')') {
            self.bump();
            return Ok(RawValue::Typed {
                type_name: type_name.to_owned(),
                fields,
            });
        }
        loop {
            let field_pos = self.position();
            let mut field = String::new();
            while let Some(ch) = self.peek() {
                if ch.is_ascii_alphanumeric() || ch == '_' {
                    field.push(ch);
                    self.bump();
                } else {
                    break;
                }
            }
            let valid = field
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_lowercase())
                && field
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
            if !valid {
                return Err(Self::error(
                    field_pos,
                    "typed values use `field: value` arguments with lowercase snake_case field names",
                ));
            }
            self.skip_trivia()?;
            if self.peek() != Some(':') {
                return Err(Self::error(
                    self.position(),
                    format!("expected `:` after field `{field}`"),
                ));
            }
            self.bump();
            self.skip_trivia()?;
            if matches!(self.peek(), None | Some(',' | ')')) {
                return Err(Self::error(
                    self.position(),
                    format!("field `{field}` is missing a value"),
                ));
            }
            let value = self.parse_value()?;
            if fields.insert(field.clone(), value).is_some() {
                return Err(Self::error(
                    field_pos,
                    format!("duplicate field `{field}` in `{type_name}(...)` value"),
                ));
            }
            self.skip_trivia()?;
            match self.peek() {
                Some(',') => {
                    self.bump();
                    self.skip_trivia()?;
                    if self.peek() == Some(')') {
                        return Err(Self::error(
                            self.position(),
                            format!("trailing comma is not allowed in `{type_name}(...)` value"),
                        ));
                    }
                }
                Some(')') => {
                    self.bump();
                    break;
                }
                _ => {
                    return Err(Self::error(
                        self.position(),
                        format!("expected `,` or `)` in `{type_name}(...)` value"),
                    ));
                }
            }
        }
        Ok(RawValue::Typed {
            type_name: type_name.to_owned(),
            fields,
        })
    }
}
