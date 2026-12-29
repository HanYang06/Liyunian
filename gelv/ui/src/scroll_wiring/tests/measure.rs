#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn defaults_and_accessors_follow_contract() {
    // 默认：Vertical / Auto / Fill(1)/Fill(1)、无 on_scroll、无内容；缺内容是静态诊断。
    let state = ScrollState::new();
    let element: Element<()> = ScrollArea::new(state.clone()).into();
    let node = element.as_scroll().expect("ScrollArea 应产出 ScrollNode");
    assert_eq!(node.axis(), ScrollAxis::Vertical);
    assert_eq!(node.scrollbar(), ScrollBarVisibility::Auto);
    assert_eq!(node.width(), SizeRule::Fill(FillWeight::ONE));
    assert_eq!(node.height(), SizeRule::Fill(FillWeight::ONE));
    assert!(node.on_scroll().is_none());
    assert!(node.content().is_none());
    assert_eq!(
        element.validate().unwrap_err().message(),
        "ScrollArea 缺少内容"
    );

    // 链式可调项逐项反映到节点；内容槽成为唯一的逻辑子元素。
    let element: Element<()> = ScrollArea::new(state.clone())
        .axis(ScrollAxis::Both)
        .scrollbar(ScrollBarVisibility::Hidden)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::hug())
        .on_scroll(())
        .child(LayoutBox::new())
        .into();
    let node = element.as_scroll().expect("scroll");
    assert_eq!(node.axis(), ScrollAxis::Both);
    assert_eq!(node.scrollbar(), ScrollBarVisibility::Hidden);
    assert_eq!(node.width(), SizeRule::Fixed(tokens::SPACE_10));
    assert_eq!(node.height(), SizeRule::Hug);
    assert_eq!(node.on_scroll(), Some(&()));
    assert!(node.content().is_some());
    assert!(element.validate().is_ok(), "有内容的 ScrollArea 不应有诊断");
    // 节点读到的句柄就是父层持有的那一份（共享偏移）：给句柄尺寸后滚动，节点立即可见。
    state.set_metrics(Size::new(10.0, 10.0), Size::new(10.0, 60.0));
    state.scroll_to(Point::new(0.0, 24.0));
    assert_eq!(node.state().offset(), Point::new(0.0, 24.0));
    // 非 Box/Scroll 的内容元素由运行时元素布局层测量，内置辅助返回 None。
    let other = Element::<()>::diagnostic("其它节点");
    assert!(measure_scroll_content(&other, &theme(), fixed(100.0, 100.0)).is_none());
}

