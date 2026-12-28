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

#![allow(dead_code)] // lowering 与 SplitPane 的 crate 内交互钩子由 m4-host-runtime / m4-focus 消费；当前切片先交付纯模型与测试。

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

/// HStack：横向线性布局，主轴为 x 轴。
///
/// 默认无 gap、主轴 Start、交叉轴 Start、宽高 Hug（不拉伸）；需要填满的轴显式声明 `SizeRule::fill`。
pub struct HStack<M: Clone + 'static> {
    gap: Option<Token<Length>>,
    justify: MainAxis,
    align: CrossAxis,
    width: SizeRule,
    height: SizeRule,
    children: Vec<Element<M>>,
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

    /// 交叉轴对齐（默认 Start；HStack 支持 Baseline）。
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
    gap: Option<Token<Length>>,
    justify: MainAxis,
    align: CrossAxis,
    width: SizeRule,
    height: SizeRule,
    children: Vec<Element<M>>,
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

    /// 交叉轴对齐（默认 Start）；传 `CrossAxis::Baseline` 会得到静态诊断。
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

impl<M: Clone + 'static> Default for VStack<M> {
    fn default() -> Self {
        Self::new()
    }
}

/// Grid：显式列轨道的二维排布（自动行、行优先自动放格、无 span）。
///
/// 默认无行列 gap、宽高 Hug。`columns` 必填；未设置或为空是静态校验错误「Grid 缺少列轨道」。
pub struct Grid<M: Clone + 'static> {
    columns: Vec<GridTrack>,
    column_gap: Option<Token<Length>>,
    row_gap: Option<Token<Length>>,
    width: SizeRule,
    height: SizeRule,
    children: Vec<Element<M>>,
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

/// Adaptive：按内容可用内联宽度在 Compact / Medium / Expanded 三个完整方案间选择，只挂载选中方案。
///
/// 三个方案都必填；缺任一方案是静态校验错误（按 Compact → Medium → Expanded 报告第一条）。
/// 默认宽高为 `SizeRule::fill(FillWeight::ONE)`（填满可用空间）；方案子树共享父层句柄，未选方案不参与
/// 测量、排布、命中与语义绑定。
pub struct Adaptive<M: Clone + 'static> {
    plans: Vec<Element<M>>,
    plan_present: [bool; 3],
    width: SizeRule,
    height: SizeRule,
}

impl<M: Clone + 'static> Adaptive<M> {
    /// 创建尚无方案的 Adaptive（默认 Fill(1)/Fill(1)）。
    #[must_use]
    pub fn new() -> Self {
        Self {
            plans: Vec::new(),
            plan_present: [false; 3],
            width: SizeRule::fill(FillWeight::ONE),
            height: SizeRule::fill(FillWeight::ONE),
        }
    }

    /// 设置 Compact 方案。
    #[must_use]
    pub fn compact(mut self, plan: impl Into<Element<M>>) -> Self {
        self.set_plan(SizeClass::Compact, plan.into());
        self
    }

    /// 设置 Medium 方案。
    #[must_use]
    pub fn medium(mut self, plan: impl Into<Element<M>>) -> Self {
        self.set_plan(SizeClass::Medium, plan.into());
        self
    }

    /// 设置 Expanded 方案。
    #[must_use]
    pub fn expanded(mut self, plan: impl Into<Element<M>>) -> Self {
        self.set_plan(SizeClass::Expanded, plan.into());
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

    /// 写入/替换某个尺寸类的方案，并保持逻辑子元素顺序为 Compact、Medium、Expanded。
    fn set_plan(&mut self, class: SizeClass, plan: Element<M>) {
        let index = class.index();
        if self.plan_present[index] {
            let position = self.plan_position(index);
            self.plans[position] = plan;
        } else {
            let position = self.plan_position(index);
            self.plans.insert(position, plan);
            self.plan_present[index] = true;
        }
    }

    /// 某个尺寸类方案在 `plans` 中的位置（前面已存在的方案数）。
    fn plan_position(&self, index: usize) -> usize {
        (0..index).filter(|&i| self.plan_present[i]).count()
    }
}

impl<M: Clone + 'static> Default for Adaptive<M> {
    fn default() -> Self {
        Self::new()
    }
}

/// SplitPane：两个窗格加可拖拽分隔条。
///
/// `direction` 决定分割轴；`state` 是父层持有的共享句柄。第一/第二窗格都必填（缺失是静态校验错误）；
/// 最小尺寸默认 `tokens::SPACE_7`（32dp），`draggable` 默认 true，分隔条名称默认「调整窗格大小」，
/// 宽高默认 `SizeRule::fill(FillWeight::ONE)`。分隔条视觉宽度取 `tokens::BORDER_1`、命中区至少
/// `tokens::SPACE_3`（8dp）。容器 resize 先保持窗格尺寸（经状态锚点/运行时锚定）再按 min 压缩；
/// 两窗格 min 之和超过可用内联尺寸时保留最小尺寸并报告溢出（运行时诊断原文见
/// [`SPLIT_OVERFLOW_DIAGNOSTIC`]），不产生负尺寸。
pub struct SplitPane<M: Clone + 'static> {
    direction: SplitDirection,
    state: SplitState,
    children: Vec<Element<M>>,
    first_pos: Option<usize>,
    second_pos: Option<usize>,
    min_first: Token<Length>,
    min_second: Token<Length>,
    draggable: bool,
    divider_name: AccessibleName,
    width: SizeRule,
    height: SizeRule,
    on_resize: Option<M>,
    on_reset: Option<M>,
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
    axis: Axis,
    gap: Option<Token<Length>>,
    justify: MainAxis,
    align: CrossAxis,
    width: SizeRule,
    height: SizeRule,
    min_width: Option<Token<Length>>,
    min_height: Option<Token<Length>>,
    padding: Option<Token<Length>>,
    padding_x: Option<Token<Length>>,
    padding_y: Option<Token<Length>>,
    background: Option<Token<Color>>,
    border: Option<(Token<Color>, Token<Length>)>,
    radius: Option<Token<Length>>,
    elevation: Option<Token<Elevation>>,
    clip: bool,
    activity: Option<Activity>,
    children: Vec<Element<M>>,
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
struct FrameNode<M: Clone + 'static> {
    frame: Frame<M>,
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

impl<M: Clone + 'static> From<Adaptive<M>> for Element<M> {
    /// 把 Adaptive 构造成元素节点；三个方案都作为逻辑子元素参与静态校验。
    fn from(adaptive: Adaptive<M>) -> Self {
        Self::from_node(AdaptiveNode {
            plans: adaptive.plans,
            plan_present: adaptive.plan_present,
            width: adaptive.width,
            height: adaptive.height,
        })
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

    /// 子项 margin 在交叉轴的结束侧（下/右）。
    fn cross_margin_end(self, margins: Edges) -> f64 {
        match self {
            Self::Horizontal => margins.bottom,
            Self::Vertical => margins.right,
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

/// HStack/VStack 共用节点：按轴区分布局与 kind。
struct StackNode<M: Clone + 'static> {
    axis: Axis,
    gap: Option<Token<Length>>,
    justify: MainAxis,
    align: CrossAxis,
    width: SizeRule,
    height: SizeRule,
    children: Vec<Element<M>>,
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

/// Grid 节点。
struct GridNode<M: Clone + 'static> {
    columns: Vec<GridTrack>,
    column_gap: Option<Token<Length>>,
    row_gap: Option<Token<Length>>,
    width: SizeRule,
    height: SizeRule,
    children: Vec<Element<M>>,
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
struct SpacerNode;

impl<M: Clone + 'static> ElementNode<M> for SpacerNode {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        "spacer"
    }
}

/// Adaptive 节点（crate 内可见：运行时挂载可按选中尺寸类只绑定对应方案）。
pub(crate) struct AdaptiveNode<M: Clone + 'static> {
    plans: Vec<Element<M>>,
    plan_present: [bool; 3],
    width: SizeRule,
    height: SizeRule,
}

impl<M: Clone + 'static> AdaptiveNode<M> {
    /// 某个尺寸类方案在 `plans` 中的位置（前面已存在的方案数）；方案缺失时为 `None`。
    fn plan_position(&self, class: SizeClass) -> Option<usize> {
        let index = class.index();
        if self.plan_present[index] {
            Some((0..index).filter(|&i| self.plan_present[i]).count())
        } else {
            None
        }
    }

    /// 当前内容可用内联宽度对应的尺寸类（读取主题断点 token）。
    ///
    /// 判定不依赖节点自身数据，但保留实例方法让运行时在节点上直接调用。
    #[allow(clippy::unused_self)]
    pub(crate) fn size_class(&self, theme: &Theme, inline_width: f64) -> SizeClass {
        select_size_class(theme, inline_width)
    }

    /// 选中尺寸类对应的方案（`None` 表示该方案缺失，静态校验应先失败）。
    pub(crate) fn selected_plan(&self, theme: &Theme, inline_width: f64) -> Option<&Element<M>> {
        let class = self.size_class(theme, inline_width);
        self.plan_position(class)
            .map(|position| &self.plans[position])
    }

    /// 某个尺寸类的方案是否已设置。
    pub(crate) fn has_plan(&self, class: SizeClass) -> bool {
        self.plan_present[class.index()]
    }
}

impl<M: Clone + 'static> ElementNode<M> for AdaptiveNode<M> {
    fn diagnostic(&self) -> Option<String> {
        if !self.plan_present[0] {
            Some(ADAPTIVE_MISSING_COMPACT_DIAGNOSTIC.to_owned())
        } else if !self.plan_present[1] {
            Some(ADAPTIVE_MISSING_MEDIUM_DIAGNOSTIC.to_owned())
        } else if !self.plan_present[2] {
            Some(ADAPTIVE_MISSING_EXPANDED_DIAGNOSTIC.to_owned())
        } else {
            None
        }
    }

    fn children(&self) -> &[Element<M>] {
        &self.plans
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        "adaptive"
    }
}

/// SplitPane 节点（crate 内可见：运行时/焦点用 [`SplitNode::geometry`]、[`SplitNode::apply_drag`]、
/// [`SplitNode::apply_key`] 与 [`SplitNode::apply_reset`] 完成纯模型交互）。
pub(crate) struct SplitNode<M: Clone + 'static> {
    direction: SplitDirection,
    state: SplitState,
    children: Vec<Element<M>>,
    first_pos: Option<usize>,
    second_pos: Option<usize>,
    min_first: Token<Length>,
    min_second: Token<Length>,
    draggable: bool,
    divider_name: AccessibleName,
    width: SizeRule,
    height: SizeRule,
    on_resize: Option<M>,
    on_reset: Option<M>,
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

/// 文本 lowering 接点：运行时把拥有的 `Text` 转成 `LeafMeasure`。
///
/// 工厂必须纯函数：同一 `Text` 返回具备同一测量行为的叶测量器；它只在 lowering 时调用一次。未提供工厂时，
/// 含 `Text` 的 lowering 返回可读错误而不猜尺寸。排版集成已合入后，运行时可直接用
/// [`typography_text_factory`] 把公开 `typography::TextMeasure` 适配成该工厂。
pub(crate) type TextLeafFactory =
    Arc<dyn Fn(Text) -> Result<Arc<dyn LeafMeasure>, UiError> + Send + Sync>;

