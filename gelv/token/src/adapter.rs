//! KV 适配器与宿主创建的源句柄。

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use serde::Deserialize;
use serde::de::{self, MapAccess, SeqAccess, Visitor};

use crate::css::CssAdapter;
use crate::error::AdapterError;
use crate::raw::{KvBatch, KvEntry, RawValue, is_valid_type_tag};

/// 源所在的位置；具体怎么读由适配器决定。
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SourceLocation {
    /// 磁盘上的文件；内置适配器按 UTF-8 文本读取。
    File(PathBuf),
    /// 内嵌在进程中的文本。
    Inline {
        /// 内嵌源的名称，用于诊断。
        name: String,
        /// 完整的源文本。
        content: String,
    },
}

impl SourceLocation {
    /// 文件位置。
    #[must_use]
    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self::File(path.into())
    }

    /// 带显示名称和完整文本的内嵌位置。
    #[must_use]
    pub fn inline(name: impl Into<String>, content: impl Into<String>) -> Self {
        Self::Inline {
            name: name.into(),
            content: content.into(),
        }
    }

    /// 读取源的文本内容：文件走 `fs::read_to_string`，内嵌源直接克隆文本。
    ///
    /// 文本开头可选的 UTF-8 BOM（U+FEFF）在这里统一剥除，三种内置适配器
    /// 看到的源文本一致，BOM 不参与词法与列号。
    pub(crate) fn read_text(&self) -> Result<String, AdapterError> {
        let mut text = match self {
            Self::File(path) => fs::read_to_string(path).map_err(|error| {
                AdapterError::unavailable(format!("cannot read `{}`: {error}", path.display()))
            })?,
            Self::Inline { content, .. } => content.clone(),
        };
        if text.starts_with('\u{feff}') {
            text.remove(0);
        }
        Ok(text)
    }
}

/// 把一种 KV 格式归一化为扁平的原始条目批次。
pub trait KvAdapter: Send + Sync {
    /// 读取 `location` 并产出 KV 批次。
    ///
    /// # Errors
    ///
    /// 当源不可用，或无法解析为原始 token 条目时，
    /// 返回 [`AdapterError`]。
    fn read(&self, location: &SourceLocation) -> Result<KvBatch, AdapterError>;
}

/// 宿主创建的单份 KV 源句柄。
///
/// 句柄控制读取哪份源、用哪个适配器、以及挂载顺序。
/// 它不携带设计语义，页面也不能创建它。
#[derive(Clone)]
pub struct SourceToken {
    id: String,
    location: SourceLocation,
    adapter: Arc<dyn KvAdapter>,
}

impl SourceToken {
    /// 用源标识、位置和适配器创建一份源。
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        location: SourceLocation,
        adapter: Arc<dyn KvAdapter>,
    ) -> Self {
        Self {
            id: id.into(),
            location,
            adapter,
        }
    }

    /// 创建规范格式的 CSS 主题源。
    #[must_use]
    pub fn css(id: impl Into<String>, location: SourceLocation) -> Self {
        Self::new(id, location, Arc::new(CssAdapter))
    }

    /// 创建 JSON 源。
    #[must_use]
    pub fn json(id: impl Into<String>, location: SourceLocation) -> Self {
        Self::new(id, location, Arc::new(JsonAdapter))
    }

    /// 创建 TOML 源。
    #[must_use]
    pub fn toml(id: impl Into<String>, location: SourceLocation) -> Self {
        Self::new(id, location, Arc::new(TomlAdapter))
    }

    /// 创建以内嵌字符串为内容的规范 CSS 主题源。
    #[must_use]
    pub fn css_inline(
        id: impl Into<String>,
        name: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        Self::css(id, SourceLocation::inline(name, content))
    }

    /// 创建以内嵌字符串为内容的 JSON 源。
    #[must_use]
    pub fn json_inline(
        id: impl Into<String>,
        name: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        Self::json(id, SourceLocation::inline(name, content))
    }

    /// 创建以内嵌字符串为内容的 TOML 源。
    #[must_use]
    pub fn toml_inline(
        id: impl Into<String>,
        name: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        Self::toml(id, SourceLocation::inline(name, content))
    }

    /// 创建以文件为内容的规范 CSS 主题源。
    #[must_use]
    pub fn css_file(id: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self::css(id, SourceLocation::file(path))
    }

    /// 创建以文件为内容的 JSON 源。
    #[must_use]
    pub fn json_file(id: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self::json(id, SourceLocation::file(path))
    }

    /// 创建以文件为内容的 TOML 源。
    #[must_use]
    pub fn toml_file(id: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self::toml(id, SourceLocation::file(path))
    }

    /// 用于诊断和挂载顺序的稳定源标识。
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// 适配器读取的位置。
    #[must_use]
    pub fn location(&self) -> &SourceLocation {
        &self.location
    }

    /// 通过源自己的适配器读取批次。
    pub(crate) fn read(&self) -> Result<KvBatch, AdapterError> {
        self.adapter.read(&self.location)
    }
}

