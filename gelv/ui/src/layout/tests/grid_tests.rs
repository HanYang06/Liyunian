//! Grid 与 Spacer 单测：列轨道、行列 gap、溢出与填充行为。

#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn grid_fixed_auto_fraction_columns_rows_and_gaps() {
    let theme = light_theme();
    let grid: Grid<()> = Grid::new()
        .columns([
            GridTrack::fixed(tokens::SPACE_9),
            GridTrack::auto(),
            GridTrack::fraction(1),
            GridTrack::fraction(2),
        ])
        .column_gap(tokens::SPACE_2)
        .row_gap(tokens::SPACE_2)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::Hug)
        .child(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_5)),
        )
        .child(content_box(Size::new(40.0, 12.0), 10.0))
        .child(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_5)),
        )
        .child(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_4)),
        )
        .child(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_3)),
        )
        .child(fixed_box(tokens::SPACE_6, tokens::SPACE_4));
    let element: Element<()> = grid.into();
    let laid = layout_root(&element, &theme, Size::new(320.0, 200.0));
    // 列宽：Fixed 64、Auto 40（child2 的 40 固有宽度）、Fraction 68/136；列 gap 4。
    // 行高：16、12；行 gap 4。
    approx(laid.geometry.border_box.size.width, 320.0);
    approx(laid.geometry.border_box.size.height, 32.0);
    let expected = [
        (0.0, 0.0, 64.0, 16.0),
        (68.0, 0.0, 40.0, 12.0),
        (112.0, 0.0, 68.0, 16.0),
        (184.0, 0.0, 136.0, 12.0),
        (0.0, 20.0, 64.0, 8.0),
        (68.0, 20.0, 24.0, 12.0),
    ];
    assert_eq!(laid.children.len(), expected.len());
    for (index, (x, y, width, height)) in expected.into_iter().enumerate() {
        let rect = laid.children[index].geometry.border_box;
        approx(rect.origin.x, x);
        approx(rect.origin.y, y);
        approx(rect.size.width, width);
        approx(rect.size.height, height);
    }
    approx(laid.geometry.overflow.width, 0.0);
    approx(laid.geometry.overflow.height, 0.0);
}

#[test]
fn grid_overflow_empty_tracks_and_missing_columns() {
    let theme = light_theme();
    // 视口 100：列 64+64+gap4=132 → 溢出 32。
    let grid: Grid<()> = Grid::new()
        .columns([
            GridTrack::fixed(tokens::SPACE_9),
            GridTrack::fixed(tokens::SPACE_9),
        ])
        .column_gap(tokens::SPACE_2)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::Hug)
        .child(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_3)),
        );
    let element: Element<()> = grid.into();
    let laid = layout_root(&element, &theme, Size::new(100.0, 100.0));
    approx(laid.geometry.overflow.width, 32.0);
    approx(laid.geometry.border_box.size.width, 100.0);
    approx(laid.children[0].geometry.border_box.size.width, 64.0);

    // 空 Grid：列轨道仍占宽度（64+64+4=132），高度 0。
    let grid: Grid<()> = Grid::new()
        .columns([
            GridTrack::fixed(tokens::SPACE_9),
            GridTrack::fixed(tokens::SPACE_9),
        ])
        .column_gap(tokens::SPACE_2);
    let element: Element<()> = grid.into();
    let laid = layout_root(&element, &theme, Size::new(300.0, 100.0));
    approx(laid.geometry.border_box.size.width, 132.0);
    approx(laid.geometry.border_box.size.height, 0.0);
    assert!(laid.children.is_empty());

    let missing: Element<()> = Grid::<()>::new().child(Box::new()).into();
    assert_eq!(
        missing.validate().expect_err("缺列必须失败").message(),
        "Grid 缺少列轨道"
    );
    let empty_columns: Element<()> = Grid::<()>::new()
        .columns(Vec::<GridTrack>::new())
        .child(Box::new())
        .into();
    assert_eq!(
        empty_columns
            .validate()
            .expect_err("空列必须失败")
            .message(),
        "Grid 缺少列轨道"
    );
}

