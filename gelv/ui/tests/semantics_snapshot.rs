//! 语义快照测试（纯 CPU）：角色/状态/动作序列化稳定、固定字段顺序的 JSON 文本、
//! 虚拟列表的完整计数与 0 起索引、模态/inert 的可访问标记与确定性。
#![allow(clippy::too_many_lines)] // 快照断言按场景集中成用例，便于对照完整的期望文本。

use std::collections::BTreeSet;

use gelv_ui::semantics::{
    Action, Collection, Live, Node, NodeId, PixelBounds, RangeValue, Relation, Role,
    SNAPSHOT_SCHEMA, ToggleState, TreeBuilder,
};

/// 在快照 JSON 值里按 ID 找节点。
fn json_node<'a>(snapshot: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
    snapshot["nodes"]
        .as_array()
        .expect("nodes 应是数组")
        .iter()
        .find(|node| node["id"] == id)
        .unwrap_or_else(|| panic!("快照缺少节点 {id}"))
}

#[test]
fn role_action_state_vocabulary_is_closed_and_stable() {
    let expected_roles = [
        "window",
        "dialog",
        "pane",
        "group",
        "button",
        "check-box",
        "radio-button",
        "radio-group",
        "switch",
        "combo-box",
        "text-input",
        "multiline-text-input",
        "list",
        "list-item",
        "list-box",
        "list-box-option",
        "menu",
        "menu-item",
        "tab-list",
        "tab",
        "tab-panel",
        "tooltip",
        "progress",
        "slider",
        "separator",
        "image",
        "text",
        "heading",
        "scroll-view",
    ];
    let roles: Vec<&str> = Role::ALL.iter().map(|role| role.as_str()).collect();
    assert_eq!(roles, expected_roles, "角色闭集或字符串名变了");
    let unique_roles: BTreeSet<&str> = roles.iter().copied().collect();
    assert_eq!(unique_roles.len(), roles.len(), "角色字符串名必须唯一");

    let expected_actions = [
        "invoke",
        "toggle",
        "select",
        "expand",
        "collapse",
        "set-value",
        "increment",
        "decrement",
        "focus",
        "dismiss",
    ];
    let actions: Vec<&str> = Action::ALL.iter().map(|action| action.as_str()).collect();
    assert_eq!(actions, expected_actions, "动作闭集或字符串名变了");
    let unique_actions: BTreeSet<&str> = actions.iter().copied().collect();
    assert_eq!(unique_actions.len(), actions.len(), "动作字符串名必须唯一");

    assert_eq!(
        [Live::Off, Live::Polite, Live::Assertive].map(Live::as_str),
        ["off", "polite", "assertive"]
    );
    assert_eq!(
        [ToggleState::Off, ToggleState::On, ToggleState::Mixed].map(ToggleState::as_str),
        ["off", "on", "mixed"]
    );
    assert_eq!(ToggleState::from(false), ToggleState::Off);
    assert_eq!(ToggleState::from(true), ToggleState::On);
    assert_eq!(
        [
            Relation::Label,
            Relation::Description,
            Relation::Error,
            Relation::Controls
        ]
        .map(Relation::as_str),
        ["label", "description", "error", "controls"]
    );
    assert_eq!(SNAPSHOT_SCHEMA, "gelv-ui.semantics.v1");

    // 动作/状态闭集与角色允许表的关系：每个角色允许的动作都在动作闭集里。
    for role in Role::ALL {
        for action in Action::ALL {
            if role.allows(*action) {
                assert!(actions.contains(&action.as_str()));
            }
        }
    }
}

