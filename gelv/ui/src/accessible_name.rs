//! 非空可访问名称 [`AccessibleName`]：无可见文本控件与分隔条的名称来源。
//!
//! 名称在构造期校验：空或仅空白文本失败并返回可读的 [`UiError`]，消息为「可访问名称不能为空或仅空白」。
//! 字面量便捷入口 `From<&str>` / `From<String>` 对同一错误直接 panic（带 `#[track_caller]`），因为空的
//! 字面量名称是作者错误；动态文本走 [`AccessibleName::new`] 拿到可读错误。模块本身保持私有，只从 crate
//! 根重导出 [`AccessibleName`]（见 `lib.rs`）。

use std::fmt;

use crate::error::UiError;

/// 空或仅空白名称的错误消息；构造期 [`AccessibleName::new`] 与 `From` panic 共用同一文本。
const EMPTY_NAME_MESSAGE: &str = "可访问名称不能为空或仅空白";

/// 非空可访问名称：空或仅空白文本在构造时被拒绝。
///
/// 名称保留传入文本（不裁剪首尾空白）；[`as_str`](Self::as_str) 返回原始名称，`Display` 输出同一文本。
/// 无可见文本的控件（图标按钮、信息性图标、图片 alt、分隔条等）以它为名称来源；有可见文本的控件
/// 用可见文本作为名称来源。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessibleName(String);

impl AccessibleName {
    /// 校验并构造可访问名称：空或仅空白文本返回消息为「可访问名称不能为空或仅空白」的 [`UiError`]。
    ///
    /// # Errors
    ///
    /// 文本为空字符串或只包含空白字符时返回 [`UiError`]。
    pub fn new(text: impl Into<String>) -> Result<Self, UiError> {
        let text = text.into();
        if text.trim().is_empty() {
            Err(UiError::new(EMPTY_NAME_MESSAGE))
        } else {
            Ok(Self(text))
        }
    }

    /// 名称原文（非空、非仅空白；保留首尾空白）。
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for AccessibleName {
    /// 字面量便捷入口：空或仅空白文本直接 panic（消息「可访问名称不能为空或仅空白」）。
    ///
    /// # Panics
    ///
    /// `text` 为空或仅空白字符时 panic；动态文本应改用 [`AccessibleName::new`]。
    #[track_caller]
    fn from(text: &str) -> Self {
        match Self::new(text) {
            Ok(name) => name,
            Err(error) => panic!("{}", error.message()),
        }
    }
}

impl From<String> for AccessibleName {
    /// 拥有字符串的便捷入口：空或仅空白文本直接 panic（消息「可访问名称不能为空或仅空白」）。
    ///
    /// # Panics
    ///
    /// `text` 为空或仅空白字符时 panic；动态文本应改用 [`AccessibleName::new`]。
    #[track_caller]
    fn from(text: String) -> Self {
        match Self::new(text) {
            Ok(name) => name,
            Err(error) => panic!("{}", error.message()),
        }
    }
}

impl fmt::Display for AccessibleName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    #[test]
    fn new_rejects_empty_and_whitespace_only_names_with_exact_message() {
        for empty in ["", " ", "\t\n", "   \t \n "] {
            let error = AccessibleName::new(empty).expect_err("空/仅空白名称必须失败");
            assert_eq!(error.message(), EMPTY_NAME_MESSAGE);
            assert_eq!(error.message(), "可访问名称不能为空或仅空白");
            assert_eq!(error.to_string(), error.message());
        }
    }

    #[test]
    fn new_keeps_non_empty_text_verbatim_and_exposes_standard_traits() {
        let name = AccessibleName::new("  关闭  ").expect("非空名称");
        assert_eq!(name.as_str(), "  关闭  ");
        assert_eq!(name.to_string(), "  关闭  ");
        assert_eq!(name.clone(), name);
        let from_string = AccessibleName::new(String::from("保存"));
        assert_eq!(from_string.expect("String 来源").as_str(), "保存");
        let debug = format!("{name:?}");
        assert!(debug.contains("AccessibleName"));
        assert!(debug.contains("关闭"));
    }

    #[test]
    fn from_str_and_string_accept_non_empty_and_panic_with_exact_message_on_empty() {
        let from_str = AccessibleName::from("调整窗格大小");
        assert_eq!(from_str.as_str(), "调整窗格大小");
        let from_string = AccessibleName::from(String::from("说明"));
        assert_eq!(from_string.as_str(), "说明");
        for empty in ["", "   ", "\t"] {
            let from_str_panic = std::panic::catch_unwind(|| AccessibleName::from(empty))
                .expect_err("空 &str 必须 panic");
            let message = panic_message(&from_str_panic);
            assert_eq!(message, EMPTY_NAME_MESSAGE, "输入 {empty:?}");
            let from_string_panic =
                std::panic::catch_unwind(|| AccessibleName::from(String::from(empty)))
                    .expect_err("空 String 必须 panic");
            assert_eq!(panic_message(&from_string_panic), EMPTY_NAME_MESSAGE);
        }
    }

    /// 取出 `catch_unwind` 负载里的 panic 文本（`String` 或 `&'static str` 两种负载都接受）。
    fn panic_message(payload: &std::boxed::Box<dyn std::any::Any + Send>) -> String {
        if let Some(message) = payload.downcast_ref::<String>() {
            message.clone()
        } else if let Some(message) = payload.downcast_ref::<&'static str>() {
            (*message).to_owned()
        } else {
            panic!("未知 panic 负载");
        }
    }
}
