#![allow(clippy::float_cmp, clippy::too_many_lines, clippy::doc_markdown)]
//! 动效运行时集成测试：真实主题的时长/曲线 token、ManualClock 推进、完成/中断/重定向、减少动态效果、
//! 标准过渡目录与无全局状态。

use std::sync::Arc;
use std::time::Duration;

use gelv_theme::ThemeProfile;
use gelv_ui::testing;
use gelv_ui::{
    Clock, DurationRole, EasingRole, Interpolate, ManualClock, ReducedMotion, StandardTransition,
    Theme, Track, TransitionRuntime, TransitionStatus, TransitionTiming, TransitionTokens,
};

/// 真实仓库主题（`themes/` 四 profile 之一；动效 token 不随 profile 变化，但走真实 prepare）。
fn theme() -> Theme {
    testing::repository_theme(ThemeProfile::Light).expect("真实主题可准备")
}

/// 用注入的 ManualClock 创建 f64 运行器，返回时钟句柄供测试推进。
fn runtime_with(
    theme: &Theme,
    reduced_motion: ReducedMotion,
) -> (TransitionRuntime<f64>, Arc<ManualClock>) {
    let clock = Arc::new(ManualClock::new());
    let runtime = TransitionRuntime::new(theme, clock.clone(), reduced_motion);
    (runtime, clock)
}

/// 浮点近似断言（线性插值与同一曲线的采样值误差远小于 1e-9）。
fn approx(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected}, got {actual}"
    );
}

/// 测试用不透明值类型：证明运行器不绑定具体数值类型，插值规则留在值类型一侧。
#[derive(Debug, Clone, Copy, PartialEq)]
struct Offset {
    x: f64,
    y: f64,
}

impl Interpolate for Offset {
    fn interpolate(from: &Self, to: &Self, progress: f64) -> Self {
        Self {
            x: from.x + (to.x - from.x) * progress,
            y: from.y + (to.y - from.y) * progress,
        }
    }
}

#[test]
fn transition_tokens_resolve_theme_durations_and_curves() {
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    assert_eq!(
        tokens,
        TransitionTokens::from_theme(&theme),
        "解析是确定性的"
    );
    assert_eq!(
        tokens,
        runtime_with(&theme, ReducedMotion::Full).0.tokens().clone()
    );

    // 时长：每个角色的标准 token 值与运行器解析结果一致（单位从毫秒换成 std Duration）。
    for role in DurationRole::ALL {
        let expected_ms = theme.snapshot().get(role.token()).ms();
        approx(tokens.duration(role).as_secs_f64() * 1000.0, expected_ms);
        let expected_key = format!("motion.duration.{}", role.name());
        assert_eq!(role.token().key(), expected_key);
    }
    // `instant` 角色语义上是零时长。
    assert_eq!(tokens.duration(DurationRole::Instant), Duration::ZERO);
    assert!(!tokens.duration(DurationRole::Fast).is_zero());
    assert!(tokens.duration(DurationRole::Fast) <= tokens.duration(DurationRole::Deliberate));

    // 缓动：运行器曲线与主题 Easing token 的四个控制参数逐项一致。
    for role in EasingRole::ALL {
        let easing = theme.snapshot().get(role.token());
        let curve = tokens.easing(role);
        assert_eq!(
            curve.control_points(),
            [easing.x1(), easing.y1(), easing.x2(), easing.y2()],
            "{} 的控制参数来自主题 token",
            role.name()
        );
        let expected_key = format!("motion.easing.{}", role.name());
        assert_eq!(role.token().key(), expected_key);
        approx(tokens.sample(role, 0.5), curve.sample(0.5));
    }
}

