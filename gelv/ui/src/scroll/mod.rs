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

#![allow(
    clippy::float_cmp,
    clippy::missing_errors_doc,
    clippy::needless_pass_by_value
)]

mod area;
mod scrollbar;
mod state;
mod types;
mod virtual_index;
mod virtual_inner;
mod virtual_state;
mod virtual_types;

#[cfg(test)]
mod tests;

#[allow(clippy::wildcard_imports)]
pub use self::area::*;
#[allow(clippy::wildcard_imports)]
pub use self::scrollbar::*;
#[allow(clippy::wildcard_imports)]
pub use self::state::*;
#[allow(clippy::wildcard_imports)]
pub use self::types::*;
#[allow(clippy::wildcard_imports)]
pub use self::virtual_state::*;
#[allow(clippy::wildcard_imports)]
pub use self::virtual_types::*;

use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::geometry::{Point, Size};
use crate::motion::EasingCurve;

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
