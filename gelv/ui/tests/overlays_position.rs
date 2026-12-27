#![allow(clippy::doc_markdown, clippy::float_cmp, clippy::too_many_lines)]
//! 浮层定位数学测试（纯 CPU）：四边/三对齐、翻转、交叉轴平移、面积最大兜底、限高限宽、视口边缘、
//! 小视口/空安全区、非有限与负值净化、分数 dp 与 DPI 无关性、主题 token 解析。

use gelv_theme::ThemeProfile;
use gelv_ui::geometry::{Point, Rect, Size};
use gelv_ui::overlays::{
    LayerValues, OverlayAlign, OverlayInsets, OverlayLayer, OverlayPlacement, OverlaySide,
    PositionRequest, PositionResult, place_overlay,
};
use gelv_ui::testing;

/// 800x600 视口、四周 16dp 安全边距、4dp 锚点间距的常用请求（无主题常量，直接给 dp）。
fn request(anchor: Rect, overlay: Size, placement: OverlayPlacement) -> PositionRequest {
    PositionRequest::new(anchor, overlay, Size::new(800.0, 600.0))
        .insets(OverlayInsets::all(16.0))
        .gap(4.0)
        .placement(placement)
}

/// 按给定比例缩放几何（验证 DP 无关/线性缩放）。
fn scaled_rect(rect: Rect, factor: f64) -> Rect {
    Rect::new(
        rect.origin.x * factor,
        rect.origin.y * factor,
        rect.size.width * factor,
        rect.size.height * factor,
    )
}

#[test]
fn bottom_start_prefers_below_anchor_with_gap() {
    let result = request(
        Rect::new(100.0, 100.0, 80.0, 32.0),
        Size::new(200.0, 100.0),
        OverlayPlacement::new(OverlaySide::Bottom, OverlayAlign::Start),
    )
    .place();
    assert_eq!(result.rect, Rect::new(100.0, 136.0, 200.0, 100.0));
    assert_eq!(result.side, OverlaySide::Bottom);
    assert_eq!(result.align, OverlayAlign::Start);
    assert!(!result.flipped);
    assert!(!result.shifted);
    assert_eq!(result.max_size, Size::new(768.0, 568.0));
    assert_eq!(result.visible_area, 20000.0);
}

#[test]
fn top_center_aligns_on_anchor_center() {
    let result = request(
        Rect::new(300.0, 400.0, 100.0, 30.0),
        Size::new(160.0, 80.0),
        OverlayPlacement::new(OverlaySide::Top, OverlayAlign::Center),
    )
    .place();
    // y = 400 - 4 - 80；x = 300 + (100 - 160) / 2。
    assert_eq!(result.rect, Rect::new(270.0, 316.0, 160.0, 80.0));
    assert_eq!(result.side, OverlaySide::Top);
    assert_eq!(result.align, OverlayAlign::Center);
    assert!(!result.flipped);
    assert!(!result.shifted);
}

#[test]
fn left_end_and_right_start_use_vertical_cross_axis() {
    let anchor = Rect::new(400.0, 300.0, 60.0, 40.0);
    let overlay = Size::new(120.0, 50.0);

    let left = request(
        anchor,
        overlay,
        OverlayPlacement::new(OverlaySide::Left, OverlayAlign::End),
    )
    .place();
    assert_eq!(left.rect, Rect::new(276.0, 290.0, 120.0, 50.0));
    assert_eq!(left.side, OverlaySide::Left);
    assert_eq!(left.align, OverlayAlign::End);
    assert!(!left.flipped && !left.shifted);

    let right = request(
        anchor,
        overlay,
        OverlayPlacement::new(OverlaySide::Right, OverlayAlign::Start),
    )
    .place();
    assert_eq!(right.rect, Rect::new(464.0, 300.0, 120.0, 50.0));
    assert_eq!(right.side, OverlaySide::Right);
    assert_eq!(right.align, OverlayAlign::Start);
    assert!(!right.flipped && !right.shifted);

    // 三对齐：Center 时 y = 300 + (40 - 50) / 2 = 295。
    let centered = request(
        anchor,
        overlay,
        OverlayPlacement::new(OverlaySide::Right, OverlayAlign::Center),
    )
    .place();
    assert_eq!(centered.rect, Rect::new(464.0, 295.0, 120.0, 50.0));
}

