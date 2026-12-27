#![allow(clippy::float_cmp, clippy::too_many_lines, clippy::doc_markdown)]
//! 滚动句柄集成测试：夹取/边界/目标/轴/锁定、焦点最小必要滚入、统一滚动命令与可选的
//! ScrollTo 动画（真实主题的时长/曲线 token、注入时钟、减少动态效果）。

use std::time::Duration;

use gelv_theme::ThemeProfile;
use gelv_ui::geometry::{Point, Rect, Size};
use gelv_ui::scroll::{
    ScrollCommand, ScrollCommandOutcome, ScrollKey, scroll_by_key, scroll_chain,
};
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

/// 毫秒时间点。
fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

#[test]
fn new_state_starts_zeroed_vertical_and_clone_shares_state() {
    let state = ScrollState::new();
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
    assert_eq!(state.target(), Point::new(0.0, 0.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 0.0));
    assert_eq!(state.viewport(), Size::new(0.0, 0.0));
    assert_eq!(state.content_size(), Size::new(0.0, 0.0));
    assert_eq!(state.axis(), ScrollAxis::Vertical);
    assert!(!state.is_scroll_locked());
    assert!(state.is_chain_enabled());
    assert_eq!(state.scrollbar_visibility(), ScrollBarVisibility::Auto);
    assert!(!state.is_animating());
    assert!(!state.is_dragging_scrollbar());
    // 克隆共享同一份状态：经克隆写入，原句柄读到同一偏移。
    let clone = state.clone();
    state.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 400.0));
    clone.scroll_to(Point::new(0.0, 50.0));
    assert_eq!(state.offset(), Point::new(0.0, 50.0));
    clone.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 200.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 100.0));
    // Default 与 new 等价。
    assert_eq!(ScrollState::default().offset(), Point::new(0.0, 0.0));
}

#[test]
fn scroll_to_clamps_and_content_or_viewport_change_converges() {
    let state = ScrollState::new();
    state.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 400.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 300.0));
    state.scroll_to(Point::new(0.0, 9999.0));
    assert_eq!(state.offset(), Point::new(0.0, 300.0));
    assert_eq!(state.target(), Point::new(0.0, 300.0));
    state.scroll_to(Point::new(0.0, -50.0));
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
    // 非活动轴（默认纵向）的横向目标被夹到 0。
    state.scroll_to(Point::new(30.0, 120.0));
    assert_eq!(state.offset(), Point::new(0.0, 120.0));
    // 内容缩短：偏移按新的最大值收敛，不保留越界值。
    state.set_content_size(Size::new(100.0, 200.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 100.0));
    assert_eq!(state.offset(), Point::new(0.0, 100.0));
    assert_eq!(state.target(), Point::new(0.0, 100.0));
    // 视口变大同理。
    state.set_content_size(Size::new(100.0, 400.0));
    state.scroll_to(Point::new(0.0, 300.0));
    state.set_viewport(Size::new(100.0, 300.0));
    assert_eq!(state.viewport(), Size::new(100.0, 300.0));
    assert_eq!(state.content_size(), Size::new(100.0, 400.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 100.0));
    assert_eq!(state.offset(), Point::new(0.0, 100.0));
    // 非有限/负尺寸按 0 处理，偏移仍是有限非负值。
    state.set_metrics(Size::new(f64::NAN, -1.0), Size::new(f64::INFINITY, -5.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 0.0));
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
}

#[test]
fn scroll_to_top_and_bottom_keep_the_horizontal_offset() {
    let state = ScrollState::new();
    state.set_axis(ScrollAxis::Both);
    state.set_metrics(Size::new(100.0, 100.0), Size::new(400.0, 500.0));
    assert_eq!(state.max_offset(), Point::new(300.0, 400.0));
    state.scroll_to(Point::new(120.0, 200.0));
    state.scroll_to_bottom();
    assert_eq!(state.offset(), Point::new(120.0, 400.0));
    assert_eq!(state.target(), Point::new(120.0, 400.0));
    state.scroll_to_top();
    assert_eq!(state.offset(), Point::new(120.0, 0.0));
    // 横向轴的最大范围不受 top/bottom 影响。
    assert_eq!(state.max_offset(), Point::new(300.0, 400.0));
}

