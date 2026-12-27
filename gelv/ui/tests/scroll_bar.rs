#![allow(clippy::float_cmp, clippy::too_many_lines, clippy::doc_markdown)]
//! Overlay 滚动条纯模型集成测试：几何/命中、最小可拖动 thumb、轨道按页、thumb 拖动（指针捕获语义）、
//! 自动显隐与 ScrollbarFade 淡出（注入时钟 + 真实 TransitionTokens + 减少动态效果）。

use std::time::Duration;

use gelv_theme::ThemeProfile;
use gelv_ui::geometry::{Point, Rect, Size};
use gelv_ui::scroll::{ScrollBarOrientation, ScrollBarPart, ScrollBarPressOutcome};
use gelv_ui::testing;
use gelv_ui::{
    ReducedMotion, ScrollAxis, ScrollBarVisibility, ScrollState, StandardTransition, Theme,
    TransitionTokens,
};

/// 真实仓库主题（themes/ 四 profile 之一）。
fn theme() -> Theme {
    testing::repository_theme(ThemeProfile::Light).expect("真实主题可准备")
}

/// 浮点近似断言。
fn approx(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected}, got {actual}"
    );
}

/// 经典纵向场景：视口 100x200、内容 100x1000（max y = 800）。
fn vertical_state() -> ScrollState {
    let state = ScrollState::new();
    state.set_metrics(Size::new(100.0, 200.0), Size::new(100.0, 1000.0));
    state
}

/// overlay 纵向轨道：贴视口右缘的 10x200 命中区。
fn vertical_track() -> Rect {
    Rect::new(90.0, 0.0, 10.0, 200.0)
}

/// 毫秒时间点。
fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

#[test]
fn geometry_maps_offset_to_thumb_and_respects_minimum_length() {
    let state = vertical_state();
    assert_eq!(state.max_offset(), Point::new(0.0, 800.0));
    let geometry = state
        .scrollbar_geometry(ScrollBarOrientation::Vertical, vertical_track(), 24.0)
        .expect("可滚动轴必须有几何");
    assert_eq!(geometry.orientation, ScrollBarOrientation::Vertical);
    assert_eq!(geometry.track, vertical_track());
    approx(geometry.track_length, 200.0);
    // 视口/内容 = 200/1000 = 0.2 → 200 × 0.2 = 40 ≥ 最小可拖动长度 24。
    approx(geometry.thumb_length, 40.0);
    approx(geometry.min_thumb_length, 24.0);
    approx(geometry.thumb.origin.y, 0.0);
    assert_eq!(geometry.thumb.size, Size::new(10.0, 40.0));
    assert_eq!(
        geometry.hit_test(Point::new(95.0, 10.0)),
        Some(ScrollBarPart::Thumb)
    );
    assert_eq!(
        geometry.hit_test(Point::new(95.0, 100.0)),
        Some(ScrollBarPart::Track)
    );
    assert_eq!(geometry.hit_test(Point::new(10.0, 10.0)), None);
    assert_eq!(geometry.hit_test(Point::new(95.0, 200.0)), None);
    // 偏移 400/800 → thumb 起点 (400/800) × (200 − 40) = 80。
    state.scroll_to(Point::new(0.0, 400.0));
    let geometry = state
        .scrollbar_geometry(ScrollBarOrientation::Vertical, vertical_track(), 24.0)
        .expect("几何");
    approx(geometry.thumb.origin.y, 80.0);
    // 底部：thumb 贴轨道底部（80 + 160 = 240? 不：160 + 40 = 200）。
    state.scroll_to(Point::new(0.0, 800.0));
    let geometry = state
        .scrollbar_geometry(ScrollBarOrientation::Vertical, vertical_track(), 24.0)
        .expect("几何");
    approx(geometry.thumb.origin.y, 160.0);
    approx(geometry.thumb.bottom(), 200.0);
    // 极小视口：比例算出的 thumb 只有 2dp，被夹到最小可拖动长度 24；到底时 thumb 仍贴轨道底。
    let tiny = ScrollState::new();
    tiny.set_metrics(Size::new(100.0, 10.0), Size::new(100.0, 1000.0));
    let geometry = tiny
        .scrollbar_geometry(ScrollBarOrientation::Vertical, vertical_track(), 24.0)
        .expect("几何");
    approx(geometry.thumb_length, 24.0);
    tiny.scroll_to(Point::new(0.0, 990.0));
    let geometry = tiny
        .scrollbar_geometry(ScrollBarOrientation::Vertical, vertical_track(), 24.0)
        .expect("几何");
    approx(geometry.thumb.origin.y, 176.0);
    approx(geometry.thumb.bottom(), 200.0);
    // 不可滚动轴与零长度轨道：没有几何。
    assert!(
        state
            .scrollbar_geometry(
                ScrollBarOrientation::Horizontal,
                Rect::new(0.0, 190.0, 100.0, 10.0),
                24.0
            )
            .is_none()
    );
    assert!(
        state
            .scrollbar_geometry(
                ScrollBarOrientation::Vertical,
                Rect::new(90.0, 0.0, 10.0, 0.0),
                24.0
            )
            .is_none()
    );
    // 不可滚动（内容不超过视口）的轴也没有滚动条。
    let short = ScrollState::new();
    short.set_metrics(Size::new(100.0, 200.0), Size::new(100.0, 100.0));
    assert!(
        short
            .scrollbar_geometry(ScrollBarOrientation::Vertical, vertical_track(), 24.0)
            .is_none()
    );
}

