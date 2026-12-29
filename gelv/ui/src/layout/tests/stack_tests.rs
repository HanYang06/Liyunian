//! HStack/VStack 单测：gap、margin、主轴/交叉轴对齐、Fill 权重分配、基线与溢出。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn hstack_gap_margin_and_justify_geometry() {
    let theme = light_theme();
    let viewport = Size::new(400.0, 48.0);
    let build = |justify: MainAxis| {
        let child_a = fixed_box(tokens::SPACE_5, tokens::SPACE_5).margin(
            crate::box_model::Margin::xy(tokens::SPACE_2, tokens::SPACE_1),
        );
        let child_b = fixed_box(tokens::SPACE_4, tokens::SPACE_5);
        let hstack: HStack<()> = HStack::new()
            .gap(tokens::SPACE_3)
            .justify(justify)
            .align(CrossAxis::Start)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fixed(tokens::SPACE_8))
            .child(child_a)
            .child(child_b);
        let element: Element<()> = hstack.into();
        layout_root(&element, &theme, viewport)
    };
    // 两个子项：A 外框 4+16+4=24、B 12，gap 8；总主轴 44。
    let expected: [(MainAxis, f64, f64); 4] = [
        (MainAxis::Start, 4.0, 32.0),
        (MainAxis::Center, 182.0, 210.0),
        (MainAxis::End, 360.0, 388.0),
        (MainAxis::SpaceBetween, 4.0, 388.0),
    ];
    for (justify, expected_a_x, expected_b_x) in expected {
        let laid = build(justify);
        approx(laid.geometry.border_box.size.width, 400.0);
        approx(laid.geometry.border_box.size.height, 48.0);
        let a = laid.children[0].geometry.border_box;
        let b = laid.children[1].geometry.border_box;
        approx(a.origin.x, expected_a_x);
        approx(a.origin.y, 2.0);
        approx(a.size.width, 16.0);
        approx(a.size.height, 16.0);
        approx(b.origin.x, expected_b_x);
        approx(b.origin.y, 0.0);
        approx(b.size.width, 12.0);
        approx(b.size.height, 16.0);
        approx(laid.geometry.overflow.width, 0.0);
    }
}

#[test]
fn hstack_fill_weights_min_max_and_redistribution() {
    let theme = light_theme();
    // 宽度 400：固定 96，剩余 304。A(w1,min32,max64)、B(w2,no max)、C(w0→1,no max)。
    // 第一轮 76/152/76 → A 夹到 64；余 240 按 w2/w1 重分为 160/80。
    let hstack: HStack<()> = HStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_8))
        .child(fixed_box(tokens::SPACE_10, tokens::SPACE_5))
        .child(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_5))
                .min_width(tokens::SPACE_7)
                .max_width(tokens::SPACE_9),
        )
        .child(
            Box::new()
                .width(SizeRule::fill(FillWeight::TWO))
                .height(SizeRule::fixed(tokens::SPACE_5))
                .min_width(tokens::SPACE_7),
        )
        .child(
            Box::new()
                .width(SizeRule::fill(FillWeight::new(0)))
                .height(SizeRule::fixed(tokens::SPACE_5))
                .min_width(tokens::SPACE_7),
        );
    let element: Element<()> = hstack.into();
    let laid = layout_root(&element, &theme, Size::new(400.0, 48.0));
    let widths: Vec<f64> = laid
        .children
        .iter()
        .map(|child| child.geometry.border_box.size.width)
        .collect();
    approx(widths[0], 96.0);
    approx(widths[1], 64.0);
    approx(widths[2], 160.0);
    approx(widths[3], 80.0);
    approx(laid.children[1].geometry.border_box.origin.x, 96.0);
    approx(laid.children[2].geometry.border_box.origin.x, 160.0);
    approx(laid.children[3].geometry.border_box.origin.x, 320.0);
    approx(laid.geometry.overflow.width, 0.0);

    // 最小尺寸夹取后二次分配：A(w1,min96)、B(w3)。剩余 304 → A 76 夹到 96，B 得 208。
    let hstack: HStack<()> = HStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_8))
        .child(fixed_box(tokens::SPACE_10, tokens::SPACE_5))
        .child(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_5))
                .min_width(tokens::SPACE_10),
        )
        .child(
            Box::new()
                .width(SizeRule::fill(FillWeight::THREE))
                .height(SizeRule::fixed(tokens::SPACE_5)),
        );
    let element: Element<()> = hstack.into();
    let laid = layout_root(&element, &theme, Size::new(400.0, 48.0));
    approx(laid.children[1].geometry.border_box.size.width, 96.0);
    approx(laid.children[2].geometry.border_box.size.width, 208.0);
    approx(laid.children[2].geometry.border_box.origin.x, 192.0);
    approx(laid.geometry.overflow.width, 0.0);
}

