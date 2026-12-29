//! 线性布局原语 HStack / VStack：构建器、元素节点、From 转换与 Stack 求解/排布实现。

use super::{
    Any, Axis, Box, ChildLayout, ChildMeasure, Constraints, CrossAxis, Edges, Element, ElementNode,
    FillRequest, IntrinsicSize, LaidOutBox, LayoutContext, Length, MainAxis, MeasureResult,
    Overflow, Point, Rect, Size, SizeRule, Token, VSTACK_BASELINE_DIAGNOSTIC, allocate_fill,
    arrange_flow_children, content_available, finite_non_negative, free_child_constraints,
    main_bounds, measure_box, merge_overflow, sub_available, token_dp,
};

/// HStack：横向线性布局，主轴为 x 轴。
///
/// 默认无 gap、主轴 Start、交叉轴 Start、宽高 Hug（不拉伸）；需要填满的轴显式声明 `SizeRule::fill`。
pub struct HStack<M: Clone + 'static> {
    pub(super) gap: Option<Token<Length>>,
    pub(super) justify: MainAxis,
    pub(super) align: CrossAxis,
    pub(super) width: SizeRule,
    pub(super) height: SizeRule,
    pub(super) children: Vec<Element<M>>,
}

/// 为 HStack / VStack 生成完全相同的链式构建器方法（`new` 与 `align` 的文档因类型而异，留在各自 impl 中）。
macro_rules! impl_stack_builder_methods {
    ($stack:ident) => {
        impl<M: Clone + 'static> $stack<M> {
            /// 相邻子项之间的间距 token（首尾不加；默认 0）。
            #[must_use]
            pub fn gap(mut self, gap: Token<Length>) -> Self {
                self.gap = Some(gap);
                self
            }

            /// 主轴对齐（默认 Start）。
            #[must_use]
            pub fn justify(mut self, justify: MainAxis) -> Self {
                self.justify = justify;
                self
            }

            /// 宽度规则（默认 Hug）。
            #[must_use]
            pub fn width(mut self, rule: SizeRule) -> Self {
                self.width = rule;
                self
            }

            /// 高度规则（默认 Hug）。
            #[must_use]
            pub fn height(mut self, rule: SizeRule) -> Self {
                self.height = rule;
                self
            }

            /// 追加一个子元素。
            #[must_use]
            pub fn child(mut self, child: impl Into<Element<M>>) -> Self {
                self.children.push(child.into());
                self
            }

            /// 追加一组子元素（保持迭代顺序）。
            #[must_use]
            pub fn children(
                mut self,
                children: impl IntoIterator<Item = impl Into<Element<M>>>,
            ) -> Self {
                self.children.extend(children.into_iter().map(Into::into));
                self
            }
        }
    };
}

impl<M: Clone + 'static> HStack<M> {
    /// 创建空的横向 Stack（默认无 gap、Start/Start、Hug/Hug）。
    #[must_use]
    pub fn new() -> Self {
        Self {
            gap: None,
            justify: MainAxis::Start,
            align: CrossAxis::Start,
            width: SizeRule::Hug,
            height: SizeRule::Hug,
            children: Vec::new(),
        }
    }

    /// 交叉轴对齐（默认 Start；HStack 支持 Baseline）。
    #[must_use]
    pub fn align(mut self, align: CrossAxis) -> Self {
        self.align = align;
        self
    }
}

impl_stack_builder_methods!(HStack);

impl<M: Clone + 'static> Default for HStack<M> {
    fn default() -> Self {
        Self::new()
    }
}

/// VStack：纵向线性布局，主轴为 y 轴。
///
/// 方法与默认值同 [`HStack`]；`align(CrossAxis::Baseline)` 是静态校验错误（「VStack 不支持基线对齐
/// （只有 HStack 支持）」），因此基线对齐只在 HStack 中有效。
pub struct VStack<M: Clone + 'static> {
    pub(super) gap: Option<Token<Length>>,
    pub(super) justify: MainAxis,
    pub(super) align: CrossAxis,
    pub(super) width: SizeRule,
    pub(super) height: SizeRule,
    pub(super) children: Vec<Element<M>>,
}

