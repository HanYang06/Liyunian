//! SplitPane 原语：两窗格构建器、元素节点、只读状态排布与拖动/键盘/复位纯模型。

use super::{
    AccessibleName, Any, Axis, Box, ChildLayout, ChildMeasure, Constraints, Edges, Element,
    ElementNode, FillWeight, IntrinsicSize, LaidOutBox, LayoutContext, Length, MeasureResult,
    Overflow, Point, Rect, SPLIT_DIVIDER_HIT_MIN, SPLIT_DIVIDER_VISUAL, SPLIT_KEY_STEP,
    SPLIT_MISSING_FIRST_DIAGNOSTIC, SPLIT_MISSING_SECOND_DIAGNOSTIC, SPLIT_OVERFLOW_DIAGNOSTIC,
    Size, SizeRule, SplitDirection, SplitState, Theme, Token, arrange_box, finite_non_negative,
    free_child_constraints, measure_box, merge_overflow, sanitize_available, sub_available, tokens,
};

/// SplitPane：两个窗格加可拖拽分隔条。
///
/// `direction` 决定分割轴；`state` 是父层持有的共享句柄。第一/第二窗格都必填（缺失是静态校验错误）；
/// 最小尺寸默认 `tokens::SPACE_7`（32dp），`draggable` 默认 true，分隔条名称默认「调整窗格大小」，
/// 宽高默认 `SizeRule::fill(FillWeight::ONE)`。分隔条视觉宽度取 `tokens::BORDER_1`、命中区至少
/// `tokens::SPACE_3`（8dp）。容器 resize 先保持窗格尺寸（经状态锚点/运行时锚定）再按 min 压缩；
/// 两窗格 min 之和超过可用内联尺寸时保留最小尺寸并报告溢出（运行时诊断原文见
/// [`SPLIT_OVERFLOW_DIAGNOSTIC`]），不产生负尺寸。
pub struct SplitPane<M: Clone + 'static> {
    pub(super) direction: SplitDirection,
    pub(super) state: SplitState,
    pub(super) children: Vec<Element<M>>,
    pub(super) first_pos: Option<usize>,
    pub(super) second_pos: Option<usize>,
    pub(super) min_first: Token<Length>,
    pub(super) min_second: Token<Length>,
    pub(super) draggable: bool,
    pub(super) divider_name: AccessibleName,
    pub(super) width: SizeRule,
    pub(super) height: SizeRule,
    pub(super) on_resize: Option<M>,
    pub(super) on_reset: Option<M>,
}

