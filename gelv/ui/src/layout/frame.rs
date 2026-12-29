//! Frame 原语：带表面样式的行/列容器及其元素节点、From 转换与 ChildLayout。

use super::stack::{solve_stack, stack_baseline, stack_positions};
use super::{
    Activity, Any, Axis, Box, ChildLayout, ChildMeasure, Color, Constraints, CrossAxis, Element,
    ElementNode, Elevation, LaidOutBox, LayoutContext, Length, MainAxis, Rect, Size, SizeRule,
    Token, arrange_flow_children, content_available, token_dp,
};

/// 带表面样式的行/列容器原语（公开低层元素；供 M5 `Surface`/`Button`/`IconButton`/`Badge` 等组件组合）。
///
/// 与 [`HStack`]/[`VStack`] 共用同一套 Stack 求解器与布局默认值（横向/纵向、无 gap、Start/Start、
/// Hug/Hug），额外携带 `Box` 的表面样式：背景、边框、圆角、阴影等级、矩形裁剪、统一内边距
/// （`padding`）或水平/垂直内缩（`padding_x`/`padding_y`），以及 `min_width`/`min_height`。
/// `Frame` 是元素节点（`kind = "frame"`）：子元素按逻辑顺序参与校验与 lowering；自身不产生
/// 语义节点（语义由外层 `Pressable`/`FocusScope` 或文本子节点承担），`Frame` 作为容器被语义
/// 构建器透明穿过。`padding`（四边等宽）与 `padding_x`/`padding_y`（只在对应轴内缩）互斥，
/// 后调用者生效；样式只接 token 句柄或闭集，不接受裸颜色/裸尺寸。
pub struct Frame<M: Clone + 'static> {
    pub(super) axis: Axis,
    pub(super) gap: Option<Token<Length>>,
    pub(super) justify: MainAxis,
    pub(super) align: CrossAxis,
    pub(super) width: SizeRule,
    pub(super) height: SizeRule,
    pub(super) min_width: Option<Token<Length>>,
    pub(super) min_height: Option<Token<Length>>,
    pub(super) padding: Option<Token<Length>>,
    pub(super) padding_x: Option<Token<Length>>,
    pub(super) padding_y: Option<Token<Length>>,
    pub(super) background: Option<Token<Color>>,
    pub(super) border: Option<(Token<Color>, Token<Length>)>,
    pub(super) radius: Option<Token<Length>>,
    pub(super) elevation: Option<Token<Elevation>>,
    pub(super) clip: bool,
    pub(super) activity: Option<Activity>,
    pub(super) children: Vec<Element<M>>,
}

impl<M: Clone + 'static> Frame<M> {
    /// 横向内容容器（行）：默认无 gap、主轴 Start、交叉轴 Start、Hug/Hug、无样式、不裁剪。
    #[must_use]
    pub fn row() -> Self {
        Self {
            axis: Axis::Horizontal,
            gap: None,
            justify: MainAxis::Start,
            align: CrossAxis::Start,
            width: SizeRule::Hug,
            height: SizeRule::Hug,
            min_width: None,
            min_height: None,
            padding: None,
            padding_x: None,
            padding_y: None,
            background: None,
            border: None,
            radius: None,
            elevation: None,
            clip: false,
            activity: None,
            children: Vec::new(),
        }
    }

    /// 纵向内容容器（列）：其余默认值与 [`Frame::row`] 相同。
    #[must_use]
    pub fn column() -> Self {
        let mut frame = Self::row();
        frame.axis = Axis::Vertical;
        frame
    }

    /// 子项间距 token（首尾不加；默认 0）。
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

    /// 交叉轴对齐（默认 Start；行容器支持 `CrossAxis::Baseline`）。
    #[must_use]
    pub fn align(mut self, align: CrossAxis) -> Self {
        self.align = align;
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

    /// 最小宽度 token（命中区/控件的最小尺寸约束；默认无）。
    #[must_use]
    pub fn min_width(mut self, length: Token<Length>) -> Self {
        self.min_width = Some(length);
        self
    }

    /// 最小高度 token（默认无）。
    #[must_use]
    pub fn min_height(mut self, length: Token<Length>) -> Self {
        self.min_height = Some(length);
        self
    }

    /// 四边等宽内边距 token（清掉 `padding_x`/`padding_y`；空表面默认 0）。
    #[must_use]
    pub fn padding(mut self, space: Token<Length>) -> Self {
        self.padding = Some(space);
        self.padding_x = None;
        self.padding_y = None;
        self
    }

    /// 水平内边距 token（左右内缩；清掉四边等宽的 `padding`；垂直内缩用 [`Frame::padding_y`]）。
    #[must_use]
    pub fn padding_x(mut self, space: Token<Length>) -> Self {
        self.padding_x = Some(space);
        self.padding = None;
        self
    }

    /// 垂直内边距 token（上下内缩；清掉四边等宽的 `padding`；水平内缩用 [`Frame::padding_x`]）。
    #[must_use]
    pub fn padding_y(mut self, space: Token<Length>) -> Self {
        self.padding_y = Some(space);
        self.padding = None;
        self
    }

    /// 背景色 token（默认无）。
    #[must_use]
    pub fn background(mut self, color: Token<Color>) -> Self {
        self.background = Some(color);
        self
    }

    /// 边框 token（颜色 + 线宽；四边等宽；默认无）。
    #[must_use]
    pub fn border(mut self, color: Token<Color>, width: Token<Length>) -> Self {
        self.border = Some((color, width));
        self
    }

    /// 圆角 token（默认无；绘制前夹到 `min(宽, 高) / 2`）。
    #[must_use]
    pub fn radius(mut self, radius: Token<Length>) -> Self {
        self.radius = Some(radius);
        self
    }

    /// 语义抬升等级 token（`elevation.flat/raised/overlay/modal`；配对表面/边界由 Box 解析）。
    #[must_use]
    pub fn elevation(mut self, elevation: Token<Elevation>) -> Self {
        self.elevation = Some(elevation);
        self
    }

    /// 是否把子内容裁剪到 padding box 矩形边界（默认不裁剪；圆角内内容自担内圆角）。
    #[must_use]
    pub fn clip(mut self, clip: bool) -> Self {
        self.clip = clip;
        self
    }

    /// 声明运行时驱动的活动指示动画（[`Activity`]）：运行时按注入时钟与 `ProgressLoop` token 驱动相位，
    /// 在容器矩形内叠加绘制（Spinner 旋转弧 / 不定进度滑动段）；不改变布局尺寸、命中与语义。
    #[must_use]
    pub fn activity(mut self, activity: Activity) -> Self {
        self.activity = Some(activity);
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
    pub fn children(mut self, children: impl IntoIterator<Item = impl Into<Element<M>>>) -> Self {
        self.children.extend(children.into_iter().map(Into::into));
        self
    }
}

impl<M: Clone + 'static> Default for Frame<M> {
    fn default() -> Self {
        Self::row()
    }
}

