//! 布局原语：HStack、VStack、Grid、Spacer、Adaptive 与 SplitPane。
//!
//! 设计依据：[layout-responsive.md](../../../docs/design/liyunian-gelv/layout-responsive.md)、
//! [component-api 契约](../../../docs/notes/2026-12-26/2026-12-26-component-api-contract.md) §3.8/§3.9/§4/§5.4/§5.6 与
//! [component-runtime.md](../../../docs/design/liyunian-gelv/component-runtime.md) §2/§6。
//!
//! # 公开面
//!
//! - [`HStack`] / [`VStack`]：主轴为横向/纵向的线性排列，支持 gap、主轴 `justify`（[`MainAxis`]）、
//!   交叉轴 `align`（[`CrossAxis`]，`Baseline` 只对 HStack 有效）与 `SizeRule` 宽高；默认 Hug、Start、无 gap。
//! - [`Grid`]：显式列轨道（[`GridTrack`]：Fixed / Fraction / Auto）+ 自动行，子项按行优先自动放格；
//!   缺 `columns` 是静态校验错误；无 span、无 dense packing。
//! - [`Spacer`]：零内容的 Fill 项，在 Stack 里只吃主轴剩余空间（交叉轴不拉伸）；放在 Grid/独立位置时
//!   填满可用宽度与高度。
//! - [`Adaptive`]：按内容可用内联宽度与主题断点 token 选 [`SizeClass`]（`< compact` → Compact、
//!   `>= expanded` → Expanded、否则 Medium），只测量/排布/命中选中方案。
//! - [`SplitPane`]：两窗格 + 分隔条，最小尺寸默认 `tokens::SPACE_7`；分隔条视觉宽度取 `tokens::BORDER_1`、
//!   命中区至少 `tokens::SPACE_3`（8dp），纯状态 [`SplitState`]（Clone 共享、内部可变）持有比例与
//!   调整后的第一窗格尺寸锚点。
//!
//! 所有公开参数只使用 token 句柄、闭集枚举、回调消息与子元素；不等宽/不等高的具体数值只能来自
//! 长度 token。布局不读主题明暗、不读业务数据、不做 IO；几何与溢出只描述给定时序下的确定结果。
//!
//! # Element 集成与 lowering（crate 内）
//!
//! 每个布局原语通过 `From` 转成 `Element<M>`；对应节点实现 crate 内 `ElementNode<M>`：`children()`
//! 返回逻辑子元素（Adaptive 返回全部方案、SplitPane 返回已设置的第一/第二窗格），`diagnostic()` 返回
//! 契约 §5.6 的静态诊断原文（如「VStack 不支持基线对齐（只有 HStack 支持）」「Adaptive 缺少 Compact 方案」
//! 「SplitPane 缺少第一窗格」「Grid 缺少列轨道」）。`Element::validate()` 的前序深度优先校验因此自动覆盖
//! 布局子树。
//!
//! [`lower_element`] 把任意已校验的 `Element<M>` 子树降成可测量的 [`Box`] + `ChildLayout` 协议：
//! `Box`（原样克隆）、`Text`（经调用方提供的 `TextLeafFactory` 产出 `LeafMeasure`）、嵌套布局节点与
//! `Spacer` 都在这里完成。`Adaptive` 的三个方案都会被降成子 Box，但 `ChildLayout` 的 `measure`/`arrange`
//! 只在内容可用内联宽度对应的方案上调用 `measure_box`/`arrange_box`，因此未选方案不参与测量、排布、命中；
//! 运行时挂载仍必须只对选中方案绑定句柄/语义（见 [`AdaptiveNode`] 的选择辅助函数与下方交接说明）。
//! `SplitPane` 的 `ChildLayout` 只读 [`SplitState`]（内部 `Arc<Mutex<_>>`，满足 `ChildLayout: Send + Sync`），
//! 不在测量/排布中写状态；调整、复位与消息由 [`SplitNode`] 上的 crate 内纯模型入口完成（见 §SplitPane 交接）。
//!
//! # 文本测量接点
//!
//! 文本排版集成（`typography::TextMeasure`，实现 `LeafMeasure`）在本任务撰写时尚未合入 main。本模块
//! 不复制排版测量、也不定义同名类型：`lower_element` 接受一个 `TextLeafFactory`（由运行时提供，返回
//! `Arc<dyn LeafMeasure>`），在排版集成就绪后用它把 `Text` 构造成 `typography::TextMeasure`（或任何
//! `LeafMeasure` 实现）；未提供工厂时，含 `Text` 的 lowering 返回可读错误而不是猜一个尺寸。纯 CPU 测试用
//! 确定性 mock `LeafMeasure` 覆盖 Text 路径。
//!
//! # SplitPane 交互交接（m4-focus / m4-host-runtime）
//!
//! 本模块交付纯模型：[`SplitNode::geometry`]（按最终内容矩形求两窗格、视觉分隔条与扩到至少 8dp 的
//! 命中矩形、最小压缩与溢出诊断 [`SPLIT_OVERFLOW_DIAGNOSTIC`]）、[`SplitNode::apply_drag`]、
//! [`SplitNode::apply_key`]（[`SplitKey::Decrease`]/[`SplitKey::Increase`]/[`SplitKey::Home`]/
//! [`SplitKey::End`]，步长 `tokens::SPACE_5`）与 [`SplitNode::apply_reset`]（双击/程序复位共用）。
//! 拖动期间 `on_resize` 只在实际值变化时给出消息，运行时负责节流并保证最终值准确；`on_reset` 每次复位
//! 动作给一次；`draggable == false` 时拖动与键盘调整是无操作，双击复位由运行时跳过（程序复位仍可显式
//! 调用 `apply_reset`/`SplitState::reset`）。指针捕获、焦点与键盘映射、双击识别、光标由 m4-focus/运行时
//! 负责：按下时记录 `grab_offset = pointer_inline - divider_inline_start`、捕获指针，移动时以绝对内联坐标
//! 调用 `apply_drag`，松开结束；方向键映射为 Decrease/Increase（Horizontal: ←/→，Vertical: ↑/↓），
//! Home/End 到最小优先的约束边界；把分隔条作为带名称的 separator 语义节点。运行时在每次布局后可用
//! [`SplitNode::anchor_layout`] 记录当前第一窗格尺寸：之后容器 resize 先保持该尺寸再按 min 压缩；未锚定时
//! 初始与 reset 后的布局按比例分配。