impl<M: Clone + 'static> SplitPane<M> {
    /// 用方向与共享状态创建 SplitPane（两窗格尚未设置；默认 min_first/min_second=`tokens::SPACE_7`、
    /// draggable=true、分隔条名称「调整窗格大小」、宽高 Fill(1)）。
    #[must_use]
    pub fn new(direction: SplitDirection, state: SplitState) -> Self {
        Self {
            direction,
            state,
            children: Vec::new(),
            first_pos: None,
            second_pos: None,
            min_first: tokens::SPACE_7,
            min_second: tokens::SPACE_7,
            draggable: true,
            divider_name: AccessibleName::from("调整窗格大小"),
            width: SizeRule::fill(FillWeight::ONE),
            height: SizeRule::fill(FillWeight::ONE),
            on_resize: None,
            on_reset: None,
        }
    }

    /// 设置第一窗格内容（必填；多次调用以最后一次替换）。
    #[must_use]
    pub fn first(mut self, content: impl Into<Element<M>>) -> Self {
        self.set_slot(true, content.into());
        self
    }

    /// 设置第二窗格内容（必填；多次调用以最后一次替换）。
    #[must_use]
    pub fn second(mut self, content: impl Into<Element<M>>) -> Self {
        self.set_slot(false, content.into());
        self
    }

    /// 第一窗格最小尺寸 token（默认 `tokens::SPACE_7`）。
    #[must_use]
    pub fn min_first(mut self, min: Token<Length>) -> Self {
        self.min_first = min;
        self
    }

    /// 第二窗格最小尺寸 token（默认 `tokens::SPACE_7`）。
    #[must_use]
    pub fn min_second(mut self, min: Token<Length>) -> Self {
        self.min_second = min;
        self
    }

    /// 是否可拖拽/键盘调整（默认 true；false 时是只读分隔条）。
    #[must_use]
    pub fn draggable(mut self, draggable: bool) -> Self {
        self.draggable = draggable;
        self
    }

    /// 分隔条的可访问名称（默认「调整窗格大小」）。
    #[must_use]
    pub fn divider_name(mut self, name: impl Into<AccessibleName>) -> Self {
        self.divider_name = name.into();
        self
    }

    /// 宽度规则（默认 Fill(1)）。
    #[must_use]
    pub fn width(mut self, rule: SizeRule) -> Self {
        self.width = rule;
        self
    }

    /// 高度规则（默认 Fill(1)）。
    #[must_use]
    pub fn height(mut self, rule: SizeRule) -> Self {
        self.height = rule;
        self
    }

    /// 拖动/键盘调整时向上层发出的消息（运行时按节流发送；最终值以 [`SplitState`] 为准）。
    #[must_use]
    pub fn on_resize(mut self, message: M) -> Self {
        self.on_resize = Some(message);
        self
    }

    /// 双击或程序复位成功后向上层发出一次的消息。
    #[must_use]
    pub fn on_reset(mut self, message: M) -> Self {
        self.on_reset = Some(message);
        self
    }

    /// 设置/替换一个窗格槽位，并保持 children 的逻辑顺序为第一、第二。
    fn set_slot(&mut self, first: bool, content: Element<M>) {
        if first {
            if let Some(position) = self.first_pos {
                self.children[position] = content;
            } else {
                let position = self.second_pos.unwrap_or(self.children.len());
                self.children.insert(position, content);
                if let Some(second) = self.second_pos {
                    self.second_pos = Some(second + 1);
                }
                self.first_pos = Some(position);
            }
        } else if let Some(position) = self.second_pos {
            self.children[position] = content;
        } else {
            self.children.push(content);
            self.second_pos = Some(self.children.len() - 1);
        }
    }
}

impl<M: Clone + 'static> From<SplitPane<M>> for Element<M> {
    /// 把 SplitPane 构造成元素节点；已设置的窗格按第一、第二顺序参与静态校验。
    fn from(split: SplitPane<M>) -> Self {
        Self::from_node(SplitNode {
            direction: split.direction,
            state: split.state,
            children: split.children,
            first_pos: split.first_pos,
            second_pos: split.second_pos,
            min_first: split.min_first,
            min_second: split.min_second,
            draggable: split.draggable,
            divider_name: split.divider_name,
            width: split.width,
            height: split.height,
            on_resize: split.on_resize,
            on_reset: split.on_reset,
        })
    }
}

/// SplitPane 节点（crate 内可见：运行时/焦点用 [`SplitNode::geometry`]、[`SplitNode::apply_drag`]、
/// [`SplitNode::apply_key`] 与 [`SplitNode::apply_reset`] 完成纯模型交互）。
pub(crate) struct SplitNode<M: Clone + 'static> {
    pub(super) direction: SplitDirection,
    pub(super) state: SplitState,
    pub(super) children: Vec<Element<M>>,
    pub(super) first_pos: Option<usize>,
    pub(super) second_pos: Option<usize>,
    pub(super) min_first: Token<Length>,
    pub(super) min_second: Token<Length>,
    pub(super) draggable: bool,
    pub(super) divider_name: AccessibleName,
    pub(super) width: SizeRule,
    pub(super) height: SizeRule,
    pub(super) on_resize: Option<M>,
    pub(super) on_reset: Option<M>,
}

