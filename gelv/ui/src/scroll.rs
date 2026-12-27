//! 滚动与虚拟化的平台无关纯模型与公开句柄（`docs/design/liyunian-gelv/scrolling.md`）。
//!
//! 本模块提供滚动与虚拟化子系统的**纯逻辑**：父层持有的共享滚动句柄 [`ScrollState`]、
//! 嵌套滚动链与键盘滚动、滚动锚定、overlay 式滚动条几何与自动显隐、以及虚拟列表的公开句柄
//! [`VirtualListState`]（逻辑项计数、稳定 key、固定/估计/实测高度、实现与回收、按 key/index 定位、
//! 给语义层的集合信息）。它不依赖 GPUI、不做绘制、不接收真实的键盘/指针/IME 事件。
//!
//! 本模块还提供公开原语 [`ScrollArea`]（`component-api.md` §5.3）与元素节点 `ScrollNode`（`kind = "scroll"`）
//! 及其 crate 内只读访问器：视口宽高规则、轴、滚动条显隐、`on_scroll` 回调消息与内容子元素。运行协议
//! （视口/内容测量、`ScrollGeometry`、滚动条 overlay 命中、输入链、`on_scroll` 节流与虚拟化钩子）在
//! crate 私有的 `scroll_wiring` 模块；滚动条绘制、GPUI 滚轮/键盘/指针事件接入、运行时挂载与 M5 的
//! `VirtualList<K, M>` 组件壳仍由后续任务补。
//!
//! # 位置与单位
//!
//! 所有偏移、视口、内容尺寸与几何都是逻辑单位 dp（[`Point`]、[`Size`]、[`Rect`]）。
//! `ScrollState::offset()` 返回当前偏移：x 向右、y 向下，原点在内容左上角；视口看到的是
//! 内容中从 `offset` 开始的一块。滚动轴由 [`ScrollAxis`] 给出（默认纵向），非活动轴的偏移与
//! 最大范围恒为 0。
//!
//! # 夹取、滚动链与输入路径
//!
//! - 偏移始终夹在 `[0, max]`，`max = (content − viewport).max(0)`（按轴分别计算）；内容或视口
//!   变化时按新的最大值收敛，不反弹、不发散（v0 无弹性）。
//! - 用户输入（[`ScrollState::scroll_by`]、[`scroll_chain`]、[`scroll_by_key`]、滚动条拖动/
//!   轨道点击、[`ScrollState::scroll_rect_into_view`] 的焦点滚入除外）、程序化滚动
//!   （[`ScrollState::scroll_to`]、[`scroll_to_top`](ScrollState::scroll_to_top)、
//!   [`scroll_to_bottom`](ScrollState::scroll_to_bottom)、[`ScrollState::scroll_to_animated`]）
//!   都只更新同一份偏移与目标状态，没有第二份滚动位置。
//! - 嵌套滚动链：[`scroll_chain`] 从 `states[0]`（最内层）开始逐层消费相对滚动量，到达边界后的
//!   剩余量传给外层；横纵轴分别判断与传递。`scroll_locked` 为真的容器不消费用户滚动，
//!   `chain_enabled` 为假的容器不参与滚动链（两者都只是原语选项，页面不能私自改链）。
//! - 键盘滚动：[`scroll_by_key`] 接收从最近焦点控件到最外层滚动容器的有序列表，只让**第一个**
//!   能真正改变偏移的容器消费该键（不一次滚两个父容器）；已经到达边界或非横向/纵向轴的容器被跳过。
//!   方向键/Home/End 是否由焦点控件自己消费由焦点子系统决定，只有未被消费的键才交给这里。
//! - 焦点滚入与活动项：[`ScrollState::scroll_rect_into_view`] 把内容矩形以最小必要滚动滚入视野
//!   （完全可见时不滚、不居中）；虚拟列表用 [`scroll_to_index`](VirtualListState::scroll_to_index)
//!   的 [`ScrollAlign::Nearest`] 完成同样的事（[`VirtualListState::reveal_active`]）。
//!
//! # 滚动锁定与程序化滚动
//!
//! `scroll_locked` 只阻止**用户发起的**滚动（滚轮/触控板/键盘/滚动条拖动与轨道点击/滚动链）；
//! 程序化滚动（`scroll_to*`、`scroll_to_animated`、`scroll_rect_into_view`、虚拟列表的按 key/index
//! 定位）不受锁定影响。程序化 `scroll_to` 是立即落点；`scroll_to_animated` 是可选动画路径：时长
//! 取自 `StandardTransition::ScrollTo`（`deliberate` + `standard`）并按距离缩短（短距离从 `fast`
//! 起步，见 [`SCROLL_TO_FULL_DISTANCE`]），减少动态效果下立即完成；每帧由调用方用注入时钟调用
//! [`ScrollState::advance`] 推进，滚轮/触控板输入或新的程序化目标会打断并替代它。
//!
//! # 滚动锚定（虚拟列表）
//!
//! 虚拟列表把当前第一个可见项作为锚点（稳定 key + 它在视口中的 top 偏移）。可见区域上方发生插入、
//! 删除、实测高度回填或测量高度失效时，调整偏移让锚点项的屏幕位置保持不变；锚点项被删除时改选
//! 旧锚点位置最近的存活项，不跳到顶部。用户本来贴底（偏移在底部容差内且内容本来就可滚动）时，
//! 追加或高度变化继续保持贴底；用户已经向上阅读时，追加不拉到底。用户主动滚动（拖动滚动条、
//! 外部写共享 `ScrollState`、程序化动画进行中）时不强制锚定：偏移随用户走，锚点按新位置重取；
//! 程序化按 key/index 定位的待修正请求压过锚定直到完成。锚定只使用可见附近的测量，不做全量测量。
//!
//! # 滚动条纯模型
//!
//! 滚动条是 overlay：几何由调用方给定的轨道矩形（通常贴视口右/下缘、不占内容布局）与最小可拖动
//! 长度算出，显隐与拖动都不改变内容宽度/视口/最大范围。模型给出：
//!
//! - [`ScrollState::scrollbar_geometry`]：轨道/thumb 命中矩形与 thumb 长度（最小长度夹取）；
//!   不可滚动（该轴最大偏移为 0）时返回 `None`。
//! - [`ScrollState::scrollbar_press`] / [`scrollbar_drag_to`](ScrollState::scrollbar_drag_to) /
//!   [`scrollbar_release`](ScrollState::scrollbar_release)：按下 thumb 开始拖动（指针捕获由接线层
//!   设置；拖出轨道仍按指针位置夹取映射偏移，松开释放）；按在轨道上按一页（视口长度）滚动；
//!   任何落在轨道/thumb 上的按下都由滚动条消费，指针接线层不得把它传给内容选择/文本选中
//!   （[`ScrollBarPressOutcome::consumes_pointer`]）。
//! - [`ScrollState::scrollbar_presence`]：[`ScrollBarVisibility::Auto`] 下按注入时钟判断显隐：
//!   滚动或指针靠近后立即显示，空闲 [`SCROLLBAR_IDLE_DELAY`] 后按 `ScrollbarFade`（`fast` + `exit`，
//!   来自主题 `TransitionTokens`）淡出，减少动态效果下立即切换；[`ScrollBarVisibility::Always`]
//!   恒显示、[`ScrollBarVisibility::Hidden`] 恒不显示（Hidden 仍可用滚轮/键盘/辅助技术滚动）。
//!   滚动/拖动输入本身不带时间，接线层在每次滚动输入或观察到偏移变化时调用
//!   [`ScrollState::note_scrollbar_activity`]，并用注入时钟与 `TransitionTokens` 查询 presence。
//!
//! # 虚拟列表
//!
//! [`VirtualListState`] 内部持有**同一份**共享 [`ScrollState`]（[`VirtualListState::scroll_state`]
//! 返回它的克隆，不新建滚动实例）。逻辑数据由 [`VirtualListState::set_keys`] 按顺序给定稳定 key：
//! 重复 key 是 [`ScrollError::DuplicateKey`]；`K` 只有 `Clone + Eq + 'static`，因此 key 查找是
//! 线性扫描（不在每帧热路径上），大列表可用 [`VirtualListState::set_keys_unchecked`]（调用方保证
//! 唯一）避免重复检查的二次方最坏情况，但 `set_keys` 的正常路径会对保持顺序/单段增删的同步走 O(n)
//! 并保留按 key 的实测高度。
//!
//! 高度配置是 [`VirtualItemHeight::Fixed`]（所有项同一 token 高度，不测量、不修正）或
//! [`VirtualItemHeight::Estimated`]（未测项用估计高度，实测用 [`report_item_height`](VirtualListState::report_item_height)
//! 回填；总高度始终等于已测与估计之和，按 Fenwick 前缀和 O(log n) 更新与定位）。
//! [`invalidate_measured_heights`](VirtualListState::invalidate_measured_heights) 在宽度/字体/样式/
//! 缩放变化时让已测高度失效为估计并用锚点保持阅读位置（不读字体，由调用方触发重测）。
//!
//! 实现集合 = 可见项 + overscan + 固定项（活动项、显式 pin 的焦点/IME 组字/浮层锚点项），
//! 由 [`VirtualListState::realized`] 给出；其余项被回收（元素/回调由接线层释放；本模型只保留
//! 逻辑 key、实测高度与按 key 的选中/活动/展开/固定状态）。按 key 请求滚动
//! （[`scroll_to_key`](VirtualListState::scroll_to_key)，等价于 `Nearest`）或按 index
//! （[`scroll_to_index`](VirtualListState::scroll_to_index)，`Start`/`Center`/`End`/`Nearest`）
//! 先按当前高度（估计）落点；目标项尚未实测时结果状态是
//! [`ScrollRequestStatus::PendingCorrection`]，待目标项实测后按真实高度**修正一次**并变为
//! `Completed`，不反复抖动。目标 key 不存在/已删除时请求取消（`CancelledMissingKey`），不误滚到
//! 别的项；越界 index 取消（`CancelledOutOfRange`）；新请求或用户滚动取消旧请求（`Cancelled`）。
//! 数据更新（插入/删除/重排）按 key 重新定位：待修正请求的 key 仍存在则继续指向同一项，正在阅读
//! 的位置按锚定保持。
//!
//! # 语义输出
//!
//! [`VirtualListState::semantics`] 返回 [`VirtualListSemantics`]：逻辑总项数、活动项/选中项的
//! 0 起索引与当前实现集合；[`VirtualListSemantics::container`] / [`item`](VirtualListSemantics::item)
//! 直接给出 `semantics` 模块的 [`Collection`]（总数与 index，未实现项不丢计数），由语义层按 key
//! 挂到 List/ListItem 节点。选中与活动按 key 记录，跨滚动、回收与重排保留。
//!
//! # 不在本模块范围
//!
//! 本模块交付公开原语 [`ScrollArea`]、元素节点 `ScrollNode`（`kind = "scroll"`）与上文的纯数据/纯算法/
//! 共享句柄；布局/几何/命中/输入链/`on_scroll` 节流/虚拟化钩子的 crate 内运行协议在私有模块
//! `scroll_wiring`。以下由后续任务接线：adapter/paint（滚动条外观、裁剪绘制、光标）、GPUI 滚轮/键盘/
//! 指针捕获事件的归一化与宿主接线、运行时挂载与 `on_scroll` 消息入队、M5 的 `VirtualList<K, M>`
//! 组件壳、滚动条颜色/粗细/圆角 token 与高对比/缩放外观、平台无障碍暴露（UIA/AccessKit）与真实窗口冒烟。

// 偏移/目标/尺寸都以 dp 浮点表示；输入清洗与夹取都是确定性运算，精确比较用于“是否实际改变”的判断。
// Result 方法的错误在各自函数文档的“返回/取消”说明里逐条写清（与 typography.rs 的同一取舍）；
// `scroll_to_key` 按冻结的组件 API 契约以 `K` 传值（K: Clone + Eq）。
#![allow(
    clippy::float_cmp,
    clippy::missing_errors_doc,
    clippy::needless_pass_by_value
)]

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::ops::Range;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use gelv_token::{Length, Token};

use crate::box_model::{FillWeight, SizeRule};
use crate::element::{Element, ElementNode};
use crate::geometry::{Point, Rect, Size};
use crate::motion::{
    DurationRole, EasingCurve, ReducedMotion, StandardTransition, TransitionTokens,
};
use crate::semantics::Collection;
use crate::theme::Theme;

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

/// 父层持有的共享滚动句柄：`Clone` 克隆共享同一份偏移、目标、视口/内容尺寸、锁定与滚动条状态，
/// 内部可变；没有全局滚动状态。页面只通过本句柄读写偏移/滚动条，不接触裸样式或底座类型。
///
/// 偏移始终夹在 `[0, max]`；程序化滚动（[`scroll_to`](Self::scroll_to) 等）与用户滚动
/// （[`scroll_by`](Self::scroll_by)、[`scroll_chain`]、[`scroll_by_key`]、滚动条拖动/轨道点击）
/// 走同一份状态更新路径。
#[derive(Clone)]
pub struct ScrollState {
    // 共享的内部状态；用 Arc<Mutex> 让克隆句柄共享同一份滚动状态（父层持有，控件绑定克隆）。
    inner: Arc<Mutex<ScrollInner>>,
}

impl fmt::Debug for ScrollState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let inner = self.lock();
        formatter
            .debug_struct("ScrollState")
            .field("offset", &inner.offset)
            .field("max", &inner.max)
            .field("target", &inner.target)
            .field("axis", &inner.axis)
            .field("locked", &inner.locked)
            .finish()
    }
}

impl Default for ScrollState {
    fn default() -> Self {
        Self::new()
    }
}

/// 滚动状态的内部纯值：所有字段都由 [`ScrollState`] 的互斥锁保护。
#[derive(Clone, Debug)]
struct ScrollInner {
    // 当前偏移（dp，已夹取）。
    offset: Point,
    // 视口尺寸（dp，sanitize 后非负有限）。
    viewport: Size,
    // 内容尺寸（dp，sanitize 后非负有限）。
    content: Size,
    // 当前最大偏移（按轴计算；非活动轴恒 0）。
    max: Point,
    // 滚动轴。
    axis: ScrollAxis,
    // 当前目标偏移：有动画时是动画终点，否则等于当前偏移。
    target: Point,
    // 程序化滚动动画（`scroll_to_animated` 启动；`advance(now)` 推进）。
    animation: Option<ScrollAnimation>,
    // 滚动锁：只阻止用户发起的滚动，程序化滚动不受影响。
    locked: bool,
    // 是否参与滚动链/键盘滚动（false 时被滚动链跳过）。
    chain_enabled: bool,
    // 滚动条显示策略。
    scrollbar_visibility: ScrollBarVisibility,
    // Auto 模式下最后一次滚动/指针靠近/离开/拖动的时间（注入时钟）。
    scrollbar_last_activity: Option<Duration>,
    // 指针是否靠近滚动条（靠近期间恒显示）。
    scrollbar_pointer_near: bool,
    // 正在进行的滚动条 thumb 拖动（指针捕获语义）。
    drag: Option<ScrollBarDrag>,
}

impl ScrollInner {
    /// 句柄的初始状态：零偏移、纵向轴、无内容、无动画、未锁定、参与滚动链、滚动条 Auto。
    fn new() -> Self {
        Self {
            offset: Point::new(0.0, 0.0),
            viewport: Size::new(0.0, 0.0),
            content: Size::new(0.0, 0.0),
            max: Point::new(0.0, 0.0),
            axis: ScrollAxis::Vertical,
            target: Point::new(0.0, 0.0),
            animation: None,
            locked: false,
            chain_enabled: true,
            scrollbar_visibility: ScrollBarVisibility::Auto,
            scrollbar_last_activity: None,
            scrollbar_pointer_near: false,
            drag: None,
        }
    }
}