#[test]
fn theme_curves_sample_deterministically_with_exact_endpoints_and_bounds() {
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    for role in EasingRole::ALL {
        let curve = tokens.easing(role);
        // 端点精确。
        assert_eq!(tokens.sample(role, 0.0), 0.0, "{} at 0", role.name());
        assert_eq!(tokens.sample(role, 1.0), 1.0, "{} at 1", role.name());
        // 越界与非有限输入夹到端点，不 panic。
        assert_eq!(tokens.sample(role, -1.0), 0.0);
        assert_eq!(tokens.sample(role, 2.0), 1.0);
        assert_eq!(tokens.sample(role, f64::NAN), 0.0);
        assert_eq!(tokens.sample(role, f64::INFINITY), 1.0);
        assert_eq!(tokens.sample(role, f64::NEG_INFINITY), 0.0);
        // 主题曲线单调不减、重复采样逐位一致。
        let mut previous = 0.0_f64;
        for step in 1..=200 {
            let progress = f64::from(step) / 200.0;
            let current = tokens.sample(role, progress);
            assert!(
                current + 1e-12 >= previous,
                "{} 非单调 at {progress}",
                role.name()
            );
            assert_eq!(tokens.sample(role, progress).to_bits(), current.to_bits());
            assert!((0.0..=1.0).contains(&current), "{} 不越界", role.name());
            previous = current;
        }
        assert_eq!(tokens.sample(role, 1.0), 1.0);
        let _ = curve;
    }
    // 曲线语义：linear 恒等；enter 减速进入（中点高于线性）；exit 加速退出（中点低于线性）。
    approx(tokens.sample(EasingRole::Linear, 0.37), 0.37);
    assert!(tokens.sample(EasingRole::Enter, 0.5) > 0.5);
    assert!(tokens.sample(EasingRole::Standard, 0.5) > 0.5);
    assert!(tokens.sample(EasingRole::Exit, 0.5) < 0.5);
}

#[test]
fn manual_clock_drives_a_transition_to_completion_without_real_waiting() {
    let theme = theme();
    let (mut runtime, clock) = runtime_with(&theme, ReducedMotion::Full);
    let track = Track::new("state.hover.opacity");
    let timing = StandardTransition::Hover.timing();
    let fast = runtime.tokens().duration(DurationRole::Fast);
    assert!(!fast.is_zero());

    runtime.track(track, 0.0, 1.0, timing);
    let start = clock.now();
    assert_eq!(start, Duration::ZERO);
    assert_eq!(runtime.status(track), Some(TransitionStatus::Running));
    assert_eq!(runtime.value(track), Some(&0.0));
    assert_eq!(runtime.active_count(), 1);
    assert!(!runtime.is_idle());
    assert_eq!(runtime.next_deadline(), Some(start + fast));
    let view = runtime.transition(track).expect("刚建立的过渡有视图");
    assert_eq!(view.from, &0.0);
    assert_eq!(view.to, &1.0);
    assert_eq!(view.value, &0.0);
    assert_eq!(view.start, start);
    assert_eq!(view.duration, fast);
    assert_eq!(view.progress, 0.0);
    assert_eq!(view.eased, 0.0);
    assert_eq!(view.timing, timing);
    assert_eq!(view.status, TransitionStatus::Running);

    // 时钟推进但还没 tick：值不变，说明推进只由 tick 驱动。
    clock.advance(fast / 2);
    assert_eq!(runtime.value(track), Some(&0.0));
    runtime.tick(clock.now());
    let eased_half = runtime.tokens().sample(EasingRole::Standard, 0.5);
    approx(*runtime.value(track).expect("值存在"), eased_half);
    let view = runtime.transition(track).expect("运行中有视图");
    approx(view.progress, 0.5);
    approx(view.eased, eased_half);
    assert_eq!(runtime.status(track), Some(TransitionStatus::Running));
    assert_eq!(runtime.poll_completed().len(), 0, "未到点不发完成事件");

    // 推进到结束：精确落到目标值，完成事件只发一次，静止后没有待办帧。
    clock.advance(fast.checked_sub(fast / 2).expect("fast >= fast / 2"));
    runtime.tick(clock.now());
    assert_eq!(runtime.status(track), Some(TransitionStatus::Completed));
    assert_eq!(runtime.value(track), Some(&1.0));
    assert_eq!(runtime.active_count(), 0);
    assert!(runtime.is_idle());
    assert_eq!(runtime.next_deadline(), None);
    let view = runtime.transition(track).expect("完成后仍可查询");
    assert_eq!(view.progress, 1.0);
    assert_eq!(view.eased, 1.0);
    assert_eq!(view.value, &1.0);
    let events = runtime.poll_completed();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].track, track);
    assert_eq!(events[0].value, 1.0);
    assert_eq!(runtime.poll_completed().len(), 0, "完成事件至多一次");
    assert_eq!(runtime.pending_completion_count(), 0);
    // 完成后继续 tick 不产生重复事件。
    runtime.tick(clock.now() + fast);
    assert_eq!(runtime.poll_completed().len(), 0);
}