impl<M: Clone + 'static> ElementNode<M> for SplitNode<M> {
    fn diagnostic(&self) -> Option<String> {
        if self.first_pos.is_none() {
            Some(SPLIT_MISSING_FIRST_DIAGNOSTIC.to_owned())
        } else if self.second_pos.is_none() {
            Some(SPLIT_MISSING_SECOND_DIAGNOSTIC.to_owned())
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
        "split"
    }
}

/// 分隔条键盘调整动作（运行时按方向映射方向键；Home/End 到约束边界）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SplitKey {
    /// 第一窗格缩小一个步长（Horizontal: ←；Vertical: ↑）。
    Decrease,
    /// 第一窗格增大一个步长（Horizontal: →；Vertical: ↓）。
    Increase,
    /// 第一窗格到最小尺寸（受第二窗格 min 约束）。
    Home,
    /// 第一窗格到最大可行尺寸（第二窗格到其最小尺寸）。
    End,
}

/// 一次调整/复位的结果：状态是否真的改变，以及按 `on_resize`/`on_reset` 语义应发送的消息。
///
/// `on_resize` 只在拖动/键盘调整使实际第一窗格尺寸变化时给出（节流由运行时负责，最终值以
/// `SplitState` 为准）；`on_reset` 每次复位动作给出一次。
pub(crate) struct SplitUpdate<M: Clone + 'static> {
    /// 状态是否真的改变。
    pub(crate) changed: bool,
    /// 应发送的 on_resize 消息（仅 changed 时）。
    pub(crate) resize_message: Option<M>,
    /// 应发送的 on_reset 消息（每次复位动作一次）。
    pub(crate) reset_message: Option<M>,
}

impl<M: Clone + 'static> SplitUpdate<M> {
    /// 无变化、无消息的结果。
    fn none() -> Self {
        Self {
            changed: false,
            resize_message: None,
            reset_message: None,
        }
    }
}

/// 一次 SplitPane 布局求解结果（纯数值，相对内容区原点）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SplitSolution {
    pub(super) first: f64,
    pub(super) second: f64,
    pub(super) divider: f64,
    pub(super) overflow: f64,
    pub(super) diagnostic: bool,
    pub(super) usable: f64,
    pub(super) min_first: f64,
    pub(super) min_second: f64,
    pub(super) step: f64,
}

/// 求解两窗格尺寸：先尊重两窗格最小尺寸（最小和超可用时保留最小并标记溢出诊断），再按锚定尺寸
/// 或初始比例分配并夹进 `[min_first, usable - min_second]`。所有结果非负。
pub(super) fn solve_split(
    inline_available: f64,
    fraction: f32,
    pinned_first: Option<f64>,
    min_first: f64,
    min_second: f64,
    divider: f64,
    step: f64,
) -> SplitSolution {
    let available = if inline_available.is_finite() {
        inline_available.max(0.0)
    } else {
        0.0
    };
    let divider = finite_non_negative(divider);
    let usable = (available - divider).max(0.0);
    let min_first = finite_non_negative(min_first);
    let min_second = finite_non_negative(min_second);
    let step = finite_non_negative(step);
    if min_first + min_second > usable {
        let overflow = (min_first + min_second + divider - available).max(0.0);
        return SplitSolution {
            first: min_first,
            second: min_second,
            divider,
            overflow,
            diagnostic: true,
            usable,
            min_first,
            min_second,
            step,
        };
    }
    let max_first = (usable - min_second).max(min_first);
    let fallback = if fraction.is_nan() {
        0.0
    } else {
        f64::from(fraction.clamp(0.0, 1.0))
    };
    let raw_first = match pinned_first {
        Some(value) if value.is_finite() => value,
        _ => fallback * usable,
    };
    let first = raw_first.clamp(min_first, max_first);
    let second = (usable - first).max(0.0);
    let overflow = (first + second + divider - available).max(0.0);
    SplitSolution {
        first,
        second,
        divider,
        overflow,
        diagnostic: false,
        usable,
        min_first,
        min_second,
        step,
    }
}