/// 程序化滚动动画：从 `from` 沿 `easing` 在 `duration` 内插值到 `to`，时钟起点是 `start`（注入时钟）。
#[derive(Clone, Copy, Debug)]
struct ScrollAnimation {
    // 动画起始偏移（已夹取）。
    from: Point,
    // 动画终点（已夹取；内容/视口变化时重新夹取或取消）。
    to: Point,
    // 起始时刻（注入时钟）。
    start: Duration,
    // 动画时长（来自 ScrollTo 角色按距离缩短；非零）。
    duration: Duration,
    // 缓动曲线（来自 TransitionTokens 的 standard 角色）。
    easing: EasingCurve,
}

/// 滚动条 thumb 拖动的状态：按下时记录轨道与 thumb 几何，拖动时按指针位置映射偏移（离开轨道仍继续）。
#[derive(Clone, Copy, Debug)]
struct ScrollBarDrag {
    // 拖动方向。
    orientation: ScrollBarOrientation,
    // 轨道主轴起点（纵向 y / 横向 x）。
    track_origin: f64,
    // 轨道长度（主轴，dp）。
    track_length: f64,
    // 按下时的 thumb 长度（拖动期间保持不变，偏移换算稳定）。
    thumb_length: f64,
    // 按下点相对 thumb 起点的主轴偏移（dp，保持抓取点）。
    grab: f64,
}

/// 滚动条几何（overlay 式）：轨道与 thumb 的命中矩形都由调用方给定的轨道矩形与最小可拖动长度算出，
/// 不参与内容布局；显隐与拖动都不改变内容宽度/视口/最大范围。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollBarGeometry {
    /// 滚动条方向。
    pub orientation: ScrollBarOrientation,
    /// 轨道矩形（调用方给的 overlay 轨道命中区）。
    pub track: Rect,
    /// thumb 的绘制/命中矩形（位于轨道内；长度不小于最小可拖动长度，除非轨道本身更短）。
    pub thumb: Rect,
    /// 轨道主轴长度（dp）。
    pub track_length: f64,
    /// thumb 主轴长度（dp，已夹最小可拖动长度）。
    pub thumb_length: f64,
    /// 生效的最小 thumb 长度（dp，已清洗为非负有限）。
    pub min_thumb_length: f64,
}

impl ScrollBarGeometry {
    /// 命中测试：先 thumb 后轨道；不在轨道/thumb 内返回 `None`。
    #[must_use]
    pub fn hit_test(&self, point: Point) -> Option<ScrollBarPart> {
        if self.thumb.contains(point) {
            Some(ScrollBarPart::Thumb)
        } else if self.track.contains(point) {
            Some(ScrollBarPart::Track)
        } else {
            None
        }
    }
}

/// 滚动条在某一时刻的显隐状态（由 [`ScrollState::scrollbar_presence`] 计算）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollBarPresence {
    /// 是否应绘制/可命中（淡出中仍为 true；完全淡出或 `Hidden` 为 false）。
    pub visible: bool,
    /// 透明度 `0.0..=1.0`：`Always`/刚活动时为 1，淡出中按 `ScrollbarFade` 的 `exit` 曲线从 1 降到 0。
    pub opacity: f64,
    /// 是否正处于 `ScrollbarFade` 淡出动画中。
    pub fading: bool,
}

impl ScrollBarPresence {
    /// 完全隐藏时的 presence（`visible = false`、`opacity = 0`、非淡出）。
    const HIDDEN: Self = Self {
        visible: false,
        opacity: 0.0,
        fading: false,
    };

    /// 完全显示时的 presence（`visible = true`、`opacity = 1`、非淡出）。
    const SHOWN: Self = Self {
        visible: true,
        opacity: 1.0,
        fading: false,
    };
}