#[test]
fn progress_clamps_before_start_and_completes_at_the_end() {
    let theme = theme();
    let (mut runtime, clock) = runtime_with(&theme, ReducedMotion::Full);
    let track = Track::new("overlay.opacity");
    let timing = TransitionTiming::new(DurationRole::Fast, EasingRole::Linear);
    let fast = runtime.tokens().duration(DurationRole::Fast);
    clock.set(Duration::from_millis(10));
    runtime.track(track, 4.0, 10.0, timing);
    // 早于起点：按进度 0 处理，值停在起点。
    runtime.tick(Duration::from_millis(5));
    let view = runtime.transition(track).expect("视图");
    assert_eq!(view.progress, 0.0);
    assert_eq!(runtime.value(track), Some(&4.0));
    assert_eq!(view.start, Duration::from_millis(10));
    assert_eq!(
        runtime.next_deadline(),
        Some(Duration::from_millis(10) + fast)
    );
    // 中点。
    runtime.tick(Duration::from_millis(10) + fast / 2);
    approx(*runtime.value(track).expect("值"), 7.0);
    // 超过终点：精确落到目标值。
    runtime.tick(Duration::from_millis(10) + fast + Duration::from_millis(1));
    assert_eq!(runtime.status(track), Some(TransitionStatus::Completed));
    assert_eq!(runtime.value(track), Some(&10.0));
    assert_eq!(runtime.poll_completed().len(), 1);
}

#[test]
fn retarget_resumes_from_current_value_without_jump() {
    let theme = theme();
    let (mut runtime, clock) = runtime_with(&theme, ReducedMotion::Full);
    let track = Track::new("overlay.opacity");
    let timing = TransitionTiming::new(DurationRole::Fast, EasingRole::Linear);
    let fast = runtime.tokens().duration(DurationRole::Fast);
    runtime.track(track, 0.0, 100.0, timing);
    clock.advance(fast / 2);
    let first_tick = clock.now();
    runtime.tick(first_tick);
    let mid = *runtime.value(track).expect("值存在");
    approx(mid, 50.0);

    // 中途反向：从当前值 50 续接到 0，不允许先跳回 100 或 0。
    assert!(runtime.retarget(track, 0.0, timing));
    assert_eq!(runtime.value(track), Some(&mid), "retarget 本身不跳变");
    let view = runtime.transition(track).expect("视图");
    assert_eq!(view.from, &mid);
    assert_eq!(view.to, &0.0);
    assert_eq!(view.start, first_tick);
    assert_eq!(view.progress, 0.0);
    assert_eq!(view.status, TransitionStatus::Running);
    assert_eq!(runtime.active_count(), 1, "同一 track 只有一段活动过渡");
    assert_eq!(runtime.track_count(), 1);
    assert!(
        runtime.poll_completed().is_empty(),
        "被替换的旧过渡不产生完成事件"
    );

    // 反向运行 10%：50 → 45。
    clock.advance(Duration::from_millis(9));
    runtime.tick(clock.now());
    approx(*runtime.value(track).expect("值存在"), 45.0);

    // 快速连续改目标：每次从当前值续接，最终准确到达最新目标，只产生最后一次完成事件。
    assert!(runtime.retarget(track, 100.0, timing));
    clock.advance(fast / 2);
    runtime.tick(clock.now());
    assert!(runtime.retarget(track, 0.0, timing));
    clock.advance(fast);
    runtime.tick(clock.now());
    assert_eq!(runtime.status(track), Some(TransitionStatus::Completed));
    assert_eq!(runtime.value(track), Some(&0.0));
    let events = runtime.poll_completed();
    assert_eq!(events.len(), 1, "只有最后一段过渡完成");
    assert_eq!(events[0].track, track);
    assert_eq!(events[0].value, 0.0);
    assert_eq!(runtime.active_count(), 0);
    assert!(runtime.is_idle());

    // 没有条目的 track 不能 retarget（必须先 track 给起点）。
    assert!(!runtime.retarget(Track::new("unknown.track"), 1.0, timing));
    assert_eq!(runtime.track_count(), 1);
}