use std::any::Any;
use std::sync::{Arc, Mutex, MutexGuard};

use gelv_token::{Color, Elevation, Length, Token};

use crate::accessible_name::AccessibleName;
use crate::box_model::{
    Box, ChildLayout, ChildMeasure, Constraints, Edges, FillRequest, FillWeight, IntrinsicSize,
    LaidOutBox, LeafMeasure, MeasureResult, Overflow, SizeRule, allocate_fill, arrange_box,
    arrange_positioned_child, free_child_constraints, measure_box,
};
use crate::contract::LayoutContext;
use crate::element::{Element, ElementNode};
use crate::error::UiError;
use crate::geometry::{Point, Rect, Size};
use crate::motion::Activity;
use crate::theme::Theme;
use crate::tokens;
use crate::typography::{FontCatalog, MeasureShaper, Text, TextMeasure};

mod adaptive;
mod frame;
mod grid;
mod lowering;
mod split;
mod stack;
#[cfg(test)]
mod tests;

pub use adaptive::Adaptive;
pub(crate) use adaptive::AdaptiveNode;
pub use frame::Frame;
pub use grid::{Grid, Spacer};
pub(crate) use lowering::{
    LayoutNodeKind, LowerHook, LowerStep, TextLeafFactory, lower_element_at,
    lower_element_with_hook, typography_text_factory,
};
pub use split::SplitPane;
pub(crate) use split::{SplitGeometry, SplitKey, SplitNode};
pub use stack::{HStack, VStack};

/// VStack 使用基线对齐时的静态诊断（契约 §5.6 原文）。
const VSTACK_BASELINE_DIAGNOSTIC: &str = "VStack 不支持基线对齐（只有 HStack 支持）";

/// Grid 未提供任何列轨道时的静态诊断。
const GRID_MISSING_COLUMNS_DIAGNOSTIC: &str = "Grid 缺少列轨道";

/// Adaptive 缺少三种尺寸类方案时的静态诊断（按 Compact → Medium → Expanded 顺序报告第一条）。
const ADAPTIVE_MISSING_COMPACT_DIAGNOSTIC: &str = "Adaptive 缺少 Compact 方案";

