#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn notifier_window_deadlines_and_animation() {
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    let state = vertical_state();
    let areas = vec![vertical_frame(&theme, &state, ScrollBarVisibility::Auto)];
    let mut runtime = ScrollRuntime::new();
    // 挂载/首帧布局建立基线（当前偏移 0）；之后 update 的程序化滚动才被观察为“变化”。
    runtime.sync_areas(&areas);
    // 空闲：无动画、无滚动条活动、无 pending → 无截止时间（不请求帧）。
    assert_eq!(
        runtime.next_deadline(&areas, ms(0), &tokens, ReducedMotion::Full, None),
        None
    );

    // 程序化修改（update 里 scroll_to）：布局前观察 → 记滚动条活动与 on_scroll 变化。
    state.scroll_to(Point::new(0.0, 50.0));
    assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(1000)));
    assert!(
        state
            .scrollbar_presence(ms(1000), &tokens, ReducedMotion::Full)
            .visible,
        "程序化滚动被观察后滚动条显示"
    );
    let window = Some(ms(100));
    let flushed = runtime.flush_frame(&areas, ms(1000), window);
    assert_eq!(flushed.len(), 1);
    assert_eq!(flushed[0].1.offset, Point::new(0.0, 50.0));
    state.scroll_to(Point::new(0.0, 80.0));
    assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(1050)));
    assert!(
        !runtime.note_programmatic(std::slice::from_ref(&state), ms(1060)),
        "偏移未变不重复观察"
    );
    assert!(
        runtime.flush_frame(&areas, ms(1050), window).is_empty(),
        "时间窗口内不发，保留 pending"
    );
    // 下一帧截止时间：notifier 窗口到期 1100（滚动条空闲 2050 更晚）→ 取较早者 1100。
    assert_eq!(
        runtime.next_deadline(&areas, ms(1050), &tokens, ReducedMotion::Full, window),
        Some(ms(1100))
    );
    state.scroll_to(Point::new(0.0, 90.0));
    assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(1080)));
    let flushed = runtime.flush_frame(&areas, ms(1100), window);
    assert_eq!(flushed.len(), 1);
    assert_eq!(
        flushed[0].1.offset,
        Point::new(0.0, 90.0),
        "到期发出最新偏移"
    );
    assert!(!runtime.note_programmatic(std::slice::from_ref(&state), ms(1101)));
    assert_eq!(runtime.flush_frame(&areas, ms(1101), window), Vec::new());
    // 滚动条淡出：最后活动在 1080 → 空闲结束 2080，之后按 ScrollbarFade（fast=90ms）淡出到 2170。
    assert_eq!(
        runtime.next_deadline(&areas, ms(1101), &tokens, ReducedMotion::Full, None),
        Some(ms(2080))
    );
    let fade_end =
        ms(2080) + tokens.duration(StandardTransition::ScrollbarFade.timing().duration());
    assert_eq!(fade_end, ms(2170));
    assert_eq!(
        runtime.next_deadline(&areas, ms(2080), &tokens, ReducedMotion::Full, None),
        Some(fade_end)
    );
    assert!(
        !state
            .scrollbar_presence(fade_end, &tokens, ReducedMotion::Full)
            .visible
    );
    assert_eq!(
        runtime.next_deadline(&areas, fade_end, &tokens, ReducedMotion::Full, None),
        Some(fade_end),
        "淡出结束当刻仍返回一次结束时刻（重绘隐藏态）"
    );
    assert_eq!(
        runtime.next_deadline(&areas, fade_end + ms(1), &tokens, ReducedMotion::Full, None),
        None,
        "淡出结束之后且无 pending → 空闲"
    );

    // 程序化动画（用 Hidden 滚动条避免淡出截止时间干扰）：推进、通知 final_offset、动画结束截止时间。
    let anim = vertical_state();
    let anim_areas = vec![frame_for(
        &theme,
        &anim,
        ScrollAxis::Vertical,
        ScrollBarVisibility::Hidden,
        Rect::new(0.0, 0.0, 300.0, 100.0),
    )];
    let mut anim_runtime = ScrollRuntime::new();
    assert_eq!(
        anim_runtime.next_deadline(&anim_areas, ms(2000), &tokens, ReducedMotion::Full, None),
        None
    );
    let started = anim.scroll_to_animated(
        Point::new(0.0, 200.0),
        &tokens,
        ReducedMotion::Full,
        ms(2000),
    );
    assert!(started, "Full 模式下应启动 ScrollTo 动画");
    let end = anim.animation_end().expect("动画有结束时刻");
    assert!(end > ms(2000));
    assert_eq!(
        anim_runtime.next_deadline(&anim_areas, ms(2000), &tokens, ReducedMotion::Full, None),
        Some(end),
        "动画期间截止时间为动画结束时刻"
    );
    assert!(anim_runtime.advance_animations(std::slice::from_ref(&anim), ms(2040)));
    let mid = anim.offset();
    assert!(mid.y > 0.0 && mid.y < 200.0);
    let flushed = anim_runtime.flush_frame(&anim_areas, ms(2040), None);
    assert_eq!(flushed.len(), 1);
    assert_eq!(flushed[0].1.offset, mid);
    assert!(!flushed[0].1.final_offset, "动画中间帧 final_offset=false");
    assert_eq!(
        anim_runtime.next_deadline(&anim_areas, ms(2040), &tokens, ReducedMotion::Full, None),
        Some(end)
    );
    // 到达终点：advance 落到目标并结束动画 → 最终通知 final_offset=true、偏移为最终值。
    assert!(anim_runtime.advance_animations(std::slice::from_ref(&anim), end + ms(1)));
    assert_eq!(anim.offset(), Point::new(0.0, 200.0));
    assert!(!anim.is_animating());
    let flushed = anim_runtime.flush_frame(&anim_areas, end + ms(1), None);
    assert_eq!(flushed.len(), 1);
    assert_eq!(flushed[0].1.offset, Point::new(0.0, 200.0));
    assert!(flushed[0].1.final_offset);
    assert_eq!(
        anim_runtime.next_deadline(&anim_areas, end + ms(1), &tokens, ReducedMotion::Full, None),
        None,
        "动画结束且无滚动条淡出/无 pending → 空闲"
    );
    // 无动画时 advance 不改变偏移、不请求帧。
    assert!(!anim_runtime.advance_animations(std::slice::from_ref(&anim), end + ms(50)));
}