#[test]
fn axis_switch_clamps_the_inactive_dimension_to_zero() {
    let state = ScrollState::new();
    state.set_axis(ScrollAxis::Both);
    state.set_metrics(Size::new(100.0, 100.0), Size::new(400.0, 400.0));
    state.scroll_to(Point::new(150.0, 150.0));
    state.set_axis(ScrollAxis::Horizontal);
    assert_eq!(state.max_offset(), Point::new(300.0, 0.0));
    assert_eq!(state.offset(), Point::new(150.0, 0.0));
    state.set_axis(ScrollAxis::Vertical);
    assert_eq!(state.max_offset(), Point::new(0.0, 300.0));
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
    // 横向分量原样作为剩余量返回（不消费）。
    assert_eq!(
        state.scroll_by(Point::new(50.0, 100.0)),
        Point::new(50.0, 0.0)
    );
    assert_eq!(state.offset(), Point::new(0.0, 100.0));
}

#[test]
fn scroll_lock_blocks_user_input_but_not_programmatic_scrolling() {
    let state = ScrollState::new();
    state.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 500.0));
    state.set_scroll_locked(true);
    assert!(state.is_scroll_locked());
    assert_eq!(
        state.scroll_by(Point::new(0.0, 100.0)),
        Point::new(0.0, 100.0)
    );
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
    assert_eq!(
        scroll_chain(std::slice::from_ref(&state), Point::new(0.0, 100.0)),
        Point::new(0.0, 100.0)
    );
    assert_eq!(
        scroll_by_key(std::slice::from_ref(&state), ScrollKey::ArrowDown, 20.0),
        None
    );
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
    // 焦点滚入是程序化定位：不受滚动锁影响。
    assert!(state.scroll_rect_into_view(Rect::new(0.0, 300.0, 50.0, 20.0)));
    assert_eq!(state.offset(), Point::new(0.0, 220.0));
    // scroll_to / top / bottom 也不受影响。
    state.scroll_to(Point::new(0.0, 10.0));
    assert_eq!(state.offset(), Point::new(0.0, 10.0));
    state.scroll_to_bottom();
    assert_eq!(state.offset(), Point::new(0.0, 400.0));
    state.scroll_to_top();
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
    // 解锁后用户滚动恢复。
    state.set_scroll_locked(false);
    assert_eq!(
        state.scroll_by(Point::new(0.0, 100.0)),
        Point::new(0.0, 0.0)
    );
    assert_eq!(state.offset(), Point::new(0.0, 100.0));
}

#[test]
fn scroll_rect_into_view_is_minimal_and_skips_fully_visible_rects() {
    let state = ScrollState::new();
    state.set_axis(ScrollAxis::Both);
    state.set_metrics(Size::new(100.0, 100.0), Size::new(400.0, 400.0));
    // 目标在右下之外：只滚到刚好露出底/右边（不居中）。
    assert!(state.scroll_rect_into_view(Rect::new(150.0, 220.0, 60.0, 40.0)));
    assert_eq!(state.offset(), Point::new(110.0, 160.0));
    // 现在矩形已完全可见：不再滚动。
    assert!(!state.scroll_rect_into_view(Rect::new(150.0, 220.0, 60.0, 40.0)));
    assert_eq!(state.offset(), Point::new(110.0, 160.0));
    // 目标在左上之外：对齐到起点。
    assert!(state.scroll_rect_into_view(Rect::new(0.0, 0.0, 50.0, 20.0)));
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
    // 比视口还高的矩形：只滚到露出它的顶部（最小必要，不跳到居中）。
    state.scroll_to(Point::new(0.0, 100.0));
    assert!(state.scroll_rect_into_view(Rect::new(0.0, 50.0, 10.0, 200.0)));
    assert_eq!(state.offset(), Point::new(0.0, 50.0));
    // 非有限矩形不处理。
    assert!(!state.scroll_rect_into_view(Rect::new(0.0, f64::NAN, 10.0, 10.0)));
    assert_eq!(state.offset(), Point::new(0.0, 50.0));
}