const ADAPTIVE_MISSING_MEDIUM_DIAGNOSTIC: &str = "Adaptive 缺少 Medium 方案";

const ADAPTIVE_MISSING_EXPANDED_DIAGNOSTIC: &str = "Adaptive 缺少 Expanded 方案";

/// SplitPane 缺少窗格时的静态诊断。
const SPLIT_MISSING_FIRST_DIAGNOSTIC: &str = "SplitPane 缺少第一窗格";

const SPLIT_MISSING_SECOND_DIAGNOSTIC: &str = "SplitPane 缺少第二窗格";

/// SplitPane 两窗格最小尺寸之和超过可用内联尺寸时的诊断文本（契约 §5.6 原文；按窗口/容器布局阶段报告）。
pub(crate) const SPLIT_OVERFLOW_DIAGNOSTIC: &str =
    "SplitPane 溢出：min_first + min_second > 可用宽度";

/// 分隔条视觉宽度 token（与边界线同一 token 刻度）。
const SPLIT_DIVIDER_VISUAL: Token<Length> = tokens::BORDER_1;

/// 分隔条最小命中区 token（`space.3` = 8dp）；命中区是该值与视觉宽度的较大者。
const SPLIT_DIVIDER_HIT_MIN: Token<Length> = tokens::SPACE_3;

/// 分隔条键盘调整步长 token（`space.5` = 16dp）。
const SPLIT_KEY_STEP: Token<Length> = tokens::SPACE_5;

/// 线性布局的主轴对齐方式（HStack 的 x 轴 / VStack 的 y 轴）。
///
/// 剩余空间为负（内容溢出）时所有对齐都退化为 Start，保证间隙不为负、不产生负尺寸；只有
/// `SpaceBetween` 在剩余为正时把空隙均分到相邻项之间。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MainAxis {
    /// 从主轴起点依次放置。
    Start,
    /// 剩余空间均分在内容两侧（剩余为负时退化为 Start）。
    Center,
    /// 内容靠主轴终点（剩余为负时退化为 Start）。
    End,
    /// 首项在起点、末项在终点，剩余空隙均分到相邻项之间；剩余为负时退化为 Start 且间隙不为负。
    SpaceBetween,
}

/// 线性布局的交叉轴对齐方式。
///
/// `Baseline` 只对 HStack 有效：把各子项的基线（无内容基线的 Box 用底边回退基线）对齐到最高基线；
/// VStack 使用 `Baseline` 是静态校验错误（见 [`VStack`]）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CrossAxis {
    /// 交叉轴起点对齐（含子项前侧 margin）。
    Start,
    /// 交叉轴居中（剩余为负时退化为 Start）。
    Center,
    /// 交叉轴终点对齐（剩余为负时退化为 Start）。
    End,
    /// 按子项基线对齐；仅 HStack 支持。
    Baseline,
}

/// 响应式尺寸类：由 Adaptive 所在容器的可用内联宽度与主题断点 token 决定。
///
/// `< layout.breakpoint.compact` 为 Compact，`>= layout.breakpoint.expanded` 为 Expanded，其余为 Medium。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SizeClass {
    /// 窄于 compact 断点。
    Compact,
    /// 介于 compact 与 expanded 之间（含 compact 边界、不含 expanded 边界）。
    Medium,
    /// 大于等于 expanded 断点。
    Expanded,
}

impl SizeClass {
    /// 在方案数组中的固定索引（Compact=0、Medium=1、Expanded=2）。
    fn index(self) -> usize {
        match self {
            Self::Compact => 0,
            Self::Medium => 1,
            Self::Expanded => 2,
        }
    }
}

/// Grid 的列轨道：长度 token 固定列、相对权重分数列或按内容固有宽度收缩的 Auto 列。
///
/// 只支持显式列与自动行；没有 span、dense packing 或显式行轨道。分数列权重 0 归一为 1。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum GridTrack {
    /// 固定列宽（来自长度 token）。
    Fixed(Token<Length>),
    /// 按权重分享扣除固定列、Auto 列与列 gap 后的剩余宽度；权重 0 归一为 1。
    Fraction(u16),
    /// 列宽取该列子项的最大固有宽度（含子项 margin）。
    Auto,
}

impl GridTrack {
    /// 固定列轨道构造器。
    #[must_use]
    pub const fn fixed(length: Token<Length>) -> Self {
        Self::Fixed(length)
    }

