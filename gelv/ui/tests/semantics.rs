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

#[test]
fn names_required_by_role_and_containers_may_stay_anonymous() {
    let required = [
        Role::Dialog,
        Role::Button,
        Role::CheckBox,
        Role::RadioButton,
        Role::RadioGroup,
        Role::Switch,
        Role::ComboBox,
        Role::TextInput,
        Role::MultilineTextInput,
        Role::ListItem,
        Role::ListBox,
        Role::ListBoxOption,
        Role::MenuItem,
        Role::Tab,
        Role::Tooltip,
        Role::Progress,
        Role::Slider,
        Role::Image,
        Role::Text,
        Role::Heading,
    ];
    for role in required {
        let err = build_error(TreeBuilder::new().add(Node::new("x", role)));
        assert_eq!(
            *err.kind(),
            SemanticErrorKind::MissingName {
                node: NodeId::new("x"),
                role
            },
            "角色 {role} 应要求名称"
        );
        assert!(
            err.to_string().contains("缺少可访问名称"),
            "角色 {role}: {err}"
        );
        let err = build_error(TreeBuilder::new().add(Node::new("x", role).name("   ")));
        assert!(
            matches!(err.kind(), SemanticErrorKind::MissingName { .. }),
            "角色 {role} 的纯空白名称应被拒绝"
        );
    }
    let optional = [
        Role::Window,
        Role::Pane,
        Role::Group,
        Role::List,
        Role::Menu,
        Role::TabList,
        Role::TabPanel,
        Role::Separator,
    ];
    for role in optional {
        let tree = TreeBuilder::new()
            .add(Node::new("x", role))
            .build()
            .unwrap_or_else(|error| panic!("角色 {role} 应可以匿名：{error}"));
        assert!(tree.snapshot().node("x").is_some());
    }
}

#[test]
fn states_are_role_checked() {
    let ok = |node: Node| TreeBuilder::new().add(node).build().map(|_| ());
    let bad = |node: Node| build_error(TreeBuilder::new().add(node));

    // checked：仅 CheckBox / RadioButton / Switch。
    let err = bad(Node::new("x", Role::Button).name("按钮").checked(true));
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::UnsupportedState {
            node: NodeId::new("x"),
            role: Role::Button,
            state: "checked"
        }
    );
    assert!(err.to_string().contains("checked"));
    assert!(ok(Node::new("x", Role::CheckBox).name("同意").checked(true)).is_ok());
    assert!(
        ok(Node::new("x", Role::Switch)
            .name("通知")
            .checked(ToggleState::Mixed))
        .is_ok()
    );
    assert!(
        ok(Node::new("x", Role::RadioButton)
            .name("甲")
            .checked(false)
            .action(Action::Select))
        .is_ok()
    );

    // pressed：仅 Button。
    let err = bad(Node::new("x", Role::Text).name("正文").pressed(true));
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::UnsupportedState {
            node: NodeId::new("x"),
            role: Role::Text,
            state: "pressed"
        }
    );
    assert!(
        ok(Node::new("x", Role::Button)
            .name("加粗")
            .pressed(true)
            .action(Action::Invoke)
            .action(Action::Toggle))
        .is_ok()
    );

    // selected：仅 ListItem / ListBoxOption / Tab。
    let err = bad(Node::new("x", Role::Button).name("按钮").selected(true));
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::UnsupportedState {
            node: NodeId::new("x"),
            role: Role::Button,
            state: "selected"
        }
    );
    assert!(
        ok(Node::new("x", Role::ListItem)
            .name("项")
            .selected(false)
            .action(Action::Select))
        .is_ok()
    );
    assert!(
        ok(Node::new("x", Role::Tab)
            .name("标签")
            .selected(true)
            .action(Action::Select))
        .is_ok()
    );
    assert!(
        ok(Node::new("x", Role::ListBoxOption)
            .name("选项")
            .selected(false)
            .action(Action::Select))
        .is_ok()
    );

    // expanded：仅 ComboBox / Button / Menu / ListBox。
    let err = bad(Node::new("x", Role::Text).name("正文").expanded(true));
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::UnsupportedState {
            node: NodeId::new("x"),
            role: Role::Text,
            state: "expanded"
        }
    );
    assert!(
        ok(Node::new("x", Role::ComboBox)
            .name("主题")
            .expanded(false)
            .action(Action::Expand)
            .action(Action::Collapse))
        .is_ok()
    );

    // read-only：仅文本输入框。
    let err = bad(Node::new("x", Role::Button).name("按钮").read_only(true));
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::UnsupportedState {
            node: NodeId::new("x"),
            role: Role::Button,
            state: "read-only"
        }
    );
    assert!(
        ok(Node::new("x", Role::TextInput)
            .name("邮箱")
            .read_only(true)
            .action(Action::SetValue))
        .is_ok()
    );

    // multiselectable：仅 List / ListBox。
    let err = bad(Node::new("x", Role::Button)
        .name("按钮")
        .multiselectable(true));
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::UnsupportedState {
            node: NodeId::new("x"),
            role: Role::Button,
            state: "multiselectable"
        }
    );
    assert!(
        ok(Node::new("x", Role::List)
            .multiselectable(true)
            .collection(Collection::container(2)))
        .is_ok()
    );

    // modal：仅 Dialog。
    let err = bad(Node::new("x", Role::Button).name("按钮").modal(true));
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::InvalidModal {
            node: NodeId::new("x"),
            role: Role::Button
        }
    );
    assert!(
        ok(Node::new("dialog", Role::Dialog)
            .name("删除？")
            .modal(true)
            .action(Action::Dismiss))
        .is_ok()
    );

    // focused 不能写在节点输入里。
    let err = bad(Node::new("x", Role::Button).name("按钮").states(States {
        focused: true,
        ..States::default()
    }));
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::FocusInInput {
            node: NodeId::new("x")
        }
    );
    assert!(err.to_string().contains("focused"));
    assert!(err.to_string().contains("TreeBuilder::focus"));
}

