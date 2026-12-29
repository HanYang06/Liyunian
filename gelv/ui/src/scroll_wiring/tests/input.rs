#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn wheel_converts_units_and_respects_axis_lock_and_chain_flags() {
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    // 逻辑像素 → dp：除以 app_scale；非法缩放按 1；非有限分量归 0；保留符号。
    assert_eq!(
        wheel_delta_dp(Point::new(100.0, 50.0), 1.25),
        Point::new(80.0, 40.0)
    );
    assert_eq!(
        wheel_delta_dp(Point::new(100.0, 50.0), 0.0),
        Point::new(100.0, 50.0)
    );
    assert_eq!(
        wheel_delta_dp(Point::new(100.0, 50.0), -2.0),
        Point::new(100.0, 50.0)
    );
    assert_eq!(
        wheel_delta_dp(Point::new(100.0, 50.0), f32::NAN),
        Point::new(100.0, 50.0)
    );
    assert_eq!(
        wheel_delta_dp(Point::new(f64::NAN, f64::INFINITY), 1.0),
        Point::new(0.0, 0.0)
    );
    assert_eq!(
        wheel_delta_dp(Point::new(-30.0, -40.0), 2.0),
        Point::new(-15.0, -20.0)
    );

    // 纵向容器忽略横向分量（作为剩余量返回），纵向偏移改变并记滚动条活动。
    let vertical = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 150.0)); // max 50
    let leftover = apply_wheel(
        std::slice::from_ref(&vertical),
        Point::new(30.0, 40.0),
        1.0,
        ms(10),
    );
    assert_eq!(vertical.offset(), Point::new(0.0, 40.0));
    assert_eq!(
        leftover,
        Point::new(30.0, 0.0),
        "不活动轴的滚轮分量被忽略并保留为剩余量"
    );
    assert!(
        vertical
            .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
            .visible
    );

    // 嵌套链：最内层先滚，到边界把剩余量传外层；外层只消费自己范围内的部分。
    let inner = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 150.0)); // max 50
    let outer = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 300.0)); // max 200
    let leftover = apply_wheel(
        &[inner.clone(), outer.clone()],
        Point::new(0.0, 80.0),
        1.0,
        ms(20),
    );
    assert_eq!(inner.offset(), Point::new(0.0, 50.0));
    assert_eq!(outer.offset(), Point::new(0.0, 30.0));
    assert_eq!(leftover, Point::new(0.0, 0.0));
    // 内层能全部消费时外层不动。
    let leftover = apply_wheel(
        &[inner.clone(), outer.clone()],
        Point::new(0.0, 20.0),
        1.0,
        ms(21),
    );
    assert_eq!(inner.offset(), Point::new(0.0, 50.0));
    assert_eq!(outer.offset(), Point::new(0.0, 50.0));
    assert_eq!(leftover, Point::new(0.0, 0.0));

    // 轴独立：内层横向、外层纵向；各消费自己的轴分量，互不代替。
    let inner = horizontal_state(Size::new(100.0, 100.0), Size::new(130.0, 100.0)); // max x 30
    let outer = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 300.0)); // max y 200
    let leftover = apply_wheel(
        &[inner.clone(), outer.clone()],
        Point::new(100.0, 50.0),
        1.0,
        ms(30),
    );
    assert_eq!(inner.offset(), Point::new(30.0, 0.0));
    assert_eq!(outer.offset(), Point::new(0.0, 50.0));
    assert_eq!(
        leftover,
        Point::new(70.0, 0.0),
        "外层是纵向，不消费横向剩余"
    );

    // 锁定：内层被跳过、不记活动，外层消费。
    let inner = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 150.0));
    inner.set_scroll_locked(true);
    let outer = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 300.0));
    let leftover = apply_wheel(
        &[inner.clone(), outer.clone()],
        Point::new(0.0, 80.0),
        1.0,
        ms(40),
    );
    assert_eq!(inner.offset(), Point::new(0.0, 0.0), "锁定容器不被滚轮滚动");
    assert_eq!(outer.offset(), Point::new(0.0, 80.0));
    assert_eq!(leftover, Point::new(0.0, 0.0));
    assert!(
        !inner
            .scrollbar_presence(ms(40), &tokens, ReducedMotion::Full)
            .visible,
        "锁定未滚动的容器不记滚动条活动"
    );
    assert!(
        outer
            .scrollbar_presence(ms(40), &tokens, ReducedMotion::Full)
            .visible
    );
    // chain_enabled=false：不参与滚动链（也不参与键盘滚动），直接 scroll_by 仍可用。
    inner.set_scroll_locked(false);
    inner.set_chain_enabled(false);
    let leftover = apply_wheel(
        &[inner.clone(), outer.clone()],
        Point::new(0.0, 20.0),
        1.0,
        ms(50),
    );
    assert_eq!(
        inner.offset(),
        Point::new(0.0, 0.0),
        "chain_enabled=false 的容器不参与滚动链"
    );
    assert_eq!(outer.offset(), Point::new(0.0, 100.0));
    assert_eq!(leftover, Point::new(0.0, 0.0));
    assert_eq!(inner.scroll_by(Point::new(0.0, 5.0)), Point::new(0.0, 0.0));
    assert_eq!(
        inner.offset(),
        Point::new(0.0, 5.0),
        "直接 scroll_by 不检查滚动链开关"
    );

    // app_scale 换算贯穿整条路径：1.25 倍缩放下的 100 逻辑像素 = 80dp。
    let scaled = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 300.0));
    let _ = apply_wheel(
        std::slice::from_ref(&scaled),
        Point::new(0.0, 100.0),
        1.25,
        ms(60),
    );
    assert_eq!(scaled.offset(), Point::new(0.0, 80.0));
}