impl ScrollState {
    /// 创建一份新的滚动句柄：零偏移、纵向轴、无内容、未锁定、参与滚动链、滚动条 `Auto`。
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(ScrollInner::new())),
        }
    }

    /// 锁住内部状态；互斥锁中毒时取回内部值（本模块的临界区不会留下半改状态）。
    fn lock(&self) -> MutexGuard<'_, ScrollInner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 当前偏移（dp，始终夹在 `[0, max_offset]`）。
    #[must_use]
    pub fn offset(&self) -> Point {
        self.lock().offset
    }

    /// 当前目标偏移（dp）：程序化动画进行中是动画终点，否则等于当前偏移。
    #[must_use]
    pub fn target(&self) -> Point {
        self.lock().target
    }

    /// 当前最大偏移（dp）：`(content − viewport).max(0)` 按轴计算，非活动轴为 0。
    #[must_use]
    pub fn max_offset(&self) -> Point {
        self.lock().max
    }

    /// 当前视口尺寸（dp）。
    #[must_use]
    pub fn viewport(&self) -> Size {
        self.lock().viewport
    }

    /// 当前内容尺寸（dp）。
    #[must_use]
    pub fn content_size(&self) -> Size {
        self.lock().content
    }

    /// 当前滚动轴（`scroll_locked`/链是否参与之外的“方向”查询）。
    #[must_use]
    pub fn axis(&self) -> ScrollAxis {
        self.lock().axis
    }

    /// crate 内句柄身份：同一个共享句柄的克隆返回同一值（`Arc` 数据指针），不同句柄不同。
    ///
    /// 运行时按它把 `on_scroll` 节流状态与观察到的偏移跨重建绑定到父层持有的 `ScrollState`
    /// （同一句柄重建后节流基线/待通知偏移不丢；句柄卸载后记录可清理）。不是公开身份，不进入语义 id。
    #[must_use]
    pub(crate) fn handle_id(&self) -> usize {
        std::sync::Arc::as_ptr(&self.inner) as usize
    }

    /// 设置滚动轴；缩窄轴时立即按新的最大偏移夹取偏移与目标（被禁用轴的分量归 0）。
    pub fn set_axis(&self, axis: ScrollAxis) {
        let mut inner = self.lock();
        inner.axis = axis;
        reconcile_bounds(&mut inner);
    }

    /// 同时更新视口与内容尺寸并重新计算最大偏移、夹取偏移与目标（内容/视口变化的唯一入口）。
    ///
    /// 非有限或负的尺寸分量按 0 处理；内容缩短导致偏移越界时按新的最大值收敛；进行中的
    /// 程序化动画终点重新夹取，若已与当前偏移重合则结束动画。
    pub fn set_metrics(&self, viewport: Size, content: Size) {
        let mut inner = self.lock();
        inner.viewport = sanitize_size(viewport);
        inner.content = sanitize_size(content);
        reconcile_bounds(&mut inner);
    }

    /// 只更新视口尺寸（等价于 `set_metrics(viewport, 当前内容尺寸)`）。
    pub fn set_viewport(&self, viewport: Size) {
        let mut inner = self.lock();
        inner.viewport = sanitize_size(viewport);
        reconcile_bounds(&mut inner);
    }

    /// 只更新内容尺寸（等价于 `set_metrics(当前视口尺寸, content)`）。
    pub fn set_content_size(&self, content: Size) {
        let mut inner = self.lock();
        inner.content = sanitize_size(content);
        reconcile_bounds(&mut inner);
    }

    /// 程序化滚动到绝对偏移（dp）：立即落到目标并夹在 `[0, max]`；打断未完成的动画。
    ///
    /// 与用户滚动走同一份偏移/目标状态；不受滚动锁影响。
    pub fn scroll_to(&self, target: Point) {
        let mut inner = self.lock();
        let _ = scroll_to_inner(&mut inner, target);
    }

    /// 程序化纵向滚动到顶部（y = 0，保留横向偏移）。
    pub fn scroll_to_top(&self) {
        let mut inner = self.lock();
        let target = Point::new(inner.offset.x, 0.0);
        let _ = scroll_to_inner(&mut inner, target);
    }

    /// 程序化纵向滚动到底部（y = max.y，保留横向偏移）。
    pub fn scroll_to_bottom(&self) {
        let mut inner = self.lock();
        let target = Point::new(inner.offset.x, inner.max.y);
        let _ = scroll_to_inner(&mut inner, target);
    }

    /// 相对滚动（滚轮/触控板/拖动滚动条等用户输入，单位 dp）：按轴分别夹取，返回未消费的剩余量
    /// （供 [`scroll_chain`] 传给外层）。
    ///
    /// 滚动被锁定或轴不活动时该轴的分量原样返回（不消费）；有进行中的程序化动画时用户输入会
    /// 打断动画并从当前偏移继续。
    #[must_use = "返回未消费的剩余滚动量，滚动链需要把它传给外层"]
    pub fn scroll_by(&self, delta: Point) -> Point {
        let mut inner = self.lock();
        scroll_by_inner(&mut inner, delta)
    }

    /// 执行一条统一滚动命令（见 [`ScrollCommand`]）；`line_step` 是方向键的行步长（dp，非有限或负值按 0）。
    ///
    /// `scroll_to`/`scroll_by`/键盘命令都落到同一内部路径；返回是否实际改变偏移与剩余相对量。
    /// 程序化 `To`/`ToTop`/`ToBottom`/`Home`/`End` 不受滚动锁影响；相对命令受滚动锁与滚动链开关约束。
    #[must_use]
    pub fn apply_command(&self, command: ScrollCommand, line_step: f64) -> ScrollCommandOutcome {
        let mut inner = self.lock();
        apply_command_inner(&mut inner, command, line_step)
    }

    /// 把内容坐标中的矩形以最小必要滚动滚入视野（焦点进入被遮挡控件/活动项时使用）：
    /// 已完全可见时不滚；否则只滚到刚好露出对应边缘，不居中。返回偏移是否改变。
    ///
    /// 这是程序化定位（不受滚动锁影响），会打断进行中的程序化动画；非有限矩形不处理。
    #[must_use]
    pub fn scroll_rect_into_view(&self, content_rect: Rect) -> bool {
        let mut inner = self.lock();
        if !rect_is_finite(&content_rect) {
            return false;
        }
        let mut target = inner.offset;
        let viewport = inner.viewport;
        if inner.axis.scrolls_vertical() {
            let top = content_rect.origin.y;
            let bottom = content_rect.bottom();
            if top < inner.offset.y {
                target.y = top;
            } else if bottom > inner.offset.y + viewport.height {
                target.y = bottom - viewport.height;
            }
        }
        if inner.axis.scrolls_horizontal() {
            let left = content_rect.origin.x;
            let right = content_rect.right();
            if left < inner.offset.x {
                target.x = left;
            } else if right > inner.offset.x + viewport.width {
                target.x = right - viewport.width;
            }
        }
        let target = clamp_point(sanitize_point(target), inner.max);
        if target == inner.offset {
            return false;
        }
        inner.animation = None;
        inner.offset = target;
        inner.target = target;
        true
    }

    /// 可选的程序化滚动动画（`ScrollTo` 角色）：设置目标并按距离缩短时长；返回是否启动了动画。
    ///
    /// 立即完成（返回 `false` 并直接落到目标）的情形：目标与当前偏移相同、减少动态效果
    /// （[`ReducedMotion::is_reduced`]）或算出的时长为 0。时长规则：`fast` 起步，随主轴距离在
    /// [`SCROLL_TO_FULL_DISTANCE`] 内线性增长到 `ScrollTo` 的 `deliberate` 上界；缓动取 `ScrollTo` 的
    /// `standard` 曲线。动画期间每帧调用 [`advance`](Self::advance) 推进；滚轮等用户输入、
    /// 新的 `scroll_to`/`scroll_to_animated` 会替代它。
    #[must_use]
    pub fn scroll_to_animated(
        &self,
        target: Point,
        tokens: &TransitionTokens,
        reduced_motion: ReducedMotion,
        now: Duration,
    ) -> bool {
        let mut inner = self.lock();
        let to = clamp_point(sanitize_point(target), inner.max);
        if to == inner.offset {
            inner.animation = None;
            inner.target = inner.offset;
            return false;
        }
        let timing = StandardTransition::ScrollTo.timing();
        let full = tokens.duration(timing.duration());
        let base = tokens.duration(DurationRole::Fast).min(full);
        let easing = tokens.easing(timing.easing());
        let distance = (to.x - inner.offset.x)
            .abs()
            .max((to.y - inner.offset.y).abs());
        let ratio = if distance.is_finite() {
            (distance / SCROLL_TO_FULL_DISTANCE).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let span = full.saturating_sub(base);
        let duration = base.saturating_add(span.mul_f64(ratio));
        if reduced_motion.is_reduced() || duration.is_zero() {
            inner.animation = None;
            inner.offset = to;
            inner.target = to;
            return false;
        }
        inner.animation = Some(ScrollAnimation {
            from: inner.offset,
            to,
            start: now,
            duration,
            easing,
        });
        inner.target = to;
        true
    }

    /// 用注入时钟推进程序化滚动动画一步；返回偏移是否改变。
    ///
    /// 无动画时不做任何事。到达或超过终点时间时落到目标并结束动画；时钟倒退（`now < start`）
    /// 按进度 0 处理。
    #[must_use]
    pub fn advance(&self, now: Duration) -> bool {
        let mut inner = self.lock();
        let Some(animation) = inner.animation else {
            return false;
        };
        let offset = if now.saturating_sub(animation.start) >= animation.duration {
            inner.animation = None;
            inner.target = animation.to;
            animation.to
        } else {
            let total = animation.duration.as_secs_f64();
            let elapsed = now.saturating_sub(animation.start).as_secs_f64();
            let progress = if total > 0.0 {
                (elapsed / total).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let eased = animation.easing.sample(progress);
            let candidate = Point::new(
                animation.from.x + (animation.to.x - animation.from.x) * eased,
                animation.from.y + (animation.to.y - animation.from.y) * eased,
            );
            clamp_point(sanitize_point(candidate), inner.max)
        };
        if offset == inner.offset {
            return false;
        }
        inner.offset = offset;
        true
    }

    /// 当前是否有进行中的程序化滚动动画。
    #[must_use]
    pub fn is_animating(&self) -> bool {
        self.lock().animation.is_some()
    }

    /// crate 内帧调度查询：程序化滚动动画的结束时刻（注入时钟）；没有进行中的动画时为 `None`。
    ///
    /// 运行时把它并入下一帧截止时间：动画期间逐帧请求帧，结束时刻到达后 `advance` 落到目标并清除动画。
    #[must_use]
    pub(crate) fn animation_end(&self) -> Option<Duration> {
        let inner = self.lock();
        inner
            .animation
            .as_ref()
            .and_then(|animation| animation.start.checked_add(animation.duration))
    }

    /// 取消进行中的程序化滚动动画（偏移停在当前值，目标回到当前偏移）；返回是否取消了一段动画。
    #[must_use]
    pub fn cancel_scroll_animation(&self) -> bool {
        let mut inner = self.lock();
        if inner.animation.take().is_some() {
            inner.target = inner.offset;
            true
        } else {
            false
        }
    }

    /// 设置滚动锁（只阻止用户发起的滚动：滚轮/触控板/键盘/滚动条/滚动链；程序化滚动不受影响）。
    pub fn set_scroll_locked(&self, locked: bool) {
        self.lock().locked = locked;
    }

    /// 当前是否锁定用户滚动。
    #[must_use]
    pub fn is_scroll_locked(&self) -> bool {
        self.lock().locked
    }

    /// 设置是否参与滚动链/键盘滚动（false 时 [`scroll_chain`] 与 [`scroll_by_key`] 跳过本容器；
    /// 直接调用 [`scroll_by`](Self::scroll_by) 不受影响）。
    pub fn set_chain_enabled(&self, enabled: bool) {
        self.lock().chain_enabled = enabled;
    }

    /// 当前是否参与滚动链。
    #[must_use]
    pub fn is_chain_enabled(&self) -> bool {
        self.lock().chain_enabled
    }

    /// 计算一条 overlay 滚动条的几何（轨道/thumb 命中矩形与 thumb 长度）。
    ///
    /// `track` 是调用方给的 overlay 轨道矩形（通常贴视口右/下缘，不占内容布局）；
    /// `min_thumb_length` 是最小可拖动 thumb 长度（dp，由布局/token 层给出）。该轴不可滚动
    /// （最大偏移为 0）或轨道主轴长度为 0 时返回 `None`。thumb 长度 = 轨道长度 × 视口/内容占比，
    /// 夹到不小于 `min_thumb_length` 且不超过轨道长度；位置由偏移按可移动余量线性映射。
    #[must_use]
    pub fn scrollbar_geometry(
        &self,
        orientation: ScrollBarOrientation,
        track: Rect,
        min_thumb_length: f64,
    ) -> Option<ScrollBarGeometry> {
        let inner = self.lock();
        let vertical = matches!(orientation, ScrollBarOrientation::Vertical);
        let track_origin = if vertical {
            track.origin.y
        } else {
            track.origin.x
        };
        let track_length = if vertical {
            track.size.height
        } else {
            track.size.width
        };
        let max_axis = if vertical { inner.max.y } else { inner.max.x };
        let viewport_axis = if vertical {
            inner.viewport.height
        } else {
            inner.viewport.width
        };
        if max_axis <= 0.0 || !track_length.is_finite() || track_length <= 0.0 {
            return None;
        }
        let min_thumb = if min_thumb_length.is_finite() {
            min_thumb_length.max(0.0)
        } else {
            0.0
        };
        let content_axis = viewport_axis + max_axis;
        let ratio = if content_axis > 0.0 {
            (viewport_axis / content_axis).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let thumb_length = (track_length * ratio).max(min_thumb).min(track_length);
        let travel = track_length - thumb_length;
        let offset_axis = if vertical {
            inner.offset.y
        } else {
            inner.offset.x
        };
        let thumb_start = if travel > 0.0 {
            track_origin + (offset_axis / max_axis).clamp(0.0, 1.0) * travel
        } else {
            track_origin
        };
        let thumb = if vertical {
            Rect::new(
                track.origin.x,
                thumb_start,
                track.size.width.max(0.0),
                thumb_length,
            )
        } else {
            Rect::new(
                thumb_start,
                track.origin.y,
                thumb_length,
                track.size.height.max(0.0),
            )
        };
        Some(ScrollBarGeometry {
            orientation,
            track,
            thumb,
            track_length,
            thumb_length,
            min_thumb_length: min_thumb,
        })
    }

    /// 处理滚动条上的指针按下：thumb → 开始拖动（捕获指针语义，本次不滚动）；轨道 → 按一页滚动；
    /// 轨道外 → `Outside`；滚动被锁定 → `Ignored`。
    ///
    /// 任何非 `Outside` 结果都消费指针（[`ScrollBarPressOutcome::consumes_pointer`]），指针接线层不得
    /// 把它转给内容选择/文本选中。`geometry` 必须是本状态刚算出的几何（[`scrollbar_geometry`](Self::scrollbar_geometry)）。
    /// 开始拖动会打断进行中的程序化动画（用户接管）。
    #[must_use]
    pub fn scrollbar_press(
        &self,
        geometry: &ScrollBarGeometry,
        point: Point,
    ) -> ScrollBarPressOutcome {
        let mut inner = self.lock();
        let vertical = matches!(geometry.orientation, ScrollBarOrientation::Vertical);
        let on_thumb = geometry.thumb.contains(point);
        let on_track = geometry.track.contains(point);
        if !on_thumb && !on_track {
            return ScrollBarPressOutcome::Outside;
        }
        if inner.locked {
            return ScrollBarPressOutcome::Ignored;
        }
        let point_axis = if vertical { point.y } else { point.x };
        let thumb_origin = if vertical {
            geometry.thumb.origin.y
        } else {
            geometry.thumb.origin.x
        };
        if on_thumb {
            inner.animation = None;
            inner.target = inner.offset;
            inner.drag = Some(ScrollBarDrag {
                orientation: geometry.orientation,
                track_origin: if vertical {
                    geometry.track.origin.y
                } else {
                    geometry.track.origin.x
                },
                track_length: geometry.track_length,
                thumb_length: geometry.thumb_length,
                grab: point_axis - thumb_origin,
            });
            ScrollBarPressOutcome::ThumbDragStarted
        } else {
            let max_axis = if vertical { inner.max.y } else { inner.max.x };
            let viewport_axis = if vertical {
                inner.viewport.height
            } else {
                inner.viewport.width
            };
            let page = if viewport_axis > 0.0 {
                viewport_axis
            } else {
                max_axis
            };
            let delta_axis = if point_axis < thumb_origin {
                -page
            } else {
                page
            };
            let delta = if vertical {
                Point::new(0.0, delta_axis)
            } else {
                Point::new(delta_axis, 0.0)
            };
            let leftover = scroll_by_inner(&mut inner, delta);
            ScrollBarPressOutcome::TrackPage {
                changed: leftover != delta,
            }
        }
    }

    /// 拖动滚动条 thumb 到指针位置（指针已捕获，可离开轨道）：按按下时的抓取点与轨道几何把指针
    /// 位置线性映射到该轴偏移并夹取；返回偏移是否改变。
    ///
    /// 没有进行中的拖动、滚动被锁定、或该轴已不可滚动时返回 `false`（拖动状态保留到松开）。
    #[must_use]
    pub fn scrollbar_drag_to(&self, point: Point) -> bool {
        let mut inner = self.lock();
        let Some(drag) = inner.drag else {
            return false;
        };
        if inner.locked {
            return false;
        }
        let point_axis = if matches!(drag.orientation, ScrollBarOrientation::Vertical) {
            point.y
        } else {
            point.x
        };
        if !point_axis.is_finite() {
            return false;
        }
        let travel = drag.track_length - drag.thumb_length;
        let ratio = if travel > 0.0 {
            ((point_axis - drag.grab - drag.track_origin) / travel).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let vertical = matches!(drag.orientation, ScrollBarOrientation::Vertical);
        let max_axis = if vertical { inner.max.y } else { inner.max.x };
        let new_axis = (ratio * max_axis).clamp(0.0, max_axis);
        let before = inner.offset;
        if vertical {
            inner.offset.y = new_axis;
        } else {
            inner.offset.x = new_axis;
        }
        inner.target = inner.offset;
        inner.animation = None;
        inner.offset != before
    }

    /// 松开滚动条拖动（释放指针捕获）；返回之前是否在拖动。
    #[must_use]
    pub fn scrollbar_release(&self) -> bool {
        self.lock().drag.take().is_some()
    }

    /// 当前是否正在拖动滚动条 thumb（拖动期间滚动条恒显示、内容变化不强制锚定）。
    #[must_use]
    pub fn is_dragging_scrollbar(&self) -> bool {
        self.lock().drag.is_some()
    }

    /// 设置滚动条显示策略（只影响 [`scrollbar_presence`](Self::scrollbar_presence) 的显隐，不改滚动能力）。
    pub fn set_scrollbar_visibility(&self, visibility: ScrollBarVisibility) {
        self.lock().scrollbar_visibility = visibility;
    }

    /// 当前滚动条显示策略。
    #[must_use]
    pub fn scrollbar_visibility(&self) -> ScrollBarVisibility {
        self.lock().scrollbar_visibility
    }

    /// 记一次滚动条活动（滚动输入、观察到偏移变化、拖动/轨道点击等）：Auto 模式下立即显示，
    /// 并把空闲计时重置到 `now`（注入时钟）。滚动输入本身不带时间，接线层在每次滚动输入或
    /// 观察到偏移变化后调用本方法。
    pub fn note_scrollbar_activity(&self, now: Duration) {
        let mut inner = self.lock();
        inner.scrollbar_last_activity = Some(now);
    }

    /// 设置指针是否靠近滚动条（靠近期间 Auto 模式恒显示）；进入或离开都会把空闲计时重置到 `now`。
    pub fn set_scrollbar_pointer_near(&self, near: bool, now: Duration) {
        let mut inner = self.lock();
        inner.scrollbar_pointer_near = near;
        inner.scrollbar_last_activity = Some(now);
    }

    /// 计算 `now` 时刻滚动条的显隐与透明度（纯查询，不改状态）。
    ///
    /// `Always` 恒显示；`Hidden` 恒隐藏；`Auto` 在拖动中或指针靠近时完全显示，否则从最后一次
    /// 活动起空闲 [`SCROLLBAR_IDLE_DELAY`] 后按 `StandardTransition::ScrollbarFade`（`fast` + `exit`，
    /// 时长/曲线取自 `tokens`）淡出；减少动态效果时淡出时长按 0（空闲后立即隐藏）。
    /// 接线层用注入时钟与 [`TransitionTokens`] 查询，不需要真实 sleep，也不需要常驻定时器
    /// （只需在显示期间按剩余时间请求帧）。
    #[must_use]
    pub fn scrollbar_presence(
        &self,
        now: Duration,
        tokens: &TransitionTokens,
        reduced_motion: ReducedMotion,
    ) -> ScrollBarPresence {
        let inner = self.lock();
        match inner.scrollbar_visibility {
            ScrollBarVisibility::Always => ScrollBarPresence::SHOWN,
            ScrollBarVisibility::Hidden => ScrollBarPresence::HIDDEN,
            ScrollBarVisibility::Auto => {
                if inner.drag.is_some() || inner.scrollbar_pointer_near {
                    return ScrollBarPresence::SHOWN;
                }
                let Some(last) = inner.scrollbar_last_activity else {
                    return ScrollBarPresence::HIDDEN;
                };
                let idle = now.saturating_sub(last);
                if idle < SCROLLBAR_IDLE_DELAY {
                    return ScrollBarPresence::SHOWN;
                }
                let timing = StandardTransition::ScrollbarFade.timing();
                let fade = if reduced_motion.is_reduced() {
                    Duration::ZERO
                } else {
                    tokens.duration(timing.duration())
                };
                let fade_elapsed = idle.saturating_sub(SCROLLBAR_IDLE_DELAY);
                if fade.is_zero() || fade_elapsed >= fade {
                    return ScrollBarPresence::HIDDEN;
                }
                let progress = (fade_elapsed.as_secs_f64() / fade.as_secs_f64()).clamp(0.0, 1.0);
                let eased = tokens.easing(timing.easing()).sample(progress);
                let opacity = (1.0 - eased).clamp(0.0, 1.0);
                ScrollBarPresence {
                    visible: opacity > 0.0,
                    opacity,
                    fading: true,
                }
            }
        }
    }

    /// 帧调度查询：`Auto` 滚动条在 `now` 之后下一次需要刷新（隐藏或透明度变化）的时刻。
    ///
    /// 纯查询（不改状态）：`Always`/`Hidden`、拖动中、指针靠近或尚无活动记录时为 `None`（无需为
    /// 滚动条淡出请求帧）；空闲期间返回空闲延迟结束时刻，淡出期间返回淡出结束时刻，已隐藏后返回
    /// `None`（淡出结束当刻仍返回结束时刻一次，供结束帧重绘隐藏态）。减少动态效果或淡出时长为 0 时，
    /// 空闲结束即隐藏。运行时用注入时钟把返回值并入下一帧
    /// 截止时间（只需在显示/淡出期间请求帧，不需要常驻定时器）。
    #[must_use]
    #[allow(dead_code)] // 运行时协议查询：消费方是后续运行时帧调度与 scroll_wiring 单元测试。
    pub(crate) fn scrollbar_next_deadline(
        &self,
        now: Duration,
        tokens: &TransitionTokens,
        reduced_motion: ReducedMotion,
    ) -> Option<Duration> {
        let inner = self.lock();
        if !matches!(inner.scrollbar_visibility, ScrollBarVisibility::Auto) {
            return None;
        }
        if inner.drag.is_some() || inner.scrollbar_pointer_near {
            return None;
        }
        let last = inner.scrollbar_last_activity?;
        let fade_start = last.checked_add(SCROLLBAR_IDLE_DELAY)?;
        if now < fade_start {
            return Some(fade_start);
        }
        let timing = StandardTransition::ScrollbarFade.timing();
        let fade = if reduced_motion.is_reduced() {
            Duration::ZERO
        } else {
            tokens.duration(timing.duration())
        };
        if fade.is_zero() {
            return None;
        }
        let fade_end = fade_start.checked_add(fade)?;
        // 含结束当刻：淡出结束的那一帧仍需重绘一次隐藏态（`presence` 在 now >= fade_end 时已隐藏），
        // 之后（now > fade_end）不再请求帧。
        if now <= fade_end {
            Some(fade_end)
        } else {
            None
        }
    }
}

/// 把点/偏移清洗为有限值：NaN 按 0，无穷保留（由夹取处理）。
fn sanitize_point(point: Point) -> Point {
    Point::new(
        if point.x.is_nan() { 0.0 } else { point.x },
        if point.y.is_nan() { 0.0 } else { point.y },
    )
}

/// 把尺寸清洗为非负有限值：非有限或负值按 0。
fn sanitize_size(size: Size) -> Size {
    let width = if size.width.is_finite() {
        size.width.max(0.0)
    } else {
        0.0
    };
    let height = if size.height.is_finite() {
        size.height.max(0.0)
    } else {
        0.0
    };
    Size::new(width, height)
}

/// 计算最大偏移：`(content − viewport).max(0)`，非活动轴为 0。
fn compute_max(viewport: Size, content: Size, axis: ScrollAxis) -> Point {
    let x = if axis.scrolls_horizontal() {
        (content.width - viewport.width).max(0.0)
    } else {
        0.0
    };
    let y = if axis.scrolls_vertical() {
        (content.height - viewport.height).max(0.0)
    } else {
        0.0
    };
    Point::new(x, y)
}

/// 把偏移夹进 `[0, max]`（先清洗 NaN；无穷由夹取收敛到边界）。
fn clamp_point(point: Point, max: Point) -> Point {
    let point = sanitize_point(point);
    Point::new(
        point.x.clamp(0.0, max.x.max(0.0)),
        point.y.clamp(0.0, max.y.max(0.0)),
    )
}

/// 矩形是否由有限值构成（非有限矩形不参与焦点滚入，避免把偏移推到 NaN 或 0）。
fn rect_is_finite(rect: &Rect) -> bool {
    rect.origin.x.is_finite()
        && rect.origin.y.is_finite()
        && rect.size.width.is_finite()
        && rect.size.height.is_finite()
}

/// 内容/视口/轴变化后的统一收敛：重算最大值、夹取偏移与目标、重新夹取进行中的动画。
fn reconcile_bounds(inner: &mut ScrollInner) {
    inner.max = compute_max(inner.viewport, inner.content, inner.axis);
    inner.offset = clamp_point(inner.offset, inner.max);
    let Some(mut animation) = inner.animation.take() else {
        inner.target = inner.offset;
        return;
    };
    animation.from = clamp_point(animation.from, inner.max);
    animation.to = clamp_point(animation.to, inner.max);
    if animation.to == inner.offset {
        inner.target = inner.offset;
    } else {
        inner.target = animation.to;
        inner.animation = Some(animation);
    }
}

/// 程序化立即落点：清洗并夹取目标、取消动画、设置偏移与目标；返回偏移是否改变。
fn scroll_to_inner(inner: &mut ScrollInner, target: Point) -> bool {
    let clamped = clamp_point(sanitize_point(target), inner.max);
    inner.animation = None;
    let changed = inner.offset != clamped;
    inner.offset = clamped;
    inner.target = clamped;
    changed
}

/// 用户相对滚动（锁定/轴不活动时原样返回未消费量）；返回未消费的剩余量。
fn scroll_by_inner(inner: &mut ScrollInner, delta: Point) -> Point {
    let delta = sanitize_point(delta);
    if inner.locked {
        return delta;
    }
    // 用户输入接管：打断进行中的程序化动画。
    inner.animation = None;
    let mut consumed = Point::new(0.0, 0.0);
    if inner.axis.scrolls_horizontal() {
        let old = inner.offset.x;
        let new = (old + delta.x).clamp(0.0, inner.max.x);
        inner.offset.x = new;
        consumed.x = new - old;
    }
    if inner.axis.scrolls_vertical() {
        let old = inner.offset.y;
        let new = (old + delta.y).clamp(0.0, inner.max.y);
        inner.offset.y = new;
        consumed.y = new - old;
    }
    inner.offset = clamp_point(inner.offset, inner.max);
    inner.target = inner.offset;
    Point::new(delta.x - consumed.x, delta.y - consumed.y)
}

/// 执行一条相对滚动命令（`By`/`Line*`/`Page*`）：返回是否改变与未消费量。
fn relative_command(inner: &mut ScrollInner, delta: Point) -> ScrollCommandOutcome {
    let delta = sanitize_point(delta);
    let leftover = scroll_by_inner(inner, delta);
    ScrollCommandOutcome {
        changed: leftover != delta,
        leftover,
    }
}

/// 嵌套滚动链：从 `states[0]`（最内层）到最外层依次消费 `delta`，返回最终未消费的剩余量。
///
/// 每层按轴独立消费（到边界后的该轴剩余量继续传给外层）；`scroll_locked` 或 `chain_enabled == false`
/// 的容器被跳过（不消费，剩余量原样传给下一层）。横向与纵向分别判断，一个轴滚不动不影响另一个轴。
/// 不反弹：边界处只夹取，剩余量继续向外（或作为返回值交给调用方）。
#[must_use]
pub fn scroll_chain(states: &[ScrollState], delta: Point) -> Point {
    let mut leftover = sanitize_point(delta);
    for state in states {
        if leftover.x == 0.0 && leftover.y == 0.0 {
            break;
        }
        let mut inner = state.lock();
        if !inner.chain_enabled {
            continue;
        }
        leftover = scroll_by_inner(&mut inner, leftover);
    }
    leftover
}

/// 键盘滚动：`states` 是按“最近的滚动祖先 → 更外层”排列的容器列表，只让**第一个**能真正改变
/// 偏移的容器消费该键（不一次滚两个父容器）；已到边界、轴不活动、被锁定或不参与链的容器被跳过。
///
/// 返回消费该键的 `states` 下标；没有容器能消费时返回 `None` 且不改任何状态。`line_step` 是方向键
/// 的行步长（dp）；`PageUp`/`PageDown` 按该容器自己的视口长度翻页；`Home`/`End` 到纵向首/尾。
/// 方向键/Home/End 是否先由焦点控件消费由焦点子系统决定，只有未被消费的键才交给这里。
#[must_use]
pub fn scroll_by_key(states: &[ScrollState], key: ScrollKey, line_step: f64) -> Option<usize> {
    let command = key.command();
    for (index, state) in states.iter().enumerate() {
        let mut inner = state.lock();
        if inner.locked || !inner.chain_enabled {
            continue;
        }
        // 先在副本上试算：只有真正改变偏移的容器才消费该键。
        let mut trial = inner.clone();
        let outcome = apply_command_inner(&mut trial, command, line_step);
        if outcome.changed {
            let _ = apply_command_inner(&mut inner, command, line_step);
            return Some(index);
        }
    }
    None
}

/// 在已加锁的内部状态上执行一条滚动命令（[`scroll_by_key`] 的试算与正式执行共用）。
fn apply_command_inner(
    inner: &mut ScrollInner,
    command: ScrollCommand,
    line_step: f64,
) -> ScrollCommandOutcome {
    let line = if line_step.is_finite() {
        line_step.max(0.0)
    } else {
        0.0
    };
    let page = inner.viewport.height;
    match command {
        ScrollCommand::To(target) => ScrollCommandOutcome {
            changed: scroll_to_inner(inner, target),
            leftover: Point::new(0.0, 0.0),
        },
        ScrollCommand::ToTop | ScrollCommand::Home => {
            let target = Point::new(inner.offset.x, 0.0);
            ScrollCommandOutcome {
                changed: scroll_to_inner(inner, target),
                leftover: Point::new(0.0, 0.0),
            }
        }
        ScrollCommand::ToBottom | ScrollCommand::End => {
            let target = Point::new(inner.offset.x, inner.max.y);
            ScrollCommandOutcome {
                changed: scroll_to_inner(inner, target),
                leftover: Point::new(0.0, 0.0),
            }
        }
        ScrollCommand::By(delta) => relative_command(inner, delta),
        ScrollCommand::LineUp => relative_command(inner, Point::new(0.0, -line)),
        ScrollCommand::LineDown => relative_command(inner, Point::new(0.0, line)),
        ScrollCommand::LineLeft => relative_command(inner, Point::new(-line, 0.0)),
        ScrollCommand::LineRight => relative_command(inner, Point::new(line, 0.0)),
        ScrollCommand::PageUp => relative_command(inner, Point::new(0.0, -page)),
        ScrollCommand::PageDown => relative_command(inner, Point::new(0.0, page)),
    }
}

/// 虚拟列表的滚动锚点：当前第一个可见项的稳定 key 与它顶部相对视口顶边的偏移（dp，可为负）。
///
/// 可见区域上方发生插入、删除、高度变化或测量失效时，虚拟列表把偏移调整到
/// `item_top(anchor_index) − anchor.viewport_offset`，保持锚点项的屏幕位置不变。
#[derive(Clone, Debug, PartialEq)]
pub struct VirtualAnchor<K> {
    /// 锚点项的稳定 key。
    pub key: K,
    /// 锚点项顶部相对视口顶边的偏移（dp；负值表示项顶部在视口上方、部分可见）。
    pub viewport_offset: f64,
}

/// 被实现（realize）的逻辑项集合：可见项 ± overscan 的连续区间，加上区间外的固定项索引。
///
/// 固定项是活动项与显式 pin 的焦点/IME 组字/浮层锚点项，即使滚出视口也保持实现（不被回收）；
/// `fixed` 升序、去重且不在 `range` 内。其余逻辑项被回收：接线层释放它们的元素/回调/短暂状态，
/// 本模型只保留逻辑 key、实测高度与按 key 的选中/活动/展开/固定状态。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RealizedItems {
    // 可见 + overscan 的连续区间；空区间为 0..0。
    range: Range<usize>,
    // 区间外的固定项索引（升序、去重）。
    fixed: Vec<usize>,
}

impl RealizedItems {
    /// 连续实现区间（可见项 ± overscan）；没有可见项或列表为空时为空区间。
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// 区间外的固定项索引（升序、去重）。
    #[must_use]
    pub fn fixed(&self) -> &[usize] {
        &self.fixed
    }

    /// 某逻辑索引是否被实现。
    #[must_use]
    pub fn contains(&self, index: usize) -> bool {
        self.range.contains(&index) || self.fixed.binary_search(&index).is_ok()
    }

    /// 被实现项的数量（区间长度 + 固定项数）。
    #[must_use]
    pub fn count(&self) -> usize {
        self.range.len() + self.fixed.len()
    }

    /// 是否没有任何被实现项。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.range.is_empty() && self.fixed.is_empty()
    }

    /// 按“先连续区间升序、再固定项升序”遍历被实现索引（无分配；消费顺序无关紧要时用它）。
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.range.clone().chain(self.fixed.iter().copied())
    }

    /// 被实现索引的升序去重列表（方便直接交给接线层按序构建项）。
    #[must_use]
    pub fn indices(&self) -> Vec<usize> {
        let mut indices: Vec<usize> = self.iter().collect();
        indices.sort_unstable();
        indices
    }
}