#[test]
fn horizontal_geometry_and_drag_mapping() {
    let state = ScrollState::new();
    state.set_axis(ScrollAxis::Both);
    state.set_metrics(Size::new(100.0, 100.0), Size::new(600.0, 100.0));
    assert_eq!(state.max_offset(), Point::new(500.0, 0.0));
    let track = Rect::new(0.0, 90.0, 100.0, 10.0);
    let geometry = state
        .scrollbar_geometry(ScrollBarOrientation::Horizontal, track, 24.0)
        .expect("横向可滚动");
    assert_eq!(geometry.orientation, ScrollBarOrientation::Horizontal);
    // 100 × (100/600) ≈ 16.67 → 夹到最小可拖动长度 24；可移动余量 100 − 24 = 76。
    approx(geometry.thumb_length, 24.0);
    approx(geometry.track_length, 100.0);
    assert_eq!(geometry.thumb.size, Size::new(24.0, 10.0));
    state.scroll_to(Point::new(250.0, 0.0));
    let geometry = state
        .scrollbar_geometry(ScrollBarOrientation::Horizontal, track, 24.0)
        .expect("几何");
    // 250/500 × 76 = 38。
    approx(geometry.thumb.origin.x, 38.0);
    assert_eq!(
        geometry.hit_test(Point::new(50.0, 95.0)),
        Some(ScrollBarPart::Thumb)
    );
    // 按下 thumb：抓取点相对 thumb 起点 12dp；拖到最右夹到 max x = 500。
    assert_eq!(
        state.scrollbar_press(&geometry, Point::new(50.0, 95.0)),
        ScrollBarPressOutcome::ThumbDragStarted
    );
    assert!(state.is_dragging_scrollbar());
    assert!(state.scrollbar_drag_to(Point::new(100.0, 95.0)));
    assert_eq!(state.offset(), Point::new(500.0, 0.0));
    // 拖出轨道左外侧：夹到 0（离开轨道继续）。
    assert!(state.scrollbar_drag_to(Point::new(-50.0, 95.0)));
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
    assert!(state.scrollbar_release());
    assert!(!state.is_dragging_scrollbar());
    // 拖动只改变拖动的轴：纵向偏移保持 0。
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
}