#[test]
fn vertical_measure_writes_state_and_builds_overlay_geometry() {
    let theme = theme();
    let overlay = ScrollBarOverlaySpec::from_theme(&theme);
    // 厚度/内缩取 space.3/space.1 token（基础主题 8dp/2dp），最小可拖长度取 HIT_MIN token（24dp）。
    approx(overlay.thickness, 8.0);
    approx(overlay.thickness, SCROLLBAR_OVERLAY_THICKNESS_DP);
    approx(
        overlay.thickness,
        theme.snapshot().get(tokens::SPACE_3).dp(),
    );
    approx(overlay.inset, 2.0);
    approx(overlay.inset, SCROLLBAR_OVERLAY_INSET_DP);
    approx(overlay.inset, theme.snapshot().get(tokens::SPACE_1).dp());
    approx(
        overlay.min_thumb_length,
        theme.snapshot().get(tokens::HIT_MIN).dp(),
    );
    approx(overlay.min_thumb_length, 24.0);

    let state = ScrollState::new();
    // 纵向：内容宽 = 视口宽（300，Fill 在固定轴确定），内容高无界测量（Box 固定 96dp）。
    let content = LayoutBox::new().height(SizeRule::fixed(tokens::SPACE_10));
    let element: Element<()> = ScrollArea::new(state.clone()).child(content).into();
    let node = element.as_scroll().expect("scroll");
    let measured = measure_area(node, &theme, fixed(300.0, 40.0));
    assert_eq!(measured.viewport, Size::new(300.0, 40.0));
    assert_eq!(measured.content, Size::new(300.0, 96.0));
    assert!(!measured.overflow.unbounded_fill);
    assert_eq!(measured.overflow.width, 0.0);
    assert_eq!(measured.overflow.height, 0.0);
    // 唯一路径写回共享句柄：轴、视口、内容、最大偏移。
    assert_eq!(state.axis(), ScrollAxis::Vertical);
    assert_eq!(state.viewport(), Size::new(300.0, 40.0));
    assert_eq!(state.content_size(), Size::new(300.0, 96.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 56.0));

    // 几何：视口 rect 由父布局给出；overlay 轨道贴右缘内缩 2dp、厚 8dp；
    // thumb = 轨道 36 × 视口/内容 40/96 = 15 → 夹到 HIT_MIN 24；可移动余量 12。
    let viewport_rect = Rect::new(10.0, 20.0, 300.0, 40.0);
    let geometry = scroll_geometry(node, viewport_rect, &overlay);
    assert_eq!(geometry.axis, ScrollAxis::Vertical);
    assert_eq!(geometry.border_box, viewport_rect);
    assert_eq!(geometry.viewport, viewport_rect);
    assert_eq!(geometry.clip_rect(), viewport_rect);
    assert_eq!(geometry.content, Size::new(300.0, 96.0));
    assert_eq!(geometry.max_offset, Point::new(0.0, 56.0));
    assert_eq!(geometry.offset, Point::new(0.0, 0.0));
    assert!(geometry.scrollable_y);
    assert!(!geometry.scrollable_x);
    assert!(geometry.horizontal_bar.is_none(), "纵向容器没有横向滚动条");
    let bar = geometry.vertical_bar.expect("纵向可滚动应有滚动条");
    assert_eq!(bar.orientation, ScrollBarOrientation::Vertical);
    approx(bar.track.origin.x, 300.0); // 10 + 300 - 2 - 8
    approx(bar.track.origin.y, 22.0); // 20 + 2
    approx(bar.track.size.width, 8.0);
    approx(bar.track.size.height, 36.0); // 40 - 2 × 2
    approx(bar.track_length, 36.0);
    approx(bar.thumb.origin.x, 300.0);
    approx(bar.thumb.origin.y, 22.0);
    approx(bar.thumb.size.width, 8.0);
    approx(bar.thumb_length, 24.0);
    approx(bar.min_thumb_length, overlay.min_thumb_length);

    // 偏移后几何跟随：thumb 位置由偏移映射（余量 12、最大偏移 56）。
    state.scroll_to(Point::new(0.0, 28.0));
    let geometry = scroll_geometry(node, viewport_rect, &overlay);
    assert_eq!(geometry.offset, Point::new(0.0, 28.0));
    let bar = geometry.vertical_bar.expect("滚动条");
    approx(bar.thumb.origin.y, 22.0 + 0.5 * 12.0);
}

