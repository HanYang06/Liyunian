//! Box 纯测量实现：外层约束求解、内容测量、固有宽度与测量入口。

use super::elevation_paint::effective_border_width;
use super::{
    Box, Constraints, FillWeight, IntrinsicSize, LaidOutBox, LayoutContext, MeasureResult,
    Overflow, Rect, Size, SizeRule, arrange_box, clamp_to, elevation, finite_len,
    sanitize_available, sanitize_overflow, sanitize_size,
};

/// 解析后的外层约束（border box 坐标，dp）。
#[derive(Clone, Copy, Debug)]
pub(super) struct OuterBounds {
    /// 有效最小宽度（父下界与自身下界取大）。
    pub(super) min_w: f64,
    /// 有效最大宽度（至少等于 `min_w`）。
    pub(super) max_w: f64,
    /// 夹取前的请求上界（`min(父上界, 自身上界)`），用于溢出量。
    pub(super) requested_max_w: f64,
    /// 有效最小高度。
    pub(super) min_h: f64,
    /// 有效最大高度（至少等于 `min_h`）。
    pub(super) max_h: f64,
    /// 夹取前的请求上界（高度）。
    pub(super) requested_max_h: f64,
    /// 自身最小宽度（不受父约束影响，供固有宽度）。
    pub(super) own_min_w: f64,
    /// 自身最大宽度（不受父约束影响，供固有宽度）。
    pub(super) own_max_w: f64,
    /// 父布局可提供的宽度。
    pub(super) avail_w: f64,
    /// 父布局可提供的高度。
    pub(super) avail_h: f64,
}

impl OuterBounds {
    /// 合并父约束与盒子自身的 min/max；最小优先：请求上界小于下界时上界抬到下界并留下溢出量。
    fn resolve(node: &Box, constraints: Constraints, ctx: &LayoutContext<'_>) -> Self {
        let own_min_w = node.min_width.resolved(ctx);
        let own_max_w = node
            .max_width
            .map_or(f64::INFINITY, |value| value.resolved(ctx));
        let own_min_h = node.min_height.resolved(ctx);
        let own_max_h = node
            .max_height
            .map_or(f64::INFINITY, |value| value.resolved(ctx));
        let parent_min_w = if constraints.min_width.is_finite() {
            constraints.min_width.max(0.0)
        } else {
            0.0
        };
        let parent_min_h = if constraints.min_height.is_finite() {
            constraints.min_height.max(0.0)
        } else {
            0.0
        };
        let parent_max_w = if constraints.max_width.is_nan() || constraints.max_width < 0.0 {
            0.0
        } else {
            constraints.max_width
        };
        let parent_max_h = if constraints.max_height.is_nan() || constraints.max_height < 0.0 {
            0.0
        } else {
            constraints.max_height
        };
        let min_w = parent_min_w.max(own_min_w);
        let min_h = parent_min_h.max(own_min_h);
        let requested_max_w = parent_max_w.min(own_max_w);
        let requested_max_h = parent_max_h.min(own_max_h);
        Self {
            min_w,
            max_w: requested_max_w.max(min_w),
            requested_max_w,
            min_h,
            max_h: requested_max_h.max(min_h),
            requested_max_h,
            own_min_w,
            own_max_w,
            avail_w: sanitize_available(constraints.available_width),
            avail_h: sanitize_available(constraints.available_height),
        }
    }
}

/// 内容区可用尺寸（扣掉两倍 inset）；外层可用或上界无界时按同样规则推导。
pub(super) fn hug_available(available: f64, max: f64, inset: f64) -> f64 {
    if available.is_infinite() && max.is_infinite() {
        f64::INFINITY
    } else {
        (available.min(max) - 2.0 * inset).max(0.0)
    }
}

/// 由外层边界推导内容区边界（扣掉两倍 border+padding）。
pub(super) fn content_bounds(outer: &OuterBounds, inset: f64) -> (f64, f64, f64, f64) {
    let min_w = (outer.min_w - 2.0 * inset).max(0.0);
    let max_w = if outer.max_w.is_finite() {
        (outer.max_w - 2.0 * inset).max(min_w)
    } else {
        f64::INFINITY
    };
    let min_h = (outer.min_h - 2.0 * inset).max(0.0);
    let max_h = if outer.max_h.is_finite() {
        (outer.max_h - 2.0 * inset).max(min_h)
    } else {
        f64::INFINITY
    };
    (min_w, max_w, min_h, max_h)
}

