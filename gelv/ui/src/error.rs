//! 平台无关的统一错误类型。

use std::fmt;

/// 格律 UI 的统一错误类型。
///
/// 这是给宿主、组件与测试看的稳定错误面：用人类可读的消息记录失败原因——适配层失败（字体资产、
/// 窗口创建、渲染读回、参数校验等）、元素树的静态诊断与运行时挂载诊断（`Element::validate` /
/// `Element::diagnostic`、`ViewHost`）以及组件的作者错误校验（如空可访问名称）。不把底座错误类型
/// 泄漏进公开签名；需要结构化错误时从底层 crate（如 `gelv-theme`）直接取。作者/数据错误走本类型，
/// 业务错误（字段校验失败、网络失败等）是应用状态，不进入这里。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiError {
    message: String,
}

impl UiError {
    /// 用一条可读消息构造错误；供适配层、元素树/运行时诊断、组件校验与测试使用。
    ///
    /// 消息按传入内容原样保存（中文可读文本由调用方给出）；[`message()`](Self::message) 与
    /// `Display` 返回同一文本。
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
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
