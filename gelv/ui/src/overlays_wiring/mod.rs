//! 浮层接线纯逻辑：把挂载元素树里的 Popup/Modal/Tooltip/ToastHost 节点接到窗口级浮层模型。
//!
//! 设计依据：component-runtime.md `6.4/`6.2、overlays.md（含冻结的 `13 公开原语 API）、
//! docs/notes/2026-12-27/2026-12-27-overlays-model.md `5 接点。本模块是 crate 私有纯逻辑（不引用 GPUI、不布局不绘制）：
//! 适配层/运行时每帧把当前元素树的浮层声明（由 [`collect_overlay_declarations`] 收集）、触发者锚点矩形与
//! 视口尺寸交给 [`OverlayWiring`]，由它维护窗口级 [`OverlayHost`]、焦点作用域（经 [`FocusModel`]）、
//! [`crate::overlays::ToastHostModel`] 与 Tooltip 显示状态，并把关闭意图换成唯一消息（节点回调：
//! `on_dismiss(reason)` 优先，否则 `on_open_change(false)`）；打开消息（`on_open_change(true)`）由 M5 组件/
//! 页面在触发器激活时自己产生，接线只报告关闭意图。
//!
//! # 帧内顺序（运行时/适配层约定）
//!
//! 1. 重建后调用 [`OverlayWiring::sync_declarations`]（传当前树的声明与锚点映射、视口）；
//! 2. 调用 [`OverlayWiring::tick`]（推进过渡、Tooltip 延迟、Toast 计时/模态状态；返回要发送的消息），
//!    然后调用 [`OverlayWiring::ensure_toast_region`] 与（量好 Toast 尺寸后）[`OverlayWiring::sync_toast_items`]；
//! 3. 对 [`OverlayWiring::open_requests`] 里的每个键：求自然尺寸（Popup/Modal 内容 lowering 后测量；Tooltip 文本
//!    排版测量）→ [`OverlayWiring::position_for`] → [`OverlayWiring::complete_open`]；
//! 4. 绘制用 [`OverlayWiring::host`] 的 `effective_order/info`、[`OverlayWiring::overlay_progress`] 与
//!    [`OverlayWiring::toast_progress`]；输入路由用 [`OverlayWiring::outside_press`]（先）与 host 的
//!    `pointer_target`；键盘 `DismissOverlay { scope }` 用 [`OverlayWiring::dismiss_scope`]；
//!    帧调度用 [`OverlayWiring::next_deadline`]。
//!
//! # 键与身份
//!
//! 声明键 = 元素树路径（根 `"root"`，子结点 `"root/0/1"`…）；同一形状的重建保持键稳定，因此打开状态、
//! 焦点作用域（`overlay:<key>`）、Toast 模型与 Tooltip 状态跨重建保留。若打开期间内容子树形状改变导致键
//! 变化，旧键按「声明移除」关闭（见 `sync_declarations`）。
//!
//! # 与模型层的分工
//!
//! 排序、指向/语义可见性、inert、关闭策略校验、唯一意图、焦点作用域建立/归还、Toast 队列/堆叠/暂缓/计时、
//! Tooltip 延迟都在 `overlays` 模型里；本模块只做「节点声明 → 模型调用 → 消息/绘制数据」的接线与过渡进度。
//! 过渡轨道用固定槽位（每类 8 个；`Track` 需要 `'static` 名称）；槽位用尽或减少动态效果时退化为立即完成。

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::geometry::Rect;
use crate::motion::{Track, TransitionRuntime};
use crate::overlays::{
    OverlayHost, OverlayInsets, OverlayKey, ToastEndReason, ToastHostConfig, ToastHostModel,
    ToastHostState, ToastId, TooltipState,
};

mod anchors;
mod declarations;
mod overlay_flow;
mod pointer;
mod session;
mod toast_region;

#[cfg(test)]
mod tests;

#[allow(clippy::wildcard_imports)]
pub(crate) use anchors::*;
#[allow(clippy::wildcard_imports)]
pub(crate) use declarations::*;
#[allow(clippy::wildcard_imports)]
pub(crate) use toast_region::*;

/// Toast 区域的最大宽度（dp；宿主统一策略，超出的消息在最大宽度内完整换行）。
pub(crate) const TOAST_MAX_WIDTH_DP: f64 = 420.0;
/// Toast 堆叠相邻两条的间距（dp；取 `space.2` 4dp）。
pub(crate) const TOAST_STACK_GAP_DP: f64 = 4.0;
/// 浮层进场/退场的位移幅度（dp；淡入并上移 4dp）。
pub(crate) const OVERLAY_OFFSET_DP: f64 = 4.0;
/// Toast 进场/退场的位移幅度（dp；从锚角方向滑入 8dp）。
pub(crate) const TOAST_OFFSET_DP: f64 = 8.0;
/// 浮层过渡轨道槽位数（超出时立即完成，不阻塞模型语义）。
const OVERLAY_TRANSITION_SLOTS: usize = 8;
/// Toast 过渡轨道槽位数。
const TOAST_TRANSITION_SLOTS: usize = 8;
/// Toast 区域条目的保留键（每个窗口一个；Toast 项以它为父键排在其上）。
const TOAST_REGION_KEY: &str = "toast";
/// 浮层过渡轨道（`OverlayEnter`/`OverlayExit` 的进度值 0..=1）。
const OVERLAY_TRACKS: [Track; OVERLAY_TRANSITION_SLOTS] = [
    Track::new("gelv.overlay.0"),
    Track::new("gelv.overlay.1"),
    Track::new("gelv.overlay.2"),
    Track::new("gelv.overlay.3"),
    Track::new("gelv.overlay.4"),
    Track::new("gelv.overlay.5"),
    Track::new("gelv.overlay.6"),
    Track::new("gelv.overlay.7"),
];
/// Toast 过渡轨道（`ToastEnter`/`ToastExit` 的进度值 0..=1）。
const TOAST_TRACKS: [Track; TOAST_TRANSITION_SLOTS] = [
    Track::new("gelv.toast.0"),
    Track::new("gelv.toast.1"),
    Track::new("gelv.toast.2"),
    Track::new("gelv.toast.3"),
    Track::new("gelv.toast.4"),
    Track::new("gelv.toast.5"),
    Track::new("gelv.toast.6"),
    Track::new("gelv.toast.7"),
];

