//! 滚动原语的 crate 内运行协议：`ScrollArea<M>` 的布局/几何/命中、滚动输入、`on_scroll` 节流与虚拟化运行钩子。
//!
//! 本模块是 `scroll` 模块的**crate 私有**接线层（不进公开 API），供运行时（m4-host-runtime，gpui-scout）
//! 与后续 M5 `VirtualList<K, M>` 组件壳消费。它不依赖 GPUI、不做绘制、不调用 OS 剪贴板、不调度帧；
//! 所有时间都是调用方传入的注入时钟时刻（`Duration`），所有尺寸都是逻辑单位 dp。
//!
//! # ScrollArea 的运行步骤（运行时协议）
//!
//! 1. **测量**（父布局对 `ScrollNode` 调用）：[`measure_scroll_area`] 把 `width`/`height` 规则按 Box
//!    核心协议求值得到视口盒尺寸（`Fill` 在父轴无确定可用空间时 `Overflow.unbounded_fill = true`，
//!    不静默猜尺寸；`Hug` 按零内容 Hug 规则为 0），再用 [`content_constraints`] 测量内容（滚动轴
//!    无界、非滚动轴固定为视口尺寸），并把视口/内容尺寸与轴**经唯一路径**写回共享 `ScrollState`
//!    （`set_axis` + `set_metrics`；偏移由模型夹取，内容缩短/视口变化时收敛到新最大偏移）。
//!    运行时通过回调提供任意 `Element<M>` 的测量；[`measure_scroll_content`] 是 `Box` 与嵌套
//!    `ScrollArea` 的内置辅助（其它节点由运行时元素布局层测量）。
//! 2. **排布**：父布局把视口盒放在最终位置 `viewport_rect`（`Rect`，dp）；内容元素在内容坐标系
//!    `(0, 0)` 起按 [`content_constraints`] 排布（`Box` 内容可用 [`layout_box_content`] 得到
//!    `LaidOutBox`）。滚动条是 overlay：不占内容布局、显隐与拖动都不改变视口/内容/内容宽度。
//! 3. **几何**：每帧（以及每次偏移变化后）用 [`scroll_geometry`] 从共享 `ScrollState` 与
//!    `viewport_rect` 计算 [`ScrollGeometry`]：视口/裁剪矩形、内容尺寸、最大/当前偏移、可滚动轴与
//!    overlay 滚动条的轨道/thumb（[`ScrollBarOverlaySpec`]）。
//! 4. **命中**：滚动条命中优先于内容——[`ScrollGeometry::scrollbar_hit`] /
//!    [`ScrollGeometry::press_scrollbar`] 命中滚动条时消费指针（不触发内容选择/点击）；
//!    [`ScrollGeometry::content_point`] 把视口坐标映射为内容坐标（滚动条上/视口外为 `None`）；
//!    [`ScrollGeometry::hit_test_content_box`] 把内容坐标交给 `LaidOutBox::hit_test` 并与视口裁剪
//!    合并。`Hidden` 滚动条不命中（指针落到内容），`Auto` 仅在 `scrollbar_presence` 可见时命中，
//!    不可滚动轴没有滚动条几何。
//! 5. **输入**：滚轮/触控板 → [`apply_wheel`]（逻辑像素→dp、嵌套滚动链、轴独立、不反弹、被消费的
//!    容器记一次滚动条活动）；键盘（焦点子系统交出**未被焦点控件消费**的 `focus::ScrollCommand`）→
//!    [`apply_key_scroll`]（只让第一个能改变偏移的容器消费；行步长 [`scroll_line_step_dp`] 取
//!    `type.body` 行高；Page 用该容器自身视口高度）；焦点滚入由运行时在焦点变化时调用
//!    `ScrollState::scroll_rect_into_view`（最小必要滚动，不做动画）；滚动条按下/拖动/松开 →
//!    [`ScrollGeometry::press_scrollbar`] / [`drag_scrollbar`] / [`release_scrollbar`]（指针捕获
//!    状态由运行时/指针模型持有；拖动可离开轨道/窗口继续追踪；锁定不移动；`consumes_pointer` 语义
//!    见 `ScrollBarPressOutcome`）；程序化滚动（`scroll_to`/`scroll_to_top`/`scroll_to_bottom`/
//!    `scroll_to_animated` + 每帧 `advance(now)`）与用户输入共用同一偏移。
//! 6. **滚动条显隐**：每次滚动输入/滚动条交互/偏移观察后调用 `ScrollState::note_scrollbar_activity(now)`
//!    （[`apply_wheel`]/[`apply_key_scroll`]/[`drag_scrollbar`]/[`release_scrollbar`] 与
//!    [`ScrollGeometry::press_scrollbar`] 已代记）；指针进入/离开用 `set_scrollbar_pointer_near`；
//!    淡出与透明度用 `ScrollState::scrollbar_presence(now, &tokens, reduced_motion)`；帧调度用
//!    `ScrollState::scrollbar_next_deadline(now, &tokens, reduced_motion)`（无任务时 `None`，不空转）。
//!    拖动期间恒显示；松开时 [`release_scrollbar`] 记活动，空闲后按 `ScrollbarFade` 淡出。
//! 7. **on_scroll**：运行时持有每个 `ScrollArea` 一个 [`ScrollNotifier`]。滚动输入/程序化滚动/动画
//!    步进后调用 [`ScrollNotifier::note_change`]；布局后若 `has_pending` 调 [`ScrollNotifier::sync`]；
//!    每帧末调用一次 [`ScrollNotifier::flush`]（帧节流，一帧至多一条；`window = Some(时长)` 时叠加
//!    时间节流）。返回 `Some(notification)` 且 `ScrollNode::on_scroll()` 为 `Some(message)` 时运行时
//!    克隆消息并入队；通知的 `offset` 始终等于发出时的 `state.offset()`，因此最后一次触发后
//!    `state.offset()` 等于最终偏移；`final_offset` 为真表示发出时没有进行中的程序化动画。
//!    纯布局导致的偏移收敛（未调用 `note_change`）不发 `on_scroll`。模型不发送消息/不执行回调。
//!
//! # 虚拟化运行协议（供运行时与 M5 `VirtualList<K, M>` 复用）
//!
//! - 数据与模型：`VirtualListState<K>`（`scroll` 模块）持有逻辑 key、固定/估计/实测高度、锚定、活动/
//!   选中/展开/固定项与**同一份** `ScrollState`；`scroll_state()` 返回同一句柄（与 `ScrollArea` 共用，
//!   不另建滚动实例）。`VirtualList` 的 `ScrollArea` 用 `ScrollArea::new(list.scroll_state())` 并保持
//!   纵向轴（模型只做纵向锚定/定位，内容宽 = 视口宽）。
//! - 每帧：运行时先 `list.set_viewport(viewport_rect.size)`（把视口/总高度写回共享 ScrollState），
//!   再用 [`virtual_list_geometry`] 取本帧几何（与 `ScrollArea` 同一套 `ScrollGeometry`：裁剪、滚动条
//!   overlay、命中与输入协议）；按 key/index 定位（`scroll_to_key`/`scroll_to_index`）后模型按
//!   `PendingCorrection` 先落估计位置，运行时对实现项测量并 `report_item_height`/`report_item_height_at`
//!   回填，目标实测后模型修正一次并 `Completed`（不反复抖动）；目标被删除/越界由模型明确取消。
//! - 实现与回收：运行时保存上一帧实现索引，调用 [`realization_delta`] 得到 `newly_realized`（只对这些
//!   索引调用 `item` 构建闭包，`key_at` 只对被实现索引调用）、`realized`（本帧保留/新建）与
//!   `recycled`（回收钩子清单：释放项元素、回调、短暂状态）。被实现集合 = 可见项 ± overscan + 固定项
//!   （活动项 `set_active_key`、焦点 `pin_key(Focus)`、IME 组字 `pin_key(Ime)`、浮层锚点
//!   `pin_key(OverlayAnchor)`）；选中/活动/展开按 key 保留，回收后重新实现时恢复。
//! - 语义：`list.semantics()` 给出 `VirtualListSemantics { total, active_index, selected_index, realized }`，
//!   `container()/item()/active()/selected()` 直接给 `semantics::Collection`（未实现项仍计入总数）；
//!   运行时把它挂到 List/ListItem 节点（`active_key`/`selected_key` 的索引跟随数据）。
//! - 尺寸失效：宽度/字体/样式/缩放变化后调用 `invalidate_measured_heights()`（回到估计并保持锚点），
//!   再对实现项重测回填；`report_item_height` 在 Fixed 模式下被忽略。
//!
//! # 与其它子系统的边界
//!
//! 本模块不实现：GPUI 绘制（滚动条外观/裁剪/光标）、GPUI 滚轮/键盘/指针捕获事件归一化、运行时挂载、
//! `on_scroll` 消息入队、`VirtualList<K, M>` 组件壳（M5 批 3）、语义树节点生成与 UIA 桥。滚动条颜色/
//! 颜色/圆角与绘制由适配层 `adapter/scroll.rs` 负责；[`ScrollBarOverlaySpec`] 的厚度/内缩取主题
//! `space.3`/`space.1`（基础主题 8dp/2dp），最小 thumb 长度取 `size.hit.min` token。

// 本模块是给运行时（m4-host-runtime）与 M5 VirtualList 组件壳的 crate 内运行协议：
// 当前切片（ScrollArea 原语）还没有 GPUI 接线消费方，生产路径的入口由单元测试与运行时任务调用；
// 这里统一放行 dead_code，待运行时接入后移除该 allow。
#![allow(dead_code)]

use std::time::Duration;

use crate::box_model::{
    Box as LayoutBox, Constraints, IntrinsicSize, LaidOutBox, MeasureResult, Overflow, arrange_box,
    measure_box,
};
use crate::contract::LayoutContext;
use crate::element::Element;
use crate::focus;
use crate::geometry::{Point, Rect, Size};
use crate::scroll::{
    RealizedItems, ScrollAxis, ScrollBarGeometry, ScrollBarOrientation, ScrollBarPart,
    ScrollBarPressOutcome, ScrollBarVisibility, ScrollCommand, ScrollKey, ScrollNode, ScrollState,
    VirtualListState, scroll_by_key, scroll_chain,
};
use crate::theme::Theme;
use crate::tokens;
use crate::typography::{TextRole, TextTone, resolve_text_style};

/// overlay 滚动条厚度在基础主题（`space.3` = 8dp）下的参考值：`from_theme` 从主题 token 解析，
/// 几何与命中只依赖 [`ScrollBarOverlaySpec`]；此常量仅作文档/测试对照。
pub(crate) const SCROLLBAR_OVERLAY_THICKNESS_DP: f64 = 8.0;

/// overlay 滚动条轨道内缩在基础主题（`space.1` = 2dp）下的参考值（`from_theme` 从主题 token 解析）。
pub(crate) const SCROLLBAR_OVERLAY_INSET_DP: f64 = 2.0;

/// 滚动条 overlay 规格（crate 内）：轨道厚度、距视口边缘内缩与最小可拖动 thumb 长度（dp）。
///
/// 外观（颜色/圆角/粗细 token 化）由适配层/后续外观任务负责；这里只服务纯几何与命中。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollBarOverlaySpec {
    /// 轨道厚度（dp，> 0 才有可命中的轨道）。
    pub(crate) thickness: f64,
    /// 轨道距视口边缘的内缩（dp）。
    pub(crate) inset: f64,
    /// 最小可拖动 thumb 长度（dp）。
    pub(crate) min_thumb_length: f64,
}

impl ScrollBarOverlaySpec {
    /// 从主题解析 overlay 规格：厚度取 `space.3`、内缩取 `space.1`（基础主题 8dp/2dp；高对比/缩放下
    /// 仍由主题几何驱动），最小可拖动 thumb 长度取 `size.hit.min` token（保证命中区不小于最小命中区）。
    /// 绘制外观（颜色/圆角/透明度）由适配层 `adapter/scroll.rs` 用颜色/圆角 token 负责。
    #[must_use]
    pub(crate) fn from_theme(theme: &Theme) -> Self {
        let snapshot = theme.snapshot();
        Self {
            thickness: snapshot.get(tokens::SPACE_3).dp(),
            inset: snapshot.get(tokens::SPACE_1).dp(),
            min_thumb_length: snapshot.get(tokens::HIT_MIN).dp(),
        }
    }
}

/// 非有限或负值归 0 的有限非负长度。
fn finite_nonneg(value: f64) -> f64 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// 坐标清洗：NaN 归 0，其余保留（无穷由几何构造方另行夹取/忽略）。
fn finite_coord(value: f64) -> f64 {
    if value.is_nan() { 0.0 } else { value }
}

/// 尺寸清洗：非有限或负值归 0。
fn sanitize_size(size: Size) -> Size {
    Size::new(finite_nonneg(size.width), finite_nonneg(size.height))
}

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
fn empty_measure() -> MeasureResult {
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

/// 滚动视口的最终几何（crate 内运行协议）：视口/裁剪矩形、内容尺寸、最大/当前偏移、可滚动轴与
/// overlay 滚动条几何（轨道/thumb）。
///
/// 由 [`scroll_geometry`]（`ScrollArea`）或 [`virtual_list_geometry`]（虚拟列表）从共享 `ScrollState`
/// 每帧计算；不缓存布局、不读文件、不依赖 GPUI。`ScrollArea` 无 border/padding，`border_box` 与
/// `viewport`（内容可见区域/有效裁剪）相同。滚动条是 overlay：其轨道在视口边缘内侧，不占内容布局，
/// 显隐（`Hidden`/`Auto`）不改变视口/内容/最大偏移。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ScrollGeometry {
    /// 当前滚动轴（与共享 `ScrollState` 一致）。
    pub(crate) axis: ScrollAxis,
    /// 视口盒 border box（dp；等于 [`viewport`](Self::viewport)）。
    pub(crate) border_box: Rect,
    /// 内容可见区域 / 有效裁剪矩形（dp）；命中与绘制共用这一份裁剪。
    pub(crate) viewport: Rect,
    /// 内容尺寸（dp）。
    pub(crate) content: Size,
    /// 最大偏移（dp；非活动轴为 0）。
    pub(crate) max_offset: Point,
    /// 当前偏移（dp；构造时的快照）。
    pub(crate) offset: Point,
    /// 横向是否可滚动（`max_offset.x > 0`）。
    pub(crate) scrollable_x: bool,
    /// 纵向是否可滚动（`max_offset.y > 0`）。
    pub(crate) scrollable_y: bool,
    /// 纵向 overlay 滚动条几何（可滚动时为 `Some`；`Hidden` 只是不绘制/不命中，几何仍在）。
    pub(crate) vertical_bar: Option<ScrollBarGeometry>,
    /// 横向 overlay 滚动条几何（可滚动时为 `Some`）。
    pub(crate) horizontal_bar: Option<ScrollBarGeometry>,
}

