#![allow(clippy::float_cmp, clippy::too_many_lines, clippy::doc_markdown)]
//! 滚动链与键盘滚动集成测试：嵌套滚动链（最内层先滚、边界传外层、轴独立、锁定/不参与链跳过、
//! 不反弹）与键盘单容器消费规则（不一次滚两个父容器、焦点未消费的键才交给滚动）。

use gelv_ui::geometry::{Point, Size};
use gelv_ui::scroll::{ScrollKey, scroll_by_key, scroll_chain};
use gelv_ui::{ScrollAxis, ScrollState};

/// 构造一个带轴、视口与内容尺寸的滚动句柄。
fn state(axis: ScrollAxis, viewport: Size, content: Size) -> ScrollState {
    let scroll = ScrollState::new();
    scroll.set_axis(axis);
    scroll.set_metrics(viewport, content);
    scroll
}

/// 纵向滚动容器：视口固定 100x100，内容高度由 max 推出。
fn vertical(max_y: f64) -> ScrollState {
    state(
        ScrollAxis::Vertical,
        Size::new(100.0, 100.0),
        Size::new(100.0, 100.0 + max_y),
    )
}

#[test]
fn wheel_chain_consumes_innermost_first_and_passes_leftover() {
    let inner = vertical(50.0);
    let middle = vertical(300.0);
    let outer = vertical(500.0);
    let states = [inner.clone(), middle.clone(), outer.clone()];
    // 内层只能吃 50，剩余 30 传给中层。
    assert_eq!(
        scroll_chain(&states, Point::new(0.0, 80.0)),
        Point::new(0.0, 0.0)
    );
    assert_eq!(inner.offset(), Point::new(0.0, 50.0));
    assert_eq!(middle.offset(), Point::new(0.0, 30.0));
    assert_eq!(outer.offset(), Point::new(0.0, 0.0));
    // 内层已到边界（不消费），中层吃完 300 后剩余 130 传给外层。
    assert_eq!(
        scroll_chain(&states, Point::new(0.0, 400.0)),
        Point::new(0.0, 0.0)
    );
    assert_eq!(inner.offset(), Point::new(0.0, 50.0));
    assert_eq!(middle.offset(), Point::new(0.0, 300.0));
    assert_eq!(outer.offset(), Point::new(0.0, 130.0));
    // 全部容器都到边界：剩余量原样返回，不反弹。
    assert_eq!(
        scroll_chain(&states, Point::new(0.0, 1000.0)),
        Point::new(0.0, 630.0)
    );
    assert_eq!(outer.offset(), Point::new(0.0, 500.0));
    // 反向滚动从最内层开始（内层在底部，先向回滚）。
    assert_eq!(
        scroll_chain(&states, Point::new(0.0, -30.0)),
        Point::new(0.0, 0.0)
    );
    assert_eq!(inner.offset(), Point::new(0.0, 20.0));
    assert_eq!(middle.offset(), Point::new(0.0, 300.0));
    assert_eq!(outer.offset(), Point::new(0.0, 500.0));
}

#[test]
fn axes_are_independent_through_the_chain() {
    // 内层只纵向，外层双向。
    let inner = vertical(50.0);
    let outer = state(
        ScrollAxis::Both,
        Size::new(100.0, 100.0),
        Size::new(400.0, 400.0),
    );
    let states = [inner.clone(), outer.clone()];
    // 同一次滚动的横向分量跳过纵向内层，直接由外层横向轴消费；纵向分量先由内层消费。
    assert_eq!(
        scroll_chain(&states, Point::new(120.0, 80.0)),
        Point::new(0.0, 0.0)
    );
    assert_eq!(inner.offset(), Point::new(0.0, 50.0));
    assert_eq!(outer.offset(), Point::new(120.0, 30.0));
    // 外层只横向：纵向剩余量继续向外（这里是数组末尾，作为 leftover 返回）。
    outer.set_axis(ScrollAxis::Horizontal);
    assert_eq!(outer.offset(), Point::new(120.0, 0.0));
    assert_eq!(
        scroll_chain(&states, Point::new(0.0, 20.0)),
        Point::new(0.0, 20.0)
    );
    assert_eq!(inner.offset(), Point::new(0.0, 50.0));
    // 横向仍由外层消费。
    assert_eq!(
        scroll_chain(&states, Point::new(30.0, 0.0)),
        Point::new(0.0, 0.0)
    );
    assert_eq!(outer.offset(), Point::new(150.0, 0.0));
}

