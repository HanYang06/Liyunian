//! 与格式无关的原始 token 值，以及适配器产出的 KV 批次。

use std::collections::BTreeMap;

/// 尚未做类型转换的原始 token 值。
#[derive(Debug, Clone, PartialEq)]
pub enum RawValue {
    /// 布尔字面量。
    Bool(bool),
    /// 数值字面量。
    Number(f64),
    /// 字符串字面量。
    String(String),
    /// 列表字面量；保持顺序。
    List(Vec<RawValue>),
    /// 映射字面量。
    Map(BTreeMap<String, RawValue>),
    /// 带类型标签的复合值，例如 CSS 的 `text-style(...)` 或 JSON 的
    /// `{ "$type": "text-style", ... }`。
    Typed {
        /// 类型标签，小写 kebab-case。
        type_name: String,
        /// 复合值的字段表；字段名保留原始写法。
        fields: BTreeMap<String, RawValue>,
    },
    /// 对另一个 token key 的引用，写法为 `{ "$ref": "target.key" }`。
    Ref(String),
}

impl RawValue {
    /// 用于诊断的确定性单行值摘要。
    #[must_use]
    pub fn summary(&self) -> String {
        let text = match self {
            Self::Bool(value) => format!("bool {value}"),
            Self::Number(value) => format!("number {value}"),
            Self::String(value) => format!("string {value:?}"),
            Self::List(items) => format!("list of {} item(s)", items.len()),
            Self::Map(map) => format!("map with {} entries", map.len()),
            Self::Typed { type_name, fields } => {
                format!("{type_name} with {} field(s)", fields.len())
            }
            Self::Ref(target) => format!("reference {target:?}"),
        };
        truncate(&text, 160)
    }
}

/// 判断类型标签是否符合小写 kebab-case 语法（例如 `text-style`）。
///
/// 类型标签在 CSS 中作函数名、在 JSON/TOML 中作 `$type` 的值；
/// 两者共用这一条语法。
#[must_use]
pub(crate) fn is_valid_type_tag(tag: &str) -> bool {
    let mut chars = tag.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() {
        return false;
    }
    chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
}

/// 按字符数截断摘要，超出时追加省略号。
fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let mut result: String = text.chars().take(limit).collect();
    result.push('…');
    result
}

/// 适配器产出的一条扁平化 key/value 条目。
#[derive(Debug, Clone, PartialEq)]
pub struct KvEntry {
    /// 扁平化后的 token key；读入 store 时校验语法。
    pub key: String,
    /// 该 key 对应的原始值。
    pub value: RawValue,
    /// 适配器给出的来源信息（例如位置），未知时为 `None`。
    pub origin: Option<String>,
}

impl KvEntry {
    /// 创建不带来源信息的条目。
    #[must_use]
    pub fn new(key: impl Into<String>, value: RawValue) -> Self {
        Self {
            key: key.into(),
            value,
            origin: None,
        }
    }

    /// 创建带适配器来源信息的条目。
    #[must_use]
    pub fn with_origin(mut self, origin: impl Into<String>) -> Self {
        self.origin = Some(origin.into());
        self
    }
}

/// 适配器报告的非致命诊断。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KvDiagnostic {
    /// 诊断消息。
    message: String,
    /// 可选来源信息。
    origin: Option<String>,
}

impl KvDiagnostic {
    /// 用消息和可选的来源信息创建诊断。
    #[must_use]
    pub fn new(message: impl Into<String>, origin: Option<String>) -> Self {
        Self {
            message: message.into(),
            origin,
        }
    }

    /// 诊断消息。
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// 适配器提供的来源信息。
    #[must_use]
    pub fn origin(&self) -> Option<&str> {
        self.origin.as_deref()
    }
}

/// 读取一份 KV 源后归一化的结果。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KvBatch {
    /// 适配器产出的扁平化条目。
    pub entries: Vec<KvEntry>,
    /// 读取期间收集的非致命诊断。
    pub diagnostics: Vec<KvDiagnostic>,
}