#[test]
fn unsupported_actions_are_rejected() {
    let err = build_error(
        TreeBuilder::new().add(
            Node::new("save", Role::Button)
                .name("保存")
                .action(Action::SetValue),
        ),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::UnsupportedAction {
            node: NodeId::new("save"),
            role: Role::Button,
            action: Action::SetValue
        }
    );
    assert!(err.to_string().contains("set-value"));

    let err = build_error(
        TreeBuilder::new().add(
            Node::new("note", Role::Text)
                .name("正文")
                .action(Action::Focus),
        ),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::UnsupportedAction {
            node: NodeId::new("note"),
            role: Role::Text,
            action: Action::Focus
        }
    );

    // 角色允许表内的动作通过；快照里的动作按闭集声明顺序排序去重。
    let tree = TreeBuilder::new()
        .add(
            Node::new("save", Role::Button)
                .name("保存")
                .action(Action::Focus)
                .action(Action::Invoke)
                .action(Action::Invoke),
        )
        .build()
        .expect("Button 允许 Invoke/Toggle/Focus");
    let snapshot = tree.snapshot();
    let save = snapshot.node("save").expect("save 存在");
    assert_eq!(save.actions, vec![Action::Invoke, Action::Focus]);
    assert!(Role::Button.allows(Action::Toggle));
    assert!(!Role::Button.allows(Action::SetValue));
    assert!(Role::TextInput.allows(Action::SetValue));
    assert!(Role::Slider.allows(Action::Increment));
    assert!(Role::Dialog.allows(Action::Dismiss));
    assert!(Role::ListBox.allows(Action::Dismiss));
    assert!(Role::Tab.allows(Action::Select));
    assert!(!Role::Text.allows(Action::Focus));
}