#[test]
fn locked_and_non_chain_containers_are_skipped() {
    let inner = vertical(100.0);
    let middle = vertical(100.0);
    let outer = vertical(100.0);
    let states = [inner.clone(), middle.clone(), outer.clone()];
    // 中层锁定：内层吃 100，剩余 50 直接跳过中层给外层。
    middle.set_scroll_locked(true);
    assert_eq!(
        scroll_chain(&states, Point::new(0.0, 150.0)),
        Point::new(0.0, 0.0)
    );
    assert_eq!(inner.offset(), Point::new(0.0, 100.0));
    assert_eq!(middle.offset(), Point::new(0.0, 0.0));
    assert_eq!(outer.offset(), Point::new(0.0, 50.0));
    // 中层不参与链：同样被跳过。
    middle.set_scroll_locked(false);
    middle.set_chain_enabled(false);
    assert_eq!(
        scroll_chain(&states, Point::new(0.0, 20.0)),
        Point::new(0.0, 0.0)
    );
    assert_eq!(middle.offset(), Point::new(0.0, 0.0));
    assert_eq!(outer.offset(), Point::new(0.0, 70.0));
    // 直接调用 scroll_by 不受“不参与链”影响（链只是外层输入路径）。
    assert_eq!(
        middle.scroll_by(Point::new(0.0, 20.0)),
        Point::new(0.0, 0.0)
    );
    assert_eq!(middle.offset(), Point::new(0.0, 20.0));
    // 锁定同样阻止直接 scroll_by。
    middle.set_scroll_locked(true);
    assert_eq!(
        middle.scroll_by(Point::new(0.0, 10.0)),
        Point::new(0.0, 10.0)
    );
    assert_eq!(middle.offset(), Point::new(0.0, 20.0));
}

#[test]
fn no_bounce_leftover_is_returned_when_all_containers_are_exhausted() {
    let only = vertical(100.0);
    let states = [only.clone()];
    assert_eq!(
        scroll_chain(&states, Point::new(0.0, 250.0)),
        Point::new(0.0, 150.0)
    );
    assert_eq!(only.offset(), Point::new(0.0, 100.0));
    // 反向超出顶部：同样只夹取，剩余量为负（不发散、不回弹）。
    assert_eq!(
        scroll_chain(&states, Point::new(0.0, -400.0)),
        Point::new(0.0, -300.0)
    );
    assert_eq!(only.offset(), Point::new(0.0, 0.0));
    // 空链：剩余量就是输入量本身。
    assert_eq!(
        scroll_chain(&[], Point::new(5.0, -5.0)),
        Point::new(5.0, -5.0)
    );
}

#[test]
fn keyboard_scroll_moves_only_one_container_per_key() {
    let inner = vertical(50.0);
    let outer = vertical(200.0);
    let states = [inner.clone(), outer.clone()];
    // 方向键：内层能滚时只由内层消费，外层不动。
    assert_eq!(scroll_by_key(&states, ScrollKey::ArrowDown, 20.0), Some(0));
    assert_eq!(inner.offset(), Point::new(0.0, 20.0));
    assert_eq!(outer.offset(), Point::new(0.0, 0.0));
    assert_eq!(scroll_by_key(&states, ScrollKey::ArrowDown, 20.0), Some(0));
    assert_eq!(scroll_by_key(&states, ScrollKey::ArrowDown, 20.0), Some(0));
    assert_eq!(inner.offset(), Point::new(0.0, 50.0));
    assert_eq!(outer.offset(), Point::new(0.0, 0.0));
    // 内层到边界：这次按键由外层消费（仍然只滚一个容器）。
    assert_eq!(scroll_by_key(&states, ScrollKey::ArrowDown, 20.0), Some(1));
    assert_eq!(inner.offset(), Point::new(0.0, 50.0));
    assert_eq!(outer.offset(), Point::new(0.0, 20.0));
    // PageDown/End/Home 同样只让第一个能改变的容器消费。
    assert_eq!(scroll_by_key(&states, ScrollKey::PageDown, 20.0), Some(1));
    assert_eq!(outer.offset(), Point::new(0.0, 120.0));
    assert_eq!(scroll_by_key(&states, ScrollKey::End, 20.0), Some(1));
    assert_eq!(outer.offset(), Point::new(0.0, 200.0));
    assert_eq!(scroll_by_key(&states, ScrollKey::ArrowDown, 20.0), None);
    assert_eq!(scroll_by_key(&states, ScrollKey::PageDown, 20.0), None);
    // Home：最近的内层有可滚余量（50 → 0），由内层消费，外层保持 200。
    assert_eq!(scroll_by_key(&states, ScrollKey::Home, 20.0), Some(0));
    assert_eq!(inner.offset(), Point::new(0.0, 0.0));
    assert_eq!(outer.offset(), Point::new(0.0, 200.0));
    // ArrowUp：内层在顶部不能向上，外层（200 → 180）消费；仍然只滚一个容器。
    assert_eq!(scroll_by_key(&states, ScrollKey::ArrowUp, 20.0), Some(1));
    assert_eq!(inner.offset(), Point::new(0.0, 0.0));
    assert_eq!(outer.offset(), Point::new(0.0, 180.0));
    // 没有可滚动祖先：返回 None 且不改任何状态。
    let fixed = vertical(0.0);
    assert_eq!(
        scroll_by_key(std::slice::from_ref(&fixed), ScrollKey::ArrowDown, 20.0),
        None
    );
    assert_eq!(fixed.offset(), Point::new(0.0, 0.0));
}