impl<M: Clone + 'static> VStack<M> {
    /// 创建空的纵向 Stack（默认无 gap、Start/Start、Hug/Hug）。
    #[must_use]
    pub fn new() -> Self {
        Self {
            gap: None,
            justify: MainAxis::Start,
            align: CrossAxis::Start,
            width: SizeRule::Hug,
            height: SizeRule::Hug,
            children: Vec::new(),
        }
    }

    /// 交叉轴对齐（默认 Start）；传 `CrossAxis::Baseline` 会得到静态诊断。
    #[must_use]
    pub fn align(mut self, align: CrossAxis) -> Self {
        self.align = align;
        self
    }
}

impl_stack_builder_methods!(VStack);

impl<M: Clone + 'static> Default for VStack<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M: Clone + 'static> From<HStack<M>> for Element<M> {
    /// 把 HStack 构造成元素节点（子元素按逻辑顺序参与校验与 lowering）。
    fn from(stack: HStack<M>) -> Self {
        Self::from_node(StackNode {
            axis: Axis::Horizontal,
            gap: stack.gap,
            justify: stack.justify,
            align: stack.align,
            width: stack.width,
            height: stack.height,
            children: stack.children,
        })
    }
}

impl<M: Clone + 'static> From<VStack<M>> for Element<M> {
    /// 把 VStack 构造成元素节点；`CrossAxis::Baseline` 的诊断由节点在 `validate()` 返回。
    fn from(stack: VStack<M>) -> Self {
        Self::from_node(StackNode {
            axis: Axis::Vertical,
            gap: stack.gap,
            justify: stack.justify,
            align: stack.align,
            width: stack.width,
            height: stack.height,
            children: stack.children,
        })
    }
}

/// HStack/VStack 共用节点：按轴区分布局与 kind。
pub(super) struct StackNode<M: Clone + 'static> {
    pub(super) axis: Axis,
    pub(super) gap: Option<Token<Length>>,
    pub(super) justify: MainAxis,
    pub(super) align: CrossAxis,
    pub(super) width: SizeRule,
    pub(super) height: SizeRule,
    pub(super) children: Vec<Element<M>>,
}

impl<M: Clone + 'static> ElementNode<M> for StackNode<M> {
    fn diagnostic(&self) -> Option<String> {
        if self.axis == Axis::Vertical && matches!(self.align, CrossAxis::Baseline) {
            Some(VSTACK_BASELINE_DIAGNOSTIC.to_owned())
        } else {
            None
        }
    }

    fn children(&self) -> &[Element<M>] {
        &self.children
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        match self.axis {
            Axis::Horizontal => "hstack",
            Axis::Vertical => "vstack",
        }
    }
}

/// 一个流内子项的求解结果：测量结果、margin 与主轴/交叉轴尺寸（border box）。
#[derive(Clone, Copy, Debug)]
pub(super) struct FlowSlot {
    pub(super) measured: MeasureResult,
    pub(super) margins: Edges,
    pub(super) main_size: f64,
    pub(super) cross_size: f64,
}

/// Stack 求解结果：按逻辑子项索引保存槽位（出流子项为 `None`），以及主轴总量、交叉轴 extent、
/// 溢出与固有宽度。
pub(super) struct StackFlow {
    pub(super) slots: Vec<Option<FlowSlot>>,
    pub(super) total_main: f64,
    pub(super) cross_extent: f64,
    pub(super) overflow: Overflow,
    pub(super) intrinsic: IntrinsicSize,
}

