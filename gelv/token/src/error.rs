//! Token 加载、预热与使用过程中的诊断。

use std::fmt;

/// Token 错误发生的生命周期阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// 挂载源失败（源不可用）。
    Mount,
    /// 读取或解析源失败。
    Read,
    /// 在合并后的 key 表上解析引用失败。
    Merge,
    /// 预热被需求的 token 失败。
    Prepare,
    /// 使用已预热快照失败（属于编程错误）。
    Use,
}

impl Stage {
    /// 诊断输出中使用的小写阶段名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mount => "mount",
            Self::Read => "read",
            Self::Merge => "merge",
            Self::Prepare => "prepare",
            Self::Use => "use",
        }
    }
}

impl fmt::Display for Stage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// KV 适配器读取源时报告的错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterError {
    message: String,
    position: Option<String>,
    key: Option<String>,
    unavailable: bool,
}

impl AdapterError {
    /// 无法访问源（例如文件不存在）。
    #[must_use]
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            position: None,
            key: None,
            unavailable: true,
        }
    }

    /// 源已读取，但格式无法解析。
    #[must_use]
    pub fn invalid(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            position: None,
            key: None,
            unavailable: false,
        }
    }

    /// 为错误附上位置（行、列或路径）。
    #[must_use]
    pub fn with_position(mut self, position: impl Into<String>) -> Self {
        self.position = Some(position.into());
        self
    }

    /// 为读取错误附上已确定的 token key（声明映射后的 key 或违规的源 key）。
    #[must_use]
    pub fn with_key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// 读取错误关联的 token key；适配器无法确定时为 `None`。
    #[must_use]
    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }

    /// 可供人阅读的失败说明。
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// 源内的位置；适配器无法给出时为 `None`。
    #[must_use]
    pub fn position(&self) -> Option<&str> {
        self.position.as_deref()
    }

    /// 判断是否属于“源不可访问”的挂载失败。
    pub(crate) fn is_unavailable(&self) -> bool {
        self.unavailable
    }
}

impl fmt::Display for AdapterError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)?;
        if let Some(position) = &self.position {
            write!(formatter, " at {position}")?;
        }
        Ok(())
    }
}

impl std::error::Error for AdapterError {}

/// [`TokenValue`](crate::TokenValue) 转换器返回的错误。
///
/// 错误携带可选的字段路径与失败种类：字段路径是相对根 token 值的
/// 位置（如 `shadow[0].offset_x`）；失败种类区分引用解析失败与
/// 值转换失败，供 store 映射到合并阶段或预热阶段。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenValueError {
    message: String,
    path: Option<String>,
    reference: bool,
}

impl TokenValueError {
    /// 用给定消息创建一个值转换错误。
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            path: None,
            reference: false,
        }
    }

    /// 转换失败的说明。
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// 出错位置相对根 token 值的字段路径；根级错误为 `None`。
    #[must_use]
    pub fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    /// 是否属于引用解析失败（目标缺失、目标 key 非法或引用环）。
    #[must_use]
    pub fn is_reference(&self) -> bool {
        self.reference
    }

    /// 创建一个引用解析错误。
    pub(crate) fn reference(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            path: None,
            reference: true,
        }
    }

    /// 在路径尚未设置时补上字段路径；字段路径为空时不改动。
    pub(crate) fn fill_path(mut self, path: &str) -> Self {
        if self.path.is_none() && !path.is_empty() {
            self.path = Some(path.to_owned());
        }
        self
    }

    /// 给错误消息追加一段说明（例如解引用后的最终 key）。
    pub(crate) fn append_message(mut self, note: &str) -> Self {
        self.message = format!("{} ({note})", self.message);
        self
    }
}

impl fmt::Display for TokenValueError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)?;
        if let Some(path) = &self.path {
            write!(formatter, " at field {path}")?;
        }
        Ok(())
    }
}

impl std::error::Error for TokenValueError {}

/// 带完整诊断上下文的 token 运行时错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenError {
    inner: Box<TokenErrorInner>,
}

