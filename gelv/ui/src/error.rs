//! 平台无关的统一错误类型。

use std::fmt;

/// 格律 UI 适配层对外报告的错误。
///
/// 这是给宿主与测试看的稳定错误面：内部用人类可读的消息记录失败原因（字体资产、窗口创建、
/// 渲染读回、参数校验等），不把底座错误类型泄漏进公开签名。需要结构化错误时从底层 crate
/// （如 `gelv-theme`）直接取，本类型只负责适配层自己的失败。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiError {
    message: String,
}

impl UiError {
    /// 用一条可读消息构造错误；供适配层内部与测试环境使用。
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// 失败原因的可读描述。
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for UiError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for UiError {}