/// 求解线性布局：先测非 Fill 项，扣除 gap/margin 后把剩余按权重交给 `allocate_fill`，Fill 项再以
/// 最终分配尺寸测量；主/交叉轴溢出与无界 Fill 诊断在这里汇总。
#[allow(clippy::too_many_lines)]
pub(super) fn solve_stack(
    children: &[Box],
    avail: Size,
    ctx: &LayoutContext<'_>,
    axis: Axis,
    gap: f64,
    align: CrossAxis,
) -> StackFlow {
    let count = children.len();
    let mut slots: Vec<Option<FlowSlot>> = vec![None; count];
    let flow_indices: Vec<usize> = children
        .iter()
        .enumerate()
        .filter(|(_, child)| !child.is_out_of_flow())
        .map(|(index, _)| index)
        .collect();
    let flow_count = flow_indices.len();
    let gap_total = if flow_count > 1 {
        gap * (flow_count - 1) as f64
    } else {
        0.0
    };
    let mut overflow = Overflow::default();
    if flow_count == 0 {
        return StackFlow {
            slots,
            total_main: 0.0,
            cross_extent: 0.0,
            overflow,
            intrinsic: IntrinsicSize::default(),
        };
    }
    let mut margins_by_child = vec![Edges::default(); count];
    for (index, child) in children.iter().enumerate() {
        margins_by_child[index] = child.margin.resolve(ctx);
    }
    let avail_main = axis.main(avail);
    let avail_cross = axis.cross(avail);
    let main_finite = avail_main.is_finite();
    let mut fill_indices = Vec::new();
    let mut nonfill_total = gap_total;
    for &index in &flow_indices {
        let child = &children[index];
        let margins = margins_by_child[index];
        let is_fill = main_finite && matches!(axis.main_rule(child), Some(SizeRule::Fill(_)));
        if is_fill {
            fill_indices.push(index);
            continue;
        }
        if !main_finite && matches!(axis.main_rule(child), Some(SizeRule::Fill(_))) {
            overflow.unbounded_fill = true;
        }
        let child_avail = Size::new(
            sub_available(avail.width, margins.left + margins.right),
            sub_available(avail.height, margins.top + margins.bottom),
        );
        let measured = measure_box(child, free_child_constraints(child_avail), ctx);
        overflow = merge_overflow(overflow, measured.overflow);
        let main_size = axis.main(measured.size);
        let cross_size = axis.cross(measured.size);
        nonfill_total += main_size + axis.main_margins(margins);
        slots[index] = Some(FlowSlot {
            measured,
            margins,
            main_size,
            cross_size,
        });
    }
    if main_finite && !fill_indices.is_empty() {
        let mut requests = Vec::with_capacity(fill_indices.len());
        for &index in &fill_indices {
            let child = &children[index];
            let margins = margins_by_child[index];
            let (weight, own_min, own_max) = match axis.main_rule(child) {
                Some(SizeRule::Fill(weight)) => {
                    let (min, max) = main_bounds(child, axis, ctx);
                    (weight.value(), min, max)
                }
                _ => (1, 0.0, f64::INFINITY),
            };
            requests.push(FillRequest {
                weight,
                min: axis.main_margins(margins) + own_min,
                max: axis.main_margins(margins) + own_max,
            });
        }
        let remaining = (avail_main - nonfill_total).max(0.0);
        let allocation = allocate_fill(remaining, &requests);
        for (fill_index, &index) in fill_indices.iter().enumerate() {
            let child = &children[index];
            let margins = margins_by_child[index];
            let border_main = (allocation.sizes[fill_index] - axis.main_margins(margins)).max(0.0);
            let child_avail = match axis {
                Axis::Horizontal => Size::new(
                    border_main,
                    sub_available(avail.height, margins.top + margins.bottom),
                ),
                Axis::Vertical => Size::new(
                    sub_available(avail.width, margins.left + margins.right),
                    border_main,
                ),
            };
            let measured = measure_box(child, free_child_constraints(child_avail), ctx);
            overflow = merge_overflow(overflow, measured.overflow);
            let main_size = axis.main(measured.size);
            let cross_size = axis.cross(measured.size);
            slots[index] = Some(FlowSlot {
                measured,
                margins,
                main_size,
                cross_size,
            });
        }
    }
    let mut total_main = gap_total;
    let mut cross_extent = 0.0_f64;
    for &index in &flow_indices {
        let slot = slots[index].expect("流内子项必须已测量");
        total_main += slot.main_size + axis.main_margins(slot.margins);
        cross_extent = cross_extent.max(slot.cross_size + axis.cross_margins(slot.margins));
    }
    // 基线对齐会把部分子项的 border 顶下移（首项顶在最上，其余按基线差下移）；内容交叉轴 extent 必须
    // 按实际下移后的底边计算，否则 Hug 高度会裁掉下移的子项。
    if axis == Axis::Horizontal && matches!(align, CrossAxis::Baseline) {
        let baseline_offset = flow_indices.iter().fold(0.0_f64, |offset, &index| {
            let slot = slots[index].expect("流内子项必须已测量");
            offset.max(slot.margins.top + slot.measured.baseline)
        });
        cross_extent = flow_indices.iter().fold(0.0_f64, |extent, &index| {
            let slot = slots[index].expect("流内子项必须已测量");
            extent.max(
                baseline_offset - slot.measured.baseline + slot.cross_size + slot.margins.bottom,
            )
        });
    }
    let main_overflow = if main_finite {
        (total_main - avail_main).max(0.0)
    } else {
        0.0
    };
    let cross_overflow = if avail_cross.is_finite() {
        (cross_extent - avail_cross).max(0.0)
    } else {
        0.0
    };
    match axis {
        Axis::Horizontal => {
            overflow.width = overflow.width.max(main_overflow);
            overflow.height = overflow.height.max(cross_overflow);
        }
        Axis::Vertical => {
            overflow.height = overflow.height.max(main_overflow);
            overflow.width = overflow.width.max(cross_overflow);
        }
    }
    let intrinsic = match axis {
        Axis::Horizontal => {
            let mut min_width = gap_total;
            let mut max_width = gap_total;
            for &index in &flow_indices {
                let slot = slots[index].expect("流内子项必须已测量");
                let margins = slot.margins.left + slot.margins.right;
                min_width += margins + slot.measured.intrinsic.min_width;
                max_width += margins + slot.measured.intrinsic.max_width;
            }
            let min_width = finite_non_negative(min_width);
            IntrinsicSize {
                min_width,
                max_width: finite_non_negative(max_width).max(min_width),
            }
        }
        Axis::Vertical => {
            let mut min_width = 0.0_f64;
            let mut max_width = 0.0_f64;
            for &index in &flow_indices {
                let slot = slots[index].expect("流内子项必须已测量");
                let margins = slot.margins.left + slot.margins.right;
                min_width = min_width.max(margins + slot.measured.intrinsic.min_width);
                max_width = max_width.max(margins + slot.measured.intrinsic.max_width);
            }
            let min_width = finite_non_negative(min_width);
            IntrinsicSize {
                min_width,
                max_width: finite_non_negative(max_width).max(min_width),
            }
        }
    };
    StackFlow {
        slots,
        total_main,
        cross_extent,
        overflow,
        intrinsic,
    }
}