/// 用公开的 `typography::TextMeasure`（实现 `LeafMeasure`）构造 lowering 文本工厂。
///
/// 运行时持有字体目录、主题与可共享测量 Shaper（窗口会话里记录的真实塑形快照或测试 mock）；每个 `Text`
/// 节点 lowering 时新建 `TextMeasure`。主题/缩放/字体变化时运行时重建快照与工厂。
pub(crate) fn typography_text_factory(
    catalog: Arc<FontCatalog>,
    theme: Theme,
    shaper: Arc<dyn MeasureShaper>,
) -> TextLeafFactory {
    Arc::new(move |text: Text| {
        Ok(Arc::new(TextMeasure::new(
            text,
            Arc::clone(&catalog),
            theme.clone(),
            Arc::clone(&shaper),
        )) as Arc<dyn LeafMeasure>)
    })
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

/// 把一个已校验的 `Element<M>` 子树 lowering 成可测量的 [`Box`]（根为布局/内容 Box）。
///
/// - `Box` 原样克隆；`Text` 经 `text_leaf` 工厂得到 `LeafMeasure`，Box 宽高 Hug；
/// - 嵌套布局节点递归 lowering；`Spacer` 按父布局轴得到 Fill 规则；
/// - `Adaptive` 的三个方案都降成子 Box，由 `AdaptiveLayout` 在 measure/arrange 中只调用选中方案；
/// - 未知节点类别（后续交互/滚动/浮层等）返回可读错误，由运行时在这些原语落地后扩展分派。
///
/// # Errors
///
/// 先调用 `element.validate()`：静态诊断（含布局的静态诊断）以 `UiError` 返回；缺失 `TextLeafFactory`
/// 的 `Text` 节点或尚不支持的节点类别也返回 `UiError`。
/// lowering 的扩展点：运行时通过它把交互/包装节点（`Pressable`/`FocusScope`/语义包装等）降为 Box。
///
/// `lower` 在 Box/Text/布局原语分支都未命中、即将报「未知节点类别」之前被调用：返回 `Some(Box)`
/// 表示该节点已被扩展降为 Box（hook 内部可用 `lower_element_with_hook` 递归降低其内容元素、
/// 并传入同一个 hook 以处理嵌套交互节点）；返回 `None` 则继续原有的未知类别错误。`lower_element`
/// 使用恒返回 `None` 的 [`NoLowerHook`]，公开 API、布局语义与诊断不变。
pub(crate) trait LowerHook<M: Clone + 'static> {
    /// 尝试降低一个未被 Box/Text/布局原语分支处理的元素；`Ok(None)` 交回默认错误。
    ///
    /// `box_path` 是该元素对应的 lowered Box 子项索引路径（内容根与交互节点占用同一槽位）；
    /// `access` 是元素身份路径（布局子项 `Child(i)`、交互节点内容下降 `Content`），用于运行时按身份
    /// 登记目标/作用域并把命中结果映射回元素。
    fn lower(
        &mut self,
        element: &Element<M>,
        box_path: &[usize],
        access: &[LowerStep],
    ) -> Result<Option<Box>, UiError>;

    /// 布局原语节点进入 lowering 时的通知（`Adaptive` 的方案选择、`SplitPane` 的分隔条与窗格
    /// 几何都需要运行时在布局后按同一 lowered 路径找回节点）；默认实现忽略。
    fn layout_node(
        &mut self,
        _element: &Element<M>,
        _box_path: &[usize],
        _access: &[LowerStep],
        _kind: LayoutNodeKind,
    ) {
    }
}

/// 元素身份路径的一步：布局子项按声明序号下降，或进入交互节点的内容子树（`Pressable`/`FocusScope`）。
/// `SemanticWrapper` 透明（不产生步骤）；运行时用它推导稳定的 `FocusId`/`PointerTargetId`/`ScopeId`
/// 与缓存键。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum LowerStep {
    /// 布局/元素子项序号（与 `ElementNode::children()` 顺序一致）。
    Child(usize),
    /// 进入交互节点求值后的内容子树。
    Content,
    /// 虚拟列表实现项的稳定段（`/@<id>`；数字 id 在滚动回收与重建之间保持不变）。
    ItemId(usize),
}

/// 需要通知运行时的布局原语类别。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayoutNodeKind {
    /// `Adaptive`：运行时在布局后按内容宽度确定选中方案，只激活选中方案里的目标。
    Adaptive,
    /// `SplitPane`：运行时在布局后取两窗格/分隔条几何并登记分隔条目标。
    Split,
}

/// `lower_element` 使用的默认 hook：不接管任何节点（未知类别仍按原错误报告）。
struct NoLowerHook;

impl<M: Clone + 'static> LowerHook<M> for NoLowerHook {
    fn lower(
        &mut self,
        _element: &Element<M>,
        _box_path: &[usize],
        _access: &[LowerStep],
    ) -> Result<Option<Box>, UiError> {
        Ok(None)
    }
}

/// 带扩展 hook 的 lowering 入口：[`lower_element`] 的通用形式。
///
/// 先做 `element.validate()`（静态诊断以 `UiError` 返回），再与 `lower_element` 相同的递归；
/// 布局原语子元素（HStack/VStack/Grid/Adaptive 各方案/SplitPane 两窗格）都会用同一个 hook
/// 递归降低，因此交互节点可嵌套在任意布局容器里。
///
/// # Errors
///
/// 静态诊断、缺 `TextLeafFactory` 的 `Text`、hook 返回的错误或未接管的未知节点类别时返回 `UiError`。
pub(crate) fn lower_element_with_hook<M: Clone + 'static>(
    element: &Element<M>,
    text_leaf: Option<&TextLeafFactory>,
    hook: &mut dyn LowerHook<M>,
) -> Result<Box, UiError> {
    lower_element_at(element, text_leaf, &[], &[], hook)
}

/// 在给定 lowered Box 槽位与元素身份路径上 lowering 一棵子树（交互节点 hook 降低内容子树时复用同一槽位）。
///
/// # Errors
///
/// 同 [`lower_element_with_hook`]。
pub(crate) fn lower_element_at<M: Clone + 'static>(
    element: &Element<M>,
    text_leaf: Option<&TextLeafFactory>,
    box_path: &[usize],
    access: &[LowerStep],
    hook: &mut dyn LowerHook<M>,
) -> Result<Box, UiError> {
    element.validate()?;
    let mut box_path = box_path.to_vec();
    let mut access = access.to_vec();
    lower_inner(
        element,
        text_leaf,
        SpacerFill::Both,
        hook,
        &mut box_path,
        &mut access,
    )
}

/// 默认 lowering 入口（等价于 `lower_element_with_hook` + 恒 `None` 的 [`NoLowerHook`]）。
pub(crate) fn lower_element<M: Clone + 'static>(
    element: &Element<M>,
    text_leaf: Option<&TextLeafFactory>,
) -> Result<Box, UiError> {
    let mut hook = NoLowerHook;
    lower_element_with_hook(element, text_leaf, &mut hook)
}

/// 递归 lowering 实现；`spacer_fill` 只影响 Spacer 的轴向与 Adaptive 方案（方案可能是 Spacer）。
#[allow(clippy::too_many_lines)]
fn lower_inner<M: Clone + 'static>(
    element: &Element<M>,
    text_leaf: Option<&TextLeafFactory>,
    spacer_fill: SpacerFill,
    hook: &mut dyn LowerHook<M>,
    box_path: &mut Vec<usize>,
    access: &mut Vec<LowerStep>,
) -> Result<Box, UiError> {
    if let Some(root) = element.as_box() {
        return Ok(root.clone());
    }
    if let Some(text) = element.as_text() {
        let Some(factory) = text_leaf else {
            return Err(UiError::new(
                "Text 节点需要 TextLeafFactory 提供 LeafMeasure（排版集成接点：typography::TextMeasure）",
            ));
        };
        let leaf = factory(text.clone())?;
        let mut root = Box::new();
        root.width = Some(SizeRule::Hug);
        root.height = Some(SizeRule::Hug);
        root.content = Some(leaf);
        return Ok(root);
    }
    let any = element.node().as_any();
    if let Some(node) = any.downcast_ref::<StackNode<M>>() {
        let child_fill = match node.axis {
            Axis::Horizontal => SpacerFill::Horizontal,
            Axis::Vertical => SpacerFill::Vertical,
        };
        let mut boxes = Vec::with_capacity(node.children.len());
        for (index, child) in node.children.iter().enumerate() {
            box_path.push(index);
            access.push(LowerStep::Child(index));
            let lowered = lower_inner(child, text_leaf, child_fill, hook, box_path, access);
            box_path.pop();
            access.pop();
            boxes.push(lowered?);
        }
        let mut root = Box::new();
        root.width = Some(node.width);
        root.height = Some(node.height);
        root.layout = Some(Arc::new(StackLayout {
            axis: node.axis,
            gap: node.gap,
            justify: node.justify,
            align: node.align,
        }));
        root.children = boxes;
        return Ok(root);
    }
    if let Some(node) = any.downcast_ref::<GridNode<M>>() {
        let mut boxes = Vec::with_capacity(node.children.len());
        for (index, child) in node.children.iter().enumerate() {
            box_path.push(index);
            access.push(LowerStep::Child(index));
            let lowered = lower_inner(
                child,
                text_leaf,
                SpacerFill::Horizontal,
                hook,
                box_path,
                access,
            );
            box_path.pop();
            access.pop();
            boxes.push(lowered?);
        }
        let mut root = Box::new();
        root.width = Some(node.width);
        root.height = Some(node.height);
        root.layout = Some(Arc::new(GridLayout {
            columns: node.columns.clone(),
            column_gap: node.column_gap,
            row_gap: node.row_gap,
        }));
        root.children = boxes;
        return Ok(root);
    }
    if any.downcast_ref::<SpacerNode>().is_some() {
        let mut root = Box::new();
        let (width, height) = match spacer_fill {
            SpacerFill::Both => (
                SizeRule::fill(FillWeight::ONE),
                SizeRule::fill(FillWeight::ONE),
            ),
            SpacerFill::Horizontal => (SizeRule::fill(FillWeight::ONE), SizeRule::Hug),
            SpacerFill::Vertical => (SizeRule::Hug, SizeRule::fill(FillWeight::ONE)),
        };
        root.width = Some(width);
        root.height = Some(height);
        return Ok(root);
    }
    if let Some(node) = any.downcast_ref::<AdaptiveNode<M>>() {
        hook.layout_node(element, box_path, access, LayoutNodeKind::Adaptive);
        let mut plan_children: [Option<usize>; 3] = [None; 3];
        let mut boxes = Vec::with_capacity(node.plans.len());
        let mut position = 0_usize;
        for (class_index, present) in node.plan_present.iter().enumerate() {
            if *present {
                plan_children[class_index] = Some(position);
                // 方案位置 = 该方案在 `children()`（全部已设方案按 Compact/Medium/Expanded 顺序）
                // 里的声明序号 = lowered Box 子项索引；未选方案不参与布局与命中，但 lowering 仍降为纯 Box。
                box_path.push(position);
                access.push(LowerStep::Child(position));
                let lowered = lower_inner(
                    &node.plans[position],
                    text_leaf,
                    spacer_fill,
                    hook,
                    box_path,
                    access,
                );
                box_path.pop();
                access.pop();
                boxes.push(lowered?);
                position += 1;
            }
        }
        let mut root = Box::new();
        root.width = Some(node.width);
        root.height = Some(node.height);
        root.layout = Some(Arc::new(AdaptiveLayout { plan_children }));
        root.children = boxes;
        return Ok(root);
    }
    if let Some(node) = any.downcast_ref::<SplitNode<M>>() {
        hook.layout_node(element, box_path, access, LayoutNodeKind::Split);
        let mut boxes = Vec::with_capacity(node.children.len());
        for (index, child) in node.children.iter().enumerate() {
            box_path.push(index);
            access.push(LowerStep::Child(index));
            let lowered = lower_inner(child, text_leaf, SpacerFill::Both, hook, box_path, access);
            box_path.pop();
            access.pop();
            boxes.push(lowered?);
        }
        let mut root = Box::new();
        root.width = Some(node.width);
        root.height = Some(node.height);
        root.layout = Some(Arc::new(SplitLayout {
            direction: node.direction,
            state: node.state.clone(),
            min_first: node.min_first,
            min_second: node.min_second,
        }));
        root.children = boxes;
        return Ok(root);
    }
    // 运行时扩展 hook：在未知类别错误之前给交互/包装节点一次降低机会（wrap/focus_scope/pressable）。
    if let Some(block) = hook.lower(element, box_path, access)? {
        return Ok(block);
    }
    // 低层图标元素：先降为图标槽尺寸的空白盒（尺寸由 size.icon.* 决定），保证含图标的组件树可挂载。
    // 真实图标绘制（adapter::icon::paint_icon/icon_element）与 Image 语义待运行时绘制/语义接线任务接入。
    if let Some(glyph) = crate::icons::icon_glyph_of(element) {
        let side = glyph.glyph_size().token();
        return Ok(Box::new()
            .width(SizeRule::fixed(side))
            .height(SizeRule::fixed(side)));
    }
    if let Some(node) = any.downcast_ref::<FrameNode<M>>() {
        let frame = &node.frame;
        let child_fill = match frame.axis {
            Axis::Horizontal => SpacerFill::Horizontal,
            Axis::Vertical => SpacerFill::Vertical,
        };
        let mut boxes = Vec::with_capacity(frame.children.len());
        for (index, child) in frame.children.iter().enumerate() {
            box_path.push(index);
            access.push(LowerStep::Child(index));
            let lowered = lower_inner(child, text_leaf, child_fill, hook, box_path, access);
            box_path.pop();
            access.pop();
            boxes.push(lowered?);
        }
        let mut root = Box::new().width(frame.width).height(frame.height);
        if let Some(length) = frame.min_width {
            root = root.min_width(length);
        }
        if let Some(length) = frame.min_height {
            root = root.min_height(length);
        }
        if let Some(space) = frame.padding {
            root = root.padding(space);
        }
        if let Some(color) = frame.background {
            root = root.background(color);
        }
        if let Some((color, width)) = frame.border {
            root = root.border(color, width);
        }
        if let Some(radius) = frame.radius {
            root = root.radius(radius);
        }
        if let Some(elevation) = frame.elevation {
            root = root.elevation(elevation);
        }
        if frame.clip {
            root = root.clip(true);
        }
        if let Some(activity) = frame.activity {
            root = root.activity(activity);
        }
        if frame.padding_x.is_some() || frame.padding_y.is_some() {
            root.layout = Some(Arc::new(FrameLayout {
                axis: frame.axis,
                gap: frame.gap,
                justify: frame.justify,
                align: frame.align,
                pad_x: frame.padding_x,
                pad_y: frame.padding_y,
            }));
        } else {
            root.layout = Some(Arc::new(StackLayout {
                axis: frame.axis,
                gap: frame.gap,
                justify: frame.justify,
                align: frame.align,
            }));
        }
        root.children = boxes;
        return Ok(root);
    }
    Err(UiError::new(format!(
        "布局 lowering 尚不支持元素节点类别：{}",
        element.node().kind()
    )))
}