#[test]
fn states_serialize_all_forms_with_a_fixed_key_set() {
    let tree = TreeBuilder::new()
        .add(Node::new("window", Role::Window).name("理与念"))
        .add(
            Node::new("list", Role::List)
                .parent("window")
                .name("收件箱")
                .collection(Collection::container(2))
                .multiselectable(true),
        )
        .add(
            Node::new("item.on", Role::ListItem)
                .parent("list")
                .name("选中项")
                .selected(true)
                .collection(Collection::item(2, 0))
                .action(Action::Select),
        )
        .add(
            Node::new("item.off", Role::ListItem)
                .parent("list")
                .name("未选项")
                .selected(false)
                .collection(Collection::item(2, 1))
                .action(Action::Select),
        )
        .add(
            Node::new("check.on", Role::CheckBox)
                .parent("window")
                .name("开")
                .checked(true)
                .action(Action::Toggle),
        )
        .add(
            Node::new("check.off", Role::CheckBox)
                .parent("window")
                .name("关")
                .checked(false)
                .action(Action::Toggle),
        )
        .add(
            Node::new("check.mixed", Role::CheckBox)
                .parent("window")
                .name("混合")
                .checked(ToggleState::Mixed)
                .action(Action::Toggle),
        )
        .add(
            Node::new("toggle", Role::Button)
                .parent("window")
                .name("加粗")
                .pressed(true)
                .action(Action::Invoke)
                .action(Action::Toggle),
        )
        .add(
            Node::new("picker", Role::ComboBox)
                .parent("window")
                .name("主题")
                .expanded(false)
                .action(Action::Expand)
                .action(Action::Collapse),
        )
        .add(
            Node::new("field", Role::TextInput)
                .parent("window")
                .name("邮箱")
                .value("")
                .required(true)
                .invalid(true)
                .action(Action::SetValue),
        )
        .add(
            Node::new("status", Role::Text)
                .parent("window")
                .name("已保存")
                .live(Live::Polite),
        )
        .add(
            Node::new("alert", Role::Text)
                .parent("window")
                .name("网络已断开")
                .live(Live::Assertive),
        )
        .add(
            Node::new("busy", Role::Progress)
                .parent("window")
                .name("正在加载")
                .busy(true)
                .range(RangeValue::indeterminate(0.0, 100.0)),
        )
        .build()
        .expect("状态夹具合法");
    let snapshot = tree.snapshot();
    let json = snapshot.to_json_value();
    let text = snapshot.to_json_string();

    // 状态对象总是带全部 13 个字段（不因状态不适用而缺键），节点对象总是 19 个字段。
    let expected_state_keys: BTreeSet<&str> = [
        "focused",
        "disabled",
        "selected",
        "checked",
        "pressed",
        "expanded",
        "required",
        "invalid",
        "modal",
        "read_only",
        "busy",
        "multiselectable",
        "live",
    ]
    .into_iter()
    .collect();
    let expected_node_keys: BTreeSet<&str> = [
        "id",
        "role",
        "parent",
        "name",
        "description",
        "help",
        "value",
        "states",
        "actions",
        "bounds",
        "collection",
        "range",
        "level",
        "labelled_by",
        "described_by",
        "error_message",
        "controls",
        "children",
        "accessible",
    ]
    .into_iter()
    .collect();
    for node in json["nodes"].as_array().expect("nodes 是数组") {
        let object = node.as_object().expect("节点是对象");
        let keys: BTreeSet<&str> = object.keys().map(String::as_str).collect();
        assert_eq!(keys, expected_node_keys, "节点字段集合变了：{node}");
        let states = object["states"].as_object().expect("states 是对象");
        let state_keys: BTreeSet<&str> = states.keys().map(String::as_str).collect();
        assert_eq!(state_keys, expected_state_keys, "状态字段集合变了");
    }
    // 固定字段顺序的文本：states 的键按声明顺序写在同一行。
    assert!(
        text.contains(
            "\"states\": {\"focused\": false, \"disabled\": false, \"selected\": null, \"checked\": null, \"pressed\": null, \"expanded\": null, \"required\": false, \"invalid\": false, \"modal\": false, \"read_only\": false, \"busy\": false, \"multiselectable\": false, \"live\": \"off\"}"
        ),
        "states 的字段顺序或值格式变了：\n{text}"
    );
    assert!(text.contains("\"actions\": [\"expand\", \"collapse\"]"));
    assert!(text.contains("\"actions\": [\"invoke\", \"toggle\"]"));

    // 三态/可选取值：Some(false) 与 None 必须区分。
    assert_eq!(json_node(&json, "item.on")["states"]["selected"], true);
    assert_eq!(json_node(&json, "item.off")["states"]["selected"], false);
    assert_eq!(
        json_node(&json, "window")["states"]["selected"],
        serde_json::Value::Null
    );
    assert_eq!(json_node(&json, "check.on")["states"]["checked"], "on");
    assert_eq!(json_node(&json, "check.off")["states"]["checked"], "off");
    assert_eq!(
        json_node(&json, "check.mixed")["states"]["checked"],
        "mixed"
    );
    assert_eq!(json_node(&json, "toggle")["states"]["pressed"], "on");
    assert_eq!(
        json_node(&json, "toggle")["states"]["checked"],
        serde_json::Value::Null
    );
    assert_eq!(json_node(&json, "picker")["states"]["expanded"], false);
    assert_eq!(json_node(&json, "list")["states"]["multiselectable"], true);
    assert_eq!(json_node(&json, "field")["states"]["required"], true);
    assert_eq!(json_node(&json, "field")["states"]["invalid"], true);
    assert_eq!(json_node(&json, "status")["states"]["live"], "polite");
    assert_eq!(json_node(&json, "alert")["states"]["live"], "assertive");
    assert_eq!(json_node(&json, "window")["states"]["live"], "off");
    assert_eq!(json_node(&json, "busy")["states"]["busy"], true);
    assert_eq!(
        json_node(&json, "busy")["range"]["value"],
        serde_json::Value::Null
    );
    assert_eq!(json_node(&json, "busy")["range"]["min"], 0.0);
    assert_eq!(json_node(&json, "busy")["range"]["max"], 100.0);
    assert_eq!(
        json_node(&json, "busy")["range"]["step"],
        serde_json::Value::Null
    );
    assert_eq!(json_node(&json, "field")["value"], "");
    // 只有在焦点里的节点 focused=true；本夹具无焦点。
    assert!(snapshot.nodes().iter().all(|node| !node.states.focused));
    assert_eq!(
        snapshot.node("item.on").expect("item.on 存在").actions,
        vec![Action::Select]
    );
    assert_eq!(
        snapshot.node("toggle").expect("toggle 存在").actions,
        vec![Action::Invoke, Action::Toggle]
    );
}

