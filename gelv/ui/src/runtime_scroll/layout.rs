//! 滚动挂载与布局：`ScrollViewportLayout` 子项布局、laid 树平移裁剪、`ScrollMount` 元数据、占位盒与滚动条绘制层 `ScrollBarLayer`。

use std::sync::Arc;

use crate::box_model::{Box as LayoutBox, ChildLayout, ChildMeasure, Constraints, LaidOutBox};
use crate::contract::LayoutContext;
use crate::focus;
use crate::geometry::{Point, Rect, Size};
use crate::overlays::OverlayKey;
use crate::scroll::{
    ScrollAxis, ScrollBarGeometry, ScrollBarPresence, ScrollBarVisibility, ScrollNode, ScrollState,
};
use crate::scroll_wiring::{ScrollGeometry, layout_box_content};

// ===== 滚动挂载与布局（新运行时架构）：占位盒的自定义子项布局 + 挂载元数据 + 滚动条绘制数据 =====

/// 滚动视口占位盒的子项布局（[`ChildLayout`]，由 `ScrollArea` lowering 挂在占位 Box 上）。
///
/// - `measure` 报空：占位盒尺寸只由它自己的宽高规则决定（与 `measure_scroll_area` 的视口盒同一套规则），
///   内容不参与外层 Box 的自动尺寸；
/// - `arrange` 是滚动布局的唯一入口：内容（占位盒的唯一子项 `children[0]`）按 `scroll_wiring::content_constraints`
///   测量/排布（滚动轴无界、非滚动轴为视口），把轴/显隐策略/视口/内容经 `set_axis` +
///   `set_scrollbar_visibility` + `set_metrics` 写回共享句柄（偏移由模型夹取），再把内容 laid 子树平移到
///   `视口原点 − 偏移`、裁到占位盒的有效可见区域（祖先裁剪 ∩ 视口）后作为占位盒的子项返回。
///
/// 因此滚动内容里的交互目标、文本项与命中路径与主布局留在同一棵 laid 树上：路径（含占位盒下的内容
/// 子项）与坐标/裁剪自然对齐，视口外（被裁掉）的内容不绘制、不命中。
pub(crate) struct ScrollViewportLayout {
    state: ScrollState,
    axis: ScrollAxis,
    scrollbar: ScrollBarVisibility,
}

impl ScrollViewportLayout {
    /// 由共享句柄、滚动轴与滚动条显示策略构造（占位盒 lowering 时调用）。
    #[must_use]
    pub(crate) fn new(
        state: ScrollState,
        axis: ScrollAxis,
        scrollbar: ScrollBarVisibility,
    ) -> Self {
        Self {
            state,
            axis,
            scrollbar,
        }
    }
}

impl ChildLayout for ScrollViewportLayout {
    fn measure(
        &self,
        _children: &[LayoutBox],
        _content: Constraints,
        _ctx: &LayoutContext<'_>,
    ) -> ChildMeasure {
        ChildMeasure::default()
    }

    fn arrange(
        &self,
        children: &[LayoutBox],
        content_box: Rect,
        inherited_clip: Option<Rect>,
        ctx: &LayoutContext<'_>,
    ) -> Vec<LaidOutBox> {
        let viewport = Size::new(
            finite_nonneg(content_box.size.width),
            finite_nonneg(content_box.size.height),
        );
        self.state.set_axis(self.axis);
        self.state.set_scrollbar_visibility(self.scrollbar);
        let Some(content) = children.first() else {
            // 缺失内容（静态校验先拦截）：视口/内容写回后不产生子项。
            self.state.set_metrics(
                viewport,
                Size::new(
                    if self.axis.scrolls_horizontal() {
                        0.0
                    } else {
                        viewport.width
                    },
                    if self.axis.scrolls_vertical() {
                        0.0
                    } else {
                        viewport.height
                    },
                ),
            );
            return Vec::new();
        };
        // 内容在内容坐标里布局（从 (0,0) 起，滚动轴自然尺寸）：Box 与嵌套 ScrollArea 同一路径递归。
        let mut laid = layout_box_content(content, ctx.theme(), self.axis, viewport);
        let natural = Size::new(
            finite_nonneg(laid.geometry.border_box.size.width),
            finite_nonneg(laid.geometry.border_box.size.height),
        );
        // 内容尺寸：滚动轴取自然尺寸、非滚动轴取视口尺寸（与 `scroll_wiring::measure_scroll_area` 一致）。
        let content_size = Size::new(
            if self.axis.scrolls_horizontal() {
                natural.width
            } else {
                viewport.width
            },
            if self.axis.scrolls_vertical() {
                natural.height
            } else {
                viewport.height
            },
        );
        self.state.set_metrics(viewport, content_size);
        let offset = self.state.offset();
        let delta = Point::new(
            finite_coord(content_box.origin.x - offset.x),
            finite_coord(content_box.origin.y - offset.y),
        );
        translate_and_clip_laid(&mut laid, delta, inherited_clip);
        vec![laid]
    }
}