#[test]
fn bounds_collection_range_and_heading_level_are_validated() {
    // dp → 物理像素换算与渲染取整一致（x/y/右/下分别 round 再求宽高）。
    let bounds = PixelBounds::from_dp(
        Rect::new(10.2, 5.0, 100.0, 32.0),
        UiScale::new(1.25).expect("有效缩放"),
    );
    assert_close(bounds.x, 13.0);
    assert_close(bounds.y, 6.0);
    assert_close(bounds.width, 125.0);
    assert_close(bounds.height, 40.0);
    let doubled = PixelBounds::from_dp(
        Rect::new(10.2, 5.0, 100.0, 32.0),
        UiScale::new(2.0).expect("有效缩放"),
    );
    assert_close(doubled.x, 20.0);
    assert_close(doubled.y, 10.0);
    assert_close(doubled.width, 200.0);
    assert_close(doubled.height, 64.0);

    let tree = TreeBuilder::new()
        .add(
            Node::new("save", Role::Button)
                .name("保存")
                .bounds(bounds)
                .action(Action::Invoke),
        )
        .build()
        .expect("合法 bounds");
    let snapshot = tree.snapshot();
    let stored = snapshot
        .node("save")
        .expect("save 存在")
        .bounds
        .expect("bounds 写入快照");
    assert_close(stored.x, 13.0);
    assert_close(stored.width, 125.0);

    let err = build_error(
        TreeBuilder::new().add(
            Node::new("bad", Role::Button)
                .name("按钮")
                .bounds(PixelBounds::new(f64::NAN, 0.0, 10.0, 10.0)),
        ),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::InvalidBounds {
            node: NodeId::new("bad")
        }
    );
    let err = build_error(
        TreeBuilder::new().add(
            Node::new("bad", Role::Button)
                .name("按钮")
                .bounds(PixelBounds::new(0.0, 0.0, -1.0, 10.0)),
        ),
    );
    assert!(matches!(
        err.kind(),
        SemanticErrorKind::InvalidBounds { .. }
    ));

    // 集合：容器只给总数；项给总数与 0 起索引，索引必须小于总数。
    let list = TreeBuilder::new()
        .add(Node::new("items", Role::List).collection(Collection::container(10_000)))
        .build()
        .expect("容器集合合法");
    assert_eq!(
        list.snapshot()
            .node("items")
            .expect("items 存在")
            .collection,
        Some(Collection::container(10_000))
    );
    let item = TreeBuilder::new()
        .add(
            Node::new("item", Role::ListItem)
                .name("第 10000 项")
                .collection(Collection::item(10_000, 9_999))
                .action(Action::Select),
        )
        .build()
        .expect("项集合合法");
    assert_eq!(
        item.snapshot().node("item").expect("item 存在").collection,
        Some(Collection::item(10_000, 9_999))
    );
    let err = build_error(
        TreeBuilder::new().add(
            Node::new("item", Role::ListItem)
                .name("越界项")
                .collection(Collection::item(3, 3)),
        ),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::InvalidCollection {
            node: NodeId::new("item"),
            total: 3,
            index: Some(3)
        }
    );
    assert!(err.to_string().contains('3'));
    let err = build_error(
        TreeBuilder::new().add(
            Node::new("item", Role::ListItem)
                .name("空集合项")
                .collection(Collection::item(0, 0)),
        ),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::InvalidCollection {
            node: NodeId::new("item"),
            total: 0,
            index: Some(0)
        }
    );

    // 数值范围：有限、min ≤ max、value 在范围内、step > 0；value=None 是不确定态。
    let slider = TreeBuilder::new()
        .add(
            Node::new("volume", Role::Slider)
                .name("音量")
                .range(RangeValue::new(40.0, 0.0, 100.0).step(5.0))
                .action(Action::SetValue),
        )
        .build()
        .expect("滑块范围合法");
    let stored_range = slider
        .snapshot()
        .node("volume")
        .expect("volume 存在")
        .range
        .expect("range 写入快照");
    assert_close(stored_range.value.expect("确定态有值"), 40.0);
    assert_close(stored_range.min, 0.0);
    assert_close(stored_range.max, 100.0);
    assert_close(stored_range.step.expect("有步长"), 5.0);
    let progress = TreeBuilder::new()
        .add(
            Node::new("loading", Role::Progress)
                .name("正在加载")
                .range(RangeValue::indeterminate(0.0, 100.0))
                .busy(true),
        )
        .build()
        .expect("不确定进度合法");
    assert!(
        progress
            .snapshot()
            .node("loading")
            .expect("loading 存在")
            .range
            .expect("range 写入快照")
            .value
            .is_none()
    );
    for range in [
        RangeValue::new(120.0, 0.0, 100.0),
        RangeValue::new(10.0, 0.0, 100.0).step(0.0),
        RangeValue::new(f64::NAN, 0.0, 100.0),
        RangeValue::new(10.0, 100.0, 0.0),
    ] {
        let err = build_error(
            TreeBuilder::new().add(Node::new("volume", Role::Slider).name("音量").range(range)),
        );
        assert_eq!(
            *err.kind(),
            SemanticErrorKind::InvalidRange {
                node: NodeId::new("volume")
            }
        );
    }

    // 标题级别：1–6 且只用于 Heading。
    let heading = TreeBuilder::new()
        .add(Node::new("title", Role::Heading).name("收件箱").level(3))
        .build()
        .expect("标题级别合法");
    assert_eq!(
        heading.snapshot().node("title").expect("title 存在").level,
        Some(3)
    );
    let err = build_error(
        TreeBuilder::new().add(Node::new("title", Role::Heading).name("收件箱").level(0)),
    );
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::InvalidLevel {
            node: NodeId::new("title"),
            role: Role::Heading,
            level: 0
        }
    );
    let err = build_error(
        TreeBuilder::new().add(Node::new("title", Role::Heading).name("收件箱").level(7)),
    );
    assert!(matches!(
        err.kind(),
        SemanticErrorKind::InvalidLevel { level: 7, .. }
    ));
    let err =
        build_error(TreeBuilder::new().add(Node::new("text", Role::Text).name("正文").level(2)));
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::InvalidLevel {
            node: NodeId::new("text"),
            role: Role::Text,
            level: 2
        }
    );
}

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