#[test]
fn replacing_a_track_and_cancelling_freeze_values_without_old_callbacks() {
    let theme = theme();
    let (mut runtime, clock) = runtime_with(&theme, ReducedMotion::Full);
    let timing = TransitionTiming::new(DurationRole::Fast, EasingRole::Linear);
    let fast = runtime.tokens().duration(DurationRole::Fast);
    let track = Track::new("overlay.opacity");

    // 替换语义：同 track 再 track 一次，旧过渡被静默取消，新过渡从显式 from 开始。
    runtime.track(track, 0.0, 100.0, timing);
    clock.advance(Duration::from_millis(30));
    runtime.tick(clock.now());
    runtime.track(track, 10.0, 20.0, timing);
    assert_eq!(runtime.track_count(), 1);
    assert_eq!(runtime.active_count(), 1);
    assert_eq!(runtime.status(track), Some(TransitionStatus::Running));
    assert_eq!(runtime.value(track), Some(&10.0));
    let view = runtime.transition(track).expect("视图");
    assert_eq!(view.from, &10.0);
    assert_eq!(view.to, &20.0);
    assert!(
        runtime.poll_completed().is_empty(),
        "被替换的旧过渡没有完成事件"
    );
    clock.advance(fast);
    runtime.tick(clock.now());
    assert_eq!(runtime.value(track), Some(&20.0));
    let events = runtime.poll_completed();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].value, 20.0);
    assert!(!runtime.cancel(track), "已完成的过渡不能再取消");

    // 取消：冻结当前值、不产生完成事件、不再占用帧。
    let second = Track::new("state.pressed.opacity");
    runtime.track(second, 0.0, 1.0, timing);
    clock.advance(fast / 2);
    runtime.tick(clock.now());
    let before_cancel = *runtime.value(second).expect("值存在");
    approx(before_cancel, 0.5);
    assert!(runtime.cancel(second));
    assert_eq!(runtime.status(second), Some(TransitionStatus::Cancelled));
    assert_eq!(runtime.value(second), Some(&before_cancel));
    assert_eq!(runtime.active_count(), 0);
    assert!(runtime.is_idle());
    assert_eq!(runtime.next_deadline(), None);
    clock.advance(fast);
    runtime.tick(clock.now());
    assert_eq!(runtime.value(second), Some(&before_cancel), "取消后冻结");
    assert!(
        runtime.poll_completed().is_empty(),
        "被取消的过渡不产生完成事件"
    );
    assert!(!runtime.cancel(second), "已取消的过渡不重复取消");
    assert!(!runtime.cancel(Track::new("missing.track")));

    // 取消后 retarget：从冻结值平滑续接到新目标，完成后才产生一次新事件。
    assert!(runtime.retarget(second, 1.0, timing));
    let view = runtime.transition(second).expect("视图");
    assert_eq!(view.from, &before_cancel);
    assert_eq!(view.status, TransitionStatus::Running);
    assert_eq!(runtime.value(second), Some(&before_cancel));
    clock.advance(fast);
    runtime.tick(clock.now());
    assert_eq!(runtime.status(second), Some(TransitionStatus::Completed));
    assert_eq!(runtime.value(second), Some(&1.0));
    let events = runtime.poll_completed();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].track, second);
    assert_eq!(events[0].value, 1.0);
}

#[test]
fn removing_a_track_drops_pending_completions_and_clear_empties_everything() {
    let theme = theme();
    let (mut runtime, clock) = runtime_with(&theme, ReducedMotion::Full);
    let timing = TransitionTiming::new(DurationRole::Fast, EasingRole::Linear);
    let fast = runtime.tokens().duration(DurationRole::Fast);
    let track = Track::new("toast.opacity");

    // 已完成但尚未 poll 的过渡：remove（组件卸载）后事件被丢弃，不回调已卸载对象。
    runtime.track(track, 0.0, 1.0, timing);
    clock.advance(fast);
    runtime.tick(clock.now());
    assert_eq!(runtime.pending_completion_count(), 1);
    assert_eq!(runtime.remove(track), Some(1.0));
    assert_eq!(runtime.status(track), None);
    assert_eq!(runtime.value(track), None);
    assert!(
        runtime.poll_completed().is_empty(),
        "已卸载 track 的完成事件被丢弃"
    );
    assert_eq!(runtime.track_count(), 0);

    // 运行中的过渡 remove：先按当前时间取当前值再移除，不产生完成事件。
    runtime.track(track, 0.0, 10.0, timing);
    clock.advance(fast / 2);
    runtime.tick(clock.now());
    let current = runtime.remove(track).expect("条目存在");
    approx(current, 5.0);
    assert_eq!(runtime.poll_completed().len(), 0);
    assert_eq!(runtime.remove(track), None);

    // clear：清空全部 track 与待取事件。
    runtime.track(Track::new("a.opacity"), 0.0, 1.0, timing);
    runtime.track(Track::new("b.opacity"), 0.0, 1.0, timing);
    clock.advance(fast);
    runtime.tick(clock.now());
    assert_eq!(runtime.pending_completion_count(), 2);
    runtime.clear();
    assert_eq!(runtime.track_count(), 0);
    assert_eq!(runtime.pending_completion_count(), 0);
    assert_eq!(runtime.poll_completed().len(), 0);
    assert!(runtime.is_idle());
    assert_eq!(runtime.next_deadline(), None);
}