/// 虚拟列表给语义层的集合快照：逻辑总项数、活动项/选中项的 0 起索引与当前实现集合。
///
/// 未实现的项不计入 `realized`，但始终计入 `total`（语义层不因虚拟化丢失计数）；
/// 选中与活动按稳定 key 记录，跨滚动、回收与重排保留。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualListSemantics {
    /// 逻辑总项数。
    pub total: usize,
    /// 活动项（roving 焦点落点）的 0 起索引；没有活动项时 `None`。
    pub active_index: Option<usize>,
    /// 选中项（父层受控 `selected_key`）的 0 起索引；未选中或 key 不在当前数据中时 `None`。
    pub selected_index: Option<usize>,
    /// 当前被实现的逻辑项集合。
    pub realized: RealizedItems,
}

impl VirtualListSemantics {
    /// 列表容器语义的集合信息（总数、无索引）：交给 `semantics::Collection::container` 的消费方。
    #[must_use]
    pub fn container(&self) -> Collection {
        Collection::container(self.total)
    }

    /// 第 `index` 个逻辑项的集合信息（总数 + 0 起索引）；越界返回 `None`。
    #[must_use]
    pub fn item(&self, index: usize) -> Option<Collection> {
        (index < self.total).then_some(Collection::item(self.total, index))
    }

    /// 活动项的集合信息；没有活动项时 `None`。
    #[must_use]
    pub fn active(&self) -> Option<Collection> {
        self.active_index
            .map(|index| Collection::item(self.total, index))
    }

    /// 选中项的集合信息；未选中时 `None`。
    #[must_use]
    pub fn selected(&self) -> Option<Collection> {
        self.selected_index
            .map(|index| Collection::item(self.total, index))
    }
}

/// 按当前高度（已测或估计）的前缀和树（Fenwick）：总高度 O(1)、点更新与前缀定位 O(log n)，
/// 让虚拟列表的每帧工作量只与“可见 + overscan”成正比，不做 O(n) 全量高度求和。
#[derive(Clone, Debug, Default)]
struct HeightIndex {
    // 1 起下标的树；tree[0] 不用。
    tree: Vec<f64>,
    // 元素个数。
    len: usize,
    // 所有元素高度之和。
    total: f64,
}

impl HeightIndex {
    /// 用一组高度线性建树。
    fn build(heights: &[f64]) -> Self {
        let len = heights.len();
        let mut tree = Vec::with_capacity(len + 1);
        tree.push(0.0);
        tree.extend_from_slice(heights);
        for i in 1..=len {
            let j = i + i.isolate_lowest_one();
            if j <= len {
                let value = tree[i];
                tree[j] += value;
            }
        }
        let total: f64 = heights.iter().sum();
        Self { tree, len, total }
    }

    /// 第 `index` 项高度变化 `delta`（已测回填或失效时调用）。
    fn add(&mut self, index: usize, delta: f64) {
        if index >= self.len {
            return;
        }
        let mut i = index + 1;
        while i <= self.len {
            self.tree[i] += delta;
            i += i.isolate_lowest_one();
        }
        self.total += delta;
    }

    /// 前 `end` 项的高度之和（`prefix(0) = 0`）。
    fn prefix(&self, end: usize) -> f64 {
        let mut i = end.min(self.len);
        let mut sum = 0.0;
        while i > 0 {
            sum += self.tree[i];
            i -= i.isolate_lowest_one();
        }
        sum
    }

    /// 总高度。
    fn total(&self) -> f64 {
        self.total
    }

    /// 满足 `prefix(k) <= value` 的最大 k（0..=len）：即结束位置不超过 `value` 的项数。
    fn count_le(&self, value: f64) -> usize {
        self.count_bound(value, true)
    }

    /// 起始位置小于 `value` 的项数（`prefix(i) < value` 的 i ∈ 0..len 的数量）：可视区间用
    /// `count_start_lt(bottom)` 作为“最后可见索引 + 1”；`value <= 0` 时为 0。
    fn count_start_lt(&self, value: f64) -> usize {
        if self.len == 0 || value <= 0.0 {
            return 0;
        }
        (self.count_bound(value, false) + 1).min(self.len)
    }

    /// 二分提升求最大 k：`inclusive` 时条件为 `prefix(k) <= value`，否则 `< value`。
    fn count_bound(&self, value: f64, inclusive: bool) -> usize {
        if self.len == 0 {
            return 0;
        }
        let mut index = 0usize;
        let mut sum = 0.0;
        let mut step = 1usize << (usize::BITS - 1 - self.len.leading_zeros());
        while step > 0 {
            let next = index + step;
            if next <= self.len {
                let candidate = sum + self.tree[next];
                let ok = if inclusive {
                    candidate <= value
                } else {
                    candidate < value
                };
                if ok {
                    index = next;
                    sum = candidate;
                }
            }
            step >>= 1;
        }
        index
    }
}

/// 待修正的按 key/index 滚动请求：目标项尚未实测，等它的实测高度回填后按真实高度修正一次。
#[derive(Clone, Debug)]
struct PendingRequest<K> {
    // 目标项的稳定 key（数据更新后按 key 继续指向同一项）。
    key: K,
    // 目标项的逻辑索引（惰性模式不查 key → 索引，修正时直接按索引复用；eager 模式由 key 决定）。
    index: usize,
    // 对齐方式。
    align: ScrollAlign,
    // 请求发起时的纵向偏移（Nearest 修正时作为“是否已可见”的基准，避免反复抖动）。
    origin_y: f64,
}

/// 惰性 key 源（运行时接线用）：逻辑项 `count` 与 `key_at` 闭包；只有实现项/锚点/语义解析需要时
/// 才调用 `key_at`，不预先物化全部 key。`active_index`/`selected_index` 让运行时按索引移动活动项、
/// 记录集合语义，不因没有 key 列表而退化为全量扫描。
struct LazyVirtual<K> {
    // 逻辑项总数。
    count: usize,
    // 第 index 项稳定 key 的按需来源句柄（闭包按线程登记在 `LAZY_KEY_SOURCES`；这里只存数字句柄，
    // 让 `VirtualListState<K>` 不因 `Rc<dyn Fn>` 变成 `!Send`——`ViewSession` 等要求状态 `Send`）。
    key_source: usize,
    // 活动项的逻辑索引（roving 焦点落点；固定实现项）。
    active_index: Option<usize>,
    // 选中项的逻辑索引（父层 selected_key 解析一次后缓存）。
    selected_index: Option<usize>,
    // 逻辑 key 类型占位（K 已由 `VirtualInner<K>` 的其它字段约束；这里只保持类型参数）。
    _marker: std::marker::PhantomData<K>,
}

impl<K> Drop for LazyVirtual<K> {
    fn drop(&mut self) {
        unregister_lazy_keys(self.key_source);
    }
}

impl<K: Clone + 'static> LazyVirtual<K> {
    // 第 index 项的稳定 key：按需调用登记线程上的 key 闭包一次。
    fn key_at(&self, index: usize) -> K {
        lazy_key(self.key_source, index)
    }
}

// 线程局部惰性 key 源登记表：`VirtualListState` 在互斥锁内只保存数字句柄（不保存闭包本身），因此保持
// `Send`；闭包本体登记在配置它的线程上（页面视图/运行时都在 UI 线程访问同一个列表）。句柄按单调递增分配，
// `LazyVirtual::drop` 注销（若在别的线程 drop，登记线程的表项会保留到进程结束，属跨线程 drop 的已知小泄漏）。
thread_local! {
    static LAZY_KEY_SOURCES: RefCell<HashMap<usize, Rc<dyn Any>>> = RefCell::new(HashMap::new());
    static NEXT_LAZY_KEY_SOURCE: Cell<usize> = const { Cell::new(1) };
}

// 登记一份惰性 key 闭包并返回句柄。
fn register_lazy_keys<K: Clone + 'static>(key_at: Rc<dyn Fn(usize) -> K>) -> usize {
    let handle = NEXT_LAZY_KEY_SOURCE.with(|next| {
        let handle = next.get();
        next.set(handle + 1);
        handle
    });
    let erased: Rc<dyn Any> = Rc::new(key_at);
    LAZY_KEY_SOURCES.with(|sources| {
        sources.borrow_mut().insert(handle, erased);
    });
    handle
}

// 注销句柄（已注销/其它线程登记时无操作）。
fn unregister_lazy_keys(handle: usize) {
    let _ = LAZY_KEY_SOURCES.try_with(|sources| {
        sources.borrow_mut().remove(&handle);
    });
}