/// `Frame` 的元素节点：持有整份构建器；子元素来自 `frame.children`。
pub(super) struct FrameNode<M: Clone + 'static> {
    pub(super) frame: Frame<M>,
}

impl<M: Clone + 'static> ElementNode<M> for FrameNode<M> {
    fn children(&self) -> &[Element<M>] {
        &self.frame.children
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        "frame"
    }
}

impl<M: Clone + 'static> From<Frame<M>> for Element<M> {
    /// 把带样式容器构造成元素节点（子元素按逻辑顺序参与校验与 lowering）。
    fn from(frame: Frame<M>) -> Self {
        Self::from_node(FrameNode { frame })
    }
}

/// `Frame` 的 `ChildLayout`：与 Stack 求解相同，但在内容区四周保留 `pad_x`/`pad_y` 内缩
/// （`Frame::padding_x`/`padding_y`）；`Frame::padding` 四边等宽走 Box 自己的 padding 字段。
pub(super) struct FrameLayout {
    pub(super) axis: Axis,
    pub(super) gap: Option<Token<Length>>,
    pub(super) justify: MainAxis,
    pub(super) align: CrossAxis,
    pub(super) pad_x: Option<Token<Length>>,
    pub(super) pad_y: Option<Token<Length>>,
}

impl ChildLayout for FrameLayout {
    fn measure(
        &self,
        children: &[Box],
        content: Constraints,
        ctx: &LayoutContext<'_>,
    ) -> ChildMeasure {
        let avail = content_available(content);
        let pad_x = token_dp(self.pad_x, ctx);
        let pad_y = token_dp(self.pad_y, ctx);
        let inner = Size::new(
            (avail.width - 2.0 * pad_x).max(0.0),
            (avail.height - 2.0 * pad_y).max(0.0),
        );
        let gap = token_dp(self.gap, ctx);
        let flow = solve_stack(children, inner, ctx, self.axis, gap, self.align);
        let natural = self.axis.size(flow.total_main, flow.cross_extent);
        let (pad_main, pad_cross) = match self.axis {
            Axis::Horizontal => (pad_x, pad_y),
            Axis::Vertical => (pad_y, pad_x),
        };
        let padded_natural = self.axis.size(
            flow.total_main + 2.0 * pad_main,
            flow.cross_extent + 2.0 * pad_cross,
        );
        let baseline = stack_baseline(&flow, natural, self.axis, self.justify, self.align, gap)
            .map(|value| value + pad_y);
        let mut intrinsic = flow.intrinsic;
        intrinsic.min_width += 2.0 * pad_x;
        intrinsic.max_width += 2.0 * pad_x;
        ChildMeasure {
            size: padded_natural,
            baseline,
            intrinsic,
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
        let pad_x = token_dp(self.pad_x, ctx);
        let pad_y = token_dp(self.pad_y, ctx);
        let inner_box = Rect::new(
            content_box.origin.x + pad_x,
            content_box.origin.y + pad_y,
            (content_box.size.width - 2.0 * pad_x).max(0.0),
            (content_box.size.height - 2.0 * pad_y).max(0.0),
        );
        let gap = token_dp(self.gap, ctx);
        let flow = solve_stack(children, inner_box.size, ctx, self.axis, gap, self.align);
        let positions = stack_positions(
            &flow,
            inner_box.size,
            self.axis,
            self.justify,
            self.align,
            gap,
        );
        arrange_flow_children(children, inner_box, inherited_clip, ctx, |index| {
            Some((positions[index]?, flow.slots[index]?.measured))
        })
    }
}