/// 按主轴对齐与交叉轴对齐求每个流内子项 border box 左上角（相对内容区原点）；出流子项为 `None`。
pub(super) fn stack_positions(
    flow: &StackFlow,
    container: Size,
    axis: Axis,
    justify: MainAxis,
    align: CrossAxis,
    gap: f64,
) -> Vec<Option<Point>> {
    let mut positions: Vec<Option<Point>> = vec![None; flow.slots.len()];
    let flow_indices: Vec<usize> = flow
        .slots
        .iter()
        .enumerate()
        .filter_map(|(index, slot)| slot.map(|_| index))
        .collect();
    let count = flow_indices.len();
    if count == 0 {
        return positions;
    }
    let remaining = axis.main(container) - flow.total_main;
    let positive = remaining > 0.0;
    let (start_offset, extra_gap) = match justify {
        MainAxis::Start => (0.0, 0.0),
        MainAxis::Center => (if positive { remaining / 2.0 } else { 0.0 }, 0.0),
        MainAxis::End => (if positive { remaining } else { 0.0 }, 0.0),
        MainAxis::SpaceBetween => {
            if positive && count > 1 {
                (0.0, remaining / (count as f64 - 1.0))
            } else {
                (0.0, 0.0)
            }
        }
    };
    let baseline_offset = if axis == Axis::Horizontal && matches!(align, CrossAxis::Baseline) {
        flow_indices.iter().fold(0.0_f64, |offset, &index| {
            let slot = flow.slots[index].expect("流内子项必须已求解");
            offset.max(slot.margins.top + slot.measured.baseline)
        })
    } else {
        0.0
    };
    let container_cross = axis.cross(container);
    let mut cursor = start_offset;
    for &index in &flow_indices {
        let slot = flow.slots[index].expect("流内子项必须已求解");
        let main_pos = cursor + axis.main_margin_start(slot.margins);
        let outer_cross = slot.cross_size + axis.cross_margins(slot.margins);
        let free_cross = container_cross - outer_cross;
        let cross_pos = if axis == Axis::Horizontal && matches!(align, CrossAxis::Baseline) {
            baseline_offset - slot.measured.baseline
        } else {
            let start = axis.cross_margin_start(slot.margins);
            match align {
                CrossAxis::Start | CrossAxis::Baseline => start,
                CrossAxis::Center => {
                    if free_cross > 0.0 {
                        start + free_cross / 2.0
                    } else {
                        start
                    }
                }
                CrossAxis::End => {
                    if free_cross > 0.0 {
                        start + free_cross
                    } else {
                        start
                    }
                }
            }
        };
        positions[index] = Some(axis.point(main_pos, cross_pos));
        cursor = main_pos + slot.main_size + axis.main_margin_end(slot.margins) + gap + extra_gap;
    }
    positions
}