#[test]
fn horizontal_and_both_axes_measure_and_place_bars() {
    let theme = theme();
    let overlay = ScrollBarOverlaySpec::from_theme(&theme);
    // Horizontal：内容宽无界、高 = 视口高。
    let state = ScrollState::new();
    let content = LayoutBox::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fill(FillWeight::ONE));
    let element: Element<()> = ScrollArea::new(state.clone())
        .axis(ScrollAxis::Horizontal)
        .child(content)
        .into();
    let node = element.as_scroll().expect("scroll");
    let measured = measure_area(node, &theme, fixed(50.0, 40.0));
    assert_eq!(measured.viewport, Size::new(50.0, 40.0));
    assert_eq!(measured.content, Size::new(96.0, 40.0));
    assert!(!measured.overflow.unbounded_fill);
    assert_eq!(state.axis(), ScrollAxis::Horizontal);
    assert_eq!(state.max_offset(), Point::new(46.0, 0.0));
    let geometry = scroll_geometry(node, Rect::new(0.0, 0.0, 50.0, 40.0), &overlay);
    assert!(geometry.scrollable_x);
    assert!(!geometry.scrollable_y);
    assert!(geometry.vertical_bar.is_none());
    let bar = geometry.horizontal_bar.expect("横向可滚动应有横向滚动条");
    approx(bar.track.origin.x, 2.0);
    approx(bar.track.origin.y, 30.0); // 40 - 2 - 8
    approx(bar.track.size.width, 46.0); // 50 - 2 × 2
    approx(bar.track.size.height, 8.0);
    approx(bar.thumb.origin.x, 2.0);
    approx(bar.thumb.origin.y, 30.0);
    // thumb = 46 × 50/96 ≈ 23.96 → 夹到 HIT_MIN 24。
    approx(bar.thumb_length, 24.0);
    approx(bar.thumb.size.width, 24.0);
    approx(bar.thumb.size.height, 8.0);
    // 横向 thumb 命中优先于内容；横向内容坐标映射让偏移 x 参与。
    let thumb_point = Point::new(4.0, 34.0);
    assert_eq!(
        geometry.scrollbar_hit(ScrollBarVisibility::Always, false, thumb_point),
        Some((ScrollBarOrientation::Horizontal, ScrollBarPart::Thumb))
    );
    assert_eq!(
        geometry.content_point(ScrollBarVisibility::Always, false, thumb_point),
        None
    );
    state.scroll_to(Point::new(10.0, 0.0));
    let geometry = scroll_geometry(node, Rect::new(0.0, 0.0, 50.0, 40.0), &overlay);
    assert_eq!(
        geometry.content_point(ScrollBarVisibility::Always, false, Point::new(5.0, 10.0)),
        Some(Point::new(15.0, 10.0))
    );
    // 不可滚动轴没有滚动条几何：横向容器在 y=20 的左侧内容区不命中滚动条。
    assert_eq!(
        geometry.scrollbar_hit(ScrollBarVisibility::Always, false, Point::new(25.0, 20.0)),
        None
    );

    // Both：两轴都用无界可用空间测量内容自然尺寸；两条 overlay 滚动条都在。
    let state = ScrollState::new();
    let content = LayoutBox::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10));
    let element: Element<()> = ScrollArea::new(state.clone())
        .axis(ScrollAxis::Both)
        .child(content)
        .into();
    let node = element.as_scroll().expect("scroll");
    let measured = measure_area(node, &theme, fixed(50.0, 40.0));
    assert_eq!(measured.content, Size::new(96.0, 96.0));
    assert_eq!(state.max_offset(), Point::new(46.0, 56.0));
    let geometry = scroll_geometry(node, Rect::new(0.0, 0.0, 50.0, 40.0), &overlay);
    assert!(geometry.scrollable_x && geometry.scrollable_y);
    let vertical = geometry.vertical_bar.expect("纵向滚动条");
    let horizontal = geometry.horizontal_bar.expect("横向滚动条");
    approx(vertical.track.origin.x, 40.0); // 50 - 2 - 8
    approx(vertical.track.origin.y, 2.0);
    approx(vertical.track.size.width, 8.0);
    approx(vertical.track.size.height, 36.0);
    approx(horizontal.track.origin.x, 2.0);
    approx(horizontal.track.origin.y, 30.0);
    approx(horizontal.track.size.width, 46.0);
    assert_eq!(vertical.orientation, ScrollBarOrientation::Vertical);
    assert_eq!(horizontal.orientation, ScrollBarOrientation::Horizontal);
    // Both 轴联动：滚轮 (30, 40) 同时改变两轴偏移。
    let leftover = apply_wheel(
        std::slice::from_ref(&state),
        Point::new(30.0, 40.0),
        1.0,
        ms(10),
    );
    assert_eq!(state.offset(), Point::new(30.0, 40.0));
    assert_eq!(leftover, Point::new(0.0, 0.0));
}

