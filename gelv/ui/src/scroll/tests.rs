//! 纯逻辑单元测试：Fenwick 高度索引、清洗/夹取 helper、滚动链/键盘单容器规则、滚动条几何与
//! 拖拽映射、虚拟列表的实现区间与待修正请求。集成测试见 `tests/scroll*.rs`。

#[allow(clippy::wildcard_imports)]
use super::*;
use crate::geometry::Rect;
use crate::scroll::state::{clamp_point, compute_max, rect_is_finite, sanitize_point};
use crate::scroll::virtual_index::HeightIndex;
use crate::scroll_wiring::test_support::approx;
use crate::tokens;

#[test]
fn height_index_prefix_bounds_and_updates() {
    let mut index = HeightIndex::build(&[10.0, 20.0, 30.0, 5.0]);
    approx(index.total(), 65.0);
    approx(index.prefix(0), 0.0);
    approx(index.prefix(1), 10.0);
    approx(index.prefix(2), 30.0);
    approx(index.prefix(4), 65.0);
    approx(index.prefix(99), 65.0);
    assert_eq!(index.count_le(0.0), 0);
    assert_eq!(index.count_le(10.0), 1);
    assert_eq!(index.count_le(29.9), 1);
    assert_eq!(index.count_le(30.0), 2);
    assert_eq!(index.count_le(65.0), 4);
    assert_eq!(index.count_start_lt(0.0), 0);
    assert_eq!(index.count_start_lt(10.0), 1);
    assert_eq!(index.count_start_lt(30.0), 2);
    assert_eq!(index.count_start_lt(59.9), 3);
    assert_eq!(index.count_start_lt(60.0), 3);
    assert_eq!(index.count_start_lt(60.1), 4);
    assert_eq!(index.count_start_lt(65.0), 4);
    index.add(1, 5.0);
    approx(index.total(), 70.0);
    approx(index.prefix(2), 35.0);
    assert_eq!(index.count_le(35.0), 2);
    assert_eq!(index.count_start_lt(35.0), 2);
    assert_eq!(HeightIndex::build(&[]).count_start_lt(1.0), 0);
}

#[test]
fn sanitize_and_clamp_helpers_are_defensive() {
    let size = sanitize_size(Size::new(f64::NAN, -4.0));
    assert_eq!(size, Size::new(0.0, 0.0));
    let size = sanitize_size(Size::new(f64::INFINITY, 12.0));
    assert_eq!(size, Size::new(0.0, 12.0));
    assert_eq!(
        sanitize_point(Point::new(f64::NAN, 3.0)),
        Point::new(0.0, 3.0)
    );
    let max = compute_max(
        Size::new(100.0, 50.0),
        Size::new(250.0, 20.0),
        ScrollAxis::Both,
    );
    assert_eq!(max, Point::new(150.0, 0.0));
    let max = compute_max(
        Size::new(100.0, 50.0),
        Size::new(250.0, 120.0),
        ScrollAxis::Vertical,
    );
    assert_eq!(max, Point::new(0.0, 70.0));
    assert_eq!(
        clamp_point(
            Point::new(f64::INFINITY, f64::NEG_INFINITY),
            Point::new(10.0, 20.0)
        ),
        Point::new(10.0, 0.0)
    );
    assert!(!rect_is_finite(&Rect::new(0.0, f64::NAN, 1.0, 1.0)));
    assert!(rect_is_finite(&Rect::new(0.0, 0.0, 1.0, 1.0)));
}

