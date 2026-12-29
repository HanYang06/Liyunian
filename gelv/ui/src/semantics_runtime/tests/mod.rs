    #![allow(
        clippy::assert_is_empty,
        clippy::field_reassign_with_default,
        clippy::type_complexity
    )]

#[allow(clippy::wildcard_imports)]
    use super::*;
    use crate::box_model::Box;
    use crate::focus::{
        FocusCause, FocusId, FocusModel, FocusRole, FocusScope as ModelFocusScope, FocusTarget,
        ScopeId,
    };
    use crate::interaction::{FocusScope, Pressable};
    use crate::layout::VStack;
    use crate::semantics::{SemanticId, ToggleState};
    use crate::typography::Text;

    type Msg = &'static str;

    fn text_body(text: &str) -> Element<Msg> {
        Text::body(text).into()
    }

    fn pressable() -> Pressable<Msg> {
        Pressable::new(|_| Element::from(Box::new()))
    }

    fn button(name: &str, id: &str) -> Element<Msg> {
        let pressable: Pressable<Msg> = pressable().role(Role::Button).name(name).semantic_id(id);
        pressable.into()
    }

    fn build(root: &Element<Msg>, input: &SemanticBuildInput) -> Result<SemanticsRuntime, UiError> {
        build_semantics(root, input)
    }

    fn build_ok(root: &Element<Msg>) -> SemanticsRuntime {
        build(root, &SemanticBuildInput::default()).expect("语义树应构建成功")
    }

    fn build_err(root: &Element<Msg>) -> String {
        build(root, &SemanticBuildInput::default())
            .expect_err("应返回挂载期诊断")
            .message()
            .to_owned()
    }

    fn ids(runtime: &SemanticsRuntime) -> Vec<String> {
        runtime
            .snapshot()
            .nodes()
            .iter()
            .map(|node| node.id.as_str().to_owned())
            .collect()
    }

    #[derive(Default)]
    struct FakeSink {
        commands: Vec<SemanticCommand>,
        outcome: Option<ActionOutcome>,
    }

    impl SemanticCommandSink for FakeSink {
        fn dispatch(&mut self, command: SemanticCommand) -> ActionOutcome {
            self.commands.push(command);
            self.outcome.unwrap_or(ActionOutcome::Handled)
        }
    }

    #[test]
    fn tree_reading_order_scope_prefix_relations_and_text() {
        let label = text_body("邮箱").semantic_id("label");
        let hint = text_body("用于登录").semantic_id("hint");
        let pressable: Pressable<Msg> = pressable()
            .role(Role::Button)
            .name("提交")
            .semantic_id("submit")
            .labelled_by("label")
            .described_by("hint")
            .described_by("hint")
            .invalid(true)
            .error_message("error");
        let submit: Element<Msg> = pressable.into();
        let error = text_body("邮箱不能为空").semantic_id("error");
        let field: Element<Msg> = VStack::<Msg>::new()
            .child(label)
            .child(hint)
            .child(submit)
            .child(error)
            .into();
        let field = field.semantic_id("field").semantic_scope();
        let heading: Element<Msg> = Text::heading("设置").into();
        let root: Element<Msg> = VStack::<Msg>::new().child(heading).child(field).into();
        let mut input = SemanticBuildInput::default();
        input.root_name = Some("设置 — 格律".to_owned());
        let runtime = build(&root, &input).expect("语义树");
        let snapshot = runtime.snapshot();
        assert_eq!(
            ids(&runtime),
            vec![
                "window",
                "window/heading-1",
                "window/field",
                "window/field/label",
                "window/field/hint",
                "window/field/submit",
                "window/field/error",
            ]
        );
        let root_node = snapshot.node("window").expect("根");
        assert_eq!(root_node.role, Role::Window);
        assert_eq!(root_node.name.as_deref(), Some("设置 — 格律"));
        assert_eq!(
            root_node.children,
            vec![NodeId::new("window/heading-1"), NodeId::new("window/field")]
        );
        let heading = snapshot.node("window/heading-1").expect("标题");
        assert_eq!(heading.role, Role::Heading);
        assert_eq!(heading.name.as_deref(), Some("设置"));
        let field = snapshot.node("window/field").expect("字段组");
        assert_eq!(field.role, Role::Group);
        assert_eq!(
            field.children,
            vec![
                NodeId::new("window/field/label"),
                NodeId::new("window/field/hint"),
                NodeId::new("window/field/submit"),
                NodeId::new("window/field/error"),
            ]
        );
        let submit = snapshot.node("window/field/submit").expect("按钮");
        assert_eq!(submit.role, Role::Button);
        assert_eq!(submit.name.as_deref(), Some("提交"));
        assert_eq!(
            submit.labelled_by.as_ref().map(NodeId::as_str),
            Some("window/field/label")
        );
        assert_eq!(
            submit
                .described_by
                .iter()
                .map(NodeId::as_str)
                .collect::<Vec<_>>(),
            vec!["window/field/hint"],
            "重复 described_by 去重"
        );
        assert_eq!(
            submit.error_message.as_ref().map(NodeId::as_str),
            Some("window/field/error")
        );
        assert!(submit.states.invalid);
        assert_eq!(submit.actions, vec![Action::Invoke, Action::Focus]);
        let error = snapshot.node("window/field/error").expect("错误文本");
        assert_eq!(error.role, Role::Text);
        assert_eq!(error.name.as_deref(), Some("邮箱不能为空"));
    }

    #[test]
    fn static_text_roles_empty_skipped_and_live() {
        let heading: Element<Msg> = Text::heading("标题").into();
        let title: Element<Msg> = Text::title("面板").into();
        let empty: Element<Msg> = Text::body("   ").into();
        let live: Element<Msg> =
            text_body("已保存").semantic_live(crate::semantics::Live::Assertive);
        let root: Element<Msg> = VStack::<Msg>::new()
            .child(heading)
            .child(title)
            .child(empty)
            .child(live)
            .into();
        let runtime = build_ok(&root);
        let snapshot = runtime.snapshot();
        assert_eq!(
            ids(&runtime),
            vec![
                "window",
                "window/heading-1",
                "window/text-1",
                "window/text-2"
            ]
        );
        assert_eq!(
            snapshot.node("window/heading-1").expect("heading").role,
            Role::Heading
        );
        assert_eq!(
            snapshot
                .node("window/text-1")
                .expect("text")
                .name
                .as_deref(),
            Some("面板")
        );
        assert_eq!(
            snapshot.node("window/text-1").expect("text").role,
            Role::Text
        );
        assert_eq!(
            snapshot.node("window/text-2").expect("live").states.live,
            crate::semantics::Live::Assertive
        );
    }

    #[test]
    fn pressable_semantics_states_actions_and_focus_scope_trap() {
        let check: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::CheckBox)
                .name("同意")
                .checked(ToggleState::On)
                .semantic_id("agree");
            pressable.into()
        };
        let combo: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::ComboBox)
                .name("选择")
                .expanded(true)
                .semantic_id("combo");
            pressable.into()
        };
        let radio: Element<Msg> = FocusScope::new(Box::new())
            .role(Role::RadioGroup)
            .name("通知")
            .semantic_id("notify")
            .into();
        let dialog_content: Element<Msg> = button("确认", "ok");
        let dialog: Element<Msg> = FocusScope::new(dialog_content)
            .trap(true)
            .role(Role::Dialog)
            .name("删除确认")
            .semantic_id("confirm")
            .into();
        let dialog = dialog.semantic_scope();
        let root: Element<Msg> = VStack::<Msg>::new()
            .child(check)
            .child(combo)
            .child(radio)
            .child(dialog)
            .into();
        let runtime = build_ok(&root);
        let snapshot = runtime.snapshot();
        let check = snapshot.node("window/agree").expect("复选框");
        assert_eq!(check.states.checked, Some(ToggleState::On));
        assert_eq!(check.actions, vec![Action::Toggle, Action::Focus]);
        let combo = snapshot.node("window/combo").expect("组合框");
        assert_eq!(combo.states.expanded, Some(true));
        assert_eq!(combo.actions, vec![Action::Collapse, Action::Focus]);
        let radio = snapshot.node("window/notify").expect("单选组");
        assert_eq!(radio.role, Role::RadioGroup);
        assert_eq!(radio.actions, vec![Action::Focus]);
        assert!(!radio.states.modal);
        let dialog = snapshot.node("window/confirm").expect("对话框");
        assert_eq!(dialog.role, Role::Dialog);
        assert!(dialog.states.modal);
        assert_eq!(dialog.actions, vec![Action::Dismiss]);
        assert_eq!(dialog.name.as_deref(), Some("删除确认"));
        assert_eq!(dialog.children, vec![NodeId::new("window/confirm/ok")]);
        // 焦点组只允许 Dialog 使用 trap(true)。
        let bad: Element<Msg> = FocusScope::new(Box::new())
            .trap(true)
            .role(Role::RadioGroup)
            .name("组")
            .into();
        assert!(build_err(&bad).contains("只有 dialog 角色可以是模态"));
    }

    #[test]
    fn pressable_states_come_from_state_layer_lookup() {
        let pressable: Pressable<Msg> = pressable()
            .role(Role::Button)
            .name("保存")
            .semantic_id("save");
        let element: Element<Msg> = pressable.into();
        let root: Element<Msg> = VStack::<Msg>::new().child(element).into();
        let mut layer = state_layer::InteractionState::new();
        let _ = layer.apply(state_layer::InteractionEvent::SetLoading(true));
        let mut input = SemanticBuildInput::default();
        input
            .pressable_states
            .insert(NodeId::new("window/save"), layer);
        let runtime = build(&root, &input).expect("语义树");
        let node = runtime.node("window/save").expect("按钮").clone();
        assert!(node.states.busy, "状态机 loading → 语义 busy");
        assert!(!node.states.disabled);
    }

    #[test]
    fn relations_resolve_and_diagnose_missing_self_duplicate_type_and_scope() {
        // 目标缺失。
        let missing: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::Button)
                .name("按钮")
                .labelled_by("missing");
            pressable.into()
        };
        let error = build_err(&missing);
        assert!(error.contains("语义关系目标不存在"), "{error}");
        assert!(error.contains("window/missing"), "{error}");
        // 自指。
        let selfish: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::Button)
                .name("按钮")
                .semantic_id("self-id")
                .labelled_by("self-id");
            pressable.into()
        };
        assert!(build_err(&selfish).contains("语义关系不能指向自身"));
        // 重复 id。
        let dup: Element<Msg> = VStack::<Msg>::new()
            .child(button("一", "dup"))
            .child(button("二", "dup"))
            .into();
        let error = build_err(&dup);
        assert!(error.contains("语义节点 id 重复"), "{error}");
        assert!(error.contains("window/dup"), "{error}");
        // 类型规则：labelled_by 必须指向静态文本。
        let other = button("另一个按钮", "other");
        let bad_type: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::Button)
                .name("按钮")
                .labelled_by("other");
            let element: Element<Msg> = pressable.into();
            VStack::<Msg>::new().child(other).child(element).into()
        };
        let error = build_err(&bad_type);
        assert!(error.contains("语义关系目标类型不符"), "{error}");
        // error_message 要求 invalid。
        let bad_error: Element<Msg> = VStack::<Msg>::new()
            .child(text_body("出错了").semantic_id("err"))
            .child({
                let pressable: Pressable<Msg> = pressable()
                    .role(Role::Button)
                    .name("按钮")
                    .error_message("err");
                let element: Element<Msg> = pressable.into();
                element
            })
            .into();
        assert!(build_err(&bad_error).contains("error_message 要求节点"));
        // 作用域内解析：外层 label 不能被内层按钮引用。
        let outer_label = VStack::<Msg>::new().child(text_body("邮件").semantic_id("label"));
        let inner_button: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::Button)
                .name("按钮")
                .labelled_by("label");
            pressable.into()
        };
        let scope: Element<Msg> = VStack::<Msg>::new().child(inner_button).into();
        let scope = scope.semantic_id("form").semantic_scope();
        let cross: Element<Msg> = VStack::<Msg>::new().child(outer_label).child(scope).into();
        let error = build_err(&cross);
        assert!(error.contains("语义关系目标不存在"), "{error}");
        assert!(
            error.contains("window/form/label"),
            "关系在最近作用域内解析：{error}"
        );
        // controls 必须指向非静态文本节点。
        let bad_controls: Element<Msg> = VStack::<Msg>::new()
            .child(text_body("说明").semantic_id("hint"))
            .child({
                let pressable: Pressable<Msg> =
                    pressable().role(Role::Button).name("按钮").controls("hint");
                let element: Element<Msg> = pressable.into();
                element
            })
            .into();
        assert!(build_err(&bad_controls).contains("语义关系目标类型不符"));
    }

    #[test]
    fn focus_modal_inert_are_applied_and_action_dispatch_rejects_unreachable() {
        let outside = button("外部", "outside");
        let inside = button("确认", "inside");
        let dialog: Element<Msg> = FocusScope::new(inside)
            .trap(true)
            .role(Role::Dialog)
            .name("确认框")
            .semantic_id("dialog")
            .into();
        let dialog = dialog.semantic_scope();
        let root: Element<Msg> = VStack::<Msg>::new().child(outside).child(dialog).into();
        let mut input = SemanticBuildInput::default();
        input.focus = SemanticFocusState {
            focused: Some(NodeId::new("window/dialog/inside")),
            modal: Some(NodeId::new("window/dialog")),
            inert: vec![NodeId::new("window/outside")],
        };
        let runtime = build(&root, &input).expect("语义树");
        let snapshot = runtime.snapshot();
        assert_eq!(snapshot.focus(), Some(&NodeId::new("window/dialog/inside")));
        assert_eq!(snapshot.modal(), Some(&NodeId::new("window/dialog")));
        assert!(
            runtime
                .node("window/dialog/inside")
                .expect("inside")
                .states
                .focused
        );
        assert!(!runtime.node("window/outside").expect("outside").accessible);
        assert!(
            runtime
                .node("window/dialog/inside")
                .expect("inside")
                .accessible
        );
        assert!(runtime.node("window/dialog").expect("dialog").states.modal);

        let mut sink = FakeSink::default();
        let outcome = runtime.dispatch_action(
            &ActionRequest::new("window/dialog/inside", Action::Invoke),
            &mut sink,
        );
        assert_eq!(outcome, ActionOutcome::Handled);
        assert_eq!(
            sink.commands,
            vec![SemanticCommand::Activate {
                node: NodeId::new("window/dialog/inside")
            }]
        );
        assert_eq!(
            runtime.dispatch_action(
                &ActionRequest::new("window/dialog/inside", Action::Focus),
                &mut sink
            ),
            ActionOutcome::Handled
        );
        assert_eq!(
            sink.commands.last(),
            Some(&SemanticCommand::Focus {
                node: NodeId::new("window/dialog/inside")
            })
        );
        assert_eq!(
            runtime.dispatch_action(
                &ActionRequest::new("window/dialog", Action::Dismiss),
                &mut sink
            ),
            ActionOutcome::Handled
        );
        assert_eq!(
            sink.commands.last(),
            Some(&SemanticCommand::Dismiss {
                node: NodeId::new("window/dialog")
            })
        );
        // inert/不可达：语义层拒绝，不到 sink。
        let before = sink.commands.len();
        assert_eq!(
            runtime.dispatch_action(
                &ActionRequest::new("window/outside", Action::Invoke),
                &mut sink
            ),
            ActionOutcome::Rejected
        );
        assert_eq!(sink.commands.len(), before);
        // 未知目标、未声明动作、值不合法都拒绝。
        assert_eq!(
            runtime.dispatch_action(
                &ActionRequest::new("window/nope", Action::Invoke),
                &mut sink
            ),
            ActionOutcome::Rejected
        );
        assert_eq!(
            runtime.dispatch_action(
                &ActionRequest::new("window/dialog", Action::Invoke),
                &mut sink
            ),
            ActionOutcome::Rejected
        );
        // sink 拒绝时原样返回。
        let mut rejecting = FakeSink {
            commands: Vec::new(),
            outcome: Some(ActionOutcome::Rejected),
        };
        assert_eq!(
            runtime.dispatch_action(
                &ActionRequest::new("window/dialog/inside", Action::Invoke),
                &mut rejecting
            ),
            ActionOutcome::Rejected
        );
        assert_eq!(rejecting.commands.len(), 1);
    }

    #[test]
    fn resolve_focus_state_maps_focus_snapshot_ids() {
        let mut focus = FocusModel::new();
        focus.register_target(
            FocusTarget::new("inside")
                .scope("dialog")
                .role(FocusRole::Button),
        );
        focus.register_target(FocusTarget::new("outside").role(FocusRole::Button));
        focus
            .focus(&FocusId::new("outside"), FocusCause::Keyboard)
            .expect("聚焦 outside");
        focus
            .open_scope(
                ModelFocusScope::new("dialog")
                    .trap(true)
                    .opener("outside")
                    .initial("inside"),
            )
            .expect("打开模态");
        let snapshot = focus.snapshot();
        let state = resolve_focus_state(
            &snapshot,
            |id| match id.as_str() {
                "inside" => Some(NodeId::new("window/dialog/inside")),
                "outside" => Some(NodeId::new("window/outside")),
                _ => None,
            },
            |scope| (scope.as_str() == "dialog").then(|| NodeId::new("window/dialog")),
        );
        assert_eq!(state.focused, Some(NodeId::new("window/dialog/inside")));
        assert_eq!(state.modal, Some(NodeId::new("window/dialog")));
        assert_eq!(state.inert, vec![NodeId::new("window/outside")]);
        // 映射不到的焦点身份被忽略。
        let ignored = resolve_focus_state(&snapshot, |_| None, |_| None);
        assert_eq!(ignored, SemanticFocusState::default());
        let _ = ScopeId::new("dialog");
    }

    #[test]
    fn focus_and_inert_mapping_errors_are_readable() {
        let root = button("按钮", "save");
        let mut input = SemanticBuildInput::default();
        input.focus.focused = Some(NodeId::new("window/missing"));
        let error = build(&root, &input)
            .expect_err("焦点目标缺失")
            .message()
            .to_owned();
        assert!(error.contains("焦点语义映射错误"), "{error}");
        // 没有 Focus 动作的节点不能承载焦点（focusable(false) 的按钮只有 Invoke）。
        let no_focus: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::Button)
                .name("无焦点")
                .focusable(false)
                .semantic_id("nofocus");
            pressable.into()
        };
        let mut input = SemanticBuildInput::default();
        input.focus.focused = Some(NodeId::new("window/nofocus"));
        let error = build(&no_focus, &input)
            .expect_err("非焦点角色")
            .message()
            .to_owned();
        assert!(error.contains("语义树构建失败"), "{error}");
        assert!(error.contains("没有声明 focus 动作"), "{error}");
        // inert 缺失。
        let root = button("按钮", "save");
        let mut input = SemanticBuildInput::default();
        input.focus.inert = vec![NodeId::new("window/none")];
        let error = build(&root, &input)
            .expect_err("inert 缺失")
            .message()
            .to_owned();
        assert!(error.contains("inert 语义映射错误"), "{error}");
        // 模态目标不是 Dialog。
        let root = button("按钮", "save");
        let mut input = SemanticBuildInput::default();
        input.focus.modal = Some(NodeId::new("window/save"));
        let error = build(&root, &input)
            .expect_err("模态角色错误")
            .message()
            .to_owned();
        assert!(error.contains("不是 dialog"), "{error}");
    }

    #[test]
    fn geometry_extras_collection_range_level_and_hidden() {
        let item0: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::ListItem)
                .name("条目一")
                .selected(true)
                .semantic_id("item-0");
            pressable.into()
        };
        let item1: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::ListItem)
                .name("条目二")
                .semantic_id("item-1");
            pressable.into()
        };
        let list: Element<Msg> = FocusScope::new(VStack::<Msg>::new().child(item0).child(item1))
            .role(Role::ListBox)
            .name("条目列表")
            .semantic_id("list")
            .into();
        let list = list.semantic_scope();
        let heading: Element<Msg> = Text::heading("标题").into();
        let heading = heading.semantic_id("title");
        let hidden_hint = text_body("隐藏说明").semantic_id("hidden-hint");
        let volume: Element<Msg> = FocusScope::new(Box::new())
            .role(Role::Slider)
            .name("音量")
            .semantic_id("volume")
            .into();
        let root: Element<Msg> = VStack::<Msg>::new()
            .child(heading)
            .child(list)
            .child(hidden_hint)
            .child(volume)
            .into();
        let mut input = SemanticBuildInput::default();
        input.extras.insert(
            NodeId::new("window/list"),
            SemanticNodeExtras {
                help: Some("可用方向键".to_owned()),
                collection: Some(Collection::container(120)),
                ..SemanticNodeExtras::default()
            },
        );
        input.extras.insert(
            NodeId::new("window/list/item-0"),
            SemanticNodeExtras {
                collection: Some(Collection::item(120, 0)),
                ..SemanticNodeExtras::default()
            },
        );
        input.extras.insert(
            NodeId::new("window/list/item-1"),
            SemanticNodeExtras {
                collection: Some(Collection::item(120, 5)),
                ..SemanticNodeExtras::default()
            },
        );
        input.extras.insert(
            NodeId::new("window/title"),
            SemanticNodeExtras {
                level: Some(2),
                ..SemanticNodeExtras::default()
            },
        );
        input.extras.insert(
            NodeId::new("window/volume"),
            SemanticNodeExtras {
                range: Some(RangeValue::new(40.0, 0.0, 100.0).step(5.0)),
                ..SemanticNodeExtras::default()
            },
        );
        input
            .bounds
            .insert("window/list", PixelBounds::new(10.0, 20.0, 300.0, 400.0));
        input.bounds.insert(
            "window/list/item-0",
            PixelBounds::new(10.0, 20.0, 300.0, 48.0),
        );
        input.hidden.insert(NodeId::new("window/hidden-hint"));
        let runtime = build(&root, &input).expect("语义树");
        let snapshot = runtime.snapshot();
        assert!(
            snapshot.node("window/hidden-hint").is_none(),
            " hidden 节点不进入语义树"
        );
        let list = snapshot.node("window/list").expect("列表");
        assert_eq!(list.collection, Some(Collection::container(120)));
        assert_eq!(list.help.as_deref(), Some("可用方向键"));
        assert_eq!(
            list.bounds,
            Some(PixelBounds::new(10.0, 20.0, 300.0, 400.0))
        );
        assert_eq!(list.role, Role::ListBox);
        assert_eq!(list.actions, vec![Action::Focus, Action::Dismiss]);
        let item0 = snapshot.node("window/list/item-0").expect("item0");
        assert_eq!(item0.collection, Some(Collection::item(120, 0)));
        assert_eq!(item0.states.selected, Some(true));
        assert_eq!(
            item0.actions,
            vec![Action::Invoke, Action::Select, Action::Focus]
        );
        assert_eq!(
            item0.bounds,
            Some(PixelBounds::new(10.0, 20.0, 300.0, 48.0))
        );
        let item1 = snapshot.node("window/list/item-1").expect("item1");
        assert_eq!(item1.collection, Some(Collection::item(120, 5)));
        let title = snapshot.node("window/title").expect("标题");
        assert_eq!(title.level, Some(2));
        let volume = snapshot.node("window/volume").expect("滑块");
        assert_eq!(
            volume.range,
            Some(RangeValue::new(40.0, 0.0, 100.0).step(5.0))
        );
    }

    #[test]
    fn hidden_scope_and_root_and_deterministic_reruns() {
        let inner = button("内部", "inner");
        let scope: Element<Msg> = VStack::<Msg>::new().child(inner).into();
        let scope = scope.semantic_id("form").semantic_scope();
        let root: Element<Msg> = VStack::<Msg>::new()
            .child(text_body("外部").semantic_id("outer"))
            .child(scope)
            .into();
        let mut input = SemanticBuildInput::default();
        input.root_name = Some("窗口".to_owned());
        input.hidden.insert(NodeId::new("window/form"));
        let runtime = build(&root, &input).expect("语义树");
        assert_eq!(ids(&runtime), vec!["window", "window/outer"]);
        // 根隐藏 → 空语义树。
        let mut hidden_root = SemanticBuildInput::default();
        hidden_root.hidden.insert(NodeId::new(ROOT_ID));
        let empty = build(&root, &hidden_root).expect("空树合法");
        let snapshot = empty.snapshot();
        assert!(snapshot.nodes().is_empty());
        assert_eq!(snapshot.root(), None);
        assert_eq!(snapshot.focus(), None);
        // 确定性复跑：快照与固定字段 JSON 完全一致。
        let runtime = build(
            &root,
            &SemanticBuildInput {
                root_name: Some("窗口".to_owned()),
                ..SemanticBuildInput::default()
            },
        )
        .expect("语义树");
        let first = runtime.snapshot();
        let second = build(
            &root,
            &SemanticBuildInput {
                root_name: Some("窗口".to_owned()),
                ..SemanticBuildInput::default()
            },
        )
        .expect("语义树")
        .snapshot();
        assert_eq!(first, second);
        assert_eq!(first.to_json_string(), second.to_json_string());
        assert_eq!(
            first.to_json_string(),
            r#"{
  "schema": "gelv-ui.semantics.v1",
  "root": "window",
  "focus": null,
  "modal": null,
  "nodes": [
    {
      "id": "window",
      "role": "window",
      "parent": null,
      "name": "窗口",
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
      "children": ["window/outer", "window/form"],
      "accessible": true
    },
    {
      "id": "window/outer",
      "role": "text",
      "parent": "window",
      "name": "外部",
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
      "children": [],
      "accessible": true
    },
    {
      "id": "window/form",
      "role": "group",
      "parent": "window",
      "name": null,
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
      "children": ["window/form/inner"],
      "accessible": true
    },
    {
      "id": "window/form/inner",
      "role": "button",
      "parent": "window/form",
      "name": "内部",
      "description": null,
      "help": null,
      "value": null,
      "states": {"focused": false, "disabled": false, "selected": null, "checked": null, "pressed": null, "expanded": null, "required": false, "invalid": false, "modal": false, "read_only": false, "busy": false, "multiselectable": false, "live": "off"},
      "actions": ["invoke", "focus"],
      "bounds": null,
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
}"#,
        );
    }


mod tests_part_2;