#[test]
fn snapshot_json_text_is_byte_stable_with_fixed_field_order() {
    let build = || -> TreeBuilder {
        TreeBuilder::new()
            .add(Node::new("window", Role::Window).name("理与念"))
            .add(
                Node::new("save", Role::Button)
                    .parent("window")
                    .name("保存")
                    .action(Action::Invoke)
                    .action(Action::Focus)
                    .bounds(PixelBounds::new(12.0, 8.0, 80.0, 32.0)),
            )
            .focus("save")
    };
    let first = build().build().expect("快照夹具合法");
    let second = build().build().expect("快照夹具合法");
    let text = first.snapshot().to_json_string();
    assert_eq!(
        text,
        second.snapshot().to_json_string(),
        "同一棵树重复构建必须逐字节一致"
    );
    assert_eq!(
        text,
        second.snapshot().to_json_string(),
        "同一快照重复导出必须逐字节一致"
    );
    assert_eq!(
        first.snapshot().to_json_value(),
        serde_json::from_str::<serde_json::Value>(&text).expect("导出的文本应是合法 JSON"),
        "JSON 值与结构化导出应表达同一内容"
    );

    let expected = r#"{
  "schema": "gelv-ui.semantics.v1",
  "root": "window",
  "focus": "save",
  "modal": null,
  "nodes": [
    {
      "id": "window",
      "role": "window",
      "parent": null,
      "name": "理与念",
      "description": null,
      "help": null,
      "value": null,
      "states": {"focused": false, "disabled": false, "selected": null, "checked": null, "pressed": null, "expanded": null, "required": false, "invalid": false, "modal": false, "read_only": false, "busy": false, "multiselectable": false, "live": "off"},
      "actions": [],
      "bounds": null,
      "collection": null,
      "range": null,
      "level": null,
      "labelled_by": null,
      "described_by": [],
      "error_message": null,
      "controls": [],
      "children": ["save"],
      "accessible": true
    },
    {
      "id": "save",
      "role": "button",
      "parent": "window",
      "name": "保存",
      "description": null,
      "help": null,
      "value": null,
      "states": {"focused": true, "disabled": false, "selected": null, "checked": null, "pressed": null, "expanded": null, "required": false, "invalid": false, "modal": false, "read_only": false, "busy": false, "multiselectable": false, "live": "off"},
      "actions": ["invoke", "focus"],
      "bounds": {"x": 12.0, "y": 8.0, "width": 80.0, "height": 32.0},
      "collection": null,
      "range": null,
      "level": null,
      "labelled_by": null,
      "described_by": [],
      "error_message": null,
      "controls": [],
      "children": [],
      "accessible": true
    }
  ]
}"#;
    assert_eq!(
        text, expected,
        "快照文本的字段顺序/格式变了；v1 契约需要评审"
    );
    assert_eq!(first.snapshot().focus().map(NodeId::as_str), Some("save"));
    assert!(first.snapshot().node("save").is_some());
    assert!(first.snapshot().node("missing").is_none());
}

