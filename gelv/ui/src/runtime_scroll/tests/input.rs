#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn wheel_routes_innermost_first_and_chains_outward() {
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    let (outer, inner, areas) = nested_fixture(&theme);
    // 指针在内层视口内：链 = [内层, 外层]；只在外层：链 = [外层]；之外：空链。
    assert_eq!(
        scroll_chain_for_point(&areas, Point::new(60.0, 60.0)),
        vec![1, 0]
    );
    assert_eq!(
        scroll_chain_for_point(&areas, Point::new(5.0, 5.0)),
        vec![0]
    );
    assert_eq!(
        scroll_chain_for_point(&areas, Point::new(600.0, 600.0)),
        Vec::<usize>::new()
    );
    assert_eq!(scroll_chain_for_area(&areas, 1), vec![1, 0]);
    assert_eq!(scroll_chain_for_area(&areas, 0), vec![0]);
    assert_eq!(scroll_chain_for_area(&areas, 9), Vec::<usize>::new());

    let mut runtime = ScrollRuntime::new();
    // 内层能全部消费：外层不动；内层偏移变化 → 帧末一条通知（offset 等于发出时偏移）。
    let leftover = runtime.wheel_at(
        &areas,
        Point::new(60.0, 60.0),
        Point::new(0.0, 80.0),
        1.0,
        ms(10),
    );
    assert_eq!(leftover, Point::new(0.0, 0.0));
    assert_eq!(inner.offset(), Point::new(0.0, 80.0));
    assert_eq!(outer.offset(), Point::new(0.0, 0.0));
    let flushed = runtime.flush_frame(&areas, ms(10), None);
    assert_eq!(flushed.len(), 1);
    assert_eq!(flushed[0].0, 1);
    assert_eq!(flushed[0].1.offset, inner.offset());
    assert!(flushed[0].1.final_offset);
    assert!(
        runtime.flush_frame(&areas, ms(10), None).is_empty(),
        "同一帧再 flush 不重复发"
    );
    assert!(
        inner
            .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
            .visible,
        "滚轮滚动记滚动条活动"
    );

    // 内层到底（max 300）后再滚：剩余量传给外层；外层只消费自己范围内的部分。
    inner.scroll_to(Point::new(0.0, 300.0));
    let leftover = runtime.wheel_at(
        &areas,
        Point::new(60.0, 60.0),
        Point::new(0.0, 100.0),
        1.0,
        ms(20),
    );
    assert_eq!(inner.offset(), Point::new(0.0, 300.0));
    assert_eq!(outer.offset(), Point::new(0.0, 100.0));
    assert_eq!(leftover, Point::new(0.0, 0.0));
    // 指针只在外层：内层不动，外层滚动。
    let leftover = runtime.wheel_at(
        &areas,
        Point::new(5.0, 5.0),
        Point::new(0.0, 25.0),
        1.0,
        ms(30),
    );
    assert_eq!(inner.offset(), Point::new(0.0, 300.0));
    assert_eq!(outer.offset(), Point::new(0.0, 125.0));
    assert_eq!(leftover, Point::new(0.0, 0.0));
    // 指针在两者之外：不滚动任何容器，剩余量原样返回。
    let leftover = runtime.wheel_at(
        &areas,
        Point::new(600.0, 600.0),
        Point::new(0.0, 50.0),
        1.0,
        ms(40),
    );
    assert_eq!(leftover, Point::new(0.0, 50.0));
    assert_eq!(outer.offset(), Point::new(0.0, 125.0));
    // 1.25 倍应用缩放：100 逻辑像素 = 80dp。
    let leftover = runtime.wheel_at(
        &areas,
        Point::new(5.0, 5.0),
        Point::new(0.0, 100.0),
        1.25,
        ms(50),
    );
    assert_eq!(outer.offset(), Point::new(0.0, 205.0));
    assert_eq!(leftover, Point::new(0.0, 0.0));

    // 锁定的内层不消费：同一指针由外层消费；不参与链的容器同样跳过。
    inner.scroll_to(Point::new(0.0, 0.0));
    inner.set_scroll_locked(true);
    outer.scroll_to(Point::new(0.0, 0.0));
    let _ = runtime.wheel_at(
        &areas,
        Point::new(60.0, 60.0),
        Point::new(0.0, 60.0),
        1.0,
        ms(60),
    );
    assert_eq!(inner.offset(), Point::new(0.0, 0.0), "锁定容器不被滚轮滚动");
    assert_eq!(outer.offset(), Point::new(0.0, 60.0));
    inner.set_scroll_locked(false);
    inner.set_chain_enabled(false);
    let _ = runtime.wheel_at(
        &areas,
        Point::new(60.0, 60.0),
        Point::new(0.0, 20.0),
        1.0,
        ms(70),
    );
    assert_eq!(
        inner.offset(),
        Point::new(0.0, 0.0),
        "chain_enabled=false 的容器不参与滚动链"
    );
    assert_eq!(outer.offset(), Point::new(0.0, 80.0));

    // 轴独立：横向内层消费 x 分量、纵向外层消费 y 分量，剩余横向量不转给纵向外层。
    let h_inner = state_for(
        ScrollAxis::Horizontal,
        Size::new(200.0, 100.0),
        Size::new(260.0, 100.0),
    );
    let v_outer = state_for(
        ScrollAxis::Vertical,
        Size::new(300.0, 300.0),
        Size::new(300.0, 900.0),
    );
    let mixed = vec![
        frame_for(
            &theme,
            &v_outer,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Always,
            Rect::new(0.0, 0.0, 300.0, 300.0),
        ),
        frame_for(
            &theme,
            &h_inner,
            ScrollAxis::Horizontal,
            ScrollBarVisibility::Always,
            Rect::new(20.0, 20.0, 200.0, 100.0),
        ),
    ];
    let mut mixed_runtime = ScrollRuntime::new();
    let leftover = mixed_runtime.wheel_at(
        &mixed,
        Point::new(60.0, 60.0),
        Point::new(100.0, 40.0),
        1.0,
        ms(80),
    );
    assert_eq!(h_inner.offset(), Point::new(60.0, 0.0));
    assert_eq!(v_outer.offset(), Point::new(0.0, 40.0));
    assert_eq!(leftover, Point::new(40.0, 0.0), "外层纵向，不消费横向剩余");
}

