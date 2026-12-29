//! `semantics` 的 `tree_and_relations` 测试组（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn empty_tree_builds_to_an_empty_snapshot() {
    let tree = TreeBuilder::new().build().expect("空树是合法的");
    let snapshot = tree.snapshot();
    assert!(snapshot.nodes().is_empty());
    assert!(snapshot.root().is_none());
    assert!(snapshot.focus().is_none());
    assert!(snapshot.modal().is_none());
    assert_eq!(snapshot.accessible_nodes().count(), 0);
    let json = snapshot.to_json_value();
    assert_eq!(json["schema"], "gelv-ui.semantics.v1");
    assert_eq!(json["root"], serde_json::Value::Null);
    assert_eq!(json["focus"], serde_json::Value::Null);
    assert_eq!(json["modal"], serde_json::Value::Null);
    assert_eq!(json["nodes"], serde_json::json!([]));
}

#[test]
fn preorder_children_order_and_stable_ids_across_reorder() {
    // 重排/插入只改变子节点顺序；节点 ID 绑定条目稳定 key，不随位置漂移。
    let inbox = |order: &[(&str, usize)]| -> TreeBuilder {
        let mut builder = TreeBuilder::new().add(window()).add(
            Node::new("inbox", Role::List)
                .parent("window")
                .name("收件箱")
                .collection(Collection::container(3)),
        );
        for &(key, index) in order {
            builder = builder.add(
                Node::new(
                    NodeId::new("inbox").child(format!("item/{key}")),
                    Role::ListItem,
                )
                .parent("inbox")
                .name(format!("邮件 {key}"))
                .selected(index == 1)
                .collection(Collection::item(3, index))
                .action(Action::Select)
                .action(Action::Focus),
            );
        }
        builder
    };

    let first = inbox(&[("a", 0), ("b", 1), ("c", 2)])
        .build()
        .expect("第一棵树合法");
    let first_snapshot = first.snapshot();
    let ids: Vec<&str> = first_snapshot
        .nodes()
        .iter()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "window",
            "inbox",
            "inbox/item/a",
            "inbox/item/b",
            "inbox/item/c"
        ]
    );
    let inbox_node = first_snapshot.node("inbox").expect("inbox 存在");
    assert_eq!(
        inbox_node.children,
        [
            NodeId::new("inbox/item/a"),
            NodeId::new("inbox/item/b"),
            NodeId::new("inbox/item/c")
        ]
    );
    assert_eq!(first_snapshot.root(), Some(&NodeId::new("window")));
    let b = first_snapshot.node("inbox/item/b").expect("b 存在");
    assert_eq!(b.parent, Some(NodeId::new("inbox")));
    assert_eq!(b.states.selected, Some(true));
    assert_eq!(b.collection, Some(Collection::item(3, 1)));
    assert!(!b.states.focused);
    assert_eq!(
        first_snapshot
            .node("inbox/item/a")
            .expect("a 存在")
            .states
            .selected,
        Some(false)
    );

    let reordered = inbox(&[("c", 2), ("a", 0), ("b", 1)])
        .build()
        .expect("重排后的树合法");
    let reordered_snapshot = reordered.snapshot();
    let reordered_ids: Vec<&str> = reordered_snapshot
        .nodes()
        .iter()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(
        reordered_ids,
        [
            "window",
            "inbox",
            "inbox/item/c",
            "inbox/item/a",
            "inbox/item/b"
        ]
    );
    // 同一批稳定 ID 仍然存在，集合索引仍按数据索引而不是位置。
    for (key, index) in [("a", 0), ("b", 1), ("c", 2)] {
        let id = format!("inbox/item/{key}");
        let node = reordered_snapshot.node(&id).expect("重排后稳定 ID 仍在");
        assert_eq!(node.collection, Some(Collection::item(3, index)));
        assert_eq!(node.parent, Some(NodeId::new("inbox")));
    }
    assert_eq!(
        reordered_snapshot
            .node("inbox")
            .expect("inbox 存在")
            .children,
        [
            NodeId::new("inbox/item/c"),
            NodeId::new("inbox/item/a"),
            NodeId::new("inbox/item/b")
        ]
    );
    // NodeId::child 组合子部分 ID。
    assert_eq!(
        NodeId::new("dialog.delete").child("error").as_str(),
        "dialog.delete/error"
    );
}

#[test]
fn duplicate_and_empty_ids_are_rejected() {
    let err = build_error(
        TreeBuilder::new()
            .add(button("save", "保存"))
            .add(button("save", "另存为")),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::DuplicateId {
            id: NodeId::new("save")
        }
    );
    assert!(err.to_string().contains("重复"));
    assert!(err.to_string().contains("save"));

    let err = build_error(TreeBuilder::new().add(Node::new("   ", Role::Pane)));
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::EmptyId {
            index: 0,
            role: Role::Pane
        }
    );
    assert!(err.to_string().contains("空"));
    assert!(err.to_string().contains("pane"));
}