// 按句柄在登记线程上取一次稳定 key；句柄缺失或类型不匹配是运行时接线错误（可读 panic）。
fn lazy_key<K: Clone + 'static>(handle: usize, index: usize) -> K {
    let source: Rc<dyn Fn(usize) -> K> = LAZY_KEY_SOURCES.with(|sources| {
        let borrow = sources.borrow();
        let Some(any) = borrow.get(&handle) else {
            panic!("惰性虚拟列表 key 源缺失：VirtualListState 只能在配置它的线程上使用");
        };
        any.downcast_ref::<Rc<dyn Fn(usize) -> K>>()
            .unwrap_or_else(|| panic!("惰性虚拟列表 key 源类型不匹配"))
            .clone()
    });
    source(index)
}

/// 虚拟列表的内部纯值：所有字段由 [`VirtualListState`] 的互斥锁保护；`scroll` 是与
/// [`VirtualListState::scroll_state`] 返回同一份的共享滚动句柄。
struct VirtualInner<K> {
    // 同一份共享滚动句柄（克隆自父层句柄的内部实例，不另建）。
    scroll: ScrollState,
    // 惰性 key 源：`Some` 时 `keys` 为空、逻辑项由 `lazy.count` 与 `lazy.key_source` 描述（运行时不物化全量 key）。
    lazy: Option<LazyVirtual<K>>,
    // 按顺序的逻辑稳定 key（eager 模式；`set_keys`/`set_keys_unchecked` 填充）。
    keys: Vec<K>,
    // 与 keys 对齐的实测高度（None = 未测；Fixed 模式全为 None）。
    measured: Vec<Option<f64>>,
    // 当前使用高度（已测或估计）的前缀和树。
    heights: HeightIndex,
    // 高度配置（契约类型，读取用）。
    height: VirtualItemHeight,
    // 已解析的配置高度（dp）：Fixed 模式的统一高度或 Estimated 模式的未测估计。
    height_dp: f64,
    // 是否 Fixed 模式（不测量、不修正）。
    fixed_height: bool,
    // 视口外额外实现的项数（默认 4，与组件契约一致）。
    overscan: usize,
    // 缓存的视口尺寸（与 ScrollState 的视口同步）。
    viewport: Size,
    // 上次虚拟状态观察到的共享偏移（检测用户/页面对共享 ScrollState 的外部写入）。
    last_observed_offset: Point,
    // 是否观察到外部程序化动画正在运行（结束后按最终位置重取锚点）。
    was_externally_animating: bool,
    // 滚动锚点：第一个可见项（key + 视口内 top 偏移）；空列表/视口为 0/待修正期间为 None。
    anchor: Option<VirtualAnchor<K>>,
    // 锚点项的逻辑索引（与 anchor 同步维护；惰性模式按锚点调整时直接用，不做全表 key 扫描）。
    anchor_index: Option<usize>,
    // 是否启用锚定（默认 true；false 时内容/高度变化只夹取偏移，不按锚点补偿，也不贴底）。
    anchoring_enabled: bool,
    // 活动项（roving 焦点落点）：按稳定 key 记录，同时是被实现集合的固定项。
    active: Option<K>,
    // 父层受控的选中 key：按原样保留（数据中没有该 key 时语义 selected_index 为 None）。
    selected: Option<K>,
    // 展开的项 key（按 key 保留；数据中不存在的 key 在同步时移除）。
    expanded: Vec<K>,
    // 显式固定项（焦点 / IME 组字 / 浮层锚点）；数据中不存在的 key 在同步时移除。
    pinned: Vec<(K, FixedItemKind)>,
    // 待修正的按 key 请求（目标项尚未实测）。
    pending: Option<PendingRequest<K>>,
    // 最近一次滚动请求的状态。
    request_status: ScrollRequestStatus,
}

/// 在 key 列表里线性查找（`K` 只有 `Eq`；不在每帧热路径上调用）。
fn index_of_key<K: Eq>(keys: &[K], key: &K) -> Option<usize> {
    keys.iter().position(|candidate| candidate == key)
}

impl<K: Clone + Eq + 'static> VirtualInner<K> {
    // 逻辑项总数（eager = keys.len；lazy = lazy.count）。
    fn item_count(&self) -> usize {
        self.lazy
            .as_ref()
            .map_or(self.keys.len(), |lazy| lazy.count)
    }

    // 第 index 项的稳定 key（eager 读 keys；lazy 按需调用一次 `key_at`）。
    fn key_of(&self, index: usize) -> Option<K> {
        match &self.lazy {
            Some(lazy) => (index < lazy.count).then(|| lazy.key_at(index)),
            None => self.keys.get(index).cloned(),
        }
    }

    // 稳定 key → 逻辑索引（eager 线性扫 keys；lazy 逐项调用 `key_at` 的按需解析，只在按 key 操作时发生）。
    fn index_of(&self, key: &K) -> Option<usize> {
        match &self.lazy {
            Some(lazy) => (0..lazy.count).find(|index| lazy.key_at(*index) == *key),
            None => index_of_key(&self.keys, key),
        }
    }

    // 活动项的逻辑索引（lazy 读缓存索引；eager 由 key 查索引）。
    fn active_index_inner(&self) -> Option<usize> {
        match &self.lazy {
            Some(lazy) => lazy.active_index,
            None => self
                .active
                .as_ref()
                .and_then(|key| index_of_key(&self.keys, key)),
        }
    }

    // 选中项的逻辑索引（lazy 读缓存索引；eager 由 key 查索引）。
    fn selected_index_inner(&self) -> Option<usize> {
        match &self.lazy {
            Some(lazy) => lazy.selected_index,
            None => self
                .selected
                .as_ref()
                .and_then(|key| index_of_key(&self.keys, key)),
        }
    }

    // 某索引当前使用的高度（已测优先，否则配置高度）。
    fn height_at(&self, index: usize) -> f64 {
        self.measured
            .get(index)
            .and_then(|slot| *slot)
            .unwrap_or(self.height_dp)
    }

    // 当前总高度（Fenwick 根和，O(1)）。
    fn total_height(&self) -> f64 {
        self.heights.total()
    }

    // 把滚动边界刷新到当前视口/总高度（内容高度变化后调用；会夹取偏移）。
    fn refresh_scroll_metrics(&mut self) {
        self.scroll.set_metrics(
            self.viewport,
            Size::new(self.viewport.width, self.total_height()),
        );
    }

    // 记录当前共享偏移为“已观察”，避免把自身写入当成外部滚动。
    fn sync_last_observed(&mut self) {
        self.last_observed_offset = self.scroll.offset();
    }

    // 当前是否在底部容差内（且内容本来就可滚动）。
    fn at_bottom(&self) -> bool {
        let max = self.scroll.max_offset();
        max.y > 0.0 && max.y - self.scroll.offset().y <= STICK_TO_BOTTOM_TOLERANCE
    }

    // 当前是否允许锚定/贴底补偿：启用、没有拖动滚动条、没有外部程序化动画。
    fn anchoring_allowed(&self) -> bool {
        self.anchoring_enabled
            && !self.scroll.is_dragging_scrollbar()
            && !self.scroll.is_animating()
    }

    // 可见逻辑区间（不含 overscan 与固定项）：与视口相交的逻辑项 [first, last)。
    fn visible_range_raw(&self) -> Range<usize> {
        let count = self.item_count();
        if count == 0 || self.viewport.height <= 0.0 {
            return 0..0;
        }
        let top = self.scroll.offset().y;
        let bottom = top + self.viewport.height;
        let first = self.heights.count_le(top);
        let last = self.heights.count_start_lt(bottom);
        if last > first && first < count {
            first..last.min(count)
        } else {
            0..0
        }
    }

    // 按当前偏移重取锚点（同时缓存锚点索引）：第一个可见项 + 它顶部相对视口顶边的偏移；无可见项时清空。
    // 只用一次 `key_of`（O(1) 数值定位 + 一次按需 key），不做 key → 索引全表扫描。
    fn refresh_anchor(&mut self) {
        let visible = self.visible_range_raw();
        if visible.is_empty() {
            self.anchor = None;

            self.anchor_index = None;
            self.anchor_index = None;
            return;
        }
        let index = visible.start;
        self.anchor = self.key_of(index).map(|key| VirtualAnchor {
            key,
            viewport_offset: self.heights.prefix(index) - self.scroll.offset().y,
        });
        self.anchor_index = self.anchor.as_ref().map(|_| index);
    }

    // 被实现集合：可见 ± overscan 的区间 + 区间外的活动项/显式固定项（升序去重）。
    fn realized_items(&self) -> RealizedItems {
        let count = self.item_count();
        let visible = self.visible_range_raw();
        let range = if visible.is_empty() || count == 0 {
            0..0
        } else {
            let start = visible.start.saturating_sub(self.overscan);
            let end = (visible.end + self.overscan).min(count);
            start..end
        };
        let mut fixed: Vec<usize> = Vec::new();
        if let Some(index) = self.active_index_inner()
            && index < count
            && !range.contains(&index)
        {
            fixed.push(index);
        }
        for (key, _) in &self.pinned {
            if let Some(index) = self.index_of(key)
                && !range.contains(&index)
                && !fixed.contains(&index)
            {
                fixed.push(index);
            }
        }
        fixed.sort_unstable();
        fixed.dedup();
        RealizedItems { range, fixed }
    }

    // 观察共享 ScrollState 的外部变化（用户滚动、页面程序化滚动/动画）：
    // 外部程序化动画进行中压过锚定与待修正请求；外部偏移变化时取消待修正请求并按新位置重取锚点。
    fn observe_external(&mut self) {
        let observed = self.scroll.offset();
        if self.scroll.is_animating() {
            if self.pending.take().is_some()
                && self.request_status == ScrollRequestStatus::PendingCorrection
            {
                self.request_status = ScrollRequestStatus::Cancelled;
            }
            self.anchor = None;

            self.anchor_index = None;
            self.last_observed_offset = observed;
            self.was_externally_animating = true;
            return;
        }
        if self.was_externally_animating {
            self.was_externally_animating = false;
            self.refresh_anchor();
        }
        if observed != self.last_observed_offset {
            if self.pending.take().is_some()
                && self.request_status == ScrollRequestStatus::PendingCorrection
            {
                self.request_status = ScrollRequestStatus::Cancelled;
            }
            self.last_observed_offset = observed;
            self.refresh_anchor();
        }
    }

    // 内容/高度变化后的统一调整：先刷新边界；待修正请求压过锚定；否则贴底优先、再按锚点保持
    // 阅读位置；锚点被删时改选旧位置最近的存活项。`stick_ok` 为 false 时不贴底（样式/失效类变化）。
    #[allow(clippy::too_many_lines)]
    fn adjust_after_change(
        &mut self,
        stick_ok: bool,
        at_bottom_before: bool,
        old_anchor: Option<&VirtualAnchor<K>>,
        old_anchor_index: Option<usize>,
    ) {
        self.refresh_scroll_metrics();
        if self.pending.is_some() {
            self.sync_last_observed();
            return;
        }
        if !self.anchoring_allowed() {
            self.refresh_anchor();
            self.sync_last_observed();
            return;
        }
        let count = self.item_count();
        let max = self.scroll.max_offset();
        if count == 0 || self.viewport.height <= 0.0 {
            self.refresh_anchor();
            self.sync_last_observed();
            return;
        }
        if stick_ok && at_bottom_before && max.y > 0.0 {
            let x = self.scroll.offset().x;
            self.scroll.scroll_to(Point::new(x, max.y));
            self.refresh_anchor();
            self.sync_last_observed();
            return;
        }
        let Some(old_anchor) = old_anchor else {
            self.refresh_anchor();
            self.sync_last_observed();
            return;
        };
        // 按 key 重新定位锚点（eager 模式扫描新键序列）：上方插入/删除后锚点项保持在同一项（新索引变化），
        // 它的屏幕位置不变；锚点项被删除时退回旧索引处最近的存活项。惰性模式不按 key 扫描，沿用缓存/变化前
        // 的索引（key 源惰性，不保证 O(1) 反查）。
        let relocated = if self.lazy.is_none() {
            index_of_key(&self.keys, &old_anchor.key)
        } else {
            self.anchor_index.or(old_anchor_index)
        };
        let target_index = Some(
            relocated
                .or(old_anchor_index)
                .map_or(0, |index| index.min(count - 1)),
        );
        let Some(index) = target_index else {
            self.refresh_anchor();
            self.sync_last_observed();
            return;
        };
        let top = self.heights.prefix(index);
        let desired = (top - old_anchor.viewport_offset).clamp(0.0, max.y);
        let x = self.scroll.offset().x;
        self.scroll.scroll_to(Point::new(x, desired));
        let actual = self.scroll.offset().y;
        let Some(key) = self.key_of(index) else {
            self.refresh_anchor();
            self.sync_last_observed();
            return;
        };
        self.anchor = Some(VirtualAnchor {
            key,
            viewport_offset: top - actual,
        });
        self.anchor_index = Some(index);
        self.sync_last_observed();
    }

    // 按对齐方式计算目标项应处的纵向偏移（基于当前高度：已测或估计）。
    fn target_y_for(&self, index: usize, align: ScrollAlign, origin_y: f64) -> f64 {
        let top = self.heights.prefix(index);
        let height = self.height_at(index);
        let viewport = self.viewport.height;
        match align {
            ScrollAlign::Start => top,
            ScrollAlign::Center => top + height / 2.0 - viewport / 2.0,
            ScrollAlign::End => top + height - viewport,
            ScrollAlign::Nearest => {
                if top >= origin_y && top + height <= origin_y + viewport {
                    origin_y
                } else if top < origin_y {
                    top
                } else {
                    top + height - viewport
                }
            }
        }
    }

    // 发起按 index 的定位：先按当前高度落点；目标未实测（Estimated 模式）时记待修正，待其
    // 实测后修正一次；已实测或 Fixed 模式直接完成。越界取消。
    fn start_scroll_to_index(&mut self, index: usize, align: ScrollAlign) {
        let count = self.item_count();
        if index >= count {
            self.pending = None;
            self.request_status = ScrollRequestStatus::CancelledOutOfRange;
            return;
        }
        self.refresh_scroll_metrics();
        let origin_y = self.scroll.offset().y;
        let key = self.key_of(index).expect("索引在界内");
        let target_y = self.target_y_for(index, align, origin_y);
        let max = self.scroll.max_offset();
        let target_y = target_y.clamp(0.0, max.y);
        let x = self.scroll.offset().x;
        self.scroll.scroll_to(Point::new(x, target_y));
        self.sync_last_observed();
        if !self.fixed_height && self.measured[index].is_none() {
            self.pending = Some(PendingRequest {
                key,
                index,
                align,
                origin_y,
            });
            self.request_status = ScrollRequestStatus::PendingCorrection;
            self.anchor = None;

            self.anchor_index = None;
        } else {
            self.pending = None;
            self.request_status = ScrollRequestStatus::Completed;
            self.refresh_anchor();
        }
    }

    // 按真实高度修正待修正的按 key 请求（修正一次）：目标 key 已不存在则取消；目标仍未实测
    // （例如高度被再次失效）则保持待修正，等下一次实测。
    fn correct_pending(&mut self) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        let index = match &self.lazy {
            Some(lazy) => (pending.index < lazy.count).then_some(pending.index),
            None => index_of_key(&self.keys, &pending.key),
        };
        let Some(index) = index else {
            self.request_status = ScrollRequestStatus::CancelledMissingKey;
            self.refresh_anchor();
            self.sync_last_observed();
            return;
        };
        self.refresh_scroll_metrics();
        let target_y = self.target_y_for(index, pending.align, pending.origin_y);
        let max = self.scroll.max_offset();
        let x = self.scroll.offset().x;
        self.scroll
            .scroll_to(Point::new(x, target_y.clamp(0.0, max.y)));
        self.sync_last_observed();
        if !self.fixed_height && self.measured[index].is_none() {
            self.pending = Some(pending);
            self.request_status = ScrollRequestStatus::PendingCorrection;
            self.anchor = None;

            self.anchor_index = None;
        } else {
            self.request_status = ScrollRequestStatus::Completed;
            self.refresh_anchor();
        }
    }

    // 运行时惰性模式：配置逻辑项数、按需 key 来源与高度配置；不物化全量 key、不逐项调用 key_at。
    // 相同 count 下只替换 key 来源/必要时更新高度；计数变化重建估计高度表（O(n) 数值数组，不调用 key_at），
    // 按 key 重新解析活动/选中索引（一次按需解析）。
    #[allow(clippy::too_many_lines)]
    fn configure_lazy_inner(
        &mut self,
        count: usize,
        key_at: Rc<dyn Fn(usize) -> K>,
        height: VirtualItemHeight,
        theme: &Theme,
    ) {
        let (VirtualItemHeight::Fixed(token) | VirtualItemHeight::Estimated(token)) = height;
        let dp = theme.snapshot().get(token).dp();
        let dp = if dp.is_finite() { dp.max(0.0) } else { 0.0 };
        self.observe_external();
        let key_source = register_lazy_keys(key_at);
        if self.lazy.as_ref().is_some_and(|lazy| lazy.count == count) {
            if let Some(lazy) = &mut self.lazy {
                let old = std::mem::replace(&mut lazy.key_source, key_source);
                unregister_lazy_keys(old);
            }
            if self.height != height {
                self.set_height(height, dp);
            }
            return;
        }
        let old_active = self.active.clone();
        let old_selected = self.selected.clone();
        // 旧惰性源随旧的 `LazyVirtual` drop 注销，再装入新源。
        self.lazy = None;
        self.lazy = Some(LazyVirtual {
            count,
            key_source,
            active_index: None,
            selected_index: None,
            _marker: std::marker::PhantomData,
        });
        self.keys.clear();
        self.measured = vec![None; count];
        self.height = height;
        self.height_dp = dp;
        self.fixed_height = matches!(height, VirtualItemHeight::Fixed(_));
        let heights: Vec<f64> = vec![dp; count];
        self.heights = HeightIndex::build(&heights);
        let active_index = old_active.as_ref().and_then(|key| self.index_of(key));
        let selected_index = old_selected.as_ref().and_then(|key| self.index_of(key));
        if let Some(lazy) = &mut self.lazy {
            lazy.active_index = active_index;
            lazy.selected_index = selected_index;
        }
        self.active = if active_index.is_some() {
            old_active
        } else {
            None
        };
        self.selected = old_selected;
        self.refresh_scroll_metrics();
        if self.pending.is_some() {
            self.correct_pending();
        } else {
            self.refresh_anchor();
            self.sync_last_observed();
        }
    }

    // 同步逻辑 key 列表：校验重复、按 key 保留实测高度与按 key 的选中/活动/展开/固定状态、
    // 按锚定/贴底规则调整偏移。
    #[allow(clippy::too_many_lines)]
    fn set_keys_inner(
        &mut self,
        new_keys: Vec<K>,
        validate_duplicates: bool,
    ) -> Result<(), ScrollError> {
        self.observe_external();
        // 显式 set_keys 切回 eager 模式：清掉惰性 key 源（惰性索引缓存的活动/选中项在 eager 下按 key 重新解析）。
        if let Some(lazy) = self.lazy.take() {
            self.active = lazy
                .active_index
                .and_then(|index| (index < new_keys.len()).then(|| new_keys[index].clone()));
            self.selected = lazy
                .selected_index
                .and_then(|index| (index < new_keys.len()).then(|| new_keys[index].clone()));
        }
        if new_keys.len() == self.keys.len()
            && new_keys.iter().zip(&self.keys).all(|(new, old)| new == old)
        {
            return Ok(());
        }
        if validate_duplicates {
            for (second, key) in new_keys.iter().enumerate() {
                if let Some(first) = new_keys[..second].iter().position(|old| old == key) {
                    return Err(ScrollError::DuplicateKey { first, second });
                }
            }
        }
        let at_bottom_before = self.at_bottom();
        let old_anchor = self.anchor.clone();
        let old_anchor_index = old_anchor
            .as_ref()
            .and_then(|anchor| index_of_key(&self.keys, &anchor.key));
        let old_count = self.keys.len();
        let new_count = new_keys.len();
        let old_keys = std::mem::replace(&mut self.keys, new_keys);
        let mut new_measured: Vec<Option<f64>> = vec![None; new_count];
        // 公共前缀/后缀：保持顺序或单段插入/删除/替换时 O(n) 保留实测高度。
        let mut prefix = 0usize;
        while prefix < old_count && prefix < new_count && old_keys[prefix] == self.keys[prefix] {
            prefix += 1;
        }
        let mut suffix = 0usize;
        while suffix < old_count - prefix
            && suffix < new_count - prefix
            && old_keys[old_count - 1 - suffix] == self.keys[new_count - 1 - suffix]
        {
            suffix += 1;
        }
        if prefix + suffix >= old_count.min(new_count) {
            new_measured[..prefix].copy_from_slice(&self.measured[..prefix]);
            let old_suffix_start = old_count - suffix;
            let new_suffix_start = new_count - suffix;
            new_measured[new_suffix_start..new_suffix_start + suffix]
                .copy_from_slice(&self.measured[old_suffix_start..old_suffix_start + suffix]);
        } else {
            // 任意重排：按 key 匹配旧实测高度（K 只有 Eq；这是数据变化操作，不在每帧热路径）。
            for (index, key) in self.keys.iter().enumerate() {
                if let Some(old_index) = old_keys.iter().position(|old| old == key) {
                    new_measured[index] = self.measured[old_index];
                }
            }
        }
        self.measured = new_measured;
        // 按 key 保留临时状态；已删除的 key 被清除。
        if let Some(active) = self.active.take() {
            self.active = index_of_key(&self.keys, &active).map(|_| active);
        }
        self.expanded
            .retain(|key| index_of_key(&self.keys, key).is_some());
        self.pinned
            .retain(|(key, _)| index_of_key(&self.keys, key).is_some());
        // 待修正请求：目标 key 被删除时明确取消；仍存在则继续指向同一项。
        if let Some(pending) = &mut self.pending {
            if let Some(index) = index_of_key(&self.keys, &pending.key) {
                pending.index = index;
            } else {
                self.pending = None;
                self.request_status = ScrollRequestStatus::CancelledMissingKey;
            }
        }
        let heights: Vec<f64> = (0..new_count).map(|index| self.height_at(index)).collect();
        self.heights = HeightIndex::build(&heights);
        self.adjust_after_change(
            true,
            at_bottom_before,
            old_anchor.as_ref(),
            old_anchor_index,
        );
        Ok(())
    }

    // 回填某索引的实测高度并触发待修正请求的修正或锚定/贴底调整；Fixed 模式忽略回填。
    fn report_height_at(&mut self, index: usize, height: f64) -> Result<(), ScrollError> {
        let count = self.item_count();
        if index >= count {
            return Err(ScrollError::IndexOutOfRange { index, count });
        }
        if self.fixed_height {
            return Ok(());
        }
        let height = if height.is_finite() {
            height.max(0.0)
        } else {
            0.0
        };
        if self.measured[index] == Some(height) {
            return Ok(());
        }
        let at_bottom_before = self.at_bottom();
        let old_anchor = self.anchor.clone();
        let old_anchor_index = self.anchor_index;
        let old_height = self.height_at(index);
        self.measured[index] = Some(height);
        self.heights.add(index, height - old_height);
        let pending_matches = match &self.pending {
            Some(pending) => match &self.lazy {
                Some(_) => pending.index == index,
                None => self.key_of(index).as_ref() == Some(&pending.key),
            },
            None => false,
        };
        if self.pending.is_some() {
            if pending_matches {
                self.correct_pending();
            } else {
                // 待修正请求压过锚定：只刷新边界并保持当前位置；目标实测后再修正。
                self.refresh_scroll_metrics();
                self.sync_last_observed();
            }
        } else {
            self.adjust_after_change(
                true,
                at_bottom_before,
                old_anchor.as_ref(),
                old_anchor_index,
            );
        }
        Ok(())
    }

    // 配置高度（token 已由调用方解析为 dp）：Fixed 清空实测；Estimated 保留既有实测。
    // 失效/配置变化按锚点保持阅读位置（不贴底）。
    #[allow(clippy::too_many_lines)]
    fn set_height(&mut self, height: VirtualItemHeight, dp: f64) {
        self.observe_external();
        let fixed = matches!(height, VirtualItemHeight::Fixed(_));
        let dp = if dp.is_finite() { dp.max(0.0) } else { 0.0 };
        let old_anchor = self.anchor.clone();
        let old_anchor_index = self.anchor_index;
        self.height = height;
        self.height_dp = dp;
        self.fixed_height = fixed;
        if fixed {
            self.measured.fill(None);
        }
        let heights: Vec<f64> = (0..self.item_count())
            .map(|index| self.height_at(index))
            .collect();
        self.heights = HeightIndex::build(&heights);
        if self.pending.is_some() {
            self.correct_pending();
        } else {
            self.adjust_after_change(false, false, old_anchor.as_ref(), old_anchor_index);
        }
    }

    // 让所有已测高度失效（宽度/字体/样式/缩放变化）：回到估计高度，按锚点保持阅读位置与焦点。
    fn invalidate_heights(&mut self) {
        self.observe_external();
        if self.fixed_height || self.measured.iter().all(Option::is_none) {
            self.refresh_anchor();
            return;
        }
        let old_anchor = self.anchor.clone();
        let old_anchor_index = self.anchor_index;
        self.measured.fill(None);
        let heights: Vec<f64> = vec![self.height_dp; self.item_count()];
        self.heights = HeightIndex::build(&heights);
        if self.pending.is_some() {
            self.correct_pending();
        } else {
            self.adjust_after_change(false, false, old_anchor.as_ref(), old_anchor_index);
        }
    }

    // 更新视口尺寸：刷新边界、夹取偏移；待修正请求按新视口重新落点；否则按新位置重取锚点。
    fn set_viewport_inner(&mut self, viewport: Size) {
        self.observe_external();
        self.viewport = sanitize_size(viewport);
        self.refresh_scroll_metrics();
        if self.pending.is_some() {
            self.correct_pending();
        } else {
            self.refresh_anchor();
            self.sync_last_observed();
        }
    }
}