#[test]
fn keyboard_scroll_consumes_one_container_in_chain() {
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    let (outer, inner, areas) = nested_fixture(&theme);
    let mut runtime = ScrollRuntime::new();
    let chain = scroll_chain_for_area(&areas, 1);
    assert_eq!(chain, vec![1, 0]);
    let step = scroll_line_step_dp(&theme);
    assert!(step > 0.0);
    // 内层有空间：内层消费（只滚一个容器），并记滚动条活动。
    assert_eq!(
        runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::LineDown, step, ms(10)),
        Some(1)
    );
    assert_eq!(inner.offset(), Point::new(0.0, step));
    assert_eq!(outer.offset(), Point::new(0.0, 0.0));
    assert!(
        inner
            .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
            .visible
    );
    // 内层到底（max 300）后，同一命令由外层消费。
    inner.scroll_to(Point::new(0.0, 300.0));
    assert_eq!(
        runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::LineDown, step, ms(20)),
        Some(0)
    );
    assert_eq!(inner.offset(), Point::new(0.0, 300.0));
    assert_eq!(outer.offset(), Point::new(0.0, step));
    // PageDown 用各容器自己的视口高度：内层在底部边界，外层从 0 翻一页 = 300。
    outer.scroll_to(Point::new(0.0, 0.0));
    assert_eq!(
        runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::PageDown, step, ms(30)),
        Some(0)
    );
    assert_eq!(outer.offset(), Point::new(0.0, 300.0));
    // PageUp：内层有空间时先由内层消费（用内层视口高 100）。
    inner.scroll_to(Point::new(0.0, 150.0));
    assert_eq!(
        runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::PageUp, step, ms(40)),
        Some(1)
    );
    assert_eq!(
        inner.offset(),
        Point::new(0.0, 50.0),
        "PageUp 按内层视口高 100 翻页"
    );
    // Home/End 只作用于纵向首尾；内层在首/尾时由外层消费。
    assert_eq!(
        runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::End, step, ms(50)),
        Some(1)
    );
    assert_eq!(inner.offset().y, 300.0);
    assert_eq!(
        runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::End, step, ms(60)),
        Some(0)
    );
    assert_eq!(outer.offset().y, 600.0, "外层 End 到 max 600");
    assert_eq!(
        runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::End, step, ms(70)),
        None,
        "都到底后无人消费"
    );
    assert_eq!(
        runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::Home, step, ms(80)),
        Some(1)
    );
    assert_eq!(inner.offset().y, 0.0);
    assert_eq!(
        runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::Home, step, ms(90)),
        Some(0)
    );
    assert_eq!(outer.offset().y, 0.0);
    // 轴不匹配：横向键在纵向链上无人消费。
    assert_eq!(
        runtime.key_scroll_in_chain(
            &areas,
            &chain,
            focus::ScrollCommand::LineLeft,
            step,
            ms(100)
        ),
        None
    );
    // 只有外层的链（焦点目标只属于外层内容）。
    let outer_chain = scroll_chain_for_point(&areas, Point::new(5.0, 5.0));
    assert_eq!(outer_chain, vec![0]);
    assert_eq!(
        runtime.key_scroll_in_chain(
            &areas,
            &outer_chain,
            focus::ScrollCommand::LineDown,
            step,
            ms(110)
        ),
        Some(0)
    );
    assert_eq!(outer.offset().y, step);
    // 锁定的内层被跳过：外层消费。
    inner.set_scroll_locked(true);
    assert_eq!(
        runtime.key_scroll_in_chain(
            &areas,
            &chain,
            focus::ScrollCommand::LineDown,
            step,
            ms(120)
        ),
        Some(0)
    );
    assert_eq!(outer.offset().y, 2.0 * step);
    // 键盘滚动导致的偏移变化在帧末发出（offset 等于最终值）。
    let flushed = runtime.flush_frame(&areas, ms(120), None);
    assert!(
        flushed
            .iter()
            .any(|(index, notification)| *index == 0 && notification.offset == outer.offset()),
        "外层键盘滚动应产生 on_scroll 通知"
    );
}