/// 把内容 laid 子树从内容坐标平移到窗口坐标（加 `delta` = 视口原点 − 偏移），并裁到 `clip`（占位盒的
/// 有效可见区域 = 祖先裁剪 ∩ 视口）：所有几何矩形平移、`baseline` 同步平移；`effective_clip` 与 `clip`
/// 求交；`hit_rect` 再与新的有效裁剪求交（被视口/祖先裁掉的滚动内容不命中）。子项沿用同一 `clip`。
pub(crate) fn translate_and_clip_laid(node: &mut LaidOutBox, delta: Point, clip: Option<Rect>) {
    let shift = |rect: Rect| -> Rect {
        Rect::new(
            finite_coord(rect.origin.x + delta.x),
            finite_coord(rect.origin.y + delta.y),
            finite_nonneg(rect.size.width),
            finite_nonneg(rect.size.height),
        )
    };
    node.geometry.border_box = shift(node.geometry.border_box);
    node.geometry.padding_box = shift(node.geometry.padding_box);
    node.geometry.content_box = shift(node.geometry.content_box);
    node.geometry.clip_rect = node.geometry.clip_rect.map(shift);
    node.geometry.effective_clip = node.geometry.effective_clip.map(shift);
    node.geometry.hit_rect = shift(node.geometry.hit_rect);
    node.geometry.baseline = finite_coord(node.geometry.baseline + delta.y);
    let effective = match (node.geometry.effective_clip, clip) {
        (Some(own), Some(outer)) => {
            Some(
                own.intersect(&outer)
                    .unwrap_or(Rect::new(own.origin.x, own.origin.y, 0.0, 0.0)),
            )
        }
        (Some(own), None) => Some(own),
        (None, Some(outer)) => Some(outer),
        (None, None) => None,
    };
    node.geometry.effective_clip = effective;
    if let Some(effective) = effective {
        let own = node.geometry.hit_rect;
        node.geometry.hit_rect =
            effective
                .intersect(&own)
                .unwrap_or(Rect::new(own.origin.x, own.origin.y, 0.0, 0.0));
    }
    for child in &mut node.children {
        translate_and_clip_laid(child, delta, clip);
    }
}

/// 有限非负长度；非有限或负值按 0。
fn finite_nonneg(value: f64) -> f64 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// 坐标清洗：NaN 按 0。
fn finite_coord(value: f64) -> f64 {
    if value.is_nan() { 0.0 } else { value }
}

/// 视口/裁剪矩形清洗（运行时从占位盒几何取矩形时用）：非负有限尺寸、NaN 原点归 0。
#[must_use]
pub(crate) fn sanitize_viewport(rect: Rect) -> Rect {
    Rect::new(
        finite_coord(rect.origin.x),
        finite_coord(rect.origin.y),
        finite_nonneg(rect.size.width),
        finite_nonneg(rect.size.height),
    )
}

/// 一个已挂载滚动区域的 lowering 元数据（crate 私有运行时协议）：共享句柄、滚动条策略、`on_scroll`
/// 回调模板与 lowered 树里的占位盒子项路径（经 Adaptive 方案位翻译成 laid 路径取视口矩形）。挂载顺序 =
/// lowering 预序（外层在前、内层在后）。
pub(crate) struct ScrollMount<M: Clone + 'static> {
    /// 父层持有的共享滚动句柄。
    pub(crate) state: ScrollState,
    /// 滚动条显示策略（帧快照；写回共享句柄由占位盒 `arrange` 做）。
    pub(crate) scrollbar: ScrollBarVisibility,
    /// `on_scroll` 回调消息模板（帧末有通知时运行时克隆入队）。
    pub(crate) on_scroll: Option<M>,
    /// 占位盒在 lowered Box 树里的子项索引路径（交互目标与文本项路径以它为前提）。
    pub(crate) box_path: Vec<usize>,
    /// 元素身份键（与 lowering 同一规则；基础树为元素路径，浮层内容内带 overlay:<key>/ 前缀；几何读回用）。
    pub(crate) key: String,
    /// 所属 laid 树：None 为基础树；Some(key) 为该浮层声明的内容 laid 树（焦点滚入/作用域归属按树匹配）。
    pub(crate) tree: Option<OverlayKey>,
    /// 滚动区域焦点目标所属焦点作用域（lowering 时最近的非 roving 作用域；基础树保持 None）。
    pub(crate) scope: Option<focus::ScopeId>,
    /// 滚动区域焦点目标的最近可聚焦祖先（lowering 的 `Pressable` 栈；用于焦点回退）。
    pub(crate) parent_focus: Option<focus::FocusId>,
}