/// 测试用自定义处理器：统计收到的请求数。
struct Recorder {
    requests: Vec<ActionRequest>,
}

impl ActionHandler for Recorder {
    fn perform(&mut self, request: &ActionRequest) -> ActionOutcome {
        self.requests.push(request.clone());
        ActionOutcome::Handled
    }
}

/// 分发测试用的控件树：覆盖 Button/CheckBox/TextInput/只读 TextInput/Slider/ListBox。
fn dispatch_tree() -> TreeBuilder {
    TreeBuilder::new()
        .add(window())
        .add(button("save", "保存").parent("window"))
        .add(
            Node::new("disabled", Role::Button)
                .parent("window")
                .name("禁用按钮")
                .disabled(true)
                .action(Action::Invoke)
                .action(Action::Focus),
        )
        .add(
            Node::new("remember", Role::CheckBox)
                .parent("window")
                .name("记住我")
                .checked(false)
                .action(Action::Toggle)
                .action(Action::Focus),
        )
        .add(
            Node::new("email", Role::TextInput)
                .parent("window")
                .name("邮箱")
                .value("old@example.com")
                .action(Action::SetValue)
                .action(Action::Focus),
        )
        .add(
            Node::new("subject", Role::TextInput)
                .parent("window")
                .name("主题")
                .read_only(true)
                .action(Action::SetValue)
                .action(Action::Focus),
        )
        .add(
            Node::new("volume", Role::Slider)
                .parent("window")
                .name("音量")
                .range(RangeValue::new(40.0, 0.0, 100.0).step(5.0))
                .action(Action::SetValue)
                .action(Action::Increment)
                .action(Action::Decrement)
                .action(Action::Focus),
        )
        .add(
            Node::new("choices", Role::ListBox)
                .parent("window")
                .name("主题色")
                .action(Action::Focus)
                .action(Action::Dismiss),
        )
        .add(
            Node::new("choices/light", Role::ListBoxOption)
                .parent("choices")
                .name("浅色")
                .selected(false)
                .action(Action::Select)
                .action(Action::Focus),
        )
        .add(
            Node::new("choices/dark", Role::ListBoxOption)
                .parent("choices")
                .name("深色")
                .selected(true)
                .action(Action::Select)
                .action(Action::Focus),
        )
        .focus("email")
}