#[test]
fn layout_clamp_does_not_trigger_on_scroll_and_flush_reports_clamped_offset() {
    let theme = theme();
    let state = vertical_state();
    let areas = vec![vertical_frame(&theme, &state, ScrollBarVisibility::Hidden)];
    let mut runtime = ScrollRuntime::new();
    // 首帧布局建立基线（偏移 0）；程序化滚到 120 并发出（基线 = 120）。
    runtime.sync_areas(&areas);
    state.scroll_to(Point::new(0.0, 120.0));
    assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(3000)));
    assert_eq!(runtime.flush_frame(&areas, ms(3000), None).len(), 1);
    // 布局把内容缩短（max 5）：偏移夹取到 5（未调用 note_programmatic）→ 纯布局收敛不触发。
    state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 105.0));
    assert_eq!(state.offset(), Point::new(0.0, 5.0));
    runtime.sync_areas(&areas);
    assert!(
        runtime.flush_frame(&areas, ms(3010), None).is_empty(),
        "纯布局夹取不触发 on_scroll"
    );
    // 内容恢复后程序化滚到 120 并发出；再改到 200（pending），布局夹取到 5：
    // flush 先同步到夹取后的最终偏移，发出的是 5（不是旧 pending 的 200）。
    state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
    state.scroll_to(Point::new(0.0, 120.0));
    assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(3020)));
    assert_eq!(runtime.flush_frame(&areas, ms(3020), None).len(), 1);
    state.scroll_to(Point::new(0.0, 200.0));
    assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(3030)));
    state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 105.0)); // 偏移夹到 5
    assert_eq!(state.offset(), Point::new(0.0, 5.0));
    runtime.sync_areas(&areas);
    let flushed = runtime.flush_frame(&areas, ms(3040), None);
    assert_eq!(flushed.len(), 1);
    assert_eq!(
        flushed[0].1.offset,
        Point::new(0.0, 5.0),
        "布局夹取后发出的是最终偏移"
    );
}

#[test]
fn rebuild_keeps_notifier_by_handle_identity_and_prune_drops_unmounted() {
    let theme = theme();
    let state = vertical_state();
    let areas = vec![vertical_frame(&theme, &state, ScrollBarVisibility::Hidden)];
    let mut runtime = ScrollRuntime::new();
    runtime.sync_areas(&areas);
    state.scroll_to(Point::new(0.0, 40.0));
    assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(10)));
    assert_eq!(runtime.flush_frame(&areas, ms(10), None).len(), 1);
    // 重建：同一句柄的新帧快照（父层持有同一 ScrollState）；节流基线不丢、不重复通知。
    let rebuilt = vec![vertical_frame(&theme, &state, ScrollBarVisibility::Hidden)];
    runtime.sync_areas(&rebuilt);
    assert!(
        runtime.flush_frame(&rebuilt, ms(20), None).is_empty(),
        "重建后基线保留，不重复通知"
    );
    assert_eq!(
        state.offset(),
        Point::new(0.0, 40.0),
        "父层句柄跨重建保持偏移"
    );
    // 卸载后 prune 清掉记录；同一句柄重新挂载时以当前偏移为基线（不补发离线期间的修改）。
    runtime.sync_areas(&[]);
    state.scroll_to(Point::new(0.0, 80.0));
    runtime.sync_areas(&rebuilt);
    assert!(
        runtime.flush_frame(&rebuilt, ms(30), None).is_empty(),
        "重新挂载只对齐基线，不补发"
    );
    // 新句柄（不同 ScrollState 实例）不与旧句柄共享记录。
    let other = vertical_state();
    assert_ne!(other.handle_id(), state.handle_id());
    let other_areas = vec![frame_for(
        &theme,
        &other,
        ScrollAxis::Vertical,
        ScrollBarVisibility::Hidden,
        Rect::new(0.0, 0.0, 300.0, 100.0),
    )];
    runtime.sync_areas(&other_areas);
    other.scroll_to(Point::new(0.0, 60.0));
    assert!(runtime.note_programmatic(std::slice::from_ref(&other), ms(40)));
    let flushed = runtime.flush_frame(&other_areas, ms(40), None);
    assert_eq!(flushed.len(), 1);
    assert_eq!(flushed[0].1.offset, Point::new(0.0, 60.0));
}

