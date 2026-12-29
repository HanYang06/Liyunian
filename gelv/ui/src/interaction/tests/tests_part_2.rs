#[allow(clippy::wildcard_imports)]
use super::*;

    #[test]
    fn focus_scope_mount_description_drives_trap_and_opener_restore_in_focus_model() {
        let content: Element<&'static str> = Box::new().into();
        let element: Element<&'static str> = FocusScope::new(content)
            .trap(true)
            .role(Role::Dialog)
            .into();
        let node = scope_node(&element);
        let mut focus = FocusModel::new();
        focus.register_target(FocusTarget::new("open").role(FocusRole::Button));
        focus.register_target(
            FocusTarget::new("dialog-ok")
                .scope("dialog")
                .role(FocusRole::Button),
        );
        focus.register_target(
            FocusTarget::new("dialog-cancel")
                .scope("dialog")
                .role(FocusRole::Button),
        );
        focus
            .focus(&FocusId::new("open"), FocusCause::Keyboard)
            .expect("聚焦打开者");
        let scope = node
            .to_model_scope(ScopeId::new("dialog"))
            .opener("open")
            .initial("dialog-ok");
        let change = focus.open_scope(scope).expect("打开模态作用域");
        assert_eq!(change.current, Some(FocusId::new("dialog-ok")));
        assert_eq!(focus.top_modal(), Some(&ScopeId::new("dialog")));
        assert!(focus.is_inert(&FocusId::new("open")));
        let close = focus
            .close_scope(&ScopeId::new("dialog"))
            .expect("关闭模态作用域");
        assert_eq!(close.current, Some(FocusId::new("open")));
        assert_eq!(close.reason, FocusReason::OpenerRestore);
        assert!(!focus.is_inert(&FocusId::new("open")));
    }

    #[test]
    fn focus_scope_mount_description_drives_roving_single_tab_stop_in_focus_model() {
        let roving = RovingFocus::new(RovingAxis::Horizontal, RovingActivation::FollowFocus);
        let content: Element<&'static str> = Box::new().into();
        let element: Element<&'static str> = FocusScope::new(content)
            .roving(roving)
            .role(Role::TabList)
            .into();
        let node = scope_node(&element);
        let mut focus = FocusModel::new();
        focus.register_target(FocusTarget::new("before").role(FocusRole::Button));
        for (key, selected, enabled) in [
            ("tab1", false, true),
            ("tab2", true, true),
            ("tab3", false, false),
        ] {
            focus.register_target(
                FocusTarget::new(key)
                    .scope("tabs")
                    .role(FocusRole::Tab)
                    .selected(selected)
                    .enabled(enabled),
            );
        }
        focus.register_target(FocusTarget::new("after").role(FocusRole::Button));
        focus.register_scope(node.to_model_scope(ScopeId::new("tabs")));
        assert_eq!(
            focus.tab_stops(),
            vec![
                FocusId::new("before"),
                FocusId::new("tab2"),
                FocusId::new("after")
            ],
            "roving 组只占一个 Tab 停靠点（选中且启用的项）"
        );
        assert_eq!(focus.scope_members(&ScopeId::new("tabs")).len(), 3);
        let mut keys = KeyDispatcher::new();
        focus
            .focus(&FocusId::new("tab2"), FocusCause::Keyboard)
            .expect("聚焦组入口");
        let outcome = keys.dispatch(
            &mut focus,
            KeyEvent::press(Key::ArrowRight),
            &KeyEnvironment::default(),
        );
        assert_eq!(
            outcome.command,
            Some(KeyCommand::RovingSelect {
                scope: ScopeId::new("tabs"),
                target: FocusId::new("tab1")
            }),
            "方向键在组内移动、跳过禁用项并环绕"
        );
    }

    #[test]
    fn element_semantic_attachments_merge_across_calls() {
        let plain: Element<&'static str> = Box::new().into();
        assert_eq!(semantic_attrs_of(&plain), SemanticAttrs::default());
        let decorated = plain
            .labelled_by("field-label")
            .error_message("field-error")
            .semantic_live(Live::Polite)
            .semantic_id("field")
            .described_by("field-hint")
            .controls("field-list")
            .described_by("field-extra")
            .described_by("field-hint")
            .controls("field-list")
            .semantic_scope()
            .semantic_id("field-override");
        assert!(decorated.validate().is_ok());
        assert_eq!(decorated.node().kind(), "semantic");
        assert_eq!(
            decorated.node().children().len(),
            1,
            "包装节点只包一层内部元素"
        );
        let attrs = semantic_attrs_of(&decorated);
        assert_eq!(
            attrs.id.as_ref().map(SemanticId::as_str),
            Some("field-override"),
            "外层 semantic_id 覆盖内层"
        );
        assert!(attrs.scope);
        assert_eq!(
            attrs.labelled_by.as_ref().map(SemanticId::as_str),
            Some("field-label")
        );
        assert_eq!(
            attrs.error_message.as_ref().map(SemanticId::as_str),
            Some("field-error")
        );
        assert_eq!(attrs.live, Some(Live::Polite));
        assert_eq!(
            attrs
                .described_by
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["field-hint", "field-extra"],
            "described_by 累积去重且保持内→外顺序"
        );
        assert_eq!(
            attrs
                .controls
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["field-list"]
        );
        // 内层已有的其它属性不被外层单独一项覆盖。
        let plain: Element<&'static str> = Box::new().into();
        let layered = plain
            .semantic_scope()
            .labelled_by("label")
            .semantic_id("inner")
            .described_by("hint");
        let attrs = semantic_attrs_of(&layered);
        assert!(attrs.scope);
        assert_eq!(attrs.id.as_ref().map(SemanticId::as_str), Some("inner"));
        assert_eq!(
            attrs.labelled_by.as_ref().map(SemanticId::as_str),
            Some("label")
        );
        assert_eq!(attrs.described_by.len(), 1);
    }

    #[test]
    fn semantic_wrapper_inherits_inner_diagnostics_and_wraps_text() {
        let broken: Element<&'static str> = Element::diagnostic("按钮缺少可访问名称");
        let wrapped = broken.semantic_id("button").described_by("hint");
        assert_eq!(
            wrapped.validate().expect_err("继承内部诊断").message(),
            "按钮缺少可访问名称"
        );
        let text: Element<&'static str> = Text::body("文本").into();
        let wrapped_text = text
            .semantic_id("title")
            .semantic_scope()
            .semantic_live(Live::Assertive);
        assert!(wrapped_text.validate().is_ok());
        let attrs = semantic_attrs_of(&wrapped_text);
        assert!(attrs.scope);
        assert_eq!(attrs.id.as_ref().map(SemanticId::as_str), Some("title"));
        assert_eq!(attrs.live, Some(Live::Assertive));
    }

    #[test]
    fn pressable_and_focus_scope_semantic_builders_feed_own_attrs_and_outer_wrappers_merge() {
        let element: Element<&'static str> = Pressable::new(|_| Box::new().into())
            .semantic_id("save")
            .labelled_by("save-label")
            .error_message("save-error")
            .described_by("save-hint")
            .controls("save-menu")
            .into();
        let node = pressable(&element);
        assert_eq!(
            node.attrs().id.as_ref().map(SemanticId::as_str),
            Some("save")
        );
        assert_eq!(semantic_attrs_of(&element), *node.attrs());
        let wrapped = element.semantic_id("outer").described_by("outer-hint");
        let attrs = semantic_attrs_of(&wrapped);
        assert_eq!(
            attrs.id.as_ref().map(SemanticId::as_str),
            Some("outer"),
            "外层包装覆盖节点自身 id"
        );
        assert_eq!(
            attrs.labelled_by.as_ref().map(SemanticId::as_str),
            Some("save-label"),
            "外层未覆盖的属性保留节点自身值"
        );
        assert_eq!(
            attrs
                .described_by
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["save-hint", "outer-hint"]
        );
        assert_eq!(
            attrs.error_message.as_ref().map(SemanticId::as_str),
            Some("save-error")
        );
        assert_eq!(
            attrs
                .controls
                .iter()
                .map(SemanticId::as_str)
                .collect::<Vec<_>>(),
            vec!["save-menu"]
        );

        let content: Element<&'static str> = Box::new().into();
        let scope: Element<&'static str> = FocusScope::new(content)
            .semantic_id("group")
            .labelled_by("group-label")
            .described_by("group-hint")
            .error_message("group-error")
            .into();
        let node = scope_node(&scope);
        assert_eq!(
            node.attrs().id.as_ref().map(SemanticId::as_str),
            Some("group")
        );
        assert_eq!(semantic_attrs_of(&scope), *node.attrs());
        let wrapped = scope.semantic_id("outer");
        let attrs = semantic_attrs_of(&wrapped);
        assert_eq!(attrs.id.as_ref().map(SemanticId::as_str), Some("outer"));
        assert_eq!(
            attrs.labelled_by.as_ref().map(SemanticId::as_str),
            Some("group-label")
        );
    }
