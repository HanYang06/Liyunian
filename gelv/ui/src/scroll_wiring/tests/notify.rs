#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn notifier_emits_once_per_change_and_tracks_final_offset() {
    let state = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 400.0)); // max 300
    let mut notifier = ScrollNotifier::new(state.offset());
    // 没有变化不触发。
    assert!(!notifier.has_pending());
    assert_eq!(notifier.flush(&state, ms(0), None), None);
    assert_eq!(notifier.emitted_offset(), Point::new(0.0, 0.0));

    // 偏移实际变化：note_change 记 pending，帧末 flush 一次。
    state.scroll_to(Point::new(0.0, 40.0));
    notifier.note_change(&state);
    assert!(notifier.has_pending());
    assert_eq!(notifier.pending_offset(), Some(Point::new(0.0, 40.0)));
    assert_eq!(
        notifier.flush(&state, ms(0), None),
        Some(ScrollNotification {
            offset: Point::new(0.0, 40.0),
            final_offset: true,
        })
    );
    assert_eq!(notifier.emitted_offset(), Point::new(0.0, 40.0));
    assert!(!notifier.has_pending());
    // 同一帧再 flush 不重复发；偏移未变时 note_change 不触发。
    assert_eq!(notifier.flush(&state, ms(0), None), None);
    state.scroll_to(Point::new(0.0, 40.0));
    notifier.note_change(&state);
    assert!(!notifier.has_pending());
    assert_eq!(notifier.flush(&state, ms(1), None), None);

    // 回到上次已通知的偏移：撤销 pending，不发。
    state.scroll_to(Point::new(0.0, 80.0));
    notifier.note_change(&state);
    assert!(notifier.has_pending());
    state.scroll_to(Point::new(0.0, 40.0));
    notifier.note_change(&state);
    assert!(!notifier.has_pending());
    assert_eq!(notifier.flush(&state, ms(2), None), None);

    // 纯布局导致的收敛：未调用 note_change 不触发；sync 把基线对齐而不发通知。
    state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 10.0)); // max 0 → offset 0
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
    notifier.sync(&state);
    assert_eq!(notifier.emitted_offset(), Point::new(0.0, 0.0));
    assert_eq!(notifier.flush(&state, ms(3), None), None);

    // 已有 pending 时布局夹取：pending 保留旧值直到 sync/flush；flush 发出夹取后的最终偏移。
    state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
    state.scroll_to(Point::new(0.0, 120.0));
    notifier.note_change(&state);
    assert_eq!(notifier.pending_offset(), Some(Point::new(0.0, 120.0)));
    state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 105.0)); // max 5 → offset 5
    assert_eq!(state.offset(), Point::new(0.0, 5.0));
    assert_eq!(
        notifier.pending_offset(),
        Some(Point::new(0.0, 120.0)),
        "布局本身不刷新 pending"
    );
    assert_eq!(
        notifier.flush(&state, ms(4), None),
        Some(ScrollNotification {
            offset: Point::new(0.0, 5.0),
            final_offset: true,
        }),
        "布局夹取后发出的偏移等于发出时的 state.offset()"
    );
}

#[test]
fn notifier_time_window_keeps_pending_and_reports_deadline() {
    let state = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
    let window = Some(ms(100));
    let mut notifier = ScrollNotifier::new(state.offset());
    // 无 pending：无 deadline。
    assert_eq!(notifier.next_deadline(ms(1000), window), None);

    state.scroll_to(Point::new(0.0, 50.0));
    notifier.note_change(&state);
    assert_eq!(
        notifier.next_deadline(ms(1000), window),
        Some(ms(1000)),
        "首次可立即发"
    );
    assert_eq!(
        notifier.flush(&state, ms(1000), window),
        Some(ScrollNotification {
            offset: Point::new(0.0, 50.0),
            final_offset: true,
        })
    );
    // 窗口内再次变化：flush 返回 None 并保留 pending；deadline 指向窗口结束。
    state.scroll_to(Point::new(0.0, 80.0));
    notifier.note_change(&state);
    assert_eq!(notifier.next_deadline(ms(1050), window), Some(ms(1100)));
    assert_eq!(notifier.flush(&state, ms(1050), window), None);
    assert!(notifier.has_pending());
    assert_eq!(notifier.pending_offset(), Some(Point::new(0.0, 80.0)));
    // 窗口内又变一次：pending 更新为最新偏移，仍不发。
    state.scroll_to(Point::new(0.0, 90.0));
    notifier.note_change(&state);
    assert_eq!(notifier.flush(&state, ms(1070), window), None);
    assert_eq!(notifier.pending_offset(), Some(Point::new(0.0, 90.0)));
    // 到期：发出最新偏移（不是最早的 80）；之后无 pending、无 deadline。
    assert_eq!(notifier.next_deadline(ms(1100), window), Some(ms(1100)));
    assert_eq!(
        notifier.flush(&state, ms(1100), window),
        Some(ScrollNotification {
            offset: Point::new(0.0, 90.0),
            final_offset: true,
        })
    );
    assert!(!notifier.has_pending());
    assert_eq!(notifier.next_deadline(ms(1100), window), None);
    // 没有时间窗口时每帧都可发（同一帧由运行时只调用一次 flush）。
    state.scroll_to(Point::new(0.0, 100.0));
    notifier.note_change(&state);
    assert_eq!(
        notifier.flush(&state, ms(1101), None),
        Some(ScrollNotification {
            offset: Point::new(0.0, 100.0),
            final_offset: true,
        })
    );
    state.scroll_to(Point::new(0.0, 110.0));
    notifier.note_change(&state);
    assert_eq!(
        notifier.flush(&state, ms(1102), None),
        Some(ScrollNotification {
            offset: Point::new(0.0, 110.0),
            final_offset: true,
        })
    );
}

