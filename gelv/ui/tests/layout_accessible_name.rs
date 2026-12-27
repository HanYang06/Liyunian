#![allow(clippy::doc_markdown)]
//! AccessibleName 的公开行为测试（纯 CPU，不打开窗口）：
//! 非空/仅空白校验与精确消息、原文保留、Clone/Debug/PartialEq/Eq/Display，以及
//! From<&str>/From<String> 空值 panic 的精确消息。

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

use gelv_ui::{AccessibleName, UiError};

const EMPTY_MESSAGE: &str = "可访问名称不能为空或仅空白";

/// 取出 catch_unwind 负载里的 panic 文本（兼容 String 与 &'static str）。
fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else if let Some(message) = payload.downcast_ref::<&'static str>() {
        (*message).to_owned()
    } else {
        panic!("未知 panic 负载");
    }
}

fn assert_name_traits<T: Clone + std::fmt::Debug + PartialEq + Eq + std::fmt::Display>() {}

#[test]
fn new_accepts_non_empty_text_and_keeps_it_verbatim() {
    assert_name_traits::<AccessibleName>();

    let name = AccessibleName::new("关闭").expect("非空名称");
    assert_eq!(name.as_str(), "关闭");
    assert_eq!(name.to_string(), "关闭");
    assert_eq!(format!("{name}"), "关闭");
    assert_eq!(name.clone(), name);
    assert_eq!(
        name,
        AccessibleName::new(String::from("关闭")).expect("String 来源")
    );
    assert_ne!(name, AccessibleName::new("取消").expect("另一个名称"));
    let debug = format!("{name:?}");
    assert!(debug.contains("AccessibleName"));
    assert!(debug.contains("关闭"));

    // 首尾空白保留（只拒绝空或仅空白）；返回值继续可用。
    let padded = AccessibleName::new("  保存  ").expect("含可见字符即可");
    assert_eq!(padded.as_str(), "  保存  ");
    let owned = String::from("调整侧栏宽度");
    let from_owned = AccessibleName::new(owned.clone()).expect("拥有字符串");
    assert_eq!(from_owned.as_str(), owned);
}

#[test]
fn new_rejects_empty_and_whitespace_only_with_exact_ui_error_message() {
    for empty in ["", " ", "   ", "\t", "\n", "\t\n", " \t \n "] {
        let error: UiError = AccessibleName::new(empty).expect_err("空/仅空白必须失败");
        assert_eq!(error.message(), EMPTY_MESSAGE, "输入 {empty:?}");
        assert_eq!(error.to_string(), EMPTY_MESSAGE);
        assert_eq!(error.clone(), error);
        assert!(std::error::Error::source(&error).is_none());
        let owned = AccessibleName::new(String::from(empty)).expect_err("String 同样失败");
        assert_eq!(owned.message(), EMPTY_MESSAGE);
    }
}

#[test]
fn from_impls_accept_literals_and_panic_with_exact_message_on_empty() {
    let from_str = AccessibleName::from("调整窗格大小");
    assert_eq!(from_str.as_str(), "调整窗格大小");
    let from_string = AccessibleName::from(String::from("关闭"));
    assert_eq!(from_string.as_str(), "关闭");
    let as_into: AccessibleName = "图标名称".into();
    assert_eq!(as_into.as_str(), "图标名称");
    let string_as_into: AccessibleName = String::from("拥有名称").into();
    assert_eq!(string_as_into.as_str(), "拥有名称");

    for empty in ["", " ", "\t\n", " \t \n "] {
        let panic = catch_unwind(AssertUnwindSafe(|| AccessibleName::from(empty)))
            .expect_err("From<&str> 空名称必须 panic");
        assert_eq!(
            panic_message(panic.as_ref()),
            EMPTY_MESSAGE,
            "输入 {empty:?}"
        );
        let panic = catch_unwind(AssertUnwindSafe(|| {
            AccessibleName::from(String::from(empty))
        }))
        .expect_err("From<String> 空名称必须 panic");
        assert_eq!(
            panic_message(panic.as_ref()),
            EMPTY_MESSAGE,
            "输入 {empty:?}"
        );
    }
}
