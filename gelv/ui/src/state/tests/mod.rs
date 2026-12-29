    #![allow(clippy::too_many_lines, clippy::float_cmp)]

    use std::path::Path;

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

#[allow(clippy::wildcard_imports)]
    use super::*;
    use crate::motion::{DurationRole, EasingRole, TransitionStatus, TransitionTokens};
    use crate::time::ManualClock;

    /// 四个 profile 的固定顺序（与主题清单一致）。
    const PROFILES: [ThemeProfile; 4] = ThemeProfile::ALL;

    /// 用仓库真实主题准备指定 profile（与 color.rs 单元测试同一路径，不依赖 test-support 特性）。
    fn repository_theme(profile: ThemeProfile) -> Theme {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
        Theme::prepare(&bundle, profile).expect("仓库真实主题必须能准备")
    }

    /// 是否为高对比 profile（普通文本 7:1、大字/图形 4.5:1 的阈值来源）。
    fn is_high(profile: ThemeProfile) -> bool {
        matches!(profile, ThemeProfile::LightHigh | ThemeProfile::DarkHigh)
    }

    /// 浮点近似断言（权重采样与颜色合成容差）。
    fn close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "期望 {expected}，实际 {actual}"
        );
    }

    /// 逐分量比较 `Srgb`（颜色值保留 f64，比较用容差）。
    fn assert_color(actual: Srgb, expected: Srgb) {
        close(actual.red(), expected.red());
        close(actual.green(), expected.green());
        close(actual.blue(), expected.blue());
        close(actual.alpha(), expected.alpha());
    }

    /// 测试侧独立地把 token 颜色按权重缩放 alpha（计算期望，不复用被测的 `weighted`）。
    fn scaled(snapshot: &ThemeSnapshot, token: Token<Color>, weight: f64) -> Srgb {
        let color = resolve(snapshot, token);
        Srgb::from_components(
            color.red(),
            color.green(),
            color.blue(),
            color.alpha() * weight,
        )
        .expect("测试权重在 0..=1 内")
    }

    /// 被拒绝的结果：未接受、未变更、未激活并带原因。
    fn rejected(blocked: EventBlocked) -> EventOutcome {
        EventOutcome {
            accepted: false,
            changed: false,
            activated: false,
            blocked: Some(blocked),
        }
    }

    /// 被接受且改变了状态的结果。
    fn accepted_changed() -> EventOutcome {
        EventOutcome {
            accepted: true,
            changed: true,
            activated: false,
            blocked: None,
        }
    }

    /// 被接受但未改变状态的结果。
    fn accepted_unchanged() -> EventOutcome {
        EventOutcome {
            accepted: true,
            changed: false,
            activated: false,
            blocked: None,
        }
    }

    /// 用注入的 `ManualClock` 创建状态层，返回时钟句柄供测试推进。
    fn layer(theme: &Theme, reduced_motion: ReducedMotion) -> (StateLayer, Arc<ManualClock>) {
        let clock = Arc::new(ManualClock::new());
        let layer = StateLayer::new(theme, clock.clone(), reduced_motion);
        (layer, clock)
    }

    /// 把状态层推进到时钟的当前时间。
    fn tick_to_clock(layer: &mut StateLayer, clock: &ManualClock) {
        layer.tick(clock.now());
    }

    #[test]
    fn fresh_state_is_mounted_and_resting() {
        let state = InteractionState::new();
        assert!(state.is_mounted());
        assert!(!state.hovered());
        assert!(!state.pressed());
        assert!(!state.focused());
        assert!(!state.focus_visible());
        assert!(!state.selected());
        assert!(!state.disabled());
        assert!(!state.loading());
        assert!(!state.invalid());
        assert_eq!(state, InteractionState::default());
    }

    #[test]
    fn hover_enter_and_leave_update_hover_and_report_change() {
        let mut state = InteractionState::new();
        assert_eq!(
            state.apply(InteractionEvent::PointerEnter),
            accepted_changed()
        );
        assert!(state.hovered());
        assert!(!state.pressed());
        // 重复进入不报告变化（状态层也不会重启过渡）。
        assert_eq!(
            state.apply(InteractionEvent::PointerEnter),
            accepted_unchanged()
        );
        assert_eq!(
            state.apply(InteractionEvent::PointerLeave),
            accepted_changed()
        );
        assert!(!state.hovered());
        // 离开未悬停的控件仍被接受但不改变状态。
        assert_eq!(
            state.apply(InteractionEvent::PointerLeave),
            accepted_unchanged()
        );
    }

    #[test]
    fn pressed_is_independent_of_hover() {
        let mut state = InteractionState::new();
        let press = state.apply(InteractionEvent::PointerPress);
        assert_eq!(press, accepted_changed());
        assert!(state.pressed());
        assert!(!state.hovered(), "按下不隐含悬停");
        let release = state.apply(InteractionEvent::PointerRelease);
        assert_eq!(release, accepted_changed());
        assert!(
            !release.activated,
            "松开不自动激活，激活由 Activate 单独表达"
        );
        assert!(!state.pressed());
        // hover 与 pressed 可同时成立。
        state.apply(InteractionEvent::PointerEnter);
        state.apply(InteractionEvent::PointerPress);
        assert!(state.hovered() && state.pressed());
    }

    #[test]
    fn pointer_leave_and_cancel_clear_pressed_without_activating() {
        let mut state = InteractionState::new();
        state.apply(InteractionEvent::PointerEnter);
        state.apply(InteractionEvent::PointerPress);
        let leave = state.apply(InteractionEvent::PointerLeave);
        assert_eq!(leave, accepted_changed());
        assert!(!leave.activated);
        assert!(!state.hovered() && !state.pressed());

        state.apply(InteractionEvent::PointerEnter);
        state.apply(InteractionEvent::PointerPress);
        let cancel = state.apply(InteractionEvent::PointerCancel);
        assert_eq!(cancel, accepted_changed());
        assert!(!cancel.activated);
        assert!(state.hovered(), "取消只清按下，不清悬停");
        assert!(!state.pressed());
        assert_eq!(
            state.apply(InteractionEvent::PointerCancel),
            accepted_unchanged()
        );
    }

    #[test]
    fn disabled_clears_transient_state_and_blocks_interaction() {
        let mut state = InteractionState::new();
        state.apply(InteractionEvent::PointerEnter);
        state.apply(InteractionEvent::PointerPress);
        state.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        state.apply(InteractionEvent::KeyInput);
        assert!(state.hovered() && state.pressed() && state.focused() && state.focus_visible());

        assert_eq!(
            state.apply(InteractionEvent::SetDisabled(true)),
            accepted_changed()
        );
        assert!(state.disabled());
        assert!(!state.hovered());
        assert!(!state.pressed());
        assert!(!state.focused());
        assert!(!state.focus_visible());

        for (event, blocked) in [
            (InteractionEvent::PointerEnter, EventBlocked::Disabled),
            (InteractionEvent::PointerPress, EventBlocked::Disabled),
            (
                InteractionEvent::FocusGained(FocusSource::Keyboard),
                EventBlocked::Disabled,
            ),
            (
                InteractionEvent::FocusGained(FocusSource::Pointer),
                EventBlocked::Disabled,
            ),
            (InteractionEvent::Activate, EventBlocked::Disabled),
        ] {
            let outcome = state.apply(event);
            assert_eq!(outcome, rejected(blocked), "事件 {event:?} 应被禁用拒绝");
            assert!(state.disabled());
            assert!(
                !state.hovered() && !state.pressed() && !state.focused() && !state.focus_visible()
            );
        }
        // 清理类事件仍被接受（无效果）。
        assert_eq!(
            state.apply(InteractionEvent::PointerRelease),
            accepted_unchanged()
        );
        assert_eq!(
            state.apply(InteractionEvent::WindowBlur),
            accepted_unchanged()
        );
        // 解除禁用不恢复任何旧状态。
        assert_eq!(
            state.apply(InteractionEvent::SetDisabled(false)),
            accepted_changed()
        );
        assert!(!state.disabled());
        assert!(!state.hovered() && !state.pressed() && !state.focused() && !state.focus_visible());
        assert_eq!(
            state.apply(InteractionEvent::PointerEnter),
            accepted_changed()
        );
        assert!(state.hovered());
        assert!(state.apply(InteractionEvent::Activate).activated);
    }

    #[test]
    fn selected_is_a_parent_attribute_that_persists_through_other_states() {
        let mut state = InteractionState::new();
        assert_eq!(
            state.apply(InteractionEvent::SetSelected(true)),
            accepted_changed()
        );
        assert!(state.selected());
        // 与 hover/pressed 同时存在。
        state.apply(InteractionEvent::PointerEnter);
        state.apply(InteractionEvent::PointerPress);
        assert!(state.selected() && state.hovered() && state.pressed());
        state.apply(InteractionEvent::SetDisabled(true));
        assert!(state.selected(), "禁用期间选中保持");
        state.apply(InteractionEvent::SetDisabled(false));
        state.apply(InteractionEvent::SetLoading(true));
        assert!(state.selected());
        state.apply(InteractionEvent::SetInvalid(true));
        assert!(state.selected());
        state.apply(InteractionEvent::WindowBlur);
        assert!(state.selected());
        // 重复设置不报告变化。
        assert_eq!(
            state.apply(InteractionEvent::SetSelected(true)),
            accepted_unchanged()
        );
        assert_eq!(
            state.apply(InteractionEvent::SetSelected(false)),
            accepted_changed()
        );
        assert!(!state.selected());
    }

    #[test]
    fn loading_blocks_press_and_activation_but_keeps_focus_and_hover() {
        let mut state = InteractionState::new();
        state.apply(InteractionEvent::PointerEnter);
        state.apply(InteractionEvent::PointerPress);
        state.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        assert_eq!(
            state.apply(InteractionEvent::SetLoading(true)),
            accepted_changed()
        );
        assert!(state.loading());
        assert!(!state.pressed(), "进入加载中清掉按下");
        assert!(state.hovered(), "悬停保持");
        assert!(state.focused() && state.focus_visible(), "焦点与焦点环保持");

        for (event, blocked) in [
            (InteractionEvent::PointerPress, EventBlocked::Loading),
            (InteractionEvent::Activate, EventBlocked::Loading),
        ] {
            let outcome = state.apply(event);
            assert_eq!(outcome, rejected(blocked), "事件 {event:?} 应被加载中拒绝");
            assert!(
                state.focused() && state.focus_visible(),
                "被拒绝的按下/激活不清焦点"
            );
            assert!(!state.pressed());
        }
        // 悬停进出、焦点进出、键盘输入与属性更新在加载中照常。
        assert_eq!(
            state.apply(InteractionEvent::PointerLeave),
            accepted_changed()
        );
        assert!(state.apply(InteractionEvent::PointerEnter).changed);
        assert_eq!(state.apply(InteractionEvent::FocusLost), accepted_changed());
        assert!(!state.focused() && !state.focus_visible());
        assert_eq!(
            state.apply(InteractionEvent::FocusGained(FocusSource::Keyboard)),
            accepted_changed()
        );
        assert!(state.focused() && state.focus_visible());
        assert_eq!(
            state.apply(InteractionEvent::KeyInput),
            accepted_unchanged(),
            "focus_visible 已为真"
        );
        assert_eq!(
            state.apply(InteractionEvent::SetSelected(true)),
            accepted_changed()
        );
        assert_eq!(
            state.apply(InteractionEvent::SetLoading(false)),
            accepted_changed()
        );
        assert!(!state.loading());
        assert!(state.apply(InteractionEvent::Activate).activated);
        assert_eq!(
            state.apply(InteractionEvent::PointerPress),
            accepted_changed()
        );
        assert!(state.pressed());
    }

    #[test]
    fn focus_visible_depends_on_focus_source() {
        let mut state = InteractionState::new();
        let pointer = state.apply(InteractionEvent::FocusGained(FocusSource::Pointer));
        assert_eq!(pointer, accepted_changed());
        assert!(state.focused());
        assert!(!state.focus_visible(), "指针焦点不显示焦点环");
        assert_eq!(state.apply(InteractionEvent::FocusLost), accepted_changed());

        let keyboard = state.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        assert_eq!(keyboard, accepted_changed());
        assert!(state.focused() && state.focus_visible());
        // 指针来源重新聚焦会收起焦点环（focused 保持为真）。
        let again = state.apply(InteractionEvent::FocusGained(FocusSource::Pointer));
        assert_eq!(again, accepted_changed());
        assert!(state.focused() && !state.focus_visible());
        assert_eq!(
            state.apply(InteractionEvent::FocusGained(FocusSource::Pointer)),
            accepted_unchanged()
        );
        // FocusLost 清两者，且不动 pressed（由指针松开/离开/取消处理）。
        state.apply(InteractionEvent::PointerPress);
        assert_eq!(state.apply(InteractionEvent::FocusLost), accepted_changed());
        assert!(!state.focused() && !state.focus_visible());
        assert!(state.pressed(), "失焦不清按下");
    }

    #[test]
    fn key_input_promotes_focused_control_to_focus_visible() {
        let mut state = InteractionState::new();
        // 未聚焦：键盘输入无效果但仍被接受。
        assert_eq!(
            state.apply(InteractionEvent::KeyInput),
            accepted_unchanged()
        );
        assert!(!state.focus_visible());
        state.apply(InteractionEvent::FocusGained(FocusSource::Pointer));
        assert!(state.focused() && !state.focus_visible());
        assert_eq!(state.apply(InteractionEvent::KeyInput), accepted_changed());
        assert!(state.focus_visible());
        assert_eq!(
            state.apply(InteractionEvent::KeyInput),
            accepted_unchanged()
        );
    }

    #[test]
    fn window_blur_clears_pointer_and_visible_focus_but_keeps_logical_focus() {
        let mut state = InteractionState::new();
        state.apply(InteractionEvent::PointerEnter);
        state.apply(InteractionEvent::PointerPress);
        state.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        assert!(state.hovered() && state.pressed() && state.focus_visible() && state.focused());
        assert_eq!(
            state.apply(InteractionEvent::WindowBlur),
            accepted_changed()
        );
        assert!(!state.hovered() && !state.pressed() && !state.focus_visible());
        assert!(state.focused(), "窗口失焦保留逻辑焦点");
        // 回到窗口后键盘输入恢复焦点环；指针进入恢复悬停。
        assert_eq!(state.apply(InteractionEvent::KeyInput), accepted_changed());
        assert!(state.focus_visible());
        assert_eq!(
            state.apply(InteractionEvent::PointerEnter),
            accepted_changed()
        );
        assert!(state.hovered());
        // 已在静止状态时窗口失焦不报告变化。
        let mut idle = InteractionState::new();
        assert_eq!(
            idle.apply(InteractionEvent::WindowBlur),
            accepted_unchanged()
        );
    }

    #[test]
    fn invalid_is_an_independent_parent_attribute() {
        let mut state = InteractionState::new();
        assert_eq!(
            state.apply(InteractionEvent::SetInvalid(true)),
            accepted_changed()
        );
        assert!(state.invalid());
        assert!(!state.disabled() && !state.loading());
        // invalid 不拦悬停/按下/聚焦/激活。
        assert_eq!(
            state.apply(InteractionEvent::PointerEnter),
            accepted_changed()
        );
        assert_eq!(
            state.apply(InteractionEvent::PointerPress),
            accepted_changed()
        );
        assert!(state.apply(InteractionEvent::Activate).activated);
        assert_eq!(
            state.apply(InteractionEvent::FocusGained(FocusSource::Keyboard)),
            accepted_changed()
        );
        assert!(state.invalid());
        assert_eq!(
            state.apply(InteractionEvent::SetInvalid(true)),
            accepted_unchanged()
        );
        assert_eq!(
            state.apply(InteractionEvent::SetInvalid(false)),
            accepted_changed()
        );
        assert!(!state.invalid());
    }

    #[test]
    fn unmount_clears_everything_and_rejects_later_events() {
        let mut state = InteractionState::new();
        for event in [
            InteractionEvent::PointerEnter,
            InteractionEvent::PointerPress,
            InteractionEvent::FocusGained(FocusSource::Keyboard),
            InteractionEvent::SetSelected(true),
            InteractionEvent::SetLoading(true),
            InteractionEvent::SetInvalid(true),
        ] {
            state.apply(event);
        }
        // SetLoading(true) 清了 pressed，重新按下后再卸载。
        state.apply(InteractionEvent::PointerPress);
        assert_eq!(state.apply(InteractionEvent::Unmount), accepted_changed());
        assert!(!state.is_mounted());
        assert!(!state.hovered() && !state.pressed() && !state.focused() && !state.focus_visible());
        assert!(!state.selected() && !state.disabled() && !state.loading() && !state.invalid());
        let after_unmount = state;
        for event in [
            InteractionEvent::PointerEnter,
            InteractionEvent::PointerPress,
            InteractionEvent::Activate,
            InteractionEvent::FocusGained(FocusSource::Keyboard),
            InteractionEvent::SetSelected(true),
            InteractionEvent::SetDisabled(true),
            InteractionEvent::SetLoading(true),
            InteractionEvent::SetInvalid(true),
            InteractionEvent::WindowBlur,
            InteractionEvent::Unmount,
        ] {
            let outcome = state.apply(event);
            assert_eq!(
                outcome,
                rejected(EventBlocked::Unmounted),
                "卸载后事件 {event:?} 应被拒绝"
            );
            assert_eq!(state, after_unmount, "卸载后事件 {event:?} 不得再改状态");
        }
        assert_eq!(StateWeights::from_state(&state), StateWeights::default());
    }

    #[test]
    fn redundant_attribute_updates_report_no_change() {
        let mut state = InteractionState::new();
        for (set, clear) in [
            (
                InteractionEvent::SetSelected(true),
                InteractionEvent::SetSelected(false),
            ),
            (
                InteractionEvent::SetDisabled(true),
                InteractionEvent::SetDisabled(false),
            ),
            (
                InteractionEvent::SetLoading(true),
                InteractionEvent::SetLoading(false),
            ),
            (
                InteractionEvent::SetInvalid(true),
                InteractionEvent::SetInvalid(false),
            ),
        ] {
            assert_eq!(state.apply(set), accepted_changed(), "设置 {set:?}");
            assert_eq!(state.apply(set), accepted_unchanged(), "重复设置 {set:?}");
            assert_eq!(state.apply(clear), accepted_changed(), "清除 {clear:?}");
            assert_eq!(
                state.apply(clear),
                accepted_unchanged(),
                "重复清除 {clear:?}"
            );
        }
    }

    #[test]
    fn activation_is_reported_only_when_control_accepts_it() {
        let mut state = InteractionState::new();
        assert_eq!(
            state.apply(InteractionEvent::Activate),
            EventOutcome {
                accepted: true,
                changed: false,
                activated: true,
                blocked: None,
            }
        );
        state.apply(InteractionEvent::SetSelected(true));
        let activate = state.apply(InteractionEvent::Activate);
        assert!(
            activate.activated && !activate.changed,
            "激活是动作不是状态变化"
        );
        state.apply(InteractionEvent::SetLoading(true));
        let blocked = state.apply(InteractionEvent::Activate);
        assert_eq!(blocked, rejected(EventBlocked::Loading));
        assert!(!blocked.activated);
        state.apply(InteractionEvent::SetLoading(false));
        state.apply(InteractionEvent::SetDisabled(true));
        let blocked = state.apply(InteractionEvent::Activate);
        assert_eq!(blocked, rejected(EventBlocked::Disabled));
        assert!(!blocked.activated);
    }

    #[test]
    fn weights_follow_state_and_unmount_zeroes_them() {
        let mut state = InteractionState::new();
        assert_eq!(StateWeights::from_state(&state), StateWeights::default());
        state.apply(InteractionEvent::PointerEnter);
        state.apply(InteractionEvent::PointerPress);
        state.apply(InteractionEvent::SetSelected(true));
        state.apply(InteractionEvent::SetInvalid(true));
        state.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        assert_eq!(
            StateWeights::from_state(&state),
            StateWeights {
                hover: 1.0,
                pressed: 1.0,
                selected: 1.0,
                disabled: 0.0,
                focus_visible: 1.0,
            }
        );
        state.apply(InteractionEvent::SetLoading(true));
        assert_eq!(
            StateWeights::from_state(&state),
            StateWeights {
                hover: 1.0,
                pressed: 0.0,
                selected: 1.0,
                disabled: 0.0,
                focus_visible: 1.0,
            },
            "loading 与 invalid 不产生权重"
        );
        state.apply(InteractionEvent::SetDisabled(true));
        assert_eq!(
            StateWeights::from_state(&state),
            StateWeights {
                hover: 0.0,
                pressed: 0.0,
                selected: 1.0,
                disabled: 1.0,
                focus_visible: 0.0,
            }
        );
        state.apply(InteractionEvent::Unmount);
        assert_eq!(StateWeights::from_state(&state), StateWeights::default());
    }

    #[test]
    fn neutral_state_layers_compose_with_shared_state_roles() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let base = resolve(snapshot, tokens::BG_SURFACE);
            let surface = StateSurface::Neutral(tokens::BG_SURFACE);
            let primary = tokens::TEXT_PRIMARY;

            // 静止态：底色与前景原样，没有焦点环。
            let resting = paint_state(StateWeights::default(), surface, primary, snapshot);
            assert_eq!(resting.background, base);
            assert_eq!(resting.foreground, resolve(snapshot, tokens::TEXT_PRIMARY));
            assert!(resting.focus_ring.is_none());

            // hover：共享 color.state.hover 一层。
            let hovered = paint_state(
                StateWeights {
                    hover: 1.0,
                    ..StateWeights::default()
                },
                surface,
                primary,
                snapshot,
            );
            assert_color(
                hovered.background,
                resolve(snapshot, tokens::STATE_HOVER).over(base),
            );
            assert_eq!(hovered.foreground, resting.foreground);
            assert!(hovered.focus_ring.is_none());

            // pressed（单独按下，pressed 不等于 hover）：共享 color.state.pressed 一层。
            let pressed = paint_state(
                StateWeights {
                    pressed: 1.0,
                    ..StateWeights::default()
                },
                surface,
                primary,
                snapshot,
            );
            assert_color(
                pressed.background,
                resolve(snapshot, tokens::STATE_PRESSED).over(base),
            );

            // selected：先叠 color.state.selected。
            let selected = paint_state(
                StateWeights {
                    selected: 1.0,
                    ..StateWeights::default()
                },
                surface,
                primary,
                snapshot,
            );
            assert_color(
                selected.background,
                resolve(snapshot, tokens::STATE_SELECTED).over(base),
            );

            // selected + hover：先选中底色，再叠悬停层。
            let both = paint_state(
                StateWeights {
                    hover: 1.0,
                    selected: 1.0,
                    ..StateWeights::default()
                },
                surface,
                primary,
                snapshot,
            );
            let expected = resolve(snapshot, tokens::STATE_HOVER)
                .over(resolve(snapshot, tokens::STATE_SELECTED).over(base));
            assert_color(both.background, expected);

            // selected + pressed：先选中底色，再叠按下层。
            let both = paint_state(
                StateWeights {
                    pressed: 1.0,
                    selected: 1.0,
                    ..StateWeights::default()
                },
                surface,
                primary,
                snapshot,
            );
            let expected = resolve(snapshot, tokens::STATE_PRESSED)
                .over(resolve(snapshot, tokens::STATE_SELECTED).over(base));
            assert_color(both.background, expected);
        }
    }

    #[test]
    fn pressed_overrides_hover_instead_of_stacking_layers() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let base = resolve(snapshot, tokens::BG_SURFACE);
            let hover = resolve(snapshot, tokens::STATE_HOVER);
            let pressed = resolve(snapshot, tokens::STATE_PRESSED);
            let surface = StateSurface::Neutral(tokens::BG_SURFACE);

            // 按下时 hover 与 pressed 标志可以同时成立，但悬停层有效权重为 hover × (1 - pressed) = 0。
            let weights = StateWeights {
                hover: 1.0,
                pressed: 1.0,
                ..StateWeights::default()
            };
            let paint = paint_state(weights, surface, tokens::TEXT_PRIMARY, snapshot);
            assert_color(paint.background, pressed.over(base));
            // 不是 hover 再 pressed 的叠加结果（两层都叠会更暗）。
            let stacked = pressed.over(hover.over(base));
            assert!(
                (paint.background.red() - stacked.red()).abs() > 1e-6
                    || (paint.background.green() - stacked.green()).abs() > 1e-6
                    || (paint.background.blue() - stacked.blue()).abs() > 1e-6,
                "{profile}: pressed 应覆盖 hover，而不是叠加"
            );

            // 松开后只剩 hover：回到悬停色。
            let paint = paint_state(
                StateWeights {
                    hover: 1.0,
                    pressed: 0.0,
                    ..StateWeights::default()
                },
                surface,
                tokens::TEXT_PRIMARY,
                snapshot,
            );
            assert_color(paint.background, hover.over(base));
        }
    }

    #[test]
    fn partial_weights_blend_layers_and_foreground() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let base = resolve(snapshot, tokens::BG_SURFACE);
            let surface = StateSurface::Neutral(tokens::BG_SURFACE);

            // hover=1、pressed=0.5：悬停有效权重 0.5，按下层权重 0.5。
            let weights = StateWeights {
                hover: 1.0,
                pressed: 0.5,
                ..StateWeights::default()
            };
            let paint = paint_state(weights, surface, tokens::TEXT_PRIMARY, snapshot);
            let expected = scaled(snapshot, tokens::STATE_PRESSED, 0.5)
                .over(scaled(snapshot, tokens::STATE_HOVER, 0.5).over(base));
            assert_color(paint.background, expected);

            // disabled=0.5：禁用层半程叠入，前景从正常前景向 text.disabled 交叉淡出。
            let weights = StateWeights {
                disabled: 0.5,
                ..StateWeights::default()
            };
            let paint = paint_state(weights, surface, tokens::TEXT_PRIMARY, snapshot);
            assert_color(
                paint.background,
                scaled(snapshot, tokens::STATE_DISABLED, 0.5).over(base),
            );
            let expected_foreground = scaled(snapshot, tokens::TEXT_DISABLED, 0.5)
                .over(resolve(snapshot, tokens::TEXT_PRIMARY));
            assert_color(paint.foreground, expected_foreground);
            assert!(paint.foreground.alpha() > 0.0);

            // 越界与非有限权重被夹到 0..=1：NaN 的 hover 记 0，pressed=2 夹到 1，selected=-1 夹到 0；
            // 于是只剩 pressed 层（权重 1）与 disabled 层（权重 1），disabled 在最上面。
            let wild = StateWeights {
                hover: f64::NAN,
                pressed: 2.0,
                selected: -1.0,
                disabled: 1.0,
                focus_visible: 0.0,
            };
            let paint = paint_state(wild, surface, tokens::TEXT_PRIMARY, snapshot);
            assert_color(
                paint.background,
                resolve(snapshot, tokens::STATE_DISABLED)
                    .over(resolve(snapshot, tokens::STATE_PRESSED).over(base)),
            );
            assert_eq!(paint.foreground, resolve(snapshot, tokens::TEXT_DISABLED));
            assert!(paint.focus_ring.is_none());
        }
    }

    #[test]
    fn disabled_uses_disabled_roles_and_never_multiplies_whole_control_opacity() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let base = resolve(snapshot, tokens::BG_SURFACE);
            let neutral = StateSurface::Neutral(tokens::BG_SURFACE);

            // 中性表面：color.state.disabled 层叠在底色上；前景精确等于 color.text.disabled（不透明角色）。
            let paint = paint_state(
                StateWeights {
                    disabled: 1.0,
                    ..StateWeights::default()
                },
                neutral,
                tokens::TEXT_PRIMARY,
                snapshot,
            );
            assert_color(
                paint.background,
                resolve(snapshot, tokens::STATE_DISABLED).over(base),
            );
            assert_eq!(paint.foreground, resolve(snapshot, tokens::TEXT_DISABLED));
            assert_eq!(
                paint.foreground.alpha(),
                1.0,
                "禁用前景是不透明的 color.text.disabled，而不是整控件乘 opacity"
            );

            // 选中 + 禁用：先 selected 再 disabled（禁用层在最上面），selected 保持但被禁用层覆盖。
            let paint = paint_state(
                StateWeights {
                    selected: 1.0,
                    disabled: 1.0,
                    ..StateWeights::default()
                },
                neutral,
                tokens::TEXT_PRIMARY,
                snapshot,
            );
            let expected = resolve(snapshot, tokens::STATE_DISABLED)
                .over(resolve(snapshot, tokens::STATE_SELECTED).over(base));
            assert_color(paint.background, expected);
            assert_eq!(paint.foreground, resolve(snapshot, tokens::TEXT_DISABLED));

            // 过渡瞬间若权重里还残留 hover/pressed，层顺序仍然是 selected → hover → pressed → disabled：
            // disabled 在最上面；pressed=1 时 hover 有效权重为 0。
            let paint = paint_state(
                StateWeights {
                    hover: 1.0,
                    pressed: 1.0,
                    disabled: 1.0,
                    ..StateWeights::default()
                },
                neutral,
                tokens::TEXT_PRIMARY,
                snapshot,
            );
            let expected = resolve(snapshot, tokens::STATE_DISABLED)
                .over(resolve(snapshot, tokens::STATE_PRESSED).over(base));
            assert_color(paint.background, expected);
        }
    }


mod tests_part_2;
mod tests_part_3;
