    #![allow(clippy::float_cmp)]

#[allow(clippy::wildcard_imports)]
    use super::*;
    use crate::time::ManualClock;

    /// 构造测试用曲线（绕过主题，直接给四个控制参数）。
    fn curve(x1: f64, y1: f64, x2: f64, y2: f64) -> EasingCurve {
        EasingCurve { x1, y1, x2, y2 }
    }

    /// 浮点近似断言（误差小于 1e-6，足够覆盖 64 次二分的求值精度与参考值截断）。
    fn close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "expected {expected}, got {actual}"
        );
    }

    /// 用自定义时长/曲线构造运行器，便于测试零时长与极大时长边界。
    fn runtime_with(
        durations: [Duration; 5],
        curves: [EasingCurve; 4],
        reduced_motion: ReducedMotion,
    ) -> (TransitionRuntime<f64>, Arc<ManualClock>) {
        let clock = Arc::new(ManualClock::new());
        let runtime = TransitionRuntime::from_tokens(
            TransitionTokens { durations, curves },
            clock.clone(),
            reduced_motion,
        );
        (runtime, clock)
    }

    #[test]
    fn linear_curve_is_identity_and_clamps_out_of_range() {
        let linear = curve(0.0, 0.0, 1.0, 1.0);
        for step in 0..=100 {
            let progress = f64::from(step) / 100.0;
            close(linear.sample(progress), progress);
        }
        assert_eq!(linear.sample(0.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(linear.sample(1.0).to_bits(), 1.0_f64.to_bits());
        assert_eq!(linear.sample(-2.0), 0.0);
        assert_eq!(linear.sample(2.0), 1.0);
        assert_eq!(linear.sample(f64::NEG_INFINITY), 0.0);
        assert_eq!(linear.sample(f64::INFINITY), 1.0);
        assert_eq!(linear.sample(f64::NAN), 0.0);
    }

    #[test]
    fn cubic_bezier_samples_match_known_reference_values() {
        let standard = curve(0.2, 0.0, 0.0, 1.0);
        for (progress, expected) in [
            (0.1, 0.156_250_000),
            (0.25, 0.607_220_362),
            (0.5, 0.877_833_605),
            (0.75, 0.975_480_068),
            (0.9, 0.996_459_041),
        ] {
            close(standard.sample(progress), expected);
        }
        let enter = curve(0.0, 0.0, 0.2, 1.0);
        for (progress, expected) in [
            (0.1, 0.303_847_577),
            (0.25, 0.577_572_928),
            (0.5, 0.839_245_058),
            (0.75, 0.964_216_366),
            (0.9, 0.994_601_418),
        ] {
            close(enter.sample(progress), expected);
        }
        let exit = curve(0.4, 0.0, 1.0, 1.0);
        for (progress, expected) in [
            (0.1, 0.018_372_884),
            (0.25, 0.098_626_561),
            (0.5, 0.324_814_611),
            (0.75, 0.630_085_317),
            (0.9, 0.843_750_000),
        ] {
            close(exit.sample(progress), expected);
        }
        close(curve(0.0, 0.0, 0.0, 1.0).sample(0.125), 0.5);
        close(curve(0.0, 0.0, 0.0, 1.0).sample(0.001), 0.028);
    }

    #[test]
    fn curve_direction_matches_the_design_descriptions() {
        assert!(curve(0.0, 0.0, 0.2, 1.0).sample(0.5) > 0.5);
        assert!(curve(0.4, 0.0, 1.0, 1.0).sample(0.5) < 0.5);
        assert!(curve(0.2, 0.0, 0.0, 1.0).sample(0.5) > 0.5);
    }

    #[test]
    fn curve_is_monotonic_and_deterministic_on_theme_curves() {
        for shape in [
            curve(0.2, 0.0, 0.0, 1.0),
            curve(0.0, 0.0, 0.2, 1.0),
            curve(0.4, 0.0, 1.0, 1.0),
            curve(0.0, 0.0, 1.0, 1.0),
        ] {
            let mut previous = shape.sample(0.0);
            assert_eq!(previous.to_bits(), 0.0_f64.to_bits());
            for step in 1..=1000 {
                let progress = f64::from(step) / 1000.0;
                let current = shape.sample(progress);
                assert!(
                    current + 1e-12 >= previous,
                    "curve must be non-decreasing at {progress}: {previous} -> {current}"
                );
                assert_eq!(shape.sample(progress).to_bits(), current.to_bits());
                previous = current;
            }
            assert_eq!(previous.to_bits(), 1.0_f64.to_bits());
            assert_eq!(shape.control_points().len(), 4);
        }
    }

    #[test]
    fn overshooting_curve_is_not_clamped() {
        let overshoot = curve(0.2, 1.6, 0.8, -0.6);
        close(overshoot.sample(0.5), 0.5);
        close(overshoot.sample(0.25), 0.617_975_308);
        assert!(overshoot.sample(0.25) > 0.5);
        assert_eq!(overshoot.sample(0.0), 0.0);
        assert_eq!(overshoot.sample(1.0), 1.0);
    }

    #[test]
    fn duration_conversion_handles_zero_invalid_and_overflow_values() {
        assert_eq!(duration_from_ms(0.0), Duration::ZERO);
        assert_eq!(duration_from_ms(-5.0), Duration::ZERO);
        assert_eq!(duration_from_ms(f64::NAN), Duration::ZERO);
        assert_eq!(duration_from_ms(f64::INFINITY), Duration::ZERO);
        assert_eq!(duration_from_ms(f64::NEG_INFINITY), Duration::ZERO);
        assert_eq!(duration_from_ms(90.0), Duration::from_millis(90));
        assert_eq!(duration_from_ms(150.5), Duration::from_micros(150_500));
        assert_eq!(duration_from_ms(f64::MAX), Duration::MAX);
    }

    #[test]
    fn duration_and_easing_roles_map_to_standard_token_keys() {
        let durations = [
            (DurationRole::Instant, "instant", "motion.duration.instant"),
            (DurationRole::Fast, "fast", "motion.duration.fast"),
            (DurationRole::Normal, "normal", "motion.duration.normal"),
            (DurationRole::Slow, "slow", "motion.duration.slow"),
            (
                DurationRole::Deliberate,
                "deliberate",
                "motion.duration.deliberate",
            ),
        ];
        assert_eq!(DurationRole::ALL.len(), durations.len());
        for (index, (role, name, key)) in durations.into_iter().enumerate() {
            assert_eq!(DurationRole::ALL[index], role);
            assert_eq!(role.name(), name);
            assert_eq!(role.token().key(), key);
            assert_eq!(role.index(), index);
        }
        let easings = [
            (EasingRole::Standard, "standard", "motion.easing.standard"),
            (EasingRole::Enter, "enter", "motion.easing.enter"),
            (EasingRole::Exit, "exit", "motion.easing.exit"),
            (EasingRole::Linear, "linear", "motion.easing.linear"),
        ];
        assert_eq!(EasingRole::ALL.len(), easings.len());
        for (index, (role, name, key)) in easings.into_iter().enumerate() {
            assert_eq!(EasingRole::ALL[index], role);
            assert_eq!(role.name(), name);
            assert_eq!(role.token().key(), key);
            assert_eq!(role.index(), index);
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn standard_catalog_matches_motion_doc_entries() {
        let expected = [
            (
                StandardTransition::Hover,
                "hover",
                DurationRole::Fast,
                EasingRole::Standard,
                false,
                false,
            ),
            (
                StandardTransition::Pressed,
                "pressed",
                DurationRole::Fast,
                EasingRole::Standard,
                false,
                false,
            ),
            (
                StandardTransition::Selected,
                "selected",
                DurationRole::Fast,
                EasingRole::Standard,
                false,
                false,
            ),
            (
                StandardTransition::Disabled,
                "disabled",
                DurationRole::Fast,
                EasingRole::Standard,
                false,
                false,
            ),
            (
                StandardTransition::FocusRing,
                "focus-ring",
                DurationRole::Instant,
                EasingRole::Linear,
                false,
                false,
            ),
            (
                StandardTransition::OverlayEnter,
                "overlay-enter",
                DurationRole::Normal,
                EasingRole::Enter,
                true,
                false,
            ),
            (
                StandardTransition::OverlayExit,
                "overlay-exit",
                DurationRole::Fast,
                EasingRole::Exit,
                true,
                false,
            ),
            (
                StandardTransition::TooltipEnter,
                "tooltip-enter",
                DurationRole::Normal,
                EasingRole::Enter,
                true,
                false,
            ),
            (
                StandardTransition::TooltipHide,
                "tooltip-hide",
                DurationRole::Fast,
                EasingRole::Exit,
                true,
                false,
            ),
            (
                StandardTransition::ToastEnter,
                "toast-enter",
                DurationRole::Normal,
                EasingRole::Enter,
                true,
                false,
            ),
            (
                StandardTransition::ToastExit,
                "toast-exit",
                DurationRole::Fast,
                EasingRole::Exit,
                true,
                false,
            ),
            (
                StandardTransition::ScrollbarFade,
                "scrollbar-fade",
                DurationRole::Fast,
                EasingRole::Exit,
                false,
                false,
            ),
            (
                StandardTransition::ScrollTo,
                "scroll-to",
                DurationRole::Deliberate,
                EasingRole::Standard,
                true,
                false,
            ),
            (
                StandardTransition::ProgressLoop,
                "progress-loop",
                DurationRole::Slow,
                EasingRole::Linear,
                true,
                true,
            ),
            (
                StandardTransition::LayoutResize,
                "layout-resize",
                DurationRole::Deliberate,
                EasingRole::Standard,
                true,
                false,
            ),
        ];
        assert_eq!(StandardTransition::ALL.len(), expected.len());
        let mut names: Vec<&str> = Vec::new();
        for (index, (entry, name, duration, easing, spatial, loops)) in
            expected.into_iter().enumerate()
        {
            assert_eq!(StandardTransition::ALL[index], entry);
            assert_eq!(entry.name(), name);
            assert_eq!(entry.to_string(), name);
            assert_eq!(
                entry.timing(),
                TransitionTiming::new(duration, easing),
                "{name}"
            );
            assert_eq!(entry.timing().duration(), duration);
            assert_eq!(entry.timing().easing(), easing);
            assert_eq!(entry.spatial(), spatial, "{name}");
            assert_eq!(entry.loops(), loops, "{name}");
            names.push(name);
        }
        names.sort_unstable();
        names.dedup();
        assert_eq!(
            names.len(),
            StandardTransition::ALL.len(),
            "条目名称不得重复"
        );
    }

    #[test]
    fn reduced_motion_names_and_flags_are_stable() {
        assert_eq!(ReducedMotion::from_flag(false), ReducedMotion::Full);
        assert_eq!(ReducedMotion::from_flag(true), ReducedMotion::Reduced);
        assert!(!ReducedMotion::Full.is_reduced());
        assert!(ReducedMotion::Reduced.is_reduced());
        assert_eq!(ReducedMotion::Full.name(), "full");
        assert_eq!(ReducedMotion::Reduced.name(), "reduced");
        assert_eq!(TransitionStatus::Running.name(), "running");
        assert_eq!(TransitionStatus::Completed.name(), "completed");
        assert_eq!(TransitionStatus::Cancelled.name(), "cancelled");
        assert!(TransitionStatus::Running.is_running());
        assert!(!TransitionStatus::Completed.is_running());
        assert!(TransitionStatus::Cancelled.is_finished());
        assert_eq!(Track::new("overlay.opacity").name(), "overlay.opacity");
        assert_eq!(Track::new("overlay.opacity").to_string(), "overlay.opacity");
    }

    #[test]
    fn float_interpolation_hits_exact_endpoints() {
        assert_eq!(f64::interpolate(&2.0, &10.0, 0.0), 2.0);
        assert_eq!(f64::interpolate(&2.0, &10.0, 1.0), 10.0);
        assert_eq!(f64::interpolate(&2.0, &10.0, 0.25), 4.0);
        assert_eq!(f32::interpolate(&2.0, &10.0, 0.0), 2.0);
        assert_eq!(f32::interpolate(&2.0, &10.0, 1.0), 10.0);
        assert_eq!(f32::interpolate(&2.0, &10.0, 0.25), 4.0);
        assert_eq!(f64::interpolate(&0.0, &10.0, 1.5), 15.0);
    }

    #[test]
    fn zero_duration_completes_immediately_without_active_frames() {
        let linear = curve(0.0, 0.0, 1.0, 1.0);
        let (mut runtime, _clock) =
            runtime_with([Duration::ZERO; 5], [linear; 4], ReducedMotion::Full);
        let track = Track::new("overlay.opacity");
        runtime.track(track, 0.0, 1.0, StandardTransition::OverlayEnter.timing());
        assert_eq!(runtime.status(track), Some(TransitionStatus::Completed));
        assert_eq!(runtime.value(track), Some(&1.0));
        assert_eq!(runtime.active_count(), 0);
        assert!(runtime.is_idle());
        assert_eq!(runtime.next_deadline(), None);
        let view = runtime.transition(track).expect("entry exists");
        assert_eq!(view.duration, Duration::ZERO);
        assert_eq!(view.progress, 1.0);
        assert_eq!(view.eased, 1.0);
        assert_eq!(view.start, Duration::ZERO);
        let events = runtime.poll_completed();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].track, track);
        assert_eq!(events[0].value, 1.0);
        runtime.tick(Duration::from_millis(500));
        assert_eq!(runtime.poll_completed().len(), 0);
    }

    #[test]
    fn huge_duration_saturates_deadline_and_completes_at_the_end() {
        let linear = curve(0.0, 0.0, 1.0, 1.0);
        let (mut runtime, _clock) =
            runtime_with([Duration::MAX; 5], [linear; 4], ReducedMotion::Full);
        let track = Track::new("progress.value");
        runtime.track(
            track,
            0.0,
            1.0,
            TransitionTiming::new(DurationRole::Normal, EasingRole::Linear),
        );
        assert_eq!(runtime.status(track), Some(TransitionStatus::Running));
        assert_eq!(runtime.next_deadline(), Some(Duration::MAX));
        runtime.tick(Duration::MAX);
        assert_eq!(runtime.status(track), Some(TransitionStatus::Completed));
        assert_eq!(runtime.value(track), Some(&1.0));
        assert_eq!(runtime.poll_completed().len(), 1);
        runtime.tick(Duration::MAX);
        assert_eq!(runtime.poll_completed().len(), 0);
    }