#[test]
fn unified_scroll_commands_share_one_update_path() {
    let state = ScrollState::new();
    state.set_axis(ScrollAxis::Both);
    state.set_metrics(Size::new(100.0, 100.0), Size::new(400.0, 500.0));
    assert_eq!(ScrollKey::ArrowDown.command(), ScrollCommand::LineDown);
    assert_eq!(ScrollKey::Home.command(), ScrollCommand::Home);
    // By：相对滚动；未消费部分作为 leftover 返回。
    let out = state.apply_command(ScrollCommand::By(Point::new(30.0, 40.0)), 0.0);
    assert_eq!(
        out,
        ScrollCommandOutcome {
            changed: true,
            leftover: Point::new(0.0, 0.0)
        }
    );
    assert_eq!(state.offset(), Point::new(30.0, 40.0));
    // 方向键：按 line_step 滚动。
    let out = state.apply_command(ScrollCommand::LineDown, 16.0);
    assert!(out.changed);
    assert_eq!(out.leftover, Point::new(0.0, 0.0));
    assert_eq!(state.offset(), Point::new(30.0, 56.0));
    assert!(state.apply_command(ScrollCommand::LineRight, 16.0).changed);
    assert_eq!(state.offset(), Point::new(46.0, 56.0));
    assert!(state.apply_command(ScrollCommand::LineUp, 16.0).changed);
    assert!(state.apply_command(ScrollCommand::LineLeft, 16.0).changed);
    assert_eq!(state.offset(), Point::new(30.0, 40.0));
    // PageDown/PageUp：按视口高度（100）翻页。
    assert!(state.apply_command(ScrollCommand::PageDown, 16.0).changed);
    assert_eq!(state.offset(), Point::new(30.0, 140.0));
    assert!(state.apply_command(ScrollCommand::PageUp, 16.0).changed);
    assert_eq!(state.offset(), Point::new(30.0, 40.0));
    // End/Home 与 ToBottom/ToTop 等价（纵向首尾，保留横向偏移）。
    assert!(state.apply_command(ScrollCommand::End, 16.0).changed);
    assert_eq!(state.offset(), Point::new(30.0, 400.0));
    assert!(state.apply_command(ScrollCommand::Home, 16.0).changed);
    assert_eq!(state.offset(), Point::new(30.0, 0.0));
    assert!(state.apply_command(ScrollCommand::ToBottom, 16.0).changed);
    assert_eq!(state.offset(), Point::new(30.0, 400.0));
    assert!(state.apply_command(ScrollCommand::ToTop, 16.0).changed);
    assert_eq!(state.offset(), Point::new(30.0, 0.0));
    // To：程序化绝对落点（夹取）。
    let out = state.apply_command(ScrollCommand::To(Point::new(120.0, 200.0)), 0.0);
    assert!(out.changed);
    assert_eq!(out.leftover, Point::new(0.0, 0.0));
    assert_eq!(state.offset(), Point::new(120.0, 200.0));
    // 到边界后：changed 为 false，leftover 是未消费量（不反弹）。
    let out = state.apply_command(ScrollCommand::By(Point::new(1000.0, -1000.0)), 0.0);
    assert!(out.changed);
    assert_eq!(out.leftover, Point::new(820.0, -800.0));
    assert_eq!(state.offset(), Point::new(300.0, 0.0));
    // 横向已到边界（300）但纵向仍可滚（0 → 10）：只有纵向被消费，横向剩余量保留。
    let out = state.apply_command(ScrollCommand::By(Point::new(10.0, 10.0)), 0.0);
    assert!(out.changed);
    assert_eq!(out.leftover, Point::new(10.0, 0.0));
    assert_eq!(state.offset(), Point::new(300.0, 10.0));
    // 行步长为负/非有限时按 0（不滚动）。
    assert!(!state.apply_command(ScrollCommand::LineUp, f64::NAN).changed);
    assert!(!state.apply_command(ScrollCommand::LineDown, -5.0).changed);
}