/// Stack 的基线：按给定内容尺寸模拟排布后，取第一个有内容基线子项的 border 顶 + 其相对基线。
pub(super) fn stack_baseline(
    flow: &StackFlow,
    container: Size,
    axis: Axis,
    justify: MainAxis,
    align: CrossAxis,
    gap: f64,
) -> Option<f64> {
    let positions = stack_positions(flow, container, axis, justify, align, gap);
    for (index, slot) in flow.slots.iter().enumerate() {
        let Some(slot) = slot else {
            continue;
        };
        if slot.measured.has_baseline {
            let position = positions[index]?;
            return Some(position.y + slot.measured.baseline);
        }
    }
    None
}

/// HStack/VStack 的 `ChildLayout`：配置只含闭集/ token，布局求解见 [`solve_stack`]。
pub(super) struct StackLayout {
    pub(super) axis: Axis,
    pub(super) gap: Option<Token<Length>>,
    pub(super) justify: MainAxis,
    pub(super) align: CrossAxis,
}

impl ChildLayout for StackLayout {
    fn measure(
        &self,
        children: &[Box],
        content: Constraints,
        ctx: &LayoutContext<'_>,
    ) -> ChildMeasure {
        let avail = content_available(content);
        let gap = token_dp(self.gap, ctx);
        let flow = solve_stack(children, avail, ctx, self.axis, gap, self.align);
        let natural = self.axis.size(flow.total_main, flow.cross_extent);
        let baseline = stack_baseline(&flow, natural, self.axis, self.justify, self.align, gap);
        ChildMeasure {
            size: natural,
            baseline,
            intrinsic: flow.intrinsic,
            overflow: flow.overflow,
        }
    }

    fn arrange(
        &self,
        children: &[Box],
        content_box: Rect,
        inherited_clip: Option<Rect>,
        ctx: &LayoutContext<'_>,
    ) -> Vec<LaidOutBox> {
        let gap = token_dp(self.gap, ctx);
        let flow = solve_stack(children, content_box.size, ctx, self.axis, gap, self.align);
        let positions = stack_positions(
            &flow,
            content_box.size,
            self.axis,
            self.justify,
            self.align,
            gap,
        );
        arrange_flow_children(children, content_box, inherited_clip, ctx, |index| {
            Some((positions[index]?, flow.slots[index]?.measured))
        })
    }
}