    /// 分数列轨道构造器；权重 0 按 1 处理。
    #[must_use]
    pub const fn fraction(weight: u16) -> Self {
        if weight == 0 {
            Self::Fraction(1)
        } else {
            Self::Fraction(weight)
        }
    }

    /// Auto 列轨道构造器。
    #[must_use]
    pub const fn auto() -> Self {
        Self::Auto
    }
}

/// 分隔方向：Horizontal 为左右两窗格（分隔条竖直），Vertical 为上下两窗格（分隔条水平）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SplitDirection {
    /// 左右两窗格、竖直分隔条，按宽度分割。
    Horizontal,
    /// 上下两窗格、水平分隔条，按高度分割。
    Vertical,
}

/// 初始分隔比例：百分比 1..=99，0 归一为 1，≥100 归一为 99。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplitRatio(u8);

impl SplitRatio {
    /// 第一窗格的初始百分比；夹到 `1..=99`。
    #[must_use]
    pub const fn percent(first_percent: u8) -> Self {
        if first_percent < 1 {
            Self(1)
        } else if first_percent > 99 {
            Self(99)
        } else {
            Self(first_percent)
        }
    }

    /// 当前百分比（`1..=99`）。
    #[must_use]
    pub const fn first_percent(self) -> u8 {
        self.0
    }

    /// 等分比例（50%）。
    pub const HALF: Self = Self(50);
}

/// 分隔状态的共享句柄：Clone 共享同一份内部可变状态。
///
/// 状态持有初始比例、当前名义比例与一个可选的第一窗格尺寸锚点（dp）：
/// - 初始与 reset 后的布局按比例分配；
/// - 用户拖拽/键盘调整后，第一窗格的实际尺寸被锚定，之后容器 resize 先保持该尺寸、不足时再按 min 压缩；
/// - 运行时在每次布局后调用 `SplitNode::anchor_layout` 可把当前第一窗格尺寸记入锚点，使首次布局后
///   的 resize 也保持窗格尺寸（不调用时初始/复位为比例语义）；
/// - 两个 Clone 共享同一份状态，任一克隆上的调整/复位对所有克隆立即可见。
#[derive(Clone)]
pub struct SplitState {
    inner: Arc<Mutex<SplitStateInner>>,
}

/// SplitState 的内部状态；由互斥锁保护，使共享句柄可跨 `ChildLayout: Send + Sync` 边界只读。
#[derive(Clone, Copy, Debug)]
struct SplitStateInner {
    initial: SplitRatio,
    fraction: f32,
    pinned_first: Option<f64>,
}

impl SplitStateInner {
    /// 用比例构造内部状态（无尺寸锚点）。
    fn new(initial: SplitRatio) -> Self {
        Self {
            initial,
            fraction: f32::from(initial.first_percent()) / 100.0,
            pinned_first: None,
        }
    }

    /// 初始比例对应的 0..=1 小数。
    fn initial_fraction(&self) -> f32 {
        f32::from(self.initial.first_percent()) / 100.0
    }
}

impl SplitState {
    /// 用初始比例创建共享状态；此时没有尺寸锚点，首次布局按比例分配。
    #[must_use]
    pub fn new(initial: SplitRatio) -> Self {
        Self {
            inner: Arc::new(Mutex::new(SplitStateInner::new(initial))),
        }
    }

    /// 当前第一窗格名义占比（0..=1）的只读快照；调整/复位后立即反映同一句柄上的变化。
    #[must_use]
    pub fn first_fraction(&self) -> f32 {
        self.lock().fraction.clamp(0.0, 1.0)
    }

    /// 回到初始比例并清除尺寸锚点（等价双击分隔条；与拖拽/键盘共用同一条状态更新路径）。
    ///
    /// 页面直接调用本方法不会发出 `SplitPane::on_reset` 消息；需要消息时由运行时走
    /// `SplitNode::apply_reset`（同一状态转换 + 一次 on_reset）。
    pub fn reset(&self) {
        let mut inner = self.lock();
        inner.fraction = inner.initial_fraction();
        inner.pinned_first = None;
    }

    /// 加锁读取内部状态；锁中毒时恢复内部值（状态是纯数据，不因 panic 失效）。
    fn lock(&self) -> MutexGuard<'_, SplitStateInner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// 布局只读快照。
    fn snapshot(&self) -> SplitStateInner {
        *self.lock()
    }