#[test]
fn virtual_list_counts_all_logical_items_with_only_viewport_rows_realized() {
    const TOTAL: usize = 10_000;
    // 只实现视口附近的 14 行（9000..9014），但逻辑总数仍是 10000；ID 绑定条目稳定 key。
    let build = |rows: &[usize]| -> TreeBuilder {
        let mut builder = TreeBuilder::new().add(
            Node::new("inbox", Role::List)
                .name("收件箱")
                .collection(Collection::container(TOTAL)),
        );
        for &index in rows {
            builder = builder.add(
                Node::new(format!("inbox/item/{index}"), Role::ListItem)
                    .parent("inbox")
                    .name(format!("第 {} 封邮件", index + 1))
                    .collection(Collection::item(TOTAL, index))
                    .selected(index == 9_001)
                    .action(Action::Select)
                    .action(Action::Focus),
            );
        }
        builder
    };
    let rows: Vec<usize> = (9_000..9_014).collect();
    let tree = build(&rows).build().expect("虚拟列表语义合法");
    let snapshot = tree.snapshot();
    // 只有列表 + 14 个实现行，而不是 10001 个节点。
    assert_eq!(snapshot.nodes().len(), 15);
    assert_eq!(snapshot.root().map(NodeId::as_str), Some("inbox"));
    let list = snapshot.node("inbox").expect("列表存在");
    assert_eq!(list.role, Role::List);
    assert_eq!(list.collection, Some(Collection::container(TOTAL)));
    assert_eq!(list.name.as_deref(), Some("收件箱"));
    assert_eq!(list.children.len(), 14);
    let mut selected = Vec::new();
    for &index in &rows {
        let id = format!("inbox/item/{index}");
        let item = snapshot.node(&id).expect("实现行存在");
        assert_eq!(item.role, Role::ListItem);
        assert_eq!(item.parent, Some(NodeId::new("inbox")));
        assert_eq!(item.collection, Some(Collection::item(TOTAL, index)));
        assert_eq!(item.actions, vec![Action::Select, Action::Focus]);
        assert!(item.accessible);
        if item.states.selected == Some(true) {
            selected.push(index);
        }
        assert_eq!(
            item.name.as_deref(),
            Some(format!("第 {} 封邮件", index + 1).as_str())
        );
    }
    assert_eq!(selected, vec![9_001], "只有数据索引 9001 的项被选中");

    let json = snapshot.to_json_value();
    assert_eq!(json_node(&json, "inbox")["collection"]["total"], TOTAL);
    assert_eq!(
        json_node(&json, "inbox")["collection"]["index"],
        serde_json::Value::Null
    );
    assert_eq!(
        json_node(&json, "inbox/item/9000")["collection"]["index"],
        9_000
    );
    assert_eq!(
        json_node(&json, "inbox/item/9013")["collection"]["index"],
        9_013
    );
    assert_eq!(
        json_node(&json, "inbox/item/9013")["collection"]["total"],
        TOTAL
    );
    assert_eq!(
        json_node(&json, "inbox/item/9000")["collection"]["total"],
        TOTAL
    );
    assert_eq!(json["nodes"].as_array().expect("nodes 数组").len(), 15);
    let text = snapshot.to_json_string();
    assert!(text.contains("\"collection\": {\"total\": 10000, \"index\": 9013},"));
    assert!(text.contains("\"collection\": {\"total\": 10000, \"index\": null},"));

    // 回收后换一批实现行（例如滚动到 9001..9015）：稳定 ID 不变，索引仍是逻辑索引。
    let shifted: Vec<usize> = (9_001..9_015).collect();
    let shifted_snapshot = build(&shifted)
        .build()
        .expect("滚动后的列表合法")
        .snapshot();
    assert_eq!(shifted_snapshot.nodes().len(), 15);
    for &index in &shifted {
        let id = format!("inbox/item/{index}");
        let item = shifted_snapshot.node(&id).expect("滚动后项存在");
        assert_eq!(item.collection, Some(Collection::item(TOTAL, index)));
    }
    assert!(
        shifted_snapshot.node("inbox/item/9000").is_none(),
        "回收掉的 9000 不再出现在实现行里，但它仍被列表 total=10000 计数"
    );
    assert_eq!(
        shifted_snapshot.node("inbox").expect("列表存在").collection,
        Some(Collection::container(TOTAL))
    );

    // 倒序插入（改变阅读顺序）不改变稳定 ID 的集合与索引。
    let mut reversed = rows.clone();
    reversed.reverse();
    let reversed_snapshot = build(&reversed).build().expect("倒序列表合法").snapshot();
    let original_ids: BTreeSet<&str> = snapshot
        .nodes()
        .iter()
        .map(|node| node.id.as_str())
        .collect();
    let reversed_ids: BTreeSet<&str> = reversed_snapshot
        .nodes()
        .iter()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(original_ids, reversed_ids, "重排不改变稳定 ID 集合");
    let first_child = reversed_snapshot
        .node("inbox")
        .expect("列表存在")
        .children
        .first()
        .cloned();
    assert_eq!(first_child, Some(NodeId::new("inbox/item/9013")));
    for &index in &rows {
        let id = format!("inbox/item/{index}");
        assert_eq!(
            reversed_snapshot
                .node(&id)
                .expect("倒序后项存在")
                .collection,
            Some(Collection::item(TOTAL, index))
        );
    }
    assert_ne!(
        snapshot.to_json_string(),
        reversed_snapshot.to_json_string(),
        "阅读顺序变化应体现在快照文本里"
    );
}