#[test]
fn reconcile_bounds_clamps_offset_target_and_axes() {
    let state = ScrollState::new();
    state.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 300.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 200.0));
    state.scroll_to(Point::new(50.0, 150.0));
    // 默认纵向轴：横向目标被夹到 0。
    assert_eq!(state.offset(), Point::new(0.0, 150.0));
    assert_eq!(state.target(), Point::new(0.0, 150.0));
    // 内容缩短：偏移按新的最大值收敛，不保留越界值。
    state.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 200.0));
    assert_eq!(state.offset(), Point::new(0.0, 100.0));
    assert_eq!(state.target(), Point::new(0.0, 100.0));
    state.set_axis(ScrollAxis::Both);
    state.set_metrics(Size::new(100.0, 100.0), Size::new(300.0, 200.0));
    assert_eq!(state.max_offset(), Point::new(200.0, 100.0));
    state.scroll_to(Point::new(40.0, 50.0));
    assert_eq!(state.offset(), Point::new(40.0, 50.0));
    state.set_axis(ScrollAxis::Vertical);
    assert_eq!(state.max_offset(), Point::new(0.0, 100.0));
    assert_eq!(state.offset(), Point::new(0.0, 50.0));
    // 负/非有限尺寸按 0 处理，不产生 NaN 偏移。
    state.set_metrics(Size::new(f64::NAN, -1.0), Size::new(f64::INFINITY, -5.0));
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 0.0));
}

#[test]
fn scroll_by_consumes_per_axis_and_reports_leftover() {
    let state = ScrollState::new();
    state.set_axis(ScrollAxis::Both);
    state.set_metrics(Size::new(100.0, 100.0), Size::new(300.0, 300.0));
    let leftover = state.scroll_by(Point::new(250.0, 50.0));
    assert_eq!(leftover, Point::new(50.0, 0.0));
    assert_eq!(state.offset(), Point::new(200.0, 50.0));
    assert_eq!(
        state.scroll_by(Point::new(-10.0, 0.0)),
        Point::new(0.0, 0.0)
    );
    assert_eq!(state.offset(), Point::new(190.0, 50.0));
    let leftover = state.scroll_by(Point::new(0.0, 1000.0));
    assert_eq!(leftover, Point::new(0.0, 850.0));
    assert_eq!(state.offset(), Point::new(190.0, 200.0));
    // 锁定后用户滚动不消费、不改变偏移。
    state.set_scroll_locked(true);
    let leftover = state.scroll_by(Point::new(-50.0, -50.0));
    assert_eq!(leftover, Point::new(-50.0, -50.0));
    assert_eq!(state.offset(), Point::new(190.0, 200.0));
    // 程序化滚动不受锁影响。
    state.scroll_to(Point::new(0.0, 0.0));
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
}

#[test]
fn chain_passes_leftover_and_skips_locked_or_non_chain() {
    let inner = ScrollState::new();
    inner.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 150.0));
    let middle = ScrollState::new();
    middle.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 400.0));
    let outer = ScrollState::new();
    outer.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 600.0));
    let states = [inner.clone(), middle.clone(), outer.clone()];
    let leftover = scroll_chain(&states, Point::new(0.0, 80.0));
    assert_eq!(leftover, Point::new(0.0, 0.0));
    assert_eq!(inner.offset(), Point::new(0.0, 50.0));
    assert_eq!(middle.offset(), Point::new(0.0, 30.0));
    assert_eq!(outer.offset(), Point::new(0.0, 0.0));
    // 内层已到边界：剩余量继续传给外层。
    let leftover = scroll_chain(&states, Point::new(0.0, 100.0));
    assert_eq!(leftover, Point::new(0.0, 0.0));
    assert_eq!(middle.offset(), Point::new(0.0, 130.0));
    // 横向分量不受纵向容器影响，一直传到横向轴容器。
    outer.set_axis(ScrollAxis::Both);
    outer.set_metrics(Size::new(100.0, 100.0), Size::new(400.0, 600.0));
    let leftover = scroll_chain(&states, Point::new(60.0, 0.0));
    assert_eq!(leftover, Point::new(0.0, 0.0));
    assert_eq!(outer.offset(), Point::new(60.0, 0.0));
    // 不参与链的容器被跳过。
    middle.set_chain_enabled(false);
    let leftover = scroll_chain(&states, Point::new(0.0, 100.0));
    assert_eq!(leftover, Point::new(0.0, 0.0));
    assert_eq!(middle.offset(), Point::new(0.0, 130.0));
    assert_eq!(outer.offset(), Point::new(60.0, 100.0));
    // 剩余量超过所有容器容量时原样返回，不反弹。
    let leftover = scroll_chain(&states, Point::new(0.0, 1000.0));
    assert_eq!(outer.offset(), Point::new(60.0, 500.0));
    assert_eq!(leftover, Point::new(0.0, 600.0));
}