#[test]
fn reduced_motion_completes_transitions_immediately() {
    let theme = theme();
    let (mut runtime, clock) = runtime_with(&theme, ReducedMotion::Reduced);
    assert_eq!(runtime.reduced_motion(), ReducedMotion::Reduced);
    let track = Track::new("overlay.opacity");
    let timing = StandardTransition::OverlayEnter.timing();
    assert!(!runtime.tokens().duration(timing.duration()).is_zero());

    clock.advance(Duration::from_millis(5));
    runtime.track(track, 0.0, 1.0, timing);
    // 减少动态效果：立即到达目标、零时长、不请求帧。
    assert_eq!(runtime.status(track), Some(TransitionStatus::Completed));
    assert_eq!(runtime.value(track), Some(&1.0));
    assert_eq!(runtime.active_count(), 0);
    assert!(runtime.is_idle());
    assert_eq!(runtime.next_deadline(), None);
    let view = runtime.transition(track).expect("视图");
    assert_eq!(view.duration, Duration::ZERO);
    assert_eq!(view.start, Duration::from_millis(5));
    assert_eq!(view.timing, timing, "视图仍记录请求的时长/缓动角色");
    assert_eq!(view.progress, 1.0);
    assert_eq!(view.eased, 1.0);
    let events = runtime.poll_completed();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].value, 1.0);

    // 减少动态效果下 retarget 同样立即落到新目标。
    assert!(runtime.retarget(track, 0.25, timing));
    assert_eq!(runtime.status(track), Some(TransitionStatus::Completed));
    assert_eq!(runtime.value(track), Some(&0.25));
    assert_eq!(runtime.poll_completed().len(), 1);
    runtime.tick(clock.now() + Duration::from_secs(10));
    assert_eq!(runtime.poll_completed().len(), 0);
}

#[test]
fn enabling_reduced_motion_mid_flight_snaps_running_transitions() {
    let theme = theme();
    let (mut runtime, clock) = runtime_with(&theme, ReducedMotion::Full);
    let a = Track::new("overlay.opacity");
    let b = Track::new("toast.opacity");
    runtime.track(a, 0.0, 1.0, StandardTransition::OverlayEnter.timing());
    runtime.track(b, 1.0, 0.0, StandardTransition::ToastExit.timing());
    let normal = runtime.tokens().duration(DurationRole::Normal);
    clock.advance(normal / 2);
    runtime.tick(clock.now());
    assert_eq!(runtime.active_count(), 2);
    let partial = *runtime.value(a).expect("值存在");
    assert!(partial > 0.0 && partial < 1.0);
    assert_eq!(runtime.poll_completed().len(), 0);

    runtime.set_reduced_motion(ReducedMotion::Reduced);
    assert_eq!(runtime.reduced_motion(), ReducedMotion::Reduced);
    assert_eq!(runtime.active_count(), 0);
    assert!(runtime.is_idle());
    assert_eq!(runtime.next_deadline(), None);
    assert_eq!(runtime.value(a), Some(&1.0));
    assert_eq!(runtime.value(b), Some(&0.0));
    assert_eq!(runtime.status(a), Some(TransitionStatus::Completed));
    assert_eq!(runtime.status(b), Some(TransitionStatus::Completed));
    // 进行中的过渡各入队一次完成事件，按 track 顺序（BTreeMap 键序）稳定输出。
    let events = runtime.poll_completed();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].track, a);
    assert_eq!(events[0].value, 1.0);
    assert_eq!(events[1].track, b);
    assert_eq!(events[1].value, 0.0);
    clock.advance(normal);
    runtime.tick(clock.now());
    assert_eq!(runtime.poll_completed().len(), 0, "立即完成不重复入队");

    // 切回 Full：之后新建的过渡正常按主题时长运行。
    runtime.set_reduced_motion(ReducedMotion::Full);
    runtime.track(a, 0.0, 1.0, StandardTransition::Hover.timing());
    assert_eq!(runtime.status(a), Some(TransitionStatus::Running));
    assert_eq!(runtime.active_count(), 1);
    let fast = runtime.tokens().duration(DurationRole::Fast);
    clock.advance(fast / 2);
    runtime.tick(clock.now());
    let mid = *runtime.value(a).expect("值存在");
    assert!(mid > 0.0 && mid < 1.0);
}