/// 从共享 `ScrollState` 的当前指标构造几何：overlay 轨道贴视口右/下缘内缩 `inset`、厚度 `thickness`；
/// thumb 长度与位置复用 `ScrollState::scrollbar_geometry`（视口/内容占比、最小可拖长度、偏移映射）。
fn geometry_from_state(
    viewport_rect: Rect,
    state: &ScrollState,
    overlay: &ScrollBarOverlaySpec,
) -> ScrollGeometry {
    let origin_x = finite_coord(viewport_rect.origin.x);
    let origin_y = finite_coord(viewport_rect.origin.y);
    let width = finite_nonneg(viewport_rect.size.width);
    let height = finite_nonneg(viewport_rect.size.height);
    let viewport = Rect::new(origin_x, origin_y, width, height);
    let axis = state.axis();
    let content = state.content_size();
    let max_offset = state.max_offset();
    let offset = state.offset();
    let scrollable_x = max_offset.x > 0.0;
    let scrollable_y = max_offset.y > 0.0;
    let thickness = finite_nonneg(overlay.thickness);
    let inset = finite_nonneg(overlay.inset);
    let vertical_bar = if scrollable_y && thickness > 0.0 {
        let track = Rect::new(
            viewport.right() - inset - thickness,
            viewport.origin.y + inset,
            thickness,
            (height - 2.0 * inset).max(0.0),
        );
        state.scrollbar_geometry(
            ScrollBarOrientation::Vertical,
            track,
            overlay.min_thumb_length,
        )
    } else {
        None
    };
    let horizontal_bar = if scrollable_x && thickness > 0.0 {
        let track = Rect::new(
            viewport.origin.x + inset,
            viewport.bottom() - inset - thickness,
            (width - 2.0 * inset).max(0.0),
            thickness,
        );
        state.scrollbar_geometry(
            ScrollBarOrientation::Horizontal,
            track,
            overlay.min_thumb_length,
        )
    } else {
        None
    };
    ScrollGeometry {
        axis,
        border_box: viewport,
        viewport,
        content,
        max_offset,
        offset,
        scrollable_x,
        scrollable_y,
        vertical_bar,
        horizontal_bar,
    }
}

/// 计算 `ScrollArea` 的最终几何（布局把视口盒放在 `viewport_rect` 之后每帧调用）：读取节点共享的
/// `ScrollState` 的偏移/最大偏移/内容尺寸与 overlay 滚动条几何。`viewport_rect` 的尺寸应与
/// [`measure_scroll_area`] 返回的 `viewport` 一致（由父布局排布给出 origin）。
#[must_use]
pub(crate) fn scroll_geometry<M: Clone + 'static>(
    node: &ScrollNode<M>,
    viewport_rect: Rect,
    overlay: &ScrollBarOverlaySpec,
) -> ScrollGeometry {
    geometry_from_state(viewport_rect, node.state(), overlay)
}

/// 运行时用：从共享 `ScrollState` 与父布局给出的视口矩形构造几何（[`scroll_geometry`] 的句柄版本）。
/// 运行时挂载滚动区域后每帧调用：`viewport_rect` 是视口盒在调用方坐标系（窗口坐标）里的最终矩形，
/// 几何里的视口/滚动条矩形都按它定位（占位盒 `ScrollViewportLayout` 已把视口/内容写回句柄）。
#[must_use]
pub(crate) fn geometry_for_state(
    state: &ScrollState,
    viewport_rect: Rect,
    overlay: &ScrollBarOverlaySpec,
) -> ScrollGeometry {
    geometry_from_state(viewport_rect, state, overlay)
}

/// 计算虚拟列表的最终几何：先以 `viewport_rect.size` 调用 `list.set_viewport`（把视口与总高度写回
/// 共享 `ScrollState` 的唯一路径），再按与 `ScrollArea` 同一套规则构造 `ScrollGeometry`（内容 =
/// `(视口宽, total_height)`，仅纵向）。虚拟列表与 `ScrollArea` 共用同一份 `ScrollState` 时，几何与
/// 输入/滚动条协议完全一致。
#[must_use]
pub(crate) fn virtual_list_geometry<K: Clone + Eq + 'static>(
    list: &VirtualListState<K>,
    viewport_rect: Rect,
    overlay: &ScrollBarOverlaySpec,
) -> ScrollGeometry {
    list.set_viewport(Size::new(
        finite_nonneg(viewport_rect.size.width),
        finite_nonneg(viewport_rect.size.height),
    ));
    let state = list.scroll_state();
    geometry_from_state(viewport_rect, &state, overlay)
}

impl ScrollGeometry {
    /// 内容可见区域 / 有效裁剪矩形（dp）：绘制裁剪与命中测试共用。
    #[must_use]
    pub(crate) fn clip_rect(&self) -> Rect {
        self.viewport
    }

    /// 命中滚动条：先 thumb 后轨道（纵向优先于横向）；`Hidden` 不命中；`Auto` 仅在 `presence_visible`
    /// （`ScrollState::scrollbar_presence(...).visible`）时为真时命中；`Always` 命中。不可滚动轴没有
    /// 滚动条几何，自然不命中。返回命中的方向与部分（供指针接线决定捕获/翻页）。
    #[must_use]
    pub(crate) fn scrollbar_hit(
        &self,
        visibility: ScrollBarVisibility,
        presence_visible: bool,
        point: Point,
    ) -> Option<(ScrollBarOrientation, ScrollBarPart)> {
        let allowed = match visibility {
            ScrollBarVisibility::Hidden => false,
            ScrollBarVisibility::Always => true,
            ScrollBarVisibility::Auto => presence_visible,
        };
        if !allowed {
            return None;
        }
        let bars = [
            (ScrollBarOrientation::Vertical, self.vertical_bar.as_ref()),
            (
                ScrollBarOrientation::Horizontal,
                self.horizontal_bar.as_ref(),
            ),
        ];
        // thumb 优先于轨道（两轴都先看 thumb，再看轨道）。
        for (orientation, bar) in bars {
            if let Some(bar) = bar
                && bar.thumb.contains(point)
            {
                return Some((orientation, ScrollBarPart::Thumb));
            }
        }
        for (orientation, bar) in bars {
            if let Some(bar) = bar
                && bar.track.contains(point)
            {
                return Some((orientation, ScrollBarPart::Track));
            }
        }
        None
    }

    /// 滚动条命中优先于内容：点在视口裁剪内且不落在（当前可见的）滚动条上时，返回对应的**内容坐标**
    /// （`点 − 视口原点 + 当前偏移`）；点在滚动条上或视口外返回 `None`（滚动条/裁剪消费指针，不触发内容
    /// 选择/点击）。`Hidden` 或 `Auto` 不可见时滚动条不命中，指针落到内容。
    #[must_use]
    pub(crate) fn content_point(
        &self,
        visibility: ScrollBarVisibility,
        presence_visible: bool,
        point: Point,
    ) -> Option<Point> {
        if self
            .scrollbar_hit(visibility, presence_visible, point)
            .is_some()
        {
            return None;
        }
        if !self.viewport.contains(point) {
            return None;
        }
        Some(Point::new(
            point.x - self.viewport.origin.x + self.offset.x,
            point.y - self.viewport.origin.y + self.offset.y,
        ))
    }

    /// 在内容最终布局 `LaidOutBox` 上做命中：先按 [`content_point`](Self::content_point) 叠加滚动条
    /// 优先与视口裁剪，再把内容坐标交给 `LaidOutBox::hit_test`（与绘制共用最终几何与 Box 自身裁剪）。
    #[must_use]
    pub(crate) fn hit_test_content_box<'a>(
        &self,
        content: &'a LaidOutBox,
        visibility: ScrollBarVisibility,
        presence_visible: bool,
        point: Point,
    ) -> Option<&'a LaidOutBox> {
        let content_point = self.content_point(visibility, presence_visible, point)?;
        content.hit_test(content_point)
    }

    /// 处理滚动条上的指针按下：命中的滚动条（thumb → 开始拖动；轨道 → 按页）调用
    /// `ScrollState::scrollbar_press`；`ThumbDragStarted`/`TrackPage` 记一次滚动条活动（`now`）；
    /// 锁定 → `Ignored`（消费指针、不滚动）；不可见/不可滚动/轨道外 → `Outside`（指针交给内容或忽略）。
    /// 非 `Outside` 结果都消费指针（`ScrollBarPressOutcome::consumes_pointer`），不得转给内容选择/点击；
    /// 指针捕获由运行时/指针模型在此结果上保持，拖动期间用 [`drag_scrollbar`] 继续、[`release_scrollbar`] 释放。
    #[must_use]
    pub(crate) fn press_scrollbar(
        &self,
        state: &ScrollState,
        visibility: ScrollBarVisibility,
        presence_visible: bool,
        point: Point,
        now: Duration,
    ) -> ScrollBarPressOutcome {
        let Some((orientation, _)) = self.scrollbar_hit(visibility, presence_visible, point) else {
            return ScrollBarPressOutcome::Outside;
        };
        let bar = match orientation {
            ScrollBarOrientation::Vertical => self.vertical_bar.as_ref(),
            ScrollBarOrientation::Horizontal => self.horizontal_bar.as_ref(),
        };
        let Some(bar) = bar else {
            return ScrollBarPressOutcome::Outside;
        };
        let outcome = state.scrollbar_press(bar, point);
        match outcome {
            ScrollBarPressOutcome::ThumbDragStarted | ScrollBarPressOutcome::TrackPage { .. } => {
                state.note_scrollbar_activity(now);
            }
            ScrollBarPressOutcome::Outside | ScrollBarPressOutcome::Ignored => {}
        }
        outcome
    }
}

/// 滚动条拖动（指针已捕获，可离开轨道/窗口继续）：继续把指针位置映射到该轴偏移并夹取；拖动期间
/// 恒显示（记一次滚动条活动，`now`）；没有进行中的拖动（或锁定/轴不可滚动导致不移动）时返回 `false`。
/// 指针捕获状态由运行时/指针模型持有（`is_dragging_scrollbar` 只是滚动条模型里的拖动几何状态）。
#[must_use]
pub(crate) fn drag_scrollbar(state: &ScrollState, point: Point, now: Duration) -> bool {
    if !state.is_dragging_scrollbar() {
        return false;
    }
    state.note_scrollbar_activity(now);
    state.scrollbar_drag_to(point)
}

/// 松开滚动条拖动（释放指针捕获）；松开后记一次滚动条活动（让 `ScrollbarFade` 重新计空闲）。返回之前
/// 是否在拖动（未在拖动时不记活动）。
#[must_use]
pub(crate) fn release_scrollbar(state: &ScrollState, now: Duration) -> bool {
    let released = state.scrollbar_release();
    if released {
        state.note_scrollbar_activity(now);
    }
    released
}

/// 滚轮/触控板增量（逻辑像素）换算为 dp：`dp = logical_px / app_scale`。GPUI `ScrollEvent` 的 delta
/// 是逻辑像素（= dp × 应用缩放，见适配层输入脚本的 `dy × app_scale`）；`app_scale` 非有限或 ≤ 0 时
/// 按 1 处理，非有限分量按 0。正负约定：增量直接加到偏移上（`+y` 使内容视口向下移动、`offset.y`
/// 增大即查看更下方内容；`+x` 向右）；适配层先把平台滚轮/触控板方向归一化到这个约定。
#[must_use]
pub(crate) fn wheel_delta_dp(logical_pixels: Point, app_scale: f32) -> Point {
    let scale = if app_scale.is_finite() && app_scale > 0.0 {
        f64::from(app_scale)
    } else {
        1.0
    };
    let x = if logical_pixels.x.is_finite() {
        logical_pixels.x / scale
    } else {
        0.0
    };
    let y = if logical_pixels.y.is_finite() {
        logical_pixels.y / scale
    } else {
        0.0
    };
    Point::new(x, y)
}

/// 键盘滚动行步长（dp）：取正文字体角色的行高（`type.body.line_height`，经
/// `typography::resolve_text_style` 读取真实主题 token，不硬编码）。
#[must_use]
pub(crate) fn scroll_line_step_dp(theme: &Theme) -> f64 {
    finite_nonneg(resolve_text_style(theme, TextRole::Body, TextTone::Primary).line_height)
}

/// 滚轮/触控板输入（crate 内统一路径）：逻辑像素→dp 后交给嵌套滚动链
/// [`scroll_chain`](crate::scroll::scroll_chain)（`states[0]` 最内层先滚，到边界把剩余量传外层；
/// 横纵轴独立；锁定/不参与链的容器被跳过；不反弹；不活动轴的分量作为剩余量返回——即“按 axis：
/// 不活动轴被忽略”）。偏移实际变化的容器各记一次滚动条活动（`now` 注入时钟）。返回未消费的剩余 dp
/// （交给更外层/窗口或丢弃）。
#[must_use]
pub(crate) fn apply_wheel(
    states: &[ScrollState],
    logical_pixels: Point,
    app_scale: f32,
    now: Duration,
) -> Point {
    let delta = wheel_delta_dp(logical_pixels, app_scale);
    let before: Vec<Point> = states.iter().map(ScrollState::offset).collect();
    let leftover = scroll_chain(states, delta);
    for (state, before) in states.iter().zip(before) {
        if state.offset() != before {
            state.note_scrollbar_activity(now);
        }
    }
    leftover
}

