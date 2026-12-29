    #![allow(clippy::assert_is_empty, clippy::float_cmp, clippy::type_complexity)]

    use std::cell::Cell;
    use std::rc::Rc;

#[allow(clippy::wildcard_imports)]
    use super::*;
    use crate::box_model::Box;
    use crate::focus::{
        ActivationKey, FocusCause, FocusId, FocusModel, FocusReason, FocusTarget, Key, KeyCommand,
        KeyDispatcher, KeyEnvironment, KeyEvent, RovingActivation, RovingAxis,
    };
    use crate::semantics::SemanticId;
    use crate::tokens;
    use crate::typography::Text;

    /// 把 `Pressable` 元素向下转型为私有节点（测试用）。
    fn pressable<M: Clone + 'static>(element: &Element<M>) -> &PressableNode<M> {
        element
            .node()
            .as_any()
            .downcast_ref::<PressableNode<M>>()
            .expect("应为 Pressable 节点")
    }

    /// 把 `FocusScope` 元素向下转型为私有节点（测试用）。
    fn scope_node<M: Clone + 'static>(element: &Element<M>) -> &FocusScopeNode<M> {
        element
            .node()
            .as_any()
            .downcast_ref::<FocusScopeNode<M>>()
            .expect("应为 FocusScope 节点")
    }

    #[test]
    fn interaction_state_default_is_resting_and_getters_match_fields() {
        let resting = InteractionState::default();
        assert!(!resting.hovered());
        assert!(!resting.pressed());
        assert!(!resting.focus_visible());
        assert!(!resting.disabled());
        assert!(!resting.loading());
        assert!(!resting.selected());
        assert!(!resting.invalid());
        assert_eq!(resting.checked(), ToggleState::Off);
        assert!(!resting.expanded());
        let active = InteractionState {
            hovered: true,
            pressed: true,
            focus_visible: true,
            disabled: true,
            loading: true,
            selected: true,
            invalid: true,
            checked: ToggleState::Mixed,
            expanded: true,
        };
        assert!(active.hovered() && active.pressed() && active.focus_visible());
        assert!(active.disabled() && active.loading() && active.selected() && active.invalid());
        assert_eq!(active.checked(), ToggleState::Mixed);
        assert!(active.expanded());
        assert_ne!(resting, active);
        assert_eq!(
            resting,
            InteractionState {
                checked: ToggleState::Off,
                ..resting
            }
        );
    }

    #[test]
    fn semantic_id_validates_and_formats() {
        let id = SemanticId::new("field-1").expect("合法相对 id");
        assert_eq!(id.as_str(), "field-1");
        assert_eq!(id.to_string(), "field-1");
        assert_eq!(SemanticId::from("field-1"), id);
        assert_eq!(SemanticId::from(String::from("field-1")), id);
        assert_eq!(SemanticId::from(&id), id);
        assert_eq!(id.as_ref(), "field-1");
        for (raw, expected) in [
            ("", "语义 id 不能为空或仅空白"),
            ("   ", "语义 id 不能为空或仅空白"),
            ("a/b", "语义 id `a/b` 是相对标识，不得包含 '/'"),
            ("a b", "语义 id `a b` 不得包含空白或控制字符（发现 U+0020）"),
        ] {
            let error = SemanticId::new(raw).expect_err("非法相对 id");
            assert_eq!(error.message(), expected, "{raw:?}");
        }
        let control = SemanticId::new("a\u{7}b").expect_err("控制字符");
        assert!(
            control.message().contains("U+0007"),
            "{}",
            control.message()
        );
        // 校验只拒绝破坏路径/可读性的字符，不强制小写：可读 key 原样保留。
        assert_eq!(
            SemanticId::new("Field_Name")
                .expect("大写可读 key")
                .as_str(),
            "Field_Name"
        );
    }

    #[test]
    #[should_panic(expected = "语义 id `a/b` 是相对标识，不得包含 '/'")]
    fn semantic_id_from_str_panics_with_new_error_text() {
        let _: SemanticId = "a/b".into();
    }

    #[test]
    #[should_panic(expected = "语义 id 不能为空或仅空白")]
    fn semantic_id_from_string_panics_with_new_error_text() {
        let _: SemanticId = String::from("   ").into();
    }

    #[test]
    fn pressable_builder_defaults_and_chain() {
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into()).into();
        let node = pressable(&element);
        assert_eq!(node.role(), None);
        assert_eq!(node.focus_role(), None);
        assert!(node.is_focusable());
        assert!(!node.is_disabled());
        assert!(!node.is_loading());
        assert_eq!(node.focus_radius(), None);
        assert_eq!(node.name(), None);
        assert_eq!(node.description(), None);
        assert_eq!(node.attrs(), &SemanticAttrs::default());
        assert_eq!(element.node().kind(), "pressable");
        assert_eq!(element.node().children().len(), 1);
        assert!(element.validate().is_ok());

        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .role(Role::Button)
            .name("保存")
            .description("保存当前表单")
            .disabled(true)
            .loading(true)
            .selected(true)
            .invalid(true)
            .checked(ToggleState::On)
            .focusable(false)
            .focus_radius(tokens::RADIUS_5)
            .expanded(true)
            .semantic_id("save")
            .labelled_by("save-label")
            .described_by("save-hint")
            .described_by("save-hint")
            .controls("form")
            .error_message("save-error")
            .on_press("press")
            .into();
        let node = pressable(&element);
        assert_eq!(node.role(), Some(Role::Button));
        assert_eq!(node.focus_role(), Some(FocusRole::Button));
        assert_eq!(node.name(), Some("保存"));
        assert_eq!(node.description(), Some("保存当前表单"));
        assert!(node.is_disabled());
        assert!(node.is_loading());
        assert!(!node.is_focusable());
        assert_eq!(node.focus_radius(), Some(tokens::RADIUS_5));
        let attrs = node.attrs();
        assert_eq!(attrs.id.as_ref().map(SemanticId::as_str), Some("save"));
        assert_eq!(
            attrs.labelled_by.as_ref().map(SemanticId::as_str),
            Some("save-label")
        );
        assert_eq!(
            attrs
                .described_by
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["save-hint"]
        );
        assert_eq!(
            attrs
                .controls
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["form"]
        );
        assert_eq!(
            attrs.error_message.as_ref().map(SemanticId::as_str),
            Some("save-error")
        );
        let semantics = node.semantics(&state_layer::InteractionState::new());
        assert_eq!(semantics.name.as_deref(), Some("保存"));
        assert_eq!(semantics.description.as_deref(), Some("保存当前表单"));
        assert!(!semantics.focusable);
        assert_eq!(semantics.attrs, attrs.clone());
    }

    #[test]
    fn content_closure_evaluates_per_state_without_touching_page() {
        let evaluations = Rc::new(Cell::new(0));
        let counter = Rc::clone(&evaluations);
        let element: Element<&'static str> = Pressable::new(move |state| {
            counter.set(counter.get() + 1);
            Element::diagnostic(format!(
                "h={} p={} f={} d={} l={} s={} i={} c={} e={}",
                state.hovered(),
                state.pressed(),
                state.focus_visible(),
                state.disabled(),
                state.loading(),
                state.selected(),
                state.invalid(),
                state.checked().as_str(),
                state.expanded()
            ))
        })
        .into();
        assert_eq!(evaluations.get(), 1, "构建元素时求值一次基线");
        assert_eq!(
            element.validate().expect_err("基线诊断").message(),
            "h=false p=false f=false d=false l=false s=false i=false c=off e=false"
        );
        let node = pressable(&element);
        let hovered = InteractionState {
            hovered: true,
            ..InteractionState::default()
        };
        let evaluated = node.evaluate(&hovered);
        assert_eq!(evaluations.get(), 2, "每次求值恰好调用一次内容闭包");
        assert_eq!(
            evaluated.validate().expect_err("诊断").message(),
            "h=true p=false f=false d=false l=false s=false i=false c=off e=false"
        );
        let pressed = InteractionState {
            pressed: true,
            checked: ToggleState::On,
            expanded: true,
            ..InteractionState::default()
        };
        assert_eq!(
            node.evaluate(&pressed)
                .validate()
                .expect_err("诊断")
                .message(),
            "h=false p=true f=false d=false l=false s=false i=false c=on e=true"
        );
        assert_eq!(evaluations.get(), 3);
    }

    #[test]
    fn activate_emits_on_press_message_and_rejects_disabled_or_loading() {
        let enabled: Element<&'static str> =
            Pressable::new(|_| Box::new().into()).on_press("go").into();
        assert_eq!(
            pressable(&enabled).activate(),
            Activation {
                accepted: true,
                message: Some("go")
            }
        );
        let disabled: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .on_press("go")
            .disabled(true)
            .into();
        assert_eq!(
            pressable(&disabled).activate(),
            Activation {
                accepted: false,
                message: None
            }
        );
        let loading: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .on_press("go")
            .loading(true)
            .into();
        assert_eq!(
            pressable(&loading).activate(),
            Activation {
                accepted: false,
                message: None
            }
        );
    }

    #[test]
    fn on_press_with_runs_once_per_activation_and_is_blocked_when_disabled_or_loading() {
        let calls = Rc::new(Cell::new(0));
        let closure_calls = Rc::clone(&calls);
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .on_press_with(move || {
                closure_calls.set(closure_calls.get() + 1);
                "dynamic"
            })
            .into();
        let node = pressable(&element);
        assert_eq!(calls.get(), 0, "构建不求值激活闭包");
        assert_eq!(
            node.activate(),
            Activation {
                accepted: true,
                message: Some("dynamic")
            }
        );
        assert_eq!(calls.get(), 1, "每次激活同步调用一次");
        assert_eq!(node.activate().message, Some("dynamic"));
        assert_eq!(calls.get(), 2);

        let calls = Rc::new(Cell::new(0));
        let closure_calls = Rc::clone(&calls);
        let blocked: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .on_press_with(move || {
                closure_calls.set(closure_calls.get() + 1);
                "blocked"
            })
            .disabled(true)
            .into();
        assert_eq!(
            pressable(&blocked).activate(),
            Activation {
                accepted: false,
                message: None
            }
        );
        assert_eq!(calls.get(), 0, "disabled 不调用闭包");

        let calls = Rc::new(Cell::new(0));
        let closure_calls = Rc::clone(&calls);
        let blocked: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .on_press_with(move || {
                closure_calls.set(closure_calls.get() + 1);
                "blocked"
            })
            .loading(true)
            .into();
        assert_eq!(
            pressable(&blocked).activate(),
            Activation {
                accepted: false,
                message: None
            }
        );
        assert_eq!(calls.get(), 0, "loading 不调用闭包");
    }

    #[test]
    fn on_press_and_on_press_with_share_one_slot_and_last_writer_wins() {
        let calls = Rc::new(Cell::new(0));
        let closure_calls = Rc::clone(&calls);
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .on_press("static")
            .on_press_with(move || {
                closure_calls.set(closure_calls.get() + 1);
                "dynamic"
            })
            .into();
        assert_eq!(pressable(&element).activate().message, Some("dynamic"));
        assert_eq!(calls.get(), 1);

        let calls = Rc::new(Cell::new(0));
        let closure_calls = Rc::clone(&calls);
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .on_press_with(move || {
                closure_calls.set(closure_calls.get() + 1);
                "dynamic"
            })
            .on_press("static")
            .into();
        assert_eq!(pressable(&element).activate().message, Some("static"));
        assert_eq!(calls.get(), 0, "被 on_press 替换后不再调用闭包");
    }

    #[test]
    fn activation_without_callback_is_accepted_without_message() {
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into()).into();
        assert_eq!(
            pressable(&element).activate(),
            Activation {
                accepted: true,
                message: None
            }
        );
    }

    #[test]
    fn target_state_mixes_state_layer_with_parent_attributes() {
        let mut layer = state_layer::InteractionState::new();
        let _ = layer.apply(state_layer::InteractionEvent::PointerEnter);
        let _ = layer.apply(state_layer::InteractionEvent::PointerPress);
        let _ = layer.apply(state_layer::InteractionEvent::FocusGained(
            state_layer::FocusSource::Keyboard,
        ));
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .loading(true)
            .selected(true)
            .invalid(true)
            .checked(ToggleState::On)
            .expanded(true)
            .into();
        let state = pressable(&element).target_state(&layer);
        assert!(state.hovered() && state.pressed() && state.focus_visible());
        assert!(!state.disabled(), "状态机与父层都未禁用");
        assert!(state.loading(), "父层 loading 并入快照");
        assert!(state.selected() && state.invalid());
        assert_eq!(state.checked(), ToggleState::On);
        assert!(state.expanded());

        let weights = state_weights(&state);
        assert_eq!(weights.hover, 1.0);
        assert_eq!(weights.pressed, 1.0);
        assert_eq!(weights.selected, 1.0);
        assert_eq!(weights.disabled, 0.0);
        assert_eq!(weights.focus_visible, 1.0);
        let idle = state_weights(&InteractionState::default());
        assert_eq!(idle, state_layer::StateWeights::default());

        let disabled_element: Element<&'static str> =
            Pressable::new(|_| Box::new().into()).disabled(true).into();
        let disabled_state =
            pressable(&disabled_element).target_state(&state_layer::InteractionState::new());
        assert!(disabled_state.disabled(), "父层 disabled 并入快照");
        assert_eq!(state_weights(&disabled_state).disabled, 1.0);
        // 状态机的选中/禁用/加载/失败属性同样进入公共快照。
        let mut layer = state_layer::InteractionState::new();
        let _ = layer.apply(state_layer::InteractionEvent::SetSelected(true));
        let _ = layer.apply(state_layer::InteractionEvent::SetLoading(true));
        let _ = layer.apply(state_layer::InteractionEvent::SetInvalid(true));
        let converted = interaction_state_from_layer(&layer, ToggleState::Mixed, true);
        assert!(converted.selected() && converted.loading() && converted.invalid());
        assert_eq!(converted.checked(), ToggleState::Mixed);
        assert!(converted.expanded());
        let _ = layer.apply(state_layer::InteractionEvent::SetDisabled(true));
        let converted = interaction_state_from_layer(&layer, ToggleState::Off, false);
        assert!(converted.disabled());
        assert!(
            converted.selected() && converted.loading() && converted.invalid(),
            "状态机禁用只清悬停/按下/焦点，保留持久属性（选中/加载/失败）"
        );
        assert!(
            !converted.hovered() && !converted.pressed() && !converted.focus_visible(),
            "禁用清掉瞬时表现状态"
        );
    }

    #[test]
    fn evaluate_for_reads_transient_state_and_applies_parent_attributes() {
        let element: Element<&'static str> = Pressable::new(|state| {
            Element::diagnostic(format!(
                "h={} p={} f={} d={} l={}",
                state.hovered(),
                state.pressed(),
                state.focus_visible(),
                state.disabled(),
                state.loading()
            ))
        })
        .loading(true)
        .into();
        let node = pressable(&element);
        let mut layer = state_layer::InteractionState::new();
        let _ = layer.apply(state_layer::InteractionEvent::PointerEnter);
        let rendered = node.evaluate_for(&layer);
        assert_eq!(
            rendered.validate().expect_err("诊断").message(),
            "h=true p=false f=false d=false l=true"
        );
        let _ = layer.apply(state_layer::InteractionEvent::PointerPress);
        let _ = layer.apply(state_layer::InteractionEvent::FocusGained(
            state_layer::FocusSource::Keyboard,
        ));
        let rendered = node.evaluate_for(&layer);
        assert_eq!(
            rendered.validate().expect_err("诊断").message(),
            "h=true p=true f=true d=false l=true"
        );
    }

    #[test]
    fn pressable_validate_inherits_baseline_content_diagnostics() {
        let ok: Element<&'static str> = Pressable::new(|_| Box::new().into()).into();
        assert!(ok.validate().is_ok());
        let broken: Element<&'static str> = Pressable::new(|_| Element::diagnostic("内容诊断"))
            .invalid(true)
            .into();
        assert_eq!(
            broken.validate().expect_err("继承内容诊断").message(),
            "内容诊断"
        );
    }

    /// 默认角色下读取一次语义描述（瞬时状态取新建状态机状态）。
    fn semantics_of(role: Role) -> InteractiveSemantics {
        let element: Element<&'static str> =
            Pressable::new(|_| Box::new().into()).role(role).into();
        pressable(&element).semantics(&state_layer::InteractionState::new())
    }

    #[test]
    fn semantics_roles_drive_actions_and_state_fields() {
        let table: [(
            Role,
            Vec<Action>,
            Option<ToggleState>,
            Option<bool>,
            Option<bool>,
        ); 11] = [
            (
                Role::Button,
                vec![Action::Invoke, Action::Focus],
                None,
                None,
                None,
            ),
            (
                Role::CheckBox,
                vec![Action::Toggle, Action::Focus],
                Some(ToggleState::Off),
                None,
                None,
            ),
            (
                Role::Switch,
                vec![Action::Toggle, Action::Focus],
                Some(ToggleState::Off),
                None,
                None,
            ),
            (
                Role::RadioButton,
                vec![Action::Select, Action::Focus],
                Some(ToggleState::Off),
                None,
                None,
            ),
            (
                Role::Tab,
                vec![Action::Select, Action::Focus],
                None,
                Some(false),
                None,
            ),
            (
                Role::ListItem,
                vec![Action::Invoke, Action::Select, Action::Focus],
                None,
                Some(false),
                None,
            ),
            (
                Role::MenuItem,
                vec![Action::Invoke, Action::Focus],
                None,
                None,
                None,
            ),
            (
                Role::ListBoxOption,
                vec![Action::Select, Action::Focus],
                None,
                Some(false),
                None,
            ),
            (
                Role::ComboBox,
                vec![Action::Expand, Action::Focus],
                None,
                None,
                Some(false),
            ),
            (Role::RadioGroup, vec![Action::Focus], None, None, None),
            (Role::Text, Vec::new(), None, None, None),
        ];
        for (role, actions, checked, selected, expanded) in table {
            let semantics = semantics_of(role);
            assert_eq!(semantics.role, Some(role));
            assert_eq!(semantics.actions, actions, "{role:?} 动作");
            assert_eq!(semantics.states.checked, checked, "{role:?} checked");
            assert_eq!(semantics.states.selected, selected, "{role:?} selected");
            assert_eq!(semantics.states.expanded, expanded, "{role:?} expanded");
            assert!(!semantics.states.disabled);
            assert!(!semantics.states.invalid);
            assert!(!semantics.states.busy);
            assert_eq!(
                semantics.states.pressed, None,
                "{role:?} 不暴露语义 pressed"
            );
            assert!(!semantics.states.modal);
            assert_eq!(semantics.states.live, Live::Off);
            assert!(semantics.focusable);
        }
    }

    #[test]
    fn semantics_attributes_refine_checked_selected_expanded_states_and_actions() {
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .role(Role::Button)
            .checked(ToggleState::On)
            .expanded(true)
            .disabled(true)
            .loading(true)
            .invalid(true)
            .selected(true)
            .into();
        let semantics = pressable(&element).semantics(&state_layer::InteractionState::new());
        assert_eq!(
            semantics.actions,
            vec![Action::Invoke, Action::Toggle, Action::Focus],
            "Button 不允许 Expand/Collapse（Role::allows 过滤）"
        );
        assert!(semantics.states.disabled && semantics.states.invalid && semantics.states.busy);
        assert_eq!(semantics.states.checked, Some(ToggleState::On));
        assert_eq!(semantics.states.expanded, Some(true));
        assert_eq!(semantics.states.selected, None, "Button 不暴露 selected");
        assert_eq!(semantics.states.live, Live::Off);
        // Pressable 自身没有 semantic_live builder：live 由外层 Element 附着，运行时合并 semantic_attrs_of 后写入语义。
        let live_wrapped = element.semantic_live(Live::Assertive);
        assert_eq!(semantic_attrs_of(&live_wrapped).live, Some(Live::Assertive));
        // 未显式设置 checked 的 Button 不暴露 checked；折叠态给 Expand。
        let button: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .role(Role::Button)
            .expanded(false)
            .into();
        let semantics = pressable(&button).semantics(&state_layer::InteractionState::new());
        assert_eq!(semantics.actions, vec![Action::Invoke, Action::Focus]);
        assert_eq!(semantics.states.checked, None);
        assert_eq!(
            semantics.states.expanded,
            Some(false),
            "expanded 状态仍写入语义"
        );
        // CheckBox 的 checked 来自父层属性；RadioButton 的 checked 同理；ListItem/Tab 的 selected 来自父层。
        let check: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .role(Role::CheckBox)
            .checked(ToggleState::Mixed)
            .into();
        let semantics = pressable(&check).semantics(&state_layer::InteractionState::new());
        assert_eq!(semantics.states.checked, Some(ToggleState::Mixed));
        let row: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .role(Role::ListItem)
            .selected(true)
            .into();
        let semantics = pressable(&row).semantics(&state_layer::InteractionState::new());
        assert_eq!(semantics.states.selected, Some(true));
        // ComboBox expanded(true) → Collapse；focusable(false) 去掉 Focus 动作。
        let combo: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .role(Role::ComboBox)
            .expanded(true)
            .focusable(false)
            .into();
        let semantics = pressable(&combo).semantics(&state_layer::InteractionState::new());
        assert_eq!(semantics.actions, vec![Action::Collapse]);
        assert_eq!(semantics.states.expanded, Some(true));
        // 未设角色：不产生语义节点、无动作，但状态仍从父层属性推导。
        let plain: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .disabled(true)
            .checked(ToggleState::On)
            .into();
        let semantics = pressable(&plain).semantics(&state_layer::InteractionState::new());
        assert_eq!(semantics.role, None);
        assert!(semantics.actions.is_empty());
        assert!(semantics.states.disabled);
        assert_eq!(semantics.states.checked, None);
    }

    #[test]
    fn semantics_pressed_state_never_comes_from_transient_pointer_press() {
        let mut layer = state_layer::InteractionState::new();
        let _ = layer.apply(state_layer::InteractionEvent::PointerEnter);
        let _ = layer.apply(state_layer::InteractionEvent::PointerPress);
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .role(Role::Button)
            .into();
        let node = pressable(&element);
        let semantics = node.semantics(&layer);
        assert_eq!(semantics.states.pressed, None, "普通按钮不暴露语义 pressed");
        let state = node.target_state(&layer);
        assert!(state.pressed(), "公共视觉快照仍含 pressed");
        assert_eq!(state_weights(&state).pressed, 1.0);
    }

    #[test]
    fn focus_role_mapping_matches_key_dispatcher_activation_keys() {
        let cases: [(Role, Option<FocusRole>, bool, bool); 12] = [
            (Role::Button, Some(FocusRole::Button), true, true),
            (Role::ComboBox, Some(FocusRole::ComboBox), true, true),
            (Role::CheckBox, Some(FocusRole::CheckBox), false, true),
            (Role::Switch, Some(FocusRole::Switch), false, true),
            (Role::RadioButton, Some(FocusRole::RadioButton), false, true),
            (Role::Tab, Some(FocusRole::Tab), false, false),
            (Role::ListItem, Some(FocusRole::ListItem), true, true),
            (Role::MenuItem, Some(FocusRole::MenuItem), true, true),
            (Role::ListBoxOption, Some(FocusRole::Option), true, true),
            (Role::RadioGroup, None, false, false),
            (Role::Text, None, false, false),
            (Role::Dialog, None, false, false),
        ];
        for (role, expected_focus_role, enter_activates, space_activates) in cases {
            assert_eq!(focus_role_for(role), expected_focus_role, "{role:?} 映射");
            let mut focus = FocusModel::new();
            let target = FocusId::new("target");
            focus.register_target(
                FocusTarget::new("target").role(expected_focus_role.unwrap_or(FocusRole::Other)),
            );
            focus
                .focus(&target, FocusCause::Keyboard)
                .expect("聚焦目标");
            let mut keys = KeyDispatcher::new();
            let env = KeyEnvironment::default();
            let enter = keys.dispatch(&mut focus, KeyEvent::press(Key::Enter), &env);
            if enter_activates {
                assert_eq!(
                    enter.command,
                    Some(KeyCommand::Activate {
                        target: target.clone(),
                        key: ActivationKey::Enter
                    }),
                    "{role:?} 的 Enter 激活"
                );
            } else {
                assert_eq!(enter.command, None, "{role:?} 不绑定 Enter");
            }
            let _ = keys.dispatch(&mut focus, KeyEvent::press(Key::Space), &env);
            let release = keys.dispatch(&mut focus, KeyEvent::release(Key::Space), &env);
            if space_activates {
                assert_eq!(
                    release.command,
                    Some(KeyCommand::Activate {
                        target,
                        key: ActivationKey::Space
                    }),
                    "{role:?} 的 Space 激活"
                );
            } else {
                assert_eq!(release.command, None, "{role:?} 不绑定 Space");
            }
        }
    }

    #[test]
    fn pressable_node_and_focus_scope_report_focus_roles_and_activation_entry() {
        for role in [
            Role::Button,
            Role::CheckBox,
            Role::Switch,
            Role::RadioButton,
            Role::Tab,
            Role::ListItem,
            Role::MenuItem,
            Role::ListBoxOption,
            Role::ComboBox,
        ] {
            let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
                .role(role)
                .on_press("pressed")
                .into();
            let node = pressable(&element);
            assert!(focus_role_for(role).is_some(), "{role:?} 应映射到焦点角色");
            assert_eq!(node.focus_role(), focus_role_for(role));
            // 键盘激活（KeyCommand::Activate）、指针内部释放与语义动作共用 activate()。
            assert_eq!(
                node.activate(),
                Activation {
                    accepted: true,
                    message: Some("pressed")
                },
                "{role:?}"
            );
        }
        // 未设角色：无键盘激活键、无语义节点，但指针/语义激活入口仍接受并给出消息。
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .on_press("clicked")
            .into();
        let node = pressable(&element);
        assert_eq!(node.role(), None);
        assert_eq!(node.focus_role(), None);
        assert_eq!(
            node.activate(),
            Activation {
                accepted: true,
                message: Some("clicked")
            }
        );
    }

    #[test]
    fn focus_scope_builder_defaults_and_node_mount_description() {
        let content: Element<&'static str> = Box::new().into();
        let element: Element<&'static str> = FocusScope::new(content).into();
        let node = scope_node(&element);
        assert_eq!(node.roving(), None);
        assert!(!node.is_trap());
        assert_eq!(node.role(), None);
        assert_eq!(node.name(), None);
        assert_eq!(node.description(), None);
        assert_eq!(node.attrs(), &SemanticAttrs::default());
        assert!(node.content().validate().is_ok());
        assert!(element.validate().is_ok());
        assert_eq!(element.node().kind(), "focus_scope");
        assert_eq!(element.node().children().len(), 1);
        let semantics = node.semantics();
        assert_eq!(semantics.role, None);
        assert!(semantics.actions.is_empty());
        assert!(!semantics.states.modal);
        assert_eq!(semantics.states.live, Live::Off);
        let mounted = node.to_model_scope(ScopeId::new("plain"));
        assert_eq!(mounted, crate::focus::FocusScope::new("plain"));

        let roving = RovingFocus::new(RovingAxis::Vertical, RovingActivation::OnConfirm)
            .wrap(false)
            .home_end(true)
            .typeahead(true);
        let content: Element<&'static str> = Text::body("组内容").into();
        let element: Element<&'static str> = FocusScope::new(content)
            .roving(roving)
            .trap(true)
            .role(Role::Dialog)
            .name("删除确认")
            .description("确认后不可恢复")
            .semantic_id("confirm")
            .labelled_by("confirm-title")
            .described_by("confirm-body")
            .described_by("confirm-body")
            .error_message("confirm-error")
            .into();
        let node = scope_node(&element);
        assert_eq!(node.roving(), Some(roving));
        assert!(node.is_trap());
        assert_eq!(node.role(), Some(Role::Dialog));
        assert_eq!(node.name(), Some("删除确认"));
        assert_eq!(node.description(), Some("确认后不可恢复"));
        assert!(node.content().validate().is_ok());
        let attrs = node.attrs();
        assert_eq!(attrs.id.as_ref().map(SemanticId::as_str), Some("confirm"));
        assert_eq!(
            attrs.labelled_by.as_ref().map(SemanticId::as_str),
            Some("confirm-title")
        );
        assert_eq!(
            attrs
                .described_by
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["confirm-body"]
        );
        assert_eq!(
            attrs.error_message.as_ref().map(SemanticId::as_str),
            Some("confirm-error")
        );
        assert!(attrs.controls.is_empty());
        let mounted = node.to_model_scope(ScopeId::new("confirm-scope"));
        assert_eq!(
            mounted,
            crate::focus::FocusScope::new("confirm-scope")
                .trap(true)
                .roving(roving)
        );
        assert_eq!(mounted.id(), &ScopeId::new("confirm-scope"));
        let semantics = node.semantics();
        assert_eq!(semantics.role, Some(Role::Dialog));
        assert_eq!(semantics.name.as_deref(), Some("删除确认"));
        assert_eq!(semantics.description.as_deref(), Some("确认后不可恢复"));
        assert!(semantics.states.modal);
        assert_eq!(semantics.actions, vec![Action::Dismiss]);
        assert_eq!(
            semantics.attrs.id.as_ref().map(SemanticId::as_str),
            Some("confirm")
        );
    }

    #[test]
    fn focus_scope_semantics_actions_follow_group_role() {
        for (role, expected) in [
            (Role::RadioGroup, vec![Action::Focus]),
            (Role::List, vec![Action::Focus]),
            (Role::TabList, vec![Action::Focus]),
            (Role::Menu, vec![Action::Focus, Action::Dismiss]),
            (Role::ListBox, vec![Action::Focus, Action::Dismiss]),
            (Role::Dialog, vec![Action::Dismiss]),
            (Role::Text, Vec::new()),
        ] {
            let content: Element<&'static str> = Box::new().into();
            let element: Element<&'static str> = FocusScope::new(content).role(role).into();
            let semantics = scope_node(&element).semantics();
            assert_eq!(semantics.role, Some(role));
            assert_eq!(semantics.actions, expected, "{role:?} 动作");
        }
        let content: Element<&'static str> = Box::new().into();
        let element: Element<&'static str> = FocusScope::new(content).role(Role::RadioGroup).into();
        let semantics = scope_node(&element).semantics();
        assert_eq!(semantics.states.live, Live::Off);
        assert!(!semantics.states.modal);
        // FocusScope 自身没有 semantic_live builder：live 由外层 Element 附着，运行时合并 semantic_attrs_of 后写入语义。
        let live_wrapped = element.semantic_live(Live::Polite);
        assert_eq!(semantic_attrs_of(&live_wrapped).live, Some(Live::Polite));
    }


mod tests_part_2;
