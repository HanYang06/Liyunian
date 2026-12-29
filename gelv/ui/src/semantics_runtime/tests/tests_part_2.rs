#[allow(clippy::wildcard_imports)]
use super::*;

    #[test]
    fn action_handler_maps_all_actions_and_checks_permissions() {
        // 用公共语义 API 构造含文本输入/滑块的快照（当前原语层还没有它们，验证命令映射与复核逻辑）。
        let snapshot = TreeBuilder::new()
            .add(Node::new("window", Role::Window).name("窗口"))
            .add(
                Node::new("window/ti", Role::TextInput)
                    .parent("window")
                    .name("名称")
                    .action(Action::SetValue)
                    .action(Action::Focus),
            )
            .add(
                Node::new("window/sl", Role::Slider)
                    .parent("window")
                    .name("音量")
                    .action(Action::SetValue)
                    .action(Action::Increment)
                    .action(Action::Decrement)
                    .action(Action::Focus),
            )
            .build()
            .expect("语义树")
            .snapshot();
        let nodes: BTreeMap<NodeId, crate::semantics::NodeSnapshot> = snapshot
            .nodes()
            .iter()
            .map(|node| (node.id.clone(), node.clone()))
            .collect();
        let mut sink = FakeSink::default();
        {
            let mut dispatcher = SemanticDispatcher {
                nodes: &nodes,
                sink: &mut sink,
            };
            let request = ActionRequest::new("window/ti", Action::SetValue)
                .with_value(ActionValue::Text("新值".to_owned()));
            assert_eq!(dispatcher.perform(&request), ActionOutcome::Handled);
            let request = ActionRequest::new("window/sl", Action::SetValue)
                .with_value(ActionValue::Number(12.0));
            assert_eq!(dispatcher.perform(&request), ActionOutcome::Handled);
            assert_eq!(
                dispatcher.perform(&ActionRequest::new("window/sl", Action::Increment)),
                ActionOutcome::Handled
            );
            assert_eq!(
                dispatcher.perform(&ActionRequest::new("window/sl", Action::Decrement)),
                ActionOutcome::Handled
            );
            assert_eq!(
                dispatcher.perform(&ActionRequest::new("window/sl", Action::Invoke)),
                ActionOutcome::Rejected,
                "未声明动作拒绝"
            );
            assert_eq!(
                dispatcher.perform(&ActionRequest::new("window/nope", Action::Invoke)),
                ActionOutcome::Rejected
            );
        }
        assert_eq!(
            sink.commands,
            vec![
                SemanticCommand::SetValueText {
                    node: NodeId::new("window/ti"),
                    value: "新值".to_owned()
                },
                SemanticCommand::SetValueNumber {
                    node: NodeId::new("window/sl"),
                    value: 12.0
                },
                SemanticCommand::Increment {
                    node: NodeId::new("window/sl")
                },
                SemanticCommand::Decrement {
                    node: NodeId::new("window/sl")
                },
            ]
        );
        // 闭集动作纯映射。
        for (action, expected) in [
            (
                Action::Invoke,
                SemanticCommand::Activate {
                    node: NodeId::new("n"),
                },
            ),
            (
                Action::Toggle,
                SemanticCommand::Activate {
                    node: NodeId::new("n"),
                },
            ),
            (
                Action::Select,
                SemanticCommand::Activate {
                    node: NodeId::new("n"),
                },
            ),
            (
                Action::Expand,
                SemanticCommand::Activate {
                    node: NodeId::new("n"),
                },
            ),
            (
                Action::Collapse,
                SemanticCommand::Activate {
                    node: NodeId::new("n"),
                },
            ),
            (
                Action::Focus,
                SemanticCommand::Focus {
                    node: NodeId::new("n"),
                },
            ),
            (
                Action::Dismiss,
                SemanticCommand::Dismiss {
                    node: NodeId::new("n"),
                },
            ),
            (
                Action::Increment,
                SemanticCommand::Increment {
                    node: NodeId::new("n"),
                },
            ),
            (
                Action::Decrement,
                SemanticCommand::Decrement {
                    node: NodeId::new("n"),
                },
            ),
        ] {
            assert_eq!(
                semantic_command(&ActionRequest::new("n", action)),
                Some(expected),
                "{action:?}"
            );
        }
        assert_eq!(
            semantic_command(&ActionRequest::new("n", Action::SetValue)),
            None,
            "SetValue 缺值没有命令"
        );
    }

    #[test]
    fn handler_rejects_inaccessible_and_read_only_nodes() {
        let snapshot = TreeBuilder::new()
            .add(Node::new("window", Role::Window).name("窗口"))
            .add(
                Node::new("window/ti", Role::TextInput)
                    .parent("window")
                    .name("名称")
                    .read_only(true)
                    .action(Action::SetValue),
            )
            .add(
                Node::new("window/hidden", Role::Button)
                    .parent("window")
                    .name("隐藏")
                    .action(Action::Invoke),
            )
            .inert("window/hidden")
            .build()
            .expect("语义树")
            .snapshot();
        let nodes: BTreeMap<NodeId, crate::semantics::NodeSnapshot> = snapshot
            .nodes()
            .iter()
            .map(|node| (node.id.clone(), node.clone()))
            .collect();
        let mut sink = FakeSink::default();
        {
            let mut dispatcher = SemanticDispatcher {
                nodes: &nodes,
                sink: &mut sink,
            };
            let request = ActionRequest::new("window/ti", Action::SetValue)
                .with_value(ActionValue::Text("值".to_owned()));
            assert_eq!(
                dispatcher.perform(&request),
                ActionOutcome::Rejected,
                "只读拒绝 SetValue"
            );
            assert_eq!(
                dispatcher.perform(&ActionRequest::new("window/hidden", Action::Invoke)),
                ActionOutcome::Rejected,
                "inert 拒绝"
            );
        }
        assert!(sink.commands.is_empty());
        // 通过运行时的 dispatch_action 同样拒绝（校验在语义树层）。
        let runtime = SemanticsRuntime {
            tree: TreeBuilder::new()
                .add(Node::new("window", Role::Window).name("窗口"))
                .add(
                    Node::new("window/hidden", Role::Button)
                        .parent("window")
                        .name("隐藏")
                        .action(Action::Invoke),
                )
                .inert("window/hidden")
                .build()
                .expect("语义树"),
            nodes,
            origins: BTreeMap::new(),
            node_origins: BTreeMap::new(),
        };
        let mut sink = FakeSink::default();
        assert_eq!(
            runtime.dispatch_action(
                &ActionRequest::new("window/hidden", Action::Invoke),
                &mut sink
            ),
            ActionOutcome::Rejected
        );
        assert!(sink.commands.is_empty());
        assert!(
            runtime
                .dispatch_checked(
                    &ActionRequest::new("window/hidden", Action::Invoke),
                    &mut sink
                )
                .is_err()
        );
    }

    #[test]
    fn duplicate_auto_ids_are_avoided_and_reserved_root_id_is_diagnosed() {
        let root: Element<Msg> = VStack::<Msg>::new()
            .child(button("一", "button-1"))
            .child(button("二", "button-2"))
            .into();
        let runtime = build_ok(&root);
        assert_eq!(
            ids(&runtime),
            vec!["window", "window/button-1", "window/button-2"]
        );
        // 自动 id 遇到显式占用会跳过。
        let first: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::Button)
                .name("一")
                .semantic_id("button-1");
            pressable.into()
        };
        let auto: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable().role(Role::Button).name("二");
            pressable.into()
        };
        let root: Element<Msg> = VStack::<Msg>::new().child(first).child(auto).into();
        let runtime = build_ok(&root);
        assert_eq!(
            ids(&runtime),
            vec!["window", "window/button-1", "window/button-2"]
        );
        // 顶层显式相对 id `window` 落在 `window/window`（作用域前缀避免与根 id 冲突）。
        let named: Element<Msg> = {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::Button)
                .name("根")
                .semantic_id(ROOT_ID);
            pressable.into()
        };
        let runtime = build_ok(&named);
        assert_eq!(ids(&runtime), vec!["window", "window/window"]);
    }

    #[test]
    fn semantic_id_scope_prefix_is_used_for_auto_ids_inside_scope() {
        let a = button("一", "a");
        let scope: Element<Msg> = VStack::<Msg>::new().child(a).into();
        let scope = scope.semantic_id("form").semantic_scope();
        let outside = button("二", "b");
        let root: Element<Msg> = VStack::<Msg>::new().child(scope).child(outside).into();
        let runtime = build_ok(&root);
        assert_eq!(
            ids(&runtime),
            vec!["window", "window/form", "window/form/a", "window/b"],
            "作用域节点后代用作用域 id 前缀，作用域外仍用 window 前缀"
        );
        let _ = SemanticId::from("ok");
    }

    #[test]
    fn origins_map_elements_and_hidden_origins_hide_subtrees_without_prefix_leaks() {
        let root: Element<Msg> = VStack::<Msg>::new()
            .child(button("一", "a"))
            .child(button("二", "b"))
            .into();
        let runtime = build_ok(&root);
        assert!(
            runtime.node_for_origin("/").is_none(),
            "合成 Window 根不属于元素身份路径（根元素自身才占 `/`）"
        );
        assert_eq!(
            runtime.node_for_origin("/0").map(NodeId::as_str),
            Some("window/a")
        );
        assert_eq!(
            runtime.node_for_origin("/1").map(NodeId::as_str),
            Some("window/b")
        );
        assert_eq!(runtime.origin_of(&NodeId::new("window/b")), Some("/1"));
        // 按身份路径隐藏 `/0`（自身与后代）：保留 `/1`。
        let mut input = SemanticBuildInput::default();
        input.hidden_origins.insert("/0".to_owned());
        let hidden = build(&root, &input).expect("按身份隐藏子树");
        assert_eq!(ids(&hidden), vec!["window", "window/b"]);
        assert!(hidden.node_for_origin("/0").is_none());
        // 前缀按路径段边界匹配：`/1` 不隐藏 `/10`。
        let many: Element<Msg> = VStack::<Msg>::new()
            .children((0..11).map(|index| button("项", &format!("b{index}"))))
            .into();
        let mut input = SemanticBuildInput::default();
        input.hidden_origins.insert("/1".to_owned());
        let runtime = build(&many, &input).expect("前缀边界");
        assert!(
            runtime.origins().contains_key("/10"),
            "`/10` 不应被 `/1` 隐藏"
        );
        assert!(!runtime.origins().contains_key("/1"));
    }

    #[test]
    fn split_pane_exposes_separator_between_panes_with_accessible_name() {
        use crate::layout::{SplitDirection, SplitPane, SplitRatio, SplitState};
        let split: Element<Msg> = SplitPane::<Msg>::new(
            SplitDirection::Horizontal,
            SplitState::new(SplitRatio::HALF),
        )
        .divider_name("调整侧栏宽度")
        .first(text_body("左"))
        .second(button("右", "right"))
        .into();
        let runtime = build_ok(&split);
        assert_eq!(
            ids(&runtime),
            vec![
                "window",
                "window/text-1",
                "window/separator-1",
                "window/right"
            ],
            "分隔条节点位于两个窗格之间"
        );
        let snapshot = runtime.snapshot();
        let separator = snapshot.node("window/separator-1").expect("分隔条节点");
        assert_eq!(separator.role, Role::Separator);
        assert_eq!(separator.name.as_deref(), Some("调整侧栏宽度"));
        assert!(
            separator.actions.is_empty(),
            "闭集动作表里 Separator 没有动作"
        );
        assert_eq!(
            separator.parent.as_ref().map(NodeId::as_str),
            Some("window")
        );
        assert_eq!(
            runtime.node_for_origin("/#divider").map(NodeId::as_str),
            Some("window/separator-1")
        );
        assert_eq!(
            runtime.node_for_origin("/0").map(NodeId::as_str),
            Some("window/text-1")
        );
        assert_eq!(
            runtime.node_for_origin("/1").map(NodeId::as_str),
            Some("window/right")
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)] // 同一浮层语义场景内覆盖 Menu/Dialog/Tooltip live/Toast 按钮与隐藏。
    fn overlay_semantics_modal_dialog_menu_tooltip_description_announcements_and_toast_buttons() {
        use crate::overlays::{Modal, Popup, Tooltip};
        let popup_trigger: Element<Msg> = pressable().role(Role::Button).name("打开菜单").into();
        let menu_item: Element<Msg> = pressable().role(Role::MenuItem).name("菜单项").into();
        let menu: Element<Msg> = FocusScope::new(VStack::new().child(menu_item))
            .role(Role::Menu)
            .name("操作菜单")
            .semantic_id("menu")
            .into();
        let popup: Element<Msg> = Popup::<Msg>::new(popup_trigger)
            .open(true)
            .content(menu)
            .into();
        let modal_button: Element<Msg> = pressable().role(Role::Button).name("确认").into();
        let modal: Element<Msg> =
            Modal::<Msg>::new("删除文件？", VStack::new().child(modal_button))
                .description("不可恢复")
                .open(true)
                .into();
        let tooltip_trigger: Element<Msg> = pressable().role(Role::Button).name("帮助").into();
        let tooltip: Element<Msg> = Tooltip::<Msg>::new(tooltip_trigger, "显示帮助").into();
        let root: Element<Msg> = VStack::new()
            .child(popup)
            .child(modal)
            .child(tooltip)
            .into();
        let mut input = SemanticBuildInput::default();
        input.root_name = Some("窗口".to_owned());
        input.announcements = vec![
            SemanticAnnouncement {
                id: 7,
                text: "已保存".to_owned(),
                live: Live::Polite,
            },
            SemanticAnnouncement {
                id: 8,
                text: "删除失败".to_owned(),
                live: Live::Assertive,
            },
            SemanticAnnouncement {
                id: 9,
                text: "   ".to_owned(),
                live: Live::Polite,
            },
            SemanticAnnouncement {
                id: 10,
                text: "静默".to_owned(),
                live: Live::Off,
            },
        ];
        input.toast_buttons = vec![
            SemanticToastButton {
                id: 3,
                action: true,
                name: "撤销".to_owned(),
            },
            SemanticToastButton {
                id: 3,
                action: false,
                name: "关闭通知".to_owned(),
            },
        ];
        let runtime = build(&root, &input).expect("浮层语义树");
        let snapshot = runtime.snapshot();
        // 触发者 origin 用运行时 `/c` 槽位；Popup 内容按元素树子项 `/1`；Modal 内容 `/0`；Tooltip 触发者 `/c`。
        assert_eq!(
            runtime.node_for_origin("/0/c").map(NodeId::as_str),
            Some("window/button-1"),
            "Popup 触发者 origin 使用 /c 槽位"
        );
        assert_eq!(
            runtime.node_for_origin("/0/1").map(NodeId::as_str),
            Some("window/menu")
        );
        assert_eq!(
            runtime.node_for_origin("/0/1/c/0").map(NodeId::as_str),
            Some("window/menu-item-1")
        );
        assert_eq!(
            runtime.node_for_origin("/1").map(NodeId::as_str),
            Some("window/dialog-1")
        );
        assert_eq!(
            runtime.node_for_origin("/1/0/0").map(NodeId::as_str),
            Some("window/button-2")
        );
        assert_eq!(
            runtime.node_for_origin("/2/c").map(NodeId::as_str),
            Some("window/button-3"),
            "Tooltip 触发者 origin 使用 /c 槽位"
        );
        // 浮层触发者语义：expanded 按 Popup 的 open 注入；controls 指向内容语义根（Menu，非静态文本）。
        let popup_trigger = snapshot.node("window/button-1").expect("Popup 触发者");
        assert_eq!(
            popup_trigger.states.expanded,
            Some(true),
            "Popup 打开时触发者 expanded=true"
        );
        assert_eq!(
            popup_trigger.controls,
            vec![NodeId::new("window/menu")],
            "触发者 controls 指向浮层内容语义根 menu"
        );
        let menu = snapshot.node("window/menu").expect("菜单节点");
        assert_eq!(menu.role, Role::Menu);
        assert_eq!(menu.name.as_deref(), Some("操作菜单"));
        assert_eq!(menu.actions, vec![Action::Focus, Action::Dismiss]);
        let item = snapshot.node("window/menu-item-1").expect("菜单项");
        assert_eq!(item.role, Role::MenuItem);
        assert_eq!(item.name.as_deref(), Some("菜单项"));
        assert_eq!(item.actions, vec![Action::Invoke, Action::Focus]);
        let dialog = snapshot.node("window/dialog-1").expect("Dialog 节点");
        assert_eq!(dialog.role, Role::Dialog);
        assert_eq!(dialog.name.as_deref(), Some("删除文件？"));
        assert_eq!(dialog.description.as_deref(), Some("不可恢复"));
        assert!(dialog.states.modal);
        assert_eq!(dialog.actions, vec![Action::Dismiss]);
        assert_eq!(
            snapshot.modal().map(NodeId::as_str),
            Some("window/dialog-1")
        );
        let help = snapshot.node("window/button-3").expect("Tooltip 触发者");
        assert_eq!(help.name.as_deref(), Some("帮助"));
        assert_eq!(help.description.as_deref(), Some("显示帮助"));
        assert!(
            !snapshot
                .nodes()
                .iter()
                .any(|node| node.name.as_deref() == Some("显示帮助")),
            "Tooltip 文本只作 description，不建节点/不进焦点顺序"
        );
        let polite = snapshot
            .node("window/live-announcement-7")
            .expect("Polite 公告");
        assert_eq!(polite.role, Role::Text);
        assert_eq!(polite.name.as_deref(), Some("已保存"));
        assert_eq!(polite.states.live, Live::Polite);
        let assertive = snapshot
            .node("window/live-announcement-8")
            .expect("Assertive 公告");
        assert_eq!(assertive.states.live, Live::Assertive);
        assert!(snapshot.node("window/live-announcement-9").is_none());
        assert!(snapshot.node("window/live-announcement-10").is_none());
        let undo = snapshot
            .node("window/toast-action-3")
            .expect("Toast 动作按钮");
        assert_eq!(undo.role, Role::Button);
        assert_eq!(undo.name.as_deref(), Some("撤销"));
        assert_eq!(undo.actions, vec![Action::Invoke, Action::Focus]);
        let close = snapshot
            .node("window/toast-close-3")
            .expect("Toast 关闭按钮");
        assert_eq!(close.name.as_deref(), Some("关闭通知"));
        // hidden_origins 隐藏 Modal 整棵子树（Dialog 与内容都不进入语义树），Popup 触发者仍保留。
        let mut hidden = SemanticBuildInput {
            root_name: Some("窗口".to_owned()),
            ..SemanticBuildInput::default()
        };
        hidden.hidden_origins.insert("/1".to_owned());
        let runtime = build(&root, &hidden).expect("隐藏 Modal 子树");
        assert!(runtime.snapshot().node("window/dialog-1").is_none());
        assert!(
            !runtime
                .snapshot()
                .nodes()
                .iter()
                .any(|node| node.name.as_deref() == Some("确认")),
            "隐藏 Modal 后内容按钮不进入语义树"
        );
        assert!(runtime.snapshot().node("window/button-1").is_some());
    }

    #[test]
    fn popup_trigger_expanded_and_controls_follow_open_state_and_content_root() {
        use crate::overlays::Popup;
        let trigger: Element<Msg> = pressable().role(Role::Button).name("打开").into();
        let menu: Element<Msg> = FocusScope::new(VStack::new().child(text_body("项")))
            .role(Role::Menu)
            .name("菜单")
            .semantic_id("menu")
            .into();
        let popup: Element<Msg> = Popup::<Msg>::new(trigger).open(false).content(menu).into();
        // 关闭且内容被运行时隐藏（hidden_origins 隐藏 Popup 内容子树 `/1`；根即 Popup 时触发者 `/c`、内容 `/1`）：
        // expanded=false，controls 不指向不存在的节点（关系保持有效）。
        let mut input = SemanticBuildInput::default();
        input.root_name = Some("窗口".to_owned());
        input.hidden_origins.insert("/1".to_owned());
        let runtime = build(&popup, &input).expect("关闭 Popup 语义树");
        let snapshot = runtime.snapshot();
        let trigger_node = snapshot
            .nodes()
            .iter()
            .find(|node| node.name.as_deref() == Some("打开"))
            .expect("触发者节点");
        assert_eq!(trigger_node.states.expanded, Some(false));
        assert!(
            trigger_node.controls.is_empty(),
            "内容隐藏时 controls 省略（目标不存在会让关系诊断失败）"
        );
        assert!(
            snapshot.node("window/menu").is_none(),
            "关闭 Popup 内容隐藏"
        );
        // 打开（不隐藏内容）：expanded=true，controls 指向内容根 Menu。
        let open_input = SemanticBuildInput {
            root_name: Some("窗口".to_owned()),
            ..SemanticBuildInput::default()
        };
        let open_popup: Element<Msg> =
            Popup::<Msg>::new(pressable().role(Role::Button).name("打开"))
                .open(true)
                .content(
                    FocusScope::new(VStack::new().child(text_body("项")))
                        .role(Role::Menu)
                        .name("菜单")
                        .semantic_id("menu"),
                )
                .into();
        let runtime = build(&open_popup, &open_input).expect("打开 Popup 语义树");
        let snapshot = runtime.snapshot();
        let trigger_node = snapshot
            .nodes()
            .iter()
            .find(|node| node.name.as_deref() == Some("打开"))
            .expect("触发者节点");
        assert_eq!(trigger_node.states.expanded, Some(true));
        assert_eq!(trigger_node.controls, vec![NodeId::new("window/menu")]);
        // 内容根只有静态文本（如 Popover 简单说明）：expanded 仍注入，controls 省略（静态文本不能作 controls 目标）。
        let text_popup: Element<Msg> =
            Popup::<Msg>::new(pressable().role(Role::Button).name("说明"))
                .open(true)
                .content(text_body("按发件人筛选"))
                .into();
        let runtime = build(&text_popup, &open_input).expect("Popover 文本内容语义树");
        let snapshot = runtime.snapshot();
        let trigger_node = snapshot
            .nodes()
            .iter()
            .find(|node| node.name.as_deref() == Some("说明"))
            .expect("触发者节点");
        assert_eq!(trigger_node.states.expanded, Some(true));
        assert!(
            trigger_node.controls.is_empty(),
            "静态文本内容不作 controls 目标（关系类型规则）"
        );
    }

    #[test]
    fn component_attrs_supply_collection_range_and_popup_trigger_expanded_controls() {
        // 1) 进度/不确定进度：FocusScope::range 写入语义 range（value=None 表示不确定态）。
        let progress: Element<Msg> = FocusScope::new(Box::new())
            .role(Role::Progress)
            .name("上传进度")
            .range(RangeValue::new(0.5, 0.0, 1.0))
            .into();
        let spinner: Element<Msg> = FocusScope::new(Box::new())
            .role(Role::Progress)
            .name("加载中")
            .range(RangeValue::indeterminate(0.0, 1.0))
            .into();
        // 2) 集合位置：单选组的容器与项（setsize + 0 起索引）。
        let option = |label: &str, index: usize| -> Element<Msg> {
            let pressable: Pressable<Msg> = pressable()
                .role(Role::RadioButton)
                .name(label)
                .checked(ToggleState::Off)
                .collection(Collection::item(3, index));
            pressable.into()
        };
        let group: Element<Msg> = FocusScope::new(
            VStack::<Msg>::new()
                .child(option("甲", 0))
                .child(option("乙", 1))
                .child(option("丙", 2)),
        )
        .role(Role::RadioGroup)
        .name("选项")
        .collection(Collection::container(3))
        .into();
        let root: Element<Msg> = VStack::<Msg>::new()
            .child(progress)
            .child(spinner)
            .child(group)
            .into();
        let runtime = build_ok(&root);
        let snapshot = runtime.snapshot();
        let progress = snapshot.node("window/progress-1").expect("Progress 节点");
        assert_eq!(progress.role, Role::Progress);
        assert_eq!(progress.name.as_deref(), Some("上传进度"));
        assert_eq!(progress.range, Some(RangeValue::new(0.5, 0.0, 1.0)));
        assert!(progress.actions.is_empty(), "Progress 无闭集动作");
        let spinner = snapshot.node("window/progress-2").expect("Spinner 节点");
        assert_eq!(spinner.name.as_deref(), Some("加载中"));
        assert_eq!(
            spinner.range,
            Some(RangeValue::indeterminate(0.0, 1.0)),
            "不定进度 value=None 表达不确定态"
        );
        let group = snapshot.node("window/radio-group-1").expect("单选组");
        assert_eq!(group.role, Role::RadioGroup);
        assert_eq!(group.name.as_deref(), Some("选项"));
        assert_eq!(group.collection, Some(Collection::container(3)));
        let first = snapshot.node("window/radio-button-1").expect("第一个选项");
        assert_eq!(first.role, Role::RadioButton);
        assert_eq!(first.name.as_deref(), Some("甲"));
        assert_eq!(first.collection, Some(Collection::item(3, 0)));
        assert_eq!(first.states.checked, Some(ToggleState::Off));
        assert_eq!(first.actions, vec![Action::Select, Action::Focus]);
        let third = snapshot.node("window/radio-button-3").expect("第三个选项");
        assert_eq!(third.collection, Some(Collection::item(3, 2)));
        // 3) 运行时 extras 的描述覆盖（失败图像「无法加载图片」路径）。
        let mut input = SemanticBuildInput::default();
        input.extras.insert(
            NodeId::new("window/progress-1"),
            SemanticNodeExtras {
                description: Some("无法加载图片".to_owned()),
                ..SemanticNodeExtras::default()
            },
        );
        let overridden = build(&root, &input).expect("extras 描述覆盖");
        assert_eq!(
            overridden
                .snapshot()
                .node("window/progress-1")
                .expect("Progress")
                .description
                .as_deref(),
            Some("无法加载图片")
        );
        // 4) Popup 触发者自动得到展开状态与 controls 关系（内容可见时），内容隐藏时只保留折叠态。
        let trigger: Pressable<Msg> = pressable()
            .role(Role::Button)
            .name("打开菜单")
            .semantic_id("trigger");
        // 选项语义（Select 展开内容同型）：selected/disabled/集合位置与动作。
        let list_option =
            |label: &str, selected: bool, disabled: bool, index: usize| -> Element<Msg> {
                let option: Pressable<Msg> = pressable()
                    .role(Role::ListBoxOption)
                    .name(label)
                    .selected(selected)
                    .disabled(disabled)
                    .collection(Collection::item(3, index));
                option.into()
            };
        let content: Element<Msg> = FocusScope::new(
            VStack::<Msg>::new()
                .child(list_option("甲", true, false, 0))
                .child(list_option("乙", false, true, 1))
                .child(list_option("丙", false, false, 2)),
        )
        .role(Role::ListBox)
        .name("选项列表")
        .collection(Collection::container(3))
        .semantic_id("listbox")
        .into();
        let popup: Element<Msg> = crate::overlays::Popup::new(trigger)
            .open(true)
            .content(content)
            .into();
        let root: Element<Msg> = VStack::<Msg>::new().child(popup).into();
        let open = build_ok(&root);
        let snapshot = open.snapshot();
        let trigger = snapshot.node("window/trigger").expect("触发者");
        assert_eq!(
            trigger.states.expanded,
            Some(true),
            "展开时触发者 expanded=true"
        );
        assert_eq!(
            trigger.controls,
            vec![NodeId::new("window/listbox")],
            "展开时触发者 controls 指向内容根"
        );
        let listbox = snapshot.node("window/listbox").expect("内容 ListBox");
        assert_eq!(listbox.role, Role::ListBox);
        assert_eq!(listbox.collection, Some(Collection::container(3)));
        let option = |name: &str| {
            snapshot
                .nodes()
                .iter()
                .find(|node| node.role == Role::ListBoxOption && node.name.as_deref() == Some(name))
                .unwrap_or_else(|| panic!("缺少选项 {name}"))
        };
        let first = option("甲");
        assert_eq!(first.states.selected, Some(true), "选中项 selected=true");
        assert!(!first.states.disabled);
        assert_eq!(first.collection, Some(Collection::item(3, 0)));
        assert_eq!(first.actions, vec![Action::Select, Action::Focus]);
        let disabled = option("乙");
        assert!(disabled.states.disabled, "禁用项 disabled=true");
        assert_eq!(disabled.states.selected, Some(false));
        assert_eq!(disabled.collection, Some(Collection::item(3, 1)));
        assert_eq!(option("丙").collection, Some(Collection::item(3, 2)));
        let mut closed = SemanticBuildInput::default();
        closed.hidden_origins.insert("/0/1".to_owned());
        let closed = build(&root, &closed).expect("关闭状态语义树");
        let snapshot = closed.snapshot();
        let trigger = snapshot.node("window/trigger").expect("触发者");
        assert_eq!(
            trigger.states.expanded,
            Some(false),
            "关闭时触发者 expanded=false"
        );
        assert!(trigger.controls.is_empty(), "关闭时不建悬空 controls 关系");
        assert!(snapshot.node("window/listbox").is_none());
    }