impl fmt::Debug for SourceToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SourceToken")
            .field("id", &self.id)
            .field("location", &self.location)
            .finish_non_exhaustive()
    }
}

/// 内置 JSON 适配器。
#[derive(Debug, Clone, Copy, Default)]
pub struct JsonAdapter;

impl KvAdapter for JsonAdapter {
    fn read(&self, location: &SourceLocation) -> Result<KvBatch, AdapterError> {
        let text = location.read_text()?;
        let node: Node = serde_json::from_str(&text).map_err(|error| {
            AdapterError::invalid(format!("invalid JSON: {error}")).with_position(format!(
                "line {}, column {}",
                error.line(),
                error.column()
            ))
        })?;
        Ok(KvBatch {
            entries: node_to_entries(node)?,
            diagnostics: Vec::new(),
        })
    }
}

/// 内置 TOML 适配器。
#[derive(Debug, Clone, Copy, Default)]
pub struct TomlAdapter;

impl KvAdapter for TomlAdapter {
    fn read(&self, location: &SourceLocation) -> Result<KvBatch, AdapterError> {
        let text = location.read_text()?;
        let value: toml::Value = toml::from_str(&text).map_err(|error: toml::de::Error| {
            let position = error
                .span()
                .map(|span| format!("bytes {}..{}", span.start, span.end));
            let adapter_error = AdapterError::invalid(format!("invalid TOML: {error}"));
            match position {
                Some(position) => adapter_error.with_position(position),
                None => adapter_error,
            }
        })?;
        let node = toml_to_node(value, &text, &mut Vec::new(), false)?;
        Ok(KvBatch {
            entries: node_to_entries(node)?,
            diagnostics: Vec::new(),
        })
    }
}

/// 把 TOML 值转换成适配器通用的节点树；日期时间与非有限浮点不是合法的 token 值，直接报错。
#[allow(clippy::cast_precision_loss, clippy::too_many_lines)]
fn toml_to_node(
    value: toml::Value,
    source: &str,
    path: &mut Vec<String>,
    inside_array: bool,
) -> Result<Node, AdapterError> {
    match value {
        toml::Value::String(text) => Ok(Node::String(text)),
        toml::Value::Integer(number) => Ok(Node::Number(number as f64)),
        toml::Value::Float(number) => {
            if !number.is_finite() {
                let mut error = AdapterError::invalid(
                    "TOML float values must be finite (nan and inf are not token numbers)",
                );
                if let Some(range) = find_non_finite_toml_float(source) {
                    error = error.with_position(format!("bytes {}..{}", range.start, range.end));
                }
                if !path.is_empty() {
                    error = error.with_key(path.join("."));
                }
                return Err(error);
            }
            Ok(Node::Number(number))
        }
        toml::Value::Boolean(flag) => Ok(Node::Bool(flag)),
        toml::Value::Datetime(_) => {
            let error = AdapterError::invalid("TOML datetime values are not token values");
            if path.is_empty() {
                Err(error)
            } else {
                Err(error.with_key(path.join(".")))
            }
        }
        toml::Value::Array(items) => {
            // 数组项属于数组所在的 token key；数组内再嵌套的表不再扩展 key 路径。
            let mut item_path = path.clone();
            items
                .into_iter()
                .map(|item| toml_to_node(item, source, &mut item_path, true))
                .collect::<Result<Vec<_>, _>>()
                .map(Node::Array)
        }
        toml::Value::Table(table) => {
            let mut map = BTreeMap::new();
            for (key, child) in table {
                if inside_array {
                    map.insert(key, toml_to_node(child, source, path, true)?);
                } else {
                    path.push(key.clone());
                    let node = toml_to_node(child, source, path, false)?;
                    path.pop();
                    map.insert(key, node);
                }
            }
            Ok(Node::Object(map))
        }
    }
}