#[test]
fn track_click_pages_toward_click_and_stops_at_bounds() {
    let state = vertical_state();
    let geometry = |state: &ScrollState| {
        state
            .scrollbar_geometry(ScrollBarOrientation::Vertical, vertical_track(), 24.0)
            .expect("几何")
    };
    // 偏移 0：thumb 0..40；点下方轨道 → 向下滚一页（视口高度 200）。
    assert_eq!(
        state.scrollbar_press(&geometry(&state), Point::new(95.0, 150.0)),
        ScrollBarPressOutcome::TrackPage { changed: true }
    );
    assert_eq!(state.offset(), Point::new(0.0, 200.0));
    assert!(!state.is_dragging_scrollbar());
    // 偏移 200：thumb 40..80；再点下方 → 400。
    assert_eq!(
        state.scrollbar_press(&geometry(&state), Point::new(95.0, 150.0)),
        ScrollBarPressOutcome::TrackPage { changed: true }
    );
    assert_eq!(state.offset(), Point::new(0.0, 400.0));
    // 偏移 400：thumb 80..120；点上方（10 < 80）→ 向上滚一页回 200。
    assert_eq!(
        state.scrollbar_press(&geometry(&state), Point::new(95.0, 10.0)),
        ScrollBarPressOutcome::TrackPage { changed: true }
    );
    assert_eq!(state.offset(), Point::new(0.0, 200.0));
    // 偏移 200（thumb 40..80）：点上方轨道（10 < 40）→ 向上滚一页并夹到顶部 0；消费指针。
    state.scroll_to(Point::new(0.0, 200.0));
    let outcome = state.scrollbar_press(&geometry(&state), Point::new(95.0, 10.0));
    assert_eq!(outcome, ScrollBarPressOutcome::TrackPage { changed: true });
    assert!(outcome.consumes_pointer());
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
    // 在底部：thumb 贴轨道底部（160..200）；点 thumb 上方轨道 → 向上滚一页。
    state.scroll_to(Point::new(0.0, 800.0));
    let outcome = state.scrollbar_press(&geometry(&state), Point::new(95.0, 20.0));
    assert_eq!(outcome, ScrollBarPressOutcome::TrackPage { changed: true });
    assert_eq!(state.offset(), Point::new(0.0, 600.0));
    // 到底后按在 thumb 上（现在 thumb 158..198）是拖动而不是翻页。
    state.scroll_to(Point::new(0.0, 800.0));
    assert_eq!(
        state.scrollbar_press(&geometry(&state), Point::new(95.0, 190.0)),
        ScrollBarPressOutcome::ThumbDragStarted
    );
    assert!(state.scrollbar_release());
}

#[test]
fn thumb_drag_grabs_and_continues_outside_track_until_release() {
    let state = vertical_state();
    state.scroll_to(Point::new(0.0, 400.0));
    let track = vertical_track();
    let geometry = state
        .scrollbar_geometry(ScrollBarOrientation::Vertical, track, 24.0)
        .expect("几何");
    approx(geometry.thumb.origin.y, 80.0);
    // 按在 thumb 上（90 → 抓取点相对 thumb 起点 10dp）：开始拖动，本次按下不滚动。
    assert_eq!(
        state.scrollbar_press(&geometry, Point::new(95.0, 90.0)),
        ScrollBarPressOutcome::ThumbDragStarted
    );
    assert!(state.is_dragging_scrollbar());
    assert_eq!(state.offset(), Point::new(0.0, 400.0));
    // 拖到轨道顶部：thumb 起点夹到 0 → 偏移 0。
    assert!(state.scrollbar_drag_to(Point::new(95.0, 10.0)));
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
    // 拖到轨道下方很远（离开轨道继续）：夹到 1 → 偏移 800。
    assert!(state.scrollbar_drag_to(Point::new(95.0, 400.0)));
    assert_eq!(state.offset(), Point::new(0.0, 800.0));
    // 拖回中部：(90 − 10) / (200 − 40) = 0.5 → 偏移 400。
    assert!(state.scrollbar_drag_to(Point::new(95.0, 90.0)));
    assert_eq!(state.offset(), Point::new(0.0, 400.0));
    // 横向坐标在纵向拖动里被忽略。
    assert!(state.scrollbar_drag_to(Point::new(10.0, 95.0)));
    approx(state.offset().y, 425.0);
    // 松开：释放指针捕获；松开后的指针移动不再滚动。
    assert!(state.scrollbar_release());
    assert!(!state.is_dragging_scrollbar());
    assert!(!state.scrollbar_drag_to(Point::new(95.0, 0.0)));
    approx(state.offset().y, 425.0);
    assert!(!state.scrollbar_release());
    // 整个过程不改变内容/视口/最大范围（overlay 不改内容布局）。
    assert_eq!(state.viewport(), Size::new(100.0, 200.0));
    assert_eq!(state.content_size(), Size::new(100.0, 1000.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 800.0));
}