#[test]
fn notifier_reports_intermediate_animation_updates_until_final() {
    let theme = theme();
    let tokens = TransitionTokens::from_theme(&theme);
    let state = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
    let mut notifier = ScrollNotifier::new(state.offset());
    let started = state.scroll_to_animated(
        Point::new(0.0, 200.0),
        &tokens,
        ReducedMotion::Full,
        ms(1000),
    );
    assert!(started, "Full 模式下应启动 ScrollTo 动画");
    assert!(state.is_animating());
    // 动画中帧：每次偏移变化都发通知，final_offset=false（偏移还会继续）。
    let changed = state.advance(ms(1040));
    assert!(changed);
    notifier.note_change(&state);
    let notification = notifier
        .flush(&state, ms(1040), None)
        .expect("动画中帧应发通知");
    assert_eq!(notification.offset, state.offset());
    assert!(!notification.final_offset);
    assert!(state.offset().y > 0.0 && state.offset().y < 200.0);
    // 到达终点：最后一次通知 final_offset=true，偏移等于最终值；再 flush 不重复发。
    let changed = state.advance(ms(5000));
    assert!(changed);
    notifier.note_change(&state);
    let notification = notifier
        .flush(&state, ms(5000), None)
        .expect("动画结束帧应发最终通知");
    assert_eq!(notification.offset, state.offset());
    assert_eq!(state.offset(), Point::new(0.0, 200.0));
    assert!(notification.final_offset);
    assert!(!state.is_animating());
    assert_eq!(notifier.flush(&state, ms(5000), None), None);
    // 程序化立即滚动与动画共用同一偏移路径：note_change + flush 发出最终值。
    state.scroll_to(Point::new(0.0, 60.0));
    notifier.note_change(&state);
    assert_eq!(
        notifier.flush(&state, ms(5010), None),
        Some(ScrollNotification {
            offset: Point::new(0.0, 60.0),
            final_offset: true,
        })
    );
    // 减少动态效果：动画立即完成，不产生中间帧；一次通知即最终值。
    let instant = state.scroll_to_animated(
        Point::new(0.0, 150.0),
        &tokens,
        ReducedMotion::Reduced,
        ms(6000),
    );
    assert!(!instant);
    assert!(!state.is_animating());
    assert_eq!(state.offset(), Point::new(0.0, 150.0));
    notifier.note_change(&state);
    assert_eq!(
        notifier.flush(&state, ms(6000), None),
        Some(ScrollNotification {
            offset: Point::new(0.0, 150.0),
            final_offset: true,
        })
    );
}

