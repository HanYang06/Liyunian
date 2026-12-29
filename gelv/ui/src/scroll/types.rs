//! 滚动与虚拟化的共享类型、常量与错误：轴/对齐、滚动键与命令、滚动条枚举、固定项类型与 `ScrollError`。

use std::fmt;
use std::time::Duration;

use gelv_token::{Length, Token};

use crate::geometry::Point;

/// 滚动条自动淡出的空闲延迟：最后一次滚动/指针靠近/拖动结束后，滚动条保持完全可见的时间，
/// 之后按 `StandardTransition::ScrollbarFade` 淡出。空闲延迟不是动效 token（设计文档只规定
/// “空闲后按动效 token 淡出”），由滚动子系统取 1000ms 并在过程记录中写明。
pub const SCROLLBAR_IDLE_DELAY: Duration = Duration::from_millis(1000);

/// 贴底判定的容差（dp）：偏移距最大偏移不超过该值视为“用户本来贴底”，新内容追加或高度变化
/// 时继续贴底；超过则视为用户正在向上阅读，不拉到底。
pub const STICK_TO_BOTTOM_TOLERANCE: f64 = 0.5;

/// 程序化滚动达到 `ScrollTo` 完整时长（`deliberate`）所需的距离（dp）：移动距离不超过该值时，
/// 时长在 `fast` 与 `deliberate` 之间按距离线性缩短；更远统一用 `deliberate` 作为受距离限制的上界。
pub const SCROLL_TO_FULL_DISTANCE: f64 = 480.0;

/// 滚动轴：纵向、横向或两者（默认纵向）。
///
/// 非活动轴的偏移与最大范围恒为 0；滚动链与键盘滚动按轴独立判断。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ScrollAxis {
    /// 只允许纵向滚动（ScrollArea/VirtualList 的默认）。
    Vertical,
    /// 只允许横向滚动。
    Horizontal,
    /// 横纵双向都可滚动。
    Both,
}

impl ScrollAxis {
    /// 该轴设置是否允许纵向滚动。
    #[must_use]
    pub const fn scrolls_vertical(self) -> bool {
        matches!(self, Self::Vertical | Self::Both)
    }

    /// 该轴设置是否允许横向滚动。
    #[must_use]
    pub const fn scrolls_horizontal(self) -> bool {
        matches!(self, Self::Horizontal | Self::Both)
    }
}

/// 滚动条显示策略。
///
/// `Hidden` 只隐藏视觉滚动条，滚轮/键盘/辅助技术滚动与程序化滚动仍然有效。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ScrollBarVisibility {
    /// 滚动/指针靠近时出现，空闲后按 `ScrollbarFade` 淡出（默认）。
    Auto,
    /// 恒显示。
    Always,
    /// 恒不显示（仍可滚动）。
    Hidden,
}

/// 滚动到目标的元素对齐方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ScrollAlign {
    /// 目标项顶部对齐视口顶部（水平轴为左缘）。
    Start,
    /// 目标项居中于视口。
    Center,
    /// 目标项底部对齐视口底部（水平轴为右缘）。
    End,
    /// 最小必要滚动：已完全可见则不动，否则只滚到刚好完全可见（不居中）。
    Nearest,
}

/// 虚拟列表的项高度配置：固定高度或估计高度，都只来自长度 token 句柄。
///
/// 默认配置是 `Estimated(tokens::SPACE_10)`（与组件契约一致）；`Fixed` 不做实测与修正，
/// `Estimated` 由实测回填修正。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum VirtualItemHeight {
    /// 所有项同一固定高度（token）。
    Fixed(Token<Length>),
    /// 未测项使用估计高度（token），实测项回填真实高度。
    Estimated(Token<Length>),
}

impl VirtualItemHeight {
    /// 固定高度配置。
    #[must_use]
    pub const fn fixed(height: Token<Length>) -> Self {
        Self::Fixed(height)
    }

    /// 估计高度配置。
    #[must_use]
    pub const fn estimated(height: Token<Length>) -> Self {
        Self::Estimated(height)
    }
}

/// 单条滚动条的方向（纵向滚动条或横向滚动条）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ScrollBarOrientation {
    /// 纵向滚动条（thumb 沿 y 移动）。
    Vertical,
    /// 横向滚动条（thumb 沿 x 移动）。
    Horizontal,
}

/// 滚动条上的命中部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ScrollBarPart {
    /// thumb（可拖动滑块）。
    Thumb,
    /// 轨道空白处（点击按页滚动）。
    Track,
}

/// 按下滚动条后的结果；`consumes_pointer()` 为真的结果都不得再传给内容选择/文本选中。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScrollBarPressOutcome {
    /// 按在 thumb 上：开始拖动并进入指针捕获语义（具体捕获由指针接线层设置）；本次按下不滚动。
    ThumbDragStarted,
    /// 按在轨道上：按一页滚动；`changed` 表示偏移是否实际改变（已到边界时不改变）。
    TrackPage {
        /// 本次按页滚动是否实际改变了偏移。
        changed: bool,
    },
    /// 按下点不在轨道/thumb 内：滚动条不处理。
    Outside,
    /// 按在滚动条上但滚动被锁定：不滚动；仍然消费指针。
    Ignored,
}