/// 虚拟列表的公开句柄（父层持有；`Clone` 克隆共享同一份内部状态与同一份 [`ScrollState`]）。
///
/// 接线方式：逻辑数据（稳定 key 序列）用 [`set_keys`](Self::set_keys) 同步、高度配置用
/// [`set_item_height`](Self::set_item_height)（token 经主题解析）、视口用
/// [`set_viewport`](Self::set_viewport)；布局后按 [`realized`](Self::realized) 只构建被实现项，
/// 真实测量回填用 [`report_item_height`](Self::report_item_height)；宽度/字体/样式/缩放变化后调用
/// [`invalidate_measured_heights`](Self::invalidate_measured_heights)。用户滚动、滚动条与
/// [`scroll_state`](Self::scroll_state) 返回的共享 [`ScrollState`] 是同一份偏移；按 key/index 定位
/// （[`scroll_to_key`](Self::scroll_to_key) / [`scroll_to_index`](Self::scroll_to_index)）直接作用于它。
///
/// 默认高度配置是 `Estimated(tokens::SPACE_10)`（与组件契约一致），但 token 数值需要主题快照解析：
/// 在首次 [`set_item_height`](Self::set_item_height) 之前按 0 dp 处理（接线层在首次布局前配置一次）。
/// 默认 overscan 为 4；默认纵向滚动、视口/内容为空。
pub struct VirtualListState<K> {
    // 共享的内部虚拟列表状态；克隆句柄共享同一份。
    inner: Arc<Mutex<VirtualInner<K>>>,
}

impl<K> Clone for VirtualListState<K> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<K: fmt::Debug> fmt::Debug for VirtualListState<K> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let inner = self.lock();
        formatter
            .debug_struct("VirtualListState")
            .field(
                "items",
                &inner
                    .lazy
                    .as_ref()
                    .map_or(inner.keys.len(), |lazy| lazy.count),
            )
            .field("overscan", &inner.overscan)
            .field("offset", &inner.scroll.offset())
            .finish()
    }
}