#[test]
fn pointer_press_routes_thumb_track_lock_and_visibility() {
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    let mut runtime = ScrollRuntime::new();
    // 单区域：视口 (0,0,300,100)、内容 300×400（max 300）；Always 显示。
    let state = vertical_state();
    let areas = vec![vertical_frame(&theme, &state, ScrollBarVisibility::Always)];
    let thumb_point = Point::new(294.0, 10.0); // 轨道 x 290..298、y 2..98；thumb y 2..26
    let track_point = Point::new(294.0, 80.0); // 轨道空白（thumb 下方）
    // 轨道外：不命中任何滚动条（指针属于内容）。
    let press = runtime.press_at(
        &areas,
        Point::new(100.0, 50.0),
        ms(0),
        &tokens,
        ReducedMotion::Full,
    );
    assert_eq!(press.area, None);
    assert_eq!(press.outcome, ScrollBarPressOutcome::Outside);
    assert!(!press.outcome.consumes_pointer());
    // 轨道按下：按一页（视口高 100）滚动、消费指针；偏移变化记 on_scroll。
    let press = runtime.press_at(&areas, track_point, ms(10), &tokens, ReducedMotion::Full);
    assert_eq!(press.area, Some(0));
    assert_eq!(
        press.outcome,
        ScrollBarPressOutcome::TrackPage { changed: true }
    );
    assert!(press.outcome.consumes_pointer());
    assert_eq!(state.offset(), Point::new(0.0, 100.0));
    assert!(
        state
            .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
            .visible
    );
    let flushed = runtime.flush_frame(&areas, ms(10), None);
    assert_eq!(flushed.len(), 1);
    assert_eq!(flushed[0].0, 0);
    assert_eq!(flushed[0].1.offset, Point::new(0.0, 100.0));
    // 回到顶部后按 thumb：开始拖动（本次不滚动），消费指针。
    state.scroll_to(Point::new(0.0, 0.0));
    let press = runtime.press_at(&areas, thumb_point, ms(20), &tokens, ReducedMotion::Full);
    assert_eq!(press.area, Some(0));
    assert_eq!(press.outcome, ScrollBarPressOutcome::ThumbDragStarted);
    assert!(press.outcome.consumes_pointer());
    assert!(state.is_dragging_scrollbar());
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
    // 拖动：抓取点 8、余量 72；y=46 → 0.5 → 150dp；离开轨道/窗口仍继续追踪并夹到两端。
    assert!(runtime.drag_pointer(&areas, 0, Point::new(294.0, 46.0), ms(30)));
    approx(state.offset().y, 150.0);
    assert!(runtime.drag_pointer(&areas, 0, Point::new(-200.0, 82.0), ms(40)));
    approx(state.offset().y, 300.0);
    assert!(runtime.drag_pointer(&areas, 0, Point::new(900.0, -50.0), ms(50)));
    approx(state.offset().y, 0.0);
    // 拖动不改变视口/内容/最大范围（overlay 不占内容布局、不引起重排）。
    assert_eq!(state.viewport(), Size::new(300.0, 100.0));
    assert_eq!(state.content_size(), Size::new(300.0, 400.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 300.0));
    // 越界区域下标：拖动/释放安全返回 false。
    assert!(!runtime.drag_pointer(&areas, 9, Point::new(294.0, 46.0), ms(55)));
    assert!(!ScrollRuntime::release_pointer(&areas, 9, ms(55)));
    // 松开：释放拖动并记活动；再松开不记；之后的移动不再改变偏移。
    assert!(ScrollRuntime::release_pointer(&areas, 0, ms(60)));
    assert!(!state.is_dragging_scrollbar());
    assert!(!runtime.drag_pointer(&areas, 0, Point::new(294.0, 46.0), ms(61)));
    assert!(!ScrollRuntime::release_pointer(&areas, 0, ms(62)));
    // 拖动与松开的最终偏移在帧末发出（offset 等于发出时偏移）。
    let flushed = runtime.flush_frame(&areas, ms(62), None);
    assert_eq!(flushed.len(), 1);
    assert_eq!(flushed[0].1.offset, state.offset());
    // 锁定：按 thumb/轨道 → Ignored（消费指针、不滚动、不开始拖动、不记滚动条活动）。
    let locked = vertical_state();
    locked.set_scroll_locked(true);
    let locked_areas = vec![frame_for(
        &theme,
        &locked,
        ScrollAxis::Vertical,
        ScrollBarVisibility::Always,
        Rect::new(0.0, 0.0, 300.0, 100.0),
    )];
    for point in [thumb_point, track_point] {
        let press = runtime.press_at(&locked_areas, point, ms(70), &tokens, ReducedMotion::Full);
        assert_eq!(press.area, Some(0));
        assert_eq!(press.outcome, ScrollBarPressOutcome::Ignored);
        assert!(press.outcome.consumes_pointer());
    }
    assert!(!locked.is_dragging_scrollbar());
    assert_eq!(locked.offset(), Point::new(0.0, 0.0));
    // Hidden 不命中、不拦截内容点击；Auto 未显示（无活动）时也不命中，活动后命中。
    let hidden_state = vertical_state();
    let hidden_areas = vec![frame_for(
        &theme,
        &hidden_state,
        ScrollAxis::Vertical,
        ScrollBarVisibility::Hidden,
        Rect::new(0.0, 0.0, 300.0, 100.0),
    )];
    let press = runtime.press_at(
        &hidden_areas,
        thumb_point,
        ms(80),
        &tokens,
        ReducedMotion::Full,
    );
    assert_eq!(press.area, None);
    assert_eq!(press.outcome, ScrollBarPressOutcome::Outside);
    assert!(!press.outcome.consumes_pointer());
    let auto_state = vertical_state();
    let auto_areas = vec![frame_for(
        &theme,
        &auto_state,
        ScrollAxis::Vertical,
        ScrollBarVisibility::Auto,
        Rect::new(0.0, 0.0, 300.0, 100.0),
    )];
    let press = runtime.press_at(
        &auto_areas,
        thumb_point,
        ms(90),
        &tokens,
        ReducedMotion::Full,
    );
    assert_eq!(press.area, None, "Auto 不可见时不命中滚动条");
    assert_eq!(press.outcome, ScrollBarPressOutcome::Outside);
    auto_state.note_scrollbar_activity(ms(90));
    let press = runtime.press_at(
        &auto_areas,
        thumb_point,
        ms(90),
        &tokens,
        ReducedMotion::Full,
    );
    assert_eq!(press.area, Some(0));
    assert_eq!(press.outcome, ScrollBarPressOutcome::ThumbDragStarted);
    assert!(press.outcome.consumes_pointer());
}

