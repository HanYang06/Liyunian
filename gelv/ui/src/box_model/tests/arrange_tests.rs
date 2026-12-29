//! 排布单测：offset/out_of_flow 定位、流内 margin 与子项排列钩子。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn legacy_offset_stays_relative_to_content_origin_and_is_out_of_flow() {
    let theme = light_theme();
    let render = render_for(&theme, 1.0);
    let parent = Box::new()
        .width(SizeRule::hug())
        .height(SizeRule::hug())
        .padding(tokens::SPACE_3)
        .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
        .child(
            Box::new()
                .offset(tokens::SPACE_3, tokens::SPACE_4)
                .width(SizeRule::fixed(tokens::SPACE_7))
                .height(SizeRule::fixed(tokens::SPACE_6)),
        );
    let layout = render.layout(&Box::new().child(parent));
    let parent = &layout.children[0];
    // Hug 尺寸不含出流子项：仅 border+padding = (1+8)×2 = 18。
    assert!(approx(parent.geometry.border_box.size.width, 18.0));
    assert!(approx(parent.geometry.border_box.size.height, 18.0));
    let child = &parent.children[0];
    // 出流子项：父 content 原点 (9, 9) + offset (8, 12)。
    assert_eq!(child.geometry.border_box.origin, Point::new(17.0, 21.0));
    assert!(!parent.geometry.has_baseline);
    assert!(approx(
        parent.geometry.baseline,
        parent.geometry.border_box.bottom()
    ));
}

#[test]
fn out_of_flow_anchors_to_padding_box_and_excluded_from_hug_baseline() {
    let theme = light_theme();
    let render = render_for(&theme, 1.0);
    let leaf = || Arc::new(WrapText::new(4)) as Arc<dyn LeafMeasure>;
    let parent = Box::new()
        .width(SizeRule::hug())
        .height(SizeRule::hug())
        .padding(tokens::SPACE_3)
        .border(tokens::BORDER_DEFAULT, tokens::BORDER_2)
        .child(
            Box::new()
                .out_of_flow(tokens::SPACE_3, tokens::SPACE_3)
                .width(SizeRule::fixed(tokens::SPACE_7))
                .height(SizeRule::fixed(tokens::SPACE_6))
                .margin(Margin::new(
                    tokens::SPACE_1,
                    tokens::SPACE_0,
                    tokens::SPACE_0,
                    tokens::SPACE_2,
                ))
                .content(leaf()),
        );
    let layout = render.layout(&Box::new().child(parent));
    let parent = &layout.children[0];
    // Hug 不含出流子项与它的内容基线。
    assert!(approx(parent.geometry.border_box.size.width, 20.0));
    assert!(approx(parent.geometry.border_box.size.height, 20.0));
    assert!(!parent.geometry.has_baseline);
    let child = &parent.children[0];
    // padding box 原点 (2, 2) + offset (8, 8) + margin 左上 (4, 2)。
    assert_eq!(child.geometry.border_box.origin, Point::new(14.0, 12.0));
    // 子项自己仍有基线（来自叶内容）。
    assert!(child.geometry.has_baseline);
}

#[test]
fn in_flow_margins_are_applied_per_child_inside_content_extent() {
    let theme = light_theme();
    let render = render_for(&theme, 1.0);
    let parent = Box::new()
        .width(SizeRule::hug())
        .height(SizeRule::hug())
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_6))
                .height(SizeRule::fixed(tokens::SPACE_6))
                .margin(Margin::new(
                    tokens::SPACE_1,
                    tokens::SPACE_2,
                    tokens::SPACE_3,
                    tokens::SPACE_2,
                )),
        )
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_5))
                .height(SizeRule::fixed(tokens::SPACE_5))
                .margin(Margin::new(
                    tokens::SPACE_3,
                    tokens::SPACE_0,
                    tokens::SPACE_0,
                    tokens::SPACE_0,
                )),
        );
    let layout = render.layout(&Box::new().child(parent));
    let parent = &layout.children[0];
    // 第一个子项：margin 左 4 右 4、上 2 下 8 → 宽 24+8=32，高 24+10=34。
    // 第二个子项：margin 上 8 → 高 16+8=24，宽 16；两者在 content 原点重叠放置（显式定位模式）。
    // Hug 取最大值：32 × 34（margin 不合并：各自的 margin 都完整计入）。
    assert!(approx(parent.geometry.border_box.size.width, 32.0));
    assert!(approx(parent.geometry.border_box.size.height, 34.0));
    let first = &parent.children[0];
    let second = &parent.children[1];
    assert_eq!(first.geometry.border_box.origin, Point::new(4.0, 2.0));
    assert_eq!(second.geometry.border_box.origin, Point::new(0.0, 8.0));
}

#[test]
fn child_layout_hook_stacks_children_and_keeps_margins_unmerged() {
    let theme = light_theme();
    let render = render_for(&theme, 1.0);
    let mut stack = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::hug())
        .child(
            Box::new()
                .height(SizeRule::fixed(tokens::SPACE_6))
                .width(SizeRule::fixed(tokens::SPACE_7))
                .margin(Margin::new(
                    tokens::SPACE_0,
                    tokens::SPACE_0,
                    tokens::SPACE_3,
                    tokens::SPACE_0,
                )),
        )
        .child(
            Box::new()
                .height(SizeRule::fixed(tokens::SPACE_5))
                .width(SizeRule::fixed(tokens::SPACE_6))
                .margin(Margin::new(
                    tokens::SPACE_3,
                    tokens::SPACE_0,
                    tokens::SPACE_0,
                    tokens::SPACE_0,
                )),
        );
    stack.layout = Some(Arc::new(ColumnStack));
    let layout = render.layout(&Box::new().child(stack));
    let stack = &layout.children[0];
    let first = &stack.children[0];
    let second = &stack.children[1];
    // 第一项 24 高 + 下 margin 8；第二项上 margin 8 → 间距 16（不合并成 8）。
    assert_eq!(first.geometry.border_box.origin.y, 0.0);
    assert_eq!(second.geometry.border_box.origin.y, 40.0);
    assert!(approx(stack.geometry.border_box.size.height, 56.0));
}