/// 构造内容区约束（边框盒边界扣除 inset 后的 min/max，加上给定的内容可用尺寸）。
pub(super) fn content_constraints(
    outer: &OuterBounds,
    inset: f64,
    available_width: f64,
    available_height: f64,
) -> Constraints {
    let (min_width, max_width, min_height, max_height) = content_bounds(outer, inset);
    Constraints {
        min_width,
        max_width,
        min_height,
        max_height,
        available_width: sanitize_available(available_width),
        available_height: sanitize_available(available_height),
    }
}

/// 流内子项与显式定位子项的自由约束：下界 0、上界无限、可提供尺寸固定为给定值。
///
/// 上界保持无限，让 Fixed 子项可以按 token 溢出父盒（由父盒报告可检测的溢出），
/// Hug 子项用 `available_*` 换行，Fill 子项用 `available_*` 填满。
pub(crate) fn free_child_constraints(available: Size) -> Constraints {
    Constraints {
        min_width: 0.0,
        max_width: f64::INFINITY,
        min_height: 0.0,
        max_height: f64::INFINITY,
        available_width: sanitize_available(available.width),
        available_height: sanitize_available(available.height),
    }
}

/// 根语境下未指定尺寸规则视作 Fill（保留“根铺满视口”的首段语义）；非根为 0。
pub(super) fn effective_rule(rule: Option<SizeRule>, root: bool) -> Option<SizeRule> {
    match rule {
        None if root => Some(SizeRule::Fill(FillWeight::ONE)),
        other => other,
    }
}

/// 内容区测量结果（内容区坐标，不含本盒 border/padding）。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ContentMeasurement {
    /// 内容占据的尺寸（Hug 用）。
    pub(super) extent: Size,
    /// 相对内容区顶边的基线；`None` 表示没有内容基线。
    pub(super) baseline: Option<f64>,
    /// 内容固有宽度。
    pub(super) intrinsic: IntrinsicSize,
    /// 内容级溢出与诊断。
    pub(super) overflow: Overflow,
}

/// 测量一个盒子的内容区：叶内容回调、流内子项与子项排列钩子。
///
/// 出流子项（`.offset` / `.out_of_flow`）不在这里测量，也不计入内容区尺寸、固有宽度、基线与溢出。
pub(super) fn measure_content(
    node: &Box,
    content: Constraints,
    ctx: &LayoutContext<'_>,
) -> ContentMeasurement {
    if let Some(layout) = &node.layout {
        let child = layout.measure(&node.children, content, ctx);
        let intrinsic_min = finite_len(child.intrinsic.min_width);
        let intrinsic_max = finite_len(child.intrinsic.max_width).max(intrinsic_min);
        return ContentMeasurement {
            extent: sanitize_size(child.size),
            baseline: child
                .baseline
                .filter(|value| value.is_finite())
                .map(|value| value.max(0.0)),
            intrinsic: IntrinsicSize {
                min_width: intrinsic_min,
                max_width: intrinsic_max,
            },
            overflow: sanitize_overflow(child.overflow),
        };
    }
    let mut extent = Size::default();
    let mut intrinsic_min = 0.0_f64;
    let mut intrinsic_max = 0.0_f64;
    let mut baseline: Option<f64> = None;
    let mut overflow = Overflow::default();
    if let Some(leaf) = &node.content {
        let measured = leaf.measure(content);
        let size = sanitize_size(measured.size);
        extent.width = extent.width.max(size.width);
        extent.height = extent.height.max(size.height);
        intrinsic_min = intrinsic_min.max(finite_len(measured.intrinsic.min_width));
        intrinsic_max = intrinsic_max.max(finite_len(measured.intrinsic.max_width));
        if measured.has_baseline && measured.baseline.is_finite() {
            baseline = Some(measured.baseline.max(0.0));
        }
        overflow = overflow.merge(sanitize_overflow(measured.overflow));
    }
    let child_constraints =
        free_child_constraints(Size::new(content.available_width, content.available_height));
    for child in node.children.iter().filter(|child| !child.is_out_of_flow()) {
        let measured = measure_box(child, child_constraints, ctx);
        let margins = child.margin.resolve(ctx);
        extent.width = extent
            .width
            .max(margins.left + measured.size.width + margins.right);
        extent.height = extent
            .height
            .max(margins.top + measured.size.height + margins.bottom);
        intrinsic_min =
            intrinsic_min.max(margins.left + measured.intrinsic.min_width + margins.right);
        intrinsic_max =
            intrinsic_max.max(margins.left + measured.intrinsic.max_width + margins.right);
        if baseline.is_none() && measured.has_baseline {
            baseline = Some(margins.top + measured.baseline);
        }
        overflow = overflow.merge(measured.overflow);
    }
    let intrinsic_max = intrinsic_max.max(intrinsic_min);
    ContentMeasurement {
        extent: sanitize_size(extent),
        baseline,
        intrinsic: IntrinsicSize {
            min_width: finite_len(intrinsic_min),
            max_width: finite_len(intrinsic_max),
        },
        overflow: sanitize_overflow(overflow),
    }
}