#[test]
fn key_scroll_maps_focus_commands_uses_line_height_and_consumes_one_container() {
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    // 8 个焦点滚动命令 ↔ 滚动键 ↔ 统一命令一一对应。
    let pairs = [
        (
            focus::ScrollCommand::LineUp,
            ScrollKey::ArrowUp,
            ScrollCommand::LineUp,
        ),
        (
            focus::ScrollCommand::LineDown,
            ScrollKey::ArrowDown,
            ScrollCommand::LineDown,
        ),
        (
            focus::ScrollCommand::LineLeft,
            ScrollKey::ArrowLeft,
            ScrollCommand::LineLeft,
        ),
        (
            focus::ScrollCommand::LineRight,
            ScrollKey::ArrowRight,
            ScrollCommand::LineRight,
        ),
        (
            focus::ScrollCommand::PageUp,
            ScrollKey::PageUp,
            ScrollCommand::PageUp,
        ),
        (
            focus::ScrollCommand::PageDown,
            ScrollKey::PageDown,
            ScrollCommand::PageDown,
        ),
        (
            focus::ScrollCommand::Home,
            ScrollKey::Home,
            ScrollCommand::Home,
        ),
        (
            focus::ScrollCommand::End,
            ScrollKey::End,
            ScrollCommand::End,
        ),
    ];
    for (focus_command, key, command) in pairs {
        assert_eq!(scroll_key_for_focus(focus_command), key);
        assert_eq!(command_for_focus(focus_command), command);
        assert_eq!(key.command(), command);
    }

    // 行步长取正文字体行高（真实主题 token，不硬编码）。
    let step = scroll_line_step_dp(&theme);
    let expected = resolve_text_style(&theme, TextRole::Body, TextTone::Primary).line_height;
    approx(step, expected);
    assert!(step > 0.0, "正文字体行高应为正");

    // 单容器：内层有空间时内层消费，外层不动并记活动；到边界后外层才能消费。
    let inner = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 150.0)); // max 50
    let outer = vertical_state(Size::new(100.0, 200.0), Size::new(100.0, 500.0)); // max 300
    let states = [inner.clone(), outer.clone()];
    assert_eq!(
        apply_key_scroll(&states, focus::ScrollCommand::LineDown, 20.0, ms(10)),
        Some(0)
    );
    assert_eq!(inner.offset(), Point::new(0.0, 20.0));
    assert_eq!(outer.offset(), Point::new(0.0, 0.0));
    assert!(
        inner
            .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
            .visible
    );
    assert!(
        !outer
            .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
            .visible
    );
    // 内层到边界后同一命令由外层消费（只滚一个容器）。
    inner.scroll_to(Point::new(0.0, 50.0));
    assert_eq!(
        apply_key_scroll(&states, focus::ScrollCommand::LineDown, 20.0, ms(20)),
        Some(1)
    );
    assert_eq!(inner.offset(), Point::new(0.0, 50.0));
    assert_eq!(outer.offset(), Point::new(0.0, 20.0));
    assert!(
        outer
            .scrollbar_presence(ms(20), &tokens, ReducedMotion::Full)
            .visible
    );

    // PageDown/PageUp 用各容器自己的视口高度：内层已在底部边界（50）无法再下滚，
    // 第一下 PageDown 由外层消费（外层视口高 200 → 0→200，不是内层的 100）。
    outer.scroll_to(Point::new(0.0, 0.0));
    assert_eq!(
        apply_key_scroll(&states, focus::ScrollCommand::PageDown, step, ms(30)),
        Some(1)
    );
    assert_eq!(inner.offset().y, 50.0, "内层在底部边界后不再被同一键滚动");
    assert_eq!(outer.offset().y, 200.0);
    // PageUp：内层有空间（50 → 0）先由内层消费；再按一次外层从 200 翻回 0（用外层视口 200）。
    assert_eq!(
        apply_key_scroll(&states, focus::ScrollCommand::PageUp, step, ms(40)),
        Some(0)
    );
    assert_eq!(inner.offset().y, 0.0);
    assert_eq!(outer.offset().y, 200.0);
    assert_eq!(
        apply_key_scroll(&states, focus::ScrollCommand::PageUp, step, ms(41)),
        Some(1)
    );
    assert_eq!(outer.offset().y, 0.0);

    // Home/End：只作用于纵向首尾；内层在顶部/底部时由外层消费。
    outer.scroll_to(Point::new(0.0, 120.0));
    assert_eq!(
        apply_key_scroll(&states, focus::ScrollCommand::End, step, ms(50)),
        Some(0)
    );
    assert_eq!(inner.offset().y, 50.0, "内层有空间时 End 先滚内层");
    assert_eq!(outer.offset().y, 120.0);
    assert_eq!(
        apply_key_scroll(&states, focus::ScrollCommand::End, step, ms(60)),
        Some(1)
    );
    assert_eq!(outer.offset().y, 300.0);
    assert_eq!(
        apply_key_scroll(&states, focus::ScrollCommand::End, step, ms(70)),
        None,
        "都到底后无人消费"
    );
    assert_eq!(
        apply_key_scroll(&states, focus::ScrollCommand::Home, step, ms(80)),
        Some(0)
    );
    assert_eq!(inner.offset().y, 0.0);
    assert_eq!(
        apply_key_scroll(&states, focus::ScrollCommand::Home, step, ms(90)),
        Some(1)
    );
    assert_eq!(outer.offset().y, 0.0);

    // 轴不匹配（横向键只有横向容器可消费）、锁定与不参与链的容器被跳过。
    let horizontal = horizontal_state(Size::new(100.0, 100.0), Size::new(150.0, 100.0)); // max x 50
    let vertical = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 300.0));
    let mixed = [vertical.clone(), horizontal.clone()];
    assert_eq!(
        apply_key_scroll(&mixed, focus::ScrollCommand::LineRight, 20.0, ms(100)),
        Some(1),
        "横向键只有横向容器能消费"
    );
    assert_eq!(horizontal.offset(), Point::new(20.0, 0.0));
    assert_eq!(vertical.offset(), Point::new(0.0, 0.0));
    assert_eq!(
        apply_key_scroll(&mixed, focus::ScrollCommand::LineLeft, 20.0, ms(110)),
        Some(1)
    );
    assert_eq!(horizontal.offset(), Point::new(0.0, 0.0));
    assert_eq!(
        apply_key_scroll(&mixed, focus::ScrollCommand::LineLeft, 20.0, ms(115)),
        None,
        "横向容器回到左边界后，左键无人消费（纵向容器不响应横向键）"
    );
    assert_eq!(vertical.offset(), Point::new(0.0, 0.0));

    inner.set_scroll_locked(true);
    assert_eq!(
        apply_key_scroll(&states, focus::ScrollCommand::LineDown, 20.0, ms(120)),
        Some(1)
    );
    assert_eq!(inner.offset().y, 0.0, "锁定容器不消费键盘滚动");
    assert_eq!(outer.offset().y, 20.0);
    inner.set_scroll_locked(false);
    inner.set_chain_enabled(false);
    assert_eq!(
        apply_key_scroll(&states, focus::ScrollCommand::LineDown, 20.0, ms(130)),
        Some(1)
    );
    assert_eq!(
        inner.offset().y,
        0.0,
        "chain_enabled=false 的容器不参与键盘滚动"
    );
    assert_eq!(outer.offset().y, 40.0);
}

