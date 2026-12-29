//! Box 排布实现：子项定位、显式定位排布与最终 border box 排布。

use super::elevation_paint::effective_border_width;
use super::hit_test::{combine_clips, hit_rect_for};
use super::{
    Box, BoxGeometry, BoxPaint, LaidOutBox, LayoutContext, MeasureResult, Point, Rect, Size,
    elevation, finite_len, free_child_constraints, measure_box,
};

/// 子项在父盒里的定位基准、可用尺寸与偏移：
/// - `.out_of_flow` 相对 padding box 原点，Fill 填 padding box；
/// - `.offset` 相对 content box 原点，Fill 填 content box（首段语义）；
/// - 流内子项相对 content box 原点，偏移 0。
pub(super) fn child_placement(
    child: &Box,
    content_box: Rect,
    padding_box: Rect,
    ctx: &LayoutContext<'_>,
) -> (Point, Size, (f64, f64)) {
    if let Some((x, y)) = child.out_of_flow {
        (
            padding_box.origin,
            padding_box.size,
            (finite_len(ctx.length_dp(x)), finite_len(ctx.length_dp(y))),
        )
    } else if let Some((x, y)) = child.offset {
        (
            content_box.origin,
            content_box.size,
            (finite_len(ctx.length_dp(x)), finite_len(ctx.length_dp(y))),
        )
    } else {
        (content_box.origin, content_box.size, (0.0, 0.0))
    }
}

/// 把单个子项按显式定位（出流或流内默认位置）测量并排布；供子项排列钩子复用出流子项定位。
pub(crate) fn arrange_positioned_child(
    child: &Box,
    content_box: Rect,
    padding_box: Rect,
    inherited_clip: Option<Rect>,
    ctx: &LayoutContext<'_>,
) -> LaidOutBox {
    let margins = child.margin.resolve(ctx);
    let (anchor, available, (offset_x, offset_y)) =
        child_placement(child, content_box, padding_box, ctx);
    let measured = measure_box(child, free_child_constraints(available), ctx);
    let border_box = Rect::new(
        anchor.x + offset_x + margins.left,
        anchor.y + offset_y + margins.top,
        measured.size.width,
        measured.size.height,
    );
    arrange_box(child, border_box, &measured, inherited_clip, ctx)
}

/// 默认显式定位模式的子项排布：每个子项独立测量、按 `.out_of_flow` / `.offset` / content 原点定位。
pub(super) fn arrange_explicit_children(
    node: &Box,
    content_box: Rect,
    padding_box: Rect,
    inherited_clip: Option<Rect>,
    ctx: &LayoutContext<'_>,
) -> Vec<LaidOutBox> {
    node.children
        .iter()
        .map(|child| arrange_positioned_child(child, content_box, padding_box, inherited_clip, ctx))
        .collect()
}

/// 按给定最终 border box 排布一个盒子及其子树；子项排列钩子存在时交给钩子，否则用显式定位。
pub(crate) fn arrange_box(
    node: &Box,
    border_box: Rect,
    measured: &MeasureResult,
    inherited_clip: Option<Rect>,
    ctx: &LayoutContext<'_>,
) -> LaidOutBox {
    let width = finite_len(border_box.size.width);
    let height = finite_len(border_box.size.height);
    let origin_x = if border_box.origin.x.is_finite() {
        border_box.origin.x
    } else {
        0.0
    };
    let origin_y = if border_box.origin.y.is_finite() {
        border_box.origin.y
    } else {
        0.0
    };
    let border_box = Rect::new(origin_x, origin_y, width, height);
    let resolved_elevation = node
        .elevation
        .map(|token| elevation::resolve(ctx.theme().snapshot(), token));
    let border_width = effective_border_width(node, resolved_elevation.as_ref(), ctx);
    let padding = finite_len(node.padding.map_or(0.0, |token| ctx.length_dp(token)));
    let padding_box = border_box.inset(border_width);
    let content_box = padding_box.inset(padding);
    let clip_rect = node.clip.then_some(padding_box);
    let effective_clip = combine_clips(inherited_clip, clip_rect);
    let hit_rect = hit_rect_for(border_box, inherited_clip);
    let raw_radius = finite_len(node.radius.map_or(0.0, |token| ctx.length_dp(token)));
    let radius = raw_radius.clamp(0.0, width.min(height) / 2.0);
    let (background, border_color) = if resolved_elevation.is_some() {
        (None, None)
    } else {
        (node.background, node.border_color)
    };
    let paint = BoxPaint {
        background,
        border_color,
        border_width,
        padding,
        radius,
        elevation: resolved_elevation,
        activity: node.activity,
    };
    let children = if let Some(child_layout) = &node.layout {
        child_layout.arrange(&node.children, content_box, effective_clip, ctx)
    } else {
        arrange_explicit_children(node, content_box, padding_box, effective_clip, ctx)
    };
    LaidOutBox {
        geometry: BoxGeometry {
            border_box,
            padding_box,
            content_box,
            clip_rect,
            effective_clip,
            hit_rect,
            baseline: border_box.origin.y + measured.baseline,
            has_baseline: measured.has_baseline,
            overflow: measured.overflow,
        },
        children,
        paint,
    }
}