#[test]
fn stack_minima_overflow_keeps_minimums_and_never_goes_negative() {
    let theme = light_theme();
    // 视口 150：gap 8，两 Fill 最小各 96 → 最小和 200 > 150，溢出 50；保留最小。
    let hstack: HStack<()> = HStack::new()
        .gap(tokens::SPACE_3)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_8))
        .child(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_5))
                .min_width(tokens::SPACE_10),
        )
        .child(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_5))
                .min_width(tokens::SPACE_10),
        );
    let element: Element<()> = hstack.into();
    let laid = layout_root(&element, &theme, Size::new(150.0, 48.0));
    approx(laid.children[0].geometry.border_box.size.width, 96.0);
    approx(laid.children[1].geometry.border_box.size.width, 96.0);
    approx(laid.children[1].geometry.border_box.origin.x, 104.0);
    approx(laid.geometry.overflow.width, 50.0);
    assert!(laid.children.iter().all(|child| {
        child.geometry.border_box.size.width >= 0.0 && child.geometry.border_box.size.height >= 0.0
    }));
}

#[test]
fn stack_negative_remaining_falls_back_to_start_and_gaps_stay_non_negative() {
    let theme = light_theme();
    // 视口 100：两个 96 固定项 + gap 8 = 200 > 100；四种 justify 都退化为 Start。
    for justify in [
        MainAxis::Start,
        MainAxis::Center,
        MainAxis::End,
        MainAxis::SpaceBetween,
    ] {
        let hstack: HStack<()> = HStack::new()
            .gap(tokens::SPACE_3)
            .justify(justify)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fixed(tokens::SPACE_8))
            .child(fixed_box(tokens::SPACE_10, tokens::SPACE_5))
            .child(fixed_box(tokens::SPACE_10, tokens::SPACE_5));
        let element: Element<()> = hstack.into();
        let laid = layout_root(&element, &theme, Size::new(100.0, 48.0));
        approx(laid.children[0].geometry.border_box.origin.x, 0.0);
        approx(laid.children[1].geometry.border_box.origin.x, 104.0);
        approx(laid.geometry.overflow.width, 100.0);
    }
}

#[test]
fn cross_axis_alignment_start_center_end_and_fill() {
    let theme = light_theme();
    let build = |align: CrossAxis| {
        let hstack: HStack<()> = HStack::new()
            .align(align)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fixed(tokens::SPACE_8))
            .child(fixed_box(tokens::SPACE_5, tokens::SPACE_3))
            .child(fixed_box(tokens::SPACE_5, tokens::SPACE_5))
            .child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_5))
                    .height(SizeRule::fill(FillWeight::ONE)),
            );
        let element: Element<()> = hstack.into();
        layout_root(&element, &theme, Size::new(300.0, 100.0))
    };
    let center = build(CrossAxis::Center);
    approx(center.children[0].geometry.border_box.origin.y, 20.0);
    approx(center.children[1].geometry.border_box.origin.y, 16.0);
    approx(center.children[2].geometry.border_box.origin.y, 0.0);
    approx(center.children[2].geometry.border_box.size.height, 48.0);
    let end = build(CrossAxis::End);
    approx(end.children[0].geometry.border_box.origin.y, 40.0);
    approx(end.children[1].geometry.border_box.origin.y, 32.0);
    approx(end.children[2].geometry.border_box.size.height, 48.0);
    let start = build(CrossAxis::Start);
    approx(start.children[0].geometry.border_box.origin.y, 0.0);
    approx(start.children[1].geometry.border_box.origin.y, 0.0);
}