#[test]
fn focus_ring_is_immediate_and_overlay_enter_exit_use_catalog_tokens() {
    let theme = theme();
    let (mut runtime, clock) = runtime_with(&theme, ReducedMotion::Full);
    // 焦点环：即时显示，不延迟焦点、不产生活动帧。
    let ring = Track::new("state.focus.ring.opacity");
    runtime.track(ring, 0.0, 1.0, StandardTransition::FocusRing.timing());
    assert_eq!(runtime.status(ring), Some(TransitionStatus::Completed));
    assert_eq!(runtime.value(ring), Some(&1.0));
    assert!(runtime.is_idle());
    assert_eq!(runtime.poll_completed().len(), 1);

    // 浮层进入：normal + enter；中点采样与主题曲线一致。
    let overlay = Track::new("overlay.opacity");
    let enter_timing = StandardTransition::OverlayEnter.timing();
    let normal = runtime.tokens().duration(DurationRole::Normal);
    runtime.track(overlay, 0.0, 1.0, enter_timing);
    assert_eq!(runtime.transition(overlay).expect("视图").duration, normal);
    clock.advance(normal / 4);
    runtime.tick(clock.now());
    approx(
        *runtime.value(overlay).expect("值存在"),
        runtime.tokens().sample(EasingRole::Enter, 0.25),
    );

    // 中途关闭：retarget 到 OverlayExit（fast + exit），从当前值续接并在 fast 后完成。
    let current = *runtime.value(overlay).expect("值存在");
    let exit_timing = StandardTransition::OverlayExit.timing();
    let fast = runtime.tokens().duration(DurationRole::Fast);
    assert!(runtime.retarget(overlay, 0.0, exit_timing));
    let view = runtime.transition(overlay).expect("视图");
    assert_eq!(view.from, &current);
    assert_eq!(view.duration, fast);
    assert_eq!(view.timing, exit_timing);
    clock.advance(fast);
    runtime.tick(clock.now());
    assert_eq!(runtime.status(overlay), Some(TransitionStatus::Completed));
    assert_eq!(runtime.value(overlay), Some(&0.0));
    let events = runtime.poll_completed();
    assert_eq!(events.len(), 1, "进入被替换不产生完成事件，只有退场完成");
    assert_eq!(events[0].track, overlay);
    assert_eq!(events[0].value, 0.0);
}

#[test]
fn next_deadline_tracks_the_earliest_running_transition() {
    let theme = theme();
    let (mut runtime, clock) = runtime_with(&theme, ReducedMotion::Full);
    let fast_track = Track::new("state.hover.opacity");
    let normal_track = Track::new("overlay.opacity");
    let fast = runtime.tokens().duration(DurationRole::Fast);
    let normal = runtime.tokens().duration(DurationRole::Normal);
    assert!(fast < normal);
    runtime.track(
        fast_track,
        0.0,
        1.0,
        TransitionTiming::new(DurationRole::Fast, EasingRole::Linear),
    );
    runtime.track(
        normal_track,
        0.0,
        1.0,
        TransitionTiming::new(DurationRole::Normal, EasingRole::Linear),
    );
    assert_eq!(runtime.next_deadline(), Some(fast));
    clock.advance(fast);
    runtime.tick(clock.now());
    assert_eq!(
        runtime.status(fast_track),
        Some(TransitionStatus::Completed)
    );
    assert_eq!(
        runtime.status(normal_track),
        Some(TransitionStatus::Running)
    );
    assert_eq!(runtime.next_deadline(), Some(normal));
    clock.advance(normal.checked_sub(fast).expect("normal > fast"));
    runtime.tick(clock.now());
    assert_eq!(runtime.active_count(), 0);
    assert_eq!(runtime.next_deadline(), None);
    assert_eq!(runtime.poll_completed().len(), 2);
}