#[test]
fn keyboard_respects_axes_lock_and_chain_participation() {
    // 内层只横向（max x 300），外层只纵向（max y 200）。
    let inner = state(
        ScrollAxis::Horizontal,
        Size::new(100.0, 100.0),
        Size::new(400.0, 400.0),
    );
    let outer = vertical(200.0);
    let states = [inner.clone(), outer.clone()];
    // 上下键：内层轴不活动的分量不能消费，外层消费；内层横向不变。
    assert_eq!(scroll_by_key(&states, ScrollKey::ArrowDown, 20.0), Some(1));
    assert_eq!(inner.offset(), Point::new(0.0, 0.0));
    assert_eq!(outer.offset(), Point::new(0.0, 20.0));
    // 左右键：内层横向消费，外层不受影响。
    assert_eq!(scroll_by_key(&states, ScrollKey::ArrowRight, 20.0), Some(0));
    assert_eq!(inner.offset(), Point::new(20.0, 0.0));
    assert_eq!(outer.offset(), Point::new(0.0, 20.0));
    // 外层锁定：上下键没有可消费的容器 → None。
    outer.set_scroll_locked(true);
    assert_eq!(scroll_by_key(&states, ScrollKey::ArrowDown, 20.0), None);
    assert_eq!(outer.offset(), Point::new(0.0, 20.0));
    // 外层不参与链：同样跳过。
    outer.set_scroll_locked(false);
    outer.set_chain_enabled(false);
    assert_eq!(scroll_by_key(&states, ScrollKey::ArrowDown, 20.0), None);
    // 内层页面也设为不参与链：左右键也不能消费。
    inner.set_chain_enabled(false);
    assert_eq!(scroll_by_key(&states, ScrollKey::ArrowRight, 20.0), None);
    assert_eq!(inner.offset(), Point::new(20.0, 0.0));
}

#[test]
fn page_and_home_end_use_each_containers_own_viewport() {
    // 视口更高的容器：一页 = 它自己的视口高度（这里 300）。
    let tall = state(
        ScrollAxis::Vertical,
        Size::new(100.0, 300.0),
        Size::new(100.0, 1000.0),
    );
    let states = [tall.clone()];
    assert_eq!(scroll_by_key(&states, ScrollKey::PageDown, 20.0), Some(0));
    assert_eq!(tall.offset(), Point::new(0.0, 300.0));
    assert_eq!(scroll_by_key(&states, ScrollKey::PageDown, 20.0), Some(0));
    assert_eq!(tall.offset(), Point::new(0.0, 600.0));
    assert_eq!(scroll_by_key(&states, ScrollKey::End, 20.0), Some(0));
    assert_eq!(tall.offset(), Point::new(0.0, 700.0));
    assert_eq!(scroll_by_key(&states, ScrollKey::PageUp, 20.0), Some(0));
    assert_eq!(tall.offset(), Point::new(0.0, 400.0));
    assert_eq!(scroll_by_key(&states, ScrollKey::Home, 20.0), Some(0));
    assert_eq!(tall.offset(), Point::new(0.0, 0.0));
    // Home/End 只作用于纵向轴：横向偏移保留（不在此列表里，单容器验证）。
    let both = state(
        ScrollAxis::Both,
        Size::new(100.0, 100.0),
        Size::new(400.0, 400.0),
    );
    both.scroll_to(Point::new(120.0, 150.0));
    assert_eq!(
        scroll_by_key(std::slice::from_ref(&both), ScrollKey::End, 20.0),
        Some(0)
    );
    assert_eq!(both.offset(), Point::new(120.0, 300.0));
    assert_eq!(
        scroll_by_key(std::slice::from_ref(&both), ScrollKey::Home, 20.0),
        Some(0)
    );
    assert_eq!(both.offset(), Point::new(120.0, 0.0));
}