impl<K> VirtualListState<K> {
    /// 锁住内部状态；互斥锁中毒时取回内部值（临界区不会留下半改状态）。
    fn lock(&self) -> MutexGuard<'_, VirtualInner<K>> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<K: Clone + Eq + 'static> Default for VirtualListState<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Clone + Eq + 'static> VirtualListState<K> {
    /// 创建一份空的虚拟列表状态：没有项、视口为零、默认 `Estimated(tokens::SPACE_10)`（未解析为 0 dp）、
    /// overscan 4、默认纵向、锚定启用、没有活动/选中/展开/固定项。
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(VirtualInner {
                scroll: ScrollState::new(),
                lazy: None,
                keys: Vec::new(),
                measured: Vec::new(),
                heights: HeightIndex::default(),
                height: VirtualItemHeight::estimated(crate::tokens::SPACE_10),
                height_dp: 0.0,
                fixed_height: false,
                overscan: 4,
                viewport: Size::new(0.0, 0.0),
                last_observed_offset: Point::new(0.0, 0.0),
                was_externally_animating: false,
                anchor: None,
                anchor_index: None,
                anchoring_enabled: true,
                active: None,
                selected: None,
                expanded: Vec::new(),
                pinned: Vec::new(),
                pending: None,
                request_status: ScrollRequestStatus::Idle,
            })),
        }
    }

    /// 同一份内部 [`ScrollState`]（克隆共享同一状态，不另建滚动实例）：用户滚动、滚动条、
    /// 页面程序化滚动与列表定位操作的是同一份偏移。
    #[must_use]
    pub fn scroll_state(&self) -> ScrollState {
        self.lock().scroll.clone()
    }

    /// 当前纵向偏移（dp，来自同一份内部 `ScrollState`）。
    #[must_use]
    pub fn offset(&self) -> Point {
        self.lock().scroll.offset()
    }

    /// 按稳定 key 滚动到可见（对齐方式等价于 [`ScrollAlign::Nearest`]：最小必要滚动，已完全可见不动）。
    ///
    /// 目标 key 不在当前数据中（未知或已删除）时请求取消为
    /// [`ScrollRequestStatus::CancelledMissingKey`]，不误滚到别的项；目标项尚未实测时先按估计落点，
    /// 实测后修正一次（[`ScrollRequestStatus::PendingCorrection`]）。
    pub fn scroll_to_key(&self, key: K) {
        let mut inner = self.lock();
        inner.observe_external();
        if let Some(index) = index_of_key(&inner.keys, &key) {
            inner.start_scroll_to_index(index, ScrollAlign::Nearest);
        } else {
            inner.pending = None;
            inner.request_status = ScrollRequestStatus::CancelledMissingKey;
        }
    }

    /// 按逻辑索引滚动到可见：`Start`/`Center`/`End`/`Nearest`（见 [`ScrollAlign`]）。
    ///
    /// 越界时请求取消为 [`ScrollRequestStatus::CancelledOutOfRange`]；目标项尚未实测时先按估计
    /// 落点，实测后修正一次；`Fixed` 高度与已实测的目标直接完成。
    pub fn scroll_to_index(&self, index: usize, align: ScrollAlign) {
        let mut inner = self.lock();
        inner.observe_external();
        inner.start_scroll_to_index(index, align);
    }

    /// 同步逻辑项的稳定 key 序列（按顺序）：校验重复 key（[`ScrollError::DuplicateKey`]，失败时
    /// 状态不变），按 key 保留实测高度与选中/活动/展开/固定状态，按锚定/贴底规则调整偏移。
    ///
    /// key 保持相同顺序时是 O(n) 相等快速路径（不做额外工作）；单段插入/删除/替换按公共前缀/后缀
    /// O(n) 保留实测高度；任意重排按 key 匹配（K 只有 `Eq`，最坏 O(n·m) 的线性查找）。大列表若已由
    /// 调用方/运行时保证 key 唯一，可用 [`set_keys_unchecked`](Self::set_keys_unchecked) 跳过 O(n²)
    /// 最坏情况的重复检查。
    pub fn set_keys(&self, keys: impl IntoIterator<Item = K>) -> Result<(), ScrollError> {
        let new_keys: Vec<K> = keys.into_iter().collect();
        let mut inner = self.lock();
        inner.set_keys_inner(new_keys, true)
    }

    /// 与 [`set_keys`](Self::set_keys) 相同，但跳过重复 key 检查（调用方保证 key 唯一）。
    ///
    /// 这是大列表的性能路径：`K` 只有 `Eq`，完整重复检查最坏是 O(n²)；重复 key 的运行时诊断
    /// 由组件/runtime 在 `key_at` 或本模型的 `scroll_to_key`/`index_of` 等按 key 操作时负责。
    pub fn set_keys_unchecked(&self, keys: impl IntoIterator<Item = K>) -> Result<(), ScrollError> {
        let new_keys: Vec<K> = keys.into_iter().collect();
        let mut inner = self.lock();
        inner.set_keys_inner(new_keys, false)
    }

    /// 当前逻辑项数。
    #[must_use]
    pub fn item_count(&self) -> usize {
        self.lock().item_count()
    }

    /// 第 `index` 个逻辑项的稳定 key（克隆）；越界返回 `None`。
    #[must_use]
    pub fn key_at(&self, index: usize) -> Option<K> {
        self.lock().key_of(index)
    }

    /// 稳定 key 的 0 起逻辑索引（线性扫描，`K` 只有 `Eq`）；不在当前数据中返回 `None`。
    #[must_use]
    pub fn index_of(&self, key: &K) -> Option<usize> {
        let inner = self.lock();
        inner.index_of(key)
    }

    /// 配置项高度：`Fixed(token)` 所有项同一固定高度（不测量、不修正）；`Estimated(token)` 未测项
    /// 用估计高度、实测回填修正。token 经 `theme.snapshot()` 解析为 dp（本模型不读字体/主题文件）。
    ///
    /// 配置变化保留按 key 的实测高度（`Fixed` 模式下忽略并清空实测；切回 `Estimated` 后全部按估计）；
    /// 按锚点保持阅读位置、保留活动/选中/展开/固定状态。
    pub fn set_item_height(&self, height: VirtualItemHeight, theme: &Theme) {
        let (VirtualItemHeight::Fixed(token) | VirtualItemHeight::Estimated(token)) = height;
        let dp = theme.snapshot().get(token).dp();
        let mut inner = self.lock();
        inner.set_height(height, dp);
    }

    /// 当前高度配置（契约类型，含 token 句柄）。
    #[must_use]
    pub fn item_height(&self) -> VirtualItemHeight {
        self.lock().height
    }

    /// 设置 overscan（视口外额外实现的项数；默认 4）。
    pub fn set_overscan(&self, overscan: usize) {
        self.lock().overscan = overscan;
    }

    /// 当前 overscan。
    #[must_use]
    pub fn overscan(&self) -> usize {
        self.lock().overscan
    }

    /// 更新视口尺寸（dp）：刷新滚动边界并夹取偏移；待修正请求按新视口重新落点，否则按新位置重取锚点。
    pub fn set_viewport(&self, viewport: Size) {
        self.lock().set_viewport_inner(viewport);
    }

    /// 当前视口尺寸（dp）。
    #[must_use]
    pub fn viewport(&self) -> Size {
        self.lock().viewport
    }

    /// 当前总滚动高度（已测 + 未测估计之和，dp；O(1) 读取）。
    #[must_use]
    pub fn total_height(&self) -> f64 {
        self.lock().total_height()
    }

    /// 第 `index` 项的逻辑顶部位置（前面所有项高度之和，dp）；越界返回 `None`。
    #[must_use]
    pub fn item_top(&self, index: usize) -> Option<f64> {
        let inner = self.lock();
        if index < inner.item_count() {
            Some(inner.heights.prefix(index))
        } else {
            None
        }
    }

    /// 第 `index` 项当前使用的高度（已测优先，否则估计；dp）；越界返回 `None`。
    #[must_use]
    pub fn item_height_at(&self, index: usize) -> Option<f64> {
        let inner = self.lock();
        if index < inner.item_count() {
            Some(inner.height_at(index))
        } else {
            None
        }
    }

    /// 回填某稳定 key 的实测高度（dp；非有限或负值按 0）：修正总高度、待修正请求（目标项实测后
    /// 修正一次）与锚定/贴底；返回未知 key 为 [`ScrollError::UnknownKey`]。`Fixed` 模式下忽略回填。
    pub fn report_item_height(&self, key: &K, height: f64) -> Result<(), ScrollError> {
        let mut inner = self.lock();
        inner.observe_external();
        // 惰性模式没有 keys 列表：按需解析索引（一次 key_at 扫描，仅在回填按 key 的实测高度时）。
        let Some(index) = inner.index_of(key) else {
            return Err(ScrollError::UnknownKey);
        };
        inner.report_height_at(index, height)
    }

    /// 回填某逻辑索引的实测高度（按索引的便捷入口；接线层按实现顺序持有索引时用）。
    pub fn report_item_height_at(&self, index: usize, height: f64) -> Result<(), ScrollError> {
        let mut inner = self.lock();
        inner.observe_external();
        inner.report_height_at(index, height)
    }

    /// 让所有已测高度失效（宽度/字体/样式/缩放变化后调用）：回到估计高度、保留逻辑 key 与按 key 的
    /// 选中/活动/展开/固定状态，并按锚点保持阅读位置（不实际读取字体或重新测量；重测由接线层在
    /// 新布局下回填实测高度）。`Fixed` 模式或没有实测高度时不做改变。
    pub fn invalidate_measured_heights(&self) {
        self.lock().invalidate_heights();
    }

    /// 当前被实现的逻辑项集合：可见项 ± overscan 的连续区间 + 区间外的固定项（活动项与显式 pin）。
    /// 其余项被回收（接线层释放其元素/回调）；本方法 O(log n + 可见 + overscan + 固定项)。
    #[must_use]
    pub fn realized(&self) -> RealizedItems {
        let mut inner = self.lock();
        inner.observe_external();
        inner.realized_items()
    }

    /// 当前视口内可见的逻辑项区间（不含 overscan 与固定项）。
    #[must_use]
    pub fn visible_range(&self) -> Range<usize> {
        let mut inner = self.lock();
        inner.observe_external();
        inner.visible_range_raw()
    }

    /// 设置活动项（roving 焦点落点；按稳定 key 记录）：活动项始终作为固定项被实现；key 不在当前
    /// 数据中时清除活动项。移动活动项后由接线层调用 [`reveal_active`](Self::reveal_active) 做最小
    /// 必要滚入视野。
    pub fn set_active_key(&self, key: Option<K>) {
        let mut inner = self.lock();
        inner.observe_external();
        let index = key.as_ref().and_then(|candidate| inner.index_of(candidate));
        if let Some(lazy) = &mut inner.lazy {
            lazy.active_index = index;
        }
        inner.active = if index.is_some() { key } else { None };
    }

    /// 当前活动项的稳定 key。
    #[must_use]
    pub fn active_key(&self) -> Option<K> {
        self.lock().active.clone()
    }

    /// 把当前活动项以最小必要滚动（`Nearest`）滚入视野并发出按 key 的滚动请求；返回活动项是否存在。
    #[must_use]
    pub fn reveal_active(&self) -> bool {
        let mut inner = self.lock();
        inner.observe_external();
        let Some(index) = inner.active_index_inner() else {
            return false;
        };
        if index >= inner.item_count() {
            return false;
        }
        inner.start_scroll_to_index(index, ScrollAlign::Nearest);
        true
    }

    /// 设置父层受控的选中 key（用于集合语义与 roving 落点）：按原样保留，跨滚动/回收/重排不变；
    /// 数据中没有该 key 时语义 `selected_index` 为 `None`，不报错。
    pub fn set_selected_key(&self, key: Option<K>) {
        let mut inner = self.lock();
        if inner.lazy.is_some() && inner.selected == key {
            return;
        }
        inner.selected = key;
        if inner.lazy.is_some() {
            let index = inner
                .selected
                .as_ref()
                .and_then(|candidate| inner.index_of(candidate));
            if let Some(lazy) = &mut inner.lazy {
                lazy.selected_index = index;
            }
        }
    }

    /// 当前选中的稳定 key（父层设置的值）。
    #[must_use]
    pub fn selected_key(&self) -> Option<K> {
        self.lock().selected.clone()
    }

    /// 设置展开的项 key 集合（按 key 保留；不在当前数据中的 key 被忽略/移除）。
    pub fn set_expanded_keys(&self, keys: impl IntoIterator<Item = K>) {
        let mut inner = self.lock();
        inner.observe_external();
        let mut expanded: Vec<K> = Vec::new();
        for key in keys {
            if inner.index_of(&key).is_some() && !expanded.contains(&key) {
                expanded.push(key);
            }
        }
        inner.expanded = expanded;
    }

    /// 当前展开的项 key 列表（保留设置顺序）。
    #[must_use]
    pub fn expanded_keys(&self) -> Vec<K> {
        self.lock().expanded.clone()
    }

    /// 某 key 是否展开。
    #[must_use]
    pub fn is_expanded(&self, key: &K) -> bool {
        self.lock()
            .expanded
            .iter()
            .any(|candidate| candidate == key)
    }

    /// 显式固定某 key（焦点/IME 组字/浮层锚点）：固定项不在可见 ± overscan 区间时仍被实现、
    /// 不被回收。key 不在当前数据中时返回 `false`（不记入）；否则返回 `true`。
    #[must_use]
    pub fn pin_key(&self, key: K, kind: FixedItemKind) -> bool {
        let mut inner = self.lock();
        inner.observe_external();
        if inner.index_of(&key).is_none() {
            return false;
        }
        if !inner
            .pinned
            .iter()
            .any(|(pinned, pinned_kind)| pinned == &key && *pinned_kind == kind)
        {
            inner.pinned.push((key, kind));
        }
        true
    }

    /// 取消某 key 的某类固定（见 [`FixedItemKind`]）；返回是否确实移除了该固定项。
    #[must_use]
    pub fn unpin_key(&self, key: &K, kind: FixedItemKind) -> bool {
        let mut inner = self.lock();
        let before = inner.pinned.len();
        inner
            .pinned
            .retain(|(pinned, pinned_kind)| !(pinned == key && *pinned_kind == kind));
        inner.pinned.len() != before
    }

    /// 某 key 是否被显式 pin（不含活动项；活动项由 [`active_key`](Self::active_key) 维护）。
    #[must_use]
    pub fn is_pinned(&self, key: &K) -> bool {
        self.lock().pinned.iter().any(|(pinned, _)| pinned == key)
    }

    /// 当前滚动锚点（第一个可见项的稳定 key 与它顶部相对视口顶边的偏移）；空列表/视口为 0/待修正
    /// 期间返回 `None`。
    #[must_use]
    pub fn anchor(&self) -> Option<VirtualAnchor<K>> {
        let mut inner = self.lock();
        inner.observe_external();
        inner.anchor.clone()
    }

    /// 设置是否启用滚动锚定（默认启用）：false 时内容/高度变化只夹取偏移，不按锚点补偿也不贴底
    /// （用于“用户正在主动滚动”的接线时机）；锚点仍按当前位置重取。
    pub fn set_anchoring_enabled(&self, enabled: bool) {
        self.lock().anchoring_enabled = enabled;
    }

    /// 当前是否启用滚动锚定。
    #[must_use]
    pub fn anchoring_enabled(&self) -> bool {
        self.lock().anchoring_enabled
    }

    /// 最近一次按 key/index 滚动请求的状态（见 [`ScrollRequestStatus`]）。
    #[must_use]
    pub fn scroll_request_status(&self) -> ScrollRequestStatus {
        let mut inner = self.lock();
        inner.observe_external();
        inner.request_status
    }

    /// 取消尚未完成的待修正请求（状态变为 [`ScrollRequestStatus::Cancelled`]）；返回是否取消了请求。
    #[must_use]
    pub fn cancel_scroll_request(&self) -> bool {
        let mut inner = self.lock();
        inner.observe_external();
        if inner.pending.take().is_some() {
            inner.request_status = ScrollRequestStatus::Cancelled;
            true
        } else {
            false
        }
    }

    /// 运行时惰性接线：配置逻辑项数、按需 key 来源与高度配置（不物化全量 key，只在实际需要时调用 `key_at`）。
    ///
    /// 相同 count 下重复调用只替换 key 来源并（如变化）更新高度配置；count 变化重建估计高度表、
    /// 按 key 重新解析活动/选中索引（各一次按需解析）。语义/锚定/实现集合/按 key 定位都基于惰性源，
    /// 行为与 eager 模式一致；`set_keys` 会切回 eager 模式。
    pub(crate) fn configure_lazy(
        &self,
        count: usize,
        key_at: Rc<dyn Fn(usize) -> K>,
        height: VirtualItemHeight,
        theme: &Theme,
    ) {
        self.lock()
            .configure_lazy_inner(count, key_at, height, theme);
    }

    /// 运行时惰性接线：按逻辑索引设置活动项（roving 焦点落点；固定实现项）。越界索引清除活动项。
    /// 不解析 key → 索引；活动 key 取 `key_at(index)` 一次（该项在实现集合内）。
    pub(crate) fn set_active_index(&self, index: Option<usize>) {
        let mut inner = self.lock();
        inner.observe_external();
        let count = inner.item_count();
        let index = index.filter(|index| *index < count);
        let key = index.and_then(|index| inner.key_of(index));
        if let Some(lazy) = &mut inner.lazy {
            lazy.active_index = index;
        }
        inner.active = key;
    }

    /// 运行时惰性接线：当前活动项逻辑索引（eager 由 key 查索引；lazy 读缓存索引）。
    #[must_use]
    pub(crate) fn active_index(&self) -> Option<usize> {
        self.lock().active_index_inner()
    }

    /// 运行时惰性接线：当前选中项逻辑索引（父层 selected_key 解析后的缓存）。
    #[must_use]
    pub(crate) fn selected_index(&self) -> Option<usize> {
        self.lock().selected_index_inner()
    }

    /// 给语义层的集合快照：逻辑总项数、活动项/选中项索引与当前实现集合（未实现项仍计入总数）。
    ///
    /// 用 [`VirtualListSemantics::container`] / [`item`](VirtualListSemantics::item) /
    /// [`active`](VirtualListSemantics::active) / [`selected`](VirtualListSemantics::selected) 取得
    /// `semantics` 模块的 [`Collection`]（总数与 0 起索引）。
    #[must_use]
    pub fn semantics(&self) -> VirtualListSemantics {
        let mut inner = self.lock();
        inner.observe_external();
        let total = inner.item_count();
        let active_index = inner.active_index_inner();
        let selected_index = inner.selected_index_inner();
        let realized = inner.realized_items();
        VirtualListSemantics {
            total,
            active_index,
            selected_index,
            realized,
        }
    }
}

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

    /// 滚动条显示策略（运行时按此与 `scrollbar_presence` 决定绘制/命中；当前切片由 scroll_wiring 单测消费）。
    #[allow(dead_code)] // 运行时协议访问器：消费方是后续运行时接线与 scroll_wiring 单元测试。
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

    /// 可选的 `on_scroll` 消息（运行时克隆入队；`M: Clone`；当前切片由 scroll_wiring 单测消费）。
    #[allow(dead_code)] // 运行时协议访问器：消费方是后续运行时接线与 scroll_wiring 单元测试。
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
#[cfg(test)]
mod tests {
    //! 纯逻辑单元测试：Fenwick 高度索引、清洗/夹取 helper、滚动链/键盘单容器规则、滚动条几何与
    //! 拖拽映射、虚拟列表的实现区间与待修正请求。集成测试见 `tests/scroll*.rs`。

