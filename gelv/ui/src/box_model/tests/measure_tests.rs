//! 测量单测：根尺寸、嵌套几何、Hug 换行、min/max 夹取与基线。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn root_fills_effective_dp_viewport() {
    let theme = light_theme();
    let render = render_for(&theme, 1.0);
    assert!((render.app_scale() - 0.8).abs() < 1e-6);
    assert!((render.viewport_dp().width - 1600.0).abs() < 1e-6);
    assert!((render.viewport_dp().height - 1000.0).abs() < 1e-6);
    let layout = render.layout(&Box::new().background(tokens::BG_CANVAS));
    let rect = layout.geometry.border_box;
    assert_eq!(rect, Rect::new(0.0, 0.0, 1600.0, 1000.0));
    assert!(layout.geometry.clip_rect.is_none());
    assert!(layout.geometry.effective_clip.is_none());
    assert_eq!(layout.geometry.hit_rect, rect);
    // 没有内容时基线退到 border box 底边。
    assert!(approx(layout.geometry.baseline, 1000.0));
    assert!(!layout.geometry.has_baseline);
}

#[test]
fn nested_geometry_obeys_border_padding_and_content_origin() {
    let theme = light_theme();
    let render = render_for(&theme, 1.0);
    let glass = Box::new()
        .offset(tokens::SPACE_6, tokens::SPACE_6)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .padding(tokens::SPACE_4)
        .border(tokens::BORDER_DEFAULT, tokens::BORDER_2)
        .radius(tokens::RADIUS_6)
        .child(
            Box::new()
                .offset(tokens::SPACE_3, tokens::SPACE_3)
                .width(SizeRule::fixed(tokens::SPACE_7))
                .height(SizeRule::fixed(tokens::SPACE_7))
                .radius(tokens::RADIUS_FULL),
        );
    let layout = render.layout(&Box::new().child(glass));
    let card = &layout.children[0];
    assert_eq!(card.geometry.border_box, Rect::new(24.0, 24.0, 96.0, 96.0));
    assert_eq!(card.geometry.padding_box, Rect::new(26.0, 26.0, 92.0, 92.0));
    assert_eq!(card.geometry.content_box, Rect::new(38.0, 38.0, 68.0, 68.0));
    // 96dp 见方、16dp 圆角：未触发夹取。
    assert!((card.paint.radius - 16.0).abs() < 1e-9);
    let chip = &card.children[0];
    assert_eq!(chip.geometry.border_box, Rect::new(46.0, 46.0, 32.0, 32.0));
    // RADIUS_FULL 夹到 min(32, 32) / 2。
    assert!((chip.paint.radius - 16.0).abs() < 1e-9);
    // 不变量：border box = content + padding + border（四边等宽）。
    for node in [card, chip] {
        let g = &node.geometry;
        assert!(
            (g.border_box.size.width
                - g.content_box.size.width
                - 2.0 * (node.paint.border_width + node.paint.padding))
                .abs()
                < 1e-9
        );
        assert!(
            (g.border_box.size.height
                - g.content_box.size.height
                - 2.0 * (node.paint.border_width + node.paint.padding))
                .abs()
                < 1e-9
        );
    }
}

#[test]
fn hug_wraps_content_through_leaf_measure_hook() {
    let theme = light_theme();
    let render = render_for(&theme, 1.0);
    // 20 字 × 8dp = 160dp 自然宽度；父容器 96dp（padding 8×2 → 内容 80dp）下换行成 2 行。
    let text = Box::new()
        .width(SizeRule::hug())
        .height(SizeRule::hug())
        .content(Arc::new(WrapText::new(20)));
    let card = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::hug())
        .padding(tokens::SPACE_3)
        .child(text);
    let layout = render.layout(&Box::new().child(card));
    let card = &layout.children[0];
    // 卡片固定宽 96；Hug 高 = 内容 2 行 × 20 + 2×8 = 56。
    assert_eq!(card.geometry.border_box.size.width, 96.0);
    assert!(approx(card.geometry.border_box.size.height, 56.0));
    let child = &card.children[0];
    assert!(approx(child.geometry.border_box.size.width, 80.0));
    assert!(approx(child.geometry.border_box.size.height, 40.0));
    // 基线来自叶内容：padding 8 + 内容首行基线 15 = 23（相对卡片顶边）。
    assert!(child.geometry.has_baseline);
    assert!(approx(
        child.geometry.baseline - card.geometry.border_box.origin.y,
        8.0 + 15.0
    ));
    // 卡片自身基线来自第一个有基线子项。
    assert!(card.geometry.has_baseline);
    assert!(approx(card.geometry.baseline, 23.0));
}

