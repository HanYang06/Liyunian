#[allow(clippy::wildcard_imports)]
use super::*;

    #[test]
    fn accent_surface_uses_group_roles_for_hover_and_pressed() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let surface = StateSurface::Accent;
            let on_color = tokens::TEXT_ONACCENT;
            let accent = resolve(snapshot, tokens::ACCENT_DEFAULT);

            let resting = paint_state(StateWeights::default(), surface, on_color, snapshot);
            assert_eq!(resting.background, accent);
            assert_eq!(resting.foreground, resolve(snapshot, tokens::TEXT_ONACCENT));
            assert!(resting.focus_ring.is_none());

            let hovered = paint_state(
                StateWeights {
                    hover: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(hovered.background, resolve(snapshot, tokens::ACCENT_HOVER));

            let pressed = paint_state(
                StateWeights {
                    pressed: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(
                pressed.background,
                resolve(snapshot, tokens::ACCENT_PRESSED)
            );

            // pressed 覆盖 hover：同时按下时用 pressed 角色。
            let both = paint_state(
                StateWeights {
                    hover: 1.0,
                    pressed: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(both.background, resolve(snapshot, tokens::ACCENT_PRESSED));

            // selected 用共享状态层（语义组没有 selected 角色）：先选中底色再叠。
            let selected = paint_state(
                StateWeights {
                    selected: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_color(
                selected.background,
                resolve(snapshot, tokens::STATE_SELECTED).over(accent),
            );
            // selected + hover：实色 hover 角色在选中层之上，落回 accent.hover。
            let selected_hover = paint_state(
                StateWeights {
                    selected: 1.0,
                    hover: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(
                selected_hover.background,
                resolve(snapshot, tokens::ACCENT_HOVER)
            );

            // disabled：交叉淡出到 color.bg.disabled，前景交叉淡出到 color.text.disabled。
            let disabled = paint_state(
                StateWeights {
                    disabled: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(disabled.background, resolve(snapshot, tokens::BG_DISABLED));
            assert_eq!(
                disabled.foreground,
                resolve(snapshot, tokens::TEXT_DISABLED)
            );

            // disabled 半程：底色与前景都按权重混合。
            let half = paint_state(
                StateWeights {
                    disabled: 0.5,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_color(
                half.background,
                scaled(snapshot, tokens::BG_DISABLED, 0.5).over(accent),
            );
            assert_color(
                half.foreground,
                scaled(snapshot, tokens::TEXT_DISABLED, 0.5)
                    .over(resolve(snapshot, tokens::TEXT_ONACCENT)),
            );
        }
    }

    #[test]
    fn danger_surface_uses_group_roles_for_hover_and_pressed() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let surface = StateSurface::Danger;
            let on_color = tokens::DANGER_ON;
            let danger = resolve(snapshot, tokens::DANGER_DEFAULT);

            let resting = paint_state(StateWeights::default(), surface, on_color, snapshot);
            assert_eq!(resting.background, danger);
            assert_eq!(resting.foreground, resolve(snapshot, tokens::DANGER_ON));

            let hovered = paint_state(
                StateWeights {
                    hover: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(hovered.background, resolve(snapshot, tokens::DANGER_HOVER));

            let pressed = paint_state(
                StateWeights {
                    pressed: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(
                pressed.background,
                resolve(snapshot, tokens::DANGER_PRESSED)
            );

            let both = paint_state(
                StateWeights {
                    hover: 1.0,
                    pressed: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(both.background, resolve(snapshot, tokens::DANGER_PRESSED));

            let selected = paint_state(
                StateWeights {
                    selected: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_color(
                selected.background,
                resolve(snapshot, tokens::STATE_SELECTED).over(danger),
            );
            let selected_hover = paint_state(
                StateWeights {
                    selected: 1.0,
                    hover: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(
                selected_hover.background,
                resolve(snapshot, tokens::DANGER_HOVER)
            );

            let disabled = paint_state(
                StateWeights {
                    disabled: 1.0,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_eq!(disabled.background, resolve(snapshot, tokens::BG_DISABLED));
            assert_eq!(
                disabled.foreground,
                resolve(snapshot, tokens::TEXT_DISABLED)
            );

            let half = paint_state(
                StateWeights {
                    disabled: 0.5,
                    ..StateWeights::default()
                },
                surface,
                on_color,
                snapshot,
            );
            assert_color(
                half.background,
                scaled(snapshot, tokens::BG_DISABLED, 0.5).over(danger),
            );
            assert_color(
                half.foreground,
                scaled(snapshot, tokens::TEXT_DISABLED, 0.5)
                    .over(resolve(snapshot, tokens::DANGER_ON)),
            );
        }
    }

    #[test]
    fn focus_ring_is_independent_of_hover_and_pressed() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let base = resolve(snapshot, tokens::BG_SURFACE);
            let surface = StateSurface::Neutral(tokens::BG_SURFACE);
            let resting = paint_state(
                StateWeights::default(),
                surface,
                tokens::TEXT_SECONDARY,
                snapshot,
            );
            let ring = resolve(snapshot, tokens::FOCUS_RING);

            // focus_visible 单独出现：背景/前景不变，焦点环为 focus.ring。
            let focused = paint_state(
                StateWeights {
                    focus_visible: 1.0,
                    ..StateWeights::default()
                },
                surface,
                tokens::TEXT_SECONDARY,
                snapshot,
            );
            assert_eq!(focused.background, resting.background);
            assert_eq!(focused.foreground, resting.foreground);
            assert_eq!(focused.focus_ring, Some(ring));

            // hover 不会盖掉焦点环，也不改变焦点环颜色。
            let hovered = paint_state(
                StateWeights {
                    hover: 1.0,
                    focus_visible: 1.0,
                    ..StateWeights::default()
                },
                surface,
                tokens::TEXT_SECONDARY,
                snapshot,
            );
            assert_eq!(hovered.focus_ring, Some(ring));
            assert_color(
                hovered.background,
                resolve(snapshot, tokens::STATE_HOVER).over(base),
            );

            // 按下同样独立。
            let pressed = paint_state(
                StateWeights {
                    pressed: 1.0,
                    focus_visible: 1.0,
                    ..StateWeights::default()
                },
                surface,
                tokens::TEXT_SECONDARY,
                snapshot,
            );
            assert_eq!(pressed.focus_ring, Some(ring));

            // 权重为 0 时没有焦点环；部分权重按 alpha 缩放。
            assert!(resting.focus_ring.is_none());
            let partial = paint_state(
                StateWeights {
                    focus_visible: 0.5,
                    ..StateWeights::default()
                },
                surface,
                tokens::TEXT_SECONDARY,
                snapshot,
            );
            assert_color(
                partial.focus_ring.expect("部分权重仍应返回焦点环"),
                scaled(snapshot, tokens::FOCUS_RING, 0.5),
            );
            // 焦点环不影响填充与前景。
            assert_eq!(partial.background, resting.background);
            assert_eq!(partial.foreground, resting.foreground);
        }
    }

    #[test]
    fn loading_and_invalid_do_not_add_shared_state_layers() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let surface = StateSurface::Neutral(tokens::BG_SURFACE);
            let mut plain = InteractionState::new();
            plain.apply(InteractionEvent::PointerEnter);
            let mut loading = plain;
            loading.apply(InteractionEvent::SetLoading(true));
            let mut invalid = plain;
            invalid.apply(InteractionEvent::SetInvalid(true));
            let mut both = loading;
            both.apply(InteractionEvent::SetInvalid(true));
            let paint_plain = paint_state(
                StateWeights::from_state(&plain),
                surface,
                tokens::TEXT_PRIMARY,
                snapshot,
            );
            for state in [loading, invalid, both] {
                assert_eq!(
                    StateWeights::from_state(&state),
                    StateWeights::from_state(&plain),
                    "loading/invalid 不产生共享状态层权重"
                );
                assert_eq!(
                    paint_state(
                        StateWeights::from_state(&state),
                        surface,
                        tokens::TEXT_PRIMARY,
                        snapshot
                    ),
                    paint_plain,
                    "loading/invalid 不改变共享状态层颜色（由组件自己用进度/危险语义表达）"
                );
            }
        }
    }

    #[test]
    fn neutral_state_color_contrast_meets_profile_thresholds() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let surface = StateSurface::Neutral(tokens::BG_SURFACE);
            let text_threshold = if is_high(profile) { 7.0 } else { 4.5 };
            let graphic_threshold = if is_high(profile) { 4.5 } else { 3.0 };

            let combos: [(&str, StateWeights, Token<Color>); 8] = [
                ("default", StateWeights::default(), tokens::TEXT_PRIMARY),
                (
                    "hover",
                    StateWeights {
                        hover: 1.0,
                        ..StateWeights::default()
                    },
                    tokens::TEXT_PRIMARY,
                ),
                (
                    "pressed",
                    StateWeights {
                        pressed: 1.0,
                        ..StateWeights::default()
                    },
                    tokens::TEXT_PRIMARY,
                ),
                (
                    "selected",
                    StateWeights {
                        selected: 1.0,
                        ..StateWeights::default()
                    },
                    tokens::TEXT_PRIMARY,
                ),
                (
                    "selected+hover",
                    StateWeights {
                        selected: 1.0,
                        hover: 1.0,
                        ..StateWeights::default()
                    },
                    tokens::TEXT_PRIMARY,
                ),
                (
                    "selected+pressed",
                    StateWeights {
                        selected: 1.0,
                        pressed: 1.0,
                        ..StateWeights::default()
                    },
                    tokens::TEXT_PRIMARY,
                ),
                (
                    "muted on selected+hover",
                    StateWeights {
                        selected: 1.0,
                        hover: 1.0,
                        ..StateWeights::default()
                    },
                    tokens::TEXT_MUTED,
                ),
                (
                    "muted on selected+pressed",
                    StateWeights {
                        selected: 1.0,
                        pressed: 1.0,
                        ..StateWeights::default()
                    },
                    tokens::TEXT_MUTED,
                ),
            ];
            for (name, weights, foreground) in combos {
                let paint = paint_state(weights, surface, foreground, snapshot);
                let ratio = Srgb::contrast_ratio(paint.foreground, paint.background);
                assert!(
                    ratio >= text_threshold,
                    "{profile} {name}: 文本对比度 {ratio:.2} 低于 {text_threshold}:1"
                );
            }

            // 焦点环与相邻表面（表面底色与画布）都要可区分。
            for (name, backdrop) in [
                ("surface", resolve(snapshot, tokens::BG_SURFACE)),
                ("canvas", resolve(snapshot, tokens::BG_CANVAS)),
            ] {
                let ratio = Srgb::contrast_ratio(resolve(snapshot, tokens::FOCUS_RING), backdrop);
                assert!(
                    ratio >= graphic_threshold,
                    "{profile} 焦点环对 {name} 对比度 {ratio:.2} 低于 {graphic_threshold}:1"
                );
            }
        }
    }

    #[test]
    fn accent_danger_and_disabled_contrast_meets_profile_thresholds() {
        for profile in PROFILES {
            let theme = repository_theme(profile);
            let snapshot = theme.snapshot();
            let text_threshold = if is_high(profile) { 7.0 } else { 4.5 };
            let disabled_threshold = if is_high(profile) { 4.5 } else { 3.0 };

            for (surface, on_color) in [
                (StateSurface::Accent, tokens::TEXT_ONACCENT),
                (StateSurface::Danger, tokens::DANGER_ON),
            ] {
                for weights in [
                    StateWeights::default(),
                    StateWeights {
                        hover: 1.0,
                        ..StateWeights::default()
                    },
                    StateWeights {
                        pressed: 1.0,
                        ..StateWeights::default()
                    },
                    StateWeights {
                        selected: 1.0,
                        ..StateWeights::default()
                    },
                    StateWeights {
                        selected: 1.0,
                        hover: 1.0,
                        ..StateWeights::default()
                    },
                    StateWeights {
                        selected: 1.0,
                        pressed: 1.0,
                        ..StateWeights::default()
                    },
                ] {
                    let paint = paint_state(weights, surface, on_color, snapshot);
                    let ratio = Srgb::contrast_ratio(paint.foreground, paint.background);
                    assert!(
                        ratio >= text_threshold,
                        "{profile} {surface:?} {weights:?}: 前景对比度 {ratio:.2} 低于 {text_threshold}:1"
                    );
                }
                // 禁用：前景 text.disabled 落在 bg.disabled 上。
                let disabled = paint_state(
                    StateWeights {
                        disabled: 1.0,
                        ..StateWeights::default()
                    },
                    surface,
                    on_color,
                    snapshot,
                );
                let ratio = Srgb::contrast_ratio(disabled.foreground, disabled.background);
                assert!(
                    ratio >= disabled_threshold,
                    "{profile} {surface:?} disabled 对比度 {ratio:.2} 低于 {disabled_threshold}:1"
                );
            }

            // 中性表面禁用：text.disabled 落在 state.disabled 叠底色上（含选中 + 禁用），仍要读得清。
            let neutral = StateSurface::Neutral(tokens::BG_SURFACE);
            for weights in [
                StateWeights {
                    disabled: 1.0,
                    ..StateWeights::default()
                },
                StateWeights {
                    selected: 1.0,
                    disabled: 1.0,
                    ..StateWeights::default()
                },
            ] {
                let paint = paint_state(weights, neutral, tokens::TEXT_PRIMARY, snapshot);
                let ratio = Srgb::contrast_ratio(paint.foreground, paint.background);
                assert!(
                    ratio >= disabled_threshold,
                    "{profile} 中性禁用 {weights:?}: 对比度 {ratio:.2} 低于 {disabled_threshold}:1"
                );
            }
        }
    }

    #[test]
    fn fresh_layer_is_idle_with_zero_weights() {
        let theme = repository_theme(ThemeProfile::Light);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        assert_eq!(layer.weights(), StateWeights::default());
        assert!(layer.is_idle());
        assert!(layer.next_deadline().is_none());
        assert_eq!(layer.state(), &InteractionState::new());
        let paint = layer.paint(
            StateSurface::Neutral(tokens::BG_SURFACE),
            tokens::TEXT_PRIMARY,
            theme.snapshot(),
        );
        assert_eq!(
            paint.background,
            resolve(theme.snapshot(), tokens::BG_SURFACE)
        );
        // 推进时钟不会产生任何过渡：静止时不需要 tick。
        clock.advance(Duration::from_millis(500));
        tick_to_clock(&mut layer, &clock);
        assert!(layer.is_idle());
        assert_eq!(layer.weights(), StateWeights::default());
        assert!(layer.next_deadline().is_none());
    }

    #[test]
    fn hover_weight_follows_fast_standard_transition_with_a_manual_clock() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);

        let entered = layer.apply(InteractionEvent::PointerEnter);
        assert_eq!(entered, accepted_changed());
        assert!(layer.state().hovered());
        // 状态语义立即成立；权重刚从 0 起步，还没到第一个 tick。
        assert_eq!(layer.weights().hover, 0.0);
        assert!(!layer.is_idle());
        assert_eq!(layer.next_deadline(), Some(fast));

        // 只推进一半：标准缓动在 0.5 进度的采样值。
        clock.advance(fast / 2);
        tick_to_clock(&mut layer, &clock);
        let expected = tokens.sample(EasingRole::Standard, 0.5);
        close(layer.weights().hover, expected);
        assert!(layer.weights().hover > 0.5, "标准缓动前半段应明显推进");
        assert!(!layer.is_idle());
        assert_eq!(layer.next_deadline(), Some(fast));

        // 到点：精确落到 1.0，空闲无 deadline，完成事件已被内部拉取掉。
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        close(layer.weights().hover, 1.0);
        assert!(layer.is_idle());
        assert!(layer.next_deadline().is_none());
        assert_eq!(layer.runtime.pending_completion_count(), 0);
        assert_eq!(layer.runtime.active_count(), 0);

        // 过渡完成后权重保持在目标；重复进入不重启过渡。
        let repeated = layer.apply(InteractionEvent::PointerEnter);
        assert_eq!(repeated, accepted_unchanged());
        assert!(layer.is_idle());
        close(layer.weights().hover, 1.0);
    }

    #[test]
    fn focus_ring_is_immediate_and_independent_of_hover() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        let focused = layer.apply(InteractionEvent::FocusGained(FocusSource::Keyboard));
        assert_eq!(focused, accepted_changed());
        // FocusRing 是 instant：不需要 tick，权重立即为 1，且没有活动过渡或 deadline。
        close(layer.weights().focus_visible, 1.0);
        assert!(layer.is_idle());
        assert!(layer.next_deadline().is_none());
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_eq!(
            paint.focus_ring,
            Some(resolve(snapshot, tokens::FOCUS_RING))
        );
        assert_eq!(paint.background, resolve(snapshot, tokens::BG_SURFACE));
        assert_eq!(
            layer.runtime.pending_completion_count(),
            0,
            "FocusRing 的立即完成事件已被内部拉取"
        );

        // 指针焦点不显示焦点环；键盘输入把它提升为可见，同样立即。
        let lost = layer.apply(InteractionEvent::FocusLost);
        assert!(lost.changed);
        assert_eq!(layer.weights().focus_visible, 0.0);
        assert!(
            layer
                .paint(surface, tokens::TEXT_PRIMARY, snapshot)
                .focus_ring
                .is_none()
        );
        layer.apply(InteractionEvent::FocusGained(FocusSource::Pointer));
        assert!(layer.state().focused());
        assert!(!layer.state().focus_visible());
        assert_eq!(layer.weights().focus_visible, 0.0);
        assert!(
            layer
                .paint(surface, tokens::TEXT_PRIMARY, snapshot)
                .focus_ring
                .is_none()
        );
        layer.apply(InteractionEvent::KeyInput);
        close(layer.weights().focus_visible, 1.0);
        assert!(layer.is_idle());
        assert_eq!(
            layer
                .paint(surface, tokens::TEXT_PRIMARY, snapshot)
                .focus_ring,
            Some(resolve(snapshot, tokens::FOCUS_RING))
        );

        // hover 与焦点可见同时存在：焦点环不被 hover 颜色盖掉，填充是 hover 层。
        layer.apply(InteractionEvent::PointerEnter);
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_eq!(
            paint.focus_ring,
            Some(resolve(snapshot, tokens::FOCUS_RING))
        );
        assert_color(
            paint.background,
            resolve(snapshot, tokens::STATE_HOVER).over(resolve(snapshot, tokens::BG_SURFACE)),
        );
    }

    #[test]
    fn press_while_hovered_animates_pressed_and_suppresses_hover_in_paint() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let eased_half = tokens.sample(EasingRole::Standard, 0.5);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let base = resolve(snapshot, tokens::BG_SURFACE);
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        layer.apply(InteractionEvent::PointerEnter);
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        close(layer.weights().hover, 1.0);
        assert!(layer.is_idle());

        // 悬停中按下：pressed 从 0 过渡到 1，hover track 目标不变、权重保持 1。
        let pressed = layer.apply(InteractionEvent::PointerPress);
        assert_eq!(pressed, accepted_changed());
        assert!(layer.state().pressed());
        close(layer.weights().hover, 1.0);
        assert_eq!(layer.weights().pressed, 0.0);
        assert!(!layer.is_idle());

        clock.advance(fast / 2);
        tick_to_clock(&mut layer, &clock);
        // 按下进行到一半：悬停层在 paint 里的有效权重是 1 - pressed，随 pressed 升起而淡出。
        let pressed_weight = layer.weights().pressed;
        close(pressed_weight, eased_half);
        close(layer.weights().hover, 1.0);
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        let expected = scaled(snapshot, tokens::STATE_PRESSED, pressed_weight)
            .over(scaled(snapshot, tokens::STATE_HOVER, 1.0 - pressed_weight).over(base));
        assert_color(paint.background, expected);

        // 到点：pressed 权重 1，paint 里只剩 pressed 层（hover 有效权重为 0）。
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        close(layer.weights().pressed, 1.0);
        close(layer.weights().hover, 1.0);
        assert!(layer.is_idle());
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_color(
            paint.background,
            resolve(snapshot, tokens::STATE_PRESSED).over(base),
        );
    }

    #[test]
    fn release_retargets_pressed_from_its_current_value_without_jumping() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let eased_half = tokens.sample(EasingRole::Standard, 0.5);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let base = resolve(snapshot, tokens::BG_SURFACE);
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        // 悬停 → 按下 → 走到一半（按下从 t=fast 开始；再走 fast/2）。
        layer.apply(InteractionEvent::PointerEnter);
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        layer.apply(InteractionEvent::PointerPress);
        clock.advance(fast / 2);
        tick_to_clock(&mut layer, &clock);
        close(layer.weights().pressed, eased_half);

        // 半程松开：pressed 从当前值（eased_half）平滑降到 0，不跳回 1 也不瞬间清零。
        let released = layer.apply(InteractionEvent::PointerRelease);
        assert_eq!(released, accepted_changed());
        assert!(!layer.state().pressed());
        close(layer.weights().pressed, eased_half);
        assert!(!layer.is_idle());

        // 再走一半：从 eased_half 向 0 走标准缓动的 0.5 进度。
        clock.advance(fast / 2);
        tick_to_clock(&mut layer, &clock);
        let expected = eased_half * (1.0 - eased_half);
        close(layer.weights().pressed, expected);
        assert!(layer.weights().pressed > 0.0 && layer.weights().pressed < eased_half);
        // 松开过程中悬停层随 pressed 淡出而恢复。
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        let expected_background = scaled(snapshot, tokens::STATE_PRESSED, expected)
            .over(scaled(snapshot, tokens::STATE_HOVER, 1.0 - expected).over(base));
        assert_color(paint.background, expected_background);

        // 走完：pressed 精确为 0，只剩悬停层，空闲。
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert_eq!(layer.weights().pressed, 0.0);
        close(layer.weights().hover, 1.0);
        assert!(layer.is_idle());
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_color(
            paint.background,
            resolve(snapshot, tokens::STATE_HOVER).over(base),
        );
    }

    #[test]
    fn selected_transition_persists_and_coexists_with_hover() {
        let theme = repository_theme(ThemeProfile::Light);
        let tokens = TransitionTokens::from_theme(&theme);
        let fast = tokens.duration(DurationRole::Fast);
        let (mut layer, clock) = layer(&theme, ReducedMotion::Full);
        let snapshot = theme.snapshot();
        let base = resolve(snapshot, tokens::BG_SURFACE);
        let surface = StateSurface::Neutral(tokens::BG_SURFACE);

        let selected = layer.apply(InteractionEvent::SetSelected(true));
        assert_eq!(selected, accepted_changed());
        assert!(layer.state().selected());
        assert_eq!(layer.weights().selected, 0.0);
        assert!(!layer.is_idle());
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        close(layer.weights().selected, 1.0);
        assert!(layer.is_idle());
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_color(
            paint.background,
            resolve(snapshot, tokens::STATE_SELECTED).over(base),
        );

        // 选中的行被悬停：selected 保持 1，再过渡出悬停层。
        layer.apply(InteractionEvent::PointerEnter);
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        close(layer.weights().selected, 1.0);
        close(layer.weights().hover, 1.0);
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_color(
            paint.background,
            resolve(snapshot, tokens::STATE_HOVER)
                .over(resolve(snapshot, tokens::STATE_SELECTED).over(base)),
        );
        // 指针离开：只淡出悬停层，选中保持。
        layer.apply(InteractionEvent::PointerLeave);
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert_eq!(layer.weights().hover, 0.0);
        close(layer.weights().selected, 1.0);
        assert!(layer.state().selected());
        // 取消选中：selected 从 1 过渡回 0，同刻不跳变。
        layer.apply(InteractionEvent::SetSelected(false));
        close(layer.weights().selected, 1.0);
        clock.advance(fast);
        tick_to_clock(&mut layer, &clock);
        assert_eq!(layer.weights().selected, 0.0);
        assert!(layer.is_idle());
        let paint = layer.paint(surface, tokens::TEXT_PRIMARY, snapshot);
        assert_eq!(paint.background, base);
    }

    #[test]
    fn rapid_enter_leave_at_the_same_instant_stays_idle() {
        let theme = repository_theme(ThemeProfile::Light);
        let (mut layer, _clock) = layer(&theme, ReducedMotion::Full);
        layer.apply(InteractionEvent::PointerEnter);
        assert!(!layer.is_idle());
        // 同一时刻立刻离开：当前值（0）已等于新目标（0），取消为静止，不制造零变化的活动过渡。
        let left = layer.apply(InteractionEvent::PointerLeave);
        assert!(left.changed);
        assert!(layer.is_idle());
        assert!(layer.next_deadline().is_none());
        assert_eq!(layer.weights().hover, 0.0);
        assert_eq!(
            layer.runtime.status(HOVER_TRACK),
            Some(TransitionStatus::Cancelled)
        );
        // 之后再进入仍从当前值 0 正常过渡到 1。
        layer.apply(InteractionEvent::PointerEnter);
        assert!(!layer.is_idle());
        assert_eq!(
            layer.runtime.status(HOVER_TRACK),
            Some(TransitionStatus::Running)
        );
    }