#[test]
fn flips_to_opposite_side_when_primary_does_not_fit() {
    let result = PositionRequest::new(
        Rect::new(100.0, 520.0, 80.0, 32.0),
        Size::new(200.0, 100.0),
        Size::new(800.0, 600.0),
    )
    .placement(OverlayPlacement::new(
        OverlaySide::Bottom,
        OverlayAlign::Start,
    ))
    .place();
    // Bottom 时 y = 552、下边 652 超出 600；Top 时 y = 520 - 100 = 420 完整可见。
    assert_eq!(result.rect, Rect::new(100.0, 420.0, 200.0, 100.0));
    assert_eq!(result.side, OverlaySide::Top);
    assert!(result.flipped);
    assert!(!result.shifted);
    assert_eq!(result.visible_area, 20000.0);
    assert_eq!(result.max_size, Size::new(800.0, 600.0));
}

#[test]
fn shifts_along_horizontal_cross_axis_when_anchor_is_near_right_edge() {
    let result = request(
        Rect::new(700.0, 100.0, 80.0, 32.0),
        Size::new(200.0, 100.0),
        OverlayPlacement::new(OverlaySide::Bottom, OverlayAlign::Start),
    )
    .place();
    // 首选/对侧都在 x=700（右边 900 超出安全区 784）；平移后 x 夹到 784 - 200 = 584。
    assert_eq!(result.rect, Rect::new(584.0, 136.0, 200.0, 100.0));
    assert_eq!(result.side, OverlaySide::Bottom);
    assert_eq!(result.align, OverlayAlign::Start);
    assert!(!result.flipped);
    assert!(result.shifted);
    assert_eq!(result.visible_area, 20000.0);
}

#[test]
fn shifts_along_vertical_cross_axis_for_left_right_sides() {
    let result = request(
        Rect::new(400.0, 560.0, 60.0, 32.0),
        Size::new(120.0, 100.0),
        OverlayPlacement::new(OverlaySide::Right, OverlayAlign::Center),
    )
    .place();
    // Center 对齐的 y = 560 + (32 - 100) / 2 = 526，下边 626 超出安全区 584；平移后 y = 584 - 100 = 484。
    assert_eq!(result.rect, Rect::new(464.0, 484.0, 120.0, 100.0));
    assert_eq!(result.side, OverlaySide::Right);
    assert_eq!(result.align, OverlayAlign::Center);
    assert!(!result.flipped);
    assert!(result.shifted);
}

#[test]
fn falls_back_to_largest_visible_area_when_no_candidate_fits() {
    let result = PositionRequest::new(
        Rect::new(100.0, 60.0, 40.0, 10.0),
        Size::new(100.0, 90.0),
        Size::new(300.0, 160.0),
    )
    .gap(4.0)
    .placement(OverlayPlacement::new(
        OverlaySide::Bottom,
        OverlayAlign::Start,
    ))
    .place();
    // Bottom: y=74、下边 164 超出 160 → 可见高 86、面积 8600；Top: y=-34 → 可见高 56、面积 5600。
    assert_eq!(result.side, OverlaySide::Bottom);
    assert!(!result.flipped);
    assert!(!result.shifted);
    assert_eq!(result.rect, Rect::new(100.0, 74.0, 100.0, 86.0));
    assert_eq!(result.visible_area, 8600.0);
    assert_eq!(result.max_size, Size::new(300.0, 160.0));
}

#[test]
fn equal_visible_area_keeps_the_earlier_candidate() {
    let result = PositionRequest::new(
        Rect::new(50.0, 95.0, 100.0, 10.0),
        Size::new(100.0, 100.0),
        Size::new(200.0, 200.0),
    )
    .placement(OverlayPlacement::new(
        OverlaySide::Bottom,
        OverlayAlign::Start,
    ))
    .place();
    // Bottom 可见 y 105..200（高 95）；Top 可见 y 0..95（高 95）；面积相同取先者（Bottom）。
    assert_eq!(result.side, OverlaySide::Bottom);
    assert!(!result.flipped);
    assert_eq!(result.rect, Rect::new(50.0, 105.0, 100.0, 95.0));
    assert_eq!(result.visible_area, 9500.0);
}