/// 盒子的固有宽度（border box，忽略父约束、遵守自身 min/max）。
pub(super) fn intrinsic_width(
    width_rule: Option<SizeRule>,
    outer: &OuterBounds,
    content: &ContentMeasurement,
    inset: f64,
    ctx: &LayoutContext<'_>,
) -> IntrinsicSize {
    let (min_width, max_width) = match width_rule {
        Some(SizeRule::Fixed(token)) => {
            let fixed = clamp_to(
                finite_len(ctx.length_dp(token)),
                outer.own_min_w,
                outer.own_max_w,
            );
            (fixed, fixed)
        }
        None => {
            let zero = clamp_to(0.0, outer.own_min_w, outer.own_max_w);
            (zero, zero)
        }
        Some(SizeRule::Hug | SizeRule::Fill(_)) => {
            let content_min = content.intrinsic.min_width + 2.0 * inset;
            let content_max = (content.intrinsic.max_width + 2.0 * inset).max(content_min);
            (
                clamp_to(content_min, outer.own_min_w, outer.own_max_w),
                clamp_to(content_max, outer.own_min_w, outer.own_max_w),
            )
        }
    };
    let min_width = finite_len(min_width);
    IntrinsicSize {
        min_width,
        max_width: finite_len(max_width).max(min_width),
    }
}

/// 测量 Hug 或无界 Fill 回退时的内容区：宽度轴用传入的 `content_width`（高度测量阶段）或外层 hug
/// 可用宽度（宽度测量阶段），高度轴用外层 hug 可用高度；返回内容测量结果供尺寸提议与溢出合并。
fn measure_hug_content(
    node: &Box,
    outer: &OuterBounds,
    inset: f64,
    content_width: Option<f64>,
    ctx: &LayoutContext<'_>,
) -> ContentMeasurement {
    let available_width =
        content_width.unwrap_or_else(|| hug_available(outer.avail_w, outer.max_w, inset));
    measure_content(
        node,
        content_constraints(
            outer,
            inset,
            available_width,
            hug_available(outer.avail_h, outer.max_h, inset),
        ),
        ctx,
    )
}