/// 与具体格式无关的中间值树：先把 JSON / TOML 统一成同一种结构，再展平为条目。
#[derive(Debug, Clone, PartialEq)]
enum Node {
    /// JSON 的 null；不是合法的 token 值，转成 `RawValue` 时报错。
    Null,
    /// 布尔值。
    Bool(bool),
    /// 数值；TOML 的整数也归到这里。
    Number(f64),
    /// 字符串。
    String(String),
    /// 数组；保持顺序。
    Array(Vec<Node>),
    /// 对象或表；用于展平命名空间或识别 `$ref`。
    Object(BTreeMap<String, Node>),
}

#[allow(clippy::cast_precision_loss)]
impl<'de> Deserialize<'de> for Node {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        // 自定义访问器会检测同一 JSON 对象内的重复 key（serde_json 默认会静默让后者覆盖前者）。
        struct NodeVisitor;

        impl<'de> Visitor<'de> for NodeVisitor {
            type Value = Node;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON value")
            }

            fn visit_unit<E>(self) -> Result<Node, E> {
                Ok(Node::Null)
            }

            fn visit_none<E>(self) -> Result<Node, E> {
                Ok(Node::Null)
            }

            fn visit_bool<E>(self, value: bool) -> Result<Node, E> {
                Ok(Node::Bool(value))
            }

            fn visit_i64<E>(self, value: i64) -> Result<Node, E> {
                Ok(Node::Number(value as f64))
            }

            fn visit_u64<E>(self, value: u64) -> Result<Node, E> {
                Ok(Node::Number(value as f64))
            }

            fn visit_f64<E>(self, value: f64) -> Result<Node, E> {
                Ok(Node::Number(value))
            }

            fn visit_str<E>(self, value: &str) -> Result<Node, E>
            where
                E: de::Error,
            {
                Ok(Node::String(value.to_owned()))
            }

            fn visit_string<E>(self, value: String) -> Result<Node, E> {
                Ok(Node::String(value))
            }

            fn visit_seq<A>(self, mut sequence: A) -> Result<Node, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut items = Vec::new();
                while let Some(item) = sequence.next_element::<Node>()? {
                    items.push(item);
                }
                Ok(Node::Array(items))
            }

            fn visit_map<A>(self, mut map: A) -> Result<Node, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut object = BTreeMap::new();
                while let Some(key) = map.next_key::<String>()? {
                    if object.contains_key(&key) {
                        return Err(de::Error::custom(format!(
                            "duplicate key `{key}` within one JSON object"
                        )));
                    }
                    let value = map.next_value::<Node>()?;
                    object.insert(key, value);
                }
                Ok(Node::Object(object))
            }
        }

        deserializer.deserialize_any(NodeVisitor)
    }
}

/// 把根节点展平为 key/value 条目，并按 key 排序，保证 JSON 与 TOML 的结果一致。
fn node_to_entries(root: Node) -> Result<Vec<KvEntry>, AdapterError> {
    let Node::Object(map) = root else {
        return Err(AdapterError::invalid(
            "a token source must have an object/table at the top level",
        ));
    };
    if ref_target(&map)?.is_some() {
        return Err(AdapterError::invalid(
            "a token source cannot be a reference itself",
        ));
    }
    if typed_object(&map)?.is_some() {
        return Err(AdapterError::invalid(
            "a token source cannot be a typed value itself",
        ));
    }
    let mut entries = Vec::new();
    let mut prefix = Vec::new();
    for (key, child) in map {
        prefix.push(key);
        flatten(child, &mut prefix, &mut entries)?;
        prefix.pop();
    }
    entries.sort_by(|left, right| left.key.cmp(&right.key));
    Ok(entries)
}