#[test]
fn oversized_overlay_is_capped_to_safe_area_and_reports_max_size() {
    let result = request(
        Rect::new(100.0, 100.0, 60.0, 20.0),
        Size::new(1000.0, 900.0),
        OverlayPlacement::new(OverlaySide::Bottom, OverlayAlign::Start),
    )
    .place();
    let safe = Rect::new(16.0, 16.0, 768.0, 568.0);
    assert_eq!(result.max_size, safe.size);
    assert!(result.rect.origin.x >= safe.origin.x);
    assert!(result.rect.origin.y >= safe.origin.y);
    assert!(result.rect.right() <= safe.right());
    assert!(result.rect.bottom() <= safe.bottom());
    assert!(result.rect.size.width <= result.max_size.width);
    assert!(result.rect.size.height <= result.max_size.height);
    // 平移到安全区左边后与安全区求交：安全区 (16,16,768,568)、下边 584，y 124..584 → 宽 768、高 460。
    assert_eq!(result.rect, Rect::new(16.0, 124.0, 768.0, 460.0));
    assert_eq!(result.side, OverlaySide::Bottom);
    assert!(result.shifted);
    assert_eq!(result.visible_area, 768.0 * 460.0);
    // 运行时把自然尺寸限制到 max_size 后，限高部分交给内容内部滚动（不挤压变形）。
}

#[test]
fn anchor_outside_viewport_is_clipped_and_never_escapes_safe_area() {
    // 锚点在视口左上之外：平移变体与安全区有 8dp 可见高（80 x 8 = 640），优于其余候选（0）。
    let clipped = request(
        Rect::new(-500.0, -40.0, 100.0, 20.0),
        Size::new(80.0, 40.0),
        OverlayPlacement::new(OverlaySide::Bottom, OverlayAlign::Start),
    )
    .place();
    assert_eq!(clipped.side, OverlaySide::Bottom);
    assert!(!clipped.flipped);
    assert!(clipped.shifted);
    assert_eq!(clipped.rect, Rect::new(16.0, 16.0, 80.0, 8.0));
    assert_eq!(clipped.visible_area, 640.0);
    assert_eq!(clipped.max_size, Size::new(768.0, 568.0));

    // 锚点在视口右下之外：四个候选都完全不可见 → 取先者并给出安全区原点的零尺寸矩形。
    let invisible = request(
        Rect::new(900.0, 700.0, 50.0, 20.0),
        Size::new(80.0, 40.0),
        OverlayPlacement::new(OverlaySide::Bottom, OverlayAlign::Start),
    )
    .place();
    assert_eq!(invisible.side, OverlaySide::Bottom);
    assert!(!invisible.flipped && !invisible.shifted);
    assert_eq!(invisible.visible_area, 0.0);
    assert_eq!(invisible.rect, Rect::new(16.0, 16.0, 0.0, 0.0));

    // 锚点在视口上方但水平在视口内：Top 首选放不下，Bottom 完整可见（不翻转）。
    let above = PositionRequest::new(
        Rect::new(300.0, -20.0, 80.0, 10.0),
        Size::new(100.0, 40.0),
        Size::new(800.0, 600.0),
    )
    .placement(OverlayPlacement::new(OverlaySide::Top, OverlayAlign::Start))
    .place();
    assert_eq!(above.side, OverlaySide::Bottom);
    assert!(above.flipped);
    assert!(!above.shifted);
    // Bottom 候选 y=-10、与安全区求交后可见 y 0..30（高 30、面积 3000），优于 Top 的 0。
    assert_eq!(above.rect, Rect::new(300.0, 0.0, 100.0, 30.0));
    assert_eq!(above.visible_area, 3000.0);
}