#[test]
fn animated_scroll_follows_scrollto_tokens_and_completes() {
    let state = ScrollState::new();
    state.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 1100.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 1000.0));
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    let timing = StandardTransition::ScrollTo.timing();
    let full = tokens.duration(timing.duration());
    assert_eq!(full, ms(320), "ScrollTo 的 deliberate 时长上界（真实主题）");
    let eased_half = tokens.easing(timing.easing()).sample(0.5);
    assert!(state.scroll_to_animated(
        Point::new(0.0, 1000.0),
        &tokens,
        ReducedMotion::Full,
        ms(1000)
    ));
    assert!(state.is_animating());
    assert_eq!(state.target(), Point::new(0.0, 1000.0));
    // 起点：进度 0，偏移仍在起点。
    assert!(!state.advance(ms(1000)));
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
    // 半程：按 standard 曲线采样。
    assert!(state.advance(ms(1000) + full / 2));
    approx(state.offset().y, 1000.0 * eased_half);
    assert!(state.is_animating());
    // 到达终点：落到目标并结束动画；再次 advance 不再改变。
    assert!(state.advance(ms(1000) + full));
    assert_eq!(state.offset(), Point::new(0.0, 1000.0));
    assert_eq!(state.target(), Point::new(0.0, 1000.0));
    assert!(!state.is_animating());
    assert!(!state.advance(ms(2000)));
    // 短距离：时长按距离缩短（从 fast 起步），远短于 deliberate 上界即完成。
    state.scroll_to(Point::new(0.0, 0.0));
    assert!(state.scroll_to_animated(Point::new(0.0, 10.0), &tokens, ReducedMotion::Full, ms(0)));
    // 10dp → 90 + (320 − 90) × 10/480 ≈ 94.79ms：90ms 时还在动画内，100ms 时已完成。
    assert!(state.is_animating());
    let _ = state.advance(ms(90));
    assert!(state.is_animating());
    assert!(state.advance(ms(100)));
    assert_eq!(state.offset(), Point::new(0.0, 10.0));
    assert!(!state.is_animating());
    // 距离达到 SCROLL_TO_FULL_DISTANCE (480dp) 时用满 deliberate 上界。
    state.scroll_to(Point::new(0.0, 0.0));
    assert!(state.scroll_to_animated(Point::new(0.0, 480.0), &tokens, ReducedMotion::Full, ms(0)));
    let _ = state.advance(ms(319));
    assert!(state.is_animating());
    let _ = state.advance(ms(320));
    assert_eq!(state.offset(), Point::new(0.0, 480.0));
    assert!(!state.is_animating());
    // 与当前偏移相同的目标：立即完成、不启动动画。
    assert!(!state.scroll_to_animated(
        Point::new(0.0, 480.0),
        &tokens,
        ReducedMotion::Full,
        ms(500)
    ));
    assert!(!state.is_animating());
    // 超出 max 的目标：先夹取，再动画到夹取后的目标。
    assert!(state.scroll_to_animated(
        Point::new(0.0, 9999.0),
        &tokens,
        ReducedMotion::Full,
        ms(600)
    ));
    assert_eq!(state.target(), Point::new(0.0, 1000.0));
    let _ = state.advance(ms(600) + full);
    assert_eq!(state.offset(), Point::new(0.0, 1000.0));
}

#[test]
fn reduced_motion_animation_completes_immediately() {
    let state = ScrollState::new();
    state.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 600.0));
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    let started = state.scroll_to_animated(
        Point::new(0.0, 500.0),
        &tokens,
        ReducedMotion::Reduced,
        ms(0),
    );
    assert!(!started);
    assert!(!state.is_animating());
    assert_eq!(state.offset(), Point::new(0.0, 500.0));
    assert_eq!(state.target(), Point::new(0.0, 500.0));
}

#[test]
fn new_target_and_user_input_interrupt_or_retarget_animation() {
    let state = ScrollState::new();
    state.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 1100.0));
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    let full = tokens.duration(StandardTransition::ScrollTo.timing().duration());
    assert!(state.scroll_to_animated(Point::new(0.0, 1000.0), &tokens, ReducedMotion::Full, ms(0)));
    assert!(state.advance(ms(80)));
    let mid = state.offset().y;
    assert!(mid > 0.0 && mid < 1000.0);
    // 新目标：从当前偏移续接（不跳回起点），目标改为新值。
    assert!(state.scroll_to_animated(Point::new(0.0, 200.0), &tokens, ReducedMotion::Full, ms(80)));
    assert!(state.is_animating());
    assert_eq!(state.target(), Point::new(0.0, 200.0));
    assert!(!state.advance(ms(80)));
    assert_eq!(state.offset().y, mid);
    assert!(state.advance(ms(80) + full));
    assert_eq!(state.offset(), Point::new(0.0, 200.0));
    // 用户滚动打断程序化动画：从当前偏移继续，target 回到当前偏移。
    assert!(state.scroll_to_animated(
        Point::new(0.0, 900.0),
        &tokens,
        ReducedMotion::Full,
        ms(2000)
    ));
    assert!(state.advance(ms(2100)));
    let before = state.offset().y;
    assert_eq!(state.scroll_by(Point::new(0.0, 10.0)), Point::new(0.0, 0.0));
    approx(state.offset().y, before + 10.0);
    assert!(!state.is_animating());
    assert_eq!(state.target(), state.offset());
    // cancel_scroll_animation：停在当前位置。
    assert!(state.scroll_to_animated(Point::new(0.0, 0.0), &tokens, ReducedMotion::Full, ms(3000)));
    assert!(state.advance(ms(3050)));
    assert!(state.cancel_scroll_animation());
    assert!(!state.is_animating());
    assert!(!state.cancel_scroll_animation());
    assert_eq!(state.target(), state.offset());
    // 时钟倒退不倒退偏移（进度按 0 处理）。
    let frozen = state.offset().y;
    assert!(state.scroll_to_animated(
        Point::new(0.0, 1000.0),
        &tokens,
        ReducedMotion::Full,
        ms(5000)
    ));
    assert!(!state.advance(ms(4000)));
    assert_eq!(state.offset().y, frozen);
}