/// 节点快照的持久槽位：声明字段 + 锚点/焦点提示 + 过渡槽位与防误触状态。
struct Slot<M: Clone + 'static> {
    /// 最近一次声明（Popup/Modal/Tooltip）。
    kind: OverlayKind<M>,
    /// 上一帧声明的 open（Popup/Modal）。
    declared_open: bool,
    /// 已按关闭意图离开但父层 open 仍为 true（防止没有更新状态时立刻重开）。
    awaiting_reopen: bool,
    /// 最近一次触发者锚点矩形（窗口坐标 dp）。
    anchor: Option<Rect>,
    /// 过渡槽位（0..OVERLAY_TRANSITION_SLOTS）。
    transition: Option<usize>,
    /// 焦点提示。
    hint: OverlayFocusHint,
    /// 最近祖先浮层键（嵌套在父浮层内容子树里时用于父链排序与关闭连带）。
    parent: Option<OverlayKey>,
}

/// 一条 ToastHost 声明快照（键、投递句柄、移除回调）。
type ToastHostDecl<M> = (
    OverlayKey,
    ToastHostState<M>,
    Option<Rc<dyn Fn(ToastId, ToastEndReason) -> M>>,
);

/// Toast 宿主的持久接线（模型 + 移除回调 + 句柄）。
struct ToastBinding<M: Clone + 'static> {
    /// 当前声明键。
    key: OverlayKey,
    /// 移除回调映射。
    on_remove: Option<Rc<dyn Fn(ToastId, ToastEndReason) -> M>>,
    /// 宿主模型。
    model: ToastHostModel<M>,
}

/// 窗口级浮层接线（crate 私有纯逻辑状态机；见模块文档的帧内顺序）。
pub(crate) struct OverlayWiring<M: Clone + 'static> {
    /// 视口安全边距与锚点间距（来自主题 token：space.5/space.2）。
    insets: OverlayInsets,
    /// 锚点间距（dp）。
    gap: f64,
    /// 窗口级浮层宿主（排序/可见性/输入链/生命周期）。
    host: OverlayHost,
    /// 浮层/Tooltip 声明槽位（ToastHost 单独存于 toast）。
    slots: BTreeMap<OverlayKey, Slot<M>>,
    /// Tooltip 显示状态（按声明键）。
    tooltips: BTreeMap<OverlayKey, TooltipState>,
    /// 上一帧的悬停/焦点 Tooltip 键（用于进入/离开边沿检测）。
    tooltip_hover_prev: Option<OverlayKey>,
    tooltip_focus_prev: Option<OverlayKey>,
    /// 当前帧悬停/焦点 Tooltip 键（由运行时在 tick 前设置）。
    tooltip_hover: Option<OverlayKey>,
    tooltip_focus: Option<OverlayKey>,
    /// Esc 抑制：焦点/悬停保持时不再自动重显（直到离开后再次进入）。
    tooltip_suppressed: Option<OverlayKey>,
    /// Toast 宿主绑定。
    toast: Option<ToastBinding<M>>,
    /// Toast 宿主配置（时长/退场/减少动态效果）。
    toast_config: ToastHostConfig,
    /// 浮层过渡运行器（进度值 0..=1；减少动态效果立即完成）。
    transitions: TransitionRuntime<f64>,
    /// 浮层过渡槽位占用（键）。
    overlay_tracks: [Option<OverlayKey>; OVERLAY_TRANSITION_SLOTS],
    /// Toast 过渡槽位占用（ToastId）。
    toast_tracks: [Option<ToastId>; TOAST_TRANSITION_SLOTS],
    /// 已开始退场过渡的 Toast（避免重复重定向）。
    toast_exiting: BTreeSet<ToastId>,
    /// 尚未被消费的 Toast 公告（首次可见；供 live region 接线）。
    announcements: Vec<ToastAnnouncement>,
    /// 窗口是否激活（失活时 Toast 计时暂停）。
    window_active: bool,
    /// 最近一次可见 Toast 的布局矩形（退场绘制与命中沿用）；按模型存活条目保留。
    toast_rects: BTreeMap<ToastId, Rect>,
    /// 当前指针悬停的 Toast（表面内暂停计时）。
    toast_hovered: BTreeSet<ToastId>,
}