impl ScrollBarPressOutcome {
    /// 该结果是否消费指针（为真时指针接线层不得把它转给内容选择/文本选中）。
    #[must_use]
    pub const fn consumes_pointer(self) -> bool {
        !matches!(self, Self::Outside)
    }
}

/// 键盘滚动键：焦点控件未消费时才交给 [`scroll_by_key`] / [`ScrollState::apply_command`]。
///
/// 方向键按行步长滚动，`PageUp`/`PageDown` 按一页（视口长度）滚动，`Home`/`End` 到纵向首/尾。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ScrollKey {
    /// 方向键上：按行向上。
    ArrowUp,
    /// 方向键下：按行向下。
    ArrowDown,
    /// 方向键左：按行向左（横向轴）。
    ArrowLeft,
    /// 方向键右：按行向右（横向轴）。
    ArrowRight,
    /// PageUp：向上翻一页。
    PageUp,
    /// PageDown：向下翻一页。
    PageDown,
    /// Home：纵向到顶部。
    Home,
    /// End：纵向到底部。
    End,
}

impl ScrollKey {
    /// 该键对应的统一滚动命令。
    #[must_use]
    pub const fn command(self) -> ScrollCommand {
        match self {
            Self::ArrowUp => ScrollCommand::LineUp,
            Self::ArrowDown => ScrollCommand::LineDown,
            Self::ArrowLeft => ScrollCommand::LineLeft,
            Self::ArrowRight => ScrollCommand::LineRight,
            Self::PageUp => ScrollCommand::PageUp,
            Self::PageDown => ScrollCommand::PageDown,
            Self::Home => ScrollCommand::Home,
            Self::End => ScrollCommand::End,
        }
    }
}

/// 统一的滚动命令（纯数据）：滚轮/触控板、拖动滚动条与轨道点击、键盘滚动、程序化滚动最终都
/// 落到同一组偏移更新上。
///
/// `By`/`Line*`/`Page*` 是相对量（未消费部分可交给外层滚动链）；`To`/`ToTop`/`ToBottom`/`Home`/`End`
/// 是绝对目标；`Home`/`End` 与 `ToTop`/`ToBottom` 都只作用于纵向轴（保留横向偏移）。
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum ScrollCommand {
    /// 相对滚动（滚轮/触控板/拖动、单位 dp）。
    By(Point),
    /// 程序化绝对偏移（立即落点；`scroll_to` 的同一路径）。
    To(Point),
    /// 纵向到顶部。
    ToTop,
    /// 纵向到底部。
    ToBottom,
    /// 键盘上方向：按行向上。
    LineUp,
    /// 键盘下方向：按行向下。
    LineDown,
    /// 键盘左方向：按行向左。
    LineLeft,
    /// 键盘右方向：按行向右。
    LineRight,
    /// 向上翻一页（视口高度）。
    PageUp,
    /// 向下翻一页（视口高度）。
    PageDown,
    /// 纵向到顶部（Home）。
    Home,
    /// 纵向到底部（End）。
    End,
}

/// 一条滚动命令在单个容器上的执行结果。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollCommandOutcome {
    /// 偏移是否实际改变（到达边界、锁定、轴不活动或目标不变时为 false）。
    pub changed: bool,
    /// 未消费的剩余相对滚动量（供滚动链传给外层；绝对目标命令为 `(0, 0)`）。
    pub leftover: Point,
}

/// 虚拟列表最近一次按 key/index 滚动请求的状态。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ScrollRequestStatus {
    /// 还没有请求（默认）。
    #[default]
    Idle,
    /// 已按估计高度落点，等待目标项实测后修正一次。
    PendingCorrection,
    /// 已完成（目标高度已知，或修正已完成）。
    Completed,
    /// 目标 key 不在当前数据中（未知或已被删除），请求取消，不误滚到别的项。
    CancelledMissingKey,
    /// 目标 index 越界，请求取消。
    CancelledOutOfRange,
    /// 被新的请求或用户滚动取消/替代。
    Cancelled,
}

/// 固定项类别：除活动项（[`VirtualListState::set_active_key`] 单独维护）外，需要保持实现、
/// 不被回收的项类别。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FixedItemKind {
    /// 持有焦点的项（列表 roving 焦点之外的实际焦点，如内部可聚焦控件）。
    Focus,
    /// 正在 IME 组字的项。
    Ime,
    /// 作为打开浮层锚点的项。
    OverlayAnchor,
}

/// 滚动/虚拟列表公开句柄的错误：重复 key、未知 key、越界索引。
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScrollError {
    /// 稳定 key 重复：`first` 与 `second` 是前后两个冲突的 0 起逻辑索引。
    DuplicateKey {
        /// 先出现的索引。
        first: usize,
        /// 后出现（重复）的索引。
        second: usize,
    },
    /// 指定的 key 不在当前数据中。
    UnknownKey,
    /// 索引越界。
    IndexOutOfRange {
        /// 请求的索引。
        index: usize,
        /// 当前逻辑项数。
        count: usize,
    },
}

impl fmt::Display for ScrollError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateKey { first, second } => write!(
                formatter,
                "VirtualList key 重复：index {first} 与 index {second}"
            ),
            Self::UnknownKey => write!(formatter, "VirtualList 中不存在该 key"),
            Self::IndexOutOfRange { index, count } => {
                write!(formatter, "VirtualList index {index} 越界（共 {count} 项）")
            }
        }
    }
}

impl std::error::Error for ScrollError {}
