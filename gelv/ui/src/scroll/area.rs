//! `ScrollArea` 公开原语与其元素节点 `ScrollNode`（`kind = "scroll"`）。

use crate::box_model::{FillWeight, SizeRule};
use crate::element::{Element, ElementNode};

use super::{ScrollAxis, ScrollBarVisibility, ScrollState};

// ===== 公开原语：ScrollArea<M>（滚动视口元素）与元素节点 ScrollNode =====

/// 滚动视口原语（`component-api.md` §5.3）：持有父层 [`ScrollState`] 的滚动区域元素。
///
/// 构造器只接受 token 句柄（宽高用 [`SizeRule`]，默认 `Fill(1)`）、闭集枚举（[`ScrollAxis`] 默认
/// `Vertical`、[`ScrollBarVisibility`] 默认 `Auto`）、消息 `M` 与内容子元素（`impl Into<Element<M>>`）；
/// 不接受裸颜色、裸尺寸、GPUI 类型或 trait object。内容槽必填：缺失时 [`Element::validate`] 返回
/// 静态校验诊断「ScrollArea 缺少内容」。
///
/// 本类型只产出元素树节点（crate 内 [`ScrollNode`]，`kind = "scroll"`）；视口测量/内容无界测量/
/// `ScrollGeometry`/滚动条 overlay/输入链/`on_scroll` 节流与虚拟化钩子由 `crate::scroll_wiring` 的
/// crate 内运行协议提供，供运行时任务（m4-host-runtime）接线；滚动条绘制、滚轮/键盘/指针捕获事件
/// 接入与运行时挂载不在本原语内。
///
/// `on_scroll` 只在偏移**实际变化**时触发（用户滚动、程序化滚动或程序化动画步进），可节流但最后
/// 一次触发后 `state.offset()` 等于最终偏移；消息入队由运行时完成，本类型不执行回调。
pub struct ScrollArea<M: Clone + 'static> {
    // 父层持有的共享滚动句柄（布局时写回视口/内容尺寸与轴；on_scroll 与运行时共用同一份偏移）。
    state: ScrollState,
    // 滚动轴（默认纵向）。
    axis: ScrollAxis,
    // 滚动条显示策略（默认 Auto）。
    scrollbar: ScrollBarVisibility,
    // 视口宽度规则（默认 Fill(1)）。
    width: SizeRule,
    // 视口高度规则（默认 Fill(1)）。
    height: SizeRule,
    // 可选的 on_scroll 回调消息（运行时在偏移实际变化且通过节流时克隆入队）。
    on_scroll: Option<M>,
    // 内容槽（0 或 1 个；缺失时静态诊断「ScrollArea 缺少内容」）。
    child: Option<Element<M>>,
}

impl<M: Clone + 'static> ScrollArea<M> {
    /// 用父层持有的滚动句柄创建滚动视口：默认纵向轴、滚动条 `Auto`、宽高 `Fill(1)`、无 `on_scroll`、
    /// 尚未给出内容（静态校验会报「ScrollArea 缺少内容」）。
    #[must_use]
    pub fn new(state: ScrollState) -> Self {
        Self {
            state,
            axis: ScrollAxis::Vertical,
            scrollbar: ScrollBarVisibility::Auto,
            width: SizeRule::fill(FillWeight::ONE),
            height: SizeRule::fill(FillWeight::ONE),
            on_scroll: None,
            child: None,
        }
    }

    /// 滚动轴（默认 [`ScrollAxis::Vertical`]）；布局时写入共享 [`ScrollState`]，非活动轴的偏移与最大
    /// 范围恒为 0（横向/纵向分别判断，一个轴不能滚不妨碍另一个轴）。
    #[must_use]
    pub fn axis(mut self, axis: ScrollAxis) -> Self {
        self.axis = axis;
        self
    }

    /// 滚动条显示策略（默认 [`ScrollBarVisibility::Auto`]）。`Hidden` 只隐藏视觉滚动条，滚轮/键盘/
    /// 程序化滚动仍然有效；`Always` 恒显示；`Auto` 由运行时按活动与 `ScrollbarFade` 控制。
    #[must_use]
    pub fn scrollbar(mut self, visibility: ScrollBarVisibility) -> Self {
        self.scrollbar = visibility;
        self
    }

    /// 视口宽度规则（默认 `Fill(1)`）。`Fill` 在父轴没有确定可用空间时由布局报告
    /// `Overflow.unbounded_fill` 诊断（不静默猜尺寸）；`Hug` 对滚动视口按 Box 的零内容 Hug 规则
    /// （0 尺寸，受父约束下限夹取）——滚动视口应使用 `Fixed` 或 `Fill`。
    #[must_use]
    pub fn width(mut self, rule: SizeRule) -> Self {
        self.width = rule;
        self
    }

    /// 视口高度规则（默认 `Fill(1)`）；语义同 [`width`](Self::width)。
    #[must_use]
    pub fn height(mut self, rule: SizeRule) -> Self {
        self.height = rule;
        self
    }

    /// 绑定 `on_scroll` 消息（可选；`M: Clone` 由运行时克隆入队）。偏移实际变化时由运行时按节流规则
    /// 触发：一帧至多一次，可叠加时间窗口；最后一次触发后 `state.offset()` 等于最终偏移。
    #[must_use]
    pub fn on_scroll(mut self, message: M) -> Self {
        self.on_scroll = Some(message);
        self
    }

    /// 内容槽（必填，接受任何 `Into<Element<M>>`：`Box`/`Text`/嵌套 `ScrollArea` 等元素）；缺失时
    /// `Element::validate()` 的第一条诊断是「ScrollArea 缺少内容」。
    #[must_use]
    pub fn child(mut self, child: impl Into<Element<M>>) -> Self {
        self.child = Some(child.into());
        self
    }

    /// crate 内：转成元素节点（`From<ScrollArea<M>> for Element<M>` 与运行时共用）。
    pub(crate) fn into_node(self) -> ScrollNode<M> {
        let children = self.child.into_iter().collect();
        ScrollNode {
            state: self.state,
            axis: self.axis,
            scrollbar: self.scrollbar,
            width: self.width,
            height: self.height,
            on_scroll: self.on_scroll,
            children,
        }
    }
}