#[test]
fn locked_state_consumes_pointer_but_does_not_scroll() {
    let state = vertical_state();
    state.set_scroll_locked(true);
    let geometry = state
        .scrollbar_geometry(ScrollBarOrientation::Vertical, vertical_track(), 24.0)
        .expect("几何");
    // 按在轨道/thumb 上：Ignored（消费指针，但不滚动、不开始拖动）。
    let on_track = state.scrollbar_press(&geometry, Point::new(95.0, 150.0));
    assert_eq!(on_track, ScrollBarPressOutcome::Ignored);
    assert!(on_track.consumes_pointer());
    let on_thumb = state.scrollbar_press(&geometry, Point::new(95.0, 10.0));
    assert_eq!(on_thumb, ScrollBarPressOutcome::Ignored);
    assert!(!state.is_dragging_scrollbar());
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
    // 轨道外仍是 Outside（不消费指针：不属于滚动条区域）。
    let outside = state.scrollbar_press(&geometry, Point::new(5.0, 150.0));
    assert_eq!(outside, ScrollBarPressOutcome::Outside);
    assert!(!outside.consumes_pointer());
    // 解锁后 thumb 才能开始拖动。
    state.set_scroll_locked(false);
    assert_eq!(
        state.scrollbar_press(&geometry, Point::new(95.0, 10.0)),
        ScrollBarPressOutcome::ThumbDragStarted
    );
}

#[test]
fn scrollbar_visibility_and_presence_never_change_content_layout() {
    let state = vertical_state();
    state.scroll_to(Point::new(0.0, 120.0));
    let before = (
        state.viewport(),
        state.content_size(),
        state.max_offset(),
        state.offset(),
    );
    for visibility in [
        ScrollBarVisibility::Always,
        ScrollBarVisibility::Hidden,
        ScrollBarVisibility::Auto,
    ] {
        state.set_scrollbar_visibility(visibility);
        assert_eq!(state.scrollbar_visibility(), visibility);
        // 显隐/活动/指针靠近都不改视口、内容、最大范围与偏移（overlay 不占内容布局）。
        state.note_scrollbar_activity(ms(10));
        state.set_scrollbar_pointer_near(true, ms(20));
        state.set_scrollbar_pointer_near(false, ms(30));
        assert_eq!(
            (
                state.viewport(),
                state.content_size(),
                state.max_offset(),
                state.offset()
            ),
            before
        );
    }
    // Hidden 只隐藏视觉滚动条：滚轮/程序化滚动仍然有效。
    state.set_scrollbar_visibility(ScrollBarVisibility::Hidden);
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    state.note_scrollbar_activity(ms(0));
    state.set_scrollbar_pointer_near(true, ms(0));
    let presence = state.scrollbar_presence(ms(0), &tokens, ReducedMotion::Full);
    assert!(!presence.visible);
    assert_eq!(presence.opacity, 0.0);
    assert!(!presence.fading);
    assert_eq!(
        state.scroll_by(Point::new(0.0, 100.0)),
        Point::new(0.0, 0.0)
    );
    assert_eq!(state.offset(), Point::new(0.0, 220.0));
    // 几何使用调用方给的 overlay 轨道（即使轨道在视口之外），不改内容布局。
    let overlay = Rect::new(200.0, 0.0, 10.0, 200.0);
    let geometry = state
        .scrollbar_geometry(ScrollBarOrientation::Vertical, overlay, 24.0)
        .expect("几何");
    assert_eq!(geometry.track, overlay);
    assert_eq!(state.viewport(), Size::new(100.0, 200.0));
    assert_eq!(state.content_size(), Size::new(100.0, 1000.0));
}