#[test]
fn dispatch_runs_declared_actions_with_values() {
    let tree = dispatch_tree().build().expect("控件树合法");
    let mut recorder = Recorder {
        requests: Vec::new(),
    };

    assert_eq!(
        tree.dispatch(&ActionRequest::new("save", Action::Invoke), &mut recorder)
            .expect("Invoke 可以分发"),
        ActionOutcome::Handled
    );
    assert_eq!(
        recorder.requests.last(),
        Some(&ActionRequest::new("save", Action::Invoke))
    );

    assert_eq!(
        tree.dispatch(
            &ActionRequest::new("remember", Action::Toggle),
            &mut recorder
        )
        .expect("Toggle 可以分发"),
        ActionOutcome::Handled
    );
    assert_eq!(
        recorder.requests.last().map(|request| request.action),
        Some(Action::Toggle)
    );

    assert_eq!(
        tree.dispatch(
            &ActionRequest::new("choices/dark", Action::Select),
            &mut recorder
        )
        .expect("Select 可以分发"),
        ActionOutcome::Handled
    );
    assert_eq!(
        recorder
            .requests
            .last()
            .map(|request| request.target.clone()),
        Some(NodeId::new("choices/dark"))
    );

    let text = ActionRequest::new("email", Action::SetValue)
        .with_value(ActionValue::Text("new@example.com".to_owned()));
    assert_eq!(
        tree.dispatch(&text, &mut recorder)
            .expect("文本 SetValue 可以分发"),
        ActionOutcome::Handled
    );
    assert_eq!(
        recorder
            .requests
            .last()
            .and_then(|request| request.value.clone()),
        Some(ActionValue::Text("new@example.com".to_owned()))
    );

    let number =
        ActionRequest::new("volume", Action::SetValue).with_value(ActionValue::Number(55.5));
    assert_eq!(
        tree.dispatch(&number, &mut recorder)
            .expect("滑块 SetValue 可以分发"),
        ActionOutcome::Handled
    );
    match recorder
        .requests
        .last()
        .and_then(|request| request.value.clone())
    {
        Some(ActionValue::Number(value)) => assert_close(value, 55.5),
        other => panic!("期望数值 55.5，得到 {other:?}"),
    }

    assert_eq!(
        tree.dispatch(&ActionRequest::new("save", Action::Focus), &mut recorder)
            .expect("Focus 可以分发"),
        ActionOutcome::Handled
    );
    assert_eq!(recorder.requests.len(), 6);

    // 闭包 FnMut 也通过 blanket impl 实现 ActionHandler。
    let mut closure_calls = 0_usize;
    let mut closure = |_: &ActionRequest| {
        closure_calls += 1;
        ActionOutcome::Handled
    };
    assert_eq!(
        tree.dispatch(&ActionRequest::new("save", Action::Invoke), &mut closure)
            .expect("闭包处理器"),
        ActionOutcome::Handled
    );
    assert_eq!(closure_calls, 1);
}

#[test]
fn dispatch_rejects_disabled_undeclared_readonly_and_bad_values() {
    let tree = dispatch_tree().build().expect("控件树合法");
    let mut recorder = Recorder {
        requests: Vec::new(),
    };

    let err = tree
        .dispatch(
            &ActionRequest::new("missing", Action::Invoke),
            &mut recorder,
        )
        .expect_err("未知目标应失败");
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::ActionTargetNotFound {
            target: NodeId::new("missing")
        }
    );

    let err = tree
        .dispatch(
            &ActionRequest::new("disabled", Action::Invoke),
            &mut recorder,
        )
        .expect_err("禁用目标应失败");
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::ActionTargetDisabled {
            node: NodeId::new("disabled"),
            action: Action::Invoke
        }
    );
    assert!(err.to_string().contains("禁用"));

    // Button 角色允许 Toggle，但 save 没声明它 → ActionNotDeclared（不是 UnsupportedAction）。
    let err = tree
        .dispatch(&ActionRequest::new("save", Action::Toggle), &mut recorder)
        .expect_err("未声明的动作应失败");
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::ActionNotDeclared {
            node: NodeId::new("save"),
            action: Action::Toggle
        }
    );

    let readonly = ActionRequest::new("subject", Action::SetValue)
        .with_value(ActionValue::Text("新主题".to_owned()));
    let err = tree
        .dispatch(&readonly, &mut recorder)
        .expect_err("只读目标应失败");
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::ActionTargetReadOnly {
            node: NodeId::new("subject"),
            action: Action::SetValue
        }
    );
    assert!(err.to_string().contains("只读"));

    let err = tree
        .dispatch(
            &ActionRequest::new("email", Action::SetValue),
            &mut recorder,
        )
        .expect_err("缺值应失败");
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::InvalidActionValue {
            node: NodeId::new("email"),
            action: Action::SetValue
        }
    );
    let err = tree
        .dispatch(
            &ActionRequest::new("email", Action::SetValue).with_value(ActionValue::Number(1.0)),
            &mut recorder,
        )
        .expect_err("文本框要求文本值");
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::InvalidActionValue {
            node: NodeId::new("email"),
            action: Action::SetValue
        }
    );
    let err = tree
        .dispatch(
            &ActionRequest::new("volume", Action::SetValue)
                .with_value(ActionValue::Text("50".to_owned())),
            &mut recorder,
        )
        .expect_err("滑块要求数值");
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::InvalidActionValue {
            node: NodeId::new("volume"),
            action: Action::SetValue
        }
    );
    let err = tree
        .dispatch(
            &ActionRequest::new("volume", Action::SetValue)
                .with_value(ActionValue::Number(f64::NAN)),
            &mut recorder,
        )
        .expect_err("滑块拒绝非有限数值");
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::InvalidActionValue {
            node: NodeId::new("volume"),
            action: Action::SetValue
        }
    );
    let err = tree
        .dispatch(
            &ActionRequest::new("save", Action::Invoke)
                .with_value(ActionValue::Text("多余".to_owned())),
            &mut recorder,
        )
        .expect_err("Invoke 不接受附加值");
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::UnexpectedActionValue {
            node: NodeId::new("save"),
            action: Action::Invoke
        }
    );
    assert!(
        recorder.requests.is_empty(),
        "校验失败时处理器一次也不应被调用"
    );

    // 处理器按业务状态拒绝不是语义错误：dispatch 返回 Ok(Rejected)。
    let mut reject = |_: &ActionRequest| ActionOutcome::Rejected;
    assert_eq!(
        tree.dispatch(&ActionRequest::new("save", Action::Invoke), &mut reject)
            .expect("处理器拒绝不是语义错误"),
        ActionOutcome::Rejected
    );
}