#[test]
fn unbounded_parent_and_content_fill_report_diagnostics() {
    let theme = theme();
    // 父轴无确定可用空间：默认 Fill(1) 视口报告 unbounded_fill，不猜尺寸（零内容 Hug 回退为 0）。
    let state = ScrollState::new();
    let element: Element<()> = ScrollArea::new(state.clone())
        .child(LayoutBox::new())
        .into();
    let node = element.as_scroll().expect("scroll");
    let measured = measure_area(node, &theme, unbounded());
    assert!(
        measured.overflow.unbounded_fill,
        "无界父约束下 Fill 视口应报告 unbounded_fill"
    );
    assert_eq!(measured.viewport, Size::new(0.0, 0.0));
    assert_eq!(measured.content, Size::new(0.0, 0.0));
    assert_eq!(state.viewport(), Size::new(0.0, 0.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 0.0));

    // 有限父约束，但内容在无界滚动轴（纵向的高）上请求 Fill：合并进 ScrollMeasure.overflow。
    let state = ScrollState::new();
    let content = LayoutBox::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE));
    let element: Element<()> = ScrollArea::new(state.clone()).child(content).into();
    let node = element.as_scroll().expect("scroll");
    let measured = measure_area(node, &theme, fixed(300.0, 40.0));
    assert!(
        measured.overflow.unbounded_fill,
        "内容在无界滚动轴上请求 Fill 应报告 unbounded_fill"
    );
    assert_eq!(measured.viewport, Size::new(300.0, 40.0));
    // 回退按内容 Hug：高为 0；内容尺寸 = 视口宽 × 0，没有可滚动范围；宽 Fill 在固定轴确定 = 300。
    assert_eq!(measured.content, Size::new(300.0, 0.0));
    assert_eq!(state.content_size(), Size::new(300.0, 0.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 0.0));
}

#[test]
fn offset_converges_when_content_shrinks_or_viewport_changes() {
    let theme = theme();
    let state = ScrollState::new();
    let tall = LayoutBox::new().height(SizeRule::fixed(tokens::SPACE_10)); // 96dp
    let element: Element<()> = ScrollArea::new(state.clone()).child(tall).into();
    let node = element.as_scroll().expect("scroll");
    let measured = measure_area(node, &theme, fixed(300.0, 40.0));
    assert_eq!(measured.content, Size::new(300.0, 96.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 56.0));
    state.scroll_to(Point::new(0.0, 500.0));
    assert_eq!(
        state.offset(),
        Point::new(0.0, 56.0),
        "超出最大偏移的目标按模型夹取"
    );

    // 内容缩短：换 16dp 内容重新测量，偏移按新 max（0）收敛。
    let short = LayoutBox::new().height(SizeRule::fixed(tokens::SPACE_5)); // 16dp
    let element: Element<()> = ScrollArea::new(state.clone()).child(short).into();
    let node = element.as_scroll().expect("scroll");
    let measured = measure_area(node, &theme, fixed(300.0, 40.0));
    assert_eq!(measured.content, Size::new(300.0, 16.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 0.0));
    assert_eq!(state.offset(), Point::new(0.0, 0.0));

    // 视口变大：内容 96 高在 200 高视口内 → 最大偏移 0、偏移收敛；内容再变长也不会回到旧偏移。
    state.set_metrics(Size::new(300.0, 40.0), Size::new(300.0, 96.0));
    state.scroll_to(Point::new(0.0, 30.0));
    assert_eq!(state.offset(), Point::new(0.0, 30.0));
    let tall = LayoutBox::new().height(SizeRule::fixed(tokens::SPACE_10));
    let element: Element<()> = ScrollArea::new(state.clone()).child(tall).into();
    let node = element.as_scroll().expect("scroll");
    let measured = measure_area(node, &theme, fixed(300.0, 200.0));
    assert_eq!(measured.viewport, Size::new(300.0, 200.0));
    assert_eq!(measured.content, Size::new(300.0, 96.0));
    assert_eq!(state.max_offset(), Point::new(0.0, 0.0));
    assert_eq!(state.offset(), Point::new(0.0, 0.0));
}