/// 一个流内子项的求解结果：测量结果、margin 与主轴/交叉轴尺寸（border box）。
#[derive(Clone, Copy, Debug)]
struct FlowSlot {
    measured: MeasureResult,
    margins: Edges,
    main_size: f64,
    cross_size: f64,
}

/// Stack 求解结果：按逻辑子项索引保存槽位（出流子项为 `None`），以及主轴总量、交叉轴 extent、
/// 溢出与固有宽度。
struct StackFlow {
    slots: Vec<Option<FlowSlot>>,
    total_main: f64,
    cross_extent: f64,
    overflow: Overflow,
    intrinsic: IntrinsicSize,
}

/// 求解线性布局：先测非 Fill 项，扣除 gap/margin 后把剩余按权重交给 `allocate_fill`，Fill 项再以
/// 最终分配尺寸测量；主/交叉轴溢出与无界 Fill 诊断在这里汇总。
#[allow(clippy::too_many_lines)]
fn solve_stack(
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
fn stack_positions(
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
fn stack_baseline(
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

/// `Frame` 的 `ChildLayout`：与 Stack 求解相同，但在内容区四周保留 `pad_x`/`pad_y` 内缩
/// （`Frame::padding_x`/`padding_y`）；`Frame::padding` 四边等宽走 Box 自己的 padding 字段。
struct FrameLayout {
    axis: Axis,
    gap: Option<Token<Length>>,
    justify: MainAxis,
    align: CrossAxis,
    pad_x: Option<Token<Length>>,
    pad_y: Option<Token<Length>>,
}

impl ChildLayout for FrameLayout {
    fn measure(
        &self,
        children: &[Box],
        content: Constraints,
        ctx: &LayoutContext<'_>,
    ) -> ChildMeasure {
        let avail = Size::new(
            sanitize_available(content.available_width),
            sanitize_available(content.available_height),
        );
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
        let mut laid: Vec<Option<LaidOutBox>> = (0..children.len()).map(|_| None).collect();
        for (index, child) in children.iter().enumerate() {
            if child.is_out_of_flow() {
                laid[index] = Some(arrange_positioned_child(
                    child,
                    inner_box,
                    inner_box,
                    inherited_clip,
                    ctx,
                ));
                continue;
            }
            let slot = flow.slots[index].expect("流内子项必须已求解");
            let position = positions[index].expect("流内子项必须有位置");
            let border_box = Rect::new(
                inner_box.origin.x + position.x,
                inner_box.origin.y + position.y,
                slot.measured.size.width,
                slot.measured.size.height,
            );
            laid[index] = Some(arrange_box(
                child,
                border_box,
                &slot.measured,
                inherited_clip,
                ctx,
            ));
        }
        laid.into_iter()
            .map(|item| item.expect("每个子项都必须排布"))
            .collect()
    }
}
/// HStack/VStack 的 `ChildLayout`：配置只含闭集/ token，布局求解见 [`solve_stack`]。
struct StackLayout {
    axis: Axis,
    gap: Option<Token<Length>>,
    justify: MainAxis,
    align: CrossAxis,
}

impl ChildLayout for StackLayout {
    fn measure(
        &self,
        children: &[Box],
        content: Constraints,
        ctx: &LayoutContext<'_>,
    ) -> ChildMeasure {
        let avail = Size::new(
            sanitize_available(content.available_width),
            sanitize_available(content.available_height),
        );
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
            let slot = flow.slots[index].expect("流内子项必须已求解");
            let position = positions[index].expect("流内子项必须有位置");
            let border_box = Rect::new(
                content_box.origin.x + position.x,
                content_box.origin.y + position.y,
                slot.measured.size.width,
                slot.measured.size.height,
            );
            laid[index] = Some(arrange_box(
                child,
                border_box,
                &slot.measured,
                inherited_clip,
                ctx,
            ));
        }
        laid.into_iter()
            .map(|item| item.expect("每个子项都必须排布"))
            .collect()
    }
}

/// Grid 流内子项的求解结果（含相对内容区原点的 border box 左上角）。
#[derive(Clone, Copy, Debug)]
struct GridSlot {
    measured: MeasureResult,
    margins: Edges,
    local: Point,
}

/// Grid 求解结果：按逻辑子项索引保存槽位（出流子项为 `None`）、内容尺寸、固有宽度与溢出。
struct GridSolve {
    slots: Vec<Option<GridSlot>>,
    size: Size,
    intrinsic: IntrinsicSize,
    overflow: Overflow,
}

/// 求解 Grid：解析 Fixed/Auto/Fraction 列宽（Fraction 分享扣除固定列、Auto 列与列 gap 后的剩余），
/// 行高取行内子项最大高度；子项按行优先自动放格。
#[allow(clippy::too_many_lines)]
fn solve_grid(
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
struct GridLayout {
    columns: Vec<GridTrack>,
    column_gap: Option<Token<Length>>,
    row_gap: Option<Token<Length>>,
}

impl ChildLayout for GridLayout {
    fn measure(
        &self,
        children: &[Box],
        content: Constraints,
        ctx: &LayoutContext<'_>,
    ) -> ChildMeasure {
        let avail = Size::new(
            sanitize_available(content.available_width),
            sanitize_available(content.available_height),
        );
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
            let slot = solve.slots[index].expect("Grid 流内子项必须已求解");
            let border_box = Rect::new(
                content_box.origin.x + slot.local.x,
                content_box.origin.y + slot.local.y,
                slot.measured.size.width,
                slot.measured.size.height,
            );
            laid[index] = Some(arrange_box(
                child,
                border_box,
                &slot.measured,
                inherited_clip,
                ctx,
            ));
        }
        laid.into_iter()
            .map(|item| item.expect("每个子项都必须排布"))
            .collect()
    }
}

/// Adaptive 的 `ChildLayout`：`plan_children[class]` 是该尺寸类方案在子 Box 数组中的索引。
struct AdaptiveLayout {
    plan_children: [Option<usize>; 3],
}

impl AdaptiveLayout {
    /// 按给定可用内联宽度选出子 Box 索引；方案缺失时为 `None`。
    fn selected_index(&self, ctx: &LayoutContext<'_>, inline_width: f64) -> Option<usize> {
        self.plan_children[size_class_for(ctx, inline_width).index()]
    }
}

impl ChildLayout for AdaptiveLayout {
    fn measure(
        &self,
        children: &[Box],
        content: Constraints,
        ctx: &LayoutContext<'_>,
    ) -> ChildMeasure {
        let avail = Size::new(
            sanitize_available(content.available_width),
            sanitize_available(content.available_height),
        );
        let Some(index) = self.selected_index(ctx, avail.width) else {
            return ChildMeasure::default();
        };
        let Some(child) = children.get(index) else {
            return ChildMeasure::default();
        };
        let margins = child.margin.resolve(ctx);
        let child_avail = Size::new(
            sub_available(avail.width, margins.left + margins.right),
            sub_available(avail.height, margins.top + margins.bottom),
        );
        let measured = measure_box(child, free_child_constraints(child_avail), ctx);
        let horizontal_margins = margins.left + margins.right;
        ChildMeasure {
            size: Size::new(
                measured.size.width + horizontal_margins,
                measured.size.height + margins.top + margins.bottom,
            ),
            baseline: measured
                .has_baseline
                .then_some(margins.top + measured.baseline),
            intrinsic: IntrinsicSize {
                min_width: horizontal_margins + measured.intrinsic.min_width,
                max_width: horizontal_margins + measured.intrinsic.max_width,
            },
            overflow: measured.overflow,
        }
    }

    fn arrange(
        &self,
        children: &[Box],
        content_box: Rect,
        inherited_clip: Option<Rect>,
        ctx: &LayoutContext<'_>,
    ) -> Vec<LaidOutBox> {
        let Some(index) = self.selected_index(ctx, content_box.size.width) else {
            return Vec::new();
        };
        let Some(child) = children.get(index) else {
            return Vec::new();
        };
        let margins = child.margin.resolve(ctx);
        let child_avail = Size::new(
            sub_available(content_box.size.width, margins.left + margins.right),
            sub_available(content_box.size.height, margins.top + margins.bottom),
        );
        let measured = measure_box(child, free_child_constraints(child_avail), ctx);
        let border_box = Rect::new(
            content_box.origin.x + margins.left,
            content_box.origin.y + margins.top,
            measured.size.width,
            measured.size.height,
        );
        vec![arrange_box(
            child,
            border_box,
            &measured,
            inherited_clip,
            ctx,
        )]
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
struct SplitSolution {
    first: f64,
    second: f64,
    divider: f64,
    overflow: f64,
    diagnostic: bool,
    usable: f64,
    min_first: f64,
    min_second: f64,
    step: f64,
}

/// 求解两窗格尺寸：先尊重两窗格最小尺寸（最小和超可用时保留最小并标记溢出诊断），再按锚定尺寸
/// 或初始比例分配并夹进 `[min_first, usable - min_second]`。所有结果非负。
fn solve_split(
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

    /// 当前方向。
    pub(crate) fn direction(&self) -> SplitDirection {
        self.direction
    }

    /// 共享状态句柄的只读借用。
    pub(crate) fn state(&self) -> &SplitState {
        &self.state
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

    /// 当前 on_resize 消息副本（若设置）。
    pub(crate) fn on_resize_message(&self) -> Option<M> {
        self.on_resize.clone()
    }

    /// 当前 on_reset 消息副本（若设置）。
    pub(crate) fn on_reset_message(&self) -> Option<M> {
        self.on_reset.clone()
    }

    /// 按最终内容矩形求纯几何（含诊断与命中矩形）；运行时在布局后/拖动/键盘/复位前调用。
    pub(crate) fn geometry(&self, theme: &Theme, content_box: Rect) -> SplitGeometry {
        let ctx = LayoutContext::new(theme, Size::default());
        let axis = self.axis();
        let min_first = finite_non_negative(ctx.length_dp(self.min_first));
        let min_second = finite_non_negative(ctx.length_dp(self.min_second));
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
        let axis = self.axis();
        let current = axis.main(geometry.first.size);
        let max_first = (geometry.usable - geometry.min_second).max(geometry.min_first);
        let desired = pointer_inline - geometry.inline_origin - grab_offset;
        if !desired.is_finite() {
            return SplitUpdate::none();
        }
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

    /// 键盘更新：按 [`SplitKey`] 相对当前第一窗格尺寸调整一个步长或到约束边界；Home/End 仍受
    /// 另一侧 min 约束。`draggable == false` 或最小和溢出时为无操作。
    pub(crate) fn apply_key(&self, geometry: &SplitGeometry, key: SplitKey) -> SplitUpdate<M> {
        if !self.draggable || geometry.diagnostic.is_some() {
            return SplitUpdate::none();
        }
        let axis = self.axis();
        let current = axis.main(geometry.first.size);
        let max_first = (geometry.usable - geometry.min_second).max(geometry.min_first);
        let desired = match key {
            SplitKey::Decrease => current - geometry.step,
            SplitKey::Increase => current + geometry.step,
            SplitKey::Home => geometry.min_first,
            SplitKey::End => geometry.usable - geometry.min_second,
        };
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
fn measure_split_pane(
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
struct SplitLayout {
    direction: SplitDirection,
    state: SplitState,
    min_first: Token<Length>,
    min_second: Token<Length>,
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

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

    use super::*;
    use crate::typography::{ShapeRequest, ShapeResult};

    /// 近似比较：布局浮点结果统一走它。
    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "期望 {expected}，实际 {actual}（差 {}）",
            (actual - expected).abs()
        );
    }

    /// 近似比较（f32 比例，容忍 f32 舍入）。
    fn approx_f32(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-5,
            "期望 {expected}，实际 {actual}"
        );
    }

    /// 读取仓库真实主题（Light）。
    fn light_theme() -> Theme {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
        Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
    }

    /// 固定宽高的测试 Box。
    fn fixed_box(width: Token<Length>, height: Token<Length>) -> Box {
        Box::new()
            .width(SizeRule::fixed(width))
            .height(SizeRule::fixed(height))
    }

    /// 两轴 Fill(1) 的测试 Box。
    fn fill_box() -> Box {
        Box::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
    }

    /// 带确定性内容度量的测试叶：固定尺寸与内容基线。
    struct TestLeaf {
        size: Size,
        baseline: f64,
    }

    impl LeafMeasure for TestLeaf {
        fn measure(&self, _constraints: Constraints) -> MeasureResult {
            MeasureResult {
                size: self.size,
                baseline: self.baseline,
                has_baseline: true,
                intrinsic: IntrinsicSize {
                    min_width: self.size.width,
                    max_width: self.size.width,
                },
                overflow: Overflow::default(),
            }
        }
    }

    /// 用内容度量构造 Hug 宽高的 Box（内容自然尺寸 + 基线）。
    fn content_box(size: Size, baseline: f64) -> Box {
        Box::new()
            .width(SizeRule::Hug)
            .height(SizeRule::Hug)
            .content(Arc::new(TestLeaf { size, baseline }))
    }

    /// 把已校验的元素子树 lowering 并放到给定视口求几何（无文本）。
    fn layout_root<M: Clone + 'static>(
        element: &Element<M>,
        theme: &Theme,
        viewport: Size,
    ) -> LaidOutBox {
        let root = lower_element(element, None).expect("布局子树应能 lowering");
        root.layout(theme, viewport)
    }

    /// 把已校验的元素子树 lowering（带文本叶工厂）并放到给定视口求几何。
    fn layout_root_with_factory<M: Clone + 'static>(
        element: &Element<M>,
        theme: &Theme,
        viewport: Size,
        factory: &TextLeafFactory,
    ) -> LaidOutBox {
        let root = lower_element(element, Some(factory)).expect("布局子树应能 lowering");
        root.layout(theme, viewport)
    }

    /// 取元素节点的 SplitNode（crate 内纯模型测试用）。
    fn split_node<M: Clone + 'static>(element: &Element<M>) -> &SplitNode<M> {
        element
            .node()
            .as_any()
            .downcast_ref::<SplitNode<M>>()
            .expect("元素应是 SplitNode")
    }

    /// 取元素节点的 AdaptiveNode（crate 内测试用）。
    fn adaptive_node<M: Clone + 'static>(element: &Element<M>) -> &AdaptiveNode<M> {
        element
            .node()
            .as_any()
            .downcast_ref::<AdaptiveNode<M>>()
            .expect("元素应是 AdaptiveNode")
    }

    /// 不参与布局的破坏性 ChildLayout：若被调用就立即 panic，用来证明未选方案/出流不计入。
    struct PanicLayout;

    impl ChildLayout for PanicLayout {
        fn measure(
            &self,
            _children: &[Box],
            _content: Constraints,
            _ctx: &LayoutContext<'_>,
        ) -> ChildMeasure {
            panic!("未选方案/不应参与布局的子项被测量");
        }

        fn arrange(
            &self,
            _children: &[Box],
            _content_box: Rect,
            _inherited_clip: Option<Rect>,
            _ctx: &LayoutContext<'_>,
        ) -> Vec<LaidOutBox> {
            panic!("未选方案/不应参与布局的子项被排布");
        }
    }

    /// 构造一个带显式尺寸但 ChildLayout 会 panic 的 Box。
    fn panic_box() -> Box {
        let mut root = Box::new();
        root.width = Some(SizeRule::fixed(tokens::SPACE_4));
        root.height = Some(SizeRule::fixed(tokens::SPACE_4));
        root.layout = Some(Arc::new(PanicLayout));
        root
    }

    #[test]
    fn hstack_gap_margin_and_justify_geometry() {
        let theme = light_theme();
        let viewport = Size::new(400.0, 48.0);
        let build = |justify: MainAxis| {
            let child_a = fixed_box(tokens::SPACE_5, tokens::SPACE_5).margin(
                crate::box_model::Margin::xy(tokens::SPACE_2, tokens::SPACE_1),
            );
            let child_b = fixed_box(tokens::SPACE_4, tokens::SPACE_5);
            let hstack: HStack<()> = HStack::new()
                .gap(tokens::SPACE_3)
                .justify(justify)
                .align(CrossAxis::Start)
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_8))
                .child(child_a)
                .child(child_b);
            let element: Element<()> = hstack.into();
            layout_root(&element, &theme, viewport)
        };
        // 两个子项：A 外框 4+16+4=24、B 12，gap 8；总主轴 44。
        let expected: [(MainAxis, f64, f64); 4] = [
            (MainAxis::Start, 4.0, 32.0),
            (MainAxis::Center, 182.0, 210.0),
            (MainAxis::End, 360.0, 388.0),
            (MainAxis::SpaceBetween, 4.0, 388.0),
        ];
        for (justify, expected_a_x, expected_b_x) in expected {
            let laid = build(justify);
            approx(laid.geometry.border_box.size.width, 400.0);
            approx(laid.geometry.border_box.size.height, 48.0);
            let a = laid.children[0].geometry.border_box;
            let b = laid.children[1].geometry.border_box;
            approx(a.origin.x, expected_a_x);
            approx(a.origin.y, 2.0);
            approx(a.size.width, 16.0);
            approx(a.size.height, 16.0);
            approx(b.origin.x, expected_b_x);
            approx(b.origin.y, 0.0);
            approx(b.size.width, 12.0);
            approx(b.size.height, 16.0);
            approx(laid.geometry.overflow.width, 0.0);
        }
    }

    #[test]
    fn hstack_fill_weights_min_max_and_redistribution() {
        let theme = light_theme();
        // 宽度 400：固定 96，剩余 304。A(w1,min32,max64)、B(w2,no max)、C(w0→1,no max)。
        // 第一轮 76/152/76 → A 夹到 64；余 240 按 w2/w1 重分为 160/80。
        let hstack: HStack<()> = HStack::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fixed(tokens::SPACE_8))
            .child(fixed_box(tokens::SPACE_10, tokens::SPACE_5))
            .child(
                Box::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fixed(tokens::SPACE_5))
                    .min_width(tokens::SPACE_7)
                    .max_width(tokens::SPACE_9),
            )
            .child(
                Box::new()
                    .width(SizeRule::fill(FillWeight::TWO))
                    .height(SizeRule::fixed(tokens::SPACE_5))
                    .min_width(tokens::SPACE_7),
            )
            .child(
                Box::new()
                    .width(SizeRule::fill(FillWeight::new(0)))
                    .height(SizeRule::fixed(tokens::SPACE_5))
                    .min_width(tokens::SPACE_7),
            );
        let element: Element<()> = hstack.into();
        let laid = layout_root(&element, &theme, Size::new(400.0, 48.0));
        let widths: Vec<f64> = laid
            .children
            .iter()
            .map(|child| child.geometry.border_box.size.width)
            .collect();
        approx(widths[0], 96.0);
        approx(widths[1], 64.0);
        approx(widths[2], 160.0);
        approx(widths[3], 80.0);
        approx(laid.children[1].geometry.border_box.origin.x, 96.0);
        approx(laid.children[2].geometry.border_box.origin.x, 160.0);
        approx(laid.children[3].geometry.border_box.origin.x, 320.0);
        approx(laid.geometry.overflow.width, 0.0);

        // 最小尺寸夹取后二次分配：A(w1,min96)、B(w3)。剩余 304 → A 76 夹到 96，B 得 208。
        let hstack: HStack<()> = HStack::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fixed(tokens::SPACE_8))
            .child(fixed_box(tokens::SPACE_10, tokens::SPACE_5))
            .child(
                Box::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fixed(tokens::SPACE_5))
                    .min_width(tokens::SPACE_10),
            )
            .child(
                Box::new()
                    .width(SizeRule::fill(FillWeight::THREE))
                    .height(SizeRule::fixed(tokens::SPACE_5)),
            );
        let element: Element<()> = hstack.into();
        let laid = layout_root(&element, &theme, Size::new(400.0, 48.0));
        approx(laid.children[1].geometry.border_box.size.width, 96.0);
        approx(laid.children[2].geometry.border_box.size.width, 208.0);
        approx(laid.children[2].geometry.border_box.origin.x, 192.0);
        approx(laid.geometry.overflow.width, 0.0);
    }

    #[test]
    fn stack_minima_overflow_keeps_minimums_and_never_goes_negative() {
        let theme = light_theme();
        // 视口 150：gap 8，两 Fill 最小各 96 → 最小和 200 > 150，溢出 50；保留最小。
        let hstack: HStack<()> = HStack::new()
            .gap(tokens::SPACE_3)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fixed(tokens::SPACE_8))
            .child(
                Box::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fixed(tokens::SPACE_5))
                    .min_width(tokens::SPACE_10),
            )
            .child(
                Box::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fixed(tokens::SPACE_5))
                    .min_width(tokens::SPACE_10),
            );
        let element: Element<()> = hstack.into();
        let laid = layout_root(&element, &theme, Size::new(150.0, 48.0));
        approx(laid.children[0].geometry.border_box.size.width, 96.0);
        approx(laid.children[1].geometry.border_box.size.width, 96.0);
        approx(laid.children[1].geometry.border_box.origin.x, 104.0);
        approx(laid.geometry.overflow.width, 50.0);
        assert!(laid.children.iter().all(|child| {
            child.geometry.border_box.size.width >= 0.0
                && child.geometry.border_box.size.height >= 0.0
        }));
    }

    #[test]
    fn stack_negative_remaining_falls_back_to_start_and_gaps_stay_non_negative() {
        let theme = light_theme();
        // 视口 100：两个 96 固定项 + gap 8 = 200 > 100；四种 justify 都退化为 Start。
        for justify in [
            MainAxis::Start,
            MainAxis::Center,
            MainAxis::End,
            MainAxis::SpaceBetween,
        ] {
            let hstack: HStack<()> = HStack::new()
                .gap(tokens::SPACE_3)
                .justify(justify)
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_8))
                .child(fixed_box(tokens::SPACE_10, tokens::SPACE_5))
                .child(fixed_box(tokens::SPACE_10, tokens::SPACE_5));
            let element: Element<()> = hstack.into();
            let laid = layout_root(&element, &theme, Size::new(100.0, 48.0));
            approx(laid.children[0].geometry.border_box.origin.x, 0.0);
            approx(laid.children[1].geometry.border_box.origin.x, 104.0);
            approx(laid.geometry.overflow.width, 100.0);
        }
    }

    #[test]
    fn cross_axis_alignment_start_center_end_and_fill() {
        let theme = light_theme();
        let build = |align: CrossAxis| {
            let hstack: HStack<()> = HStack::new()
                .align(align)
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_8))
                .child(fixed_box(tokens::SPACE_5, tokens::SPACE_3))
                .child(fixed_box(tokens::SPACE_5, tokens::SPACE_5))
                .child(
                    Box::new()
                        .width(SizeRule::fixed(tokens::SPACE_5))
                        .height(SizeRule::fill(FillWeight::ONE)),
                );
            let element: Element<()> = hstack.into();
            layout_root(&element, &theme, Size::new(300.0, 100.0))
        };
        let center = build(CrossAxis::Center);
        approx(center.children[0].geometry.border_box.origin.y, 20.0);
        approx(center.children[1].geometry.border_box.origin.y, 16.0);
        approx(center.children[2].geometry.border_box.origin.y, 0.0);
        approx(center.children[2].geometry.border_box.size.height, 48.0);
        let end = build(CrossAxis::End);
        approx(end.children[0].geometry.border_box.origin.y, 40.0);
        approx(end.children[1].geometry.border_box.origin.y, 32.0);
        approx(end.children[2].geometry.border_box.size.height, 48.0);
        let start = build(CrossAxis::Start);
        approx(start.children[0].geometry.border_box.origin.y, 0.0);
        approx(start.children[1].geometry.border_box.origin.y, 0.0);
    }

    #[test]
    fn hstack_baseline_alignment_uses_box_baselines_and_reports_stack_baseline() {
        let theme = light_theme();
        let hstack: HStack<()> = HStack::new()
            .align(CrossAxis::Baseline)
            .width(SizeRule::fixed(tokens::SPACE_10))
            .child(content_box(Size::new(20.0, 20.0), 15.0))
            .child(content_box(Size::new(20.0, 20.0), 10.0));
        let element: Element<()> = hstack.into();
        let laid = layout_root(&element, &theme, Size::new(400.0, 100.0));
        // baseline_offset = max(15, 10) = 15；child1 top = 0，child2 top = 5，内容高 25。
        approx(laid.geometry.border_box.size.width, 96.0);
        approx(laid.geometry.border_box.size.height, 25.0);
        approx(laid.children[0].geometry.border_box.origin.y, 0.0);
        approx(laid.children[1].geometry.border_box.origin.y, 5.0);
        approx(laid.children[0].geometry.border_box.origin.x, 0.0);
        approx(laid.children[1].geometry.border_box.origin.x, 20.0);
        // HStack 自身基线 = 首个有内容基线子项的 border 顶 + 相对基线 = 15。
        assert!(laid.geometry.has_baseline);
        approx(laid.geometry.baseline, 15.0);
    }

    #[test]
    fn vstack_main_and_cross_alignment_geometry() {
        let theme = light_theme();
        // 宽 320、高固定 96：子项高 16/24 + gap 4 = 44，剩余 52；justify End，align Center。
        let vstack: VStack<()> = VStack::new()
            .gap(tokens::SPACE_2)
            .justify(MainAxis::End)
            .align(CrossAxis::Center)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fixed(tokens::SPACE_10))
            .child(fixed_box(tokens::SPACE_5, tokens::SPACE_5))
            .child(fixed_box(tokens::SPACE_7, tokens::SPACE_6));
        let element: Element<()> = vstack.into();
        let laid = layout_root(&element, &theme, Size::new(320.0, 96.0));
        approx(laid.geometry.border_box.size.width, 320.0);
        approx(laid.geometry.border_box.size.height, 96.0);
        approx(laid.children[0].geometry.border_box.origin.x, 152.0);
        approx(laid.children[0].geometry.border_box.origin.y, 52.0);
        approx(laid.children[1].geometry.border_box.origin.x, 144.0);
        approx(laid.children[1].geometry.border_box.origin.y, 72.0);

        // 纵向 Fill 权重：视口 320x100，固定高 16 + gap 4，剩余 80 → w1=20、w3=60。
        let vstack: VStack<()> = VStack::new()
            .gap(tokens::SPACE_2)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(fixed_box(tokens::SPACE_5, tokens::SPACE_5))
            .child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_5))
                    .height(SizeRule::fill(FillWeight::ONE)),
            )
            .child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_5))
                    .height(SizeRule::fill(FillWeight::THREE)),
            );
        let element: Element<()> = vstack.into();
        let laid = layout_root(&element, &theme, Size::new(320.0, 100.0));
        approx(laid.children[1].geometry.border_box.size.height, 19.0);
        approx(laid.children[2].geometry.border_box.size.height, 57.0);
        approx(laid.children[1].geometry.border_box.origin.y, 20.0);
        approx(laid.children[2].geometry.border_box.origin.y, 43.0);
        approx(laid.geometry.overflow.height, 0.0);
    }

    #[test]
    fn grid_fixed_auto_fraction_columns_rows_and_gaps() {
        let theme = light_theme();
        let grid: Grid<()> = Grid::new()
            .columns([
                GridTrack::fixed(tokens::SPACE_9),
                GridTrack::auto(),
                GridTrack::fraction(1),
                GridTrack::fraction(2),
            ])
            .column_gap(tokens::SPACE_2)
            .row_gap(tokens::SPACE_2)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::Hug)
            .child(
                Box::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fixed(tokens::SPACE_5)),
            )
            .child(content_box(Size::new(40.0, 12.0), 10.0))
            .child(
                Box::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fixed(tokens::SPACE_5)),
            )
            .child(
                Box::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fixed(tokens::SPACE_4)),
            )
            .child(
                Box::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fixed(tokens::SPACE_3)),
            )
            .child(fixed_box(tokens::SPACE_6, tokens::SPACE_4));
        let element: Element<()> = grid.into();
        let laid = layout_root(&element, &theme, Size::new(320.0, 200.0));
        // 列宽：Fixed 64、Auto 40（child2 的 40 固有宽度）、Fraction 68/136；列 gap 4。
        // 行高：16、12；行 gap 4。
        approx(laid.geometry.border_box.size.width, 320.0);
        approx(laid.geometry.border_box.size.height, 32.0);
        let expected = [
            (0.0, 0.0, 64.0, 16.0),
            (68.0, 0.0, 40.0, 12.0),
            (112.0, 0.0, 68.0, 16.0),
            (184.0, 0.0, 136.0, 12.0),
            (0.0, 20.0, 64.0, 8.0),
            (68.0, 20.0, 24.0, 12.0),
        ];
        assert_eq!(laid.children.len(), expected.len());
        for (index, (x, y, width, height)) in expected.into_iter().enumerate() {
            let rect = laid.children[index].geometry.border_box;
            approx(rect.origin.x, x);
            approx(rect.origin.y, y);
            approx(rect.size.width, width);
            approx(rect.size.height, height);
        }
        approx(laid.geometry.overflow.width, 0.0);
        approx(laid.geometry.overflow.height, 0.0);
    }

    #[test]
    fn grid_overflow_empty_tracks_and_missing_columns() {
        let theme = light_theme();
        // 视口 100：列 64+64+gap4=132 → 溢出 32。
        let grid: Grid<()> = Grid::new()
            .columns([
                GridTrack::fixed(tokens::SPACE_9),
                GridTrack::fixed(tokens::SPACE_9),
            ])
            .column_gap(tokens::SPACE_2)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::Hug)
            .child(
                Box::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fixed(tokens::SPACE_3)),
            );
        let element: Element<()> = grid.into();
        let laid = layout_root(&element, &theme, Size::new(100.0, 100.0));
        approx(laid.geometry.overflow.width, 32.0);
        approx(laid.geometry.border_box.size.width, 100.0);
        approx(laid.children[0].geometry.border_box.size.width, 64.0);

        // 空 Grid：列轨道仍占宽度（64+64+4=132），高度 0。
        let grid: Grid<()> = Grid::new()
            .columns([
                GridTrack::fixed(tokens::SPACE_9),
                GridTrack::fixed(tokens::SPACE_9),
            ])
            .column_gap(tokens::SPACE_2);
        let element: Element<()> = grid.into();
        let laid = layout_root(&element, &theme, Size::new(300.0, 100.0));
        approx(laid.geometry.border_box.size.width, 132.0);
        approx(laid.geometry.border_box.size.height, 0.0);
        assert!(laid.children.is_empty());

        let missing: Element<()> = Grid::<()>::new().child(Box::new()).into();
        assert_eq!(
            missing.validate().expect_err("缺列必须失败").message(),
            "Grid 缺少列轨道"
        );
        let empty_columns: Element<()> = Grid::<()>::new()
            .columns(Vec::<GridTrack>::new())
            .child(Box::new())
            .into();
        assert_eq!(
            empty_columns
                .validate()
                .expect_err("空列必须失败")
                .message(),
            "Grid 缺少列轨道"
        );
    }

    #[test]
    fn grid_auto_column_includes_child_margins() {
        let theme = light_theme();
        let grid: Grid<()> = Grid::new()
            .columns([GridTrack::auto(), GridTrack::fraction(1)])
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::Hug)
            .child(
                content_box(Size::new(20.0, 8.0), 6.0).margin(crate::box_model::Margin::xy(
                    tokens::SPACE_2,
                    tokens::SPACE_0,
                )),
            )
            .child(
                Box::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fixed(tokens::SPACE_3)),
            );
        let element: Element<()> = grid.into();
        let laid = layout_root(&element, &theme, Size::new(100.0, 100.0));
        // Auto 列 = 20 + margin 左右 4+4 = 28；Fraction 列 = 100 - 28 = 72。
        approx(laid.children[0].geometry.border_box.origin.x, 4.0);
        approx(laid.children[0].geometry.border_box.size.width, 20.0);
        approx(laid.children[1].geometry.border_box.origin.x, 28.0);
        approx(laid.children[1].geometry.border_box.size.width, 72.0);
    }

    #[test]
    fn spacer_fills_only_main_axis_in_stacks_and_both_axes_standalone() {
        let theme = light_theme();
        // HStack 320：固定 96 + 32 + 3 个 gap 24 = 152；两 Spacer 等分 168 → 各 84。
        let hstack: HStack<()> = HStack::new()
            .gap(tokens::SPACE_3)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fixed(tokens::SPACE_8))
            .child(fixed_box(tokens::SPACE_10, tokens::SPACE_5))
            .child(Spacer::new())
            .child(Spacer::new())
            .child(fixed_box(tokens::SPACE_7, tokens::SPACE_5));
        let element: Element<()> = hstack.into();
        let laid = layout_root(&element, &theme, Size::new(320.0, 100.0));
        approx(laid.geometry.border_box.size.height, 48.0);
        approx(laid.children[0].geometry.border_box.origin.x, 0.0);
        approx(laid.children[1].geometry.border_box.origin.x, 104.0);
        approx(laid.children[1].geometry.border_box.size.width, 84.0);
        approx(laid.children[1].geometry.border_box.size.height, 0.0);
        approx(laid.children[2].geometry.border_box.origin.x, 196.0);
        approx(laid.children[2].geometry.border_box.size.width, 84.0);
        approx(laid.children[3].geometry.border_box.origin.x, 288.0);
        approx(laid.children[3].geometry.border_box.size.width, 32.0);

        // VStack 高度 300：固定 16+16 + 3 个 gap 24 = 56；两 Spacer 等分 244 → 各 122。
        let vstack: VStack<()> = VStack::new()
            .gap(tokens::SPACE_3)
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(fixed_box(tokens::SPACE_5, tokens::SPACE_5))
            .child(Spacer::new())
            .child(Spacer::new())
            .child(fixed_box(tokens::SPACE_5, tokens::SPACE_5));
        let element: Element<()> = vstack.into();
        let laid = layout_root(&element, &theme, Size::new(320.0, 300.0));
        approx(laid.geometry.border_box.size.width, 96.0);
        approx(laid.geometry.border_box.size.height, 300.0);
        approx(laid.children[1].geometry.border_box.origin.y, 24.0);
        approx(laid.children[1].geometry.border_box.size.height, 122.0);
        approx(laid.children[1].geometry.border_box.size.width, 0.0);
        approx(laid.children[2].geometry.border_box.origin.y, 154.0);
        approx(laid.children[2].geometry.border_box.size.height, 122.0);
        approx(laid.children[3].geometry.border_box.origin.y, 284.0);
        approx(laid.children[3].geometry.border_box.size.height, 16.0);

        // 根 Spacer：两轴 Fill，铺满视口。
        let spacer: Element<()> = Spacer::new().into();
        let laid = layout_root(&spacer, &theme, Size::new(200.0, 100.0));
        approx(laid.geometry.border_box.size.width, 200.0);
        approx(laid.geometry.border_box.size.height, 100.0);

        // Grid 单元里的 Spacer 只填列宽，行高按 0 贡献。
        let grid: Grid<()> = Grid::new()
            .columns([GridTrack::fraction(1)])
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::Hug)
            .child(Spacer::new());
        let element: Element<()> = grid.into();
        let laid = layout_root(&element, &theme, Size::new(100.0, 100.0));
        approx(laid.children[0].geometry.border_box.size.width, 100.0);
        approx(laid.children[0].geometry.border_box.size.height, 0.0);
    }

    #[test]
    fn adaptive_size_class_boundaries_and_only_selected_plan_is_laids_out() {
        let theme = light_theme();
        let plan = |width: Token<Length>| fixed_box(width, tokens::SPACE_3);
        let adaptive: Adaptive<()> = Adaptive::new()
            .compact(plan(tokens::SPACE_4))
            .medium(plan(tokens::SPACE_5))
            .expanded(plan(tokens::SPACE_6));
        let element: Element<()> = adaptive.into();
        let cases = [
            (639.0_f64, 12.0_f64),
            (640.0, 16.0),
            (1023.0, 16.0),
            (1024.0, 24.0),
            (1600.0, 24.0),
        ];
        for (viewport_width, expected_plan_width) in cases {
            let laid = layout_root(&element, &theme, Size::new(viewport_width, 100.0));
            approx(laid.geometry.border_box.size.width, viewport_width);
            approx(laid.geometry.border_box.size.height, 100.0);
            assert_eq!(laid.children.len(), 1, "Adaptive 只应排布选中方案");
            approx(
                laid.children[0].geometry.border_box.size.width,
                expected_plan_width,
            );
            approx(laid.children[0].geometry.border_box.origin.x, 0.0);
        }

        // 每个尺寸类：其余两个方案用会 panic 的 ChildLayout，证明未选方案不参与测量/排布。
        for (viewport_width, selected_width) in
            [(639.0_f64, 12.0_f64), (700.0, 16.0), (1024.0, 24.0)]
        {
            let compact = if (selected_width - 12.0).abs() < 0.5 {
                plan(tokens::SPACE_4)
            } else {
                panic_box()
            };
            let medium = if (selected_width - 16.0).abs() < 0.5 {
                plan(tokens::SPACE_5)
            } else {
                panic_box()
            };
            let expanded = if (selected_width - 24.0).abs() < 0.5 {
                plan(tokens::SPACE_6)
            } else {
                panic_box()
            };
            let adaptive: Adaptive<()> = Adaptive::new()
                .compact(compact)
                .medium(medium)
                .expanded(expanded);
            let element: Element<()> = adaptive.into();
            let laid = layout_root(&element, &theme, Size::new(viewport_width, 100.0));
            assert_eq!(laid.children.len(), 1);
            approx(
                laid.children[0].geometry.border_box.size.width,
                selected_width,
            );
        }
    }

    #[test]
    fn adaptive_hit_test_ignores_unselected_plans_and_helpers_expose_selection() {
        let theme = light_theme();
        let adaptive: Adaptive<()> = Adaptive::new()
            .compact(fixed_box(tokens::SPACE_4, tokens::SPACE_3))
            .medium(fixed_box(tokens::SPACE_6, tokens::SPACE_3))
            .expanded(fixed_box(tokens::SPACE_7, tokens::SPACE_3));
        let element: Element<()> = adaptive.into();
        let node = adaptive_node(&element);
        assert_eq!(node.size_class(&theme, 639.0), SizeClass::Compact);
        assert_eq!(node.size_class(&theme, 640.0), SizeClass::Medium);
        assert_eq!(node.size_class(&theme, 1024.0), SizeClass::Expanded);
        assert!(node.selected_plan(&theme, 100.0).is_some());
        assert!(node.has_plan(SizeClass::Compact));
        let laid = layout_root(&element, &theme, Size::new(639.0, 100.0));
        let selected_hit = laid
            .hit_test(Point::new(5.0, 5.0))
            .expect("选中方案内应命中");
        assert!(std::ptr::eq(selected_hit, &raw const laid.children[0]));
        // 未选中方案 Medium 宽 24：若被错误排布，会在 x=5..29 命中；实际只应命中 Adaptive 根。
        let outside_selected = laid
            .hit_test(Point::new(20.0, 5.0))
            .expect("Adaptive 根应可命中");
        assert!(std::ptr::eq(outside_selected, &raw const laid));
    }

    /// 文本叶的确定性 mock：宽度不超过可用宽度，带内容基线。
    struct MockTextLeaf {
        width: f64,
        height: f64,
        baseline: f64,
    }

    impl LeafMeasure for MockTextLeaf {
        fn measure(&self, constraints: Constraints) -> MeasureResult {
            let width = if constraints.available_width.is_finite() {
                self.width.min(constraints.available_width.max(0.0))
            } else {
                self.width
            };
            MeasureResult {
                size: Size::new(width, self.height),
                baseline: self.baseline,
                has_baseline: true,
                intrinsic: IntrinsicSize {
                    min_width: self.width,
                    max_width: self.width,
                },
                overflow: Overflow::default(),
            }
        }
    }

    /// 测试消息：用于 SplitPane 的 on_resize / on_reset 语义断言。
    #[derive(Clone, Debug, PartialEq, Eq)]
    enum SplitMsg {
        Resize,
        Reset,
    }

    #[test]
    fn split_horizontal_and_vertical_geometry_and_divider_hit_area() {
        let theme = light_theme();
        // Horizontal：视口 320x100，HALF，divider 1dp → usable 319，两窗格各 159.5。
        let state = SplitState::new(SplitRatio::HALF);
        let split: SplitPane<()> = SplitPane::new(SplitDirection::Horizontal, state)
            .first(fill_box())
            .second(fill_box());
        let element: Element<()> = split.into();
        let node = split_node(&element);
        assert_eq!(node.divider_name().as_str(), "调整窗格大小");
        assert!(node.draggable());
        assert_eq!(node.min_first_token(), tokens::SPACE_7);
        assert_eq!(node.min_second_token(), tokens::SPACE_7);
        let laid = layout_root(&element, &theme, Size::new(320.0, 100.0));
        assert_eq!(laid.children.len(), 3, "两窗格 + 分隔条");
        approx(laid.geometry.border_box.size.width, 320.0);
        approx(laid.geometry.border_box.size.height, 100.0);
        let first = laid.children[0].geometry.border_box;
        let second = laid.children[1].geometry.border_box;
        let divider = laid.children[2].geometry.border_box;
        approx(first.origin.x, 0.0);
        approx(first.origin.y, 0.0);
        approx(first.size.width, 159.5);
        approx(first.size.height, 100.0);
        approx(divider.origin.x, 159.5);
        approx(divider.size.width, 1.0);
        approx(divider.size.height, 100.0);
        approx(second.origin.x, 160.5);
        approx(second.size.width, 159.5);
        approx(laid.geometry.overflow.width, 0.0);

        let geometry = node.geometry(&theme, laid.geometry.content_box);
        assert_eq!(geometry.direction, SplitDirection::Horizontal);
        approx(geometry.first.size.width, 159.5);
        approx(geometry.second.origin.x, 160.5);
        approx(geometry.divider.origin.x, 159.5);
        approx(geometry.divider.size.width, 1.0);
        // 命中区至少 8dp：视觉线 1dp 居中扩展到 8dp。x = 159.5 - (8-1)/2 = 156。
        approx(geometry.divider_hit.size.width, 8.0);
        approx(geometry.divider_hit.origin.x, 156.0);
        approx(geometry.divider_hit.size.height, 100.0);
        approx(geometry.inline_origin, 0.0);
        approx(geometry.usable, 319.0);
        approx(geometry.min_first, 32.0);
        approx(geometry.min_second, 32.0);
        approx(geometry.step, 16.0);
        approx(geometry.overflow, 0.0);
        assert!(geometry.diagnostic.is_none());

        // Vertical：视口 100x200，20%，divider 1dp → usable 199，first 39.8 / second 159.2。
        let state = SplitState::new(SplitRatio::percent(20));
        let split: SplitPane<()> = SplitPane::new(SplitDirection::Vertical, state)
            .first(fill_box())
            .second(fill_box());
        let element: Element<()> = split.into();
        let node = split_node(&element);
        let laid = layout_root(&element, &theme, Size::new(100.0, 200.0));
        assert_eq!(laid.children.len(), 3);
        let first = laid.children[0].geometry.border_box;
        let second = laid.children[1].geometry.border_box;
        let divider = laid.children[2].geometry.border_box;
        approx(first.origin.y, 0.0);
        approx(first.size.width, 100.0);
        approx(first.size.height, 39.8);
        approx(divider.origin.y, 39.8);
        approx(divider.size.width, 100.0);
        approx(divider.size.height, 1.0);
        approx(second.origin.y, 40.8);
        approx(second.size.width, 100.0);
        approx(second.size.height, 159.2);
        let geometry = node.geometry(&theme, laid.geometry.content_box);
        approx(geometry.divider_hit.size.height, 8.0);
        approx(geometry.divider_hit.origin.y, 36.3);
        approx(geometry.divider_hit.size.width, 100.0);
        approx(geometry.inline_origin, 0.0);
        approx(geometry.usable, 199.0);
    }

    #[test]
    fn split_min_sum_overflow_reports_diagnostic_and_keeps_minimums() {
        let theme = light_theme();
        // 视口 64x100：min 32+32=64 > usable 63（divider 1）；溢出 1，保留两个 32。
        let state = SplitState::new(SplitRatio::HALF);
        let split: SplitPane<()> = SplitPane::new(SplitDirection::Horizontal, state)
            .first(fill_box())
            .second(fill_box());
        let element: Element<()> = split.into();
        let node = split_node(&element);
        let laid = layout_root(&element, &theme, Size::new(64.0, 100.0));
        assert_eq!(laid.children.len(), 3);
        approx(laid.children[0].geometry.border_box.size.width, 32.0);
        approx(laid.children[1].geometry.border_box.size.width, 32.0);
        approx(laid.children[1].geometry.border_box.origin.x, 33.0);
        approx(laid.children[2].geometry.border_box.origin.x, 32.0);
        approx(laid.children[2].geometry.border_box.size.width, 1.0);
        approx(laid.geometry.overflow.width, 1.0);
        assert!(laid.children.iter().all(|child| {
            child.geometry.border_box.size.width >= 0.0
                && child.geometry.border_box.size.height >= 0.0
        }));
        let geometry = node.geometry(&theme, laid.geometry.content_box);
        assert_eq!(
            geometry.diagnostic,
            Some("SplitPane 溢出：min_first + min_second > 可用宽度")
        );
        assert_eq!(geometry.diagnostic, Some(SPLIT_OVERFLOW_DIAGNOSTIC));
        approx(geometry.overflow, 1.0);
        approx(geometry.first.size.width, 32.0);
        approx(geometry.second.size.width, 32.0);
        approx(geometry.divider.origin.x, 32.0);
        assert_eq!(geometry.usable, 63.0);
    }

    #[test]
    fn split_drag_keyboard_reset_messages_and_clamping() {
        let theme = light_theme();
        let state = SplitState::new(SplitRatio::HALF);
        let split: SplitPane<SplitMsg> = SplitPane::new(SplitDirection::Horizontal, state.clone())
            .first(fill_box())
            .second(fill_box())
            .on_resize(SplitMsg::Resize)
            .on_reset(SplitMsg::Reset);
        let element: Element<SplitMsg> = split.into();
        let node = split_node(&element);
        let laid = layout_root(&element, &theme, Size::new(400.0, 100.0));
        let content = laid.geometry.content_box;
        let geometry = node.geometry(&theme, content);
        approx(geometry.first.size.width, 199.5);
        approx(geometry.usable, 399.0);

        // 键盘 Increase：199.5 + 16 = 215.5。
        let update = node.apply_key(&geometry, SplitKey::Increase);
        assert!(update.changed);
        assert_eq!(update.resize_message, Some(SplitMsg::Resize));
        assert!(update.reset_message.is_none());
        approx_f32(state.first_fraction(), 215.5 / 399.0);
        let geometry = node.geometry(&theme, content);
        approx(geometry.first.size.width, 215.5);

        // 键盘 Decrease：回到 199.5。
        let update = node.apply_key(&geometry, SplitKey::Decrease);
        assert!(update.changed);
        assert_eq!(update.resize_message, Some(SplitMsg::Resize));
        approx_f32(state.first_fraction(), 0.5);

        // Home 到第一窗格最小 32；End 到最大可行 367（第二窗格保留 min 32）。
        let geometry = node.geometry(&theme, content);
        let update = node.apply_key(&geometry, SplitKey::Home);
        assert!(update.changed);
        approx_f32(state.first_fraction(), 32.0 / 399.0);
        let geometry = node.geometry(&theme, content);
        approx(geometry.first.size.width, 32.0);
        let update = node.apply_key(&geometry, SplitKey::End);
        assert!(update.changed);
        approx_f32(state.first_fraction(), 367.0 / 399.0);
        let geometry = node.geometry(&theme, content);
        approx(geometry.first.size.width, 367.0);
        approx(geometry.second.size.width, 32.0);

        // 拖拽到 250：状态写入同一句柄；重复同值不产生 on_resize。
        let update = node.apply_drag(&geometry, 250.0, 0.0);
        assert!(update.changed);
        assert_eq!(update.resize_message, Some(SplitMsg::Resize));
        approx_f32(state.first_fraction(), 250.0 / 399.0);
        let geometry = node.geometry(&theme, content);
        approx(geometry.first.size.width, 250.0);
        let update = node.apply_drag(&geometry, 250.0, 0.0);
        assert!(!update.changed);
        assert!(update.resize_message.is_none());

        // 拖到极限：夹到 [32, 367]，不产生负尺寸。
        let update = node.apply_drag(&geometry, -1000.0, 0.0);
        assert!(update.changed);
        let geometry = node.geometry(&theme, content);
        approx(geometry.first.size.width, 32.0);
        approx(geometry.second.size.width, 367.0);
        let update = node.apply_drag(&geometry, 100_000.0, 0.0);
        assert!(update.changed);
        let geometry = node.geometry(&theme, content);
        approx(geometry.first.size.width, 367.0);
        approx(geometry.second.size.width, 32.0);

        // 取得拖拽偏移：pointer 在分隔条内联起点右侧 5dp，按下时 grab_offset=5，目标 first = 200-5。
        let update = node.apply_drag(&geometry, 200.0, 5.0);
        assert!(update.changed);
        approx_f32(state.first_fraction(), 195.0 / 399.0);

        // 复位：回到初始比例 50%，清除锚点；每次复位动作给一次 on_reset。
        let geometry = node.geometry(&theme, content);
        let update = node.apply_reset(&geometry);
        assert!(update.changed);
        assert_eq!(update.reset_message, Some(SplitMsg::Reset));
        assert!(update.resize_message.is_none());
        approx_f32(state.first_fraction(), 0.5);
        let geometry = node.geometry(&theme, content);
        approx(geometry.first.size.width, 199.5);
        let update = node.apply_reset(&geometry);
        assert!(!update.changed);
        assert_eq!(update.reset_message, Some(SplitMsg::Reset));

        // Clone 共享同一句柄：任一克隆上的复位/调整立即被另一克隆看到。
        let shared = state.clone();
        let update = node.apply_key(&geometry, SplitKey::Home);
        assert!(update.changed);
        approx_f32(shared.first_fraction(), 32.0 / 399.0);
        shared.reset();
        approx_f32(state.first_fraction(), 0.5);
        let geometry = node.geometry(&theme, content);
        approx(geometry.first.size.width, 199.5);
    }

    #[test]
    fn split_resize_preserves_anchored_pane_then_compresses_to_min() {
        let theme = light_theme();
        let state = SplitState::new(SplitRatio::HALF);
        let split: SplitPane<()> = SplitPane::new(SplitDirection::Horizontal, state.clone())
            .first(fill_box())
            .second(fill_box());
        let element: Element<()> = split.into();
        let node = split_node(&element);

        let laid = layout_root(&element, &theme, Size::new(400.0, 100.0));
        let geometry = node.geometry(&theme, laid.geometry.content_box);
        approx(geometry.first.size.width, 199.5);
        node.anchor_layout(&geometry);

        // 缩到 250：usable 249；锚定第一窗格 199.5 仍 >= min32 且 <= 249-32=217 → 保持 199.5，第二窗格 49.5。
        let laid = layout_root(&element, &theme, Size::new(250.0, 100.0));
        approx(laid.children[0].geometry.border_box.size.width, 199.5);
        approx(laid.children[1].geometry.border_box.origin.x, 200.5);
        approx(laid.children[1].geometry.border_box.size.width, 49.5);
        let geometry = node.geometry(&theme, laid.geometry.content_box);
        approx(geometry.first.size.width, 199.5);
        node.anchor_layout(&geometry);

        // 缩到 200：usable 199；锚定 199.5 放不下 → 压到 199-32=167，第二窗格到 min 32。
        let laid = layout_root(&element, &theme, Size::new(200.0, 100.0));
        approx(laid.children[0].geometry.border_box.size.width, 167.0);
        approx(laid.children[1].geometry.border_box.origin.x, 168.0);
        approx(laid.children[1].geometry.border_box.size.width, 32.0);
        approx(laid.geometry.overflow.width, 0.0);
        let geometry = node.geometry(&theme, laid.geometry.content_box);
        approx(geometry.first.size.width, 167.0);
        assert!(geometry.diagnostic.is_none());
        node.anchor_layout(&geometry);

        // 再放大到 500：保持当前第一窗格 167，其余给第二窗格 332。
        let laid = layout_root(&element, &theme, Size::new(500.0, 100.0));
        approx(laid.children[0].geometry.border_box.size.width, 167.0);
        approx(laid.children[1].geometry.border_box.origin.x, 168.0);
        approx(laid.children[1].geometry.border_box.size.width, 332.0);
    }

    #[test]
    fn split_read_only_divider_ignores_drag_and_keyboard() {
        let theme = light_theme();
        let state = SplitState::new(SplitRatio::HALF);
        let split: SplitPane<SplitMsg> = SplitPane::new(SplitDirection::Horizontal, state.clone())
            .first(fill_box())
            .second(fill_box())
            .draggable(false)
            .on_resize(SplitMsg::Resize)
            .on_reset(SplitMsg::Reset);
        let element: Element<SplitMsg> = split.into();
        let node = split_node(&element);
        assert!(!node.draggable());
        let laid = layout_root(&element, &theme, Size::new(400.0, 100.0));
        let geometry = node.geometry(&theme, laid.geometry.content_box);
        let update = node.apply_drag(&geometry, 300.0, 0.0);
        assert!(!update.changed);
        assert!(update.resize_message.is_none());
        approx_f32(state.first_fraction(), 0.5);
        let update = node.apply_key(&geometry, SplitKey::End);
        assert!(!update.changed);
        assert!(update.resize_message.is_none());
        approx_f32(state.first_fraction(), 0.5);
        // 程序复位仍可显式走同一路径；不改变只读分隔条的键盘/拖拽语义。
        let update = node.apply_reset(&geometry);
        assert!(!update.changed);
        assert_eq!(update.reset_message, Some(SplitMsg::Reset));
    }

    #[test]
    fn text_lowering_requires_leaf_factory_and_measures_through_leaf_measure() {
        let theme = light_theme();
        let element: Element<()> = Text::body("正文").into();
        assert!(element.validate().is_ok());
        let error = lower_element(&element, None).expect_err("无文本工厂应返回可读错误");
        assert!(error.message().contains("TextLeafFactory"));
        assert!(error.message().contains("LeafMeasure"));

        let factory: TextLeafFactory = Arc::new(|text: Text| {
            assert_eq!(text.content(), "正文");
            Ok(Arc::new(MockTextLeaf {
                width: 40.0,
                height: 20.0,
                baseline: 14.0,
            }) as Arc<dyn LeafMeasure>)
        });
        let laid = layout_root_with_factory(&element, &theme, Size::new(200.0, 100.0), &factory);
        approx(laid.geometry.border_box.size.width, 40.0);
        approx(laid.geometry.border_box.size.height, 20.0);
        assert!(laid.geometry.has_baseline);
        approx(laid.geometry.baseline, 14.0);
        approx(laid.geometry.overflow.width, 0.0);
        approx(laid.geometry.overflow.height, 0.0);
        assert!(laid.children.is_empty());
    }

    #[test]
    fn layout_nodes_expose_logical_children_in_order_and_replacement_does_not_duplicate() {
        // Adaptive 子元素逻辑顺序固定为 Compact、Medium、Expanded（按设置顺序插入也会归位）。
        let adaptive: Adaptive<()> = Adaptive::new()
            .expanded(Box::new().background(tokens::BG_RAISED))
            .compact(Box::new().background(tokens::BG_CANVAS))
            .medium(Box::new().background(tokens::BG_SURFACE));
        let element: Element<()> = adaptive.into();
        let node = adaptive_node(&element);
        assert_eq!(node.children().len(), 3);
        assert_eq!(
            node.children()[0].as_box().unwrap().background,
            Some(tokens::BG_CANVAS)
        );
        assert_eq!(
            node.children()[1].as_box().unwrap().background,
            Some(tokens::BG_SURFACE)
        );
        assert_eq!(
            node.children()[2].as_box().unwrap().background,
            Some(tokens::BG_RAISED)
        );
        let adaptive: Adaptive<()> = Adaptive::new()
            .compact(Box::new().background(tokens::BG_CANVAS))
            .compact(Box::new().background(tokens::BG_SURFACE))
            .medium(Box::new().background(tokens::BG_RAISED))
            .expanded(Box::new().background(tokens::BG_OVERLAY));
        let element: Element<()> = adaptive.into();
        let node = adaptive_node(&element);
        assert_eq!(node.children().len(), 3);
        assert_eq!(
            node.children()[0].as_box().unwrap().background,
            Some(tokens::BG_SURFACE)
        );

        // SplitPane：先设第二再设第一，逻辑顺序仍为第一、第二；重复 first 不重复子元素。
        let split: SplitPane<()> = SplitPane::new(
            SplitDirection::Horizontal,
            SplitState::new(SplitRatio::HALF),
        )
        .second(Box::new().background(tokens::BG_SURFACE))
        .first(Box::new().background(tokens::BG_CANVAS))
        .first(Box::new().background(tokens::BG_RAISED));
        let element: Element<()> = split.into();
        let node = split_node(&element);
        assert_eq!(node.children().len(), 2);
        assert_eq!(
            node.children()[0].as_box().unwrap().background,
            Some(tokens::BG_RAISED)
        );
        assert_eq!(
            node.children()[1].as_box().unwrap().background,
            Some(tokens::BG_SURFACE)
        );

        // Spacer 没有子元素。
        let spacer: Element<()> = Spacer::new().into();
        assert!(spacer.node().children().is_empty());
    }

    /// 与排版集成测试同一套确定性度量的 mock MeasureShaper（仅验证 wiring，不验证字体资产覆盖）。
    struct MockMeasure;

    impl MeasureShaper for MockMeasure {
        fn shape(&self, request: &ShapeRequest<'_>) -> ShapeResult {
            let width: f64 = request
                .text
                .chars()
                .map(|code| {
                    let value = code as u32;
                    if matches!(code, '\u{FE0F}' | '\u{FE0E}' | '\u{200D}' | '\u{20E3}')
                        || (0x1F3FB..=0x1F3FF).contains(&value)
                        || matches!(value, 0x0300..=0x036F)
                    {
                        0.0
                    } else if code == '…' || value < 0x80 {
                        0.5 * request.size_dp
                    } else if value >= 0x2000 {
                        request.size_dp
                    } else {
                        0.75 * request.size_dp
                    }
                })
                .sum();
            ShapeResult {
                width,
                height: request.size_dp * 1.2,
                baseline: request.size_dp * 0.9,
            }
        }
    }

    #[test]
    fn text_lowering_uses_public_typography_text_measure_through_the_leaf_factory() {
        let theme = light_theme();
        let catalog = Arc::new(
            FontCatalog::from_bundled_dir(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"),
            )
            .expect("真实字体资产应能构建字体目录"),
        );
        let factory = typography_text_factory(catalog, theme.clone(), Arc::new(MockMeasure));
        let element: Element<()> = Text::body("abc def").into();
        let laid = layout_root_with_factory(&element, &theme, Size::new(400.0, 100.0), &factory);
        assert!(laid.geometry.border_box.size.width > 0.0);
        assert!(
            laid.geometry.border_box.size.width < 400.0,
            "Hug 文本不应占满可用宽度"
        );
        assert!(laid.geometry.border_box.size.height > 0.0);
        assert!(
            laid.geometry.has_baseline,
            "真实 TextMeasure 应给出首行基线"
        );
        assert!(laid.geometry.baseline > 0.0);
        approx(laid.geometry.overflow.width, 0.0);
        approx(laid.geometry.overflow.height, 0.0);
    }
    /// 测试用未知节点：只有 hook 能降低它（验证 `lower_element_with_hook` 的接管与递归）。
    struct UnknownLeaf;

    impl<M: Clone + 'static> crate::element::ElementNode<M> for UnknownLeaf {
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }

        fn kind(&self) -> &'static str {
            "unknown-leaf"
        }
    }

    /// 把 unknown-leaf 替换成 8×8dp 的叶盒并统计 hook 调用次数的测试 hook。
    struct ProbeHook {
        calls: usize,
    }

    impl<M: Clone + 'static> LowerHook<M> for ProbeHook {
        fn lower(
            &mut self,
            element: &Element<M>,
            _box_path: &[usize],
            _access: &[LowerStep],
        ) -> Result<Option<Box>, UiError> {
            if element.node().kind() == "unknown-leaf" {
                self.calls += 1;
                let mut root = Box::new();
                root.width = Some(SizeRule::fixed(crate::tokens::SPACE_3));
                root.height = Some(SizeRule::fixed(crate::tokens::SPACE_3));
                root.background = Some(crate::tokens::BG_SURFACE);
                return Ok(Some(root));
            }
            Ok(None)
        }
    }

    fn probe_lower(element: &Element<()>, expected_calls: usize) -> Box {
        let mut hook = ProbeHook { calls: 0 };
        let block = lower_element_with_hook(element, None, &mut hook).expect("hook 应接管未知节点");
        assert_eq!(
            hook.calls, expected_calls,
            "hook 调用次数应等于未知节点个数"
        );
        block
    }

    #[test]
    fn lower_hook_replaces_unknown_node_while_default_reports_it() {
        let unknown: Element<()> = Element::from_node(UnknownLeaf);
        let error = lower_element(&unknown, None).expect_err("无 hook 时未知类别必须报错");
        assert!(
            error.message().contains("unknown-leaf"),
            "{}",
            error.message()
        );
        let block = probe_lower(&unknown, 1);
        assert_eq!(block.children.len(), 0);
        assert_eq!(block.width, Some(SizeRule::fixed(crate::tokens::SPACE_3)));
    }

    #[test]
    fn lower_hook_recurses_through_stack_adaptive_and_split_pane() {
        let leaf = || -> Element<()> { Element::from_node(UnknownLeaf) };
        let stack: Element<()> = HStack::new()
            .child(leaf())
            .child(
                Adaptive::new()
                    .compact(leaf())
                    .medium(leaf())
                    .expanded(leaf()),
            )
            .into();
        let block = probe_lower(&stack, 4);
        assert_eq!(block.children.len(), 2);
        let plan_block = &block.children[1];
        assert_eq!(
            plan_block.children.len(),
            3,
            "Adaptive 三个方案都被递归 lowering"
        );
        let split: Element<()> = SplitPane::new(
            SplitDirection::Horizontal,
            SplitState::new(SplitRatio::HALF),
        )
        .first(leaf())
        .second(leaf())
        .into();
        let block = probe_lower(&split, 2);
        assert_eq!(block.children.len(), 2, "SplitPane 两窗格都被递归 lowering");
        assert_eq!(
            block.children[0].width,
            Some(SizeRule::fixed(crate::tokens::SPACE_3))
        );
    }

    /// 记录 hook 收到的 lowered Box 路径、元素身份路径与布局原语通知的测试 hook。
    struct PathHook {
        lowers: Vec<(Vec<usize>, Vec<LowerStep>)>,
        layout_nodes: Vec<(LayoutNodeKind, Vec<usize>, Vec<LowerStep>)>,
    }

    impl<M: Clone + 'static> LowerHook<M> for PathHook {
        fn lower(
            &mut self,
            element: &Element<M>,
            box_path: &[usize],
            access: &[LowerStep],
        ) -> Result<Option<Box>, UiError> {
            if element.node().kind() == "unknown-leaf" {
                self.lowers.push((box_path.to_vec(), access.to_vec()));
                let mut root = Box::new();
                root.width = Some(SizeRule::fixed(crate::tokens::SPACE_3));
                root.height = Some(SizeRule::fixed(crate::tokens::SPACE_3));
                return Ok(Some(root));
            }
            Ok(None)
        }

        fn layout_node(
            &mut self,
            _element: &Element<M>,
            box_path: &[usize],
            access: &[LowerStep],
            kind: LayoutNodeKind,
        ) {
            self.layout_nodes
                .push((kind, box_path.to_vec(), access.to_vec()));
        }
    }

    #[test]
    fn lower_hook_receives_box_paths_access_paths_and_layout_node_notifications() {
        let leaf = || -> Element<()> { Element::from_node(UnknownLeaf) };
        // HStack 的第 2 个子项是 Adaptive（3 方案），其 Compact 方案里再放 SplitPane（两窗格叶）。
        let split: Element<()> = SplitPane::new(
            SplitDirection::Horizontal,
            SplitState::new(SplitRatio::HALF),
        )
        .first(leaf())
        .second(leaf())
        .into();
        let adaptive: Adaptive<()> = Adaptive::new()
            .compact(split)
            .medium(leaf())
            .expanded(leaf());
        let stack: Element<()> = HStack::new().child(leaf()).child(adaptive).into();
        let mut hook = PathHook {
            lowers: Vec::new(),
            layout_nodes: Vec::new(),
        };
        lower_element_with_hook(&stack, None, &mut hook).expect("hook 降低应成功");
        // Adaptive 位于 HStack 子项 1；其 Compact 方案位置 0 内的 SplitPane 两个窗格叶路径为 [1,0,0]/[1,0,1]。
        let lowers: Vec<(Vec<usize>, Vec<LowerStep>)> = hook.lowers.clone();
        assert_eq!(
            lowers,
            vec![
                (vec![0], vec![LowerStep::Child(0)]),
                (
                    vec![1, 0, 0],
                    vec![
                        LowerStep::Child(1),
                        LowerStep::Child(0),
                        LowerStep::Child(0)
                    ]
                ),
                (
                    vec![1, 0, 1],
                    vec![
                        LowerStep::Child(1),
                        LowerStep::Child(0),
                        LowerStep::Child(1)
                    ]
                ),
                (vec![1, 1], vec![LowerStep::Child(1), LowerStep::Child(1)]),
                (vec![1, 2], vec![LowerStep::Child(1), LowerStep::Child(2)]),
            ]
        );
        let kinds: Vec<(LayoutNodeKind, Vec<usize>, Vec<LowerStep>)> = hook.layout_nodes.clone();
        assert_eq!(
            kinds,
            vec![
                (LayoutNodeKind::Adaptive, vec![1], vec![LowerStep::Child(1)],),
                (
                    LayoutNodeKind::Split,
                    vec![1, 0],
                    vec![LowerStep::Child(1), LowerStep::Child(0)],
                ),
            ]
        );
    }
}
