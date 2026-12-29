//! Adaptive 单测：尺寸类断点、只布局选中方案与命中辅助。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn adaptive_size_class_boundaries_and_only_selected_plan_is_laids_out() {
    let theme = light_theme();
    let plan = |width: Token<Length>| fixed_box(width, tokens::SPACE_3);
    let adaptive: Adaptive<()> = Adaptive::new()
        .compact(plan(tokens::SPACE_4))
        .medium(plan(tokens::SPACE_5))
        .expanded(plan(tokens::SPACE_6));
    let element: Element<()> = adaptive.into();
    let cases = [
        (639.0_f64, 12.0_f64),
        (640.0, 16.0),
        (1023.0, 16.0),
        (1024.0, 24.0),
        (1600.0, 24.0),
    ];
    for (viewport_width, expected_plan_width) in cases {
        let laid = layout_root(&element, &theme, Size::new(viewport_width, 100.0));
        approx(laid.geometry.border_box.size.width, viewport_width);
        approx(laid.geometry.border_box.size.height, 100.0);
        assert_eq!(laid.children.len(), 1, "Adaptive 只应排布选中方案");
        approx(
            laid.children[0].geometry.border_box.size.width,
            expected_plan_width,
        );
        approx(laid.children[0].geometry.border_box.origin.x, 0.0);
    }

    // 每个尺寸类：其余两个方案用会 panic 的 ChildLayout，证明未选方案不参与测量/排布。
    for (viewport_width, selected_width) in [(639.0_f64, 12.0_f64), (700.0, 16.0), (1024.0, 24.0)] {
        let compact = if (selected_width - 12.0).abs() < 0.5 {
            plan(tokens::SPACE_4)
        } else {
            panic_box()
        };
        let medium = if (selected_width - 16.0).abs() < 0.5 {
            plan(tokens::SPACE_5)
        } else {
            panic_box()
        };
        let expanded = if (selected_width - 24.0).abs() < 0.5 {
            plan(tokens::SPACE_6)
        } else {
            panic_box()
        };
        let adaptive: Adaptive<()> = Adaptive::new()
            .compact(compact)
            .medium(medium)
            .expanded(expanded);
        let element: Element<()> = adaptive.into();
        let laid = layout_root(&element, &theme, Size::new(viewport_width, 100.0));
        assert_eq!(laid.children.len(), 1);
        approx(
            laid.children[0].geometry.border_box.size.width,
            selected_width,
        );
    }
}

#[test]
fn adaptive_hit_test_ignores_unselected_plans_and_helpers_expose_selection() {
    let theme = light_theme();
    let adaptive: Adaptive<()> = Adaptive::new()
        .compact(fixed_box(tokens::SPACE_4, tokens::SPACE_3))
        .medium(fixed_box(tokens::SPACE_6, tokens::SPACE_3))
        .expanded(fixed_box(tokens::SPACE_7, tokens::SPACE_3));
    let element: Element<()> = adaptive.into();
    let node = adaptive_node(&element);
    assert_eq!(node.size_class(&theme, 639.0), SizeClass::Compact);
    assert_eq!(node.size_class(&theme, 640.0), SizeClass::Medium);
    assert_eq!(node.size_class(&theme, 1024.0), SizeClass::Expanded);
    assert!(node.selected_plan(&theme, 100.0).is_some());
    assert!(node.has_plan(SizeClass::Compact));
    let laid = layout_root(&element, &theme, Size::new(639.0, 100.0));
    let selected_hit = laid
        .hit_test(Point::new(5.0, 5.0))
        .expect("选中方案内应命中");
    assert!(std::ptr::eq(selected_hit, &raw const laid.children[0]));
    // 未选中方案 Medium 宽 24：若被错误排布，会在 x=5..29 命中；实际只应命中 Adaptive 根。
    let outside_selected = laid
        .hit_test(Point::new(20.0, 5.0))
        .expect("Adaptive 根应可命中");
    assert!(std::ptr::eq(outside_selected, &raw const laid));
}