/// 递归展平嵌套对象；`$ref` 与 `$type` 对象作为叶子，数组和其他叶子转成 `RawValue`。
fn flatten(
    node: Node,
    prefix: &mut Vec<String>,
    entries: &mut Vec<KvEntry>,
) -> Result<(), AdapterError> {
    let key = prefix.join(".");
    if let Node::Object(map) = &node {
        if let Some(target) = ref_target(map).map_err(|error| error.with_key(key.as_str()))? {
            entries.push(KvEntry::new(key, RawValue::Ref(target)));
            return Ok(());
        }
        if let Some((type_name, fields)) =
            typed_object(map).map_err(|error| error.with_key(key.as_str()))?
        {
            let raw =
                typed_to_raw(type_name, fields).map_err(|error| error.with_key(key.as_str()))?;
            entries.push(KvEntry::new(key, raw));
            return Ok(());
        }
    }
    match node {
        Node::Object(map) => {
            for (child_key, child) in map {
                prefix.push(child_key);
                flatten(child, prefix, entries)?;
                prefix.pop();
            }
            Ok(())
        }
        leaf => {
            let raw = node_to_raw(leaf).map_err(|error| error.with_key(key.as_str()))?;
            entries.push(KvEntry::new(key, raw));
            Ok(())
        }
    }
}

/// 把不再展平的节点转换成 `RawValue`；数组元素里的对象保留为映射。
fn node_to_raw(node: Node) -> Result<RawValue, AdapterError> {
    match node {
        Node::Null => Err(AdapterError::invalid("null is not a token value")),
        Node::Bool(value) => Ok(RawValue::Bool(value)),
        Node::Number(value) if value.is_finite() => Ok(RawValue::Number(value)),
        Node::Number(_) => Err(AdapterError::invalid("token numbers must be finite")),
        Node::String(value) => Ok(RawValue::String(value)),
        Node::Array(items) => items
            .into_iter()
            .map(node_to_raw)
            .collect::<Result<Vec<_>, _>>()
            .map(RawValue::List),
        Node::Object(map) => {
            if let Some(target) = ref_target(&map)? {
                return Ok(RawValue::Ref(target));
            }
            if let Some((type_name, fields)) = typed_object(&map)? {
                return typed_to_raw(type_name, fields);
            }
            let mut result = BTreeMap::new();
            for (key, child) in map {
                result.insert(key, node_to_raw(child)?);
            }
            Ok(RawValue::Map(result))
        }
    }
}

/// 把 `$type` 对象的字段节点转换成 `RawValue::Typed`；字段内的对象不展平。
fn typed_to_raw(
    type_name: String,
    fields: BTreeMap<String, Node>,
) -> Result<RawValue, AdapterError> {
    let mut raw_fields = BTreeMap::new();
    for (key, child) in fields {
        raw_fields.insert(key, node_to_raw(child)?);
    }
    Ok(RawValue::Typed {
        type_name,
        fields: raw_fields,
    })
}

/// `$type` 对象解析后的类型标签与字段节点。
type TypedObject = (String, BTreeMap<String, Node>);

/// 识别带 `$type` 的复合值对象并返回类型标签与字段节点；形状不合法时返回读取错误。
fn typed_object(map: &BTreeMap<String, Node>) -> Result<Option<TypedObject>, AdapterError> {
    let Some(type_value) = map.get("$type") else {
        return Ok(None);
    };
    if map.contains_key("$ref") {
        return Err(AdapterError::invalid(
            "a typed value cannot also contain a `$ref` key",
        ));
    }
    let Node::String(type_name) = type_value else {
        return Err(AdapterError::invalid("`$type` must be a string"));
    };
    if !is_valid_type_tag(type_name) {
        return Err(AdapterError::invalid(format!(
            "`$type` must be a lowercase type tag such as `text-style`, got `{type_name}`"
        )));
    }
    let fields = map
        .iter()
        .filter(|(key, _)| key.as_str() != "$type")
        .map(|(key, child)| (key.clone(), child.clone()))
        .collect();
    Ok(Some((type_name.clone(), fields)))
}

