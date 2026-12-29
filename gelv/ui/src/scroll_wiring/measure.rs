//! 滚动区域测量协议：内容约束、`ScrollMeasure`、`ScrollArea` 测量与 `Box` 内容排布辅助。

use crate::box_model::{
    Box as LayoutBox, Constraints, IntrinsicSize, LaidOutBox, MeasureResult, Overflow, arrange_box,
    measure_box,
};
use crate::contract::LayoutContext;
use crate::element::Element;
use crate::geometry::{Rect, Size};
use crate::scroll::{ScrollAxis, ScrollNode};
use crate::theme::Theme;

use super::geometry::{finite_nonneg, sanitize_size};

/// 内容测量约束（crate 内协议）：滚动轴的内容可用空间为无界（`f64::INFINITY`，max/available 都无界、
/// min 为 0）；非滚动轴固定为视口尺寸（min = max = available = 视口），从而换行/非滚动轴铺满视口。
/// 例：`Vertical` → 宽=视口宽、高无界；`Horizontal` → 高=视口高、宽无界；`Both` → 两轴无界。
/// 内容若在无界轴上请求 `Fill`，其测量应按 Box 协议报告 `Overflow.unbounded_fill`（被合并进
/// [`ScrollMeasure::overflow`]），不静默猜尺寸。
#[must_use]
pub(crate) fn content_constraints(axis: ScrollAxis, viewport: Size) -> Constraints {
    let width = finite_nonneg(viewport.width);
    let height = finite_nonneg(viewport.height);
    let (min_width, max_width, available_width) = if axis.scrolls_horizontal() {
        (0.0, f64::INFINITY, f64::INFINITY)
    } else {
        (width, width, width)
    };
    let (min_height, max_height, available_height) = if axis.scrolls_vertical() {
        (0.0, f64::INFINITY, f64::INFINITY)
    } else {
        (height, height, height)
    };
    Constraints {
        min_width,
        max_width,
        min_height,
        max_height,
        available_width,
        available_height,
    }
}

/// 滚动视口一次布局测量的结果（crate 内）：视口尺寸、内容尺寸与合并后的布局诊断。
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)] // 测量协议结果：当前由单元测试覆盖，运行时由 ScrollViewportLayout 直接测量。
pub(crate) struct ScrollMeasure {
    /// 视口盒尺寸（border box，dp；`ScrollArea` 无 border/padding，等于内容可见区域尺寸）。
    pub(crate) viewport: Size,
    /// 内容尺寸（dp）：滚动轴取内容自然尺寸，非滚动轴等于视口尺寸。
    pub(crate) content: Size,
    /// 布局诊断：视口盒的 `Overflow`（`Fill` 在无界父轴时 `unbounded_fill = true`）与内容测量
    /// 报告的 `Overflow`（含内容在无界滚动轴上请求 `Fill` 的 `unbounded_fill`）合并：各方向取最大、
    /// `unbounded_fill` 取或。
    pub(crate) overflow: Overflow,
}

/// 测量 `ScrollArea`（crate 内运行协议）：视口盒按 `width`/`height` 规则求值（与 Box 核心同一套规则：
/// `Fixed` 取 token、`Fill` 取有限 available/max，否则 `unbounded_fill` 诊断 + 按零内容 Hug 回退为 0、
/// `Hug` 为 0 受父下限夹取）；内容沿滚动轴以 [`content_constraints`] 测量；把视口/内容尺寸与轴**经
/// 唯一路径**写回共享 `ScrollState`（`set_axis` + `set_metrics`，偏移由模型夹取/收敛）。
///
/// `measure_content` 由运行时提供：测量任意 `Element<M>` 在给定约束下的尺寸/溢出（`Box` 与嵌套
/// `ScrollArea` 可用 [`measure_scroll_content`]）。返回视口/内容尺寸与合并诊断。
#[must_use]
#[allow(dead_code)] // 测量协议入口：当前由单元测试覆盖，运行时布局走 ScrollViewportLayout。
pub(crate) fn measure_scroll_area<M: Clone + 'static>(
    node: &ScrollNode<M>,
    theme: &Theme,
    constraints: Constraints,
    measure_content: &mut dyn FnMut(&Element<M>, Constraints) -> MeasureResult,
) -> ScrollMeasure {
    // 视口盒：借用 Box 核心的宽高规则/无界 Fill 诊断（无子项、无内容；只取其 border box 尺寸与 overflow）。
    let viewport_box = LayoutBox::new()
        .width(node.width())
        .height(node.height())
        .clip(true);
    let viewport_measured = viewport_box.measure(theme, constraints);
    let viewport = sanitize_size(viewport_measured.size);
    let mut overflow = viewport_measured.overflow;
    let axis = node.axis();
    let content = match node.content() {
        Some(child) => {
            let measured = measure_content(child, content_constraints(axis, viewport));
            let size = sanitize_size(measured.size);
            overflow.width = overflow.width.max(finite_nonneg(measured.overflow.width));
            overflow.height = overflow.height.max(finite_nonneg(measured.overflow.height));
            overflow.unbounded_fill |= measured.overflow.unbounded_fill;
            Size::new(
                if axis.scrolls_horizontal() {
                    size.width
                } else {
                    viewport.width
                },
                if axis.scrolls_vertical() {
                    size.height
                } else {
                    viewport.height
                },
            )
        }
        // 缺失内容（无效树，静态校验会先拦截）：内容尺寸为 0，不测量。
        None => Size::new(0.0, 0.0),
    };
    let state = node.state();
    state.set_axis(axis);
    state.set_metrics(viewport, content);
    ScrollMeasure {
        viewport,
        content,
        overflow,
    }
}