#[test]
fn keyboard_scroll_moves_only_the_first_consumable_container() {
    let inner = ScrollState::new();
    inner.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 50.0));
    let outer = ScrollState::new();
    outer.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 300.0));
    let states = [inner.clone(), outer.clone()];
    assert_eq!(scroll_by_key(&states, ScrollKey::ArrowDown, 20.0), Some(1));
    assert_eq!(inner.offset(), Point::new(0.0, 0.0));
    assert_eq!(outer.offset(), Point::new(0.0, 20.0));
    assert_eq!(scroll_by_key(&states, ScrollKey::PageDown, 20.0), Some(1));
    assert_eq!(outer.offset(), Point::new(0.0, 120.0));
    // 到边界后该键不再由这个容器消费：不再寻找下一个容器（一次按键不能滚两个父容器）。
    assert_eq!(scroll_by_key(&states, ScrollKey::ArrowDown, 20.0), Some(1));
    assert_eq!(outer.offset(), Point::new(0.0, 140.0));
    assert_eq!(scroll_by_key(&states, ScrollKey::End, 20.0), Some(1));
    assert_eq!(outer.offset(), Point::new(0.0, 200.0));
    assert_eq!(scroll_by_key(&states, ScrollKey::ArrowDown, 20.0), None);
    assert_eq!(scroll_by_key(&states, ScrollKey::Home, 20.0), Some(1));
    assert_eq!(outer.offset(), Point::new(0.0, 0.0));
    // 锁定的容器不消费。
    inner.set_scroll_locked(true);
    outer.set_scroll_locked(true);
    assert_eq!(scroll_by_key(&states, ScrollKey::ArrowDown, 20.0), None);
    assert_eq!(outer.offset(), Point::new(0.0, 0.0));
}

