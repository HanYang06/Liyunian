//! `semantics` 的 `dispatch` 测试组（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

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