/// SplitPane 的纯几何：两窗格矩形、视觉分隔条、扩到至少 8dp 的命中矩形、约束与溢出诊断。
///
/// 坐标为绝对 dp（与传入内容矩形的坐标一致）；`diagnostic` 为 `Some(SPLIT_OVERFLOW_DIAGNOSTIC)`
/// 时两窗格保留最小尺寸并允许内容几何溢出（运行时报告该可读诊断），尺寸仍非负。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SplitGeometry {
    /// 方向。
    pub(crate) direction: SplitDirection,
    /// 第一窗格区域（内容矩形内，按最小/比例/锚点分配）。
    pub(crate) first: Rect,
    /// 第二窗格区域。
    pub(crate) second: Rect,
    /// 视觉分隔条矩形（内联宽度取 `tokens::BORDER_1`）。
    pub(crate) divider: Rect,
    /// 分隔条命中矩形（在视觉线两侧扩展到至少 `tokens::SPACE_3` = 8dp；不缩进窗格内容）。
    pub(crate) divider_hit: Rect,
    /// 内容区原点在分割轴上的坐标（拖动指针坐标减去它得到内联坐标）。
    pub(crate) inline_origin: f64,
    /// 内容区在分割轴上的可用尺寸（不含 divider）。
    pub(crate) inline_available: f64,
    /// 扣除分隔条后的可分配内联空间。
    pub(crate) usable: f64,
    /// 第一窗格最小尺寸（dp）。
    pub(crate) min_first: f64,
    /// 第二窗格最小尺寸（dp）。
    pub(crate) min_second: f64,
    /// 键盘步长（dp，`tokens::SPACE_5`）。
    pub(crate) step: f64,
    /// 内联方向溢出量（dp，>= 0）。
    pub(crate) overflow: f64,
    /// 最小尺寸之和超过可用内联空间时的可读诊断（否则 `None`）。
    pub(crate) diagnostic: Option<&'static str>,
}

