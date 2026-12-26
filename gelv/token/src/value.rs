//! 类型化的 token 值及其转换器。
//!
//! 每个值类型都实现 [`TokenValue`]，负责把 [`RawValue`] 转换成
//! 缓存在主题快照里的类型化对象。转换器会校验完整的字面量
//! 格式；没有回退，也不做夹取。

use std::collections::HashSet;

use crate::context::ParseContext;
use crate::error::TokenValueError;
use crate::raw::RawValue;

/// 类型化的 token 值。
pub trait TokenValue: Clone + Send + Sync + 'static {
    /// 用于诊断、可供人阅读的类型名。
    const TYPE_NAME: &'static str;

    /// 解析并校验一个原始 token 值。
    ///
    /// 标量转换器不需要引用解析，可以忽略上下文；复合值转换器通过
    /// [`ParseContext`] 解析字段与列表里的引用，并构造字段路径。
    ///
    /// # Errors
    ///
    /// 当字面量形状不对，或值对该类型非法时，
    /// 返回 [`TokenValueError`]。
    fn from_raw(raw: &RawValue, ctx: &ParseContext<'_>) -> Result<Self, TokenValueError>;
}

/// 要求原始值是字符串，否则给出“期望字符串”的转换错误。
fn expect_string<'a>(raw: &'a RawValue, expected: &str) -> Result<&'a str, TokenValueError> {
    match raw {
        RawValue::String(value) => Ok(value),
        other => Err(TokenValueError::new(format!(
            "expected a string value ({expected}), got {}",
            other.summary()
        ))),
    }
}

/// 解析不带单位的十进制数；只接受数字、可选负号与最多一个小数点，并拒绝非有限值。
fn parse_decimal(text: &str) -> Result<f64, TokenValueError> {
    let body = text.strip_prefix('-').unwrap_or(text);
    let valid = !body.is_empty()
        && body
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.')
        && body.bytes().filter(|byte| *byte == b'.').count() <= 1
        && !body.starts_with('.')
        && !body.ends_with('.');
    if !valid {
        return Err(TokenValueError::new(format!(
            "`{text}` is not a decimal number"
        )));
    }
    let value: f64 = text
        .parse()
        .map_err(|_| TokenValueError::new(format!("`{text}` is not a decimal number")))?;
    if !value.is_finite() {
        return Err(TokenValueError::new(format!("`{text}` is not finite")));
    }
    Ok(value)
}

/// 普通数字 token（例如透明度系数）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Number(f64);

impl Number {
    /// 数值。
    #[must_use]
    pub const fn get(self) -> f64 {
        self.0
    }
}

impl TokenValue for Number {
    const TYPE_NAME: &'static str = "Number";

    fn from_raw(raw: &RawValue, _ctx: &ParseContext<'_>) -> Result<Self, TokenValueError> {
        match raw {
            RawValue::Number(value) if value.is_finite() => Ok(Self(*value)),
            RawValue::Number(_) => Err(TokenValueError::new("number must be finite")),
            other => Err(TokenValueError::new(format!(
                "expected a number, got {}",
                other.summary()
            ))),
        }
    }
}

/// 解析 `dp` 长度；除非 `allow_negative` 为真，否则拒绝负值。
pub(crate) fn parse_length(text: &str, allow_negative: bool) -> Result<f64, TokenValueError> {
    let Some(number) = text.strip_suffix("dp") else {
        return Err(TokenValueError::new(format!(
            "length must use the `dp` unit (for example `8dp`), got `{text}`"
        )));
    };
    if !allow_negative && number.starts_with('-') {
        return Err(TokenValueError::new(format!(
            "length must not be negative, got `{text}`"
        )));
    }
    parse_decimal(number)
}

/// 以设备无关像素（`dp`）表示的逻辑长度。
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Length(f64);

impl Length {
    /// 以 `dp` 为单位的长度值。
    #[must_use]
    pub const fn dp(self) -> f64 {
        self.0
    }
}

impl TokenValue for Length {
    const TYPE_NAME: &'static str = "Length";

    fn from_raw(raw: &RawValue, _ctx: &ParseContext<'_>) -> Result<Self, TokenValueError> {
        let text = expect_string(raw, "8dp")?;
        Ok(Self(parse_length(text, false)?))
    }
}

/// 可带负号的逻辑长度，供阴影偏移、`spread` 与字距使用。
///
/// 它与 [`Length`] 并列而不是同一类型：普通长度仍拒绝负值，
/// 只有明确声明允许负号的字段才接收带负号的 `dp` 字面量。
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct SignedLength(f64);

impl SignedLength {
    /// 以 `dp` 为单位的长度值。
    #[must_use]
    pub const fn dp(self) -> f64 {
        self.0
    }
}

impl TokenValue for SignedLength {
    const TYPE_NAME: &'static str = "SignedLength";