#[test]
fn grid_auto_column_includes_child_margins() {
    let theme = light_theme();
    let grid: Grid<()> = Grid::new()
        .columns([GridTrack::auto(), GridTrack::fraction(1)])
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::Hug)
        .child(
            content_box(Size::new(20.0, 8.0), 6.0).margin(crate::box_model::Margin::xy(
                tokens::SPACE_2,
                tokens::SPACE_0,
            )),
        )
        .child(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_3)),
        );
    let element: Element<()> = grid.into();
    let laid = layout_root(&element, &theme, Size::new(100.0, 100.0));
    // Auto 列 = 20 + margin 左右 4+4 = 28；Fraction 列 = 100 - 28 = 72。
    approx(laid.children[0].geometry.border_box.origin.x, 4.0);
    approx(laid.children[0].geometry.border_box.size.width, 20.0);
    approx(laid.children[1].geometry.border_box.origin.x, 28.0);
    approx(laid.children[1].geometry.border_box.size.width, 72.0);
}

#[test]
fn spacer_fills_only_main_axis_in_stacks_and_both_axes_standalone() {
    let theme = light_theme();
    // HStack 320：固定 96 + 32 + 3 个 gap 24 = 152；两 Spacer 等分 168 → 各 84。
    let hstack: HStack<()> = HStack::new()
        .gap(tokens::SPACE_3)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_8))
        .child(fixed_box(tokens::SPACE_10, tokens::SPACE_5))
        .child(Spacer::new())
        .child(Spacer::new())
        .child(fixed_box(tokens::SPACE_7, tokens::SPACE_5));
    let element: Element<()> = hstack.into();
    let laid = layout_root(&element, &theme, Size::new(320.0, 100.0));
    approx(laid.geometry.border_box.size.height, 48.0);
    approx(laid.children[0].geometry.border_box.origin.x, 0.0);
    approx(laid.children[1].geometry.border_box.origin.x, 104.0);
    approx(laid.children[1].geometry.border_box.size.width, 84.0);
    approx(laid.children[1].geometry.border_box.size.height, 0.0);
    approx(laid.children[2].geometry.border_box.origin.x, 196.0);
    approx(laid.children[2].geometry.border_box.size.width, 84.0);
    approx(laid.children[3].geometry.border_box.origin.x, 288.0);
    approx(laid.children[3].geometry.border_box.size.width, 32.0);

    // VStack 高度 300：固定 16+16 + 3 个 gap 24 = 56；两 Spacer 等分 244 → 各 122。
    let vstack: VStack<()> = VStack::new()
        .gap(tokens::SPACE_3)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(fixed_box(tokens::SPACE_5, tokens::SPACE_5))
        .child(Spacer::new())
        .child(Spacer::new())
        .child(fixed_box(tokens::SPACE_5, tokens::SPACE_5));
    let element: Element<()> = vstack.into();
    let laid = layout_root(&element, &theme, Size::new(320.0, 300.0));
    approx(laid.geometry.border_box.size.width, 96.0);
    approx(laid.geometry.border_box.size.height, 300.0);
    approx(laid.children[1].geometry.border_box.origin.y, 24.0);
    approx(laid.children[1].geometry.border_box.size.height, 122.0);
    approx(laid.children[1].geometry.border_box.size.width, 0.0);
    approx(laid.children[2].geometry.border_box.origin.y, 154.0);
    approx(laid.children[2].geometry.border_box.size.height, 122.0);
    approx(laid.children[3].geometry.border_box.origin.y, 284.0);
    approx(laid.children[3].geometry.border_box.size.height, 16.0);

    // 根 Spacer：两轴 Fill，铺满视口。
    let spacer: Element<()> = Spacer::new().into();
    let laid = layout_root(&spacer, &theme, Size::new(200.0, 100.0));
    approx(laid.geometry.border_box.size.width, 200.0);
    approx(laid.geometry.border_box.size.height, 100.0);

    // Grid 单元里的 Spacer 只填列宽，行高按 0 贡献。
    let grid: Grid<()> = Grid::new()
        .columns([GridTrack::fraction(1)])
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::Hug)
        .child(Spacer::new());
    let element: Element<()> = grid.into();
    let laid = layout_root(&element, &theme, Size::new(100.0, 100.0));
    approx(laid.children[0].geometry.border_box.size.width, 100.0);
    approx(laid.children[0].geometry.border_box.size.height, 0.0);
}