#[test]
fn scrollbar_geometry_thumb_and_drag_mapping() {
    let state = ScrollState::new();
    state.set_metrics(Size::new(100.0, 200.0), Size::new(100.0, 1000.0));
    let track = Rect::new(90.0, 0.0, 10.0, 200.0);
    let geometry = state
        .scrollbar_geometry(ScrollBarOrientation::Vertical, track, 24.0)
        .expect("可滚动时必须有滚动条几何");
    approx(geometry.track_length, 200.0);
    // 视口/内容 = 200/1000 = 0.2 → 200 × 0.2 = 40 ≥ 最小可拖动长度 24。
    approx(geometry.thumb_length, 40.0);
    approx(geometry.thumb.origin.y, 0.0);
    assert_eq!(
        geometry.hit_test(Point::new(95.0, 10.0)),
        Some(ScrollBarPart::Thumb)
    );
    assert_eq!(
        geometry.hit_test(Point::new(95.0, 100.0)),
        Some(ScrollBarPart::Track)
    );
    assert_eq!(geometry.hit_test(Point::new(10.0, 10.0)), None);
    // 小内容：thumb 夹到最小可拖动长度。
    let min_geometry = state
        .scrollbar_geometry(ScrollBarOrientation::Vertical, track, 24.0)
        .expect("几何");
    approx(min_geometry.thumb_length, 40.0);
    let tiny = ScrollState::new();
    tiny.set_metrics(Size::new(100.0, 10.0), Size::new(100.0, 1000.0));
    let geometry = tiny
        .scrollbar_geometry(ScrollBarOrientation::Vertical, track, 24.0)
        .expect("几何");
    approx(geometry.thumb_length, 24.0);
    // 不可滚动轴没有滚动条。
    assert!(
        tiny.scrollbar_geometry(
            ScrollBarOrientation::Horizontal,
            Rect::new(0.0, 190.0, 100.0, 10.0),
            24.0
        )
        .is_none()
    );
    // 偏移 400/800 → thumb 起点 (400/800) × (200 − 40) = 80。
    state.scroll_to(Point::new(0.0, 400.0));
    let geometry = state
        .scrollbar_geometry(ScrollBarOrientation::Vertical, track, 24.0)
        .expect("几何");
    approx(geometry.thumb.origin.y, 80.0);
    // 按下 thumb 中部 → 开始拖动；抓住点相对 thumb 起点 10dp。
    assert_eq!(
        state.scrollbar_press(&geometry, Point::new(95.0, 90.0)),
        ScrollBarPressOutcome::ThumbDragStarted
    );
    assert!(state.is_dragging_scrollbar());
    assert!(state.scrollbar_drag_to(Point::new(95.0, 10.0)));
    approx(state.offset().y, 0.0);
    // 拖出轨道继续按指针位置夹取映射（离开轨道仍继续）。
    assert!(state.scrollbar_drag_to(Point::new(95.0, 400.0)));
    approx(state.offset().y, 800.0);
    assert!(state.scrollbar_release());
    assert!(!state.is_dragging_scrollbar());
    assert!(!state.scrollbar_release());
    // 轨道点击按页（视口高度 200）滚动；thumb 在顶部时点下方 → 向下 200。
    assert!(!state.scrollbar_drag_to(Point::new(95.0, 0.0)));
    state.scroll_to(Point::new(0.0, 0.0));
    let geometry = state
        .scrollbar_geometry(ScrollBarOrientation::Vertical, track, 24.0)
        .expect("几何");
    assert_eq!(
        state.scrollbar_press(&geometry, Point::new(95.0, 150.0)),
        ScrollBarPressOutcome::TrackPage { changed: true }
    );
    approx(state.offset().y, 200.0);
    // 点轨道外 → Outside，不消费指针。
    assert_eq!(
        state.scrollbar_press(&geometry, Point::new(5.0, 150.0)),
        ScrollBarPressOutcome::Outside
    );
    assert!(!ScrollBarPressOutcome::Outside.consumes_pointer());
    assert!(ScrollBarPressOutcome::TrackPage { changed: false }.consumes_pointer());
}

#[test]
fn virtual_heights_drive_realized_range_and_pending_correction() {
    let list: VirtualListState<u32> = VirtualListState::new();
    {
        let mut inner = list.lock();
        inner.set_height(VirtualItemHeight::estimated(tokens::SPACE_4), 10.0);
        inner
            .set_keys_inner((0..10).collect(), false)
            .expect("keys 唯一");
        inner.overscan = 1;
        inner.set_viewport_inner(Size::new(100.0, 25.0));
    }
    assert_eq!(list.visible_range(), 0..3);
    let realized = list.realized();
    assert_eq!(realized.range(), 0..4);
    assert_eq!(realized.fixed().len(), 0);
    assert_eq!(realized.count(), 4);
    // 按 Start 滚到第 8 项：先按估计落点（max = 100 − 25 = 75），目标未实测 → 待修正。
    list.scroll_to_index(8, ScrollAlign::Start);
    assert_eq!(
        list.scroll_request_status(),
        ScrollRequestStatus::PendingCorrection
    );
    assert_eq!(list.offset(), Point::new(0.0, 75.0));
    assert_eq!(list.visible_range(), 7..10);
    // 实测回填 40dp：按 Start 对齐重新落点（top = 80，因总高度增大 max 变为 105），请求完成。
    list.report_item_height_at(8, 40.0).expect("索引有效");
    assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
    assert_eq!(list.offset(), Point::new(0.0, 80.0));
    assert_eq!(list.visible_range(), 8..9);
    assert_eq!(list.anchor().map(|anchor| anchor.key), Some(8));
    // 活动项是固定项：滚出可见区间也保持实现。
    list.set_active_key(Some(0));
    let realized = list.realized();
    assert!(realized.fixed().contains(&0));
    assert!(realized.contains(0));
    assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
}