    /// 拖拽/键盘调整：写入新的第一窗格占比与实际尺寸锚点（dp）。
    fn apply_adjusted(&self, first: f64, usable: f64) {
        let mut inner = self.lock();
        let first = finite_non_negative(first);
        let usable = finite_non_negative(usable);
        inner.fraction = if usable > 0.0 {
            (first / usable).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        inner.pinned_first = Some(first);
    }

    /// 运行时布局后锚定：记录当前第一窗格尺寸，并把名义占比更新为当前实际占比。
    fn anchor_first_size(&self, first: f64, usable: f64) {
        self.apply_adjusted(first, usable);
    }

    /// 复位并返回状态是否真的改变（用于决定是否需要额外重建；on_reset 消息按动作发一次）。
    fn reset_changed(&self) -> bool {
        let mut inner = self.lock();
        let initial_fraction = inner.initial_fraction();
        let changed = inner.pinned_first.is_some()
            || (inner.fraction - initial_fraction).abs() > f32::EPSILON;
        inner.fraction = initial_fraction;
        inner.pinned_first = None;
        changed
    }
}

/// 线性布局的轴（同时用于布局计算与 Spacer 的轴向提示）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
    /// 主轴为 x：横向排列。
    Horizontal,
    /// 主轴为 y：纵向排列。
    Vertical,
}

impl Axis {
    /// 取尺寸在主轴上的分量。
    fn main(self, size: Size) -> f64 {
        match self {
            Self::Horizontal => size.width,
            Self::Vertical => size.height,
        }
    }

    /// 取尺寸在交叉轴上的分量。
    fn cross(self, size: Size) -> f64 {
        match self {
            Self::Horizontal => size.height,
            Self::Vertical => size.width,
        }
    }

    /// 由主轴与交叉轴分量组装尺寸。
    fn size(self, main: f64, cross: f64) -> Size {
        match self {
            Self::Horizontal => Size::new(main, cross),
            Self::Vertical => Size::new(cross, main),
        }
    }

    /// 取点的主轴/交叉轴坐标。
    fn point(self, main: f64, cross: f64) -> Point {
        match self {
            Self::Horizontal => Point::new(main, cross),
            Self::Vertical => Point::new(cross, main),
        }
    }

    /// 子项 margin 在主轴两侧占用的总和。
    fn main_margins(self, margins: Edges) -> f64 {
        match self {
            Self::Horizontal => margins.left + margins.right,
            Self::Vertical => margins.top + margins.bottom,
        }
    }

    /// 子项 margin 在主轴的起始侧（左/上）。
    fn main_margin_start(self, margins: Edges) -> f64 {
        match self {
            Self::Horizontal => margins.left,
            Self::Vertical => margins.top,
        }
    }

    /// 子项 margin 在主轴的结束侧（右/下）。
    fn main_margin_end(self, margins: Edges) -> f64 {
        match self {
            Self::Horizontal => margins.right,
            Self::Vertical => margins.bottom,
        }
    }

    /// 子项 margin 在交叉轴两侧占用的总和。
    fn cross_margins(self, margins: Edges) -> f64 {
        match self {
            Self::Horizontal => margins.top + margins.bottom,
            Self::Vertical => margins.left + margins.right,
        }
    }

    /// 子项 margin 在交叉轴的起始侧（上/左）。
    fn cross_margin_start(self, margins: Edges) -> f64 {
        match self {
            Self::Horizontal => margins.top,
            Self::Vertical => margins.left,
        }
    }

    /// 读取子项在该轴上的尺寸规则（主轴）。
    fn main_rule(self, child: &Box) -> Option<SizeRule> {
        match self {
            Self::Horizontal => child.width,
            Self::Vertical => child.height,
        }
    }
}

/// Spacer 在不同父布局里的填充轴：Stack 只填主轴，Grid 填列宽，其余（根/Adaptive/SplitPane 窗格）填满两轴。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpacerFill {
    /// 宽高都 Fill。
    Both,
    /// 只沿水平轴 Fill（HStack 主轴 / Grid 单元）。
    Horizontal,
    /// 只沿垂直轴 Fill（VStack 主轴）。
    Vertical,
}

/// 数值清洗：非有限与负值归 0（保留正无穷表示无界可用空间）。
fn sanitize_available(value: f64) -> f64 {
    if value.is_nan() || value < 0.0 {
        0.0
    } else {
        value
    }
}

