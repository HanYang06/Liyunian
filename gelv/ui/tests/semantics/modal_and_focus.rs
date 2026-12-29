//! `semantics` 的 `modal_and_focus` 测试组（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn modal_scope_hides_background_and_focus_round_trips() {
    let open = modal_tree(true, "dialog.delete/confirm")
        .build()
        .expect("模态树合法");
    let snapshot = open.snapshot();
    assert_eq!(snapshot.modal(), Some(&NodeId::new("dialog.delete")));
    let accessible: Vec<&str> = snapshot
        .accessible_nodes()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(
        accessible,
        [
            "window",
            "dialog.delete",
            "dialog.delete/title",
            "dialog.delete/body",
            "dialog.delete/cancel",
            "dialog.delete/confirm"
        ]
    );
    for id in ["inbox", "trigger"] {
        let node = snapshot.node(id).expect("后台节点存在");
        assert!(!node.accessible, "{id} 在模态打开时应不可达");
        assert!(!node.states.focused);
    }
    let confirm = snapshot
        .node("dialog.delete/confirm")
        .expect("确认按钮存在");
    assert!(confirm.states.focused);
    assert_eq!(
        snapshot.focus(),
        Some(&NodeId::new("dialog.delete/confirm"))
    );
    assert_eq!(
        snapshot
            .nodes()
            .iter()
            .filter(|node| node.states.focused)
            .count(),
        1
    );
    // 模态对话框自身仍是结构节点（带 modal 状态），后台节点仍在结构快照里但 accessible=false。
    assert!(
        snapshot
            .node("dialog.delete")
            .expect("dialog 存在")
            .states
            .modal
    );
    assert!(!snapshot.node("inbox").expect("inbox 存在").accessible);

    // 关闭模态：全部恢复可访问，焦点归还触发者。
    let closed = modal_tree(false, "trigger").build().expect("非模态树合法");
    let snapshot = closed.snapshot();
    assert_eq!(snapshot.modal(), None);
    assert!(
        snapshot.nodes().iter().all(|node| node.accessible),
        "关闭模态后所有节点应恢复可访问"
    );
    assert!(
        snapshot
            .node("trigger")
            .expect("trigger 存在")
            .states
            .focused
    );
    assert!(
        !snapshot
            .node("dialog.delete/confirm")
            .expect("confirm 存在")
            .states
            .focused
    );
    assert_eq!(snapshot.focus(), Some(&NodeId::new("trigger")));
}

#[test]
fn nested_and_sibling_modals_use_last_modal_in_preorder() {
    let nested = TreeBuilder::new()
        .add(window())
        .add(
            Node::new("outer", Role::Dialog)
                .parent("window")
                .name("外层对话框")
                .modal(true)
                .action(Action::Dismiss),
        )
        .add(
            Node::new("outer/body", Role::Text)
                .parent("outer")
                .name("外层内容"),
        )
        .add(button("outer/ok", "确定").parent("outer"))
        .add(
            Node::new("inner", Role::Dialog)
                .parent("outer")
                .name("确认删除？")
                .modal(true)
                .action(Action::Dismiss),
        )
        .add(
            Node::new("inner/body", Role::Text)
                .parent("inner")
                .name("不可恢复。"),
        )
        .add(button("inner/confirm", "删除").parent("inner"))
        .focus("inner/confirm")
        .build()
        .expect("嵌套模态合法");
    let snapshot = nested.snapshot();
    assert_eq!(snapshot.modal(), Some(&NodeId::new("inner")));
    let accessible: Vec<&str> = snapshot
        .accessible_nodes()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(
        accessible,
        ["window", "outer", "inner", "inner/body", "inner/confirm"]
    );
    assert!(!snapshot.node("outer/body").expect("节点存在").accessible);
    assert!(!snapshot.node("outer/ok").expect("节点存在").accessible);
    assert!(snapshot.node("outer").expect("节点存在").accessible);
    assert!(snapshot.node("inner").expect("节点存在").accessible);

    // 同级模态：后一个（前序里最后）胜出；先打开的整个子树不可达。
    let sibling = TreeBuilder::new()
        .add(window())
        .add(
            Node::new("first", Role::Dialog)
                .parent("window")
                .name("先打开")
                .modal(true)
                .action(Action::Dismiss),
        )
        .add(button("first/ok", "好").parent("first"))
        .add(
            Node::new("second", Role::Dialog)
                .parent("window")
                .name("后打开")
                .modal(true)
                .action(Action::Dismiss),
        )
        .add(button("second/ok", "关闭").parent("second"))
        .focus("second/ok")
        .build()
        .expect("同级模态合法");
    let snapshot = sibling.snapshot();
    assert_eq!(snapshot.modal(), Some(&NodeId::new("second")));
    assert!(!snapshot.node("first").expect("first 存在").accessible);
    assert!(!snapshot.node("first/ok").expect("first/ok 存在").accessible);
    assert!(
        snapshot
            .node("second/ok")
            .expect("second/ok 存在")
            .accessible
    );
    assert!(snapshot.node("window").expect("window 存在").accessible);
}