/// `focus::ScrollCommand` → 滚动模型的 [`ScrollKey`]（方向键/PageUp/PageDown/Home/End 一一对应）。
#[must_use]
pub(crate) fn scroll_key_for_focus(command: focus::ScrollCommand) -> ScrollKey {
    match command {
        focus::ScrollCommand::LineUp => ScrollKey::ArrowUp,
        focus::ScrollCommand::LineDown => ScrollKey::ArrowDown,
        focus::ScrollCommand::LineLeft => ScrollKey::ArrowLeft,
        focus::ScrollCommand::LineRight => ScrollKey::ArrowRight,
        focus::ScrollCommand::PageUp => ScrollKey::PageUp,
        focus::ScrollCommand::PageDown => ScrollKey::PageDown,
        focus::ScrollCommand::Home => ScrollKey::Home,
        focus::ScrollCommand::End => ScrollKey::End,
    }
}

/// `focus::ScrollCommand` → 滚动模型统一命令 [`ScrollCommand`]（供 `ScrollState::apply_command`/
/// 单容器消费或运行时把焦点命令交给特定容器）。
#[must_use]
pub(crate) fn command_for_focus(command: focus::ScrollCommand) -> ScrollCommand {
    match command {
        focus::ScrollCommand::LineUp => ScrollCommand::LineUp,
        focus::ScrollCommand::LineDown => ScrollCommand::LineDown,
        focus::ScrollCommand::LineLeft => ScrollCommand::LineLeft,
        focus::ScrollCommand::LineRight => ScrollCommand::LineRight,
        focus::ScrollCommand::PageUp => ScrollCommand::PageUp,
        focus::ScrollCommand::PageDown => ScrollCommand::PageDown,
        focus::ScrollCommand::Home => ScrollCommand::Home,
        focus::ScrollCommand::End => ScrollCommand::End,
    }
}

/// 键盘滚动输入（crate 内统一路径）：`command` 是焦点子系统交出的**未被焦点控件消费**的
/// `focus::ScrollCommand`（focus-keyboard.md §3：方向键/Home/End/PageUp/PageDown 由焦点控件优先消费，
/// 未被消费的键才沿焦点/祖先关系交给滚动）；`states` 按“最近滚动祖先 → 更外层”排列。只让第一个能
/// 真正改变偏移的容器消费（`scroll_by_key`：不一次滚两个父容器；已到边界/轴不活动/锁定/不参与链跳过）；
/// 行步长 `line_step`（[`scroll_line_step_dp`]），Page 用各容器自身视口高度，Home/End 到纵向首尾。
/// 消费的容器记一次滚动条活动（`now`）。返回消费的 `states` 下标；没有容器能消费时 `None`。
#[must_use]
pub(crate) fn apply_key_scroll(
    states: &[ScrollState],
    command: focus::ScrollCommand,
    line_step: f64,
    now: Duration,
) -> Option<usize> {
    let key = scroll_key_for_focus(command);
    let consumed = scroll_by_key(states, key, line_step);
    if let Some(state) = consumed.and_then(|index| states.get(index)) {
        state.note_scrollbar_activity(now);
    }
    consumed
}

/// 一次 `on_scroll` 通知（纯值）：触发时的偏移与是否没有进行中的程序化动画。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollNotification {
    /// 触发时的偏移：始终等于发出时 `state.offset()`（节流只跳过中间值，最后一条必为最终偏移）。
    pub(crate) offset: Point,
    /// 发出时是否没有进行中的程序化动画（偏移已停在目标 = 最终值）；`false` 表示动画还会继续。
    pub(crate) final_offset: bool,
}

/// `on_scroll` 节流纯状态机（crate 内；不发送消息、不执行回调、不持有帧调度）：
///
/// - **触发条件**：偏移实际变化（用户滚动/程序化滚动/程序化动画步进）。运行时在这些输入或动画步进
///   之后调用 [`note_change`](Self::note_change)：偏移与上次已通知值不同则记 pending；回到已通知值
///   则撤销 pending。纯布局导致的偏移收敛（内容缩短/视口变化夹取）不调用 `note_change`，不触发；
///   若已有 pending，布局后调用 [`sync`](Self::sync) 把 pending 刷新为布局后的最终偏移（`flush` 也会先
///   做同样刷新）。
/// - **帧节流**：运行时每帧末调用一次 [`flush`](Self::flush)，一帧至多一条通知；`window = Some(时长)`
///   时叠加时间节流（距上次发出不足窗口则返回 `None` 并保留 pending，运行时按
///   [`next_deadline`](Self::next_deadline) 排下一帧/计时器，或仍每帧调用直到到期）。
/// - **最终值**：每次发出的 `offset` 都等于发出时 `state.offset()`，因此最后一次触发后
///   `state.offset()` 等于最终偏移；`final_offset = !state.is_animating()` 表示发出时是否已无
///   进行中的程序化动画。
/// - **消息入队**：`flush` 返回 `Some` 且 `ScrollNode::on_scroll()` 为 `Some(message)` 时，运行时克隆
///   消息并入队（同一帧至多一条）；本模型不接触消息类型 `M`。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ScrollNotifier {
    // 上次已通知（或基线对齐）的偏移。
    emitted: Point,
    // 待通知的最新偏移；None 表示自上次通知以来没有实际变化。
    pending: Option<Point>,
    // 上次发出通知的注入时间（时间节流窗口用）。
    last_emit_at: Option<Duration>,
}

impl ScrollNotifier {
    /// 以当前偏移为基线创建（挂载/首次布局后调用；不触发通知）。
    #[must_use]
    pub(crate) fn new(initial_offset: Point) -> Self {
        Self {
            emitted: initial_offset,
            pending: None,
            last_emit_at: None,
        }
    }

    /// 记录一次滚动输入/程序化滚动/动画步进后的偏移变化：与上次已通知偏移不同则 pending；回到
    /// 已通知值则撤销 pending（本次不触发）。
    pub(crate) fn note_change(&mut self, state: &ScrollState) {
        let offset = state.offset();
        self.pending = (offset != self.emitted).then_some(offset);
    }

    /// 布局/视口变化后同步基线：已有 pending 则把待通知偏移刷新为当前偏移（布局夹取后的最终值）；
    /// 没有 pending 则把基线对齐到当前偏移（纯布局收敛不产生通知）。节流时间记录保留。
    pub(crate) fn sync(&mut self, state: &ScrollState) {
        let offset = state.offset();
        if self.pending.is_some() {
            self.pending = (offset != self.emitted).then_some(offset);
        } else {
            self.emitted = offset;
        }
    }

    /// 帧末决定是否发 `on_scroll`：先把 pending 刷新到当前偏移；无 pending 返回 `None`；设了时间窗口
    /// 且距上次发出不足窗口返回 `None`（保留 pending，等待 [`next_deadline`](Self::next_deadline)）；
    /// 否则清 pending、记录已通知偏移与注入时刻，返回 [`ScrollNotification`]（offset == 当前
    /// `state.offset()`；`final_offset = !state.is_animating()`）。
    #[must_use]
    pub(crate) fn flush(
        &mut self,
        state: &ScrollState,
        now: Duration,
        window: Option<Duration>,
    ) -> Option<ScrollNotification> {
        self.sync(state);
        let offset = self.pending?;
        if let Some(window) = window
            && let Some(last) = self.last_emit_at
            && now.saturating_sub(last) < window
        {
            return None;
        }
        self.pending = None;
        self.emitted = offset;
        self.last_emit_at = Some(now);
        Some(ScrollNotification {
            offset,
            final_offset: !state.is_animating(),
        })
    }

    /// 是否还有待通知的偏移变化（运行时据此请求下一帧/计时器）。
    #[must_use]
    pub(crate) fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// 当前待通知的偏移（测试/诊断；`None` 表示没有待通知变化）。
    #[must_use]
    pub(crate) fn pending_offset(&self) -> Option<Point> {
        self.pending
    }

    /// 上次已通知（或基线对齐）的偏移。
    #[must_use]
    pub(crate) fn emitted_offset(&self) -> Point {
        self.emitted
    }

    /// 最早需要再调用 [`flush`](Self::flush) 的注入时间：没有待通知返回 `None`；有 pending 且设了
    /// 时间窗口、距上次发出不足窗口时返回窗口结束时刻（`last_emit_at + window`）；否则返回 `now`
    /// （下一帧即可发）。运行时取所有滚动条淡出 deadline 与本值的较早者参与帧调度，空闲时不请求帧。
    #[must_use]
    pub(crate) fn next_deadline(
        &self,
        now: Duration,
        window: Option<Duration>,
    ) -> Option<Duration> {
        self.pending?;
        if let Some(window) = window
            && let Some(last) = self.last_emit_at
            && let Some(due) = last.checked_add(window)
            && now < due
        {
            return Some(due);
        }
        Some(now)
    }
}

/// 虚拟列表一帧的实现集合变化（crate 内运行协议）：`realized` 本帧应实现的索引；`newly_realized`
/// 上一帧未实现、本帧需要调用 `item` 构建闭包（并只对这些索引调用 `key_at`）的索引；`recycled`
/// 上一帧实现、本帧不再实现、需要释放项元素/回调/短暂状态的索引（回收钩子清单）。`realized − newly`
/// 即保留项（复用已有元素，不重建）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VirtualRealizationDelta {
    /// 本帧被实现的索引（升序去重；= `RealizedItems::indices()`：可见 ± overscan + 固定项）。
    pub(crate) realized: Vec<usize>,
    /// 上一帧未实现、本帧需要新建（调用 `item` 闭包）的索引。
    pub(crate) newly_realized: Vec<usize>,
    /// 上一帧实现、本帧不再实现（被回收，释放元素/回调）的索引（升序去重）。
    pub(crate) recycled: Vec<usize>,
}

/// 计算实现集合变化：`previous` 是运行时保存的上一帧实现索引（首次传空切片），`current` 是
/// `list.realized()`（可见 ± overscan + 固定项）。运行时只对 `newly_realized` 调用 `item` 构建闭包
/// （`key_at` 只对被实现索引调用；未实现项只保留逻辑元数据，不创建昂贵资源）；`recycled` 是释放
/// 钩子清单；其余保留。`previous` 不需要排序，本函数输出总是升序去重。
#[must_use]
pub(crate) fn realization_delta(
    previous: &[usize],
    current: &RealizedItems,
) -> VirtualRealizationDelta {
    let realized = current.indices();
    let newly_realized: Vec<usize> = realized
        .iter()
        .copied()
        .filter(|index| !previous.contains(index))
        .collect();
    let mut recycled: Vec<usize> = previous
        .iter()
        .copied()
        .filter(|index| !realized.contains(index))
        .collect();
    recycled.sort_unstable();
    recycled.dedup();
    VirtualRealizationDelta {
        realized,
        newly_realized,
        recycled,
    }
}

#[cfg(test)]
mod tests {
    //! 运行协议单元测试（纯 CPU，不打开窗口、不依赖 GPUI / test-support 特性）：
    //! `ScrollArea` 默认值与节点访问器、视口/内容测量与无界轴诊断、`ScrollGeometry` 与滚动条 overlay
    //! 命中/裁剪、偏移收敛、嵌套滚动链、滚轮与键盘输入、滚动条按下/拖动/按页/释放/锁定、
    //! `on_scroll` 节流与最终值、字体行高步长、滚动条淡出 deadline、虚拟化实现/回收/定位/语义与
    //! 共享 `ScrollState`。

    #![allow(clippy::float_cmp, clippy::too_many_lines)]

    use std::path::Path;
    use std::sync::Arc;

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

    use super::*;
    use crate::box_model::{FillWeight, SizeRule};
    use crate::motion::{ReducedMotion, StandardTransition, TransitionTokens};
    use crate::scroll::{
        FixedItemKind, ScrollAlign, ScrollArea, ScrollRequestStatus, VirtualItemHeight,
    };

    /// 真实仓库主题（与 state.rs 单元测试同一路径，不依赖 test-support 特性）。
    fn theme() -> Theme {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
        Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
    }