#[test]
fn auto_presence_shows_on_activity_and_fades_with_scrollbarfade() {
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    let timing = StandardTransition::ScrollbarFade.timing();
    let fade = tokens.duration(timing.duration());
    assert_eq!(fade, ms(90), "ScrollbarFade 的 fast 时长（真实主题）");
    let state = vertical_state();
    let t0 = Duration::from_secs(10);
    // 从没有活动：Auto 隐藏。
    let hidden = state.scrollbar_presence(t0, &tokens, ReducedMotion::Full);
    assert!(!hidden.visible);
    assert_eq!(hidden.opacity, 0.0);
    assert!(!hidden.fading);
    // 记一次滚动活动：立即完全显示。
    state.note_scrollbar_activity(t0);
    let shown = state.scrollbar_presence(t0, &tokens, ReducedMotion::Full);
    assert!(shown.visible);
    assert_eq!(shown.opacity, 1.0);
    assert!(!shown.fading);
    // 空闲延迟内保持完全可见。
    let still = state.scrollbar_presence(t0 + ms(999), &tokens, ReducedMotion::Full);
    assert!(still.visible);
    assert_eq!(still.opacity, 1.0);
    assert!(!still.fading);
    // 空闲延迟之后进入 ScrollbarFade：进度 0 → 仍不透明但已在淡出。
    let start = state.scrollbar_presence(t0 + ms(1000), &tokens, ReducedMotion::Full);
    assert!(start.fading);
    assert!(start.visible);
    approx(start.opacity, 1.0);
    // 半程：按 exit 曲线从 1 降到 0。
    let eased = tokens.easing(timing.easing()).sample(0.5);
    let half = state.scrollbar_presence(t0 + ms(1000) + fade / 2, &tokens, ReducedMotion::Full);
    assert!(half.fading);
    assert!(half.visible);
    approx(half.opacity, 1.0 - eased);
    // 淡出结束：隐藏。
    let end = state.scrollbar_presence(t0 + ms(1000) + fade, &tokens, ReducedMotion::Full);
    assert!(!end.visible);
    assert_eq!(end.opacity, 0.0);
    assert!(!end.fading);
    // 新活动重新显示（空闲计时重置）。
    state.note_scrollbar_activity(t0 + ms(5000));
    assert!(
        state
            .scrollbar_presence(t0 + ms(5000), &tokens, ReducedMotion::Full)
            .visible
    );
    // 指针靠近期间恒显示（即使超过空闲延迟 + 淡出时长）。
    let near_at = Duration::from_secs(20);
    state.set_scrollbar_pointer_near(true, near_at);
    let near = state.scrollbar_presence(Duration::from_secs(60), &tokens, ReducedMotion::Full);
    assert!(near.visible);
    assert_eq!(near.opacity, 1.0);
    assert!(!near.fading);
    // 指针离开：从离开时刻重新计空闲，之后按 ScrollbarFade 淡出。
    state.set_scrollbar_pointer_near(false, Duration::from_secs(60));
    assert!(
        state
            .scrollbar_presence(
                Duration::from_secs(60) + ms(999),
                &tokens,
                ReducedMotion::Full
            )
            .visible
    );
    assert!(
        !state
            .scrollbar_presence(Duration::from_secs(61) + fade, &tokens, ReducedMotion::Full)
            .visible
    );
    // 时钟倒退（now 早于最后活动）：按空闲 0 处理，仍显示。
    state.note_scrollbar_activity(Duration::from_secs(100));
    assert!(
        state
            .scrollbar_presence(t0, &tokens, ReducedMotion::Full)
            .visible
    );
}

#[test]
fn reduced_motion_hides_immediately_after_idle() {
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    let state = vertical_state();
    let t0 = Duration::from_secs(5);
    state.note_scrollbar_activity(t0);
    // 空闲延迟内仍可见（减少动态效果不改变空闲语义）。
    assert!(
        state
            .scrollbar_presence(t0 + ms(999), &tokens, ReducedMotion::Reduced)
            .visible
    );
    // 空闲延迟一到：立即隐藏（淡出时长按 0），不进入 fading。
    let hidden = state.scrollbar_presence(t0 + ms(1000), &tokens, ReducedMotion::Reduced);
    assert!(!hidden.visible);
    assert_eq!(hidden.opacity, 0.0);
    assert!(!hidden.fading);
    // 新活动立即重新显示。
    state.note_scrollbar_activity(t0 + ms(1000));
    let shown = state.scrollbar_presence(t0 + ms(1000), &tokens, ReducedMotion::Reduced);
    assert!(shown.visible);
    assert_eq!(shown.opacity, 1.0);
}