    fn from_raw(raw: &RawValue, _ctx: &ParseContext<'_>) -> Result<Self, TokenValueError> {
        let text = expect_string(raw, "-2dp")?;
        Ok(Self(parse_length(text, true)?))
    }
}

/// 以毫秒为单位的时长。
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Duration(f64);

impl Duration {
    /// 以毫秒为单位的时长值。
    #[must_use]
    pub const fn ms(self) -> f64 {
        self.0
    }
}

impl TokenValue for Duration {
    const TYPE_NAME: &'static str = "Duration";

    fn from_raw(raw: &RawValue, _ctx: &ParseContext<'_>) -> Result<Self, TokenValueError> {
        let text = expect_string(raw, "90ms")?;
        let Some(number) = text.strip_suffix("ms") else {
            return Err(TokenValueError::new(format!(
                "duration must use the `ms` unit (for example `90ms`), got `{text}`"
            )));
        };
        if number.starts_with('-') {
            return Err(TokenValueError::new(format!(
                "duration must not be negative, got `{text}`"
            )));
        }
        Ok(Self(parse_decimal(number)?))
    }
}

/// sRGB 颜色，各分量归一化到 `0..=1`。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    r: f64,
    g: f64,
    b: f64,
    a: f64,
}

impl Color {
    /// 把 `#RRGGBB` 或 `#RRGGBBAA` 解析为归一化的 sRGB 分量。
    ///
    /// # Errors
    ///
    /// 其他写法一律报错，包括 `#RGB` 简写与非法十六进制数字。
    pub fn from_hex(text: &str) -> Result<Self, TokenValueError> {
        let bytes = text.as_bytes();
        let length_ok = bytes.len() == 7 || bytes.len() == 9;
        let format_ok =
            bytes.first() == Some(&b'#') && bytes[1..].iter().all(u8::is_ascii_hexdigit);
        if !length_ok || !format_ok {
            return Err(TokenValueError::new(format!(
                "invalid color `{text}`: expected #RRGGBB or #RRGGBBAA"
            )));
        }
        let red = hex_channel(bytes, 1);
        let green = hex_channel(bytes, 3);
        let blue = hex_channel(bytes, 5);
        let alpha = if bytes.len() == 9 {
            hex_channel(bytes, 7)
        } else {
            1.0
        };
        Ok(Self {
            r: red,
            g: green,
            b: blue,
            a: alpha,
        })
    }

    /// 红色分量，范围 `0..=1`。
    #[must_use]
    pub const fn r(self) -> f64 {
        self.r
    }

    /// 绿色分量，范围 `0..=1`。
    #[must_use]
    pub const fn g(self) -> f64 {
        self.g
    }

    /// 蓝色分量，范围 `0..=1`。
    #[must_use]
    pub const fn b(self) -> f64 {
        self.b
    }

    /// 透明度分量，范围 `0..=1`。
    #[must_use]
    pub const fn a(self) -> f64 {
        self.a
    }
}

impl TokenValue for Color {
    const TYPE_NAME: &'static str = "Color";

    fn from_raw(raw: &RawValue, _ctx: &ParseContext<'_>) -> Result<Self, TokenValueError> {
        match raw {
            RawValue::String(text) => Self::from_hex(text),
            other => Err(TokenValueError::new(format!(
                "expected a hex color string (#RRGGBB or #RRGGBBAA), got {}",
                other.summary()
            ))),
        }
    }
}

/// 把一个 ASCII 十六进制字符转换为 0..=15。
fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// 把两个十六进制字符转换为归一化到 0..=1 的分量。
fn hex_channel(bytes: &[u8], offset: usize) -> f64 {
    // `Color::from_hex` 已经校验过这两个字节都是十六进制数字。
    let high = hex_nibble(bytes[offset]).unwrap_or(0);
    let low = hex_nibble(bytes[offset + 1]).unwrap_or(0);
    f64::from((high << 4) | low) / 255.0
}

/// 范围在 `1..=1000` 的字重。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FontWeight(u16);

impl FontWeight {
    /// 字重数值。
    #[must_use]
    pub const fn value(self) -> u16 {
        self.0
    }
}

impl TokenValue for FontWeight {
    const TYPE_NAME: &'static str = "FontWeight";

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn from_raw(raw: &RawValue, _ctx: &ParseContext<'_>) -> Result<Self, TokenValueError> {
        match raw {
            RawValue::Number(value)
                if value.is_finite()
                    && value.fract() == 0.0
                    && *value >= 1.0
                    && *value <= 1000.0 =>
            {
                Ok(Self(*value as u16))
            }
            RawValue::Number(value) => Err(TokenValueError::new(format!(
                "font weight must be an integer in 1..=1000, got {value}"
            ))),
            other => Err(TokenValueError::new(format!(
                "expected a numeric font weight in 1..=1000, got {}",
                other.summary()
            ))),
        }
    }
}

/// 字体族名称。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFamily(String);

impl FontFamily {
    /// 字体族名。
    #[must_use]
    pub fn name(&self) -> &str {
        &self.0
    }
}