#[test]
fn dangling_parent_self_parent_and_two_node_cycle_are_rejected() {
    let err = build_error(TreeBuilder::new().add(button("orphan", "孤点").parent("missing")));
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::DanglingParent {
            node: NodeId::new("orphan"),
            parent: NodeId::new("missing")
        }
    );
    assert!(err.to_string().contains("orphan"));
    assert!(err.to_string().contains("missing"));
    assert!(err.to_string().contains("不存在"));

    let err = build_error(TreeBuilder::new().add(Node::new("loop", Role::Group).parent("loop")));
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::ParentCycle {
            chain: vec![NodeId::new("loop"), NodeId::new("loop")]
        }
    );
    assert!(err.to_string().contains("环"));
    assert!(err.to_string().contains("loop"));

    let err = build_error(
        TreeBuilder::new()
            .add(Node::new("a", Role::Group).parent("b"))
            .add(Node::new("b", Role::Group).parent("a")),
    );
    match err.kind() {
        SemanticErrorKind::ParentCycle { chain } => {
            assert_eq!(chain.len(), 3, "环节点应把起点重复在末尾：{chain:?}");
            assert_eq!(chain.first(), chain.last());
            assert!(chain.iter().any(|id| id.as_str() == "a"));
            assert!(chain.iter().any(|id| id.as_str() == "b"));
        }
        other => panic!("期望 ParentCycle，得到 {other:?}"),
    }
    assert!(err.to_string().contains("→"));
}

#[test]
fn multiple_roots_are_rejected() {
    let err = build_error(
        TreeBuilder::new()
            .add(button("first", "甲"))
            .add(button("second", "乙")),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::MultipleRoots {
            roots: vec![NodeId::new("first"), NodeId::new("second")]
        }
    );
    assert!(err.to_string().contains("first"));
    assert!(err.to_string().contains("second"));
    assert!(err.to_string().contains("一个根"));
}

#[test]
fn dangling_and_self_relations_are_rejected() {
    let single = |node: Node| build_error(TreeBuilder::new().add(node));

    let err = single(
        Node::new("field", Role::TextInput)
            .name("邮箱")
            .labelled_by("missing.label"),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::DanglingRelation {
            node: NodeId::new("field"),
            relation: Relation::Label,
            target: NodeId::new("missing.label")
        }
    );
    assert!(err.to_string().contains("field"));
    assert!(err.to_string().contains("label"));
    assert!(err.to_string().contains("missing.label"));

    let err = single(
        Node::new("field", Role::TextInput)
            .name("邮箱")
            .described_by("missing.help"),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::DanglingRelation {
            node: NodeId::new("field"),
            relation: Relation::Description,
            target: NodeId::new("missing.help")
        }
    );
    assert!(err.to_string().contains("description"));

    let err = single(
        Node::new("field", Role::TextInput)
            .name("邮箱")
            .invalid(true)
            .error_message("missing.error"),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::DanglingRelation {
            node: NodeId::new("field"),
            relation: Relation::Error,
            target: NodeId::new("missing.error")
        }
    );
    assert!(err.to_string().contains("error"));

    let err = single(
        Node::new("picker", Role::ComboBox)
            .name("主题")
            .expanded(false)
            .action(Action::Expand)
            .action(Action::Collapse)
            .controls("missing.list"),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::DanglingRelation {
            node: NodeId::new("picker"),
            relation: Relation::Controls,
            target: NodeId::new("missing.list")
        }
    );
    assert!(err.to_string().contains("controls"));

    let err = single(
        Node::new("field", Role::TextInput)
            .name("邮箱")
            .labelled_by("field"),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::SelfRelation {
            node: NodeId::new("field"),
            relation: Relation::Label
        }
    );
    assert!(err.to_string().contains("自己"));
}

#[test]
fn error_relation_requires_invalid_and_valid_relations_round_trip() {
    let err = build_error(
        TreeBuilder::new()
            .add(window())
            .add(
                Node::new("field", Role::TextInput)
                    .parent("window")
                    .name("邮箱")
                    .error_message("field.error")
                    .action(Action::SetValue),
            )
            .add(
                Node::new("field.error", Role::Text)
                    .parent("window")
                    .name("请输入有效的邮箱地址。")
                    .live(Live::Polite),
            ),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::ErrorWithoutInvalid {
            node: NodeId::new("field")
        }
    );
    assert!(err.to_string().contains("invalid"));

    let tree = TreeBuilder::new()
        .add(window())
        .add(
            Node::new("form", Role::Group)
                .parent("window")
                .name("写邮件"),
        )
        .add(
            Node::new("email", Role::TextInput)
                .parent("form")
                .name("邮箱")
                .value("old@example.com")
                .required(true)
                .invalid(true)
                .labelled_by("email.label")
                .described_by("email.help")
                .error_message("email.error")
                .action(Action::SetValue)
                .action(Action::Focus),
        )
        .add(
            Node::new("email.label", Role::Text)
                .parent("form")
                .name("邮箱"),
        )
        .add(
            Node::new("email.help", Role::Text)
                .parent("form")
                .name("我们只会用它发送回执。"),
        )
        .add(
            Node::new("email.error", Role::Text)
                .parent("form")
                .name("请输入有效的邮箱地址。")
                .live(Live::Polite),
        )
        .focus("email")
        .build()
        .expect("合法表单树");
    let snapshot = tree.snapshot();
    let email = snapshot.node("email").expect("email 存在");
    assert_eq!(email.labelled_by, Some(NodeId::new("email.label")));
    assert_eq!(email.described_by, vec![NodeId::new("email.help")]);
    assert_eq!(email.error_message, Some(NodeId::new("email.error")));
    assert_eq!(email.help, None);
    assert!(email.states.invalid);
    assert!(email.states.required);
    assert!(email.states.focused);
    assert_eq!(email.value.as_deref(), Some("old@example.com"));
    let error_node = snapshot.node("email.error").expect("错误节点存在");
    assert_eq!(error_node.states.live, Live::Polite);
    assert_eq!(error_node.role, Role::Text);
    assert_eq!(
        snapshot.node("form").expect("form 存在").children,
        [
            NodeId::new("email"),
            NodeId::new("email.label"),
            NodeId::new("email.help"),
            NodeId::new("email.error")
        ]
    );
}