/// `TokenError` 的内部字段；整体装箱是为了缩小 `Result` 的错误分支。
#[derive(Debug, Clone, PartialEq, Eq)]
struct TokenErrorInner {
    /// 错误发生的阶段。
    stage: Stage,
    /// 人类可读的说明。
    message: String,
    /// 所属源标识。
    source: Option<String>,
    /// 相关 token key。
    key: Option<String>,
    /// 复合值或列表内部出错时的字段路径（例如 `shadow[0].offset_x`）。
    field_path: Option<String>,
    /// 期望的值类型名。
    expected_type: Option<&'static str>,
    /// 原始值摘要。
    raw_summary: Option<String>,
    /// 源内位置或来源信息。
    location: Option<String>,
}

impl TokenError {
    /// 创建只带阶段与消息的错误。
    pub(crate) fn new(stage: Stage, message: impl Into<String>) -> Self {
        Self {
            inner: Box::new(TokenErrorInner {
                stage,
                message: message.into(),
                source: None,
                key: None,
                field_path: None,
                expected_type: None,
                raw_summary: None,
                location: None,
            }),
        }
    }

    /// 记录出错时所在的源。
    pub(crate) fn with_source(mut self, source: impl Into<String>) -> Self {
        self.inner.source = Some(source.into());
        self
    }

    /// 记录出错的 token key。
    pub(crate) fn with_key(mut self, key: impl Into<String>) -> Self {
        self.inner.key = Some(key.into());
        self
    }

    /// 记录复合值内部的字段路径。
    pub(crate) fn with_field_path(mut self, field_path: impl Into<String>) -> Self {
        self.inner.field_path = Some(field_path.into());
        self
    }

    /// 记录期望的值类型名。
    pub(crate) fn with_expected_type(mut self, expected_type: &'static str) -> Self {
        self.inner.expected_type = Some(expected_type);
        self
    }

    /// 记录转换失败时的原始值摘要。
    pub(crate) fn with_raw(mut self, raw_summary: impl Into<String>) -> Self {
        self.inner.raw_summary = Some(raw_summary.into());
        self
    }

    /// 记录源内位置或来源信息。
    pub(crate) fn with_location(mut self, location: impl Into<String>) -> Self {
        self.inner.location = Some(location.into());
        self
    }

    /// 错误发生的生命周期阶段。
    #[must_use]
    pub fn stage(&self) -> Stage {
        self.inner.stage
    }

    /// 可供人阅读的失败说明。
    #[must_use]
    pub fn message(&self) -> &str {
        &self.inner.message
    }

    /// 失败属于某份源时的源标识。
    #[must_use]
    pub fn source(&self) -> Option<&str> {
        self.inner.source.as_deref()
    }

    /// 失败属于某个 key 时的 key。
    #[must_use]
    pub fn key(&self) -> Option<&str> {
        self.inner.key.as_deref()
    }

    /// 错误位于复合值或列表内部时的字段路径。
    #[must_use]
    pub fn field_path(&self) -> Option<&str> {
        self.inner.field_path.as_deref()
    }

    /// 转换或查找失败时，期望的值类型名。
    #[must_use]
    pub fn expected_type(&self) -> Option<&'static str> {
        self.inner.expected_type
    }

    /// 转换失败的原始值摘要。
    #[must_use]
    pub fn raw_summary(&self) -> Option<&str> {
        self.inner.raw_summary.as_deref()
    }

    /// 适配器提供的定位或来源信息。
    #[must_use]
    pub fn location(&self) -> Option<&str> {
        self.inner.location.as_deref()
    }
}

impl fmt::Display for TokenError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "[{}] {}", self.inner.stage, self.inner.message)?;
        if let Some(key) = &self.inner.key {
            write!(formatter, " (key: {key})")?;
        }
        if let Some(field_path) = &self.inner.field_path {
            write!(formatter, " (field: {field_path})")?;
        }
        if let Some(expected_type) = self.inner.expected_type {
            write!(formatter, " (expected: {expected_type})")?;
        }
        if let Some(raw) = &self.inner.raw_summary {
            write!(formatter, " (raw: {raw})")?;
        }
        if let Some(source) = &self.inner.source {
            write!(formatter, " (source: {source})")?;
        }
        if let Some(location) = &self.inner.location {
            write!(formatter, " (at: {location})")?;
        }
        Ok(())
    }
}

impl std::error::Error for TokenError {}
