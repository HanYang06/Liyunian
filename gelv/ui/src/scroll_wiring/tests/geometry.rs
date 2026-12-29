#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn hit_testing_prefers_visible_scrollbar_and_clips_to_viewport() {
    let theme = theme();
    let overlay = ScrollBarOverlaySpec::from_theme(&theme);
    let state = ScrollState::new();
    state.set_axis(ScrollAxis::Vertical);
    state.set_metrics(Size::new(300.0, 40.0), Size::new(300.0, 96.0));
    let element: Element<()> = ScrollArea::new(state.clone())
        .child(LayoutBox::new().height(SizeRule::fixed(tokens::SPACE_10)))
        .into();
    let node = element.as_scroll().expect("scroll");
    let _ = measure_area(node, &theme, fixed(300.0, 40.0));
    let viewport_rect = Rect::new(10.0, 20.0, 300.0, 40.0);
    let geometry = scroll_geometry(node, viewport_rect, &overlay);
    assert_eq!(geometry.offset, Point::new(0.0, 0.0));

    // 内容 Box：96dp 高，含一个 16dp 高的子项（占顶部）——命中映射到内容坐标后落到子项。
    let content = LayoutBox::new()
        .height(SizeRule::fixed(tokens::SPACE_10))
        .child(
            LayoutBox::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_5)),
        );
    let laid = layout_box_content(
        &content,
        &theme,
        ScrollAxis::Vertical,
        Size::new(300.0, 40.0),
    );
    approx(laid.geometry.border_box.size.height, 96.0);
    approx(laid.geometry.border_box.size.width, 300.0);

    // 滚动条（thumb）优先于内容：点落在 thumb 上 → 内容映射与内容命中的都是 None。
    let thumb_point = Point::new(304.0, 30.0); // thumb 覆盖 x 300..308、y 22..46
    assert_eq!(
        geometry.scrollbar_hit(ScrollBarVisibility::Auto, true, thumb_point),
        Some((ScrollBarOrientation::Vertical, ScrollBarPart::Thumb))
    );
    assert_eq!(
        geometry.content_point(ScrollBarVisibility::Auto, true, thumb_point),
        None
    );
    assert!(
        geometry
            .hit_test_content_box(&laid, ScrollBarVisibility::Auto, true, thumb_point)
            .is_none()
    );

    // 内容点：视口内非滚动条 → 内容坐标（点 − 视口原点 + 偏移）→ 命中子项。
    let content_view_point = Point::new(12.0, 24.0); // 内容坐标 (2, 4)
    assert_eq!(
        geometry.content_point(ScrollBarVisibility::Auto, true, content_view_point),
        Some(Point::new(2.0, 4.0))
    );
    let hit = geometry
        .hit_test_content_box(&laid, ScrollBarVisibility::Auto, true, content_view_point)
        .expect("应命中内容子项");
    assert_eq!(
        hit.geometry.border_box, laid.children[0].geometry.border_box,
        "命中应落到内容子项（顶部 16dp 内）"
    );

    // 滚动 20dp：同一视口点映射到内容 y = 4 + 20 = 24，超出子项（0..16）→ 命中内容根盒。
    state.scroll_to(Point::new(0.0, 20.0));
    let geometry = scroll_geometry(node, viewport_rect, &overlay);
    assert_eq!(
        geometry.content_point(ScrollBarVisibility::Auto, true, content_view_point),
        Some(Point::new(2.0, 24.0))
    );
    let hit = geometry
        .hit_test_content_box(
            &laid,
            ScrollBarVisibility::Always,
            false,
            content_view_point,
        )
        .expect("应命中内容根盒");
    assert_eq!(hit.geometry.border_box, laid.geometry.border_box);

    // 视口裁剪：视口外（含左侧空白与视口下缘外）的点不命中内容。
    let outside = Point::new(5.0, 24.0);
    assert_eq!(
        geometry.content_point(ScrollBarVisibility::Always, false, outside),
        None
    );
    assert!(
        geometry
            .hit_test_content_box(&laid, ScrollBarVisibility::Always, false, outside)
            .is_none()
    );
    let below = Point::new(12.0, 65.0);
    assert_eq!(
        geometry.content_point(ScrollBarVisibility::Always, false, below),
        None
    );

    // 轨道空白（非 thumb）：Always 命中 Track。
    let track_point = Point::new(304.0, 52.0); // 轨道 y 22..58，thumb y 22..46
    assert_eq!(
        geometry.scrollbar_hit(ScrollBarVisibility::Always, false, track_point),
        Some((ScrollBarOrientation::Vertical, ScrollBarPart::Track))
    );
    // Hidden 不命中（指针落到内容）；Auto 仅 presence 可见时命中。
    assert_eq!(
        geometry.scrollbar_hit(ScrollBarVisibility::Hidden, true, thumb_point),
        None
    );
    assert_eq!(
        geometry.scrollbar_hit(ScrollBarVisibility::Auto, false, thumb_point),
        None
    );
    assert_eq!(
        geometry.content_point(ScrollBarVisibility::Hidden, true, thumb_point),
        Some(Point::new(304.0 - 10.0, 30.0 - 20.0 + 20.0)),
        "Hidden 滚动条不消费指针，指针落到内容坐标"
    );
    assert_eq!(
        geometry.scrollbar_hit(ScrollBarVisibility::Auto, false, track_point),
        None
    );
}

