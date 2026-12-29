#[allow(clippy::wildcard_imports)]
use super::*;

    #[test]
    fn disabling_clears_transient_weights_and_paints_disabled_roles() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let eased = tokens.sample(EasingRole::Standard, 0.5);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let base = resolve(snapshot, tokens::BG_SURFACE);
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        layer.apply(InteractionEvent::SetSelected(true));
        layer.apply(InteractionEvent::PointerEnter);
        layer.apply(InteractionEvent::PointerPress);
        layer.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert!(layer.is_idle());
        close(layer.weights().selected, 1.0);
        close(layer.weights().hover, 1.0);
        close(layer.weights().pressed, 1.0);
        close(layer.weights().focus_visible, 1.0);

        // 禁用：hover/pressed/focus-visible 目标归 0，selected 保持 1，disabled 升到 1。
        assert_eq!(
            layer.apply(InteractionEvent::SetDisabled(true)),
            accepted_changed()
        );
        assert!(layer.state().disabled());
        assert!(layer.state().selected());
        assert!(
            !layer.state().hovered() && !layer.state().pressed() && !layer.state().focus_visible()
        );
        assert_eq!(layer.weights().disabled, 0.0);
        close(layer.weights().hover, 1.0);
        close(layer.weights().pressed, 1.0);
        assert_eq!(layer.weights().focus_visible, 0.0, "焦点环立即消失");
        assert!(!layer.is_idle());

        // 过渡中途：pressed/hover 从 1 往 0 走，disabled 从 0 往 1 走。
        clock.advance(fast / 2);
        tick_to_clock(&mut layer, &clock);
        let weights = layer.weights();
        close(weights.pressed, 1.0 - eased);
        close(weights.hover, 1.0 - eased);
        close(weights.selected, 1.0);
        close(weights.disabled, eased);
        assert_eq!(weights.focus_visible, 0.0);
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        let expected = scaled(snapshot, tokens::STATE_DISABLED, weights.disabled).over(
            scaled(snapshot, tokens::STATE_PRESSED, weights.pressed).over(
                scaled(
                    snapshot,
                    tokens::STATE_HOVER,
                    weights.hover * (1.0 - weights.pressed),
                )
                .over(scaled(snapshot, tokens::STATE_SELECTED, weights.selected).over(base)),
            ),
        );
        assert_color(paint.background, expected);
        assert!(
            paint.focus_ring.is_none(),
            "禁用清掉 focus_visible，焦点环消失"
        );
        let expected_foreground = scaled(snapshot, tokens::TEXT_DISABLED, weights.disabled)
            .over(resolve(snapshot, tokens::TEXT_PRIMARY));
        assert_color(paint.foreground, expected_foreground);

        // 到点：禁用态完整生效。
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        let weights = layer.weights();
        assert_eq!(weights.hover, 0.0);
        assert_eq!(weights.pressed, 0.0);
        close(weights.selected, 1.0);
        assert_eq!(weights.disabled, 1.0);
        assert_eq!(weights.focus_visible, 0.0);
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        let expected = resolve(snapshot, tokens::STATE_DISABLED)
            .over(resolve(snapshot, tokens::STATE_SELECTED).over(base));
        assert_color(paint.background, expected);
        assert_eq!(paint.foreground, resolve(snapshot, tokens::TEXT_DISABLED));
        assert!(paint.focus_ring.is_none());
        assert!(layer.is_idle());

        // 被禁用的控件继续收到的事件被拒绝，权重不再变化。
        let blocked = layer.apply(InteractionEvent::PointerPress);
        assert_eq!(blocked, rejected(EventBlocked::Disabled));
        assert_eq!(layer.weights(), weights);
        assert!(layer.next_deadline().is_none());

        // 解除禁用：只让 disabled 过渡回 0；被清的 hover/pressed/focus 不恢复，selected 保持。
        assert_eq!(
            layer.apply(InteractionEvent::SetDisabled(false)),
            accepted_changed()
        );
        close(layer.weights().disabled, 1.0);
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        let weights = layer.weights();
        assert_eq!(weights.disabled, 0.0);
        close(weights.selected, 1.0);
        assert_eq!(weights.hover, 0.0);
        assert_eq!(weights.pressed, 0.0);
        assert_eq!(weights.focus_visible, 0.0);
        assert!(layer.state().selected());
        assert!(!layer.state().hovered() && !layer.state().focused());
    }

    #[test]
    fn loading_keeps_focus_and_hover_clears_pressed_and_blocks_activation() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        layer.apply(InteractionEvent::PointerEnter);
        layer.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        layer.apply(InteractionEvent::PointerPress);
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert!(layer.is_idle());
        close(layer.weights().hover, 1.0);
        close(layer.weights().pressed, 1.0);
        close(layer.weights().focus_visible, 1.0);

        // 进入加载中：pressed 从 1 过渡回 0，hover 与焦点环保持。
        assert_eq!(
            layer.apply(InteractionEvent::SetLoading(true)),
            accepted_changed()
        );
        assert!(layer.state().loading());
        assert!(!layer.state().pressed());
        assert!(
            layer.state().hovered() && layer.state().focused() && layer.state().focus_visible()
        );
        close(layer.weights().hover, 1.0);
        close(layer.weights().focus_visible, 1.0);
        close(layer.weights().pressed, 1.0);
        assert!(!layer.is_idle());
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert_eq!(layer.weights().pressed, 0.0);
        close(layer.weights().hover, 1.0);
        close(layer.weights().focus_visible, 1.0);
        assert!(layer.is_idle());
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_color(
            paint.background,
            resolve(snapshot, tokens::STATE_HOVER).over(resolve(snapshot, tokens::BG_SURFACE)),
        );
        assert_eq!(
            paint.focus_ring,
            Some(resolve(snapshot, tokens::FOCUS_RING))
        );

        // 加载中按下与激活被拒绝：不开始新的 pressed 过渡，焦点/悬停权重不变。
        let press = layer.apply(InteractionEvent::PointerPress);
        assert_eq!(press, rejected(EventBlocked::Loading));
        let activate = layer.apply(InteractionEvent::Activate);
        assert_eq!(activate, rejected(EventBlocked::Loading));
        assert!(!activate.activated);
        assert_eq!(layer.weights().pressed, 0.0);
        close(layer.weights().focus_visible, 1.0);
        assert!(layer.is_idle());

        // 加载结束：激活恢复可用，且激活是动作、不启动权重过渡。
        assert_eq!(
            layer.apply(InteractionEvent::SetLoading(false)),
            accepted_changed()
        );
        assert!(layer.apply(InteractionEvent::Activate).activated);
        assert!(layer.is_idle());
    }

    #[test]
    fn reduced_motion_jumps_weights_immediately() {
        let theme = repository_theme(ThemeProfile::Light);
        let snapshot = theme.snapshot();
        let base = resolve(snapshot, tokens::BG_SURFACE);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Reduced);
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        // 减少动态效果：状态一成立权重立即等于目标，没有活动过渡或 deadline。
        layer.apply(InteractionEvent::PointerEnter);
        close(layer.weights().hover, 1.0);
        assert!(layer.is_idle());
        assert!(layer.next_deadline().is_none());
        assert_eq!(layer.runtime.pending_completion_count(), 0);
        assert_color(
            layer
                .paint(surface, tokens::TEXT_PRIMARY, snapshot)
                .background,
            resolve(snapshot, tokens::STATE_HOVER).over(base),
        );

        layer.apply(InteractionEvent::PointerPress);
        close(layer.weights().pressed, 1.0);
        assert!(layer.is_idle());
        // 不依赖动画：pressed 覆盖 hover 的最终视觉立即成立。
        assert_color(
            layer
                .paint(surface, tokens::TEXT_PRIMARY, snapshot)
                .background,
            resolve(snapshot, tokens::STATE_PRESSED).over(base),
        );

        layer.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        close(layer.weights().focus_visible, 1.0);
        assert_eq!(
            layer
                .paint(surface, tokens::TEXT_PRIMARY, snapshot)
                .focus_ring,
            Some(resolve(snapshot, tokens::FOCUS_RING)),
        );

        layer.apply(InteractionEvent::SetSelected(true));
        close(layer.weights().selected, 1.0);
        assert!(layer.is_idle());

        layer.apply(InteractionEvent::SetDisabled(true));
        let weights = layer.weights();
        assert_eq!(weights.hover, 0.0);
        assert_eq!(weights.pressed, 0.0);
        assert_eq!(weights.focus_visible, 0.0);
        close(weights.selected, 1.0);
        close(weights.disabled, 1.0);
        assert!(layer.is_idle());
        assert!(layer.next_deadline().is_none());
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_color(
            paint.background,
            resolve(snapshot, tokens::STATE_DISABLED)
                .over(resolve(snapshot, tokens::STATE_SELECTED).over(base)),
        );
        assert_eq!(paint.foreground, resolve(snapshot, tokens::TEXT_DISABLED));
        assert!(paint.focus_ring.is_none());

        // 时钟推进不改变任何东西：没有过渡在等待 tick。
        clock.advance(Duration::from_secs(10));
        tick_to_clock(&mut layer, &clock);
        assert_eq!(layer.weights(), weights);
        assert!(layer.is_idle());
    }

    #[test]
    fn switching_to_reduced_mid_flight_snaps_to_targets_and_back_restores_animation() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let base = resolve(snapshot, tokens::BG_SURFACE);
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        layer.apply(InteractionEvent::PointerEnter);
        clock.advance(fast / 2);
        tick_to_clock(&mut layer, &clock);
        close(
            layer.weights().hover,
            tokens.sample(EasingRole::Standard, 0.5),
        );
        assert!(!layer.is_idle());

        // 中途切到 Reduced：运行中的过渡立即落到目标，不等待剩余时长。
        layer.set_reduced_motion(ReducedMotion::Reduced);
        close(layer.weights().hover, 1.0);
        assert!(layer.is_idle());
        assert!(layer.next_deadline().is_none());
        assert_eq!(
            layer.runtime.pending_completion_count(),
            0,
            "立即完成的完成事件已被内部拉取"
        );
        assert_color(
            layer
                .paint(surface, tokens::TEXT_PRIMARY, snapshot)
                .background,
            resolve(snapshot, tokens::STATE_HOVER).over(base),
        );

        // 切回 Full：只影响之后的状态变化，新的过渡从当前值正常起步。
        layer.set_reduced_motion(ReducedMotion::Full);
        layer.apply(InteractionEvent::PointerLeave);
        close(layer.weights().hover, 1.0);
        assert!(!layer.is_idle());
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert_eq!(layer.weights().hover, 0.0);
        assert!(layer.is_idle());

        // Full 下新过渡照常按缓动进行。
        layer.apply(InteractionEvent::PointerEnter);
        clock.advance(fast / 2);
        tick_to_clock(&mut layer, &clock);
        close(
            layer.weights().hover,
            tokens.sample(EasingRole::Standard, 0.5),
        );
        assert!(!layer.is_idle());
    }

    #[test]
    fn unmount_removes_tracks_and_zeroes_weights_immediately() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let base = resolve(snapshot, tokens::BG_SURFACE);
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        layer.apply(InteractionEvent::PointerEnter);
        layer.apply(InteractionEvent::SetSelected(true));
        layer.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        clock.advance(fast / 2);
        tick_to_clock(&mut layer, &clock);
        assert!(!layer.is_idle());
        // 悬停/选中过渡还在半程。
        assert!(layer.weights().hover > 0.0 && layer.weights().hover < 1.0);
        assert!(layer.weights().selected > 0.0 && layer.weights().selected < 1.0);

        // 卸载：立即移除全部 track（不等待过渡结束），权重归零、空闲、无 deadline。
        let unmounted = layer.apply(InteractionEvent::Unmount);
        assert_eq!(unmounted, accepted_changed());
        assert!(!layer.state().is_mounted());
        assert_eq!(layer.weights(), StateWeights::default());
        assert!(layer.is_idle());
        assert!(layer.next_deadline().is_none());
        assert_eq!(layer.runtime.track_count(), 0, "卸载移除全部 track");
        assert_eq!(layer.runtime.pending_completion_count(), 0);
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_eq!(paint.background, base);
        assert_eq!(paint.foreground, resolve(snapshot, tokens::TEXT_PRIMARY));
        assert!(paint.focus_ring.is_none());

        // 卸载后的事件被拒绝，权重与绘制保持零。
        for event in [
            InteractionEvent::PointerEnter,
            InteractionEvent::Activate,
            InteractionEvent::SetSelected(true),
        ] {
            let outcome = layer.apply(event);
            assert_eq!(outcome, rejected(EventBlocked::Unmounted), "事件 {event:?}");
        }
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert_eq!(layer.weights(), StateWeights::default());
        assert!(layer.is_idle());
    }

    #[test]
    fn window_blur_animates_pointer_and_ring_away_but_keeps_logical_focus() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        layer.apply(InteractionEvent::PointerEnter);
        layer.apply(InteractionEvent::PointerPress);
        layer.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert!(layer.is_idle());
        close(layer.weights().hover, 1.0);
        close(layer.weights().pressed, 1.0);
        close(layer.weights().focus_visible, 1.0);

        assert_eq!(
            layer.apply(InteractionEvent::WindowBlur),
            accepted_changed()
        );
        assert!(layer.state().focused(), "保留逻辑焦点");
        assert!(
            !layer.state().hovered() && !layer.state().pressed() && !layer.state().focus_visible()
        );
        // 焦点环立即消失；悬停/按下权重从 1 过渡回 0。
        assert_eq!(layer.weights().focus_visible, 0.0);
        close(layer.weights().hover, 1.0);
        close(layer.weights().pressed, 1.0);
        assert!(!layer.is_idle());
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert_eq!(layer.weights().hover, 0.0);
        assert_eq!(layer.weights().pressed, 0.0);
        assert!(layer.is_idle());
        assert!(
            layer
                .paint(surface, tokens::TEXT_PRIMARY, snapshot)
                .focus_ring
                .is_none()
        );

        // 回到窗口：键盘输入立即恢复焦点环，不改变填充；焦点仍属于这个控件。
        assert_eq!(layer.apply(InteractionEvent::KeyInput), accepted_changed());
        assert!(layer.state().focused() && layer.state().focus_visible());
        close(layer.weights().focus_visible, 1.0);
        assert!(layer.is_idle());
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_eq!(
            paint.focus_ring,
            Some(resolve(snapshot, tokens::FOCUS_RING))
        );
        assert_eq!(paint.background, resolve(snapshot, tokens::BG_SURFACE));
    }

    #[test]
    fn two_layers_keep_independent_state_clocks_and_histories() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let (mut first, first_clock) = layer(&theme, ReducedMotion::Full);
        let (mut second, second_clock) = layer(&theme, ReducedMotion::Full);

        // 同一时刻两个状态层可以有完全不同的状态与过渡。
        first.apply(InteractionEvent::PointerEnter);
        second.apply(InteractionEvent::SetSelected(true));
        first_clock.advance(fast / 2);
        tick_to_clock(&mut first, &first_clock);
        close(
            first.weights().hover,
            tokens.sample(EasingRole::Standard, 0.5),
        );
        assert_eq!(first.weights().selected, 0.0);
        assert_eq!(
            second.weights(),
            StateWeights::default(),
            "第二个状态层的时钟未动，权重仍在起点"
        );
        assert!(!second.is_idle());

        // 推进第二个的时钟只影响第二个。
        second_clock.advance(fast);
        tick_to_clock(&mut second, &second_clock);
        close(second.weights().selected, 1.0);
        close(
            first.weights().hover,
            tokens.sample(EasingRole::Standard, 0.5),
        );
        assert_eq!(second.weights().hover, 0.0);
        assert!(second.is_idle());
        assert!(!first.is_idle());

        // 卸载第一个不影响第二个。
        first.apply(InteractionEvent::Unmount);
        assert_eq!(first.weights(), StateWeights::default());
        close(second.weights().selected, 1.0);
        assert!(second.state().selected());
    }

    #[test]
    fn state_outputs_are_pure_colors_without_layout_or_font_inputs() {
        // StatePaint 恰好只有三个颜色字段：背景、前景、焦点环（解构在编译期约束字段集合）。
        // paint_state 的输入只有权重、表面类型、前景 token 与主题快照——没有长度、矩形、字体或文本内容，
        // 所以状态层在结构上不可能改变布局、字体形状或选中内容位置。
        let theme = repository_theme(ThemeProfile::Light);
        let snapshot = theme.snapshot();
        let weights = StateWeights {
            hover: 1.0,
            pressed: 0.25,
            selected: 1.0,
            disabled: 0.0,
            focus_visible: 1.0,
        };
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);
        let first = paint_state(weights, surface, tokens::TEXT_PRIMARY, snapshot);
        let second = paint_state(weights, surface, tokens::TEXT_PRIMARY, snapshot);
        assert_eq!(first, second, "相同输入得到逐分量相同的颜色输出（纯函数）");
        let StatePaint {
            background,
            foreground,
            focus_ring,
        } = second;
        assert_eq!(background, first.background);
        assert_eq!(foreground, first.foreground);
        assert_eq!(focus_ring, first.focus_ring);

        // 状态与权重是纯值：只由事件与属性决定，不携带几何或字体数据。
        let mut state = InteractionState::new();
        for event in [
            InteractionEvent::PointerEnter,
            InteractionEvent::PointerPress,
            InteractionEvent::SetSelected(true),
            InteractionEvent::FocusGained(FocusSource::Keyboard),
            InteractionEvent::SetInvalid(true),
        ] {
            state.apply(event);
        }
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
    }