impl<M: Clone + 'static> SplitNode<M> {
    /// SplitPane 对应的分割轴（Horizontal → 按宽度，Vertical → 按高度）。
    fn axis(&self) -> Axis {
        match self.direction {
            SplitDirection::Horizontal => Axis::Horizontal,
            SplitDirection::Vertical => Axis::Vertical,
        }
    }

    /// 分隔条是否可拖拽/键盘调整。
    pub(crate) fn draggable(&self) -> bool {
        self.draggable
    }

    /// 分隔条可访问名称（运行时把它挂到 separator 语义节点）。
    pub(crate) fn divider_name(&self) -> &AccessibleName {
        &self.divider_name
    }

    /// 第一窗格最小尺寸 token。
    pub(crate) fn min_first_token(&self) -> Token<Length> {
        self.min_first
    }

    /// 第二窗格最小尺寸 token。
    pub(crate) fn min_second_token(&self) -> Token<Length> {
        self.min_second
    }

    /// 按最终内容矩形求纯几何（含诊断与命中矩形）；运行时在布局后/拖动/键盘/复位前调用。
    pub(crate) fn geometry(&self, theme: &Theme, content_box: Rect) -> SplitGeometry {
        let ctx = LayoutContext::new(theme, Size::default());
        let axis = self.axis();
        let min_first = finite_non_negative(ctx.length_dp(self.min_first_token()));
        let min_second = finite_non_negative(ctx.length_dp(self.min_second_token()));
        let divider = finite_non_negative(ctx.length_dp(SPLIT_DIVIDER_VISUAL));
        let step = finite_non_negative(ctx.length_dp(SPLIT_KEY_STEP));
        let hit_min = finite_non_negative(ctx.length_dp(SPLIT_DIVIDER_HIT_MIN));
        let snapshot = self.state.snapshot();
        let solution = solve_split(
            axis.main(content_box.size),
            snapshot.fraction,
            snapshot.pinned_first,
            min_first,
            min_second,
            divider,
            step,
        );
        let first_size = axis.size(solution.first, axis.cross(content_box.size));
        let divider_size = axis.size(solution.divider, axis.cross(content_box.size));
        let second_size = axis.size(solution.second, axis.cross(content_box.size));
        let first = Rect::new(
            content_box.origin.x,
            content_box.origin.y,
            first_size.width,
            first_size.height,
        );
        let (divider_origin, second_origin) = match axis {
            Axis::Horizontal => (
                Point::new(content_box.origin.x + solution.first, content_box.origin.y),
                Point::new(
                    content_box.origin.x + solution.first + solution.divider,
                    content_box.origin.y,
                ),
            ),
            Axis::Vertical => (
                Point::new(content_box.origin.x, content_box.origin.y + solution.first),
                Point::new(
                    content_box.origin.x,
                    content_box.origin.y + solution.first + solution.divider,
                ),
            ),
        };
        let divider = Rect::new(
            divider_origin.x,
            divider_origin.y,
            divider_size.width,
            divider_size.height,
        );
        let second = Rect::new(
            second_origin.x,
            second_origin.y,
            second_size.width,
            second_size.height,
        );
        let divider_hit = match axis {
            Axis::Horizontal => {
                let width = divider.size.width.max(hit_min);
                Rect::new(
                    divider.origin.x - (width - divider.size.width) / 2.0,
                    divider.origin.y,
                    width,
                    divider.size.height,
                )
            }
            Axis::Vertical => {
                let height = divider.size.height.max(hit_min);
                Rect::new(
                    divider.origin.x,
                    divider.origin.y - (height - divider.size.height) / 2.0,
                    divider.size.width,
                    height,
                )
            }
        };
        SplitGeometry {
            direction: self.direction,
            first,
            second,
            divider,
            divider_hit,
            inline_origin: match axis {
                Axis::Horizontal => content_box.origin.x,
                Axis::Vertical => content_box.origin.y,
            },
            inline_available: axis.main(content_box.size),
            usable: solution.usable,
            min_first: solution.min_first,
            min_second: solution.min_second,
            step: solution.step,
            overflow: solution.overflow,
            diagnostic: solution.diagnostic.then_some(SPLIT_OVERFLOW_DIAGNOSTIC),
        }
    }

    /// 运行时布局后锚定当前第一窗格尺寸（供下一次 resize 先保持尺寸）；溢出时不做锚定。
    pub(crate) fn anchor_layout(&self, geometry: &SplitGeometry) {
        if geometry.diagnostic.is_some() || geometry.usable <= 0.0 {
            return;
        }
        let first = match geometry.direction {
            SplitDirection::Horizontal => geometry.first.size.width,
            SplitDirection::Vertical => geometry.first.size.height,
        };
        self.state.anchor_first_size(first, geometry.usable);
    }

    /// 把期望的第一窗格尺寸夹进 `[min_first, usable - min_second]` 写入共享状态，并按实际变化构造
    /// resize 消息更新（拖动与键盘调整共用同一路径）。
    fn commit_first_size(&self, geometry: &SplitGeometry, desired: f64) -> SplitUpdate<M> {
        let current = self.axis().main(geometry.first.size);
        let max_first = (geometry.usable - geometry.min_second).max(geometry.min_first);
        let target = desired.clamp(geometry.min_first, max_first);
        let changed = (target - current).abs() > 1e-9;
        self.state.apply_adjusted(target, geometry.usable);
        SplitUpdate {
            changed,
            resize_message: if changed {
                self.on_resize.clone()
            } else {
                None
            },
            reset_message: None,
        }
    }

    /// 拖动更新：`pointer_inline` 是分割轴上的绝对指针坐标（dp），`grab_offset` 是按下时指针相对
    /// 分隔条内联起点的偏移。返回是否变化与应发送的 on_resize 消息；状态始终被写入同一 SplitState。
    ///
    /// `draggable == false` 或两窗格最小和溢出时不做更改；目标第一窗格尺寸夹进
    /// `[min_first, usable - min_second]`，不产生负尺寸。
    pub(crate) fn apply_drag(
        &self,
        geometry: &SplitGeometry,
        pointer_inline: f64,
        grab_offset: f64,
    ) -> SplitUpdate<M> {
        if !self.draggable || geometry.diagnostic.is_some() || !pointer_inline.is_finite() {
            return SplitUpdate::none();
        }
        let desired = pointer_inline - geometry.inline_origin - grab_offset;
        if !desired.is_finite() {
            return SplitUpdate::none();
        }
        self.commit_first_size(geometry, desired)
    }

    /// 键盘更新：按 [`SplitKey`] 相对当前第一窗格尺寸调整一个步长或到约束边界；Home/End 仍受
    /// 另一侧 min 约束。`draggable == false` 或最小和溢出时为无操作。
    pub(crate) fn apply_key(&self, geometry: &SplitGeometry, key: SplitKey) -> SplitUpdate<M> {
        if !self.draggable || geometry.diagnostic.is_some() {
            return SplitUpdate::none();
        }
        let current = self.axis().main(geometry.first.size);
        let desired = match key {
            SplitKey::Decrease => current - geometry.step,
            SplitKey::Increase => current + geometry.step,
            SplitKey::Home => geometry.min_first,
            SplitKey::End => geometry.usable - geometry.min_second,
        };
        self.commit_first_size(geometry, desired)
    }

    /// 复位到初始比例（双击/程序复位共用同一路径）：清除尺寸锚点，状态更新走 `SplitState::reset_changed`；
    /// 每次调用给一次 on_reset 消息（即使状态已经处于初始值）。
    pub(crate) fn apply_reset(&self, _geometry: &SplitGeometry) -> SplitUpdate<M> {
        let changed = self.state.reset_changed();
        SplitUpdate {
            changed,
            resize_message: None,
            reset_message: self.on_reset.clone(),
        }
    }
}