#[test]
fn non_finite_and_negative_inputs_are_sanitized() {
    // 浮层宽 NaN、高 -50 → 0x0；insets 负数/NaN/无穷 → 0（left=16 保留）；gap NaN → 0。
    let result = PositionRequest::new(
        Rect::new(100.0, 100.0, 80.0, 32.0),
        Size::new(f64::NAN, -50.0),
        Size::new(800.0, 600.0),
    )
    .insets(OverlayInsets::new(-10.0, f64::INFINITY, f64::NAN, 16.0))
    .gap(f64::NAN)
    .placement(OverlayPlacement::new(
        OverlaySide::Bottom,
        OverlayAlign::Start,
    ))
    .place();
    assert_eq!(result.rect, Rect::new(100.0, 132.0, 0.0, 0.0));
    assert_eq!(result.max_size, Size::new(784.0, 600.0));
    assert_eq!(result.visible_area, 0.0);

    // 视口非有限/负 → 0；安全区退化为 0x0。
    let degenerate = PositionRequest::new(
        Rect::new(10.0, 10.0, 20.0, 20.0),
        Size::new(30.0, 30.0),
        Size::new(f64::NAN, -10.0),
    )
    .placement(OverlayPlacement::new(
        OverlaySide::Bottom,
        OverlayAlign::Start,
    ))
    .place();
    assert_eq!(degenerate.max_size, Size::new(0.0, 0.0));
    assert_eq!(degenerate.rect, Rect::new(0.0, 0.0, 0.0, 0.0));
    assert_eq!(degenerate.visible_area, 0.0);

    // 锚点坐标非有限按 0 → 锚点在原点 0x20；负 gap 按 0。
    let anchor_nan = PositionRequest::new(
        Rect::new(f64::NAN, f64::INFINITY, 20.0, 20.0),
        Size::new(30.0, 10.0),
        Size::new(200.0, 200.0),
    )
    .gap(-50.0)
    .placement(OverlayPlacement::new(
        OverlaySide::Bottom,
        OverlayAlign::Start,
    ))
    .place();
    assert_eq!(anchor_nan.rect, Rect::new(0.0, 20.0, 30.0, 10.0));
    assert_eq!(anchor_nan.max_size, Size::new(200.0, 200.0));

    // 全零安全区（负数/非有限直接归零）不影响有限输入的定位。
    let zero_insets = PositionRequest::new(
        Rect::new(100.0, 100.0, 80.0, 32.0),
        Size::new(50.0, 40.0),
        Size::new(800.0, 600.0),
    )
    .insets(OverlayInsets::new(-5.0, f64::NAN, -1.0, f64::NEG_INFINITY))
    .gap(-3.0)
    .placement(OverlayPlacement::new(
        OverlaySide::Bottom,
        OverlayAlign::Start,
    ))
    .place();
    assert_eq!(zero_insets.rect, Rect::new(100.0, 132.0, 50.0, 40.0));
    assert_eq!(zero_insets.max_size, Size::new(800.0, 600.0));
}

#[test]
fn empty_safe_area_when_insets_exceed_viewport_is_still_deterministic() {
    let result = PositionRequest::new(
        Rect::new(10.0, 10.0, 20.0, 20.0),
        Size::new(30.0, 30.0),
        Size::new(100.0, 80.0),
    )
    .insets(OverlayInsets::all(60.0))
    .placement(OverlayPlacement::new(
        OverlaySide::Bottom,
        OverlayAlign::Start,
    ))
    .place();
    // 安全区退化为 (60, 60, 0, 0)：取先者并在安全区原点给出零尺寸矩形。
    assert_eq!(result.max_size, Size::new(0.0, 0.0));
    assert_eq!(result.rect, Rect::new(60.0, 60.0, 0.0, 0.0));
    assert_eq!(result.side, OverlaySide::Bottom);
    assert_eq!(result.visible_area, 0.0);
    // 恰好在安全区内的零尺寸浮层仍"放得下"。
    let zero = PositionRequest::new(
        Rect::new(60.0, 60.0, 0.0, 0.0),
        Size::new(0.0, 0.0),
        Size::new(100.0, 80.0),
    )
    .insets(OverlayInsets::all(60.0))
    .place();
    assert_eq!(zero.rect, Rect::new(60.0, 60.0, 0.0, 0.0));
    assert_eq!(zero.visible_area, 0.0);
}

#[test]
fn fractional_dp_and_scaling_are_linear_and_deterministic() {
    let build = |factor: f64| {
        PositionRequest::new(
            scaled_rect(Rect::new(120.5, 80.25, 64.5, 31.5), factor),
            Size::new(180.5 * factor, 96.25 * factor),
            Size::new(800.0 * factor, 600.0 * factor),
        )
        .insets(OverlayInsets::all(16.0 * factor))
        .gap(4.0 * factor)
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::Start,
        ))
        .place()
    };
    let base: PositionResult = build(1.0);
    assert_eq!(base.rect, Rect::new(120.5, 115.75, 180.5, 96.25));
    assert_eq!(base.side, OverlaySide::Bottom);
    assert!(!base.flipped && !base.shifted);
    assert_eq!(base.visible_area, 180.5 * 96.25);
    assert_eq!(base.max_size, Size::new(768.0, 568.0));

    // 等比缩放（模拟 DPI/视口变化）结果线性缩放：DPI/缩放在 dp 模型之外，不影响算法决策。
    let doubled = build(2.0);
    assert_eq!(doubled.rect, scaled_rect(base.rect, 2.0));
    assert_eq!(doubled.max_size, Size::new(1536.0, 1136.0));
    assert_eq!(doubled.visible_area, base.visible_area * 4.0);
    assert_eq!(doubled.side, base.side);
    assert_eq!(doubled.flipped, base.flipped);
    assert_eq!(doubled.shifted, base.shifted);

    // 直接调用自由函数与 PositionRequest::place 等价。
    let raw = PositionRequest::new(
        Rect::new(120.5, 80.25, 64.5, 31.5),
        Size::new(180.5, 96.25),
        Size::new(800.0, 600.0),
    )
    .insets(OverlayInsets::all(16.0))
    .gap(4.0)
    .placement(OverlayPlacement::new(
        OverlaySide::Bottom,
        OverlayAlign::Start,
    ));
    let direct = place_overlay(&raw);
    assert_eq!(direct, base);
    assert_eq!(raw.place(), base);
}