/// 有限非负值；非有限与负值归 0。
fn finite_non_negative(value: f64) -> f64 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// 从可用空间中扣除保留量；无界保持无界，结果不小于 0。
fn sub_available(available: f64, reserve: f64) -> f64 {
    if available.is_infinite() {
        f64::INFINITY
    } else {
        (available - reserve).max(0.0)
    }
}

/// 长度 token 解析为非负 dp（未设置按 0）。
fn token_dp(token: Option<Token<Length>>, ctx: &LayoutContext<'_>) -> f64 {
    token.map_or(0.0, |token| finite_non_negative(ctx.length_dp(token)))
}

/// 合并两份溢出诊断：各方向取最大，保留无界 Fill 标记。
fn merge_overflow(mut target: Overflow, other: Overflow) -> Overflow {
    target.width = target.width.max(other.width);
    target.height = target.height.max(other.height);
    target.unbounded_fill |= other.unbounded_fill;
    target
}

/// 解析子项在某轴上的 min/max 边界（border box，不含 margin）。
fn main_bounds(child: &Box, axis: Axis, ctx: &LayoutContext<'_>) -> (f64, f64) {
    let (min_value, max_value) = match axis {
        Axis::Horizontal => (child.min_width, child.max_width),
        Axis::Vertical => (child.min_height, child.max_height),
    };
    let min = finite_non_negative(min_value.resolved(ctx));
    let max = max_value.map_or(f64::INFINITY, |value| {
        let dp = value.resolved(ctx);
        if dp.is_nan() { min } else { dp.max(min) }
    });
    (min, max)
}

/// 从内容约束读取可用的宽高（清洗后的 dp 尺寸）；各布局 `ChildLayout::measure` 共用同一提取。
fn content_available(content: Constraints) -> Size {
    Size::new(
        sanitize_available(content.available_width),
        sanitize_available(content.available_height),
    )
}

/// 排布 Stack/Grid/Frame 的流内与出流子项：出流子项按显式定位复用 `arrange_positioned_child`；
/// 流内子项由 `slot_at` 给出相对内容区原点的位置与测量结果；输出按逻辑子项顺序。
fn arrange_flow_children(
    children: &[Box],
    content_box: Rect,
    inherited_clip: Option<Rect>,
    ctx: &LayoutContext<'_>,
    slot_at: impl Fn(usize) -> Option<(Point, MeasureResult)>,
) -> Vec<LaidOutBox> {
    let mut laid: Vec<Option<LaidOutBox>> = (0..children.len()).map(|_| None).collect();
    for (index, child) in children.iter().enumerate() {
        if child.is_out_of_flow() {
            laid[index] = Some(arrange_positioned_child(
                child,
                content_box,
                content_box,
                inherited_clip,
                ctx,
            ));
            continue;
        }
        let (position, measured) = slot_at(index).expect("流内子项必须已求解");
        let border_box = Rect::new(
            content_box.origin.x + position.x,
            content_box.origin.y + position.y,
            measured.size.width,
            measured.size.height,
        );
        laid[index] = Some(arrange_box(
            child,
            border_box,
            &measured,
            inherited_clip,
            ctx,
        ));
    }
    laid.into_iter()
        .map(|item| item.expect("每个子项都必须排布"))
        .collect()
}

/// 当前内容可用内联宽度对应的尺寸类（读取主题的 compact/expanded 断点 token）。
fn size_class_for(ctx: &LayoutContext<'_>, inline_width: f64) -> SizeClass {
    let compact = ctx.length_dp(tokens::BREAKPOINT_COMPACT);
    let expanded = ctx.length_dp(tokens::BREAKPOINT_EXPANDED);
    let width = if inline_width.is_nan() || inline_width < 0.0 {
        0.0
    } else {
        inline_width
    };
    if width < compact {
        SizeClass::Compact
    } else if width >= expanded {
        SizeClass::Expanded
    } else {
        SizeClass::Medium
    }
}

/// 按主题断点 token 选择尺寸类（供运行时在挂载前确定选中方案时复用同一判定）。
pub(crate) fn select_size_class(theme: &Theme, inline_width: f64) -> SizeClass {
    let ctx = LayoutContext::new(theme, Size::default());
    size_class_for(&ctx, inline_width)
}