    /// 浮点近似断言。
    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "expected {expected}, got {actual}"
        );
    }

    /// 毫秒时间点。
    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    /// 确定父约束：宽 `width`、高 `height` 的有限可用空间。
    fn fixed(width: f64, height: f64) -> Constraints {
        Constraints {
            min_width: 0.0,
            max_width: width,
            min_height: 0.0,
            max_height: height,
            available_width: width,
            available_height: height,
        }
    }

    /// 父轴无确定可用空间（两轴都无界）的约束。
    fn unbounded() -> Constraints {
        Constraints {
            min_width: 0.0,
            max_width: f64::INFINITY,
            min_height: 0.0,
            max_height: f64::INFINITY,
            available_width: f64::INFINITY,
            available_height: f64::INFINITY,
        }
    }

    /// 测试用内容测量：内置支持 Box 与嵌套 ScrollArea（其它节点按空测量回退；真实运行时必须提供
    /// 元素测量，这里的回退只服务叶子/夹具）。
    fn measure(element: &Element<()>, theme: &Theme, constraints: Constraints) -> MeasureResult {
        measure_scroll_content(element, theme, constraints).unwrap_or_else(empty_measure)
    }

    /// 用内置内容测量回调测量一个 `ScrollNode`。
    fn measure_area(
        node: &ScrollNode<()>,
        theme: &Theme,
        constraints: Constraints,
    ) -> ScrollMeasure {
        let mut callback =
            |element: &Element<()>, inner: Constraints| measure(element, theme, inner);
        measure_scroll_area(node, theme, constraints, &mut callback)
    }

    /// 纵向滚动状态：视口 `viewport`、内容 `content`（dp）。
    fn vertical_state(viewport: Size, content: Size) -> ScrollState {
        let state = ScrollState::new();
        state.set_axis(ScrollAxis::Vertical);
        state.set_metrics(viewport, content);
        state
    }

    /// 横向滚动状态：视口 `viewport`、内容 `content`（dp）。
    fn horizontal_state(viewport: Size, content: Size) -> ScrollState {
        let state = ScrollState::new();
        state.set_axis(ScrollAxis::Horizontal);
        state.set_metrics(viewport, content);
        state
    }

    /// 固定高度（`SPACE_4` = 12dp）的 100 项虚拟列表夹具（视口 300×60，overscan 2）。
    fn list_fixture(theme: &Theme) -> VirtualListState<u32> {
        let list: VirtualListState<u32> = VirtualListState::new();
        list.set_item_height(VirtualItemHeight::fixed(tokens::SPACE_4), theme);
        assert_eq!(list.set_keys(0..100), Ok(()));
        list.set_overscan(2);
        list.set_viewport(Size::new(300.0, 60.0));
        list
    }

    #[test]
    fn defaults_and_accessors_follow_contract() {
        // 默认：Vertical / Auto / Fill(1)/Fill(1)、无 on_scroll、无内容；缺内容是静态诊断。
        let state = ScrollState::new();
        let element: Element<()> = ScrollArea::new(state.clone()).into();
        let node = element.as_scroll().expect("ScrollArea 应产出 ScrollNode");
        assert_eq!(node.axis(), ScrollAxis::Vertical);
        assert_eq!(node.scrollbar(), ScrollBarVisibility::Auto);
        assert_eq!(node.width(), SizeRule::Fill(FillWeight::ONE));
        assert_eq!(node.height(), SizeRule::Fill(FillWeight::ONE));
        assert!(node.on_scroll().is_none());
        assert!(node.content().is_none());
        assert_eq!(
            element.validate().unwrap_err().message(),
            "ScrollArea 缺少内容"
        );

        // 链式可调项逐项反映到节点；内容槽成为唯一的逻辑子元素。
        let element: Element<()> = ScrollArea::new(state.clone())
            .axis(ScrollAxis::Both)
            .scrollbar(ScrollBarVisibility::Hidden)
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::hug())
            .on_scroll(())
            .child(LayoutBox::new())
            .into();
        let node = element.as_scroll().expect("scroll");
        assert_eq!(node.axis(), ScrollAxis::Both);
        assert_eq!(node.scrollbar(), ScrollBarVisibility::Hidden);
        assert_eq!(node.width(), SizeRule::Fixed(tokens::SPACE_10));
        assert_eq!(node.height(), SizeRule::Hug);
        assert_eq!(node.on_scroll(), Some(&()));
        assert!(node.content().is_some());
        assert!(element.validate().is_ok(), "有内容的 ScrollArea 不应有诊断");
        // 节点读到的句柄就是父层持有的那一份（共享偏移）：给句柄尺寸后滚动，节点立即可见。
        state.set_metrics(Size::new(10.0, 10.0), Size::new(10.0, 60.0));
        state.scroll_to(Point::new(0.0, 24.0));
        assert_eq!(node.state().offset(), Point::new(0.0, 24.0));
        // 非 Box/Scroll 的内容元素由运行时元素布局层测量，内置辅助返回 None。
        let other = Element::<()>::diagnostic("其它节点");
        assert!(measure_scroll_content(&other, &theme(), fixed(100.0, 100.0)).is_none());
    }

    #[test]
    fn vertical_measure_writes_state_and_builds_overlay_geometry() {
        let theme = theme();
        let overlay = ScrollBarOverlaySpec::from_theme(&theme);
        // 厚度/内缩取 space.3/space.1 token（基础主题 8dp/2dp），最小可拖长度取 HIT_MIN token（24dp）。
        approx(overlay.thickness, 8.0);
        approx(overlay.thickness, SCROLLBAR_OVERLAY_THICKNESS_DP);
        approx(
            overlay.thickness,
            theme.snapshot().get(tokens::SPACE_3).dp(),
        );
        approx(overlay.inset, 2.0);
        approx(overlay.inset, SCROLLBAR_OVERLAY_INSET_DP);
        approx(overlay.inset, theme.snapshot().get(tokens::SPACE_1).dp());
        approx(
            overlay.min_thumb_length,
            theme.snapshot().get(tokens::HIT_MIN).dp(),
        );
        approx(overlay.min_thumb_length, 24.0);

        let state = ScrollState::new();
        // 纵向：内容宽 = 视口宽（300，Fill 在固定轴确定），内容高无界测量（Box 固定 96dp）。
        let content = LayoutBox::new().height(SizeRule::fixed(tokens::SPACE_10));
        let element: Element<()> = ScrollArea::new(state.clone()).child(content).into();
        let node = element.as_scroll().expect("scroll");
        let measured = measure_area(node, &theme, fixed(300.0, 40.0));
        assert_eq!(measured.viewport, Size::new(300.0, 40.0));
        assert_eq!(measured.content, Size::new(300.0, 96.0));
        assert!(!measured.overflow.unbounded_fill);
        assert_eq!(measured.overflow.width, 0.0);
        assert_eq!(measured.overflow.height, 0.0);
        // 唯一路径写回共享句柄：轴、视口、内容、最大偏移。
        assert_eq!(state.axis(), ScrollAxis::Vertical);
        assert_eq!(state.viewport(), Size::new(300.0, 40.0));
        assert_eq!(state.content_size(), Size::new(300.0, 96.0));
        assert_eq!(state.max_offset(), Point::new(0.0, 56.0));

        // 几何：视口 rect 由父布局给出；overlay 轨道贴右缘内缩 2dp、厚 8dp；
        // thumb = 轨道 36 × 视口/内容 40/96 = 15 → 夹到 HIT_MIN 24；可移动余量 12。
        let viewport_rect = Rect::new(10.0, 20.0, 300.0, 40.0);
        let geometry = scroll_geometry(node, viewport_rect, &overlay);
        assert_eq!(geometry.axis, ScrollAxis::Vertical);
        assert_eq!(geometry.border_box, viewport_rect);
        assert_eq!(geometry.viewport, viewport_rect);
        assert_eq!(geometry.clip_rect(), viewport_rect);
        assert_eq!(geometry.content, Size::new(300.0, 96.0));
        assert_eq!(geometry.max_offset, Point::new(0.0, 56.0));
        assert_eq!(geometry.offset, Point::new(0.0, 0.0));
        assert!(geometry.scrollable_y);
        assert!(!geometry.scrollable_x);
        assert!(geometry.horizontal_bar.is_none(), "纵向容器没有横向滚动条");
        let bar = geometry.vertical_bar.expect("纵向可滚动应有滚动条");
        assert_eq!(bar.orientation, ScrollBarOrientation::Vertical);
        approx(bar.track.origin.x, 300.0); // 10 + 300 - 2 - 8
        approx(bar.track.origin.y, 22.0); // 20 + 2
        approx(bar.track.size.width, 8.0);
        approx(bar.track.size.height, 36.0); // 40 - 2 × 2
        approx(bar.track_length, 36.0);
        approx(bar.thumb.origin.x, 300.0);
        approx(bar.thumb.origin.y, 22.0);
        approx(bar.thumb.size.width, 8.0);
        approx(bar.thumb_length, 24.0);
        approx(bar.min_thumb_length, overlay.min_thumb_length);

        // 偏移后几何跟随：thumb 位置由偏移映射（余量 12、最大偏移 56）。
        state.scroll_to(Point::new(0.0, 28.0));
        let geometry = scroll_geometry(node, viewport_rect, &overlay);
        assert_eq!(geometry.offset, Point::new(0.0, 28.0));
        let bar = geometry.vertical_bar.expect("滚动条");
        approx(bar.thumb.origin.y, 22.0 + 0.5 * 12.0);
    }

    #[test]
    fn hit_testing_prefers_visible_scrollbar_and_clips_to_viewport() {
        let theme = theme();
        let overlay = ScrollBarOverlaySpec::from_theme(&theme);
        let state = ScrollState::new();
        state.set_axis(ScrollAxis::Vertical);
        state.set_metrics(Size::new(300.0, 40.0), Size::new(300.0, 96.0));
        let element: Element<()> = ScrollArea::new(state.clone())
            .child(LayoutBox::new().height(SizeRule::fixed(tokens::SPACE_10)))
            .into();
        let node = element.as_scroll().expect("scroll");
        let _ = measure_area(node, &theme, fixed(300.0, 40.0));
        let viewport_rect = Rect::new(10.0, 20.0, 300.0, 40.0);
        let geometry = scroll_geometry(node, viewport_rect, &overlay);
        assert_eq!(geometry.offset, Point::new(0.0, 0.0));

        // 内容 Box：96dp 高，含一个 16dp 高的子项（占顶部）——命中映射到内容坐标后落到子项。
        let content = LayoutBox::new()
            .height(SizeRule::fixed(tokens::SPACE_10))
            .child(
                LayoutBox::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fixed(tokens::SPACE_5)),
            );
        let laid = layout_box_content(
            &content,
            &theme,
            ScrollAxis::Vertical,
            Size::new(300.0, 40.0),
        );
        approx(laid.geometry.border_box.size.height, 96.0);
        approx(laid.geometry.border_box.size.width, 300.0);

        // 滚动条（thumb）优先于内容：点落在 thumb 上 → 内容映射与内容命中的都是 None。
        let thumb_point = Point::new(304.0, 30.0); // thumb 覆盖 x 300..308、y 22..46
        assert_eq!(
            geometry.scrollbar_hit(ScrollBarVisibility::Auto, true, thumb_point),
            Some((ScrollBarOrientation::Vertical, ScrollBarPart::Thumb))
        );
        assert_eq!(
            geometry.content_point(ScrollBarVisibility::Auto, true, thumb_point),
            None
        );
        assert!(
            geometry
                .hit_test_content_box(&laid, ScrollBarVisibility::Auto, true, thumb_point)
                .is_none()
        );

        // 内容点：视口内非滚动条 → 内容坐标（点 − 视口原点 + 偏移）→ 命中子项。
        let content_view_point = Point::new(12.0, 24.0); // 内容坐标 (2, 4)
        assert_eq!(
            geometry.content_point(ScrollBarVisibility::Auto, true, content_view_point),
            Some(Point::new(2.0, 4.0))
        );
        let hit = geometry
            .hit_test_content_box(&laid, ScrollBarVisibility::Auto, true, content_view_point)
            .expect("应命中内容子项");
        assert_eq!(
            hit.geometry.border_box, laid.children[0].geometry.border_box,
            "命中应落到内容子项（顶部 16dp 内）"
        );

        // 滚动 20dp：同一视口点映射到内容 y = 4 + 20 = 24，超出子项（0..16）→ 命中内容根盒。
        state.scroll_to(Point::new(0.0, 20.0));
        let geometry = scroll_geometry(node, viewport_rect, &overlay);
        assert_eq!(
            geometry.content_point(ScrollBarVisibility::Auto, true, content_view_point),
            Some(Point::new(2.0, 24.0))
        );
        let hit = geometry
            .hit_test_content_box(
                &laid,
                ScrollBarVisibility::Always,
                false,
                content_view_point,
            )
            .expect("应命中内容根盒");
        assert_eq!(hit.geometry.border_box, laid.geometry.border_box);

        // 视口裁剪：视口外（含左侧空白与视口下缘外）的点不命中内容。
        let outside = Point::new(5.0, 24.0);
        assert_eq!(
            geometry.content_point(ScrollBarVisibility::Always, false, outside),
            None
        );
        assert!(
            geometry
                .hit_test_content_box(&laid, ScrollBarVisibility::Always, false, outside)
                .is_none()
        );
        let below = Point::new(12.0, 65.0);
        assert_eq!(
            geometry.content_point(ScrollBarVisibility::Always, false, below),
            None
        );

        // 轨道空白（非 thumb）：Always 命中 Track。
        let track_point = Point::new(304.0, 52.0); // 轨道 y 22..58，thumb y 22..46
        assert_eq!(
            geometry.scrollbar_hit(ScrollBarVisibility::Always, false, track_point),
            Some((ScrollBarOrientation::Vertical, ScrollBarPart::Track))
        );
        // Hidden 不命中（指针落到内容）；Auto 仅 presence 可见时命中。
        assert_eq!(
            geometry.scrollbar_hit(ScrollBarVisibility::Hidden, true, thumb_point),
            None
        );
        assert_eq!(
            geometry.scrollbar_hit(ScrollBarVisibility::Auto, false, thumb_point),
            None
        );
        assert_eq!(
            geometry.content_point(ScrollBarVisibility::Hidden, true, thumb_point),
            Some(Point::new(304.0 - 10.0, 30.0 - 20.0 + 20.0)),
            "Hidden 滚动条不消费指针，指针落到内容坐标"
        );
        assert_eq!(
            geometry.scrollbar_hit(ScrollBarVisibility::Auto, false, track_point),
            None
        );
    }

    #[test]
    fn horizontal_and_both_axes_measure_and_place_bars() {
        let theme = theme();
        let overlay = ScrollBarOverlaySpec::from_theme(&theme);
        // Horizontal：内容宽无界、高 = 视口高。
        let state = ScrollState::new();
        let content = LayoutBox::new()
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fill(FillWeight::ONE));
        let element: Element<()> = ScrollArea::new(state.clone())
            .axis(ScrollAxis::Horizontal)
            .child(content)
            .into();
        let node = element.as_scroll().expect("scroll");
        let measured = measure_area(node, &theme, fixed(50.0, 40.0));
        assert_eq!(measured.viewport, Size::new(50.0, 40.0));
        assert_eq!(measured.content, Size::new(96.0, 40.0));
        assert!(!measured.overflow.unbounded_fill);
        assert_eq!(state.axis(), ScrollAxis::Horizontal);
        assert_eq!(state.max_offset(), Point::new(46.0, 0.0));
        let geometry = scroll_geometry(node, Rect::new(0.0, 0.0, 50.0, 40.0), &overlay);
        assert!(geometry.scrollable_x);
        assert!(!geometry.scrollable_y);
        assert!(geometry.vertical_bar.is_none());
        let bar = geometry.horizontal_bar.expect("横向可滚动应有横向滚动条");
        approx(bar.track.origin.x, 2.0);
        approx(bar.track.origin.y, 30.0); // 40 - 2 - 8
        approx(bar.track.size.width, 46.0); // 50 - 2 × 2
        approx(bar.track.size.height, 8.0);
        approx(bar.thumb.origin.x, 2.0);
        approx(bar.thumb.origin.y, 30.0);
        // thumb = 46 × 50/96 ≈ 23.96 → 夹到 HIT_MIN 24。
        approx(bar.thumb_length, 24.0);
        approx(bar.thumb.size.width, 24.0);
        approx(bar.thumb.size.height, 8.0);
        // 横向 thumb 命中优先于内容；横向内容坐标映射让偏移 x 参与。
        let thumb_point = Point::new(4.0, 34.0);
        assert_eq!(
            geometry.scrollbar_hit(ScrollBarVisibility::Always, false, thumb_point),
            Some((ScrollBarOrientation::Horizontal, ScrollBarPart::Thumb))
        );
        assert_eq!(
            geometry.content_point(ScrollBarVisibility::Always, false, thumb_point),
            None
        );
        state.scroll_to(Point::new(10.0, 0.0));
        let geometry = scroll_geometry(node, Rect::new(0.0, 0.0, 50.0, 40.0), &overlay);
        assert_eq!(
            geometry.content_point(ScrollBarVisibility::Always, false, Point::new(5.0, 10.0)),
            Some(Point::new(15.0, 10.0))
        );
        // 不可滚动轴没有滚动条几何：横向容器在 y=20 的左侧内容区不命中滚动条。
        assert_eq!(
            geometry.scrollbar_hit(ScrollBarVisibility::Always, false, Point::new(25.0, 20.0)),
            None
        );

        // Both：两轴都用无界可用空间测量内容自然尺寸；两条 overlay 滚动条都在。
        let state = ScrollState::new();
        let content = LayoutBox::new()
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_10));
        let element: Element<()> = ScrollArea::new(state.clone())
            .axis(ScrollAxis::Both)
            .child(content)
            .into();
        let node = element.as_scroll().expect("scroll");
        let measured = measure_area(node, &theme, fixed(50.0, 40.0));
        assert_eq!(measured.content, Size::new(96.0, 96.0));
        assert_eq!(state.max_offset(), Point::new(46.0, 56.0));
        let geometry = scroll_geometry(node, Rect::new(0.0, 0.0, 50.0, 40.0), &overlay);
        assert!(geometry.scrollable_x && geometry.scrollable_y);
        let vertical = geometry.vertical_bar.expect("纵向滚动条");
        let horizontal = geometry.horizontal_bar.expect("横向滚动条");
        approx(vertical.track.origin.x, 40.0); // 50 - 2 - 8
        approx(vertical.track.origin.y, 2.0);
        approx(vertical.track.size.width, 8.0);
        approx(vertical.track.size.height, 36.0);
        approx(horizontal.track.origin.x, 2.0);
        approx(horizontal.track.origin.y, 30.0);
        approx(horizontal.track.size.width, 46.0);
        assert_eq!(vertical.orientation, ScrollBarOrientation::Vertical);
        assert_eq!(horizontal.orientation, ScrollBarOrientation::Horizontal);
        // Both 轴联动：滚轮 (30, 40) 同时改变两轴偏移。
        let leftover = apply_wheel(
            std::slice::from_ref(&state),
            Point::new(30.0, 40.0),
            1.0,
            ms(10),
        );
        assert_eq!(state.offset(), Point::new(30.0, 40.0));
        assert_eq!(leftover, Point::new(0.0, 0.0));
    }

    #[test]
    fn unbounded_parent_and_content_fill_report_diagnostics() {
        let theme = theme();
        // 父轴无确定可用空间：默认 Fill(1) 视口报告 unbounded_fill，不猜尺寸（零内容 Hug 回退为 0）。
        let state = ScrollState::new();
        let element: Element<()> = ScrollArea::new(state.clone())
            .child(LayoutBox::new())
            .into();
        let node = element.as_scroll().expect("scroll");
        let measured = measure_area(node, &theme, unbounded());
        assert!(
            measured.overflow.unbounded_fill,
            "无界父约束下 Fill 视口应报告 unbounded_fill"
        );
        assert_eq!(measured.viewport, Size::new(0.0, 0.0));
        assert_eq!(measured.content, Size::new(0.0, 0.0));
        assert_eq!(state.viewport(), Size::new(0.0, 0.0));
        assert_eq!(state.max_offset(), Point::new(0.0, 0.0));

        // 有限父约束，但内容在无界滚动轴（纵向的高）上请求 Fill：合并进 ScrollMeasure.overflow。
        let state = ScrollState::new();
        let content = LayoutBox::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE));
        let element: Element<()> = ScrollArea::new(state.clone()).child(content).into();
        let node = element.as_scroll().expect("scroll");
        let measured = measure_area(node, &theme, fixed(300.0, 40.0));
        assert!(
            measured.overflow.unbounded_fill,
            "内容在无界滚动轴上请求 Fill 应报告 unbounded_fill"
        );
        assert_eq!(measured.viewport, Size::new(300.0, 40.0));
        // 回退按内容 Hug：高为 0；内容尺寸 = 视口宽 × 0，没有可滚动范围；宽 Fill 在固定轴确定 = 300。
        assert_eq!(measured.content, Size::new(300.0, 0.0));
        assert_eq!(state.content_size(), Size::new(300.0, 0.0));
        assert_eq!(state.max_offset(), Point::new(0.0, 0.0));
    }

    #[test]
    fn offset_converges_when_content_shrinks_or_viewport_changes() {
        let theme = theme();
        let state = ScrollState::new();
        let tall = LayoutBox::new().height(SizeRule::fixed(tokens::SPACE_10)); // 96dp
        let element: Element<()> = ScrollArea::new(state.clone()).child(tall).into();
        let node = element.as_scroll().expect("scroll");
        let measured = measure_area(node, &theme, fixed(300.0, 40.0));
        assert_eq!(measured.content, Size::new(300.0, 96.0));
        assert_eq!(state.max_offset(), Point::new(0.0, 56.0));
        state.scroll_to(Point::new(0.0, 500.0));
        assert_eq!(
            state.offset(),
            Point::new(0.0, 56.0),
            "超出最大偏移的目标按模型夹取"
        );

        // 内容缩短：换 16dp 内容重新测量，偏移按新 max（0）收敛。
        let short = LayoutBox::new().height(SizeRule::fixed(tokens::SPACE_5)); // 16dp
        let element: Element<()> = ScrollArea::new(state.clone()).child(short).into();
        let node = element.as_scroll().expect("scroll");
        let measured = measure_area(node, &theme, fixed(300.0, 40.0));
        assert_eq!(measured.content, Size::new(300.0, 16.0));
        assert_eq!(state.max_offset(), Point::new(0.0, 0.0));
        assert_eq!(state.offset(), Point::new(0.0, 0.0));

        // 视口变大：内容 96 高在 200 高视口内 → 最大偏移 0、偏移收敛；内容再变长也不会回到旧偏移。
        state.set_metrics(Size::new(300.0, 40.0), Size::new(300.0, 96.0));
        state.scroll_to(Point::new(0.0, 30.0));
        assert_eq!(state.offset(), Point::new(0.0, 30.0));
        let tall = LayoutBox::new().height(SizeRule::fixed(tokens::SPACE_10));
        let element: Element<()> = ScrollArea::new(state.clone()).child(tall).into();
        let node = element.as_scroll().expect("scroll");
        let measured = measure_area(node, &theme, fixed(300.0, 200.0));
        assert_eq!(measured.viewport, Size::new(300.0, 200.0));
        assert_eq!(measured.content, Size::new(300.0, 96.0));
        assert_eq!(state.max_offset(), Point::new(0.0, 0.0));
        assert_eq!(state.offset(), Point::new(0.0, 0.0));
    }

    #[test]
    fn nested_scroll_areas_measure_recursively_and_chain_without_double_consuming() {
        let theme = theme();
        let outer_state = ScrollState::new();
        let inner_state = ScrollState::new();
        let inner_content = LayoutBox::new().height(SizeRule::fixed(tokens::SPACE_10)); // 96dp
        let inner: Element<()> = ScrollArea::new(inner_state.clone())
            .axis(ScrollAxis::Vertical)
            .height(SizeRule::fixed(tokens::SPACE_5)) // 16dp 视口
            .child(inner_content)
            .into();
        let outer: Element<()> = ScrollArea::new(outer_state.clone()).child(inner).into();
        let outer_node = outer.as_scroll().expect("外层 scroll");
        // 外视口 300×8；内容（内层 ScrollArea 视口）300×16；内层视口 300×16、内容 300×96。
        let measured = measure_area(outer_node, &theme, fixed(300.0, 8.0));
        assert_eq!(measured.viewport, Size::new(300.0, 8.0));
        assert_eq!(measured.content, Size::new(300.0, 16.0));
        assert_eq!(inner_state.axis(), ScrollAxis::Vertical);
        assert_eq!(inner_state.viewport(), Size::new(300.0, 16.0));
        assert_eq!(inner_state.content_size(), Size::new(300.0, 96.0));
        assert_eq!(inner_state.max_offset(), Point::new(0.0, 80.0));
        assert_eq!(outer_state.viewport(), Size::new(300.0, 8.0));
        assert_eq!(outer_state.content_size(), Size::new(300.0, 16.0));
        assert_eq!(outer_state.max_offset(), Point::new(0.0, 8.0));

        // 嵌套滚动链：内层先滚到底（80），剩余 20 给外层；外层只能滚 8 → 剩 12 不重复消费。
        let states = [inner_state.clone(), outer_state.clone()];
        let leftover = apply_wheel(&states, Point::new(0.0, 100.0), 1.0, ms(100));
        assert_eq!(leftover, Point::new(0.0, 12.0));
        assert_eq!(inner_state.offset(), Point::new(0.0, 80.0));
        assert_eq!(outer_state.offset(), Point::new(0.0, 8.0));
        // 反向：内层先回到顶部（80），剩余 -20 给外层，外层回到顶部后剩 -12。
        let leftover = apply_wheel(&states, Point::new(0.0, -100.0), 1.0, ms(110));
        assert_eq!(leftover, Point::new(0.0, -12.0));
        assert_eq!(inner_state.offset(), Point::new(0.0, 0.0));
        assert_eq!(outer_state.offset(), Point::new(0.0, 0.0));
        // 内层能全部消费时外层不动。
        let leftover = apply_wheel(&states, Point::new(0.0, 30.0), 1.0, ms(120));
        assert_eq!(leftover, Point::new(0.0, 0.0));
        assert_eq!(inner_state.offset(), Point::new(0.0, 30.0));
        assert_eq!(outer_state.offset(), Point::new(0.0, 0.0));
        // 键盘同规则：内层有空间时内层消费；内层到底后同一键才落到外层。
        assert_eq!(
            apply_key_scroll(&states, focus::ScrollCommand::LineDown, 20.0, ms(130)),
            Some(0)
        );
        assert_eq!(inner_state.offset(), Point::new(0.0, 50.0));
        assert_eq!(outer_state.offset(), Point::new(0.0, 0.0));
        inner_state.scroll_to(Point::new(0.0, 80.0));
        assert_eq!(
            apply_key_scroll(&states, focus::ScrollCommand::LineDown, 20.0, ms(140)),
            Some(1)
        );
        assert_eq!(
            inner_state.offset(),
            Point::new(0.0, 80.0),
            "内层到底后不再被同一键滚动"
        );
        assert_eq!(outer_state.offset().y, 8.0); // 从 0 滚 20 夹到 8
    }

    #[test]
    fn wheel_converts_units_and_respects_axis_lock_and_chain_flags() {
        let theme = theme();
        let tokens = TransitionTokens::from_theme(&theme);
        // 逻辑像素 → dp：除以 app_scale；非法缩放按 1；非有限分量归 0；保留符号。
        assert_eq!(
            wheel_delta_dp(Point::new(100.0, 50.0), 1.25),
            Point::new(80.0, 40.0)
        );
        assert_eq!(
            wheel_delta_dp(Point::new(100.0, 50.0), 0.0),
            Point::new(100.0, 50.0)
        );
        assert_eq!(
            wheel_delta_dp(Point::new(100.0, 50.0), -2.0),
            Point::new(100.0, 50.0)
        );
        assert_eq!(
            wheel_delta_dp(Point::new(100.0, 50.0), f32::NAN),
            Point::new(100.0, 50.0)
        );
        assert_eq!(
            wheel_delta_dp(Point::new(f64::NAN, f64::INFINITY), 1.0),
            Point::new(0.0, 0.0)
        );
        assert_eq!(
            wheel_delta_dp(Point::new(-30.0, -40.0), 2.0),
            Point::new(-15.0, -20.0)
        );

        // 纵向容器忽略横向分量（作为剩余量返回），纵向偏移改变并记滚动条活动。
        let vertical = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 150.0)); // max 50
        let leftover = apply_wheel(
            std::slice::from_ref(&vertical),
            Point::new(30.0, 40.0),
            1.0,
            ms(10),
        );
        assert_eq!(vertical.offset(), Point::new(0.0, 40.0));
        assert_eq!(
            leftover,
            Point::new(30.0, 0.0),
            "不活动轴的滚轮分量被忽略并保留为剩余量"
        );
        assert!(
            vertical
                .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
                .visible
        );

        // 嵌套链：最内层先滚，到边界把剩余量传外层；外层只消费自己范围内的部分。
        let inner = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 150.0)); // max 50
        let outer = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 300.0)); // max 200
        let leftover = apply_wheel(
            &[inner.clone(), outer.clone()],
            Point::new(0.0, 80.0),
            1.0,
            ms(20),
        );
        assert_eq!(inner.offset(), Point::new(0.0, 50.0));
        assert_eq!(outer.offset(), Point::new(0.0, 30.0));
        assert_eq!(leftover, Point::new(0.0, 0.0));
        // 内层能全部消费时外层不动。
        let leftover = apply_wheel(
            &[inner.clone(), outer.clone()],
            Point::new(0.0, 20.0),
            1.0,
            ms(21),
        );
        assert_eq!(inner.offset(), Point::new(0.0, 50.0));
        assert_eq!(outer.offset(), Point::new(0.0, 50.0));
        assert_eq!(leftover, Point::new(0.0, 0.0));

        // 轴独立：内层横向、外层纵向；各消费自己的轴分量，互不代替。
        let inner = horizontal_state(Size::new(100.0, 100.0), Size::new(130.0, 100.0)); // max x 30
        let outer = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 300.0)); // max y 200
        let leftover = apply_wheel(
            &[inner.clone(), outer.clone()],
            Point::new(100.0, 50.0),
            1.0,
            ms(30),
        );
        assert_eq!(inner.offset(), Point::new(30.0, 0.0));
        assert_eq!(outer.offset(), Point::new(0.0, 50.0));
        assert_eq!(
            leftover,
            Point::new(70.0, 0.0),
            "外层是纵向，不消费横向剩余"
        );

        // 锁定：内层被跳过、不记活动，外层消费。
        let inner = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 150.0));
        inner.set_scroll_locked(true);
        let outer = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 300.0));
        let leftover = apply_wheel(
            &[inner.clone(), outer.clone()],
            Point::new(0.0, 80.0),
            1.0,
            ms(40),
        );
        assert_eq!(inner.offset(), Point::new(0.0, 0.0), "锁定容器不被滚轮滚动");
        assert_eq!(outer.offset(), Point::new(0.0, 80.0));
        assert_eq!(leftover, Point::new(0.0, 0.0));
        assert!(
            !inner
                .scrollbar_presence(ms(40), &tokens, ReducedMotion::Full)
                .visible,
            "锁定未滚动的容器不记滚动条活动"
        );
        assert!(
            outer
                .scrollbar_presence(ms(40), &tokens, ReducedMotion::Full)
                .visible
        );
        // chain_enabled=false：不参与滚动链（也不参与键盘滚动），直接 scroll_by 仍可用。
        inner.set_scroll_locked(false);
        inner.set_chain_enabled(false);
        let leftover = apply_wheel(
            &[inner.clone(), outer.clone()],
            Point::new(0.0, 20.0),
            1.0,
            ms(50),
        );
        assert_eq!(
            inner.offset(),
            Point::new(0.0, 0.0),
            "chain_enabled=false 的容器不参与滚动链"
        );
        assert_eq!(outer.offset(), Point::new(0.0, 100.0));
        assert_eq!(leftover, Point::new(0.0, 0.0));
        assert_eq!(inner.scroll_by(Point::new(0.0, 5.0)), Point::new(0.0, 0.0));
        assert_eq!(
            inner.offset(),
            Point::new(0.0, 5.0),
            "直接 scroll_by 不检查滚动链开关"
        );

        // app_scale 换算贯穿整条路径：1.25 倍缩放下的 100 逻辑像素 = 80dp。
        let scaled = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 300.0));
        let _ = apply_wheel(
            std::slice::from_ref(&scaled),
            Point::new(0.0, 100.0),
            1.25,
            ms(60),
        );
        assert_eq!(scaled.offset(), Point::new(0.0, 80.0));
    }

    #[test]
    fn key_scroll_maps_focus_commands_uses_line_height_and_consumes_one_container() {
        let theme = theme();
        let tokens = TransitionTokens::from_theme(&theme);
        // 8 个焦点滚动命令 ↔ 滚动键 ↔ 统一命令一一对应。
        let pairs = [
            (
                focus::ScrollCommand::LineUp,
                ScrollKey::ArrowUp,
                ScrollCommand::LineUp,
            ),
            (
                focus::ScrollCommand::LineDown,
                ScrollKey::ArrowDown,
                ScrollCommand::LineDown,
            ),
            (
                focus::ScrollCommand::LineLeft,
                ScrollKey::ArrowLeft,
                ScrollCommand::LineLeft,
            ),
            (
                focus::ScrollCommand::LineRight,
                ScrollKey::ArrowRight,
                ScrollCommand::LineRight,
            ),
            (
                focus::ScrollCommand::PageUp,
                ScrollKey::PageUp,
                ScrollCommand::PageUp,
            ),
            (
                focus::ScrollCommand::PageDown,
                ScrollKey::PageDown,
                ScrollCommand::PageDown,
            ),
            (
                focus::ScrollCommand::Home,
                ScrollKey::Home,
                ScrollCommand::Home,
            ),
            (
                focus::ScrollCommand::End,
                ScrollKey::End,
                ScrollCommand::End,
            ),
        ];
        for (focus_command, key, command) in pairs {
            assert_eq!(scroll_key_for_focus(focus_command), key);
            assert_eq!(command_for_focus(focus_command), command);
            assert_eq!(key.command(), command);
        }

        // 行步长取正文字体行高（真实主题 token，不硬编码）。
        let step = scroll_line_step_dp(&theme);
        let expected = resolve_text_style(&theme, TextRole::Body, TextTone::Primary).line_height;
        approx(step, expected);
        assert!(step > 0.0, "正文字体行高应为正");

        // 单容器：内层有空间时内层消费，外层不动并记活动；到边界后外层才能消费。
        let inner = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 150.0)); // max 50
        let outer = vertical_state(Size::new(100.0, 200.0), Size::new(100.0, 500.0)); // max 300
        let states = [inner.clone(), outer.clone()];
        assert_eq!(
            apply_key_scroll(&states, focus::ScrollCommand::LineDown, 20.0, ms(10)),
            Some(0)
        );
        assert_eq!(inner.offset(), Point::new(0.0, 20.0));
        assert_eq!(outer.offset(), Point::new(0.0, 0.0));
        assert!(
            inner
                .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
                .visible
        );
        assert!(
            !outer
                .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
                .visible
        );
        // 内层到边界后同一命令由外层消费（只滚一个容器）。
        inner.scroll_to(Point::new(0.0, 50.0));
        assert_eq!(
            apply_key_scroll(&states, focus::ScrollCommand::LineDown, 20.0, ms(20)),
            Some(1)
        );
        assert_eq!(inner.offset(), Point::new(0.0, 50.0));
        assert_eq!(outer.offset(), Point::new(0.0, 20.0));
        assert!(
            outer
                .scrollbar_presence(ms(20), &tokens, ReducedMotion::Full)
                .visible
        );

        // PageDown/PageUp 用各容器自己的视口高度：内层已在底部边界（50）无法再下滚，
        // 第一下 PageDown 由外层消费（外层视口高 200 → 0→200，不是内层的 100）。
        outer.scroll_to(Point::new(0.0, 0.0));
        assert_eq!(
            apply_key_scroll(&states, focus::ScrollCommand::PageDown, step, ms(30)),
            Some(1)
        );
        assert_eq!(inner.offset().y, 50.0, "内层在底部边界后不再被同一键滚动");
        assert_eq!(outer.offset().y, 200.0);
        // PageUp：内层有空间（50 → 0）先由内层消费；再按一次外层从 200 翻回 0（用外层视口 200）。
        assert_eq!(
            apply_key_scroll(&states, focus::ScrollCommand::PageUp, step, ms(40)),
            Some(0)
        );
        assert_eq!(inner.offset().y, 0.0);
        assert_eq!(outer.offset().y, 200.0);
        assert_eq!(
            apply_key_scroll(&states, focus::ScrollCommand::PageUp, step, ms(41)),
            Some(1)
        );
        assert_eq!(outer.offset().y, 0.0);

        // Home/End：只作用于纵向首尾；内层在顶部/底部时由外层消费。
        outer.scroll_to(Point::new(0.0, 120.0));
        assert_eq!(
            apply_key_scroll(&states, focus::ScrollCommand::End, step, ms(50)),
            Some(0)
        );
        assert_eq!(inner.offset().y, 50.0, "内层有空间时 End 先滚内层");
        assert_eq!(outer.offset().y, 120.0);
        assert_eq!(
            apply_key_scroll(&states, focus::ScrollCommand::End, step, ms(60)),
            Some(1)
        );
        assert_eq!(outer.offset().y, 300.0);
        assert_eq!(
            apply_key_scroll(&states, focus::ScrollCommand::End, step, ms(70)),
            None,
            "都到底后无人消费"
        );
        assert_eq!(
            apply_key_scroll(&states, focus::ScrollCommand::Home, step, ms(80)),
            Some(0)
        );
        assert_eq!(inner.offset().y, 0.0);
        assert_eq!(
            apply_key_scroll(&states, focus::ScrollCommand::Home, step, ms(90)),
            Some(1)
        );
        assert_eq!(outer.offset().y, 0.0);

        // 轴不匹配（横向键只有横向容器可消费）、锁定与不参与链的容器被跳过。
        let horizontal = horizontal_state(Size::new(100.0, 100.0), Size::new(150.0, 100.0)); // max x 50
        let vertical = vertical_state(Size::new(100.0, 100.0), Size::new(100.0, 300.0));
        let mixed = [vertical.clone(), horizontal.clone()];
        assert_eq!(
            apply_key_scroll(&mixed, focus::ScrollCommand::LineRight, 20.0, ms(100)),
            Some(1),
            "横向键只有横向容器能消费"
        );
        assert_eq!(horizontal.offset(), Point::new(20.0, 0.0));
        assert_eq!(vertical.offset(), Point::new(0.0, 0.0));
        assert_eq!(
            apply_key_scroll(&mixed, focus::ScrollCommand::LineLeft, 20.0, ms(110)),
            Some(1)
        );
        assert_eq!(horizontal.offset(), Point::new(0.0, 0.0));
        assert_eq!(
            apply_key_scroll(&mixed, focus::ScrollCommand::LineLeft, 20.0, ms(115)),
            None,
            "横向容器回到左边界后，左键无人消费（纵向容器不响应横向键）"
        );
        assert_eq!(vertical.offset(), Point::new(0.0, 0.0));

        inner.set_scroll_locked(true);
        assert_eq!(
            apply_key_scroll(&states, focus::ScrollCommand::LineDown, 20.0, ms(120)),
            Some(1)
        );
        assert_eq!(inner.offset().y, 0.0, "锁定容器不消费键盘滚动");
        assert_eq!(outer.offset().y, 20.0);
        inner.set_scroll_locked(false);
        inner.set_chain_enabled(false);
        assert_eq!(
            apply_key_scroll(&states, focus::ScrollCommand::LineDown, 20.0, ms(130)),
            Some(1)
        );
        assert_eq!(
            inner.offset().y,
            0.0,
            "chain_enabled=false 的容器不参与键盘滚动"
        );
        assert_eq!(outer.offset().y, 40.0);
    }

    #[test]
    fn scrollbar_overlay_press_drag_page_release_and_lock() {
        let theme = theme();
        let tokens = TransitionTokens::from_theme(&theme);
        let overlay = ScrollBarOverlaySpec::from_theme(&theme);
        let state = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 400.0)); // max 300
        state.set_scrollbar_visibility(ScrollBarVisibility::Always);
        let viewport_rect = Rect::new(0.0, 0.0, 300.0, 100.0);
        let geometry = geometry_from_state(viewport_rect, &state, &overlay);
        let bar = geometry.vertical_bar.expect("纵向滚动条");
        // overlay 轨道贴右缘内缩 2dp、厚 8dp、高 96dp；thumb = 96 × 100/400 = 24dp（= HIT_MIN），
        // 可移动余量 72dp。
        approx(bar.track.origin.x, 290.0);
        approx(bar.track.origin.y, 2.0);
        approx(bar.track.size.width, 8.0);
        approx(bar.track.size.height, 96.0);
        approx(bar.thumb.origin.y, 2.0);
        approx(bar.thumb_length, 24.0);
        let thumb_point = Point::new(294.0, 10.0);
        let track_point = Point::new(294.0, 80.0);
        assert_eq!(
            geometry.scrollbar_hit(ScrollBarVisibility::Always, false, thumb_point),
            Some((ScrollBarOrientation::Vertical, ScrollBarPart::Thumb))
        );
        assert_eq!(
            geometry.scrollbar_hit(ScrollBarVisibility::Always, false, track_point),
            Some((ScrollBarOrientation::Vertical, ScrollBarPart::Track))
        );
        assert_eq!(
            geometry.scrollbar_hit(ScrollBarVisibility::Always, false, Point::new(100.0, 50.0)),
            None
        );
        assert_eq!(
            geometry.scrollbar_hit(ScrollBarVisibility::Hidden, true, thumb_point),
            None,
            "Hidden 滚动条不命中，指针落到内容"
        );
        assert_eq!(
            geometry.scrollbar_hit(ScrollBarVisibility::Auto, false, thumb_point),
            None,
            "Auto 不可见时不命中"
        );
        assert_eq!(
            geometry.scrollbar_hit(ScrollBarVisibility::Auto, true, thumb_point),
            Some((ScrollBarOrientation::Vertical, ScrollBarPart::Thumb))
        );

        // 轨道外按下：Outside，不消费指针、不记活动。
        let fresh = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
        let fresh_geometry = geometry_from_state(viewport_rect, &fresh, &overlay);
        let outcome = fresh_geometry.press_scrollbar(
            &fresh,
            ScrollBarVisibility::Always,
            false,
            Point::new(100.0, 50.0),
            ms(10),
        );
        assert_eq!(outcome, ScrollBarPressOutcome::Outside);
        assert!(!outcome.consumes_pointer());
        assert!(
            !fresh
                .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
                .visible
        );

        // 轨道按下：按一页（视口高 100）滚动、记活动、消费指针。
        let outcome = fresh_geometry.press_scrollbar(
            &fresh,
            ScrollBarVisibility::Always,
            false,
            track_point,
            ms(10),
        );
        assert_eq!(outcome, ScrollBarPressOutcome::TrackPage { changed: true });
        assert!(outcome.consumes_pointer());
        assert_eq!(fresh.offset(), Point::new(0.0, 100.0));
        assert!(
            fresh
                .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
                .visible
        );

        // 按 thumb：开始拖动（本次不滚动），消费指针；拖动几何与按下时的轨道一致。
        fresh.scroll_to(Point::new(0.0, 0.0));
        let geometry_after = geometry_from_state(viewport_rect, &fresh, &overlay);
        let outcome = geometry_after.press_scrollbar(
            &fresh,
            ScrollBarVisibility::Always,
            false,
            thumb_point,
            ms(20),
        );
        assert_eq!(outcome, ScrollBarPressOutcome::ThumbDragStarted);
        assert!(outcome.consumes_pointer());
        assert!(fresh.is_dragging_scrollbar());
        assert_eq!(
            fresh.offset(),
            Point::new(0.0, 0.0),
            "按下 thumb 本身不滚动"
        );
        // 拖动：抓取点 = 10 − 2 = 8；拖到 y=46 → (46 − 8 − 2) / 72 = 0.5 → 0.5 × 300 = 150dp。
        assert!(drag_scrollbar(&fresh, Point::new(294.0, 46.0), ms(30)));
        approx(fresh.offset().y, 150.0);
        // 离开轨道/窗口：x 远离滚动条仍按 y 继续追踪，并夹到两端。
        assert!(drag_scrollbar(&fresh, Point::new(20.0, 82.0), ms(40)));
        approx(fresh.offset().y, 300.0);
        assert!(drag_scrollbar(&fresh, Point::new(-500.0, -100.0), ms(50)));
        approx(fresh.offset().y, 0.0);
        // 拖动改变偏移但不改视口/内容尺寸（overlay 不占内容布局、不引起重排）。
        assert_eq!(fresh.viewport(), Size::new(300.0, 100.0));
        assert_eq!(fresh.content_size(), Size::new(300.0, 400.0));
        assert_eq!(fresh.max_offset(), Point::new(0.0, 300.0));
        // 拖动期间记活动且恒显示，不需要淡出帧。
        assert!(drag_scrollbar(&fresh, Point::new(294.0, 46.0), ms(60)));
        approx(fresh.offset().y, 150.0);
        assert!(
            fresh
                .scrollbar_presence(ms(60), &tokens, ReducedMotion::Full)
                .visible
        );
        assert_eq!(
            fresh.scrollbar_next_deadline(ms(60), &tokens, ReducedMotion::Full),
            None,
            "拖动中不需要淡出帧"
        );
        // 松开：释放拖动并记活动（空闲后按 ScrollbarFade 淡出）；未在拖动时松开不记活动。
        assert!(release_scrollbar(&fresh, ms(1000)));
        assert!(!fresh.is_dragging_scrollbar());
        assert!(
            !release_scrollbar(&fresh, ms(1000)),
            "未在拖动时松开不记活动"
        );
        assert_eq!(
            fresh.scrollbar_next_deadline(ms(1000), &tokens, ReducedMotion::Full),
            Some(ms(2000))
        );
        // 拖动结束后的移动不再改变偏移。
        assert!(!drag_scrollbar(&fresh, Point::new(294.0, 0.0), ms(1010)));
        approx(fresh.offset().y, 150.0);

        // 锁定：按下 thumb/轨道 → Ignored（消费指针、不滚动、不开始拖动、不记活动）。
        let locked = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
        locked.set_scroll_locked(true);
        let locked_geometry = geometry_from_state(viewport_rect, &locked, &overlay);
        for point in [thumb_point, track_point] {
            let outcome = locked_geometry.press_scrollbar(
                &locked,
                ScrollBarVisibility::Always,
                false,
                point,
                ms(5),
            );
            assert_eq!(outcome, ScrollBarPressOutcome::Ignored);
            assert!(outcome.consumes_pointer());
        }
        assert!(!locked.is_dragging_scrollbar());
        assert_eq!(locked.offset(), Point::new(0.0, 0.0));
        assert!(
            !locked
                .scrollbar_presence(ms(5), &tokens, ReducedMotion::Full)
                .visible
        );
        // Hidden 滚动条：按下落到内容（Outside），不消费指针。
        let outcome = geometry_after.press_scrollbar(
            &fresh,
            ScrollBarVisibility::Hidden,
            true,
            thumb_point,
            ms(20),
        );
        assert_eq!(outcome, ScrollBarPressOutcome::Outside);
        assert!(!outcome.consumes_pointer());
        // 不可滚动轴没有滚动条几何：内容高度不足视口时纵向不出现也不命中。
        let short = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 40.0));
        let short_geometry = geometry_from_state(viewport_rect, &short, &overlay);
        assert!(!short_geometry.scrollable_y);
        assert!(short_geometry.vertical_bar.is_none());
        assert_eq!(
            short_geometry.scrollbar_hit(ScrollBarVisibility::Always, false, thumb_point),
            None
        );
    }

    #[test]
    fn scrollbar_activity_deadline_covers_idle_and_fade() {
        let theme = theme();
        let tokens = TransitionTokens::from_theme(&theme);
        let overlay = ScrollBarOverlaySpec::from_theme(&theme);
        let viewport_rect = Rect::new(0.0, 0.0, 300.0, 100.0);
        let state = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
        // 无活动、Auto：隐藏且无需请求帧。
        assert!(
            !state
                .scrollbar_presence(ms(0), &tokens, ReducedMotion::Full)
                .visible
        );
        assert_eq!(
            state.scrollbar_next_deadline(ms(0), &tokens, ReducedMotion::Full),
            None
        );

        // 活动后：空闲延迟 1000ms 内显示，deadline 指向空闲结束。
        state.note_scrollbar_activity(ms(1000));
        assert!(
            state
                .scrollbar_presence(ms(1000), &tokens, ReducedMotion::Full)
                .visible
        );
        assert_eq!(
            state.scrollbar_next_deadline(ms(1000), &tokens, ReducedMotion::Full),
            Some(ms(2000))
        );
        assert_eq!(
            state.scrollbar_next_deadline(ms(1999), &tokens, ReducedMotion::Full),
            Some(ms(2000))
        );
        // 空闲结束进入淡出：deadline 指向淡出结束（ScrollbarFade 的 fast 时长，真实主题 90ms）。
        let fade = tokens.duration(StandardTransition::ScrollbarFade.timing().duration());
        assert_eq!(fade, ms(90));
        let fade_end = ms(2000) + fade;
        assert_eq!(
            state.scrollbar_next_deadline(ms(2000), &tokens, ReducedMotion::Full),
            Some(fade_end)
        );
        let fading = state.scrollbar_presence(ms(2000), &tokens, ReducedMotion::Full);
        assert!(fading.visible && fading.fading);
        // 淡出结束：隐藏；结束当刻仍返回一次结束时刻（重绘隐藏态），之后不再请求帧。
        assert!(
            !state
                .scrollbar_presence(fade_end, &tokens, ReducedMotion::Full)
                .visible
        );
        assert_eq!(
            state.scrollbar_next_deadline(fade_end, &tokens, ReducedMotion::Full),
            Some(fade_end)
        );
        assert_eq!(
            state.scrollbar_next_deadline(fade_end + ms(1), &tokens, ReducedMotion::Full),
            None
        );

        // 减少动态效果：空闲结束即隐藏，不请求淡出帧。
        let reduced_state = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
        reduced_state.note_scrollbar_activity(ms(1000));
        assert_eq!(
            reduced_state.scrollbar_next_deadline(ms(1999), &tokens, ReducedMotion::Reduced),
            Some(ms(2000))
        );
        assert!(
            !reduced_state
                .scrollbar_presence(ms(2000), &tokens, ReducedMotion::Reduced)
                .visible
        );
        assert_eq!(
            reduced_state.scrollbar_next_deadline(ms(2000), &tokens, ReducedMotion::Reduced),
            None
        );

        // 拖动中与指针靠近：恒显示，不请求淡出帧；松开/离开后重新计空闲。
        state.note_scrollbar_activity(ms(5000));
        let geometry = geometry_from_state(viewport_rect, &state, &overlay);
        let outcome = geometry.press_scrollbar(
            &state,
            ScrollBarVisibility::Auto,
            true,
            Point::new(294.0, 10.0),
            ms(5000),
        );
        assert_eq!(outcome, ScrollBarPressOutcome::ThumbDragStarted);
        assert!(
            state
                .scrollbar_presence(ms(9000), &tokens, ReducedMotion::Full)
                .visible
        );
        assert_eq!(
            state.scrollbar_next_deadline(ms(9000), &tokens, ReducedMotion::Full),
            None,
            "拖动中不需要淡出帧"
        );
        assert!(release_scrollbar(&state, ms(9000)));
        assert_eq!(
            state.scrollbar_next_deadline(ms(9000), &tokens, ReducedMotion::Full),
            Some(ms(10000))
        );
        state.set_scrollbar_pointer_near(true, ms(11000));
        assert!(
            state
                .scrollbar_presence(ms(15000), &tokens, ReducedMotion::Full)
                .visible
        );
        assert_eq!(
            state.scrollbar_next_deadline(ms(15000), &tokens, ReducedMotion::Full),
            None,
            "指针靠近期间恒显示"
        );
        state.set_scrollbar_pointer_near(false, ms(16000));
        assert_eq!(
            state.scrollbar_next_deadline(ms(16000), &tokens, ReducedMotion::Full),
            Some(ms(17000)),
            "离开滚动条把空闲计时重置到离开时刻"
        );

        // Always/Hidden 不参与淡出调度。
        state.set_scrollbar_visibility(ScrollBarVisibility::Always);
        assert_eq!(
            state.scrollbar_next_deadline(ms(90000), &tokens, ReducedMotion::Full),
            None
        );
        assert!(
            state
                .scrollbar_presence(ms(90000), &tokens, ReducedMotion::Full)
                .visible
        );
        state.set_scrollbar_visibility(ScrollBarVisibility::Hidden);
        assert_eq!(
            state.scrollbar_next_deadline(ms(90000), &tokens, ReducedMotion::Full),
            None
        );
        assert!(
            !state
                .scrollbar_presence(ms(90000), &tokens, ReducedMotion::Full)
                .visible
        );
    }

    #[test]
    fn notifier_emits_once_per_change_and_tracks_final_offset() {
        let state = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 400.0)); // max 300
        let mut notifier = ScrollNotifier::new(state.offset());
        // 没有变化不触发。
        assert!(!notifier.has_pending());
        assert_eq!(notifier.flush(&state, ms(0), None), None);
        assert_eq!(notifier.emitted_offset(), Point::new(0.0, 0.0));

        // 偏移实际变化：note_change 记 pending，帧末 flush 一次。
        state.scroll_to(Point::new(0.0, 40.0));
        notifier.note_change(&state);
        assert!(notifier.has_pending());
        assert_eq!(notifier.pending_offset(), Some(Point::new(0.0, 40.0)));
        assert_eq!(
            notifier.flush(&state, ms(0), None),
            Some(ScrollNotification {
                offset: Point::new(0.0, 40.0),
                final_offset: true,
            })
        );
        assert_eq!(notifier.emitted_offset(), Point::new(0.0, 40.0));
        assert!(!notifier.has_pending());
        // 同一帧再 flush 不重复发；偏移未变时 note_change 不触发。
        assert_eq!(notifier.flush(&state, ms(0), None), None);
        state.scroll_to(Point::new(0.0, 40.0));
        notifier.note_change(&state);
        assert!(!notifier.has_pending());
        assert_eq!(notifier.flush(&state, ms(1), None), None);

        // 回到上次已通知的偏移：撤销 pending，不发。
        state.scroll_to(Point::new(0.0, 80.0));
        notifier.note_change(&state);
        assert!(notifier.has_pending());
        state.scroll_to(Point::new(0.0, 40.0));
        notifier.note_change(&state);
        assert!(!notifier.has_pending());
        assert_eq!(notifier.flush(&state, ms(2), None), None);

        // 纯布局导致的收敛：未调用 note_change 不触发；sync 把基线对齐而不发通知。
        state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 10.0)); // max 0 → offset 0
        assert_eq!(state.offset(), Point::new(0.0, 0.0));
        notifier.sync(&state);
        assert_eq!(notifier.emitted_offset(), Point::new(0.0, 0.0));
        assert_eq!(notifier.flush(&state, ms(3), None), None);

        // 已有 pending 时布局夹取：pending 保留旧值直到 sync/flush；flush 发出夹取后的最终偏移。
        state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
        state.scroll_to(Point::new(0.0, 120.0));
        notifier.note_change(&state);
        assert_eq!(notifier.pending_offset(), Some(Point::new(0.0, 120.0)));
        state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 105.0)); // max 5 → offset 5
        assert_eq!(state.offset(), Point::new(0.0, 5.0));
        assert_eq!(
            notifier.pending_offset(),
            Some(Point::new(0.0, 120.0)),
            "布局本身不刷新 pending"
        );
        assert_eq!(
            notifier.flush(&state, ms(4), None),
            Some(ScrollNotification {
                offset: Point::new(0.0, 5.0),
                final_offset: true,
            }),
            "布局夹取后发出的偏移等于发出时的 state.offset()"
        );
    }

    #[test]
    fn notifier_time_window_keeps_pending_and_reports_deadline() {
        let state = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
        let window = Some(ms(100));
        let mut notifier = ScrollNotifier::new(state.offset());
        // 无 pending：无 deadline。
        assert_eq!(notifier.next_deadline(ms(1000), window), None);

        state.scroll_to(Point::new(0.0, 50.0));
        notifier.note_change(&state);
        assert_eq!(
            notifier.next_deadline(ms(1000), window),
            Some(ms(1000)),
            "首次可立即发"
        );
        assert_eq!(
            notifier.flush(&state, ms(1000), window),
            Some(ScrollNotification {
                offset: Point::new(0.0, 50.0),
                final_offset: true,
            })
        );
        // 窗口内再次变化：flush 返回 None 并保留 pending；deadline 指向窗口结束。
        state.scroll_to(Point::new(0.0, 80.0));
        notifier.note_change(&state);
        assert_eq!(notifier.next_deadline(ms(1050), window), Some(ms(1100)));
        assert_eq!(notifier.flush(&state, ms(1050), window), None);
        assert!(notifier.has_pending());
        assert_eq!(notifier.pending_offset(), Some(Point::new(0.0, 80.0)));
        // 窗口内又变一次：pending 更新为最新偏移，仍不发。
        state.scroll_to(Point::new(0.0, 90.0));
        notifier.note_change(&state);
        assert_eq!(notifier.flush(&state, ms(1070), window), None);
        assert_eq!(notifier.pending_offset(), Some(Point::new(0.0, 90.0)));
        // 到期：发出最新偏移（不是最早的 80）；之后无 pending、无 deadline。
        assert_eq!(notifier.next_deadline(ms(1100), window), Some(ms(1100)));
        assert_eq!(
            notifier.flush(&state, ms(1100), window),
            Some(ScrollNotification {
                offset: Point::new(0.0, 90.0),
                final_offset: true,
            })
        );
        assert!(!notifier.has_pending());
        assert_eq!(notifier.next_deadline(ms(1100), window), None);
        // 没有时间窗口时每帧都可发（同一帧由运行时只调用一次 flush）。
        state.scroll_to(Point::new(0.0, 100.0));
        notifier.note_change(&state);
        assert_eq!(
            notifier.flush(&state, ms(1101), None),
            Some(ScrollNotification {
                offset: Point::new(0.0, 100.0),
                final_offset: true,
            })
        );
        state.scroll_to(Point::new(0.0, 110.0));
        notifier.note_change(&state);
        assert_eq!(
            notifier.flush(&state, ms(1102), None),
            Some(ScrollNotification {
                offset: Point::new(0.0, 110.0),
                final_offset: true,
            })
        );
    }

    #[test]
    fn notifier_reports_intermediate_animation_updates_until_final() {
        let theme = theme();
        let tokens = TransitionTokens::from_theme(&theme);
        let state = vertical_state(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
        let mut notifier = ScrollNotifier::new(state.offset());
        let started = state.scroll_to_animated(
            Point::new(0.0, 200.0),
            &tokens,
            ReducedMotion::Full,
            ms(1000),
        );
        assert!(started, "Full 模式下应启动 ScrollTo 动画");
        assert!(state.is_animating());
        // 动画中帧：每次偏移变化都发通知，final_offset=false（偏移还会继续）。
        let changed = state.advance(ms(1040));
        assert!(changed);
        notifier.note_change(&state);
        let notification = notifier
            .flush(&state, ms(1040), None)
            .expect("动画中帧应发通知");
        assert_eq!(notification.offset, state.offset());
        assert!(!notification.final_offset);
        assert!(state.offset().y > 0.0 && state.offset().y < 200.0);
        // 到达终点：最后一次通知 final_offset=true，偏移等于最终值；再 flush 不重复发。
        let changed = state.advance(ms(5000));
        assert!(changed);
        notifier.note_change(&state);
        let notification = notifier
            .flush(&state, ms(5000), None)
            .expect("动画结束帧应发最终通知");
        assert_eq!(notification.offset, state.offset());
        assert_eq!(state.offset(), Point::new(0.0, 200.0));
        assert!(notification.final_offset);
        assert!(!state.is_animating());
        assert_eq!(notifier.flush(&state, ms(5000), None), None);
        // 程序化立即滚动与动画共用同一偏移路径：note_change + flush 发出最终值。
        state.scroll_to(Point::new(0.0, 60.0));
        notifier.note_change(&state);
        assert_eq!(
            notifier.flush(&state, ms(5010), None),
            Some(ScrollNotification {
                offset: Point::new(0.0, 60.0),
                final_offset: true,
            })
        );
        // 减少动态效果：动画立即完成，不产生中间帧；一次通知即最终值。
        let instant = state.scroll_to_animated(
            Point::new(0.0, 150.0),
            &tokens,
            ReducedMotion::Reduced,
            ms(6000),
        );
        assert!(!instant);
        assert!(!state.is_animating());
        assert_eq!(state.offset(), Point::new(0.0, 150.0));
        notifier.note_change(&state);
        assert_eq!(
            notifier.flush(&state, ms(6000), None),
            Some(ScrollNotification {
                offset: Point::new(0.0, 150.0),
                final_offset: true,
            })
        );
    }

    #[test]
    fn realization_delta_tracks_new_recycled_and_pinned_items() {
        let theme = theme();
        let list = list_fixture(&theme);
        let first = list.realized();
        // 首次：全部新建，没有回收。可见 5 项（60 / 12）+ 下方 overscan 2 项 → 0..7。
        assert_eq!(list.visible_range(), 0..5);
        assert_eq!(first.range(), 0..7);
        let delta = realization_delta(&[], &first);
        assert_eq!(delta.realized, vec![0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(delta.newly_realized, delta.realized);
        assert_eq!(delta.recycled, Vec::<usize>::new());

        // 同帧再次计算：无新增、无回收（保留项复用已有元素，不重建）。
        let delta = realization_delta(&delta.realized, &list.realized());
        assert_eq!(delta.newly_realized, Vec::<usize>::new());
        assert_eq!(delta.recycled, Vec::<usize>::new());
        assert_eq!(delta.realized, vec![0, 1, 2, 3, 4, 5, 6]);

        // 滚动到中部（偏移 600 → 可见 50..55，实现 48..57）：新进入区间的新建，离开区间的回收。
        list.scroll_state().scroll_to(Point::new(0.0, 50.0 * 12.0));
        assert_eq!(list.visible_range(), 50..55);
        let second = list.realized();
        assert_eq!(second.range(), 48..57);
        let delta = realization_delta(&[0, 1, 2, 3, 4, 5, 6], &second);
        assert_eq!(delta.realized, second.indices());
        assert_eq!(delta.newly_realized, (48..57).collect::<Vec<_>>());
        assert_eq!(delta.recycled, vec![0, 1, 2, 3, 4, 5, 6]);

        // 活动项与固定项（焦点/浮层锚点）不在可见区间也保持实现：本帧新建，且不回收。
        list.set_active_key(Some(80));
        assert!(list.pin_key(90, FixedItemKind::Focus));
        assert!(list.pin_key(70, FixedItemKind::OverlayAnchor));
        let third = list.realized();
        let delta = realization_delta(&second.indices(), &third);
        assert_eq!(delta.newly_realized, vec![70, 80, 90]);
        assert!(delta.recycled.is_empty(), "可见区间未变，没有回收");
        assert_eq!(third.fixed(), &[70, 80, 90]);

        // 滚回顶部：实现区间回到 0..7；上一帧的可见项全部回收，固定项持续实现（保留，不再新建）。
        list.scroll_state().scroll_to(Point::new(0.0, 0.0));
        let fourth = list.realized();
        assert_eq!(fourth.range(), 0..7);
        assert_eq!(fourth.fixed(), &[70, 80, 90]);
        let delta = realization_delta(&third.indices(), &fourth);
        assert_eq!(delta.newly_realized, vec![0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(delta.recycled, (48..57).collect::<Vec<_>>());
        for kept in [70, 80, 90] {
            assert!(
                !delta.newly_realized.contains(&kept),
                "固定项 {kept} 应保留而非重建"
            );
            assert!(!delta.recycled.contains(&kept), "固定项 {kept} 不应被回收");
        }
        // previous 不需要排序；输出始终升序去重。
        let delta = realization_delta(&[6, 0, 0, 4, 2], &fourth);
        assert_eq!(
            delta.realized,
            (0..7).chain([70, 80, 90]).collect::<Vec<_>>()
        );
        assert_eq!(delta.newly_realized, vec![1, 3, 5, 70, 80, 90]);
        assert_eq!(delta.recycled, Vec::<usize>::new());
    }

    #[test]
    fn virtual_list_geometry_reuses_scroll_geometry_and_shared_state() {
        let theme = theme();
        let overlay = ScrollBarOverlaySpec::from_theme(&theme);
        let list = list_fixture(&theme);
        let viewport_rect = Rect::new(0.0, 0.0, 300.0, 60.0);
        let geometry = virtual_list_geometry(&list, viewport_rect, &overlay);
        // 先 set_viewport：视口/内容/最大偏移经共享 ScrollState 的唯一路径写回。
        assert_eq!(list.viewport(), Size::new(300.0, 60.0));
        let state = list.scroll_state();
        assert_eq!(state.axis(), ScrollAxis::Vertical);
        assert_eq!(state.viewport(), Size::new(300.0, 60.0));
        assert_eq!(state.content_size(), Size::new(300.0, 1200.0)); // 100 × 12dp
        assert_eq!(state.max_offset(), Point::new(0.0, 1140.0));
        assert_eq!(geometry.content, Size::new(300.0, 1200.0));
        assert_eq!(geometry.max_offset, Point::new(0.0, 1140.0));
        assert!(geometry.scrollable_y && !geometry.scrollable_x);
        let bar = geometry.vertical_bar.expect("虚拟列表纵向滚动条");
        approx(bar.track.origin.x, 290.0);
        approx(bar.track.origin.y, 2.0);
        approx(bar.track.size.height, 56.0); // 60 − 2 × 2
        // thumb = 56 × 60/1200 = 2.8 → 夹到 HIT_MIN 24；可移动余量 32。
        approx(bar.thumb.size.height, 24.0);

        // 虚拟列表与 ScrollArea 共用同一份 ScrollState：ScrollArea 只是持有它的克隆，不另建滚动实例。
        let area: Element<()> = ScrollArea::new(state.clone())
            .child(LayoutBox::new())
            .into();
        let node = area.as_scroll().expect("scroll");
        assert_eq!(node.state().content_size(), Size::new(300.0, 1200.0));
        let leftover = apply_wheel(
            std::slice::from_ref(&state),
            Point::new(0.0, 60.0),
            1.0,
            ms(10),
        );
        assert_eq!(leftover, Point::new(0.0, 0.0));
        assert_eq!(list.offset(), Point::new(0.0, 60.0));
        let geometry = virtual_list_geometry(&list, viewport_rect, &overlay);
        assert_eq!(geometry.offset, Point::new(0.0, 60.0));
        // 内容坐标映射与滚动条优先命中共用同一 ScrollGeometry：点 (10, 10) → 内容 (10, 70)；
        // 滚动条上的点不映射到内容。
        assert_eq!(
            geometry.content_point(ScrollBarVisibility::Hidden, false, Point::new(10.0, 10.0)),
            Some(Point::new(10.0, 70.0))
        );
        assert_eq!(
            geometry.content_point(ScrollBarVisibility::Always, false, Point::new(294.0, 10.0)),
            None
        );
        // 滚动条按下/拖动同样作用于共享偏移（virtual list 的 state 就是 ScrollArea 的 state）。
        state.scroll_to(Point::new(0.0, 0.0));
        let geometry = virtual_list_geometry(&list, viewport_rect, &overlay);
        let outcome = geometry.press_scrollbar(
            &state,
            ScrollBarVisibility::Always,
            false,
            Point::new(294.0, 10.0),
            ms(20),
        );
        assert_eq!(outcome, ScrollBarPressOutcome::ThumbDragStarted);
        assert!(drag_scrollbar(&state, Point::new(294.0, 34.0), ms(30)));
        // 拖动映射：grab = 10 − 2 = 8；travel = 56 − 24 = 32；y = 34 → (34 − 8 − 2) / 32 = 0.75 → 855dp。
        approx(list.offset().y, 0.75 * 1140.0);
        assert!(release_scrollbar(&state, ms(40)));

        // 视口变化（窗口大小改变）后再次取几何：内容总高不变、最大偏移随视口重算、偏移保持。
        let geometry = virtual_list_geometry(&list, Rect::new(0.0, 0.0, 300.0, 120.0), &overlay);
        assert_eq!(list.viewport(), Size::new(300.0, 120.0));
        assert_eq!(state.viewport(), Size::new(300.0, 120.0));
        assert_eq!(state.max_offset(), Point::new(0.0, 1080.0));
        assert_eq!(geometry.offset.y, 0.75 * 1140.0);
        assert!(geometry.scrollable_y);
    }

    #[test]
    fn virtual_list_pending_correction_and_semantics_feed_runtime() {
        let theme = theme();
        let overlay = ScrollBarOverlaySpec::from_theme(&theme);
        let list: VirtualListState<u32> = VirtualListState::new();
        list.set_item_height(VirtualItemHeight::estimated(tokens::SPACE_4), &theme);
        assert_eq!(list.set_keys(0..20), Ok(()));
        list.set_overscan(2);
        list.set_viewport(Size::new(300.0, 120.0)); // 10 × 12dp 可见
        // 第 10 项未实测：按估计落点（Start → 120dp），进入待修正；运行时对该实现项测量并回填。
        list.scroll_to_index(10, ScrollAlign::Start);
        assert_eq!(
            list.scroll_request_status(),
            ScrollRequestStatus::PendingCorrection
        );
        approx(list.offset().y, 120.0);
        // 目标实测 30dp：按真实高度修正一次（Start 下目标顶部不变），请求完成。
        assert_eq!(list.report_item_height_at(10, 30.0), Ok(()));
        assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
        approx(list.offset().y, 120.0);
        // 再取几何：总高度/最大偏移随实测回填（19 × 12 + 30 = 258 → max 138）。
        let geometry = virtual_list_geometry(&list, Rect::new(0.0, 0.0, 300.0, 120.0), &overlay);
        approx(list.total_height(), 258.0);
        assert_eq!(geometry.content, Size::new(300.0, 258.0));
        assert_eq!(geometry.max_offset, Point::new(0.0, 138.0));
        assert_eq!(geometry.offset, Point::new(0.0, 120.0));
        let bar = geometry.vertical_bar.expect("纵向滚动条");
        approx(bar.track.size.height, 116.0); // 120 − 2 × 2
        approx(bar.thumb_length, 116.0 * 120.0 / 258.0);

        // 按 key 定位到视口上方的 key 2（Nearest → 顶部 24dp）：目标未实测 → 待修正。
        list.scroll_to_key(2);
        assert_eq!(
            list.scroll_request_status(),
            ScrollRequestStatus::PendingCorrection
        );
        approx(list.offset().y, 24.0);
        // 目标实测 20dp（比估计多 8dp）：目标顶部不变、落点不变，请求完成；总高度 +8。
        assert_eq!(list.report_item_height_at(2, 20.0), Ok(()));
        assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
        approx(list.offset().y, 24.0);
        approx(list.total_height(), 266.0);

        // 语义 Collection 由模型给出：total/active/selected/realized；未实现项仍计入 total。
        list.set_active_key(Some(15));
        list.set_selected_key(Some(0));
        let semantics = list.semantics();
        assert_eq!(semantics.total, 20);
        assert_eq!(semantics.active_index, Some(15));
        assert_eq!(semantics.selected_index, Some(0));
        assert!(
            semantics.realized.contains(15),
            "活动项即使不可见也实现并计入集合"
        );
        assert_eq!(semantics.realized.indices(), list.realized().indices());
        let _container = semantics.container();
        assert!(semantics.item(15).is_some());
        assert!(semantics.item(20).is_none());
        assert!(semantics.active().is_some());
        assert!(semantics.selected().is_some());
    }
}