impl TokenValue for FontFamily {
    const TYPE_NAME: &'static str = "FontFamily";

    fn from_raw(raw: &RawValue, _ctx: &ParseContext<'_>) -> Result<Self, TokenValueError> {
        match raw {
            RawValue::String(name) if !name.trim().is_empty() => Ok(Self(name.clone())),
            RawValue::String(_) => Err(TokenValueError::new("font family name must not be empty")),
            other => Err(TokenValueError::new(format!(
                "expected a font family name string, got {}",
                other.summary()
            ))),
        }
    }
}

/// 有序的字体族回退链，承载字体角色（`font.ui`、`font.mono`、`font.emoji`）。
///
/// 一个 `FontStack` 是非空、有序、无重复的字体族名列表；列表顺序就是
/// 回退顺序，通用族名（如 `sans-serif`）作为普通字符串写在末尾。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontStack(Vec<FontFamily>);

impl FontStack {
    /// 按回退顺序排列的字体族名。
    #[must_use]
    pub fn families(&self) -> &[FontFamily] {
        &self.0
    }
}

impl TokenValue for FontStack {
    const TYPE_NAME: &'static str = "FontStack";

    fn from_raw(raw: &RawValue, ctx: &ParseContext<'_>) -> Result<Self, TokenValueError> {
        let RawValue::List(items) = raw else {
            return Err(ctx.error(format!(
                "expected an ordered list of font family names (FontStack), got {}",
                raw.summary()
            )));
        };
        if items.is_empty() {
            return Err(ctx.error("font stack must contain at least one font family"));
        }
        let mut families = Vec::with_capacity(items.len());
        let mut seen: HashSet<&str> = HashSet::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let item_ctx = ctx.item(index);
            let RawValue::String(name) = item else {
                return Err(item_ctx.error(format!(
                    "font stack entries must be font family name strings, got {}",
                    item.summary()
                )));
            };
            if name.trim().is_empty() {
                return Err(item_ctx.error("font family name must not be empty"));
            }
            if !seen.insert(name.as_str()) {
                return Err(item_ctx.error(format!("duplicate font family `{name}` in font stack")));
            }
            families.push(FontFamily(name.clone()));
        }
        Ok(Self(families))
    }
}

/// cubic-bezier 缓动曲线。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Easing {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

impl Easing {
    /// 解析 `cubic-bezier(x1, y1, x2, y2)` 曲线。
    ///
    /// # Errors
    ///
    /// 当文本不是恰好一个 `cubic-bezier(...)` 调用、
    /// 四个有限数值不全、或控制点 x 超出 `0..=1` 时返回错误。
    pub fn from_css(text: &str) -> Result<Self, TokenValueError> {
        let Some(body) = text
            .strip_prefix("cubic-bezier(")
            .and_then(|rest| rest.strip_suffix(')'))
        else {
            return Err(TokenValueError::new(format!(
                "easing must be written as cubic-bezier(x1, y1, x2, y2), got `{text}`"
            )));
        };
        let parts: Vec<&str> = body.split(',').map(str::trim).collect();
        if parts.len() != 4 {
            return Err(TokenValueError::new(format!(
                "cubic-bezier needs exactly four numbers, got `{text}`"
            )));
        }
        let values: Vec<f64> = parts
            .iter()
            .map(|part| parse_decimal(part))
            .collect::<Result<_, _>>()?;
        let [x1, y1, x2, y2] = values.as_slice() else {
            return Err(TokenValueError::new("cubic-bezier needs four numbers"));
        };
        if !(0.0..=1.0).contains(x1) || !(0.0..=1.0).contains(x2) {
            return Err(TokenValueError::new(format!(
                "cubic-bezier x control points must be within 0..=1, got `{text}`"
            )));
        }
        Ok(Self {
            x1: *x1,
            y1: *y1,
            x2: *x2,
            y2: *y2,
        })
    }

    /// 第一个控制点的 x 坐标。
    #[must_use]
    pub const fn x1(self) -> f64 {
        self.x1
    }

    /// 第一个控制点的 y 坐标。
    #[must_use]
    pub const fn y1(self) -> f64 {
        self.y1
    }

    /// 第二个控制点的 x 坐标。
    #[must_use]
    pub const fn x2(self) -> f64 {
        self.x2
    }

    /// 第二个控制点的 y 坐标。
    #[must_use]
    pub const fn y2(self) -> f64 {
        self.y2
    }
}

impl TokenValue for Easing {
    const TYPE_NAME: &'static str = "Easing";

    fn from_raw(raw: &RawValue, _ctx: &ParseContext<'_>) -> Result<Self, TokenValueError> {
        match raw {
            RawValue::String(text) => Self::from_css(text),
            other => Err(TokenValueError::new(format!(
                "expected a cubic-bezier string, got {}",
                other.summary()
            ))),
        }
    }
}
