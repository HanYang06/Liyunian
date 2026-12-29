//! Grid 与 Spacer 原语：构建器、元素节点、From 转换、Grid 求解与排布实现。

use super::{
    Any, Box, ChildLayout, ChildMeasure, Constraints, Edges, Element, ElementNode, FillRequest,
    GRID_MISSING_COLUMNS_DIAGNOSTIC, GridTrack, IntrinsicSize, LaidOutBox, LayoutContext, Length,
    MeasureResult, Overflow, Point, Rect, Size, SizeRule, Token, allocate_fill,
    arrange_flow_children, content_available, finite_non_negative, free_child_constraints,
    measure_box, merge_overflow, sub_available, token_dp,
};

/// Grid：显式列轨道的二维排布（自动行、行优先自动放格、无 span）。
///
/// 默认无行列 gap、宽高 Hug。`columns` 必填；未设置或为空是静态校验错误「Grid 缺少列轨道」。
pub struct Grid<M: Clone + 'static> {
    pub(super) columns: Vec<GridTrack>,
    pub(super) column_gap: Option<Token<Length>>,
    pub(super) row_gap: Option<Token<Length>>,
    pub(super) width: SizeRule,
    pub(super) height: SizeRule,
    pub(super) children: Vec<Element<M>>,
}

impl<M: Clone + 'static> Grid<M> {
    /// 创建空 Grid（列轨道必填、默认无 gap、Hug/Hug）。
    #[must_use]
    pub fn new() -> Self {
        Self {
            columns: Vec::new(),
            column_gap: None,
            row_gap: None,
            width: SizeRule::Hug,
            height: SizeRule::Hug,
            children: Vec::new(),
        }
    }

    /// 设置列轨道（按迭代顺序；空迭代器仍是缺列错误）。
    #[must_use]
    pub fn columns(mut self, tracks: impl IntoIterator<Item = GridTrack>) -> Self {
        self.columns = tracks.into_iter().collect();
        self
    }

    /// 相邻列之间的间距 token（默认 0）。
    #[must_use]
    pub fn column_gap(mut self, gap: Token<Length>) -> Self {
        self.column_gap = Some(gap);
        self
    }

    /// 相邻行之间的间距 token（默认 0）。
    #[must_use]
    pub fn row_gap(mut self, gap: Token<Length>) -> Self {
        self.row_gap = Some(gap);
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

    /// 追加一个子元素（按行优先自动放入下一个单元）。
    #[must_use]
    pub fn child(mut self, child: impl Into<Element<M>>) -> Self {
        self.children.push(child.into());
        self
    }

    /// 追加一组子元素（按迭代顺序行优先放格）。
    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = impl Into<Element<M>>>) -> Self {
        self.children.extend(children.into_iter().map(Into::into));
        self
    }
}

impl<M: Clone + 'static> Default for Grid<M> {
    fn default() -> Self {
        Self::new()
    }
}

/// Spacer：零内容的 Fill 项，不画背景、不接收输入。
///
/// 放在 `HStack`/`VStack` 里只沿主轴吃掉剩余空间（交叉轴不拉伸）；放在 `Grid` 单元里填满列宽、
/// 行高按零内容贡献；作为根元素或 `Adaptive` 方案时填满可用宽高。多个 Spacer 按权重 1 等分剩余空间。
#[derive(Clone, Copy, Debug, Default)]
pub struct Spacer;

impl Spacer {
    /// 创建零内容 Spacer。
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl<M: Clone + 'static> From<Grid<M>> for Element<M> {
    /// 把 Grid 构造成元素节点；缺少列轨道的诊断由节点在 `validate()` 返回。
    fn from(grid: Grid<M>) -> Self {
        Self::from_node(GridNode {
            columns: grid.columns,
            column_gap: grid.column_gap,
            row_gap: grid.row_gap,
            width: grid.width,
            height: grid.height,
            children: grid.children,
        })
    }
}

impl<M: Clone + 'static> From<Spacer> for Element<M> {
    /// 把零内容 Spacer 构造为任意消息类型的元素。
    fn from(_spacer: Spacer) -> Self {
        Self::from_node(SpacerNode)
    }
}

/// Grid 节点。
pub(super) struct GridNode<M: Clone + 'static> {
    pub(super) columns: Vec<GridTrack>,
    pub(super) column_gap: Option<Token<Length>>,
    pub(super) row_gap: Option<Token<Length>>,
    pub(super) width: SizeRule,
    pub(super) height: SizeRule,
    pub(super) children: Vec<Element<M>>,
}

impl<M: Clone + 'static> ElementNode<M> for GridNode<M> {
    fn diagnostic(&self) -> Option<String> {
        if self.columns.is_empty() {
            Some(GRID_MISSING_COLUMNS_DIAGNOSTIC.to_owned())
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
        "grid"
    }
}