/// 盒子的纯测量实现；`root` 只影响“未指定宽高”的默认规则（根铺满视口）。
#[allow(clippy::too_many_lines)]
pub(super) fn measure_box_inner(
    node: &Box,
    constraints: Constraints,
    ctx: &LayoutContext<'_>,
    root: bool,
) -> MeasureResult {
    let resolved_elevation = node
        .elevation
        .map(|token| elevation::resolve(ctx.theme().snapshot(), token));
    let border_width = effective_border_width(node, resolved_elevation.as_ref(), ctx);
    let padding = finite_len(node.padding.map_or(0.0, |token| ctx.length_dp(token)));
    let inset = border_width + padding;
    let outer = OuterBounds::resolve(node, constraints, ctx);
    let mut overflow = Overflow::default();

    let width_rule = effective_rule(node.width, root);
    let width = match width_rule {
        None => clamp_to(0.0, outer.min_w, outer.max_w),
        Some(SizeRule::Fixed(token)) => {
            clamp_to(finite_len(ctx.length_dp(token)), outer.min_w, outer.max_w)
        }
        Some(SizeRule::Hug) => {
            let content = measure_hug_content(node, &outer, inset, None, ctx);
            overflow = overflow.merge(content.overflow);
            clamp_to(content.extent.width + 2.0 * inset, outer.min_w, outer.max_w)
        }
        Some(SizeRule::Fill(_)) => {
            if outer.avail_w.is_finite() {
                clamp_to(outer.avail_w, outer.min_w, outer.max_w)
            } else if outer.max_w.is_finite() {
                clamp_to(outer.max_w, outer.min_w, outer.max_w)
            } else {
                overflow.unbounded_fill = true;
                let content = measure_hug_content(node, &outer, inset, None, ctx);
                overflow = overflow.merge(content.overflow);
                clamp_to(content.extent.width + 2.0 * inset, outer.min_w, outer.max_w)
            }
        }
    };
    let width = finite_len(width);
    let content_width = (width - 2.0 * inset).max(0.0);

    let height_rule = effective_rule(node.height, root);
    let height = match height_rule {
        None => clamp_to(0.0, outer.min_h, outer.max_h),
        Some(SizeRule::Fixed(token)) => {
            clamp_to(finite_len(ctx.length_dp(token)), outer.min_h, outer.max_h)
        }
        Some(SizeRule::Hug) => {
            let content = measure_hug_content(node, &outer, inset, Some(content_width), ctx);
            overflow = overflow.merge(content.overflow);
            clamp_to(
                content.extent.height + 2.0 * inset,
                outer.min_h,
                outer.max_h,
            )
        }
        Some(SizeRule::Fill(_)) => {
            if outer.avail_h.is_finite() {
                clamp_to(outer.avail_h, outer.min_h, outer.max_h)
            } else if outer.max_h.is_finite() {
                clamp_to(outer.max_h, outer.min_h, outer.max_h)
            } else {
                overflow.unbounded_fill = true;
                let content = measure_hug_content(node, &outer, inset, Some(content_width), ctx);
                overflow = overflow.merge(content.overflow);
                clamp_to(
                    content.extent.height + 2.0 * inset,
                    outer.min_h,
                    outer.max_h,
                )
            }
        }
    };
    let height = finite_len(height);
    let content_height = (height - 2.0 * inset).max(0.0);

    let content = measure_content(
        node,
        content_constraints(&outer, inset, content_width, content_height),
        ctx,
    );
    overflow = overflow.merge(content.overflow);

    let baseline = match content.baseline {
        Some(value) => inset + value,
        None => height,
    };
    let intrinsic = intrinsic_width(width_rule, &outer, &content, inset, ctx);

    let limit_w = outer.avail_w.min(outer.requested_max_w);
    let limit_h = outer.avail_h.min(outer.requested_max_h);
    let own_overflow_w = if limit_w.is_finite() {
        (width - limit_w).max(0.0)
    } else {
        0.0
    };
    let own_overflow_h = if limit_h.is_finite() {
        (height - limit_h).max(0.0)
    } else {
        0.0
    };
    let extent_overflow_w = (content.extent.width - content_width).max(0.0);
    let extent_overflow_h = (content.extent.height - content_height).max(0.0);
    overflow.width = overflow.width.max(own_overflow_w).max(extent_overflow_w);
    overflow.height = overflow.height.max(own_overflow_h).max(extent_overflow_h);

    MeasureResult {
        size: Size::new(width, height),
        baseline,
        has_baseline: content.baseline.is_some(),
        intrinsic,
        overflow: sanitize_overflow(overflow),
    }
}

/// 纯测量一个盒子（crate 内入口，供子项排列钩子与布局原语复用）。
pub(crate) fn measure_box(
    node: &Box,
    constraints: Constraints,
    ctx: &LayoutContext<'_>,
) -> MeasureResult {
    measure_box_inner(node, constraints, ctx, false)
}

/// 对场景求几何（dp）：根从 `(0, 0)` 起，未指定宽高时铺满视口有效 dp。
pub(crate) fn layout(root: &Box, ctx: &LayoutContext<'_>) -> LaidOutBox {
    let viewport = ctx.viewport_dp();
    let viewport_width = finite_len(viewport.width);
    let viewport_height = finite_len(viewport.height);
    let constraints = Constraints {
        min_width: 0.0,
        max_width: viewport_width,
        min_height: 0.0,
        max_height: viewport_height,
        available_width: viewport_width,
        available_height: viewport_height,
    };
    let measured = measure_box_inner(root, constraints, ctx, true);
    let border_box = Rect::new(0.0, 0.0, measured.size.width, measured.size.height);
    arrange_box(root, border_box, &measured, None, ctx)
}