#[test]
fn explicit_inert_subtree_is_inaccessible_and_focus_cannot_enter() {
    let tree = TreeBuilder::new()
        .add(window())
        .add(button("open", "打开").parent("window"))
        .add(
            Node::new("hidden", Role::Group)
                .parent("window")
                .name("隐藏面板"),
        )
        .add(
            Node::new("hidden/note", Role::Text)
                .parent("hidden")
                .name("不可读的秘密"),
        )
        .add(button("hidden/action", "隐藏按钮").parent("hidden"))
        .inert("hidden")
        .focus("open")
        .build()
        .expect("inert 树合法");
    let snapshot = tree.snapshot();
    assert_eq!(snapshot.modal(), None);
    let accessible: Vec<&str> = snapshot
        .accessible_nodes()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(accessible, ["window", "open"]);
    assert!(!snapshot.node("hidden").expect("hidden 存在").accessible);
    assert!(!snapshot.node("hidden/note").expect("节点存在").accessible);
    assert!(!snapshot.node("hidden/action").expect("节点存在").accessible);
    assert!(
        snapshot.node("window").expect("window 存在").accessible,
        "inert 子树的祖先容器保持可访问"
    );
    assert!(snapshot.node("open").expect("open 存在").states.focused);

    // 焦点落在 inert 子树里报 FocusTargetInaccessible。
    let err = build_error(
        TreeBuilder::new()
            .add(window())
            .add(button("open", "打开").parent("window"))
            .add(
                Node::new("hidden", Role::Group)
                    .parent("window")
                    .name("隐藏面板"),
            )
            .add(button("hidden/action", "隐藏按钮").parent("hidden"))
            .inert("hidden")
            .focus("hidden/action"),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::FocusTargetInaccessible {
            target: NodeId::new("hidden/action")
        }
    );

    let err = build_error(TreeBuilder::new().add(window()).inert("missing"));
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::InertTargetNotFound {
            target: NodeId::new("missing")
        }
    );
    assert!(err.to_string().contains("missing"));
}

#[test]
fn focus_validation_reports_missing_disabled_unfocusable_and_inaccessible() {
    let err = build_error(TreeBuilder::new().add(window()).focus("missing"));
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::FocusTargetNotFound {
            target: NodeId::new("missing")
        }
    );
    assert!(err.to_string().contains("missing"));

    let err = build_error(
        TreeBuilder::new()
            .add(window())
            .add(
                Node::new("disabled", Role::Button)
                    .parent("window")
                    .name("禁用按钮")
                    .disabled(true)
                    .action(Action::Invoke)
                    .action(Action::Focus),
            )
            .focus("disabled"),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::FocusTargetDisabled {
            target: NodeId::new("disabled")
        }
    );
    assert!(err.to_string().contains("禁用"));

    let err = build_error(
        TreeBuilder::new()
            .add(window())
            .add(
                Node::new("plain", Role::Button)
                    .parent("window")
                    .name("普通按钮")
                    .action(Action::Invoke),
            )
            .focus("plain"),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::FocusTargetNotFocusable {
            target: NodeId::new("plain")
        }
    );
    assert!(err.to_string().contains("focus"));

    // 模态后台焦点不可达。
    let err = build_error(modal_tree(true, "trigger"));
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::FocusTargetInaccessible {
            target: NodeId::new("trigger")
        }
    );
    assert!(err.to_string().contains("不可达"));

    // 合法焦点：只有一个节点带 focused。
    let tree = TreeBuilder::new()
        .add(window())
        .add(button("left", "甲").parent("window"))
        .add(button("right", "乙").parent("window"))
        .focus("left")
        .build()
        .expect("合法焦点树");
    let snapshot = tree.snapshot();
    assert_eq!(snapshot.focus(), Some(&NodeId::new("left")));
    assert!(snapshot.node("left").expect("left 存在").states.focused);
    assert!(!snapshot.node("right").expect("right 存在").states.focused);
    assert_eq!(
        snapshot
            .nodes()
            .iter()
            .filter(|node| node.states.focused)
            .count(),
        1
    );
    // 焦点节点的 focused 只来自树级 focus；节点输入里的 focused=true 已在构建时拒绝（见状态测试）。
}