#[test]
fn dispatch_rejects_background_actions_while_modal_open() {
    let tree = modal_tree(true, "dialog.delete/confirm")
        .build()
        .expect("模态树合法");
    let mut recorder = Recorder {
        requests: Vec::new(),
    };
    // trigger 是后台的合法按钮（声明了 Invoke），但模态打开时不可达。
    let err = tree
        .dispatch(
            &ActionRequest::new("trigger", Action::Invoke),
            &mut recorder,
        )
        .expect_err("模态后台的动作应被拒绝");
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::ActionTargetInaccessible {
            node: NodeId::new("trigger"),
            action: Action::Invoke
        }
    );
    assert!(err.to_string().contains("不可达"));
    assert!(recorder.requests.is_empty());
    // 模态子树内的动作正常分发。
    assert_eq!(
        tree.dispatch(
            &ActionRequest::new("dialog.delete/confirm", Action::Invoke),
            &mut recorder
        )
        .expect("模态内按钮可以分发"),
        ActionOutcome::Handled
    );
    assert_eq!(
        tree.dispatch(
            &ActionRequest::new("dialog.delete", Action::Dismiss),
            &mut recorder
        )
        .expect("对话框的 Dismiss 可以分发"),
        ActionOutcome::Handled
    );
    assert_eq!(recorder.requests.len(), 2);
}

#[test]
fn tree_update_changes_dispatch_and_snapshot() {
    let build = |disabled: bool| -> gelv_ui::semantics::SemanticTree {
        TreeBuilder::new()
            .add(window())
            .add(
                Node::new("delete", Role::Button)
                    .parent("window")
                    .name("删除")
                    .disabled(disabled)
                    .action(Action::Invoke)
                    .action(Action::Focus),
            )
            .build()
            .expect("合法树")
    };
    let mut handler = |_: &ActionRequest| ActionOutcome::Handled;

    let before = build(true);
    let err = before
        .dispatch(&ActionRequest::new("delete", Action::Invoke), &mut handler)
        .expect_err("禁用时不能分发");
    assert_eq!(
        *err.kind(),
        SemanticErrorKind::ActionTargetDisabled {
            node: NodeId::new("delete"),
            action: Action::Invoke
        }
    );
    assert!(
        before
            .snapshot()
            .node("delete")
            .expect("delete 存在")
            .states
            .disabled
    );

    // 状态更新 = 用同一个稳定 ID 重建树；动作分发与快照都跟随新状态。
    let after = build(false);
    assert_eq!(
        after
            .dispatch(&ActionRequest::new("delete", Action::Invoke), &mut handler)
            .expect("启用后可以分发"),
        ActionOutcome::Handled
    );
    let after_snapshot = after.snapshot();
    let delete = after_snapshot.node("delete").expect("delete 存在");
    assert!(!delete.states.disabled);
    assert_eq!(delete.id, NodeId::new("delete"));
    assert_ne!(
        before.snapshot().to_json_string(),
        after_snapshot.to_json_string()
    );
}
