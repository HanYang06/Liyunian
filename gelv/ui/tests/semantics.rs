//! 语义树模型测试（纯 CPU，不打开窗口、不依赖 GPU）：
//! 构建/更新与重排稳定 ID、焦点、模态/inert、关系、状态/动作校验、动作分发与边界错误。
#![allow(clippy::too_many_lines, clippy::assert_is_empty)] // 测试按主题集中在一个用例里；空集合用 is_empty() 断言更可读。

use gelv_ui::UiScale;
use gelv_ui::geometry::Rect;
use gelv_ui::semantics::{
    Action, ActionHandler, ActionOutcome, ActionRequest, ActionValue, Collection, Live, Node,
    NodeId, PixelBounds, RangeValue, Relation, Role, SemanticError, SemanticErrorKind, States,
    ToggleState, TreeBuilder,
};

/// 构建失败并返回可读错误；同时确认 `Display` 与 `message()` 一致、消息非空。
fn build_error(builder: TreeBuilder) -> SemanticError {
    let error = match builder.build() {
        Ok(tree) => panic!(
            "语义树应校验失败，却构建成功：{}",
            tree.snapshot().to_json_string()
        ),
        Err(error) => error,
    };
    assert!(!error.to_string().is_empty());
    assert_eq!(error.message(), error.to_string());
    error
}

/// 精确到 1e-9 的浮点断言（避免测试里直接比较浮点相等）。
fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "期望 {expected}，得到 {actual}"
    );
}

/// 窗口根节点。
fn window() -> Node {
    Node::new("window", Role::Window).name("理与念")
}

/// 可聚焦的普通按钮。
fn button(id: &str, name: &str) -> Node {
    Node::new(id, Role::Button)
        .name(name)
        .action(Action::Invoke)
        .action(Action::Focus)
}

/// 删除确认模态树：inbox/trigger 是后台，dialog.delete 是对话框；`modal` 决定是否模态。
fn modal_tree(modal: bool, focus: &str) -> TreeBuilder {
    TreeBuilder::new()
        .add(window())
        .add(
            Node::new("inbox", Role::List)
                .parent("window")
                .name("收件箱")
                .collection(Collection::container(3))
                .action(Action::Focus),
        )
        .add(button("trigger", "删除").parent("window"))
        .add(
            Node::new("dialog.delete", Role::Dialog)
                .parent("window")
                .name("删除这封邮件？")
                .modal(modal)
                .action(Action::Dismiss),
        )
        .add(
            Node::new("dialog.delete/title", Role::Text)
                .parent("dialog.delete")
                .name("删除这封邮件？"),
        )
        .add(
            Node::new("dialog.delete/body", Role::Text)
                .parent("dialog.delete")
                .name("邮件会移到废纸篓，可在一个月内恢复。"),
        )
        .add(button("dialog.delete/cancel", "取消").parent("dialog.delete"))
        .add(button("dialog.delete/confirm", "移到废纸篓").parent("dialog.delete"))
        .focus(focus)
}

#[path = "semantics/dispatch.rs"]
mod dispatch;
#[path = "semantics/modal_and_focus.rs"]
mod modal_and_focus;
#[path = "semantics/role_rules.rs"]
mod role_rules;
#[path = "semantics/tree_and_relations.rs"]
mod tree_and_relations;
