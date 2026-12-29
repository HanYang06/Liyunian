    use super::{
        ActionId, FocusId, FocusModel, FocusRole, FocusTarget, ImeDisposition, Key, KeyChord,
        KeyEnvironment, KeyEvent, KeyPhase, KeySource, Modifiers, PointerModel, PointerOptions,
        PointerStyle, RovingAxis, RovingFocus, RovingStep, ScrollCommand, ShortcutRegistry,
        ShortcutScope, TYPEAHEAD_WINDOW, is_text_editing_key, roving_step_for_key,
        scroll_command_for, typeahead_match,
    };

    #[test]
    fn modifiers_copy_and_primary_normalization() {
        let modifiers = Modifiers::PRIMARY;
        assert!(modifiers.primary());
        assert!(!modifiers.shift());
        assert!(!modifiers.alt());
        let combined = Modifiers::PRIMARY.union(Modifiers::SHIFT).with_alt();
        assert!(combined.primary() && combined.shift() && combined.alt());
        assert!(Modifiers::default().is_empty());
        assert!(!Modifiers::SHIFT.is_empty());
    }

    #[test]
    fn key_event_chord_and_shortcut_registry_conflicts_are_order_independent() {
        let event = KeyEvent::press(Key::Character('s')).with_modifiers(Modifiers::PRIMARY);
        assert_eq!(event.chord(), KeyChord::with_primary(Key::Character('s')));
        assert_eq!(event.phase, KeyPhase::Press);
        assert!(!event.repeat);

        let mut registry = ShortcutRegistry::new();
        let scope = ShortcutScope::Global;
        assert!(
            registry
                .register(scope.clone(), event.chord(), ActionId::new("save"))
                .is_ok()
        );
        // 同动作重复注册幂等。
        assert!(
            registry
                .register(scope.clone(), event.chord(), ActionId::new("save"))
                .is_ok()
        );
        assert!(registry.conflicts().is_empty());
        // 同作用域不同动作：注册失败并记录冲突；该组合保留两个动作，分发时不选边。
        let conflict = registry
            .register(scope.clone(), event.chord(), ActionId::new("search"))
            .expect_err("conflict");
        assert_eq!(conflict.existing, ActionId::new("save"));
        assert_eq!(conflict.requested, ActionId::new("search"));
        assert_eq!(registry.conflicts().len(), 1);
        assert_eq!(
            registry
                .actions(&scope, event.chord())
                .map(<[ActionId]>::len),
            Some(2)
        );
        // 不同作用域同组合不冲突。
        let scoped = ShortcutScope::Scope("panel".into());
        assert!(
            registry
                .register(scoped.clone(), event.chord(), ActionId::new("other"))
                .is_ok()
        );
        assert_eq!(
            registry
                .actions(&scoped, event.chord())
                .map(<[ActionId]>::len),
            Some(1)
        );
    }

    #[test]
    fn reordered_targets_follow_lowering_order_and_keep_unlisted_after() {
        let mut focus = FocusModel::new();
        for id in ["list", "reply", "more"] {
            let _ = focus.register_target(FocusTarget::new(id).role(FocusRole::Button));
        }
        // 列表项卸载后重挂：重新注册到末尾；按 lowering 顺序重排回工具栏之前。
        let _ = focus.register_target(FocusTarget::new("item-0").role(FocusRole::Button));
        focus.reorder_targets(&[
            FocusId::new("reply"),
            FocusId::new("more"),
            FocusId::new("item-0"),
            FocusId::new("list"),
        ]);
        let stops = |focus: &FocusModel| -> Vec<String> {
            focus
                .tab_stops()
                .into_iter()
                .map(|id| id.as_str().to_owned())
                .collect()
        };
        assert_eq!(stops(&focus), vec!["reply", "more", "item-0", "list"]);
        // 未列出的目标（如 Toast 按钮）保持原相对顺序排在最后。
        let _ = focus.register_target(FocusTarget::new("toast").role(FocusRole::Button));
        focus.reorder_targets(&[FocusId::new("item-0"), FocusId::new("reply")]);
        assert_eq!(
            stops(&focus),
            vec!["item-0", "reply", "more", "list", "toast"]
        );
    }

    #[test]
    fn typeahead_matching_prefers_current_prefix_then_wraps_and_falls_back_to_last_char() {
        let ids: Vec<FocusId> = ["a", "b", "c", "d"]
            .iter()
            .map(|id| FocusId::new(*id))
            .collect();
        let labels = [
            ("a", "Apple"),
            ("b", "Banana"),
            ("c", "Blueberry"),
            ("d", "  cherry"),
        ];
        let pairs: Vec<(&FocusId, &str)> = ids
            .iter()
            .zip(labels)
            .map(|(id, (_, label))| (id, label))
            .collect();
        // 首字符：从活动项之后环绕找第一个前缀匹配。
        assert_eq!(typeahead_match(&pairs, Some(0), "b"), Some(1));
        // 当前项仍以完整缓冲区为前缀则保持不动。
        assert_eq!(typeahead_match(&pairs, Some(1), "ba"), Some(1));
        // 缓冲区内追加字符当前项不匹配时，从当前项之后环绕查找。
        assert_eq!(typeahead_match(&pairs, Some(1), "bl"), Some(2));
        // 完整缓冲无匹配时退回最后一个字符，可在同首字符项间循环（当前 Banana 之后是 Blueberry）。
        assert_eq!(typeahead_match(&pairs, Some(1), "x"), None);
        assert_eq!(typeahead_match(&pairs, Some(1), "bb"), Some(2));
        // 当前项仍匹配时保持（Blueberry 以 b 开头）；当前项不匹配时环绕。
        assert_eq!(typeahead_match(&pairs, Some(2), "b"), Some(2));
        assert_eq!(typeahead_match(&pairs, Some(3), "b"), Some(1));
        assert_eq!(typeahead_match(&pairs, None, "b"), Some(1));
        // 标签开头空白被跳过；大小写不敏感。
        assert_eq!(typeahead_match(&pairs, Some(2), "c"), Some(3));
        assert_eq!(typeahead_match(&pairs, Some(3), "BL"), Some(2));
        assert_eq!(typeahead_match(&pairs, Some(0), "z"), None);
        assert_eq!(typeahead_match(&[], None, "a"), None);
    }

    #[test]
    fn text_editing_keys_cover_edit_set_but_not_tab_escape_or_shortcuts() {
        assert!(is_text_editing_key(KeyEvent::press(Key::Character('a'))));
        assert!(is_text_editing_key(KeyEvent::press(Key::Space)));
        assert!(is_text_editing_key(KeyEvent::press(Key::Backspace)));
        assert!(is_text_editing_key(
            KeyEvent::press(Key::ArrowLeft).with_modifiers(Modifiers::SHIFT)
        ));
        assert!(is_text_editing_key(
            KeyEvent::press(Key::Character('a')).with_modifiers(Modifiers::PRIMARY)
        ));
        assert!(is_text_editing_key(
            KeyEvent::press(Key::Character('z'))
                .with_modifiers(Modifiers::PRIMARY.union(Modifiers::SHIFT))
        ));
        assert!(is_text_editing_key(
            KeyEvent::press(Key::Backspace).with_modifiers(Modifiers::PRIMARY)
        ));
        assert!(!is_text_editing_key(KeyEvent::press(Key::Tab)));
        assert!(!is_text_editing_key(KeyEvent::press(Key::Escape)));
        assert!(!is_text_editing_key(
            KeyEvent::press(Key::Character('s')).with_modifiers(Modifiers::PRIMARY)
        ));
        assert!(!is_text_editing_key(
            KeyEvent::press(Key::Character('a'))
                .with_modifiers(Modifiers::PRIMARY.union(Modifiers::ALT))
        ));
        assert!(!is_text_editing_key(
            KeyEvent::press(Key::Enter).with_modifiers(Modifiers::PRIMARY)
        ));
    }

    #[test]
    fn scroll_mapping_and_roving_axis_steps_follow_closed_tables() {
        assert_eq!(
            scroll_command_for(Key::ArrowUp),
            Some(ScrollCommand::LineUp)
        );
        assert_eq!(
            scroll_command_for(Key::ArrowDown),
            Some(ScrollCommand::LineDown)
        );
        assert_eq!(
            scroll_command_for(Key::PageDown),
            Some(ScrollCommand::PageDown)
        );
        assert_eq!(scroll_command_for(Key::Home), Some(ScrollCommand::Home));
        assert_eq!(scroll_command_for(Key::Character('a')), None);
        assert_eq!(
            roving_step_for_key(RovingAxis::Vertical, Key::ArrowUp),
            Some(RovingStep::Previous)
        );
        assert_eq!(
            roving_step_for_key(RovingAxis::Vertical, Key::ArrowRight),
            None
        );
        assert_eq!(
            roving_step_for_key(RovingAxis::Horizontal, Key::ArrowRight),
            Some(RovingStep::Next)
        );
        assert_eq!(
            roving_step_for_key(RovingAxis::Both, Key::ArrowLeft),
            Some(RovingStep::Previous)
        );
        assert_eq!(
            roving_step_for_key(RovingAxis::Both, Key::ArrowDown),
            Some(RovingStep::Next)
        );
    }

    #[test]
    fn defaults_are_conservative_for_roving_options_and_pointer_threshold() {
        let roving = RovingFocus::new(RovingAxis::Vertical, super::RovingActivation::FollowFocus);
        assert!(roving.wraps());
        assert!(roving.has_home_end());
        assert!(!roving.has_typeahead());
        let options = PointerOptions::new();
        assert!((options.drag_threshold_dp() - super::DRAG_THRESHOLD_DEFAULT).abs() < f64::EPSILON);
        assert!((options.drag_threshold(f64::NAN).drag_threshold_dp() - 0.0).abs() < f64::EPSILON);
        assert!((options.drag_threshold(-2.0).drag_threshold_dp() - 0.0).abs() < f64::EPSILON);
        assert!((options.drag_threshold(7.5).drag_threshold_dp() - 7.5).abs() < f64::EPSILON);
        let model = PointerModel::with_options(options);
        assert_eq!(model.pointer_style(), PointerStyle::Default);
        assert!(
            model.hovered().is_none() && model.pressed().is_none() && model.captured().is_none()
        );
        // 一个最小的目标构造检查（构建器默认值）。
        let target = FocusTarget::new("t")
            .role(FocusRole::Button)
            .label("保存")
            .scrollable(true);
        assert!(
            target.is_tab_stop()
                && target.is_enabled()
                && target.is_focusable()
                && target.is_scrollable()
        );
        assert!(!target.is_selected());
        assert_eq!(target.role_value(), FocusRole::Button);
        assert_eq!(target.label_text(), "保存");
        // 环境与 typeahead 窗口常量不依赖真实时间。
        let env = KeyEnvironment::new(ImeDisposition::Consumed, std::time::Duration::ZERO);
        assert_eq!(env.ime, ImeDisposition::Consumed);
        assert_eq!(TYPEAHEAD_WINDOW, std::time::Duration::from_secs(1));
        assert_eq!(KeySource::Ime, KeySource::Ime);
    }