/// 按给定分割轴测量一个窗格内容：`pane_inline` 是该窗格在内联轴上的区域尺寸。
pub(super) fn measure_split_pane(
    child: &Box,
    axis: Axis,
    pane_inline: f64,
    cross_available: f64,
    ctx: &LayoutContext<'_>,
) -> (MeasureResult, Edges, f64, f64) {
    let margins = child.margin.resolve(ctx);
    let horizontal = margins.left + margins.right;
    let vertical = margins.top + margins.bottom;
    let child_avail = match axis {
        Axis::Horizontal => Size::new(
            sub_available(pane_inline, horizontal),
            sub_available(cross_available, vertical),
        ),
        Axis::Vertical => Size::new(
            sub_available(cross_available, horizontal),
            sub_available(pane_inline, vertical),
        ),
    };
    let measured = measure_box(child, free_child_constraints(child_avail), ctx);
    let outer_inline = axis.main_margins(margins) + axis.main(measured.size);
    let outer_cross = axis.cross_margins(margins) + axis.cross(measured.size);
    (measured, margins, outer_inline, outer_cross)
}

/// SplitPane 的 `ChildLayout`：只读共享状态（无副作用），按方向求两窗格与分隔条几何。
pub(super) struct SplitLayout {
    pub(super) direction: SplitDirection,
    pub(super) state: SplitState,
    pub(super) min_first: Token<Length>,
    pub(super) min_second: Token<Length>,
}

impl SplitLayout {
    /// 当前方向对应的轴。
    fn axis(&self) -> Axis {
        match self.direction {
            SplitDirection::Horizontal => Axis::Horizontal,
            SplitDirection::Vertical => Axis::Vertical,
        }
    }