#[test]
fn scrollbar_overlay_press_drag_page_release_and_lock() {
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    let overlay = ScrollBarOverlaySpec::from_theme(&theme);
    let state = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 400.0)); // max 300
    state.set_scrollbar_visibility(ScrollBarVisibility::Always);
    let viewport_rect = Rect::new(0.0, 0.0, 300.0, 100.0);
    let geometry = geometry_from_state(viewport_rect, &state, &overlay);
    let bar = geometry.vertical_bar.expect("纵向滚动条");
    // overlay 轨道贴右缘内缩 2dp、厚 8dp、高 96dp；thumb = 96 × 100/400 = 24dp（= HIT_MIN），
    // 可移动余量 72dp。
    approx(bar.track.origin.x, 290.0);
    approx(bar.track.origin.y, 2.0);
    approx(bar.track.size.width, 8.0);
    approx(bar.track.size.height, 96.0);
    approx(bar.thumb.origin.y, 2.0);
    approx(bar.thumb_length, 24.0);
    let thumb_point = Point::new(294.0, 10.0);
    let track_point = Point::new(294.0, 80.0);
    assert_eq!(
        geometry.scrollbar_hit(ScrollBarVisibility::Always, false, thumb_point),
        Some((ScrollBarOrientation::Vertical, ScrollBarPart::Thumb))
    );
    assert_eq!(
        geometry.scrollbar_hit(ScrollBarVisibility::Always, false, track_point),
        Some((ScrollBarOrientation::Vertical, ScrollBarPart::Track))
    );
    assert_eq!(
        geometry.scrollbar_hit(ScrollBarVisibility::Always, false, Point::new(100.0, 50.0)),
        None
    );
    assert_eq!(
        geometry.scrollbar_hit(ScrollBarVisibility::Hidden, true, thumb_point),
        None,
        "Hidden 滚动条不命中，指针落到内容"
    );
    assert_eq!(
        geometry.scrollbar_hit(ScrollBarVisibility::Auto, false, thumb_point),
        None,
        "Auto 不可见时不命中"
    );
    assert_eq!(
        geometry.scrollbar_hit(ScrollBarVisibility::Auto, true, thumb_point),
        Some((ScrollBarOrientation::Vertical, ScrollBarPart::Thumb))
    );

    // 轨道外按下：Outside，不消费指针、不记活动。
    let fresh = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
    let fresh_geometry = geometry_from_state(viewport_rect, &fresh, &overlay);
    let outcome = fresh_geometry.press_scrollbar(
        &fresh,
        ScrollBarVisibility::Always,
        false,
        Point::new(100.0, 50.0),
        ms(10),
    );
    assert_eq!(outcome, ScrollBarPressOutcome::Outside);
    assert!(!outcome.consumes_pointer());
    assert!(
        !fresh
            .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
            .visible
    );

    // 轨道按下：按一页（视口高 100）滚动、记活动、消费指针。
    let outcome = fresh_geometry.press_scrollbar(
        &fresh,
        ScrollBarVisibility::Always,
        false,
        track_point,
        ms(10),
    );
    assert_eq!(outcome, ScrollBarPressOutcome::TrackPage { changed: true });
    assert!(outcome.consumes_pointer());
    assert_eq!(fresh.offset(), Point::new(0.0, 100.0));
    assert!(
        fresh
            .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
            .visible
    );

    // 按 thumb：开始拖动（本次不滚动），消费指针；拖动几何与按下时的轨道一致。
    fresh.scroll_to(Point::new(0.0, 0.0));
    let geometry_after = geometry_from_state(viewport_rect, &fresh, &overlay);
    let outcome = geometry_after.press_scrollbar(
        &fresh,
        ScrollBarVisibility::Always,
        false,
        thumb_point,
        ms(20),
    );
    assert_eq!(outcome, ScrollBarPressOutcome::ThumbDragStarted);
    assert!(outcome.consumes_pointer());
    assert!(fresh.is_dragging_scrollbar());
    assert_eq!(
        fresh.offset(),
        Point::new(0.0, 0.0),
        "按下 thumb 本身不滚动"
    );
    // 拖动：抓取点 = 10 − 2 = 8；拖到 y=46 → (46 − 8 − 2) / 72 = 0.5 → 0.5 × 300 = 150dp。
    assert!(drag_scrollbar(&fresh, Point::new(294.0, 46.0), ms(30)));
    approx(fresh.offset().y, 150.0);
    // 离开轨道/窗口：x 远离滚动条仍按 y 继续追踪，并夹到两端。
    assert!(drag_scrollbar(&fresh, Point::new(20.0, 82.0), ms(40)));
    approx(fresh.offset().y, 300.0);
    assert!(drag_scrollbar(&fresh, Point::new(-500.0, -100.0), ms(50)));
    approx(fresh.offset().y, 0.0);
    // 拖动改变偏移但不改视口/内容尺寸（overlay 不占内容布局、不引起重排）。
    assert_eq!(fresh.viewport(), Size::new(300.0, 100.0));
    assert_eq!(fresh.content_size(), Size::new(300.0, 400.0));
    assert_eq!(fresh.max_offset(), Point::new(0.0, 300.0));
    // 拖动期间记活动且恒显示，不需要淡出帧。
    assert!(drag_scrollbar(&fresh, Point::new(294.0, 46.0), ms(60)));
    approx(fresh.offset().y, 150.0);
    assert!(
        fresh
            .scrollbar_presence(ms(60), &tokens, ReducedMotion::Full)
            .visible
    );
    assert_eq!(
        fresh.scrollbar_next_deadline(ms(60), &tokens, ReducedMotion::Full),
        None,
        "拖动中不需要淡出帧"
    );
    // 松开：释放拖动并记活动（空闲后按 ScrollbarFade 淡出）；未在拖动时松开不记活动。
    assert!(release_scrollbar(&fresh, ms(1000)));
    assert!(!fresh.is_dragging_scrollbar());
    assert!(
        !release_scrollbar(&fresh, ms(1000)),
        "未在拖动时松开不记活动"
    );
    assert_eq!(
        fresh.scrollbar_next_deadline(ms(1000), &tokens, ReducedMotion::Full),
        Some(ms(2000))
    );
    // 拖动结束后的移动不再改变偏移。
    assert!(!drag_scrollbar(&fresh, Point::new(294.0, 0.0), ms(1010)));
    approx(fresh.offset().y, 150.0);

    // 锁定：按下 thumb/轨道 → Ignored（消费指针、不滚动、不开始拖动、不记活动）。
    let locked = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
    locked.set_scroll_locked(true);
    let locked_geometry = geometry_from_state(viewport_rect, &locked, &overlay);
    for point in [thumb_point, track_point] {
        let outcome = locked_geometry.press_scrollbar(
            &locked,
            ScrollBarVisibility::Always,
            false,
            point,
            ms(5),
        );
        assert_eq!(outcome, ScrollBarPressOutcome::Ignored);
        assert!(outcome.consumes_pointer());
    }
    assert!(!locked.is_dragging_scrollbar());
    assert_eq!(locked.offset(), Point::new(0.0, 0.0));
    assert!(
        !locked
            .scrollbar_presence(ms(5), &tokens, ReducedMotion::Full)
            .visible
    );
    // Hidden 滚动条：按下落到内容（Outside），不消费指针。
    let outcome = geometry_after.press_scrollbar(
        &fresh,
        ScrollBarVisibility::Hidden,
        true,
        thumb_point,
        ms(20),
    );
    assert_eq!(outcome, ScrollBarPressOutcome::Outside);
    assert!(!outcome.consumes_pointer());
    // 不可滚动轴没有滚动条几何：内容高度不足视口时纵向不出现也不命中。
    let short = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 40.0));
    let short_geometry = geometry_from_state(viewport_rect, &short, &overlay);
    assert!(!short_geometry.scrollable_y);
    assert!(short_geometry.vertical_bar.is_none());
    assert_eq!(
        short_geometry.scrollbar_hit(ScrollBarVisibility::Always, false, thumb_point),
        None
    );
}