#[test]
fn hstack_baseline_alignment_uses_box_baselines_and_reports_stack_baseline() {
    let theme = light_theme();
    let hstack: HStack<()> = HStack::new()
        .align(CrossAxis::Baseline)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .child(content_box(Size::new(20.0, 20.0), 15.0))
        .child(content_box(Size::new(20.0, 20.0), 10.0));
    let element: Element<()> = hstack.into();
    let laid = layout_root(&element, &theme, Size::new(400.0, 100.0));
    // baseline_offset = max(15, 10) = 15；child1 top = 0，child2 top = 5，内容高 25。
    approx(laid.geometry.border_box.size.width, 96.0);
    approx(laid.geometry.border_box.size.height, 25.0);
    approx(laid.children[0].geometry.border_box.origin.y, 0.0);
    approx(laid.children[1].geometry.border_box.origin.y, 5.0);
    approx(laid.children[0].geometry.border_box.origin.x, 0.0);
    approx(laid.children[1].geometry.border_box.origin.x, 20.0);
    // HStack 自身基线 = 首个有内容基线子项的 border 顶 + 相对基线 = 15。
    assert!(laid.geometry.has_baseline);
    approx(laid.geometry.baseline, 15.0);
}

#[test]
fn vstack_main_and_cross_alignment_geometry() {
    let theme = light_theme();
    // 宽 320、高固定 96：子项高 16/24 + gap 4 = 44，剩余 52；justify End，align Center。
    let vstack: VStack<()> = VStack::new()
        .gap(tokens::SPACE_2)
        .justify(MainAxis::End)
        .align(CrossAxis::Center)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .child(fixed_box(tokens::SPACE_5, tokens::SPACE_5))
        .child(fixed_box(tokens::SPACE_7, tokens::SPACE_6));
    let element: Element<()> = vstack.into();
    let laid = layout_root(&element, &theme, Size::new(320.0, 96.0));
    approx(laid.geometry.border_box.size.width, 320.0);
    approx(laid.geometry.border_box.size.height, 96.0);
    approx(laid.children[0].geometry.border_box.origin.x, 152.0);
    approx(laid.children[0].geometry.border_box.origin.y, 52.0);
    approx(laid.children[1].geometry.border_box.origin.x, 144.0);
    approx(laid.children[1].geometry.border_box.origin.y, 72.0);

    // 纵向 Fill 权重：视口 320x100，固定高 16 + gap 4，剩余 80 → w1=20、w3=60。
    let vstack: VStack<()> = VStack::new()
        .gap(tokens::SPACE_2)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(fixed_box(tokens::SPACE_5, tokens::SPACE_5))
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_5))
                .height(SizeRule::fill(FillWeight::ONE)),
        )
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_5))
                .height(SizeRule::fill(FillWeight::THREE)),
        );
    let element: Element<()> = vstack.into();
    let laid = layout_root(&element, &theme, Size::new(320.0, 100.0));
    approx(laid.children[1].geometry.border_box.size.height, 19.0);
    approx(laid.children[2].geometry.border_box.size.height, 57.0);
    approx(laid.children[1].geometry.border_box.origin.y, 20.0);
    approx(laid.children[2].geometry.border_box.origin.y, 43.0);
    approx(laid.geometry.overflow.height, 0.0);
}