#[test]
fn virtual_list_geometry_reuses_scroll_geometry_and_shared_state() {
    let theme = theme();
    let overlay = ScrollBarOverlaySpec::from_theme(&theme);
    let list = list_fixture(&theme);
    let viewport_rect = Rect::new(0.0, 0.0, 300.0, 60.0);
    let geometry = virtual_list_geometry(&list, viewport_rect, &overlay);
    // 先 set_viewport：视口/内容/最大偏移经共享 ScrollState 的唯一路径写回。
    assert_eq!(list.viewport(), Size::new(300.0, 60.0));
    let state = list.scroll_state();
    assert_eq!(state.axis(), ScrollAxis::Vertical);
    assert_eq!(state.viewport(), Size::new(300.0, 60.0));
    assert_eq!(state.content_size(), Size::new(300.0, 1200.0)); // 100 × 12dp
    assert_eq!(state.max_offset(), Point::new(0.0, 1140.0));
    assert_eq!(geometry.content, Size::new(300.0, 1200.0));
    assert_eq!(geometry.max_offset, Point::new(0.0, 1140.0));
    assert!(geometry.scrollable_y && !geometry.scrollable_x);
    let bar = geometry.vertical_bar.expect("虚拟列表纵向滚动条");
    approx(bar.track.origin.x, 290.0);
    approx(bar.track.origin.y, 2.0);
    approx(bar.track.size.height, 56.0); // 60 − 2 × 2
    // thumb = 56 × 60/1200 = 2.8 → 夹到 HIT_MIN 24；可移动余量 32。
    approx(bar.thumb.size.height, 24.0);

    // 虚拟列表与 ScrollArea 共用同一份 ScrollState：ScrollArea 只是持有它的克隆，不另建滚动实例。
    let area: Element<()> = ScrollArea::new(state.clone())
        .child(LayoutBox::new())
        .into();
    let node = area.as_scroll().expect("scroll");
    assert_eq!(node.state().content_size(), Size::new(300.0, 1200.0));
    let leftover = apply_wheel(
        std::slice::from_ref(&state),
        Point::new(0.0, 60.0),
        1.0,
        ms(10),
    );
    assert_eq!(leftover, Point::new(0.0, 0.0));
    assert_eq!(list.offset(), Point::new(0.0, 60.0));
    let geometry = virtual_list_geometry(&list, viewport_rect, &overlay);
    assert_eq!(geometry.offset, Point::new(0.0, 60.0));
    // 内容坐标映射与滚动条优先命中共用同一 ScrollGeometry：点 (10, 10) → 内容 (10, 70)；
    // 滚动条上的点不映射到内容。
    assert_eq!(
        geometry.content_point(ScrollBarVisibility::Hidden, false, Point::new(10.0, 10.0)),
        Some(Point::new(10.0, 70.0))
    );
    assert_eq!(
        geometry.content_point(ScrollBarVisibility::Always, false, Point::new(294.0, 10.0)),
        None
    );
    // 滚动条按下/拖动同样作用于共享偏移（virtual list 的 state 就是 ScrollArea 的 state）。
    state.scroll_to(Point::new(0.0, 0.0));
    let geometry = virtual_list_geometry(&list, viewport_rect, &overlay);
    let outcome = geometry.press_scrollbar(
        &state,
        ScrollBarVisibility::Always,
        false,
        Point::new(294.0, 10.0),
        ms(20),
    );
    assert_eq!(outcome, ScrollBarPressOutcome::ThumbDragStarted);
    assert!(drag_scrollbar(&state, Point::new(294.0, 34.0), ms(30)));
    // 拖动映射：grab = 10 − 2 = 8；travel = 56 − 24 = 32；y = 34 → (34 − 8 − 2) / 32 = 0.75 → 855dp。
    approx(list.offset().y, 0.75 * 1140.0);
    assert!(release_scrollbar(&state, ms(40)));

    // 视口变化（窗口大小改变）后再次取几何：内容总高不变、最大偏移随视口重算、偏移保持。
    let geometry = virtual_list_geometry(&list, Rect::new(0.0, 0.0, 300.0, 120.0), &overlay);
    assert_eq!(list.viewport(), Size::new(300.0, 120.0));
    assert_eq!(state.viewport(), Size::new(300.0, 120.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 1080.0));
    assert_eq!(geometry.offset.y, 0.75 * 1140.0);
    assert!(geometry.scrollable_y);
}