#[test]
fn two_runtimes_are_independent_and_consume_the_clock_as_a_trait_object() {
    let theme = theme();
    let first_clock = Arc::new(ManualClock::new());
    let other_clock = Arc::new(ManualClock::new());
    let first_clock_handle: Arc<dyn Clock + Send + Sync> = first_clock.clone();
    let other_clock_handle: Arc<dyn Clock + Send + Sync> = other_clock.clone();
    let mut a = TransitionRuntime::<f64>::new(&theme, first_clock_handle, ReducedMotion::Full);
    let mut b = TransitionRuntime::<f64>::new(&theme, other_clock_handle, ReducedMotion::Full);
    let track = Track::new("overlay.opacity");
    let timing = TransitionTiming::new(DurationRole::Fast, EasingRole::Linear);
    let fast = a.tokens().duration(DurationRole::Fast);

    a.track(track, 0.0, 1.0, timing);
    b.track(track, 0.0, 10.0, timing);
    // 同名 track 在两个运行器里互不影响：只推进 A 的时钟，B 保持未推进。
    first_clock.advance(fast / 2);
    a.tick(first_clock.now());
    approx(*a.value(track).expect("值存在"), 0.5);
    assert_eq!(b.status(track), Some(TransitionStatus::Running));
    assert_eq!(b.value(track), Some(&0.0));
    assert_eq!(other_clock.now(), Duration::ZERO);
    // 改 B 的减少动态效果不影响 A。
    b.set_reduced_motion(ReducedMotion::Reduced);
    assert_eq!(a.reduced_motion(), ReducedMotion::Full);
    assert_eq!(a.active_count(), 1);
    assert_eq!(b.value(track), Some(&10.0));
    // 时钟也可作为 `&dyn Clock` 使用（运行器内部持有的是 trait object）。
    let dynamic: &dyn Clock = first_clock.as_ref();
    assert_eq!(dynamic.now(), first_clock.now());
    // 两个运行器各自完成、各自拉取事件。
    first_clock.advance(fast / 2);
    a.tick(first_clock.now());
    other_clock.advance(fast);
    b.tick(other_clock.now());
    assert_eq!(a.value(track), Some(&1.0));
    assert_eq!(b.value(track), Some(&10.0));
    let events_a = a.poll_completed();
    let events_b = b.poll_completed();
    assert_eq!(events_a.len(), 1);
    assert_eq!(events_a[0].value, 1.0);
    assert_eq!(events_b.len(), 1);
    assert_eq!(events_b[0].value, 10.0);
}

#[test]
fn custom_value_types_can_use_the_runtime_with_their_own_interpolation() {
    let theme = theme();
    let clock = Arc::new(ManualClock::new());
    let mut runtime = TransitionRuntime::<Offset>::new(&theme, clock.clone(), ReducedMotion::Full);
    let track = Track::new("overlay.offset");
    let timing = TransitionTiming::new(DurationRole::Fast, EasingRole::Linear);
    let fast = runtime.tokens().duration(DurationRole::Fast);
    runtime.track(
        track,
        Offset { x: 0.0, y: 0.0 },
        Offset { x: 10.0, y: 20.0 },
        timing,
    );
    clock.advance(fast / 2);
    runtime.tick(clock.now());
    assert_eq!(runtime.value(track), Some(&Offset { x: 5.0, y: 10.0 }));
    clock.advance(fast / 2);
    runtime.tick(clock.now());
    assert_eq!(runtime.value(track), Some(&Offset { x: 10.0, y: 20.0 }));
    let events = runtime.poll_completed();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].value, Offset { x: 10.0, y: 20.0 });
}

#[test]
fn standard_catalog_resolves_against_real_theme_tokens() {
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    for entry in StandardTransition::ALL {
        let timing = entry.timing();
        let duration = tokens.duration(timing.duration());
        let expected_ms = theme.snapshot().get(timing.duration().token()).ms();
        approx(duration.as_secs_f64() * 1000.0, expected_ms);
        // 目录里每个角色都能在主题里解析成对应曲线。
        let _curve = tokens.easing(timing.easing());
    }
    assert_eq!(
        tokens.duration(StandardTransition::FocusRing.timing().duration()),
        Duration::ZERO
    );
    assert!(StandardTransition::ProgressLoop.loops());
    assert!(StandardTransition::OverlayEnter.spatial());
    assert!(StandardTransition::ToastExit.spatial());
    assert!(!StandardTransition::Hover.spatial());
    assert!(!StandardTransition::ScrollbarFade.spatial());
    assert!(!StandardTransition::Hover.loops());
}