    /// 当前状态下按给定可用内联尺寸求解（读取同一份共享状态快照）。
    fn solution(&self, ctx: &LayoutContext<'_>, inline_available: f64) -> SplitSolution {
        let snapshot = self.state.snapshot();
        solve_split(
            inline_available,
            snapshot.fraction,
            snapshot.pinned_first,
            finite_non_negative(ctx.length_dp(self.min_first)),
            finite_non_negative(ctx.length_dp(self.min_second)),
            finite_non_negative(ctx.length_dp(SPLIT_DIVIDER_VISUAL)),
            finite_non_negative(ctx.length_dp(SPLIT_KEY_STEP)),
        )
    }
}

impl ChildLayout for SplitLayout {
    fn measure(
        &self,
        children: &[Box],
        content: Constraints,
        ctx: &LayoutContext<'_>,
    ) -> ChildMeasure {
        if children.len() < 2 {
            return ChildMeasure::default();
        }
        let axis = self.axis();
        let avail = Size::new(
            sanitize_available(content.available_width),
            sanitize_available(content.available_height),
        );
        let inline_available = axis.main(avail);
        let cross_available = axis.cross(avail);
        let divider = finite_non_negative(ctx.length_dp(SPLIT_DIVIDER_VISUAL));
        let mut overflow = Overflow::default();
        let mut inline_overflow = 0.0_f64;
        let (pane_inline, mut total_inline) = if inline_available.is_finite() {
            let solution = self.solution(ctx, inline_available);
            inline_overflow = solution.overflow;
            (
                [solution.first, solution.second],
                solution.first + solution.divider + solution.second,
            )
        } else {
            overflow.unbounded_fill = true;
            ([f64::INFINITY, f64::INFINITY], 0.0)
        };
        let mut measured_panes = Vec::with_capacity(2);
        if inline_available.is_finite() {
            for (index, child) in children.iter().take(2).enumerate() {
                let (measured, margins, outer_inline, outer_cross) =
                    measure_split_pane(child, axis, pane_inline[index], cross_available, ctx);
                overflow = merge_overflow(overflow, measured.overflow);
                measured_panes.push((measured, margins, outer_inline, outer_cross));
            }
        } else {
            let mut natural_total = divider;
            for child in children.iter().take(2) {
                let (measured, margins, outer_inline, outer_cross) =
                    measure_split_pane(child, axis, f64::INFINITY, cross_available, ctx);
                overflow = merge_overflow(overflow, measured.overflow);
                natural_total += outer_inline;
                measured_panes.push((measured, margins, outer_inline, outer_cross));
            }
            total_inline = natural_total;
        }
        let mut cross_extent = 0.0_f64;
        for &(_, _, _, outer_cross) in &measured_panes {
            cross_extent = cross_extent.max(outer_cross);
        }
        match axis {
            Axis::Horizontal => {
                overflow.width = overflow.width.max(inline_overflow);
            }
            Axis::Vertical => {
                overflow.height = overflow.height.max(inline_overflow);
            }
        }
        if cross_available.is_finite() {
            let cross_overflow = (cross_extent - cross_available).max(0.0);
            match axis {
                Axis::Horizontal => overflow.height = overflow.height.max(cross_overflow),
                Axis::Vertical => overflow.width = overflow.width.max(cross_overflow),
            }
        }
        let intrinsic = match axis {
            Axis::Horizontal => {
                let min_first = finite_non_negative(ctx.length_dp(self.min_first));
                let min_second = finite_non_negative(ctx.length_dp(self.min_second));
                let min_width = finite_non_negative(min_first + min_second + divider);
                let mut natural = divider;
                for &(measured, margins, _, _) in &measured_panes {
                    natural += margins.left + margins.right + measured.intrinsic.max_width;
                }
                IntrinsicSize {
                    min_width,
                    max_width: finite_non_negative(natural).max(min_width),
                }
            }
            Axis::Vertical => {
                let mut min_width = 0.0_f64;
                let mut max_width = 0.0_f64;
                for &(measured, margins, _, _) in &measured_panes {
                    let horizontal = margins.left + margins.right;
                    min_width = min_width.max(horizontal + measured.intrinsic.min_width);
                    max_width = max_width.max(horizontal + measured.intrinsic.max_width);
                }
                let min_width = finite_non_negative(min_width);
                IntrinsicSize {
                    min_width,
                    max_width: finite_non_negative(max_width).max(min_width),
                }
            }
        };
        ChildMeasure {
            size: axis.size(
                finite_non_negative(total_inline),
                finite_non_negative(cross_extent),
            ),
            baseline: None,
            intrinsic,
            overflow,
        }
    }

