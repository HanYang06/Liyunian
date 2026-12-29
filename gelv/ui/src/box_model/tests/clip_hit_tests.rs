//! 裁剪与命中单测：矩形裁剪交集、命中矩形与跨缩放取整。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn clip_is_rectangular_padding_box_and_effect_clip_intersects() {
    let theme = light_theme();
    let render = render_for(&theme, 1.0);
    let clipped = Box::new()
        .padding(tokens::SPACE_3)
        .border(tokens::BORDER_SUBTLE, tokens::BORDER_1)
        .radius(tokens::RADIUS_6)
        .clip(true)
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_7)),
        );
    let layout = render.layout(&Box::new().child(clipped));
    let outer = &layout.children[0];
    assert_eq!(outer.geometry.clip_rect, Some(outer.geometry.padding_box));
    let inner = &outer.children[0];
    assert_eq!(inner.geometry.clip_rect, None);
    assert_eq!(
        inner.geometry.effective_clip,
        Some(outer.geometry.padding_box)
    );
    // 内层盒子若自己也裁剪，有效裁剪是两个矩形（各自 padding box）的交集。
    let nested_clip = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_9))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .clip(true)
        .child(Box::new().width(SizeRule::fixed(tokens::SPACE_7)));
    let layout = render.layout(
        &Box::new().child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_10))
                .clip(true)
                .child(nested_clip),
        ),
    );
    let mid = &layout.children[0];
    let leaf = &mid.children[0];
    let inner = &leaf.children[0];
    let expected = mid
        .geometry
        .clip_rect
        .expect("mid clips")
        .intersect(&leaf.geometry.clip_rect.expect("leaf clips"))
        .expect("intersection exists");
    assert_eq!(expected, Rect::new(0.0, 0.0, 64.0, 64.0));
    assert_eq!(inner.geometry.effective_clip, Some(expected));
}

#[test]
fn hit_test_uses_final_rectangles_and_ignores_radius_and_margin() {
    let theme = light_theme();
    let render = render_for(&theme, 1.0);
    let parent = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .radius(tokens::RADIUS_FULL)
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_7))
                .height(SizeRule::fixed(tokens::SPACE_7))
                .margin(Margin::new(
                    tokens::SPACE_3,
                    tokens::SPACE_0,
                    tokens::SPACE_0,
                    tokens::SPACE_3,
                )),
        );
    let layout = render.layout(&Box::new().child(parent));
    let parent = &layout.children[0];
    let child = &parent.children[0];
    assert_eq!(parent.geometry.border_box.size.width, 96.0);
    // 子项 margin 左 8 上 8 → border box 在 (8, 8)，尺寸 32×32。
    assert_eq!(child.geometry.border_box, Rect::new(8.0, 8.0, 32.0, 32.0));
    // margin 区域命中父盒而不是子项。
    let hit = layout.hit_test(Point::new(4.0, 4.0)).expect("parent hit");
    assert_eq!(hit.geometry.border_box, parent.geometry.border_box);
    // 子项内部命中子项（最深节点）。
    let hit = layout.hit_test(Point::new(20.0, 20.0)).expect("child hit");
    assert_eq!(hit.geometry.border_box, child.geometry.border_box);
    // 父级圆角不缩小命中范围：border box 左上角仍在父命中矩形内（只是被 margin 区命中父）。
    assert!(parent.geometry.hit_rect.contains(Point::new(0.0, 0.0)));
    // 盒外不命中。
    assert!(parent.hit_test(Point::new(96.0, 96.0)).is_none());
}

#[test]
fn hit_test_respects_padding_box_clip_for_children_but_not_own_surface() {
    let theme = light_theme();
    let render = render_for(&theme, 1.0);
    let clipped = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .border(tokens::BORDER_SUBTLE, tokens::BORDER_1)
        .padding(tokens::SPACE_3)
        .clip(true)
        .child(
            Box::new()
                .offset(tokens::SPACE_3, tokens::SPACE_3)
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_7)),
        );
    let layout = render.layout(&Box::new().child(clipped));
    let parent = &layout.children[0];
    let child = &parent.children[0];
    // 父 padding box = border box 内缩 1 → (1,1,94,94)。
    assert_eq!(parent.geometry.padding_box, Rect::new(1.0, 1.0, 94.0, 94.0));
    // 子项 border box 在 (17, 17, 96, 32)；hit_rect 被父 padding box (1..95) 裁剪到右边缘 95。
    assert_eq!(child.geometry.hit_rect, Rect::new(17.0, 17.0, 78.0, 32.0));
    // 子项在父 padding box 外（clip 外）的部分不可命中 → 落在父边框环，命中父盒。
    let hit = layout.hit_test(Point::new(95.5, 20.0)).expect("parent hit");
    assert_eq!(hit.geometry.border_box, parent.geometry.border_box);
    // 父自己的边框环仍可命中自己（本盒 clip 不裁自己的 surface）。
    let hit = layout
        .hit_test(Point::new(0.5, 50.0))
        .expect("parent border hit");
    assert_eq!(hit.geometry.border_box, parent.geometry.border_box);
}

#[test]
fn physical_rounding_does_not_drift_across_scales() {
    let theme = light_theme();
    let scene = Box::new().child(
        Box::new()
            .offset(tokens::SPACE_5, tokens::SPACE_5)
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_10))
            .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
            .padding(tokens::SPACE_4)
            .child(
                Box::new()
                    .offset(tokens::SPACE_3, tokens::SPACE_3)
                    .width(SizeRule::fixed(tokens::SPACE_8))
                    .height(SizeRule::fixed(tokens::SPACE_7)),
            ),
    );
    let reference = scene.layout(&theme, Size::new(1280.0, 800.0));
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        let render = render_for(&theme, scale);
        let effective = f64::from(scale);
        let layout = scene.layout(&theme, Size::new(1280.0, 800.0));
        // 布局几何与缩放无关（dp 全程 f64，取整只在绘制边界）。
        assert_eq!(layout.geometry.border_box, reference.geometry.border_box);
        let card = &layout.children[0];
        let chip = &card.children[0];
        for node in [card, chip] {
            let rect = node.geometry.border_box;
            let physical = render.physical_rect(rect);
            let expected_x = (rect.origin.x * effective).round() as i32;
            let expected_y = (rect.origin.y * effective).round() as i32;
            let expected_right = (rect.right() * effective).round() as i32;
            let expected_bottom = (rect.bottom() * effective).round() as i32;
            assert_eq!(physical.x, expected_x);
            assert_eq!(physical.y, expected_y);
            assert_eq!(physical.width, expected_right - expected_x);
            assert_eq!(physical.height, expected_bottom - expected_y);
            assert!(physical.width >= 0 && physical.height >= 0);
        }
        // 1dp 边框在 100%–200% 下至少 1 物理像素且按同一公式取整。
        let border_px = render.physical_len(card.paint.border_width);
        assert_eq!(border_px, (effective).round() as i32);
        assert!(border_px >= 1);
    }
}