#[test]
fn realization_delta_tracks_new_recycled_and_pinned_items() {
    let theme = theme();
    let list = list_fixture(&theme);
    let first = list.realized();
    // 首次：全部新建，没有回收。可见 5 项（60 / 12）+ 下方 overscan 2 项 → 0..7。
    assert_eq!(list.visible_range(), 0..5);
    assert_eq!(first.range(), 0..7);
    let delta = realization_delta(&[], &first);
    assert_eq!(delta.realized, vec![0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(delta.newly_realized, delta.realized);
    assert_eq!(delta.recycled, Vec::<usize>::new());

    // 同帧再次计算：无新增、无回收（保留项复用已有元素，不重建）。
    let delta = realization_delta(&delta.realized, &list.realized());
    assert_eq!(delta.newly_realized, Vec::<usize>::new());
    assert_eq!(delta.recycled, Vec::<usize>::new());
    assert_eq!(delta.realized, vec![0, 1, 2, 3, 4, 5, 6]);

    // 滚动到中部（偏移 600 → 可见 50..55，实现 48..57）：新进入区间的新建，离开区间的回收。
    list.scroll_state().scroll_to(Point::new(0.0, 50.0 * 12.0));
    assert_eq!(list.visible_range(), 50..55);
    let second = list.realized();
    assert_eq!(second.range(), 48..57);
    let delta = realization_delta(&[0, 1, 2, 3, 4, 5, 6], &second);
    assert_eq!(delta.realized, second.indices());
    assert_eq!(delta.newly_realized, (48..57).collect::<Vec<_>>());
    assert_eq!(delta.recycled, vec![0, 1, 2, 3, 4, 5, 6]);

    // 活动项与固定项（焦点/浮层锚点）不在可见区间也保持实现：本帧新建，且不回收。
    list.set_active_key(Some(80));
    assert!(list.pin_key(90, FixedItemKind::Focus));
    assert!(list.pin_key(70, FixedItemKind::OverlayAnchor));
    let third = list.realized();
    let delta = realization_delta(&second.indices(), &third);
    assert_eq!(delta.newly_realized, vec![70, 80, 90]);
    assert!(delta.recycled.is_empty(), "可见区间未变，没有回收");
    assert_eq!(third.fixed(), &[70, 80, 90]);

    // 滚回顶部：实现区间回到 0..7；上一帧的可见项全部回收，固定项持续实现（保留，不再新建）。
    list.scroll_state().scroll_to(Point::new(0.0, 0.0));
    let fourth = list.realized();
    assert_eq!(fourth.range(), 0..7);
    assert_eq!(fourth.fixed(), &[70, 80, 90]);
    let delta = realization_delta(&third.indices(), &fourth);
    assert_eq!(delta.newly_realized, vec![0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(delta.recycled, (48..57).collect::<Vec<_>>());
    for kept in [70, 80, 90] {
        assert!(
            !delta.newly_realized.contains(&kept),
            "固定项 {kept} 应保留而非重建"
        );
        assert!(!delta.recycled.contains(&kept), "固定项 {kept} 不应被回收");
    }
    // previous 不需要排序；输出始终升序去重。
    let delta = realization_delta(&[6, 0, 0, 4, 2], &fourth);
    assert_eq!(
        delta.realized,
        (0..7).chain([70, 80, 90]).collect::<Vec<_>>()
    );
    assert_eq!(delta.newly_realized, vec![1, 3, 5, 70, 80, 90]);
    assert_eq!(delta.recycled, Vec::<usize>::new());
}

#[test]
fn virtual_list_pending_correction_and_semantics_feed_runtime() {
    let theme = theme();
    let overlay = ScrollBarOverlaySpec::from_theme(&theme);
    let list: VirtualListState<u32> = VirtualListState::new();
    list.set_item_height(VirtualItemHeight::estimated(tokens::SPACE_4), &theme);
    assert_eq!(list.set_keys(0..20), Ok(()));
    list.set_overscan(2);
    list.set_viewport(Size::new(300.0, 120.0)); // 10 × 12dp 可见
    // 第 10 项未实测：按估计落点（Start → 120dp），进入待修正；运行时对该实现项测量并回填。
    list.scroll_to_index(10, ScrollAlign::Start);
    assert_eq!(
        list.scroll_request_status(),
        ScrollRequestStatus::PendingCorrection
    );
    approx(list.offset().y, 120.0);
    // 目标实测 30dp：按真实高度修正一次（Start 下目标顶部不变），请求完成。
    assert_eq!(list.report_item_height_at(10, 30.0), Ok(()));
    assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
    approx(list.offset().y, 120.0);
    // 再取几何：总高度/最大偏移随实测回填（19 × 12 + 30 = 258 → max 138）。
    let geometry = virtual_list_geometry(&list, Rect::new(0.0, 0.0, 300.0, 120.0), &overlay);
    approx(list.total_height(), 258.0);
    assert_eq!(geometry.content, Size::new(300.0, 258.0));
    assert_eq!(geometry.max_offset, Point::new(0.0, 138.0));
    assert_eq!(geometry.offset, Point::new(0.0, 120.0));
    let bar = geometry.vertical_bar.expect("纵向滚动条");
    approx(bar.track.size.height, 116.0); // 120 − 2 × 2
    approx(bar.thumb_length, 116.0 * 120.0 / 258.0);

    // 按 key 定位到视口上方的 key 2（Nearest → 顶部 24dp）：目标未实测 → 待修正。
    list.scroll_to_key(2);
    assert_eq!(
        list.scroll_request_status(),
        ScrollRequestStatus::PendingCorrection
    );
    approx(list.offset().y, 24.0);
    // 目标实测 20dp（比估计多 8dp）：目标顶部不变、落点不变，请求完成；总高度 +8。
    assert_eq!(list.report_item_height_at(2, 20.0), Ok(()));
    assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
    approx(list.offset().y, 24.0);
    approx(list.total_height(), 266.0);

    // 语义 Collection 由模型给出：total/active/selected/realized；未实现项仍计入 total。
    list.set_active_key(Some(15));
    list.set_selected_key(Some(0));
    let semantics = list.semantics();
    assert_eq!(semantics.total, 20);
    assert_eq!(semantics.active_index, Some(15));
    assert_eq!(semantics.selected_index, Some(0));
    assert!(
        semantics.realized.contains(15),
        "活动项即使不可见也实现并计入集合"
    );
    assert_eq!(semantics.realized.indices(), list.realized().indices());
    let _container = semantics.container();
    assert!(semantics.item(15).is_some());
    assert!(semantics.item(20).is_none());
    assert!(semantics.active().is_some());
    assert!(semantics.selected().is_some());
}