#[test]
fn modal_inert_and_close_transitions_are_deterministic_in_snapshots() {
    let modal_tree = |modal: bool| -> TreeBuilder {
        TreeBuilder::new()
            .add(Node::new("window", Role::Window).name("理与念"))
            .add(
                Node::new("trigger", Role::Button)
                    .parent("window")
                    .name("删除")
                    .action(Action::Invoke)
                    .action(Action::Focus),
            )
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
                Node::new("dialog.delete/cancel", Role::Button)
                    .parent("dialog.delete")
                    .name("取消")
                    .action(Action::Invoke)
                    .action(Action::Focus),
            )
            .focus(if modal {
                "dialog.delete/cancel"
            } else {
                "trigger"
            })
    };
    let open = modal_tree(true).build().expect("模态树合法");
    let open_snapshot = open.snapshot();
    let open_text = open_snapshot.to_json_string();
    assert_eq!(
        modal_tree(true)
            .build()
            .expect("模态树合法")
            .snapshot()
            .to_json_string(),
        open_text,
        "同一模态状态重复构建必须逐字节一致"
    );
    let open_json = open_snapshot.to_json_value();
    assert_eq!(open_json["modal"], "dialog.delete");
    assert_eq!(open_json["focus"], "dialog.delete/cancel");
    assert_eq!(open_json["root"], "window");
    assert_eq!(json_node(&open_json, "trigger")["accessible"], false);
    assert_eq!(json_node(&open_json, "dialog.delete")["accessible"], true);
    assert_eq!(
        json_node(&open_json, "dialog.delete")["states"]["modal"],
        true
    );
    assert_eq!(json_node(&open_json, "window")["accessible"], true);
    assert_eq!(
        json_node(&open_json, "dialog.delete/cancel")["states"]["focused"],
        true
    );
    assert_eq!(json_node(&open_json, "trigger")["states"]["focused"], false);
    assert!(open_text.contains("\"modal\": \"dialog.delete\","));
    let accessible: Vec<&str> = open_snapshot
        .accessible_nodes()
        .map(|node| node.id.as_str())
        .collect();
    assert_eq!(
        accessible,
        [
            "window",
            "dialog.delete",
            "dialog.delete/title",
            "dialog.delete/cancel"
        ]
    );

    // 关闭模态：模态字段为 null、后台恢复可访问、焦点归还触发者；快照文本与打开时不同。
    let closed = modal_tree(false).build().expect("非模态树合法");
    let closed_snapshot = closed.snapshot();
    let closed_json = closed_snapshot.to_json_value();
    assert_eq!(closed_json["modal"], serde_json::Value::Null);
    assert_eq!(closed_json["focus"], "trigger");
    assert_eq!(json_node(&closed_json, "trigger")["accessible"], true);
    assert_eq!(
        json_node(&closed_json, "dialog.delete/cancel")["states"]["focused"],
        false
    );
    assert_eq!(
        json_node(&closed_json, "trigger")["states"]["focused"],
        true
    );
    assert_ne!(open_text, closed_snapshot.to_json_string());
    assert!(
        closed_snapshot.nodes().iter().all(|node| node.accessible),
        "关闭模态后全部节点恢复可访问"
    );

    // 显式 inert 子树：结构仍在快照里，accessible=false，且不依赖模态。
    let inert = TreeBuilder::new()
        .add(Node::new("window", Role::Window).name("理与念"))
        .add(
            Node::new("visible", Role::Button)
                .parent("window")
                .name("可见按钮")
                .action(Action::Invoke)
                .action(Action::Focus),
        )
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
        .inert("hidden")
        .focus("visible")
        .build()
        .expect("inert 树合法");
    let inert_snapshot = inert.snapshot();
    let inert_json = inert_snapshot.to_json_value();
    assert_eq!(inert_json["modal"], serde_json::Value::Null);
    assert_eq!(json_node(&inert_json, "hidden")["accessible"], false);
    assert_eq!(json_node(&inert_json, "hidden/note")["accessible"], false);
    assert_eq!(json_node(&inert_json, "visible")["accessible"], true);
    assert_eq!(inert_json["nodes"].as_array().expect("nodes 数组").len(), 4);
    assert!(
        inert_snapshot
            .to_json_string()
            .contains("\"accessible\": false")
    );
}