#[test]
fn nested_scroll_areas_measure_recursively_and_chain_without_double_consuming() {
    let theme = theme();
    let outer_state = ScrollState::new();
    let inner_state = ScrollState::new();
    let inner_content = LayoutBox::new().height(SizeRule::fixed(tokens::SPACE_10)); // 96dp
    let inner: Element<()> = ScrollArea::new(inner_state.clone())
        .axis(ScrollAxis::Vertical)
        .height(SizeRule::fixed(tokens::SPACE_5)) // 16dp 视口
        .child(inner_content)
        .into();
    let outer: Element<()> = ScrollArea::new(outer_state.clone()).child(inner).into();
    let outer_node = outer.as_scroll().expect("外层 scroll");
    // 外视口 300×8；内容（内层 ScrollArea 视口）300×16；内层视口 300×16、内容 300×96。
    let measured = measure_area(outer_node, &theme, fixed(300.0, 8.0));
    assert_eq!(measured.viewport, Size::new(300.0, 8.0));
    assert_eq!(measured.content, Size::new(300.0, 16.0));
    assert_eq!(inner_state.axis(), ScrollAxis::Vertical);
    assert_eq!(inner_state.viewport(), Size::new(300.0, 16.0));
    assert_eq!(inner_state.content_size(), Size::new(300.0, 96.0));
    assert_eq!(inner_state.max_offset(), Point::new(0.0, 80.0));
    assert_eq!(outer_state.viewport(), Size::new(300.0, 8.0));
    assert_eq!(outer_state.content_size(), Size::new(300.0, 16.0));
    assert_eq!(outer_state.max_offset(), Point::new(0.0, 8.0));

    // 嵌套滚动链：内层先滚到底（80），剩余 20 给外层；外层只能滚 8 → 剩 12 不重复消费。
    let states = [inner_state.clone(), outer_state.clone()];
    let leftover = apply_wheel(&states, Point::new(0.0, 100.0), 1.0, ms(100));
    assert_eq!(leftover, Point::new(0.0, 12.0));
    assert_eq!(inner_state.offset(), Point::new(0.0, 80.0));
    assert_eq!(outer_state.offset(), Point::new(0.0, 8.0));
    // 反向：内层先回到顶部（80），剩余 -20 给外层，外层回到顶部后剩 -12。
    let leftover = apply_wheel(&states, Point::new(0.0, -100.0), 1.0, ms(110));
    assert_eq!(leftover, Point::new(0.0, -12.0));
    assert_eq!(inner_state.offset(), Point::new(0.0, 0.0));
    assert_eq!(outer_state.offset(), Point::new(0.0, 0.0));
    // 内层能全部消费时外层不动。
    let leftover = apply_wheel(&states, Point::new(0.0, 30.0), 1.0, ms(120));
    assert_eq!(leftover, Point::new(0.0, 0.0));
    assert_eq!(inner_state.offset(), Point::new(0.0, 30.0));
    assert_eq!(outer_state.offset(), Point::new(0.0, 0.0));
    // 键盘同规则：内层有空间时内层消费；内层到底后同一键才落到外层。
    assert_eq!(
        apply_key_scroll(&states, focus::ScrollCommand::LineDown, 20.0, ms(130)),
        Some(0)
    );
    assert_eq!(inner_state.offset(), Point::new(0.0, 50.0));
    assert_eq!(outer_state.offset(), Point::new(0.0, 0.0));
    inner_state.scroll_to(Point::new(0.0, 80.0));
    assert_eq!(
        apply_key_scroll(&states, focus::ScrollCommand::LineDown, 20.0, ms(140)),
        Some(1)
    );
    assert_eq!(
        inner_state.offset(),
        Point::new(0.0, 80.0),
        "内层到底后不再被同一键滚动"
    );
    assert_eq!(outer_state.offset().y, 8.0); // 从 0 滚 20 夹到 8
}