#[test]
fn always_and_hidden_override_auto_rules() {
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    let state = vertical_state();
    let t0 = Duration::from_secs(1);
    // Always：无论有没有活动、多久之前，都完全显示。
    state.set_scrollbar_visibility(ScrollBarVisibility::Always);
    let presence = state.scrollbar_presence(t0, &tokens, ReducedMotion::Full);
    assert!(presence.visible);
    assert_eq!(presence.opacity, 1.0);
    assert!(!presence.fading);
    state.note_scrollbar_activity(t0);
    let later = state.scrollbar_presence(Duration::from_secs(3600), &tokens, ReducedMotion::Full);
    assert!(later.visible);
    assert_eq!(later.opacity, 1.0);
    // Hidden：即使刚活动、指针靠近也隐藏。
    state.set_scrollbar_visibility(ScrollBarVisibility::Hidden);
    state.note_scrollbar_activity(t0);
    state.set_scrollbar_pointer_near(true, t0);
    let hidden = state.scrollbar_presence(t0, &tokens, ReducedMotion::Full);
    assert!(!hidden.visible);
    assert_eq!(hidden.opacity, 0.0);
    assert!(!hidden.fading);
    // 切回 Auto：按最后活动时间恢复自动规则（活动时间 t0 早已过期 → 隐藏）。
    state.set_scrollbar_pointer_near(false, t0);
    state.set_scrollbar_visibility(ScrollBarVisibility::Auto);
    assert!(
        !state
            .scrollbar_presence(Duration::from_secs(3600), &tokens, ReducedMotion::Full)
            .visible
    );
    state.note_scrollbar_activity(Duration::from_secs(3600));
    assert!(
        state
            .scrollbar_presence(Duration::from_secs(3600), &tokens, ReducedMotion::Full)
            .visible
    );
}

#[test]
fn dragging_keeps_scrollbar_visible_and_thumb_press_interrupts_animation() {
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    let state = vertical_state();
    let t0 = Duration::from_secs(0);
    state.note_scrollbar_activity(t0);
    // 在空闲延迟之后（t0 + 20s，已过期）按下 thumb：开始拖动，拖动期间恒显示。
    assert!(state.scroll_to_animated(
        Point::new(0.0, 100.0),
        &tokens,
        ReducedMotion::Full,
        ms(20_000)
    ));
    assert!(state.is_animating());
    let geometry = state
        .scrollbar_geometry(ScrollBarOrientation::Vertical, vertical_track(), 24.0)
        .expect("几何");
    assert_eq!(
        state.scrollbar_press(&geometry, Point::new(95.0, 10.0)),
        ScrollBarPressOutcome::ThumbDragStarted
    );
    // 用户接管：程序化动画被打断，偏移停在当前值（起点 0）。
    assert!(!state.is_animating());
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
    let during = state.scrollbar_presence(Duration::from_secs(20), &tokens, ReducedMotion::Full);
    assert!(during.visible);
    assert_eq!(during.opacity, 1.0);
    assert!(!during.fading);
    // 松开后没有新的活动记录：按上次活动时间计空闲（早已过期）→ 隐藏；接线层应在此记一次活动。
    assert!(state.scrollbar_release());
    assert!(
        !state
            .scrollbar_presence(Duration::from_secs(20), &tokens, ReducedMotion::Full)
            .visible
    );
    state.note_scrollbar_activity(Duration::from_secs(20));
    let after = state.scrollbar_presence(Duration::from_secs(20), &tokens, ReducedMotion::Full);
    assert!(after.visible);
    assert_eq!(after.opacity, 1.0);
}