impl<M: Clone + 'static> ScrollMount<M> {
    /// 由共享句柄、滚动条策略、可选 `on_scroll` 模板与占位盒路径直接构造挂载点（`VirtualList` 等复用滚动接线的
    /// 占位盒用：虚拟列表没有自己的 `on_scroll` 回调，滚动条固定 `Auto`）。
    #[must_use]
    pub(crate) fn from_parts(
        state: ScrollState,
        scrollbar: ScrollBarVisibility,
        on_scroll: Option<M>,
        box_path: &[usize],
    ) -> Self {
        Self {
            state,
            scrollbar,
            on_scroll,
            box_path: box_path.to_vec(),
            key: String::new(),
            tree: None,
            scope: None,
            parent_focus: None,
        }
    }

    /// 从 `ScrollArea` 节点与当前 lowering 的占位盒路径登记一个挂载点。
    #[must_use]
    pub(crate) fn new(node: &ScrollNode<M>, box_path: &[usize]) -> Self {
        Self {
            state: node.state().clone(),
            scrollbar: node.scrollbar(),
            on_scroll: node.on_scroll().cloned(),
            box_path: box_path.to_vec(),
            key: String::new(),
            tree: None,
            scope: None,
            parent_focus: None,
        }
    }

    /// 记录挂载点的元素身份键（浮层内容 lowering 传入带 overlay 前缀的键；基础树保持空串）。
    #[must_use]
    pub(crate) fn with_key(mut self, key: &str) -> Self {
        key.clone_into(&mut self.key);
        self
    }

    /// 记录挂载点所属的 laid 树（浮层内容 lowering 传 Some(浮层键)；基础树保持 None）。
    #[must_use]
    pub(crate) fn with_tree(mut self, tree: Option<OverlayKey>) -> Self {
        self.tree = tree;
        self
    }

    /// 记录滚动区域焦点目标所属的焦点作用域（浮层内容 lowering 传最近的浮层/组作用域）。
    #[must_use]
    pub(crate) fn with_scope(mut self, scope: Option<focus::ScopeId>) -> Self {
        self.scope = scope;
        self
    }

    /// 记录滚动区域焦点目标的最近可聚焦祖先（焦点移除后的回退目标）。
    #[must_use]
    pub(crate) fn with_parent_focus(mut self, parent: Option<focus::FocusId>) -> Self {
        self.parent_focus = parent;
        self
    }
}

/// 构造 `ScrollArea` 的占位盒（crate 内运行时协议，运行时 lowering 与挂载检查 hook 共用）：宽高规则与
/// 视口盒一致、`clip(true)`，`layout` 指向 [`ScrollViewportLayout`]，子项 = 内容 lowering 结果（若存在）。
#[must_use]
pub(crate) fn scroll_placeholder<M: Clone + 'static>(
    node: &ScrollNode<M>,
    content: Option<LayoutBox>,
) -> LayoutBox {
    let mut placeholder = LayoutBox::new()
        .width(node.width())
        .height(node.height())
        .clip(true);
    placeholder.layout = Some(Arc::new(ScrollViewportLayout::new(
        node.state().clone(),
        node.axis(),
        node.scrollbar(),
    )));
    if let Some(content) = content {
        placeholder.children.push(content);
    }
    placeholder
}

/// 一帧内一个滚动区域的滚动条绘制数据（窗口坐标几何 + 有效可见区域 + 当前显隐/透明度；预序外层在前）。
/// 运行时在布局后由挂载元数据与占位盒几何算出，适配层据此绘制滚动条 overlay 层（内容本体随主 laid 树
/// 绘制，不再单独出内容层）。
#[derive(Clone)]
pub(crate) struct ScrollBarLayer {
    /// 所属滚动区域的身份键（基础树为元素身份路径，如 `/1`；浮层内容内带 `overlay:<key>` 前缀）。
    pub(crate) key: String,
    /// 有效可见区域（视口与祖先可见区域的交集；与 `frame.visible_rect` 相同）。
    pub(crate) clip_rect: Rect,
    /// 本帧滚动区域几何（视口/内容/偏移/滚动条轨道与 thumb，窗口坐标）。
    pub(crate) geometry: ScrollGeometry,
    /// 滚动条当前显隐/透明度（`Auto` 按注入时钟、主题 token 与减少动态效果计算）。
    pub(crate) presence: ScrollBarPresence,
}

impl ScrollBarLayer {
    /// 本帧用于绘制的滚动条几何（窗口坐标；纵向在前、横向在后；不可滚动轴没有）。
    #[must_use]
    pub(crate) fn bars(&self) -> Vec<ScrollBarGeometry> {
        [self.geometry.vertical_bar, self.geometry.horizontal_bar]
            .into_iter()
            .flatten()
            .collect()
    }
}