impl<M: Clone + 'static> From<ScrollArea<M>> for Element<M> {
    /// 把滚动视口原语嵌入元素树：产出 `ScrollNode`；`children()` 返回内容元素（最多一个），缺失内容时
    /// `diagnostic()` 为「ScrollArea 缺少内容」并可被 `Element::validate()` 捕获。
    fn from(area: ScrollArea<M>) -> Self {
        Self::from_node(area.into_node())
    }
}

/// 滚动视口的元素节点（crate 私有；`ElementNode::kind() = "scroll"`）。
///
/// 运行时/适配层通过 [`Element::as_scroll`] 取得本节点，读取共享 `ScrollState`、轴、滚动条策略、
/// 宽高规则、`on_scroll` 消息与内容元素，并调用 `crate::scroll_wiring` 的布局/几何/输入/on_scroll/
/// 虚拟化协议。本模块不在节点里保存布局缓存：几何由 `scroll_wiring::scroll_geometry` 每帧从共享
/// `ScrollState` 与已排布的视口矩形计算。
pub(crate) struct ScrollNode<M: Clone + 'static> {
    // 父层持有的共享滚动句柄。
    state: ScrollState,
    // 滚动轴。
    axis: ScrollAxis,
    // 滚动条显示策略。
    scrollbar: ScrollBarVisibility,
    // 视口宽度规则。
    width: SizeRule,
    // 视口高度规则。
    height: SizeRule,
    // 可选的 on_scroll 回调消息。
    on_scroll: Option<M>,
    // 内容元素（0 或 1 个）。
    children: Vec<Element<M>>,
}

impl<M: Clone + 'static> ScrollNode<M> {
    /// 父层持有的共享滚动句柄。
    pub(crate) fn state(&self) -> &ScrollState {
        &self.state
    }

    /// 滚动轴。
    pub(crate) fn axis(&self) -> ScrollAxis {
        self.axis
    }

    /// 滚动条显示策略（运行时按此与 `scrollbar_presence` 决定绘制/命中；运行时接线消费）。
    pub(crate) fn scrollbar(&self) -> ScrollBarVisibility {
        self.scrollbar
    }

    /// 视口宽度规则。
    pub(crate) fn width(&self) -> SizeRule {
        self.width
    }

    /// 视口高度规则。
    pub(crate) fn height(&self) -> SizeRule {
        self.height
    }

    /// 可选的 `on_scroll` 消息（运行时克隆入队；`M: Clone`；运行时接线消费）。
    pub(crate) fn on_scroll(&self) -> Option<&M> {
        self.on_scroll.as_ref()
    }

    /// 内容元素（缺失时 `None`；有效树在挂载前已通过静态校验）。
    pub(crate) fn content(&self) -> Option<&Element<M>> {
        self.children.first()
    }
}

impl<M: Clone + 'static> ElementNode<M> for ScrollNode<M> {
    /// 缺少内容槽时返回静态诊断「ScrollArea 缺少内容」（节点自身先于子元素校验）。
    fn diagnostic(&self) -> Option<String> {
        self.children
            .is_empty()
            .then(|| "ScrollArea 缺少内容".to_owned())
    }

    /// 逻辑子元素：内容元素（按声明顺序；缺失时为空）。
    fn children(&self) -> &[Element<M>] {
        &self.children
    }

    /// 类型擦除：运行时按 `ScrollNode<M>` 下转型分派（或经 `Element::as_scroll`）。
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    /// 节点类别短名：`"scroll"`。
    fn kind(&self) -> &'static str {
        "scroll"
    }
}

impl<M: Clone + 'static> Element<M> {
    /// crate 内：只读访问滚动视口节点（非 `ScrollArea` 元素返回 `None`）；运行时按节点类别分派用，
    /// 与 `as_box`/`as_text` 对称。
    pub(crate) fn as_scroll(&self) -> Option<&ScrollNode<M>> {
        self.node().as_any().downcast_ref::<ScrollNode<M>>()
    }
}