#[test]
fn scrollbar_activity_deadline_covers_idle_and_fade() {
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    let overlay = ScrollBarOverlaySpec::from_theme(&theme);
    let viewport_rect = Rect::new(0.0, 0.0, 300.0, 100.0);
    let state = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
    // 无活动、Auto：隐藏且无需请求帧。
    assert!(
        !state
            .scrollbar_presence(ms(0), &tokens, ReducedMotion::Full)
            .visible
    );
    assert_eq!(
        state.scrollbar_next_deadline(ms(0), &tokens, ReducedMotion::Full),
        None
    );

    // 活动后：空闲延迟 1000ms 内显示，deadline 指向空闲结束。
    state.note_scrollbar_activity(ms(1000));
    assert!(
        state
            .scrollbar_presence(ms(1000), &tokens, ReducedMotion::Full)
            .visible
    );
    assert_eq!(
        state.scrollbar_next_deadline(ms(1000), &tokens, ReducedMotion::Full),
        Some(ms(2000))
    );
    assert_eq!(
        state.scrollbar_next_deadline(ms(1999), &tokens, ReducedMotion::Full),
        Some(ms(2000))
    );
    // 空闲结束进入淡出：deadline 指向淡出结束（ScrollbarFade 的 fast 时长，真实主题 90ms）。
    let fade = tokens.duration(StandardTransition::ScrollbarFade.timing().duration());
    assert_eq!(fade, ms(90));
    let fade_end = ms(2000) + fade;
    assert_eq!(
        state.scrollbar_next_deadline(ms(2000), &tokens, ReducedMotion::Full),
        Some(fade_end)
    );
    let fading = state.scrollbar_presence(ms(2000), &tokens, ReducedMotion::Full);
    assert!(fading.visible && fading.fading);
    // 淡出结束：隐藏；结束当刻仍返回一次结束时刻（重绘隐藏态），之后不再请求帧。
    assert!(
        !state
            .scrollbar_presence(fade_end, &tokens, ReducedMotion::Full)
            .visible
    );
    assert_eq!(
        state.scrollbar_next_deadline(fade_end, &tokens, ReducedMotion::Full),
        Some(fade_end)
    );
    assert_eq!(
        state.scrollbar_next_deadline(fade_end + ms(1), &tokens, ReducedMotion::Full),
        None
    );

    // 减少动态效果：空闲结束即隐藏，不请求淡出帧。
    let reduced_state = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
    reduced_state.note_scrollbar_activity(ms(1000));
    assert_eq!(
        reduced_state.scrollbar_next_deadline(ms(1999), &tokens, ReducedMotion::Reduced),
        Some(ms(2000))
    );
    assert!(
        !reduced_state
            .scrollbar_presence(ms(2000), &tokens, ReducedMotion::Reduced)
            .visible
    );
    assert_eq!(
        reduced_state.scrollbar_next_deadline(ms(2000), &tokens, ReducedMotion::Reduced),
        None
    );

    // 拖动中与指针靠近：恒显示，不请求淡出帧；松开/离开后重新计空闲。
    state.note_scrollbar_activity(ms(5000));
    let geometry = geometry_from_state(viewport_rect, &state, &overlay);
    let outcome = geometry.press_scrollbar(
        &state,
        ScrollBarVisibility::Auto,
        true,
        Point::new(294.0, 10.0),
        ms(5000),
    );
    assert_eq!(outcome, ScrollBarPressOutcome::ThumbDragStarted);
    assert!(
        state
            .scrollbar_presence(ms(9000), &tokens, ReducedMotion::Full)
            .visible
    );
    assert_eq!(
        state.scrollbar_next_deadline(ms(9000), &tokens, ReducedMotion::Full),
        None,
        "拖动中不需要淡出帧"
    );
    assert!(release_scrollbar(&state, ms(9000)));
    assert_eq!(
        state.scrollbar_next_deadline(ms(9000), &tokens, ReducedMotion::Full),
        Some(ms(10000))
    );
    state.set_scrollbar_pointer_near(true, ms(11000));
    assert!(
        state
            .scrollbar_presence(ms(15000), &tokens, ReducedMotion::Full)
            .visible
    );
    assert_eq!(
        state.scrollbar_next_deadline(ms(15000), &tokens, ReducedMotion::Full),
        None,
        "指针靠近期间恒显示"
    );
    state.set_scrollbar_pointer_near(false, ms(16000));
    assert_eq!(
        state.scrollbar_next_deadline(ms(16000), &tokens, ReducedMotion::Full),
        Some(ms(17000)),
        "离开滚动条把空闲计时重置到离开时刻"
    );

    // Always/Hidden 不参与淡出调度。
    state.set_scrollbar_visibility(ScrollBarVisibility::Always);
    assert_eq!(
        state.scrollbar_next_deadline(ms(90000), &tokens, ReducedMotion::Full),
        None
    );
    assert!(
        state
            .scrollbar_presence(ms(90000), &tokens, ReducedMotion::Full)
            .visible
    );
    state.set_scrollbar_visibility(ScrollBarVisibility::Hidden);
    assert_eq!(
        state.scrollbar_next_deadline(ms(90000), &tokens, ReducedMotion::Full),
        None
    );
    assert!(
        !state
            .scrollbar_presence(ms(90000), &tokens, ReducedMotion::Full)
            .visible
    );
}