#[test]
fn hug_shrinks_to_natural_width_and_min_max_clamp_fixed_sizes() {
    let theme = light_theme();
    let render = render_for(&theme, 1.0);
    let natural = Box::new()
        .width(SizeRule::hug())
        .height(SizeRule::hug())
        .padding(tokens::SPACE_2)
        .content(Arc::new(WrapText::new(5)));
    let m = natural.measure(
        &theme,
        Constraints {
            min_width: 0.0,
            max_width: 400.0,
            min_height: 0.0,
            max_height: f64::INFINITY,
            available_width: 400.0,
            available_height: 400.0,
        },
    );
    // 5 字 × 8 = 40，加 padding 4×2 = 48；高度 1 行 20 + 8 = 28。
    assert!(approx(m.size.width, 48.0));
    assert!(approx(m.size.height, 28.0));
    assert!(approx(m.intrinsic.min_width, 8.0 + 8.0));
    assert!(approx(m.intrinsic.max_width, 40.0 + 8.0));
    // Fixed + min/max：先提议再夹取。
    let fixed = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .max_width(tokens::SPACE_9)
        .height(SizeRule::fixed(tokens::SPACE_10))
        .min_height(tokens::SPACE_10);
    let layout = render.layout(&Box::new().child(fixed));
    let child = &layout.children[0];
    assert!(approx(child.geometry.border_box.size.width, 64.0));
    assert!(approx(child.geometry.border_box.size.height, 96.0));
    // min 大于可用时保留最小并报告溢出。
    let squeezed = Box::new()
        .width(SizeRule::hug())
        .min_width(tokens::SPACE_10)
        .height(SizeRule::fixed(tokens::SPACE_5));
    let m = squeezed.measure(
        &theme,
        Constraints {
            min_width: 0.0,
            max_width: 32.0,
            min_height: 0.0,
            max_height: 400.0,
            available_width: 32.0,
            available_height: 400.0,
        },
    );
    assert!(approx(m.size.width, 96.0));
    assert!(m.overflow.width >= 64.0 - 1e-6);
}

#[test]
fn fixed_child_may_overflow_free_layout_and_reports_it() {
    let theme = light_theme();
    let render = render_for(&theme, 1.0);
    let parent = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_9))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_7)),
        );
    let layout = render.layout(&Box::new().child(parent));
    let parent = &layout.children[0];
    let child = &parent.children[0];
    // 显式定位模式下 Fixed 不被父可用尺寸夹取（保留既有溢出绘制语义）。
    assert!(approx(child.geometry.border_box.size.width, 96.0));
    assert!(parent.geometry.overflow.width >= 32.0 - 1e-6);
    // 同输入同结果：重复测量与排布得到相同几何。
    let scene = || {
        Box::new().child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_9))
                .height(SizeRule::fixed(tokens::SPACE_10))
                .child(
                    Box::new()
                        .width(SizeRule::fixed(tokens::SPACE_10))
                        .height(SizeRule::fixed(tokens::SPACE_7)),
                ),
        )
    };
    let again = render.layout(&scene());
    assert_eq!(parent.geometry, again.children[0].geometry);
}

#[test]
fn baseline_uses_first_baseline_child_and_falls_back_to_bottom() {
    let theme = light_theme();
    let render = render_for(&theme, 1.0);
    let leaf = || Arc::new(WrapText::new(4)) as Arc<dyn LeafMeasure>;
    let parent = Box::new()
        .width(SizeRule::hug())
        .height(SizeRule::hug())
        .padding(tokens::SPACE_3)
        .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_6))
                .height(SizeRule::fixed(tokens::SPACE_6)),
        )
        .child(
            Box::new()
                .width(SizeRule::hug())
                .height(SizeRule::hug())
                .content(leaf()),
        )
        .child(
            Box::new()
                .width(SizeRule::hug())
                .height(SizeRule::hug())
                .content(leaf()),
        );
    let layout = render.layout(&Box::new().child(parent));
    let parent = &layout.children[0];
    // 第一个子项没有基线被跳过；第二个子项（内容第 2 个子）基线 = 内容原点 9 + 15 = 24。
    assert!(parent.geometry.has_baseline);
    assert!(approx(parent.geometry.baseline, 24.0));
    // 第一个子项（无内容）退到其 border box 底边。
    assert!(!parent.children[0].geometry.has_baseline);
    assert!(approx(
        parent.children[0].geometry.baseline,
        parent.children[0].geometry.border_box.bottom()
    ));
    // 完全无基线时父盒退到 border box 底边。
    let plain = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_9))
        .height(SizeRule::fixed(tokens::SPACE_8));
    let m = plain.measure(
        &theme,
        Constraints {
            min_width: 0.0,
            max_width: 400.0,
            min_height: 0.0,
            max_height: 400.0,
            available_width: 400.0,
            available_height: 400.0,
        },
    );
    assert!(!m.has_baseline);
    assert!(approx(m.baseline, 48.0));
}