#[test]
fn focus_reveal_is_minimal_and_adjusts_outer_after_inner() {
    let theme = theme();
    let mut runtime = ScrollRuntime::new();
    // 外层视口 (0,0,300,300)、内容 300×900（max 600）；内层视口 (20,20,200,100)、内容 200×400（max 300）。
    let outer = state_for(
        ScrollAxis::Vertical,
        Size::new(300.0, 300.0),
        Size::new(300.0, 900.0),
    );
    let inner = state_for(
        ScrollAxis::Vertical,
        Size::new(200.0, 100.0),
        Size::new(200.0, 400.0),
    );
    let areas = vec![
        frame_for(
            &theme,
            &outer,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Always,
            Rect::new(0.0, 0.0, 300.0, 300.0),
        ),
        frame_for(
            &theme,
            &inner,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Always,
            Rect::new(20.0, 20.0, 200.0, 100.0),
        ),
    ];
    let chain = scroll_chain_for_area(&areas, 1);
    // 已完全可见：不滚动、不产生通知。
    assert!(!runtime.reveal_rect(&areas, &chain, Rect::new(30.0, 30.0, 80.0, 20.0), ms(10)));
    assert_eq!(inner.offset(), Point::new(0.0, 0.0));
    assert_eq!(outer.offset(), Point::new(0.0, 0.0));
    assert_eq!(runtime.flush_frame(&areas, ms(10), None), Vec::new());
    // 目标在内层视口下方（窗口 y 260..280）：内层最小必要滚入（底边 260 → 视口底 100 → 偏移 160，
    // 不居中）；滚完后目标位于内层视口内（窗口 100..120），外层无需再滚。
    assert!(runtime.reveal_rect(&areas, &chain, Rect::new(30.0, 260.0, 80.0, 20.0), ms(20)));
    approx(inner.offset().y, 160.0);
    assert_eq!(
        outer.offset(),
        Point::new(0.0, 0.0),
        "目标已在内层视口内，外层不滚"
    );
    // 目标在内层视口上方（窗口 y 0..10）：向上最小滚入（顶部对齐视口顶边 → 偏移 140）。
    assert!(runtime.reveal_rect(&areas, &chain, Rect::new(30.0, 0.0, 80.0, 10.0), ms(30)));
    approx(inner.offset().y, 140.0);
    assert_eq!(outer.offset(), Point::new(0.0, 0.0));

    // 内层视口部分超出外层视口底边（内层窗口 20..320、外层视口 0..300）：
    // 目标窗口 y 500..520 → 内层滚 200（底边 500 → 视口底 300），目标窗口变为 300..320；
    // 外层按内层滚动后的窗口位置只需再滚 20（若用旧矩形会误滚 220）。
    let outer2 = state_for(
        ScrollAxis::Vertical,
        Size::new(300.0, 300.0),
        Size::new(300.0, 900.0),
    );
    let inner2 = state_for(
        ScrollAxis::Vertical,
        Size::new(200.0, 300.0),
        Size::new(200.0, 1000.0),
    );
    let areas2 = vec![
        frame_for(
            &theme,
            &outer2,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Always,
            Rect::new(0.0, 0.0, 300.0, 300.0),
        ),
        frame_for(
            &theme,
            &inner2,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Always,
            Rect::new(20.0, 20.0, 200.0, 300.0),
        ),
    ];
    let chain2 = scroll_chain_for_area(&areas2, 1);
    assert!(runtime.reveal_rect(&areas2, &chain2, Rect::new(30.0, 500.0, 80.0, 20.0), ms(40)));
    approx(inner2.offset().y, 200.0);
    approx(outer2.offset().y, 20.0);
    // 焦点滚入是程序化滚动：两处偏移变化都发 on_scroll，offset 等于最终值、final_offset=true。
    let flushed = runtime.flush_frame(&areas2, ms(40), None);
    assert_eq!(flushed.len(), 2);
    for (index, notification) in &flushed {
        let state = if *index == 0 { &outer2 } else { &inner2 };
        assert_eq!(notification.offset, state.offset());
        assert!(notification.final_offset);
    }
    // 再次滚入同一目标：已可见，不重复滚动、不发通知。
    assert!(!runtime.reveal_rect(&areas2, &chain2, Rect::new(30.0, 280.0, 80.0, 20.0), ms(50)));
    assert_eq!(runtime.flush_frame(&areas2, ms(50), None), Vec::new());
}
