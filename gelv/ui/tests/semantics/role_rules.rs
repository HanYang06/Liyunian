//! `semantics` 的 `role_rules` 测试组（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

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