/// Spacer 节点：不泛型，但对任意 M 实现元素节点协议。
pub(super) struct SpacerNode;

impl<M: Clone + 'static> ElementNode<M> for SpacerNode {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        "spacer"
    }
}

/// Grid 流内子项的求解结果（含相对内容区原点的 border box 左上角）。
#[derive(Clone, Copy, Debug)]
pub(super) struct GridSlot {
    pub(super) measured: MeasureResult,
    pub(super) margins: Edges,
    pub(super) local: Point,
}

/// Grid 求解结果：按逻辑子项索引保存槽位（出流子项为 `None`）、内容尺寸、固有宽度与溢出。
pub(super) struct GridSolve {
    pub(super) slots: Vec<Option<GridSlot>>,
    pub(super) size: Size,
    pub(super) intrinsic: IntrinsicSize,
    pub(super) overflow: Overflow,
}

/// 求解 Grid：解析 Fixed/Auto/Fraction 列宽（Fraction 分享扣除固定列、Auto 列与列 gap 后的剩余），
/// 行高取行内子项最大高度；子项按行优先自动放格。
#[allow(clippy::too_many_lines)]
pub(super) fn solve_grid(
    children: &[Box],
    avail: Size,
    ctx: &LayoutContext<'_>,
    columns: &[GridTrack],
    column_gap: f64,
    row_gap: f64,
) -> GridSolve {
    let count = children.len();
    let mut slots: Vec<Option<GridSlot>> = vec![None; count];
    let mut overflow = Overflow::default();
    let column_count = columns.len();
    if column_count == 0 {
        return GridSolve {
            slots,
            size: Size::default(),
            intrinsic: IntrinsicSize::default(),
            overflow,
        };
    }
    let flow_indices: Vec<usize> = children
        .iter()
        .enumerate()
        .filter(|(_, child)| !child.is_out_of_flow())
        .map(|(index, _)| index)
        .collect();
    let flow_count = flow_indices.len();
    let row_count = flow_count.div_ceil(column_count);
    let mut margins_by_child = vec![Edges::default(); count];
    for (index, child) in children.iter().enumerate() {
        margins_by_child[index] = child.margin.resolve(ctx);
    }
    // Auto 列与无界 Fraction 列都消费子项固有宽度：先在无限高、可用宽度的条件下测一次固有宽度。
    let mut column_auto_max = vec![0.0_f64; column_count];
    let mut column_auto_min = vec![0.0_f64; column_count];
    for (flow_index, &index) in flow_indices.iter().enumerate() {
        let column = flow_index % column_count;
        let margins = margins_by_child[index];
        let pre_avail = Size::new(
            sub_available(avail.width, margins.left + margins.right),
            f64::INFINITY,
        );
        let pre = measure_box(&children[index], free_child_constraints(pre_avail), ctx);
        let horizontal_margins = margins.left + margins.right;
        column_auto_max[column] =
            column_auto_max[column].max(horizontal_margins + pre.intrinsic.max_width);
        column_auto_min[column] =
            column_auto_min[column].max(horizontal_margins + pre.intrinsic.min_width);
    }
    let mut column_widths = vec![0.0_f64; column_count];
    let mut fraction_columns: Vec<usize> = Vec::new();
    let mut fixed_auto_total = 0.0_f64;
    for (column, track) in columns.iter().enumerate() {
        match track {
            GridTrack::Fixed(token) => {
                column_widths[column] = finite_non_negative(ctx.length_dp(*token));
            }
            GridTrack::Fraction(_) => {
                fraction_columns.push(column);
            }
            GridTrack::Auto => {
                column_widths[column] = finite_non_negative(column_auto_max[column]);
            }
        }
        fixed_auto_total += column_widths[column];
    }
    let column_gaps_total = column_gap * (column_count - 1) as f64;
    if !fraction_columns.is_empty() {
        if avail.width.is_finite() {
            let remaining = (avail.width - fixed_auto_total - column_gaps_total).max(0.0);
            let requests: Vec<FillRequest> = fraction_columns
                .iter()
                .map(|&column| {
                    let weight = match columns[column] {
                        GridTrack::Fraction(weight) => u64::from(weight.max(1)),
                        _ => 1,
                    };
                    FillRequest {
                        weight: u32::try_from(weight).unwrap_or(u32::MAX),
                        min: 0.0,
                        max: f64::INFINITY,
                    }
                })
                .collect();
            let allocation = allocate_fill(remaining, &requests);
            for (index, &column) in fraction_columns.iter().enumerate() {
                column_widths[column] = allocation.sizes[index];
            }
        } else {
            // 无界宽度下没有可分配的剩余：报告无界 Fill 诊断，分数列按内容固有宽度收缩。
            overflow.unbounded_fill = true;
            for &column in &fraction_columns {
                column_widths[column] = finite_non_negative(column_auto_max[column]);
            }
        }
    }
    let total_width: f64 = column_widths.iter().sum::<f64>() + column_gaps_total;
    let mut row_heights = vec![0.0_f64; row_count];
    for (flow_index, &index) in flow_indices.iter().enumerate() {
        let column = flow_index % column_count;
        let row = flow_index / column_count;
        let margins = margins_by_child[index];
        let avail_width =
            sub_available(column_widths[column], margins.left + margins.right).max(0.0);
        // 自动行没有确定行高：高度方向按无界测量（高度 Fill 会报告 unbounded_fill 并回退内容高度）。
        let measured = measure_box(
            &children[index],
            free_child_constraints(Size::new(avail_width, f64::INFINITY)),
            ctx,
        );
        overflow = merge_overflow(overflow, measured.overflow);
        row_heights[row] =
            row_heights[row].max(margins.top + measured.size.height + margins.bottom);
        slots[index] = Some(GridSlot {
            measured,
            margins,
            local: Point::default(),
        });
    }
    let row_gaps_total = if row_count > 1 {
        row_gap * (row_count - 1) as f64
    } else {
        0.0
    };
    let total_height: f64 = row_heights.iter().sum::<f64>() + row_gaps_total;
    for (flow_index, &index) in flow_indices.iter().enumerate() {
        let column = flow_index % column_count;
        let row = flow_index / column_count;
        let slot = slots[index].expect("Grid 流内子项必须已测量");
        let x = column_widths[..column].iter().sum::<f64>()
            + column_gap * column as f64
            + slot.margins.left;
        let y = row_heights[..row].iter().sum::<f64>() + row_gap * row as f64 + slot.margins.top;
        slots[index] = Some(GridSlot {
            local: Point::new(x, y),
            ..slot
        });
    }
    let relative_width = if avail.width.is_finite() {
        (total_width - avail.width).max(0.0)
    } else {
        0.0
    };
    let relative_height = if avail.height.is_finite() {
        (total_height - avail.height).max(0.0)
    } else {
        0.0
    };
    overflow.width = overflow.width.max(relative_width);
    overflow.height = overflow.height.max(relative_height);
    let mut intrinsic_min = column_gaps_total;
    let mut intrinsic_max = column_gaps_total;
    for (column, track) in columns.iter().enumerate() {
        match track {
            GridTrack::Fixed(token) => {
                let width = finite_non_negative(ctx.length_dp(*token));
                intrinsic_min += width;
                intrinsic_max += width;
            }
            GridTrack::Auto => {
                intrinsic_min += finite_non_negative(column_auto_min[column]);
                intrinsic_max += finite_non_negative(column_auto_max[column]);
            }
            GridTrack::Fraction(_) => {}
        }
    }
    let intrinsic_min = finite_non_negative(intrinsic_min);
    let intrinsic = IntrinsicSize {
        min_width: intrinsic_min,
        max_width: finite_non_negative(intrinsic_max).max(intrinsic_min),
    };
    GridSolve {
        slots,
        size: Size::new(
            finite_non_negative(total_width),
            finite_non_negative(total_height),
        ),
        intrinsic,
        overflow,
    }
}