/// 识别 `$ref` 对象并返回引用目标；形状不合法时返回读取错误。
fn ref_target(map: &BTreeMap<String, Node>) -> Result<Option<String>, AdapterError> {
    let Some(value) = map.get("$ref") else {
        return Ok(None);
    };
    if map.len() != 1 {
        return Err(AdapterError::invalid(
            "a `$ref` reference object may contain only the `$ref` key",
        ));
    }
    match value {
        Node::String(target) => Ok(Some(target.clone())),
        _ => Err(AdapterError::invalid("`$ref` must be a string")),
    }
}
/// 在 TOML 源文本中定位第一个非有限浮点字面量（`nan`、`inf` 及带符号形式），
/// 返回该字面量的字节区间；解析本身由 `toml` 完成，这里只用于给语义错误附上位置。
fn find_non_finite_toml_float(source: &str) -> Option<std::ops::Range<usize>> {
    let bytes = source.as_bytes();
    let mut index = 0;
    let mut stack: Vec<u8> = Vec::new();
    let mut line_start = true;
    while index < bytes.len() {
        let byte = bytes[index];
        match byte {
            b' ' | b'\t' | b'\r' => {
                index += 1;
            }
            b'\n' => {
                index += 1;
                line_start = true;
            }
            b'#' => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
            }
            b'"' | b'\'' => {
                index = skip_toml_string(bytes, index);
                line_start = false;
            }
            b'[' if line_start && stack.is_empty() => {
                // 行首且不在值容器内时，这是表头；跳过整行，避免把表名当值。
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
            }
            b'[' | b'{' => {
                stack.push(byte);
                line_start = false;
                index += 1;
            }
            b']' | b'}' => {
                stack.pop();
                line_start = false;
                index += 1;
            }
            _ => {
                if let Some(length) = non_finite_toml_token(&bytes[index..]) {
                    let previous = previous_significant_byte(bytes, index);
                    let after_assignment = previous == Some(b'=');
                    let after_array_boundary =
                        matches!(previous, Some(b'[' | b',')) && stack.last() == Some(&b'[');
                    if after_assignment || after_array_boundary {
                        return Some(index..index + length);
                    }
                }
                line_start = false;
                index += 1;
            }
        }
    }
    None
}

/// 识别位置 `start` 处的非有限浮点字面量并返回长度；要求后面是值边界。
fn non_finite_toml_token(bytes: &[u8]) -> Option<usize> {
    for token in [
        b"+nan".as_slice(),
        b"-nan".as_slice(),
        b"nan".as_slice(),
        b"+inf".as_slice(),
        b"-inf".as_slice(),
        b"inf".as_slice(),
    ] {
        if bytes.starts_with(token) {
            let boundary = match bytes.get(token.len()) {
                None => true,
                Some(byte) => {
                    byte.is_ascii_whitespace() || matches!(byte, b',' | b']' | b'}' | b'#')
                }
            };
            if boundary {
                return Some(token.len());
            }
        }
    }
    None
}

/// 跳过 TOML 的基本/字面量字符串（含三引号多行形式），返回字符串之后的字节下标。
fn skip_toml_string(bytes: &[u8], start: usize) -> usize {
    let quote = bytes[start];
    let triple = bytes[start..].starts_with(&[quote, quote, quote]);
    let mut index = start + if triple { 3 } else { 1 };
    while index < bytes.len() {
        let byte = bytes[index];
        if quote == b'"' && byte == b'\\' {
            index += 2;
            continue;
        }
        if triple {
            if bytes[index..].starts_with(&[quote, quote, quote]) {
                return index + 3;
            }
        } else if byte == quote {
            return index + 1;
        }
        index += 1;
    }
    bytes.len()
}

/// 向前找 `index` 之前第一个非空白字节；用于判断非有限浮点是否处在值位置。
fn previous_significant_byte(bytes: &[u8], index: usize) -> Option<u8> {
    let mut cursor = index;
    while cursor > 0 {
        cursor -= 1;
        let byte = bytes[cursor];
        if !byte.is_ascii_whitespace() {
            return Some(byte);
        }
    }
    None
}