#[test]
fn theme_tokens_supply_safe_margin_gap_and_layers() {
    let theme = testing::repository_theme(ThemeProfile::Light).expect("真实主题可准备");
    let insets = OverlayInsets::from_theme(&theme);
    assert_eq!(insets, OverlayInsets::all(16.0)); // space.5 = 16dp
    let request = PositionRequest::new(
        Rect::new(100.0, 100.0, 80.0, 32.0),
        Size::new(200.0, 100.0),
        Size::new(800.0, 600.0),
    )
    .with_theme(&theme);
    assert_eq!(request.insets, OverlayInsets::all(16.0));
    assert_eq!(request.gap, 4.0); // space.2 = 4dp
    let result = request.place();
    assert_eq!(result.rect, Rect::new(100.0, 136.0, 200.0, 100.0));
    assert_eq!(result.side, OverlaySide::Bottom);

    let layers = LayerValues::from_theme(&theme);
    assert_eq!(layers, LayerValues::DEFAULT);
    assert_eq!(layers.base(), 0.0);
    assert_eq!(layers.popover(), 100.0);
    assert_eq!(layers.modal(), 200.0);
    assert_eq!(layers.toast(), 300.0);
    assert_eq!(layers.value(OverlayLayer::Toast), 300.0);
    assert_eq!(LayerValues::default(), LayerValues::DEFAULT);
    // 非有限/负值净化回落到缺省层值；显式值保留。
    let custom = LayerValues::new(f64::NAN, -5.0, 250.0, f64::INFINITY);
    assert_eq!(custom.base(), 0.0);
    assert_eq!(custom.popover(), 100.0);
    assert_eq!(custom.modal(), 250.0);
    assert_eq!(custom.toast(), 300.0);
}

#[test]
fn closed_sets_and_defaults_are_stable() {
    assert_eq!(OverlaySide::ALL.len(), 4);
    assert_eq!(OverlayAlign::ALL.len(), 3);
    assert_eq!(OverlayLayer::ALL.len(), 4);
    assert_eq!(
        OverlayPlacement::default(),
        OverlayPlacement::new(OverlaySide::Bottom, OverlayAlign::Start)
    );
    assert_eq!(OverlayPlacement::default().to_string(), "bottom/start");
    assert_eq!(
        OverlayPlacement::new(OverlaySide::Top, OverlayAlign::End).to_string(),
        "top/end"
    );
    assert_eq!(OverlaySide::Top.as_str(), "top");
    assert_eq!(OverlaySide::Bottom.opposite(), OverlaySide::Top);
    assert_eq!(OverlayAlign::Center.as_str(), "center");
    assert_eq!(OverlayLayer::Popover.as_str(), "popover");
    assert_eq!(
        OverlayInsets::new(1.0, f64::NAN, -1.0, 2.0).sanitized(),
        OverlayInsets::new(1.0, 0.0, 0.0, 2.0)
    );
    assert_eq!(
        OverlayInsets::all(8.0),
        OverlayInsets::new(8.0, 8.0, 8.0, 8.0)
    );
    // Point/Size 只是几何值；此处确认请求字段可公开构造（供运行时直接写入）。
    let request = PositionRequest {
        anchor: Rect::new(0.0, 0.0, 10.0, 10.0),
        overlay: Size::new(20.0, 20.0),
        viewport: Size::new(100.0, 100.0),
        insets: OverlayInsets::all(0.0),
        gap: 0.0,
        placement: OverlayPlacement::new(OverlaySide::Right, OverlayAlign::Start),
    };
    let result = request.place();
    assert_eq!(result.rect.origin, Point::new(10.0, 0.0));
    assert_eq!(result.side, OverlaySide::Right);
}