    use super::*;
    use crate::tokens;

    /// 浮点近似断言（前缀和与几何映射的误差远小于 1e-9）。
    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn height_index_prefix_bounds_and_updates() {
        let mut index = HeightIndex::build(&[10.0, 20.0, 30.0, 5.0]);
        approx(index.total(), 65.0);
        approx(index.prefix(0), 0.0);
        approx(index.prefix(1), 10.0);
        approx(index.prefix(2), 30.0);
        approx(index.prefix(4), 65.0);
        approx(index.prefix(99), 65.0);
        assert_eq!(index.count_le(0.0), 0);
        assert_eq!(index.count_le(10.0), 1);
        assert_eq!(index.count_le(29.9), 1);
        assert_eq!(index.count_le(30.0), 2);
        assert_eq!(index.count_le(65.0), 4);
        assert_eq!(index.count_start_lt(0.0), 0);
        assert_eq!(index.count_start_lt(10.0), 1);
        assert_eq!(index.count_start_lt(30.0), 2);
        assert_eq!(index.count_start_lt(59.9), 3);
        assert_eq!(index.count_start_lt(60.0), 3);
        assert_eq!(index.count_start_lt(60.1), 4);
        assert_eq!(index.count_start_lt(65.0), 4);
        index.add(1, 5.0);
        approx(index.total(), 70.0);
        approx(index.prefix(2), 35.0);
        assert_eq!(index.count_le(35.0), 2);
        assert_eq!(index.count_start_lt(35.0), 2);
        assert_eq!(HeightIndex::build(&[]).count_start_lt(1.0), 0);
    }

    #[test]
    fn sanitize_and_clamp_helpers_are_defensive() {
        let size = sanitize_size(Size::new(f64::NAN, -4.0));
        assert_eq!(size, Size::new(0.0, 0.0));
        let size = sanitize_size(Size::new(f64::INFINITY, 12.0));
        assert_eq!(size, Size::new(0.0, 12.0));
        assert_eq!(
            sanitize_point(Point::new(f64::NAN, 3.0)),
            Point::new(0.0, 3.0)
        );
        let max = compute_max(
            Size::new(100.0, 50.0),
            Size::new(250.0, 20.0),
            ScrollAxis::Both,
        );
        assert_eq!(max, Point::new(150.0, 0.0));
        let max = compute_max(
            Size::new(100.0, 50.0),
            Size::new(250.0, 120.0),
            ScrollAxis::Vertical,
        );
        assert_eq!(max, Point::new(0.0, 70.0));
        assert_eq!(
            clamp_point(
                Point::new(f64::INFINITY, f64::NEG_INFINITY),
                Point::new(10.0, 20.0)
            ),
            Point::new(10.0, 0.0)
        );
        assert!(!rect_is_finite(&Rect::new(0.0, f64::NAN, 1.0, 1.0)));
        assert!(rect_is_finite(&Rect::new(0.0, 0.0, 1.0, 1.0)));
    }

    #[test]
    fn reconcile_bounds_clamps_offset_target_and_axes() {
        let state = ScrollState::new();
        state.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 300.0));
        assert_eq!(state.max_offset(), Point::new(0.0, 200.0));
        state.scroll_to(Point::new(50.0, 150.0));
        // 默认纵向轴：横向目标被夹到 0。
        assert_eq!(state.offset(), Point::new(0.0, 150.0));
        assert_eq!(state.target(), Point::new(0.0, 150.0));
        // 内容缩短：偏移按新的最大值收敛，不保留越界值。
        state.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 200.0));
        assert_eq!(state.offset(), Point::new(0.0, 100.0));
        assert_eq!(state.target(), Point::new(0.0, 100.0));
        state.set_axis(ScrollAxis::Both);
        state.set_metrics(Size::new(100.0, 100.0), Size::new(300.0, 200.0));
        assert_eq!(state.max_offset(), Point::new(200.0, 100.0));
        state.scroll_to(Point::new(40.0, 50.0));
        assert_eq!(state.offset(), Point::new(40.0, 50.0));
        state.set_axis(ScrollAxis::Vertical);
        assert_eq!(state.max_offset(), Point::new(0.0, 100.0));
        assert_eq!(state.offset(), Point::new(0.0, 50.0));
        // 负/非有限尺寸按 0 处理，不产生 NaN 偏移。
        state.set_metrics(Size::new(f64::NAN, -1.0), Size::new(f64::INFINITY, -5.0));
        assert_eq!(state.offset(), Point::new(0.0, 0.0));
        assert_eq!(state.max_offset(), Point::new(0.0, 0.0));
    }

    #[test]
    fn scroll_by_consumes_per_axis_and_reports_leftover() {
        let state = ScrollState::new();
        state.set_axis(ScrollAxis::Both);
        state.set_metrics(Size::new(100.0, 100.0), Size::new(300.0, 300.0));
        let leftover = state.scroll_by(Point::new(250.0, 50.0));
        assert_eq!(leftover, Point::new(50.0, 0.0));
        assert_eq!(state.offset(), Point::new(200.0, 50.0));
        assert_eq!(
            state.scroll_by(Point::new(-10.0, 0.0)),
            Point::new(0.0, 0.0)
        );
        assert_eq!(state.offset(), Point::new(190.0, 50.0));
        let leftover = state.scroll_by(Point::new(0.0, 1000.0));
        assert_eq!(leftover, Point::new(0.0, 850.0));
        assert_eq!(state.offset(), Point::new(190.0, 200.0));
        // 锁定后用户滚动不消费、不改变偏移。
        state.set_scroll_locked(true);
        let leftover = state.scroll_by(Point::new(-50.0, -50.0));
        assert_eq!(leftover, Point::new(-50.0, -50.0));
        assert_eq!(state.offset(), Point::new(190.0, 200.0));
        // 程序化滚动不受锁影响。
        state.scroll_to(Point::new(0.0, 0.0));
        assert_eq!(state.offset(), Point::new(0.0, 0.0));
    }

    #[test]
    fn chain_passes_leftover_and_skips_locked_or_non_chain() {
        let inner = ScrollState::new();
        inner.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 150.0));
        let middle = ScrollState::new();
        middle.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 400.0));
        let outer = ScrollState::new();
        outer.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 600.0));
        let states = [inner.clone(), middle.clone(), outer.clone()];
        let leftover = scroll_chain(&states, Point::new(0.0, 80.0));
        assert_eq!(leftover, Point::new(0.0, 0.0));
        assert_eq!(inner.offset(), Point::new(0.0, 50.0));
        assert_eq!(middle.offset(), Point::new(0.0, 30.0));
        assert_eq!(outer.offset(), Point::new(0.0, 0.0));
        // 内层已到边界：剩余量继续传给外层。
        let leftover = scroll_chain(&states, Point::new(0.0, 100.0));
        assert_eq!(leftover, Point::new(0.0, 0.0));
        assert_eq!(middle.offset(), Point::new(0.0, 130.0));
        // 横向分量不受纵向容器影响，一直传到横向轴容器。
        outer.set_axis(ScrollAxis::Both);
        outer.set_metrics(Size::new(100.0, 100.0), Size::new(400.0, 600.0));
        let leftover = scroll_chain(&states, Point::new(60.0, 0.0));
        assert_eq!(leftover, Point::new(0.0, 0.0));
        assert_eq!(outer.offset(), Point::new(60.0, 0.0));
        // 不参与链的容器被跳过。
        middle.set_chain_enabled(false);
        let leftover = scroll_chain(&states, Point::new(0.0, 100.0));
        assert_eq!(leftover, Point::new(0.0, 0.0));
        assert_eq!(middle.offset(), Point::new(0.0, 130.0));
        assert_eq!(outer.offset(), Point::new(60.0, 100.0));
        // 剩余量超过所有容器容量时原样返回，不反弹。
        let leftover = scroll_chain(&states, Point::new(0.0, 1000.0));
        assert_eq!(outer.offset(), Point::new(60.0, 500.0));
        assert_eq!(leftover, Point::new(0.0, 600.0));
    }

    #[test]
    fn keyboard_scroll_moves_only_the_first_consumable_container() {
        let inner = ScrollState::new();
        inner.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 50.0));
        let outer = ScrollState::new();
        outer.set_metrics(Size::new(100.0, 100.0), Size::new(100.0, 300.0));
        let states = [inner.clone(), outer.clone()];
        assert_eq!(scroll_by_key(&states, ScrollKey::ArrowDown, 20.0), Some(1));
        assert_eq!(inner.offset(), Point::new(0.0, 0.0));
        assert_eq!(outer.offset(), Point::new(0.0, 20.0));
        assert_eq!(scroll_by_key(&states, ScrollKey::PageDown, 20.0), Some(1));
        assert_eq!(outer.offset(), Point::new(0.0, 120.0));
        // 到边界后该键不再由这个容器消费：不再寻找下一个容器（一次按键不能滚两个父容器）。
        assert_eq!(scroll_by_key(&states, ScrollKey::ArrowDown, 20.0), Some(1));
        assert_eq!(outer.offset(), Point::new(0.0, 140.0));
        assert_eq!(scroll_by_key(&states, ScrollKey::End, 20.0), Some(1));
        assert_eq!(outer.offset(), Point::new(0.0, 200.0));
        assert_eq!(scroll_by_key(&states, ScrollKey::ArrowDown, 20.0), None);
        assert_eq!(scroll_by_key(&states, ScrollKey::Home, 20.0), Some(1));
        assert_eq!(outer.offset(), Point::new(0.0, 0.0));
        // 锁定的容器不消费。
        inner.set_scroll_locked(true);
        outer.set_scroll_locked(true);
        assert_eq!(scroll_by_key(&states, ScrollKey::ArrowDown, 20.0), None);
        assert_eq!(outer.offset(), Point::new(0.0, 0.0));
    }

    #[test]
    fn scrollbar_geometry_thumb_and_drag_mapping() {
        let state = ScrollState::new();
        state.set_metrics(Size::new(100.0, 200.0), Size::new(100.0, 1000.0));
        let track = Rect::new(90.0, 0.0, 10.0, 200.0);
        let geometry = state
            .scrollbar_geometry(ScrollBarOrientation::Vertical, track, 24.0)
            .expect("可滚动时必须有滚动条几何");
        approx(geometry.track_length, 200.0);
        // 视口/内容 = 200/1000 = 0.2 → 200 × 0.2 = 40 ≥ 最小可拖动长度 24。
        approx(geometry.thumb_length, 40.0);
        approx(geometry.thumb.origin.y, 0.0);
        assert_eq!(
            geometry.hit_test(Point::new(95.0, 10.0)),
            Some(ScrollBarPart::Thumb)
        );
        assert_eq!(
            geometry.hit_test(Point::new(95.0, 100.0)),
            Some(ScrollBarPart::Track)
        );
        assert_eq!(geometry.hit_test(Point::new(10.0, 10.0)), None);
        // 小内容：thumb 夹到最小可拖动长度。
        let min_geometry = state
            .scrollbar_geometry(ScrollBarOrientation::Vertical, track, 24.0)
            .expect("几何");
        approx(min_geometry.thumb_length, 40.0);
        let tiny = ScrollState::new();
        tiny.set_metrics(Size::new(100.0, 10.0), Size::new(100.0, 1000.0));
        let geometry = tiny
            .scrollbar_geometry(ScrollBarOrientation::Vertical, track, 24.0)
            .expect("几何");
        approx(geometry.thumb_length, 24.0);
        // 不可滚动轴没有滚动条。
        assert!(
            tiny.scrollbar_geometry(
                ScrollBarOrientation::Horizontal,
                Rect::new(0.0, 190.0, 100.0, 10.0),
                24.0
            )
            .is_none()
        );
        // 偏移 400/800 → thumb 起点 (400/800) × (200 − 40) = 80。
        state.scroll_to(Point::new(0.0, 400.0));
        let geometry = state
            .scrollbar_geometry(ScrollBarOrientation::Vertical, track, 24.0)
            .expect("几何");
        approx(geometry.thumb.origin.y, 80.0);
        // 按下 thumb 中部 → 开始拖动；抓住点相对 thumb 起点 10dp。
        assert_eq!(
            state.scrollbar_press(&geometry, Point::new(95.0, 90.0)),
            ScrollBarPressOutcome::ThumbDragStarted
        );
        assert!(state.is_dragging_scrollbar());
        assert!(state.scrollbar_drag_to(Point::new(95.0, 10.0)));
        approx(state.offset().y, 0.0);
        // 拖出轨道继续按指针位置夹取映射（离开轨道仍继续）。
        assert!(state.scrollbar_drag_to(Point::new(95.0, 400.0)));
        approx(state.offset().y, 800.0);
        assert!(state.scrollbar_release());
        assert!(!state.is_dragging_scrollbar());
        assert!(!state.scrollbar_release());
        // 轨道点击按页（视口高度 200）滚动；thumb 在顶部时点下方 → 向下 200。
        assert!(!state.scrollbar_drag_to(Point::new(95.0, 0.0)));
        state.scroll_to(Point::new(0.0, 0.0));
        let geometry = state
            .scrollbar_geometry(ScrollBarOrientation::Vertical, track, 24.0)
            .expect("几何");
        assert_eq!(
            state.scrollbar_press(&geometry, Point::new(95.0, 150.0)),
            ScrollBarPressOutcome::TrackPage { changed: true }
        );
        approx(state.offset().y, 200.0);
        // 点轨道外 → Outside，不消费指针。
        assert_eq!(
            state.scrollbar_press(&geometry, Point::new(5.0, 150.0)),
            ScrollBarPressOutcome::Outside
        );
        assert!(!ScrollBarPressOutcome::Outside.consumes_pointer());
        assert!(ScrollBarPressOutcome::TrackPage { changed: false }.consumes_pointer());
    }

    #[test]
    fn virtual_heights_drive_realized_range_and_pending_correction() {
        let list: VirtualListState<u32> = VirtualListState::new();
        {
            let mut inner = list.lock();
            inner.set_height(VirtualItemHeight::estimated(tokens::SPACE_4), 10.0);
            inner
                .set_keys_inner((0..10).collect(), false)
                .expect("keys 唯一");
            inner.overscan = 1;
            inner.set_viewport_inner(Size::new(100.0, 25.0));
        }
        assert_eq!(list.visible_range(), 0..3);
        let realized = list.realized();
        assert_eq!(realized.range(), 0..4);
        assert_eq!(realized.fixed().len(), 0);
        assert_eq!(realized.count(), 4);
        // 按 Start 滚到第 8 项：先按估计落点（max = 100 − 25 = 75），目标未实测 → 待修正。
        list.scroll_to_index(8, ScrollAlign::Start);
        assert_eq!(
            list.scroll_request_status(),
            ScrollRequestStatus::PendingCorrection
        );
        assert_eq!(list.offset(), Point::new(0.0, 75.0));
        assert_eq!(list.visible_range(), 7..10);
        // 实测回填 40dp：按 Start 对齐重新落点（top = 80，因总高度增大 max 变为 105），请求完成。
        list.report_item_height_at(8, 40.0).expect("索引有效");
        assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
        assert_eq!(list.offset(), Point::new(0.0, 80.0));
        assert_eq!(list.visible_range(), 8..9);
        assert_eq!(list.anchor().map(|anchor| anchor.key), Some(8));
        // 活动项是固定项：滚出可见区间也保持实现。
        list.set_active_key(Some(0));
        let realized = list.realized();
        assert!(realized.fixed().contains(&0));
        assert!(realized.contains(0));
        assert_eq!(list.scroll_request_status(), ScrollRequestStatus::Completed);
    }
}