/// 空测量结果（非 Box/Scroll 内容的内置回退，仅用于测试夹具与被测嵌套结构的叶子；运行时必须提供
/// 真实元素测量）。
#[allow(dead_code)] // 测量回退：当前由 measure_scroll_content 的嵌套路径与单元测试覆盖。
pub(crate) fn empty_measure() -> MeasureResult {
    MeasureResult {
        size: Size::new(0.0, 0.0),
        baseline: 0.0,
        has_baseline: false,
        intrinsic: IntrinsicSize::default(),
        overflow: Overflow::default(),
    }
}

/// 对 `Box` 与嵌套 `ScrollArea` 内容元素做测量（crate 内辅助；其它节点类型返回 `None`，交回运行时
/// 元素布局层）。`Box` 走 `Box::measure`；嵌套 `ScrollArea` 递归走 [`measure_scroll_area`]（其视口尺寸
/// 作为内容自然尺寸）。返回 `Some(MeasureResult)` 时可直接用于 [`measure_scroll_area`] 的
/// `measure_content` 回调。
#[must_use]
#[allow(dead_code)] // 测量协议辅助：当前由单元测试覆盖，等待运行时元素测量层消费。
pub(crate) fn measure_scroll_content<M: Clone + 'static>(
    element: &Element<M>,
    theme: &Theme,
    constraints: Constraints,
) -> Option<MeasureResult> {
    if let Some(boxed) = element.as_box() {
        return Some(boxed.measure(theme, constraints));
    }
    if let Some(node) = element.as_scroll() {
        let mut measure_child = |child: &Element<M>, inner_constraints: Constraints| {
            measure_scroll_content(child, theme, inner_constraints).unwrap_or_else(empty_measure)
        };
        let measured = measure_scroll_area(node, theme, constraints, &mut measure_child);
        return Some(MeasureResult {
            size: measured.viewport,
            baseline: measured.viewport.height,
            has_baseline: false,
            intrinsic: IntrinsicSize::default(),
            overflow: measured.overflow,
        });
    }
    None
}

/// 按滚动内容约束排布 `Box` 内容（供运行时/测试对 Box 内容做布局与命中）：内容从 `(0, 0)` 起，
/// 尺寸为内容自然尺寸（滚动轴不受视口限制）；返回最终 `LaidOutBox`（含 Box 自身的裁剪与命中矩形）。
/// 命中时用 [`ScrollGeometry::hit_test_content_box`] 叠加视口裁剪与滚动条优先。
#[must_use]
pub(crate) fn layout_box_content(
    content: &LayoutBox,
    theme: &Theme,
    axis: ScrollAxis,
    viewport: Size,
) -> LaidOutBox {
    let ctx = LayoutContext::new(theme, viewport);
    let constraints = content_constraints(axis, viewport);
    let measured = measure_box(content, constraints, &ctx);
    let size = sanitize_size(measured.size);
    let border_box = Rect::new(0.0, 0.0, size.width, size.height);
    arrange_box(content, border_box, &measured, None, &ctx)
}