    fn arrange(
        &self,
        children: &[Box],
        content_box: Rect,
        inherited_clip: Option<Rect>,
        ctx: &LayoutContext<'_>,
    ) -> Vec<LaidOutBox> {
        if children.len() < 2 {
            return Vec::new();
        }
        let axis = self.axis();
        let solution = self.solution(ctx, axis.main(content_box.size));
        let (first_rect, divider_rect, second_rect) = match self.direction {
            SplitDirection::Horizontal => (
                Rect::new(
                    content_box.origin.x,
                    content_box.origin.y,
                    solution.first,
                    content_box.size.height,
                ),
                Rect::new(
                    content_box.origin.x + solution.first,
                    content_box.origin.y,
                    solution.divider,
                    content_box.size.height,
                ),
                Rect::new(
                    content_box.origin.x + solution.first + solution.divider,
                    content_box.origin.y,
                    solution.second,
                    content_box.size.height,
                ),
            ),
            SplitDirection::Vertical => (
                Rect::new(
                    content_box.origin.x,
                    content_box.origin.y,
                    content_box.size.width,
                    solution.first,
                ),
                Rect::new(
                    content_box.origin.x,
                    content_box.origin.y + solution.first,
                    content_box.size.width,
                    solution.divider,
                ),
                Rect::new(
                    content_box.origin.x,
                    content_box.origin.y + solution.first + solution.divider,
                    content_box.size.width,
                    solution.second,
                ),
            ),
        };
        let mut laid = Vec::with_capacity(3);
        for (child, pane) in children.iter().take(2).zip([first_rect, second_rect]) {
            let margins = child.margin.resolve(ctx);
            let child_avail = Size::new(
                sub_available(pane.size.width, margins.left + margins.right),
                sub_available(pane.size.height, margins.top + margins.bottom),
            );
            let measured = measure_box(child, free_child_constraints(child_avail), ctx);
            let border_box = Rect::new(
                pane.origin.x + margins.left,
                pane.origin.y + margins.top,
                measured.size.width,
                measured.size.height,
            );
            laid.push(arrange_box(
                child,
                border_box,
                &measured,
                inherited_clip,
                ctx,
            ));
        }
        let mut divider_box = Box::new().background(tokens::BORDER_DEFAULT);
        match self.direction {
            SplitDirection::Horizontal => {
                divider_box.width = Some(SizeRule::fixed(SPLIT_DIVIDER_VISUAL));
                divider_box.height = Some(SizeRule::fill(FillWeight::ONE));
            }
            SplitDirection::Vertical => {
                divider_box.width = Some(SizeRule::fill(FillWeight::ONE));
                divider_box.height = Some(SizeRule::fixed(SPLIT_DIVIDER_VISUAL));
            }
        }
        let dividend_measured =
            measure_box(&divider_box, free_child_constraints(divider_rect.size), ctx);
        laid.push(arrange_box(
            &divider_box,
            divider_rect,
            &dividend_measured,
            inherited_clip,
            ctx,
        ));
        laid
    }
}