#[test]
fn scroll_placeholder_lays_content_by_offset_and_clips_hit_testing() {
    #[derive(Clone, Debug, PartialEq)]
    enum Msg {
        Scrolled,
    }
    let theme = theme();
    let state = ScrollState::new();
    // 内容：一个固定高度（比视口高）的 Box；视口：固定宽高的占位盒（经 ScrollArea 节点构造）。
    let content = LayoutBox::new().height(SizeRule::hug()).child(
        LayoutBox::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fixed(tokens::SPACE_10)),
    );
    let mut placeholder = LayoutBox::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_7))
        .clip(true)
        .child(content);
    placeholder.layout = Some(Arc::new(ScrollViewportLayout::new(
        state.clone(),
        ScrollAxis::Vertical,
        ScrollBarVisibility::Always,
    )));
    let laid = placeholder.layout(&theme, Size::new(1280.0, 800.0));
    let viewport = state.viewport();
    assert!(
        viewport.width > 0.0 && viewport.height > 0.0,
        "视口由占位盒规则决定"
    );
    assert!(
        state.max_offset().y > 0.0,
        "内容自然高度大于视口 → 可滚动：{:?}",
        state.max_offset()
    );
    assert_eq!(state.axis(), ScrollAxis::Vertical, "arrange 写回滚动轴");
    assert_eq!(
        state.scrollbar_visibility(),
        ScrollBarVisibility::Always,
        "arrange 写回显隐策略"
    );
    assert_eq!(
        laid.children.len(),
        1,
        "占位盒的子项 = 平移/裁剪后的内容 laid 子树"
    );
    let viewport_rect = laid.geometry.border_box;
    let content_laid = &laid.children[0];
    // 未滚动：内容原点 = 视口原点；内容根的自然高度 > 视口高度（超出视口）。
    assert!((content_laid.geometry.border_box.origin.y - viewport_rect.origin.y).abs() < 1e-9);
    assert!(content_laid.geometry.border_box.size.height > viewport_rect.size.height);
    // 内容子树的有效裁剪 = 视口（祖先裁剪 ∩ 占位盒 clip）；被裁掉的部分不命中。
    let clip = viewport_rect;
    assert_eq!(content_laid.geometry.effective_clip, Some(clip));
    assert!(
        content_laid.geometry.hit_rect.size.height <= viewport_rect.size.height + 1e-9,
        "内容命中矩形裁到视口：{:?}",
        content_laid.geometry.hit_rect
    );
    // 滚动后内容整体上移：内容原点 = 视口原点 − 偏移；裁剪保持视口。
    state.scroll_to(Point::new(0.0, 20.0));
    let offset = state.offset();
    assert!(offset.y > 0.0);
    let laid = placeholder.layout(&theme, Size::new(1280.0, 800.0));
    let scrolled = &laid.children[0];
    assert!(
        (scrolled.geometry.border_box.origin.y - (viewport_rect.origin.y - offset.y)).abs() < 1e-9,
        "内容按偏移平移：{} vs {}",
        scrolled.geometry.border_box.origin.y,
        viewport_rect.origin.y - offset.y
    );
    assert_eq!(scrolled.geometry.effective_clip, Some(clip));
    // 内容里的子项（文本/交互目标路径下的节点）同样平移并裁到视口。
    assert_eq!(scrolled.children.len(), 1);
    let child = &scrolled.children[0];
    assert!(
        (child.geometry.border_box.origin.y - (viewport_rect.origin.y - offset.y)).abs() < 1e-9
    );
    assert_eq!(child.geometry.effective_clip, Some(clip));
    assert!(child.geometry.hit_rect.size.height <= viewport_rect.size.height + 1e-9);
    // 挂载元数据：共享句柄、滚动条策略、on_scroll 模板与 lowered 占位盒路径。
    let with: Element<Msg> = ScrollArea::new(state.clone())
        .on_scroll(Msg::Scrolled)
        .child(LayoutBox::new())
        .into();
    let node = with.as_scroll().expect("ScrollArea 产出 ScrollNode");
    let mount = ScrollMount::new(node, &[1, 0]);
    assert_eq!(mount.on_scroll, Some(Msg::Scrolled));
    assert_eq!(mount.box_path, vec![1, 0]);
    assert_eq!(
        mount.state.handle_id(),
        state.handle_id(),
        "挂载点共享同一句柄"
    );
    // 占位盒：与节点宽高规则一致、clip(true)、单一内容子项、layout 为滚动视口布局。
    let placeholder = scroll_placeholder(node, Some(LayoutBox::new()));
    assert_eq!(placeholder.children.len(), 1);
    assert!(placeholder.clip);
    assert!(placeholder.layout.is_some());
}