/// Grid 的 `ChildLayout`：列轨道与 gap token 是唯一配置。
pub(super) struct GridLayout {
    pub(super) columns: Vec<GridTrack>,
    pub(super) column_gap: Option<Token<Length>>,
    pub(super) row_gap: Option<Token<Length>>,
}

impl ChildLayout for GridLayout {
    fn measure(
        &self,
        children: &[Box],
        content: Constraints,
        ctx: &LayoutContext<'_>,
    ) -> ChildMeasure {
        let avail = content_available(content);
        let solve = solve_grid(
            children,
            avail,
            ctx,
            &self.columns,
            token_dp(self.column_gap, ctx),
            token_dp(self.row_gap, ctx),
        );
        ChildMeasure {
            size: solve.size,
            baseline: None,
            intrinsic: solve.intrinsic,
            overflow: solve.overflow,
        }
    }

    fn arrange(
        &self,
        children: &[Box],
        content_box: Rect,
        inherited_clip: Option<Rect>,
        ctx: &LayoutContext<'_>,
    ) -> Vec<LaidOutBox> {
        let solve = solve_grid(
            children,
            content_box.size,
            ctx,
            &self.columns,
            token_dp(self.column_gap, ctx),
            token_dp(self.row_gap, ctx),
        );
        arrange_flow_children(children, content_box, inherited_clip, ctx, |index| {
            let slot = solve.slots[index]?;
            Some((slot.local, slot.measured))
        })
    }
}
