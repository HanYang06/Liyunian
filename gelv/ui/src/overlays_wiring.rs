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

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::box_model::{
    self, Box as GelvBox, ChildLayout, ChildMeasure, Constraints, IntrinsicSize, LaidOutBox,
    Overflow, SizeRule,
};
use crate::contract::LayoutContext;
use crate::element::Element;
use crate::error::UiError;
use crate::focus::{FocusId, FocusModel, ScopeId};
use crate::geometry::{Point, Rect, Size};
use crate::layout::{self, LowerStep, TextLeafFactory};
use crate::motion::{
    DurationRole, ReducedMotion, StandardTransition, Track, TransitionRuntime, TransitionStatus,
    TransitionTokens,
};
use crate::overlays::{
    DismissReason, LayerValues, ModalNode, OpenTrigger, OverlayAlign, OverlayFocusPolicy,
    OverlayHost, OverlayInsets, OverlayKey, OverlayOptions, OverlayPlacement, OverlaySide,
    OverlayState, PopupNode, PositionResult, ToastEndReason, ToastHostConfig, ToastHostEvent,
    ToastHostModel, ToastHostNode, ToastHostState, ToastId, ToastInfo, ToastStatus, ToastTone,
    TooltipNode, TooltipPhase, TooltipState, place_overlay,
};
use crate::semantics::Live;
use crate::theme::Theme;
use crate::time::Clock;
use crate::tokens;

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

/// 浮层声明的种类快照（从节点克隆字段与回调引用；不持有内容元素——内容每帧从当前树取）。
#[derive(Clone)]
pub(crate) enum OverlayKind<M: Clone + 'static> {
    /// 非模态浮层（Popup）。
    Popup {
        /// 父层持有的打开状态。
        open: bool,
        /// 首选位置。
        placement: OverlayPlacement,
        /// 点击外部是否关闭。
        dismiss_on_outside_press: bool,
        /// 是否把初始焦点移入内容。
        focus_content: bool,
        /// 打开请求映射（打开消息由 M5/页面调用节点 `open_message` 产生，接线不代发）。
        on_open_change: Option<Rc<dyn Fn(bool) -> M>>,
        /// 关闭请求映射（优先于 `on_open_change(false)`）。
        on_dismiss: Option<Rc<dyn Fn(DismissReason) -> M>>,
    },
    /// 模态（Modal）。
    Modal {
        /// 父层持有的打开状态。
        open: bool,
        /// Esc 是否关闭。
        dismiss_on_escape: bool,
        /// 点击遮罩是否关闭。
        dismiss_on_outside_press: bool,
        /// 打开请求映射。
        on_open_change: Option<Rc<dyn Fn(bool) -> M>>,
        /// 关闭请求映射。
        on_dismiss: Option<Rc<dyn Fn(DismissReason) -> M>>,
    },
    /// Tooltip（可见性由状态机驱动；文本作为触发者描述）。
    Tooltip {
        /// 提示文本。
        text: String,
    },
    /// Toast 宿主（每窗口一个；投递句柄与移除回调）。
    ToastHost {
        /// 投递句柄（共享窗口队列）。
        state: ToastHostState<M>,
        /// 移除回调映射。
        on_remove: Option<Rc<dyn Fn(ToastId, ToastEndReason) -> M>>,
    },
}

/// 一条来自元素树的浮层声明（键 + 节点快照）。
#[derive(Clone)]
pub(crate) struct OverlayDeclaration<M: Clone + 'static> {
    /// 稳定键（元素树路径）。
    pub(crate) key: OverlayKey,
    /// 节点快照。
    pub(crate) kind: OverlayKind<M>,
}

/// 触发者/初始焦点提示（由运行时按交互目标的身份映射给出；缺省时焦点模型走自己的首成员/回退规则）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct OverlayFocusHint {
    /// 关闭后归还焦点的打开者（触发者 FocusId）。
    pub(crate) opener: Option<FocusId>,
    /// 打开时声明的初始焦点（模态内容的首个可交互项等）。
    pub(crate) initial: Option<FocusId>,
}

/// Toast 公告（首次进入可见堆叠时的 live 播报数据；供语义树/live region 接线消费）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ToastAnnouncement {
    /// 条目身份。
    pub(crate) id: ToastId,
    /// 语气。
    pub(crate) tone: ToastTone,
    /// 播报等级（info/success/warning → Polite；danger → Assertive）。
    pub(crate) live: Live,
    /// 消息文本（live region 唯一插入的文本）。
    pub(crate) message: String,
}

/// 一次指针按下经浮层接线路由的结果：`consumed` 为真时运行时消费本次 press、不再走基础树/内容交互。
#[derive(Clone, Debug)]
pub(crate) struct PointerRoute<M> {
    /// 是否被外部点击/锚点切换等浮层意图消费。
    pub(crate) consumed: bool,
    /// 要发送的消息（唯一关闭回调；可能没有回调）。
    pub(crate) messages: Vec<M>,
}

/// 收集当前元素树里的浮层/Toast 声明（按树路径 DFS；包括浮层内容子树里的嵌套浮层）。
#[must_use]
pub(crate) fn collect_overlay_declarations<M: Clone + 'static>(
    root: &Element<M>,
) -> Vec<OverlayDeclaration<M>> {
    let mut out = Vec::new();
    collect_walk(root, "root", &mut out);
    out
}

/// 递归收集声明（路径 = 父路径 + "/" + 子序号；根为 `"root"`）。
fn collect_walk<M: Clone + 'static>(
    element: &Element<M>,
    path: &str,
    out: &mut Vec<OverlayDeclaration<M>>,
) {
    let any = element.node().as_any();
    let key = OverlayKey::new(path);
    if let Some(node) = any.downcast_ref::<PopupNode<M>>() {
        out.push(OverlayDeclaration {
            key,
            kind: OverlayKind::Popup {
                open: node.open,
                placement: node.placement,
                dismiss_on_outside_press: node.dismiss_on_outside_press,
                focus_content: node.focus_content,
                on_open_change: node.on_open_change.clone(),
                on_dismiss: node.on_dismiss.clone(),
            },
        });
    } else if let Some(node) = any.downcast_ref::<ModalNode<M>>() {
        out.push(OverlayDeclaration {
            key,
            kind: OverlayKind::Modal {
                open: node.open,
                dismiss_on_escape: node.dismiss_on_escape,
                dismiss_on_outside_press: node.dismiss_on_outside_press,
                on_open_change: node.on_open_change.clone(),
                on_dismiss: node.on_dismiss.clone(),
            },
        });
    } else if let Some(node) = any.downcast_ref::<TooltipNode<M>>() {
        out.push(OverlayDeclaration {
            key,
            kind: OverlayKind::Tooltip {
                text: node.text.clone(),
            },
        });
    } else if let Some(node) = any.downcast_ref::<ToastHostNode<M>>() {
        out.push(OverlayDeclaration {
            key,
            kind: OverlayKind::ToastHost {
                state: node.state.clone(),
                on_remove: node.on_remove.clone(),
            },
        });
    }
    for (index, child) in element.node().children().iter().enumerate() {
        collect_walk(child, &format!("{path}/{index}"), out);
    }
}

/// 全部浮层内容声明键（Popup 有 content / Modal；含嵌套在其它浮层内容里的；按声明收集顺序）。
/// 运行时按此顺序求值/布局每个内容树（evaluate_live 与 layout_overlay_contents 同序）。
#[must_use]
pub(crate) fn overlay_content_keys<M: Clone + 'static>(root: &Element<M>) -> Vec<OverlayKey> {
    collect_overlay_declarations(root)
        .into_iter()
        .filter_map(|declaration| overlay_content(root, &declaration.key).map(|_| declaration.key))
        .collect()
}

/// 浮层内容树里的嵌套浮层声明键（换算成整棵元素树的声明键）：`parent_key` 是该声明键，`content_index` 是
/// 内容元素在浮层节点 `children()` 里的下标（Popup = 1、Modal = 0）；回调按 `base_overlay_keys` 的访问顺序
/// 给出相对内容根的键（`root`、`root/0`…），换算为 `parent_key/content_index/...` 与 `collect_overlay_declarations`
/// 的元素树路径一致，供内容 lowering 的 anchor 观测/trigger_focus 记录按同一键入表。
#[must_use]
pub(crate) fn nested_overlay_keys<M: Clone + 'static>(
    parent_key: &OverlayKey,
    content_index: usize,
    content: &Element<M>,
) -> VecDeque<OverlayKey> {
    let mut out = VecDeque::new();
    for relative in base_overlay_keys(content) {
        let text = relative.as_str();
        let rest = text.strip_prefix("root").unwrap_or(text);
        out.push_back(OverlayKey::new(format!(
            "{}/{}{}",
            parent_key.as_str(),
            content_index,
            rest
        )));
    }
    out
}

/// 基础树（不嵌入在其它浮层内容子树里）的浮层内容声明键（Popup 有 content / Modal；按基础 lowering 会
/// 遇到它们的顺序）。嵌套在浮层内容里的浮层内容不在此列（其内容暂不挂载/布局，声明本身仍由
/// [collect_overlay_declarations] 收集以支持父链层级与关闭连带）。
#[allow(dead_code)] // 顶层内容键（不含嵌套内容）：保留查询；运行时现用 overlay_content_keys。
#[must_use]
pub(crate) fn top_level_overlay_content_keys<M: Clone + 'static>(
    root: &Element<M>,
) -> Vec<OverlayKey> {
    let mut out = Vec::new();
    top_level_content_walk(root, "root", &mut out);
    out
}

/// 递归收集顶层浮层内容声明键（见 [top_level_overlay_content_keys]）。
fn top_level_content_walk<M: Clone + 'static>(
    element: &Element<M>,
    path: &str,
    out: &mut Vec<OverlayKey>,
) {
    let any = element.node().as_any();
    if let Some(node) = any.downcast_ref::<PopupNode<M>>() {
        if node.content().is_some() {
            out.push(OverlayKey::new(path));
        }
        top_level_content_walk(node.trigger(), &format!("{path}/0"), out);
        return;
    }
    if let Some(node) = any.downcast_ref::<TooltipNode<M>>() {
        top_level_content_walk(node.trigger(), &format!("{path}/0"), out);
        return;
    }
    if any.downcast_ref::<ModalNode<M>>().is_some() {
        out.push(OverlayKey::new(path));
        return;
    }
    if any.downcast_ref::<ToastHostNode<M>>().is_some() {
        return;
    }
    for (index, child) in element.node().children().iter().enumerate() {
        top_level_content_walk(child, &format!("{path}/{index}"), out);
    }
}

/// 浮层声明键对应的默认焦点作用域 id（与 OverlayFocusPolicy::scope_for 同一口径：overlay:<key>）。
///
/// 浮层内容 lowering 用它作为内容内交互目标的作用域，打开时 OverlayHost::show 再以同一 id 建立/打开作用域。
#[must_use]
pub(crate) fn overlay_scope_id(key: &OverlayKey) -> ScopeId {
    ScopeId::new(format!("overlay:{}", key.as_str()))
}

/// 按声明键在元素树里找浮层内容元素（Popup 的 content、Modal 的 content；Tooltip/ToastHost 无元素内容 → None）。
#[must_use]
pub(crate) fn overlay_content<'a, M: Clone + 'static>(
    root: &'a Element<M>,
    key: &OverlayKey,
) -> Option<&'a Element<M>> {
    let path = key.as_str().strip_prefix("root")?;
    let mut current = root;
    for segment in path.split('/') {
        if segment.is_empty() {
            continue;
        }
        let index: usize = segment.parse().ok()?;
        current = current.node().children().get(index)?;
    }
    let any = current.node().as_any();
    if let Some(node) = any.downcast_ref::<PopupNode<M>>() {
        node.content()
    } else if let Some(node) = any.downcast_ref::<ModalNode<M>>() {
        Some(node.content())
    } else {
        None
    }
}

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
    /// 投递句柄（与模型内同一句柄；保留身份供后续语义/焦点接线）。
    #[allow(dead_code)]
    state: ToastHostState<M>,
    /// 移除回调映射。
    on_remove: Option<Rc<dyn Fn(ToastId, ToastEndReason) -> M>>,
    /// 宿主模型。
    model: ToastHostModel<M>,
}

/// 窗口级浮层接线（crate 私有纯逻辑状态机；见模块文档的帧内顺序）。
pub(crate) struct OverlayWiring<M: Clone + 'static> {
    /// 层值（来自主题快照；保留给后续层序/语义查询）。
    #[allow(dead_code)]
    layers: LayerValues,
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

impl<M: Clone + 'static> OverlayWiring<M> {
    /// 以主题、注入时钟与减少动态效果创建接线（每窗口一个；Toast 退场时长取主题 `motion.duration.fast`）。
    #[must_use]
    pub(crate) fn new(
        theme: &Theme,
        clock: Arc<dyn Clock + Send + Sync>,
        reduced_motion: ReducedMotion,
    ) -> Self {
        let layers = LayerValues::from_theme(theme);
        let insets = OverlayInsets::from_theme(theme);
        let gap = theme.snapshot().get(tokens::SPACE_2).dp();
        let exit = TransitionTokens::from_theme(theme).duration(DurationRole::Fast);
        let toast_config = ToastHostConfig::default()
            .with_exit_duration(exit)
            .with_reduced_motion(reduced_motion.is_reduced());
        Self {
            layers,
            insets,
            gap,
            host: OverlayHost::new(layers),
            slots: BTreeMap::new(),
            tooltips: BTreeMap::new(),
            tooltip_hover_prev: None,
            tooltip_focus_prev: None,
            tooltip_hover: None,
            tooltip_focus: None,
            tooltip_suppressed: None,
            toast: None,
            toast_config,
            transitions: TransitionRuntime::new(theme, clock, reduced_motion),
            overlay_tracks: [const { None }; OVERLAY_TRANSITION_SLOTS],
            toast_tracks: [const { None }; TOAST_TRANSITION_SLOTS],
            toast_exiting: BTreeSet::new(),
            announcements: Vec::new(),
            window_active: true,
            toast_rects: BTreeMap::new(),
            toast_hovered: BTreeSet::new(),
        }
    }

    /// 窗口级浮层宿主（绘制顺序/定位/命中/语义可见性查询）。
    #[must_use]
    pub(crate) fn host(&self) -> &OverlayHost {
        &self.host
    }

    /// 当前层值。
    #[must_use]
    #[allow(dead_code)]
    pub(crate) fn layers(&self) -> LayerValues {
        self.layers
    }

    /// Toast 宿主模型（尚未出现 ToastHost 节点时为 None）。
    #[must_use]
    pub(crate) fn toast_model(&self) -> Option<&ToastHostModel<M>> {
        self.toast.as_ref().map(|binding| &binding.model)
    }

    /// 当前未消费的 Toast 公告（首次进入可见堆叠；供语义/live region 接线）。
    #[must_use]
    #[allow(dead_code)]
    pub(crate) fn announcements(&self) -> &[ToastAnnouncement] {
        &self.announcements
    }

    /// 取走全部未消费的 Toast 公告。
    pub(crate) fn take_announcements(&mut self) -> Vec<ToastAnnouncement> {
        std::mem::take(&mut self.announcements)
    }

    /// 设置窗口激活状态（失活时 Toast 计时暂停）。
    #[allow(dead_code)]
    pub(crate) fn set_window_active(&mut self, active: bool) {
        self.window_active = active;
        if let Some(toast) = self.toast.as_mut() {
            toast.model.set_window_active(active);
        }
    }

    /// 窗口失焦/恢复由运行时调用；失活与恢复都影响 Toast 计时（同 [`Self::set_window_active`]）。
    #[must_use]
    pub(crate) fn window_active(&self) -> bool {
        self.window_active
    }

    /// 设置触发者/初始焦点提示（运行时在重建后按交互目标身份映射调用）。
    #[allow(dead_code)]
    pub(crate) fn set_focus_hint(&mut self, key: &OverlayKey, hint: OverlayFocusHint) {
        if let Some(slot) = self.slots.get_mut(key) {
            slot.hint = hint;
        }
    }

    /// 设置当前帧悬停/焦点所在的 Tooltip 声明键（运行时按指针命中触发者与焦点目标计算）。
    #[allow(dead_code)]
    pub(crate) fn set_tooltip_inputs(
        &mut self,
        hovered: Option<OverlayKey>,
        focused: Option<OverlayKey>,
    ) {
        self.tooltip_hover = hovered;
        self.tooltip_focus = focused;
    }

    /// 同步当前元素树的声明与锚点：登记/更新槽位、处理声明移除与父层 `open=false`。
    ///
    /// 返回需要发送的消息（声明移除时若按 AnchorLost 关闭且节点有回调）；父层主动 `open=false` 不发消息。
    /// 本方法不改 Toast 计时；调用方接着应调用 [`OverlayWiring::tick`]。
    #[allow(clippy::too_many_lines)]
    pub(crate) fn sync_declarations(
        &mut self,
        declarations: Vec<OverlayDeclaration<M>>,
        anchors: &BTreeMap<OverlayKey, Rect>,
        focus: &mut FocusModel,
    ) -> Vec<M> {
        let mut messages = Vec::new();
        let mut present: BTreeSet<OverlayKey> = BTreeSet::new();
        let all_keys: BTreeSet<OverlayKey> = declarations.iter().map(|d| d.key.clone()).collect();
        let mut toast_host: Option<ToastHostDecl<M>> = None;
        for declaration in declarations {
            let key = declaration.key;
            let parent = nearest_ancestor_key(&key, &all_keys);
            present.insert(key.clone());
            match declaration.kind {
                OverlayKind::ToastHost { state, on_remove } => {
                    if toast_host.is_none() {
                        toast_host = Some((key, state, on_remove));
                    }
                }
                kind @ OverlayKind::Tooltip { .. } => {
                    let anchor = anchors.get(&key).copied();
                    match self.slots.get_mut(&key) {
                        Some(slot) => {
                            slot.kind = kind;
                            slot.parent.clone_from(&parent);
                            slot.declared_open = false;
                            if let Some(anchor) = anchor {
                                slot.anchor = Some(anchor);
                            }
                        }
                        None => {
                            self.slots.insert(
                                key.clone(),
                                Slot {
                                    kind,
                                    declared_open: false,
                                    awaiting_reopen: false,
                                    anchor,
                                    transition: None,
                                    hint: OverlayFocusHint::default(),
                                    parent: None,
                                },
                            );
                        }
                    }
                    self.tooltips.entry(key).or_default();
                }
                kind @ (OverlayKind::Popup { .. } | OverlayKind::Modal { .. }) => {
                    let open = match &kind {
                        OverlayKind::Popup { open, .. } | OverlayKind::Modal { open, .. } => *open,
                        _ => false,
                    };
                    let anchor = anchors.get(&key).copied();
                    let was_open = self.slots.get(&key).is_some_and(|slot| slot.declared_open);
                    match self.slots.get_mut(&key) {
                        Some(slot) => {
                            slot.kind = kind;
                            slot.parent.clone_from(&parent);
                            slot.declared_open = open;
                            if !open {
                                slot.awaiting_reopen = false;
                            }
                            if let Some(anchor) = anchor {
                                slot.anchor = Some(anchor);
                            }
                        }
                        None => {
                            self.slots.insert(
                                key.clone(),
                                Slot {
                                    kind,
                                    declared_open: open,
                                    awaiting_reopen: false,
                                    anchor,
                                    transition: None,
                                    hint: OverlayFocusHint::default(),
                                    parent: None,
                                },
                            );
                        }
                    }
                    if was_open && !open {
                        // 父层把 open 置为 false：进入 Closing（不代发消息）。
                        self.close_from_parent(&key, focus, &mut messages);
                    }
                }
            }
        }
        // 声明移除：节点已卸载 → 内容不可再绘制；按 AnchorLost（默认）产生消息并立即移除条目。
        let removed: Vec<OverlayKey> = self
            .slots
            .keys()
            .filter(|key| !present.contains(*key))
            .cloned()
            .collect();
        for key in removed {
            let is_tooltip = self
                .slots
                .get(&key)
                .is_some_and(|slot| matches!(slot.kind, OverlayKind::Tooltip { .. }));
            let state = self.host.state(&key);
            if matches!(state, OverlayState::Opening | OverlayState::Open) {
                let intent = if is_tooltip {
                    None
                } else {
                    self.host.anchor_lost(&key, focus)
                };
                let intent = match intent {
                    Some(intent) => Some(intent),
                    None => self
                        .host
                        .request_dismiss(&key, DismissReason::Programmatic, focus),
                };
                if let Some(intent) = intent
                    && !is_tooltip
                {
                    messages.extend(self.dismiss_message(&key, intent.reason));
                }
            }
            self.host.finish_close(&key);
            self.release_overlay_slot(&key);
            self.slots.remove(&key);
            self.tooltips.remove(&key);
            if self.tooltip_hover_prev.as_ref() == Some(&key)
                || self.tooltip_hover.as_ref() == Some(&key)
            {
                self.tooltip_hover = None;
                self.tooltip_hover_prev = None;
            }
            if self.tooltip_focus_prev.as_ref() == Some(&key)
                || self.tooltip_focus.as_ref() == Some(&key)
            {
                self.tooltip_focus = None;
                self.tooltip_focus_prev = None;
            }
            if self.tooltip_suppressed.as_ref() == Some(&key) {
                self.tooltip_suppressed = None;
            }
        }
        // Toast 宿主绑定：首次出现时以主题解析的退场时长建立模型；消失时丢弃（区域/项在下一帧移除）。
        match toast_host {
            Some((key, state, on_remove)) => {
                let exists_same = self
                    .toast
                    .as_ref()
                    .is_some_and(|binding| binding.key == key);
                if !exists_same {
                    let model = ToastHostModel::new(state.clone(), self.toast_config);
                    self.toast = Some(ToastBinding {
                        key,
                        state,
                        on_remove,
                        model,
                    });
                    self.toast_tracks = [const { None }; TOAST_TRANSITION_SLOTS];
                    self.toast_exiting.clear();
                } else if let Some(binding) = self.toast.as_mut() {
                    binding.on_remove = on_remove;
                }
            }
            None => {
                if self.toast.take().is_some() {
                    self.toast_tracks = [const { None }; TOAST_TRANSITION_SLOTS];
                    self.toast_exiting.clear();
                }
            }
        }
        messages
    }

    /// 关闭由父层 `open=false` 触发的浮层：先关子浮层（各自发 Programmatic 消息），父浮层本身不发消息。
    fn close_from_parent(
        &mut self,
        key: &OverlayKey,
        focus: &mut FocusModel,
        messages: &mut Vec<M>,
    ) {
        let state = self.host.state(key);
        if !matches!(state, OverlayState::Opening | OverlayState::Open) {
            return;
        }
        let children = self.host.close_descendants(key, focus);
        for intent in children {
            messages.extend(self.dismiss_message(&intent.overlay, intent.reason));
            self.after_dismiss(&intent.overlay);
        }
        let intent = self
            .host
            .request_dismiss(key, DismissReason::Programmatic, focus);
        if intent.is_some() {
            self.after_dismiss(key);
        }
    }

    /// 节点回调的唯一关闭消息：`on_dismiss(reason)` 优先，否则 `on_open_change(false)`；都没有则 None。
    fn dismiss_message(&self, key: &OverlayKey, reason: DismissReason) -> Option<M> {
        let slot = self.slots.get(key)?;
        match &slot.kind {
            OverlayKind::Popup {
                on_open_change,
                on_dismiss,
                ..
            }
            | OverlayKind::Modal {
                on_open_change,
                on_dismiss,
                ..
            } => {
                if let Some(map) = on_dismiss {
                    Some(map(reason))
                } else {
                    on_open_change.as_ref().map(|map| map(false))
                }
            }
            OverlayKind::Tooltip { .. } | OverlayKind::ToastHost { .. } => None,
        }
    }

    /// 某浮层刚被关闭（Closing）：标记防重开并开始退场过渡。
    fn after_dismiss(&mut self, key: &OverlayKey) {
        if let Some(slot) = self.slots.get_mut(key)
            && slot.declared_open
        {
            slot.awaiting_reopen = true;
        }
        self.begin_exit(key);
    }

    /// 当前需要测量→定位→打开的声明键（Popup/Modal 的 open=true 且条目未开/关闭中；Visible 的 Tooltip）。
    #[must_use]
    pub(crate) fn open_requests(&self) -> Vec<OverlayKey> {
        let mut out = Vec::new();
        for (key, slot) in &self.slots {
            match &slot.kind {
                OverlayKind::Popup { .. } | OverlayKind::Modal { .. } => {
                    if slot.declared_open
                        && !slot.awaiting_reopen
                        && matches!(
                            self.host.state(key),
                            OverlayState::Closed | OverlayState::Closing
                        )
                    {
                        out.push(key.clone());
                    }
                }
                OverlayKind::Tooltip { .. } => {
                    if self.tooltips.get(key).is_some_and(TooltipState::is_visible)
                        && matches!(
                            self.host.state(key),
                            OverlayState::Closed | OverlayState::Closing
                        )
                    {
                        out.push(key.clone());
                    }
                }
                OverlayKind::ToastHost { .. } => {}
            }
        }
        out
    }

    /// 某声明的 Tooltip 文本（非 Tooltip 返回 None；运行时用于排版测量）。
    #[must_use]
    pub(crate) fn tooltip_text(&self, key: &OverlayKey) -> Option<&str> {
        match &self.slots.get(key)?.kind {
            OverlayKind::Tooltip { text } => Some(text),
            _ => None,
        }
    }

    /// 某声明的当前 Tooltip 阶段（非 Tooltip 返回 None）。
    #[must_use]
    #[allow(dead_code)]
    pub(crate) fn tooltip_phase(&self, key: &OverlayKey) -> Option<TooltipPhase> {
        self.tooltips.get(key).map(TooltipState::phase)
    }

    /// 对已测得自然尺寸的内容求最终定位：Popup 按首选位置避让/翻转/平移；Modal 居中于安全区；
    /// Tooltip 按底部居中对齐避让。缺锚点的 Popup/Tooltip 返回 None（等布局完成）。
    #[must_use]
    pub(crate) fn position_for(
        &self,
        key: &OverlayKey,
        content: Size,
        viewport: Size,
    ) -> Option<PositionResult> {
        let slot = self.slots.get(key)?;
        match &slot.kind {
            OverlayKind::Popup { placement, .. } => {
                let anchor = slot.anchor?;
                Some(place_overlay(
                    &crate::overlays::PositionRequest::new(anchor, content, viewport)
                        .insets(self.insets)
                        .gap(self.gap)
                        .placement(*placement),
                ))
            }
            OverlayKind::Modal { .. } => Some(center_in_safe_area(content, viewport, self.insets)),
            OverlayKind::Tooltip { .. } => {
                let anchor = slot.anchor?;
                Some(place_overlay(
                    &crate::overlays::PositionRequest::new(anchor, content, viewport)
                        .insets(self.insets)
                        .gap(self.gap)
                        .placement(OverlayPlacement::new(
                            OverlaySide::Bottom,
                            OverlayAlign::Center,
                        )),
                ))
            }
            OverlayKind::ToastHost { .. } => None,
        }
    }

    /// 完成打开：按声明构造选项与焦点策略，登记条目并进入 Open（首帧展示前已测量定位），开始进场过渡。
    ///
    /// 返回是否打开了条目。Popup 的 `focus_content` 决定是否移动焦点；Modal 恒为焦点陷阱；Tooltip 不抢焦点。
    pub(crate) fn complete_open(
        &mut self,
        key: &OverlayKey,
        position: PositionResult,
        trigger: OpenTrigger,
        focus: &mut FocusModel,
        now: Duration,
    ) -> bool {
        let Some(slot) = self.slots.get(key) else {
            return false;
        };
        let anchor = slot.anchor;
        let parent = slot.parent.clone();
        let options = match &slot.kind {
            OverlayKind::Popup {
                dismiss_on_outside_press,
                focus_content,
                ..
            } => {
                let mut policy = OverlayFocusPolicy::new().move_focus(*focus_content);
                if let Some(opener) = &slot.hint.opener {
                    policy = policy.opener(opener.clone());
                }
                if let Some(initial) = &slot.hint.initial {
                    policy = policy.initial(initial.clone());
                }
                let mut options = OverlayOptions::popover()
                    .dismiss_on_outside_press(*dismiss_on_outside_press)
                    .close_on_anchor_lost(true)
                    .interactive(true)
                    .focus(policy);
                if let Some(parent) = &parent {
                    options = options.parent(parent.clone());
                }
                options
            }
            OverlayKind::Modal {
                dismiss_on_escape,
                dismiss_on_outside_press,
                ..
            } => {
                let mut policy = OverlayFocusPolicy::new().trap(true);
                if let Some(opener) = &slot.hint.opener {
                    policy = policy.opener(opener.clone());
                }
                if let Some(initial) = &slot.hint.initial {
                    policy = policy.initial(initial.clone());
                }
                let mut options = OverlayOptions::modal()
                    .dismiss_on_escape(*dismiss_on_escape)
                    .dismiss_on_outside_press(*dismiss_on_outside_press)
                    .close_on_anchor_lost(false)
                    .focus(policy);
                if let Some(parent) = &parent {
                    options = options.parent(parent.clone());
                }
                options
            }
            OverlayKind::Tooltip { .. } => OverlayOptions::tooltip(),
            OverlayKind::ToastHost { .. } => return false,
        };
        let opened = self
            .host
            .open(key.clone(), options, anchor, position, trigger)
            .unwrap_or(false);
        if !opened {
            return false;
        }
        let shown = self.host.show(key, focus);
        if shown {
            self.begin_enter(key);
            self.advance_transitions(now);
        }
        shown
    }

    /// 按焦点作用域请求关闭（运行时把 `KeyCommand::DismissOverlay { scope }` 映射到这里；Esc → Escape，
    /// 非模态 Tab 离开 → Programmatic）：关闭该浮层及其子浮层并返回要发送的唯一关闭消息。
    pub(crate) fn dismiss_scope(
        &mut self,
        scope: &ScopeId,
        reason: DismissReason,
        focus: &mut FocusModel,
        now: Duration,
    ) -> Vec<M> {
        let Some(intent) = self.host.request_dismiss_for_scope(scope, reason, focus) else {
            return Vec::new();
        };
        let mut messages = Vec::new();
        let key = intent.overlay.clone();
        let children = self.host.close_descendants(&key, focus);
        for child in children {
            messages.extend(self.dismiss_message(&child.overlay, child.reason));
            self.after_dismiss(&child.overlay);
        }
        messages.extend(self.dismiss_message(&key, intent.reason));
        self.after_dismiss(&key);
        self.advance_transitions(now);
        messages
    }

    /// 指针按下：先走外部点击/锚点切换（`OverlayHost::outside_press`）；返回 Some 意图时消费本次 press 并
    /// 返回唯一关闭消息（子浮层先以 Programmatic 关闭），否则不消费（运行时继续按 `pointer_target` /
    /// 基础树路由）。同一次 press 的序列由 `press_sequence` 识别（打开那次 press 不误关）。
    pub(crate) fn outside_press(
        &mut self,
        point: Point,
        press_sequence: u64,
        focus: &mut FocusModel,
        now: Duration,
    ) -> PointerRoute<M> {
        let Some(intent) = self.host.outside_press(point, press_sequence, focus) else {
            return PointerRoute {
                consumed: false,
                messages: Vec::new(),
            };
        };
        let mut messages = Vec::new();
        let key = intent.overlay.clone();
        let children = self.host.close_descendants(&key, focus);
        for child in children {
            messages.extend(self.dismiss_message(&child.overlay, child.reason));
            self.after_dismiss(&child.overlay);
        }
        messages.extend(self.dismiss_message(&key, intent.reason));
        self.after_dismiss(&key);
        self.advance_transitions(now);
        PointerRoute {
            consumed: true,
            messages,
        }
    }

    /// Esc 隐藏当前悬停/焦点所在的 Tooltip（不产生消息、立即从宿主移除）；返回是否消费了这次 Esc。
    ///
    /// 只在没有浮层关闭意图时由运行时调用；抑制保持到指针/焦点离开该触发者，避免同一焦点立刻重弹。
    pub(crate) fn escape_tooltip(&mut self, focus: &mut FocusModel) -> bool {
        let candidate = self
            .tooltip_focus
            .clone()
            .or_else(|| self.tooltip_hover.clone());
        let Some(key) = candidate else {
            return false;
        };
        let was_active = self
            .tooltips
            .get(&key)
            .is_some_and(|state| state.phase() != TooltipPhase::Hidden)
            || self.host.state(&key) != OverlayState::Closed;
        if !was_active {
            return false;
        }
        if let Some(state) = self.tooltips.get_mut(&key) {
            state.escape();
        }
        self.tooltip_suppressed = Some(key.clone());
        let _ = self
            .host
            .request_dismiss(&key, DismissReason::Programmatic, focus);
        self.host.finish_close(&key);
        self.release_overlay_slot(&key);
        true
    }

    /// 推进一帧：过渡进度、Closing 条目退场完成移除、Tooltip 显示/隐藏、Toast 计时与事件；返回要发送的消息。
    pub(crate) fn tick(&mut self, now: Duration, focus: &mut FocusModel) -> Vec<M> {
        let mut messages = Vec::new();
        self.advance_transitions(now);
        // 1) 退场过渡完成的 Closing 条目：从宿主移除并释放槽位（无过渡轨道的条目立即移除）。
        let closing: Vec<OverlayKey> = self
            .host
            .effective_order()
            .into_iter()
            .filter(|key| self.host.state(key) == OverlayState::Closing)
            .collect();
        for key in closing {
            let done = match self.slots.get(&key).and_then(|slot| slot.transition) {
                Some(index) => matches!(
                    self.transitions.status(OVERLAY_TRACKS[index]),
                    Some(TransitionStatus::Completed | TransitionStatus::Cancelled) | None
                ),
                None => true,
            };
            if done {
                self.host.finish_close(&key);
                self.release_overlay_slot(&key);
            }
        }
        // 2) Tooltip 显示模型：hover 延迟/键盘焦点立即/离开失焦立即隐藏。
        self.tooltips_step(now, focus);
        // 3) Toast：模态状态、计时/投递、事件 → 消息/公告，及 Toast 过渡轨道。
        self.toast_step(now, &mut messages);
        messages
    }

    /// 推进 Tooltip 状态并同步宿主条目（可见才显示；不可见立即移除，不等退场）。
    fn tooltips_step(&mut self, now: Duration, focus: &mut FocusModel) {
        let keys: Vec<OverlayKey> = self.tooltips.keys().cloned().collect();
        let hovered = self.tooltip_hover.clone();
        let focused = self.tooltip_focus.clone();
        let prev_hover = self.tooltip_hover_prev.clone();
        let prev_focus = self.tooltip_focus_prev.clone();
        for key in &keys {
            let hover = hovered.as_ref() == Some(key);
            let focus_on = focused.as_ref() == Some(key);
            let was_hover = prev_hover.as_ref() == Some(key);
            let was_focus = prev_focus.as_ref() == Some(key);
            if self.tooltip_suppressed.as_ref() == Some(key) {
                if !hover && !focus_on {
                    self.tooltip_suppressed = None;
                }
            } else if let Some(state) = self.tooltips.get_mut(key) {
                if focus_on {
                    state.focus_enter();
                } else if was_focus {
                    state.focus_leave();
                    if hover {
                        state.hover_enter(now);
                    }
                } else if hover {
                    if !was_hover {
                        state.hover_enter(now);
                    }
                } else if was_hover {
                    state.hover_leave();
                }
                if state.is_pending() {
                    state.tick(now);
                }
            }
            let visible = self.tooltips.get(key).is_some_and(TooltipState::is_visible);
            if !visible && self.host.state(key) != OverlayState::Closed {
                let _ = self
                    .host
                    .request_dismiss(key, DismissReason::Programmatic, focus);
                self.host.finish_close(key);
                self.release_overlay_slot(key);
            }
        }
        self.tooltip_hover_prev = hovered;
        self.tooltip_focus_prev = focused;
    }

    /// 推进 Toast 模型并处理事件：Announce → 公告；Action → 动作消息；Removed → on_remove 消息。
    fn toast_step(&mut self, now: Duration, messages: &mut Vec<M>) {
        let modal_open = self.host.background_inert();
        let mut events: Vec<ToastHostEvent<M>> = Vec::new();
        if let Some(binding) = self.toast.as_mut() {
            events.extend(binding.model.set_modal_open(modal_open));
            events.extend(binding.model.tick(now));
        } else {
            return;
        }
        self.process_toast_events(events, messages);
    }

    /// 把 Toast 模型事件映射为消息/公告，并更新进场/退场过渡轨道（tick、动作、关闭共用）。
    fn process_toast_events(&mut self, events: Vec<ToastHostEvent<M>>, messages: &mut Vec<M>) {
        for event in events {
            match event {
                ToastHostEvent::Announce {
                    id,
                    tone,
                    live,
                    message,
                } => {
                    self.announcements.push(ToastAnnouncement {
                        id,
                        tone,
                        live,
                        message,
                    });
                }
                ToastHostEvent::Action { message, .. } => messages.push(message),
                ToastHostEvent::Removed { id, reason } => {
                    if let Some(map) = self
                        .toast
                        .as_ref()
                        .and_then(|binding| binding.on_remove.as_ref())
                    {
                        messages.push(map(id, reason));
                    }
                    self.release_toast_slot(id);
                    self.toast_exiting.remove(&id);
                }
            }
        }
        let visible = match self.toast.as_ref() {
            Some(binding) => binding.model.visible_ids(),
            None => return,
        };
        let closing = match self.toast.as_ref() {
            Some(binding) => binding.model.closing_ids(),
            None => return,
        };
        for id in &visible {
            if self.toast_track_index(*id).is_none()
                && let Some(index) = self.free_toast_slot()
            {
                self.toast_tracks[index] = Some(*id);
                self.transitions.track(
                    TOAST_TRACKS[index],
                    0.0,
                    1.0,
                    StandardTransition::ToastEnter.timing(),
                );
            }
        }
        for id in closing {
            if self.toast_exiting.contains(&id) {
                continue;
            }
            self.toast_exiting.insert(id);
            if let Some(index) = self.toast_track_index(id) {
                self.transitions.retarget(
                    TOAST_TRACKS[index],
                    0.0,
                    StandardTransition::ToastExit.timing(),
                );
            }
        }
    }

    /// 激活某条可见 Toast 的动作（适配层按钮点击/键盘 Enter/Space）：返回动作消息一次，并按 ActionTriggered 结束。
    pub(crate) fn activate_toast_action(&mut self, id: ToastId, now: Duration) -> Vec<M> {
        let events = match self.toast.as_mut() {
            Some(binding) => binding.model.activate_action(id),
            None => return Vec::new(),
        };
        let mut messages = Vec::new();
        self.process_toast_events(events, &mut messages);
        self.advance_transitions(now);
        messages
    }

    /// 用户关闭某条可见 Toast（关闭按钮，或焦点在 Toast 内时按 Esc）：按 Dismissed 结束，不触发动作。
    pub(crate) fn dismiss_toast(&mut self, id: ToastId, now: Duration) -> Vec<M> {
        let events = match self.toast.as_mut() {
            Some(binding) => binding.model.dismiss(id),
            None => return Vec::new(),
        };
        let mut messages = Vec::new();
        self.process_toast_events(events, &mut messages);
        self.advance_transitions(now);
        messages
    }

    /// 推进过渡运行器到时刻 now（并丢弃完成事件；状态由各轨道值/状态查询）。
    fn advance_transitions(&mut self, now: Duration) {
        self.transitions.tick(now);
        let _ = self.transitions.poll_completed();
    }

    /// 某浮层当前过渡进度（0..=1；无轨道/已完成/减少动态效果为 1）。
    #[must_use]
    pub(crate) fn overlay_progress(&self, key: &OverlayKey) -> f32 {
        match self.slots.get(key).and_then(|slot| slot.transition) {
            Some(index) => self
                .transitions
                .value(OVERLAY_TRACKS[index])
                .map_or(1.0, |value| value.clamp(0.0, 1.0) as f32),
            None => 1.0,
        }
    }

    /// 浮层进/退场位移（dp）：进度 1 为 0；未完成时向下偏移（最多 `OVERLAY_OFFSET_DP`）。
    #[must_use]
    pub(crate) fn overlay_offset(&self, key: &OverlayKey) -> Point {
        let progress = f64::from(self.overlay_progress(key));
        Point::new(0.0, (1.0 - progress) * OVERLAY_OFFSET_DP)
    }

    /// 某 Toast 当前过渡进度（0..=1；无轨道为 1，退场无轨道为 0）。
    #[must_use]
    pub(crate) fn toast_progress(&self, id: ToastId) -> f32 {
        match self.toast_track_index(id) {
            Some(index) => self
                .transitions
                .value(TOAST_TRACKS[index])
                .map_or(1.0, |value| value.clamp(0.0, 1.0) as f32),
            None => {
                if self.toast_exiting.contains(&id) {
                    0.0
                } else {
                    1.0
                }
            }
        }
    }

    /// Toast 进/退场位移（dp）：进度 1 为 0；进场从锚角方向滑入（向下偏移最多 `TOAST_OFFSET_DP`）。
    #[must_use]
    pub(crate) fn toast_offset(&self, id: ToastId) -> Point {
        let progress = f64::from(self.toast_progress(id));
        Point::new(0.0, (1.0 - progress) * TOAST_OFFSET_DP)
    }

    /// 下一次需要 tick 的最早时刻（过渡结束、Tooltip 显示截止、Toast 超时/退场/待处理投递的最小值）。
    #[must_use]
    pub(crate) fn next_deadline(&self) -> Option<Duration> {
        let mut deadline = self.transitions.next_deadline();
        for state in self.tooltips.values() {
            if let Some(deadline_at) = state.next_deadline() {
                deadline = Some(match deadline {
                    Some(current) => current.min(deadline_at),
                    None => deadline_at,
                });
            }
        }
        if let Some(binding) = &self.toast
            && let Some(toast_at) = binding.model.next_deadline()
        {
            deadline = Some(match deadline {
                Some(current) => current.min(toast_at),
                None => toast_at,
            });
        }
        deadline
    }

    /// 是否有运行中的浮层/Tooltip/Toast 过渡（进度逐帧插值）：供运行时在过渡期间按帧节奏请求下一帧；
    /// 纯等待类截止时间（Tooltip 延迟、Toast 超时）不算连续动画，不请求中间帧。
    #[must_use]
    pub(crate) fn has_running_transitions(&self) -> bool {
        !self.transitions.is_idle()
    }

    /// 确保 Toast 区域条目与当前视口同步（每帧调用；有 ToastHost 时登记 `toast` 区域条目，否则移除）。
    pub(crate) fn ensure_toast_region(&mut self, viewport: Size, focus: &mut FocusModel) {
        let key = OverlayKey::new(TOAST_REGION_KEY);
        if self.toast.is_none() {
            if self.host.state(&key) != OverlayState::Closed {
                let _ = self
                    .host
                    .request_dismiss(&key, DismissReason::Programmatic, focus);
                self.host.finish_close(&key);
            }
            return;
        }
        let safe = safe_rect(viewport, self.insets);
        let position = PositionResult {
            rect: safe,
            side: OverlaySide::Bottom,
            align: OverlayAlign::End,
            flipped: false,
            shifted: false,
            max_size: safe.size,
            visible_area: safe.size.width * safe.size.height,
        };
        if self.host.state(&key) == OverlayState::Closed {
            if self
                .host
                .open(
                    key.clone(),
                    OverlayOptions::toast().interactive(false),
                    None,
                    position,
                    OpenTrigger::Programmatic,
                )
                .is_ok()
            {
                self.host.show(&key, focus);
            }
        } else {
            let _ = self.host.reposition(&key, None, position);
        }
    }

    /// 把当前可见 Toast 的矩形镜像到浮层宿主（每帧在量好 Toast 尺寸/布局后调用）：可交互 Toast 条目接收指针，
    /// 模态打开时一律非交互（交互式 Toast 由 ToastHostModel 暂缓）；离开可见的条目立即移除并归还焦点作用域。
    pub(crate) fn sync_toast_items(&mut self, rects: &[(ToastId, Rect)], focus: &mut FocusModel) {
        let modal_open = self.host.background_inert();
        // 记录可见 Toast 矩形；保留模型里仍存活的 Closing 项旧矩形（退场绘制沿用），移除已结束项。
        let live_ids: BTreeSet<ToastId> = match &self.toast {
            Some(binding) => binding
                .model
                .visible_ids()
                .into_iter()
                .chain(binding.model.closing_ids())
                .collect(),
            None => BTreeSet::new(),
        };
        self.toast_rects.retain(|id, _| live_ids.contains(id));
        for (id, rect) in rects {
            self.toast_rects.insert(*id, *rect);
        }
        let visible_ids: BTreeSet<ToastId> = match &self.toast {
            Some(binding) => binding.model.visible_ids().into_iter().collect(),
            None => BTreeSet::new(),
        };
        let stale: Vec<ToastId> = self
            .toast_hovered
            .iter()
            .filter(|id| !visible_ids.contains(*id))
            .copied()
            .collect();
        for id in stale {
            self.toast_hovered.remove(&id);
            if let Some(binding) = self.toast.as_mut() {
                binding.model.set_hovered(id, false);
            }
        }
        let mut items: Vec<(ToastId, Rect, bool)> = Vec::new();
        if let Some(binding) = &self.toast {
            for (id, rect) in rects {
                if let Some(info) = binding.model.toast(*id)
                    && info.status == ToastStatus::Visible
                {
                    items.push((*id, *rect, info.interactive));
                }
            }
        }
        let existing: Vec<(OverlayKey, ToastId)> = self
            .host
            .effective_order()
            .into_iter()
            .filter_map(|key| parse_toast_item_key(&key).map(|id| (key, id)))
            .collect();
        for (key, id) in existing {
            if !items.iter().any(|(candidate, _, _)| *candidate == id) {
                let _ = self
                    .host
                    .request_dismiss(&key, DismissReason::Programmatic, focus);
                self.host.finish_close(&key);
            }
        }
        let region = OverlayKey::new(TOAST_REGION_KEY);
        for (id, rect, interactive) in items {
            let key = toast_item_key(id);
            let position = PositionResult {
                rect,
                side: OverlaySide::Bottom,
                align: OverlayAlign::End,
                flipped: false,
                shifted: false,
                max_size: rect.size,
                visible_area: rect.size.width * rect.size.height,
            };
            let input = interactive && !modal_open;
            if self.host.state(&key) == OverlayState::Closed {
                let options = OverlayOptions::toast()
                    .parent(region.clone())
                    .interactive(input);
                if self
                    .host
                    .open(
                        key.clone(),
                        options,
                        None,
                        position,
                        OpenTrigger::Programmatic,
                    )
                    .is_ok()
                {
                    self.host.show(&key, focus);
                }
            } else {
                let _ = self.host.reposition(&key, None, position);
                let _ = self.host.set_interactive(&key, input);
            }
        }
    }

    /// 当前窗口可见 Toast 的堆叠矩形（纯函数；见 [`layout_toast_stack`]）。
    #[must_use]
    pub(crate) fn layout_toasts(
        &self,
        sizes: &BTreeMap<ToastId, Size>,
        viewport: Size,
    ) -> Vec<(ToastId, Rect)> {
        let Some(binding) = &self.toast else {
            return Vec::new();
        };
        layout_toast_stack(&binding.model.visible_ids(), sizes, viewport, self.insets)
    }

    /// 设置某条 Toast 的键盘焦点状态（焦点在它的动作/关闭按钮上时暂停计时；非 Visible/不存在为无操作）。
    pub(crate) fn set_toast_focused(&mut self, id: ToastId, focused: bool) {
        if let Some(binding) = self.toast.as_mut() {
            let _ = binding.model.set_focused(id, focused);
        }
    }

    /// 某 Toast 的只读快照（转发宿主模型；不存在为 None）。
    #[must_use]
    pub(crate) fn toast_info(&self, id: ToastId) -> Option<ToastInfo> {
        self.toast
            .as_ref()
            .and_then(|binding| binding.model.toast(id))
    }

    /// 某 Popup/Modal 声明的父层 `open` 当前值（声明未出现/非 Popup/Modal 为 false）。
    /// 运行时据此决定浮层内容内的交互目标是否激活（未打开的浮层内容不进入焦点顺序/命中/状态层）。
    #[must_use]
    pub(crate) fn declaration_open(&self, key: &OverlayKey) -> bool {
        self.slots.get(key).is_some_and(|slot| slot.declared_open)
    }

    /// 某声明是否为模态（Modal；用于内容测量/绘制时选择覆盖层表面与内边距）。
    #[must_use]
    #[allow(dead_code)] // 适配层改用运行时浮层场景后不再直接测量内容；保留查询接口。
    pub(crate) fn declaration_modal(&self, key: &OverlayKey) -> bool {
        matches!(
            self.slots.get(key).map(|slot| &slot.kind),
            Some(OverlayKind::Modal { .. })
        )
    }

    /// 视口安全区尺寸（Popup/Modal 内容测量与安全区布局的最大宽高）。
    #[must_use]
    pub(crate) fn safe_size(&self, viewport: Size) -> Size {
        safe_rect(viewport, self.insets).size
    }

    /// 某 Toast 最近一次布局的矩形（窗口坐标 dp；不存在为 None）。
    #[must_use]
    pub(crate) fn toast_rect(&self, id: ToastId) -> Option<Rect> {
        self.toast_rects.get(&id).copied()
    }

    /// 指针点落在哪条可见 Toast 的哪一部分（关闭/动作按钮命中优先于表面）。
    #[must_use]
    pub(crate) fn toast_hit(&self, point: Point) -> Option<ToastHit> {
        let mut surface: Option<ToastId> = None;
        for (id, rect) in &self.toast_rects {
            let Some(info) = self.toast_info(*id) else {
                continue;
            };
            if info.status != ToastStatus::Visible || !rect.contains(point) {
                continue;
            }
            if toast_close_rect(*rect, &info).is_some_and(|close| close.contains(point)) {
                return Some(ToastHit::Close(*id));
            }
            if toast_action_rect(*rect, &info).is_some_and(|action| action.contains(point)) {
                return Some(ToastHit::Action(*id));
            }
            surface = Some(*id);
        }
        surface.map(ToastHit::Surface)
    }

    /// 指针点处悬停的 Tooltip 声明键：触发者锚点包含该点、且当前没有模态遮挡（有模态时只允许落在可交互
    /// 浮层内容/Toast 表面上的点，即模态内容里的触发者）。
    #[must_use]
    pub(crate) fn hovered_tooltip_at(&self, point: Point) -> Option<OverlayKey> {
        let modal_open = self.host.background_inert();
        if modal_open && self.host.pointer_target(point).is_none() {
            return None;
        }
        let mut found: Option<OverlayKey> = None;
        for (key, slot) in &self.slots {
            if !matches!(slot.kind, OverlayKind::Tooltip { .. }) {
                continue;
            }
            if self
                .tooltips
                .get(key)
                .is_some_and(|state| state.phase() != TooltipPhase::Hidden)
                || self.host.state(key) != OverlayState::Closed
            {
                if slot.anchor.is_some_and(|anchor| anchor.contains(point)) {
                    found = Some(key.clone());
                }
            } else if slot.anchor.is_some_and(|anchor| anchor.contains(point)) {
                found = Some(key.clone());
            }
        }
        found
    }

    /// 指针位置变化（带时钟）：先在旧悬停状态下把计时推进到 `now`（结清到此刻的经过时长），再切换悬停输入；
    /// 返回要发送的消息（可能没有）。否则冻结时钟下长时间悬停后离开会把整段停驻时间算进倒计时。
    pub(crate) fn pointer_hover_at(
        &mut self,
        now: Duration,
        point: Option<Point>,
        focus: &mut FocusModel,
    ) -> (bool, Vec<M>) {
        let messages = self.tick(now, focus);
        let changed = self.pointer_hover(point);
        (changed, messages)
    }

    /// 窗口激活状态变化（带时钟）：先在旧状态下把计时推进到 `now`，再切换窗口激活（失活暂停/恢复继续）；
    /// 返回要发送的消息（可能没有）。
    pub(crate) fn set_window_active_at(
        &mut self,
        active: bool,
        now: Duration,
        focus: &mut FocusModel,
    ) -> Vec<M> {
        let messages = self.tick(now, focus);
        self.window_active = active;
        messages
    }

    /// 指针位置变化（移动/离开）：更新 Tooltip 悬停输入与 Toast 悬停（暂停计时）；返回是否需要重绘/帧。
    pub(crate) fn pointer_hover(&mut self, point: Option<Point>) -> bool {
        let mut changed = false;
        let hovered_tip = point.and_then(|point| self.hovered_tooltip_at(point));
        if hovered_tip != self.tooltip_hover {
            self.tooltip_hover = hovered_tip;
            changed = true;
        }
        let hovered: BTreeSet<ToastId> = match point {
            Some(point) => self
                .toast_rects
                .iter()
                .filter(|(id, rect)| {
                    rect.contains(point)
                        && self
                            .toast_info(**id)
                            .is_some_and(|info| info.status == ToastStatus::Visible)
                })
                .map(|(id, _)| *id)
                .collect(),
            None => BTreeSet::new(),
        };
        if hovered != self.toast_hovered {
            let exiting: Vec<ToastId> = self.toast_hovered.difference(&hovered).copied().collect();
            let entering: Vec<ToastId> = hovered.difference(&self.toast_hovered).copied().collect();
            for id in exiting {
                if let Some(binding) = self.toast.as_mut() {
                    binding.model.set_hovered(id, false);
                }
            }
            for id in entering {
                if let Some(binding) = self.toast.as_mut() {
                    binding.model.set_hovered(id, true);
                }
            }
            self.toast_hovered = hovered;
            changed = true;
        }
        changed
    }

    /// 分配浮层过渡槽位（空槽；没有则 None）。
    fn free_overlay_slot(&self) -> Option<usize> {
        self.overlay_tracks.iter().position(Option::is_none)
    }

    /// 开始/重启进场过渡（0 → 1）。
    fn begin_enter(&mut self, key: &OverlayKey) {
        let existing = self.slots.get(key).and_then(|slot| slot.transition);
        let timing = StandardTransition::OverlayEnter.timing();
        if let Some(index) = existing {
            self.transitions
                .track(OVERLAY_TRACKS[index], 0.0, 1.0, timing);
            return;
        }
        if let Some(index) = self.free_overlay_slot() {
            if let Some(slot) = self.slots.get_mut(key) {
                slot.transition = Some(index);
            }
            self.overlay_tracks[index] = Some(key.clone());
            self.transitions
                .track(OVERLAY_TRACKS[index], 0.0, 1.0, timing);
        }
    }

    /// 开始退场过渡（重定向到 0；无槽位时退化：由 tick 在无过渡时立即移除）。
    fn begin_exit(&mut self, key: &OverlayKey) {
        let timing = StandardTransition::OverlayExit.timing();
        let existing = self.slots.get(key).and_then(|slot| slot.transition);
        if let Some(index) = existing {
            self.transitions
                .retarget(OVERLAY_TRACKS[index], 0.0, timing);
            return;
        }
        if let Some(index) = self.free_overlay_slot() {
            if let Some(slot) = self.slots.get_mut(key) {
                slot.transition = Some(index);
            }
            self.overlay_tracks[index] = Some(key.clone());
            self.transitions
                .track(OVERLAY_TRACKS[index], 0.0, 0.0, timing);
        }
    }

    /// 释放浮层过渡槽位（取消轨道并清空占用）。
    fn release_overlay_slot(&mut self, key: &OverlayKey) {
        let index = self
            .slots
            .get_mut(key)
            .and_then(|slot| slot.transition.take());
        if let Some(index) = index {
            let _ = self.transitions.cancel(OVERLAY_TRACKS[index]);
            self.overlay_tracks[index] = None;
        }
    }

    /// Toast 过渡槽位下标（无则 None）。
    fn toast_track_index(&self, id: ToastId) -> Option<usize> {
        self.toast_tracks
            .iter()
            .position(|candidate| *candidate == Some(id))
    }

    /// 分配 Toast 过渡槽位。
    fn free_toast_slot(&self) -> Option<usize> {
        self.toast_tracks.iter().position(Option::is_none)
    }

    /// 释放某 Toast 的过渡槽位。
    fn release_toast_slot(&mut self, id: ToastId) {
        if let Some(index) = self.toast_track_index(id) {
            let _ = self.transitions.cancel(TOAST_TRACKS[index]);
            self.toast_tracks[index] = None;
        }
    }
}

/// 指针落在 Toast 的哪一部分（适配层/运行时按此分发动作激活、关闭与表面悬停）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToastHit {
    /// Toast 表面（非按钮；不关闭，仅悬停暂停计时）。
    Surface(ToastId),
    /// 动作按钮（激活动作一次并按 ActionTriggered 结束）。
    Action(ToastId),
    /// 关闭按钮（Dismissed）。
    Close(ToastId),
}

/// Toast 区域条目的保留键（供查询/绘制跳过或命中）。
#[must_use]
pub(crate) fn toast_region_key() -> OverlayKey {
    OverlayKey::new(TOAST_REGION_KEY)
}

/// Toast 项在浮层宿主里的键（以 `toast-item:<数值>` 表示）。
#[must_use]
pub(crate) fn toast_item_key(id: ToastId) -> OverlayKey {
    OverlayKey::new(format!("toast-item:{}", id.value()))
}

/// 从 Toast 项键解析身份（非 Toast 项键返回 None）。
#[must_use]
pub(crate) fn parse_toast_item_key(key: &OverlayKey) -> Option<ToastId> {
    key.as_str()
        .strip_prefix("toast-item:")
        .and_then(|value| value.parse::<u64>().ok())
        .map(ToastId::new)
}

/// 视口安全区（四边缩进、非负；与 overlays 定位模型同一规则）。
fn safe_rect(viewport: Size, insets: OverlayInsets) -> Rect {
    let width = if viewport.width.is_finite() {
        viewport.width.max(0.0)
    } else {
        0.0
    };
    let height = if viewport.height.is_finite() {
        viewport.height.max(0.0)
    } else {
        0.0
    };
    let left = insets.left.min(width).max(0.0);
    let right = insets.right.min(width - left).max(0.0);
    let top = insets.top.min(height).max(0.0);
    let bottom = insets.bottom.min(height - top).max(0.0);
    Rect::new(left, top, width - left - right, height - top - bottom)
}

/// 模态内容在安全区内居中（宽高先限制到安全区；用于没有触发者锚点的 Modal）。
#[must_use]
pub(crate) fn center_in_safe_area(
    size: Size,
    viewport: Size,
    insets: OverlayInsets,
) -> PositionResult {
    let safe = safe_rect(viewport, insets);
    let width = if size.width.is_finite() {
        size.width.max(0.0)
    } else {
        0.0
    }
    .min(safe.size.width);
    let height = if size.height.is_finite() {
        size.height.max(0.0)
    } else {
        0.0
    }
    .min(safe.size.height);
    let x = safe.origin.x + (safe.size.width - width) / 2.0;
    let y = safe.origin.y + (safe.size.height - height) / 2.0;
    PositionResult {
        rect: Rect::new(x, y, width, height),
        side: OverlaySide::Bottom,
        align: OverlayAlign::Center,
        flipped: false,
        shifted: false,
        max_size: safe.size,
        visible_area: width * height,
    }
}

/// 计算可见 Toast 的堆叠矩形（纯函数）：底部末端（bottom-end）锚角；最新的一条最靠近锚角，较早的依次向上；
/// 视觉自上而下为最早→最新；宽 Hug 受 `TOAST_MAX_WIDTH_DP` 与安全区宽度约束；高受安全区约束；相邻间距
/// `TOAST_STACK_GAP_DP`；可用高度装不下时从最新一条起只放能放下的（减少可见条数，不出视口）。
#[must_use]
pub(crate) fn layout_toast_stack(
    visible: &[ToastId],
    sizes: &BTreeMap<ToastId, Size>,
    viewport: Size,
    insets: OverlayInsets,
) -> Vec<(ToastId, Rect)> {
    let safe = safe_rect(viewport, insets);
    if safe.size.width <= 0.0 || safe.size.height <= 0.0 {
        return Vec::new();
    }
    let mut placed = Vec::new();
    let mut cursor_bottom = safe.bottom();
    for id in visible.iter().rev() {
        let Some(size) = sizes.get(id) else {
            continue;
        };
        let width = if size.width.is_finite() {
            size.width.max(0.0)
        } else {
            0.0
        }
        .min(TOAST_MAX_WIDTH_DP)
        .min(safe.size.width);
        let height = if size.height.is_finite() {
            size.height.max(0.0)
        } else {
            0.0
        }
        .min(safe.size.height);
        let top = cursor_bottom - height;
        if top < safe.origin.y && !placed.is_empty() {
            break;
        }
        let top = top.max(safe.origin.y);
        let x = safe.right() - width;
        placed.push((*id, Rect::new(x, top, width, height)));
        cursor_bottom = top - TOAST_STACK_GAP_DP;
        if cursor_bottom <= safe.origin.y {
            break;
        }
    }
    placed.reverse();
    placed
}
/// Toast 表面内边距（dp；space.4 = 12dp；与适配层绘制同一口径）。
pub(crate) const TOAST_PADDING_DP: f64 = 12.0;
/// Toast 动作按钮高度（dp）。
pub(crate) const TOAST_ACTION_HEIGHT_DP: f64 = 28.0;
/// Toast 动作按钮宽度（dp）。
pub(crate) const TOAST_ACTION_WIDTH_DP: f64 = 64.0;
/// Toast 关闭按钮边长（dp）。
pub(crate) const TOAST_CLOSE_SIZE_DP: f64 = 24.0;

/// Toast 动作按钮的命中矩形（窗口坐标；无动作返回 None）。与适配层绘制使用同一布局口径：
/// 底部左侧、内边距内、宽 64dp 高 28dp。
#[must_use]
pub(crate) fn toast_action_rect(rect: Rect, info: &ToastInfo) -> Option<Rect> {
    info.action_label.as_ref()?;
    Some(Rect::new(
        rect.origin.x + TOAST_PADDING_DP,
        rect.bottom() - TOAST_PADDING_DP - TOAST_ACTION_HEIGHT_DP,
        TOAST_ACTION_WIDTH_DP,
        TOAST_ACTION_HEIGHT_DP,
    ))
}

/// Toast 关闭按钮的命中矩形（右上角、内边距内、24dp 方形；不可关闭返回 None）。
#[must_use]
pub(crate) fn toast_close_rect(rect: Rect, info: &ToastInfo) -> Option<Rect> {
    if !info.dismissible {
        return None;
    }
    Some(Rect::new(
        rect.right() - TOAST_PADDING_DP - TOAST_CLOSE_SIZE_DP,
        rect.origin.y + TOAST_PADDING_DP,
        TOAST_CLOSE_SIZE_DP,
        TOAST_CLOSE_SIZE_DP,
    ))
}

/// 最近祖先浮层键：声明键按路径分层（`root/0/0` 的祖先键依次是 `root/0`、`root`）；返回集合中最长的
/// 真前缀键（嵌套在父浮层内容子树里的子浮层据此继承父链层级与关闭连带）。
fn nearest_ancestor_key(key: &OverlayKey, all: &BTreeSet<OverlayKey>) -> Option<OverlayKey> {
    let mut path = key.as_str();
    while let Some(position) = path.rfind('/') {
        path = &path[..position];
        if path.is_empty() {
            break;
        }
        let candidate = OverlayKey::new(path);
        if all.contains(&candidate) {
            return Some(candidate);
        }
    }
    None
}

/// 基础布局 lowering 中会遇到的浮层声明键（与 `collect_overlay_declarations` 同一路径规则，但跳过浮层内容
/// 子树：Popup/Tooltip 只走触发者，Modal/ToastHost 不进入内容）。顺序即基础 lowering 遇到浮层节点的顺序。
///
/// 限制：`Adaptive` 只 lowering 选中方案，未选中方案里的浮层声明会让键队列与 lowering 相遇顺序错位；
/// 浮层应放在 Adaptive 方案之外（页面级浮层）或各方案同构位置。
#[must_use]
pub(crate) fn base_overlay_keys<M: Clone + 'static>(root: &Element<M>) -> VecDeque<OverlayKey> {
    let mut out = VecDeque::new();
    base_overlay_keys_walk(root, "root", &mut out);
    out
}

/// 递归收集基础 lowering 顺序的浮层键（见 [`base_overlay_keys`]）。
fn base_overlay_keys_walk<M: Clone + 'static>(
    element: &Element<M>,
    path: &str,
    out: &mut VecDeque<OverlayKey>,
) {
    let any = element.node().as_any();
    if let Some(node) = any.downcast_ref::<PopupNode<M>>() {
        out.push_back(OverlayKey::new(path));
        base_overlay_keys_walk(node.trigger(), &format!("{path}/0"), out);
        return;
    }
    if let Some(node) = any.downcast_ref::<TooltipNode<M>>() {
        out.push_back(OverlayKey::new(path));
        base_overlay_keys_walk(node.trigger(), &format!("{path}/0"), out);
        return;
    }
    if any.downcast_ref::<ModalNode<M>>().is_some()
        || any.downcast_ref::<ToastHostNode<M>>().is_some()
    {
        out.push_back(OverlayKey::new(path));
        return;
    }
    for (index, child) in element.node().children().iter().enumerate() {
        base_overlay_keys_walk(child, &format!("{path}/{index}"), out);
    }
}

/// 触发者锚点观测布局：单子项透明包装，把子项最终 border box（窗口坐标 dp）写入共享槽。
///
/// 不改变测量/排布结果（measure/arrange 与默认显式单子项布局等价），只在 arrange 时记录子项几何；重复布局
/// 以最后一次为准。ChildLayout 要求 Send+Sync，记录槽用 Arc<Mutex<Option<Rect>>>。
struct AnchorProbe {
    anchor: Arc<Mutex<Option<Rect>>>,
}

impl ChildLayout for AnchorProbe {
    fn measure(
        &self,
        children: &[GelvBox],
        content: Constraints,
        ctx: &LayoutContext<'_>,
    ) -> ChildMeasure {
        let Some(child) = children.first() else {
            return ChildMeasure {
                size: Size::default(),
                baseline: None,
                intrinsic: IntrinsicSize::default(),
                overflow: Overflow::default(),
            };
        };
        let constraints = Constraints {
            min_width: 0.0,
            max_width: content.available_width,
            min_height: 0.0,
            max_height: content.available_height,
            available_width: content.available_width,
            available_height: content.available_height,
        };
        let measured = box_model::measure_box(child, constraints, ctx);
        ChildMeasure {
            size: Size::new(measured.size.width, measured.size.height),
            baseline: measured.has_baseline.then_some(measured.baseline),
            intrinsic: measured.intrinsic,
            overflow: measured.overflow,
        }
    }

    fn arrange(
        &self,
        children: &[GelvBox],
        content_box: Rect,
        inherited_clip: Option<Rect>,
        ctx: &LayoutContext<'_>,
    ) -> Vec<LaidOutBox> {
        let Some(child) = children.first() else {
            return Vec::new();
        };
        let constraints = Constraints {
            min_width: 0.0,
            max_width: content_box.size.width,
            min_height: 0.0,
            max_height: content_box.size.height,
            available_width: content_box.size.width,
            available_height: content_box.size.height,
        };
        let measured = box_model::measure_box(child, constraints, ctx);
        let child_rect = Rect::new(
            content_box.origin.x,
            content_box.origin.y,
            measured.size.width,
            measured.size.height,
        );
        let laid = box_model::arrange_box(child, child_rect, &measured, inherited_clip, ctx);
        if let Ok(mut guard) = self.anchor.lock() {
            *guard = Some(laid.geometry.border_box);
        }
        vec![laid]
    }
}

/// 把触发者 Box 用 [`AnchorProbe`] 包住并登记观测槽（键 → 锚点）：尺寸规则沿用子项，布局等价于子项本身。
pub(crate) fn wrap_overlay_anchor(
    key: Option<OverlayKey>,
    child: GelvBox,
    anchors: &mut BTreeMap<OverlayKey, Arc<Mutex<Option<Rect>>>>,
) -> GelvBox {
    let Some(key) = key else {
        return child;
    };
    let anchor: Arc<Mutex<Option<Rect>>> = Arc::new(Mutex::new(None));
    anchors.insert(key, Arc::clone(&anchor));
    let mut marker = GelvBox::new();
    marker.width = child.width;
    marker.height = child.height;
    marker.layout = Some(Arc::new(AnchorProbe { anchor }));
    marker.children = vec![child];
    marker
}

/// 从观测槽收集已记录的锚点（键 → 窗口坐标矩形 dp；仅在布局完成后读取有效）。
#[must_use]
pub(crate) fn collect_overlay_anchors(
    probes: &BTreeMap<OverlayKey, Arc<Mutex<Option<Rect>>>>,
) -> BTreeMap<OverlayKey, Rect> {
    probes
        .iter()
        .filter_map(|(key, probe)| {
            probe
                .lock()
                .ok()
                .and_then(|guard| *guard)
                .map(|rect| (key.clone(), rect))
        })
        .collect()
}

/// Modal/ToastHost 在基础布局里的占位 Box：零尺寸、出流（不占据流内空间、不参与内容尺寸/基线）。
/// 浮层内容由窗口级浮层宿主层单独测量/绘制，不参与基础布局。
#[must_use]
pub(crate) fn overlay_placeholder_box() -> GelvBox {
    GelvBox::new()
        .width(SizeRule::fixed(crate::tokens::SPACE_0))
        .height(SizeRule::fixed(crate::tokens::SPACE_0))
        .out_of_flow(crate::tokens::SPACE_0, crate::tokens::SPACE_0)
}

/// 浮层内容 lowering hook（适配层 `adapter/overlays` 降低浮层内容子树时用）：Popup/Tooltip 降为其触发者，
/// Modal/ToastHost 降为零尺寸占位；其他节点交回默认 lowering（内容里的交互节点需运行时 `RuntimeHook`，
/// 当前内容 lowering 不支持，会报「未知节点类别」）。基础布局由运行时 `RuntimeHook` 统一处理浮层节点。
#[allow(dead_code)] // 内容 lowering 已由运行时 RuntimeHook 接管；保留适配层宽松 hook 供直接内容布局/测试复用。
pub(crate) struct OverlayLowerHook<'a> {
    /// 文本叶工厂（递归 lowering 触发者/内容时复用）。
    factory: Option<&'a TextLeafFactory>,
}

#[allow(dead_code)]
impl<'a> OverlayLowerHook<'a> {
    /// 宽松 hook（内容子树 lowering：嵌套浮层按触发者/占位规则降低，不记录锚点）。
    #[must_use]
    pub(crate) fn permissive(factory: Option<&'a TextLeafFactory>) -> Self {
        Self { factory }
    }

    /// 把触发者按同一 hook 递归 lower 成 Box（触发者内容视为浮层节点的内容子树，身份路径加 `Content`）。
    fn lower_child<M: Clone + 'static>(
        &mut self,
        child: &Element<M>,
        box_path: &[usize],
        access: &[LowerStep],
    ) -> Result<GelvBox, UiError> {
        let factory = self.factory.cloned();
        let mut child_access = access.to_vec();
        child_access.push(LowerStep::Content);
        layout::lower_element_at(child, factory.as_ref(), box_path, &child_access, self)
    }
}

#[allow(dead_code)]
impl<M: Clone + 'static> layout::LowerHook<M> for OverlayLowerHook<'_> {
    fn lower(
        &mut self,
        element: &Element<M>,
        box_path: &[usize],
        access: &[LowerStep],
    ) -> Result<Option<GelvBox>, UiError> {
        let any = element.node().as_any();
        if let Some(node) = any.downcast_ref::<PopupNode<M>>() {
            let child = self.lower_child(node.trigger(), box_path, access)?;
            return Ok(Some(child));
        }
        if let Some(node) = any.downcast_ref::<TooltipNode<M>>() {
            let child = self.lower_child(node.trigger(), box_path, access)?;
            return Ok(Some(child));
        }
        if any.downcast_ref::<ModalNode<M>>().is_some()
            || any.downcast_ref::<ToastHostNode<M>>().is_some()
        {
            return Ok(Some(overlay_placeholder_box()));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::assert_is_empty,
        clippy::too_many_lines,
        clippy::redundant_closure_for_method_calls,
        clippy::doc_markdown
    )] // 测试按场景集中成用例；空集合断言用 is_empty()/map 方法指针更可读。

    use super::*;
    use crate::box_model::Box as GelvBox;
    use crate::focus::{FocusCause, FocusRole, FocusTarget};
    use crate::layout::HStack;
    use crate::overlays::{Modal, Popup, ToastHost, ToastSpec, Tooltip};
    use crate::time::ManualClock;

    /// 测试消息类型。
    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Msg {
        /// on_open_change 消息。
        Open(bool),
        /// on_dismiss 消息。
        Dismiss(DismissReason),
        /// Toast 动作消息。
        Action(&'static str),
        /// Toast 移除消息。
        Removed(ToastId, ToastEndReason),
    }

    /// 仓库真实主题（Light）。
    fn test_theme() -> Theme {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
        let bundle = gelv_theme::ThemeBundle::from_theme_dir(dir, &adapter);
        Theme::prepare(&bundle, gelv_theme::ThemeProfile::Light).expect("仓库真实主题必须能准备")
    }

    /// 新建接线与可控时钟。
    fn setup(reduced: bool) -> (OverlayWiring<Msg>, Arc<ManualClock>) {
        let clock = Arc::new(ManualClock::new());
        let motion = if reduced {
            ReducedMotion::Reduced
        } else {
            ReducedMotion::Full
        };
        let wiring = OverlayWiring::new(
            &test_theme(),
            Arc::clone(&clock) as Arc<dyn Clock + Send + Sync>,
            motion,
        );
        (wiring, clock)
    }

    fn viewport() -> Size {
        Size::new(800.0, 600.0)
    }

    fn anchors(pairs: &[(&str, Rect)]) -> BTreeMap<OverlayKey, Rect> {
        pairs
            .iter()
            .map(|(key, rect)| (OverlayKey::new(*key), *rect))
            .collect()
    }

    fn sync(
        wiring: &mut OverlayWiring<Msg>,
        root: &Element<Msg>,
        anchors: &BTreeMap<OverlayKey, Rect>,
        focus: &mut FocusModel,
    ) -> Vec<Msg> {
        wiring.sync_declarations(collect_overlay_declarations(root), anchors, focus)
    }

    /// 对当前 open_requests 给固定内容尺寸并完成打开（Popup/Modal 200x120；Tooltip 80x24）。
    fn open_pending(
        wiring: &mut OverlayWiring<Msg>,
        trigger: OpenTrigger,
        focus: &mut FocusModel,
        now: Duration,
    ) -> Vec<OverlayKey> {
        let keys = wiring.open_requests();
        for key in &keys {
            let size = if wiring.tooltip_text(key).is_some() {
                Size::new(80.0, 24.0)
            } else {
                Size::new(200.0, 120.0)
            };
            if let Some(position) = wiring.position_for(key, size, viewport()) {
                wiring.complete_open(key, position, trigger, focus, now);
            }
        }
        keys
    }

    #[test]
    fn collects_declarations_from_layout_tree_and_finds_content() {
        let root: Element<Msg> = HStack::new()
            .child(
                Popup::new(GelvBox::new())
                    .open(true)
                    .content(GelvBox::new())
                    .on_dismiss(Msg::Dismiss),
            )
            .child(
                Modal::new("标题", Popup::new(GelvBox::new()).content(GelvBox::new()))
                    .on_open_change(Msg::Open),
            )
            .child(Tooltip::new(GelvBox::new(), "提示"))
            .child(ToastHost::new(ToastHostState::<Msg>::new()).on_remove(Msg::Removed))
            .into();
        let decls = collect_overlay_declarations(&root);
        let keys: Vec<String> = decls.iter().map(|d| d.key.as_str().to_owned()).collect();
        assert_eq!(
            keys,
            vec!["root/0", "root/1", "root/1/0", "root/2", "root/3"]
        );
        assert!(matches!(
            &decls[0].kind,
            OverlayKind::Popup { open: true, .. }
        ));
        assert!(matches!(
            &decls[1].kind,
            OverlayKind::Modal {
                open: false,
                dismiss_on_escape: true,
                ..
            }
        ));
        assert!(matches!(&decls[2].kind, OverlayKind::Popup { .. }));
        assert!(matches!(&decls[3].kind, OverlayKind::Tooltip { text } if text == "提示"));
        assert!(matches!(&decls[4].kind, OverlayKind::ToastHost { .. }));

        let popup_content = overlay_content(&root, &OverlayKey::new("root/0")).expect("Popup 内容");
        assert_eq!(popup_content.node().kind(), "box");
        let modal_content = overlay_content(&root, &OverlayKey::new("root/1")).expect("Modal 内容");
        assert_eq!(modal_content.node().kind(), "popup");
        assert!(overlay_content(&root, &OverlayKey::new("root/2")).is_none());
        assert!(overlay_content(&root, &OverlayKey::new("root/3")).is_none());
        assert!(overlay_content(&root, &OverlayKey::new("root/9")).is_none());
    }

    #[test]
    fn popup_opens_after_measure_closes_by_outside_press_without_misclick() {
        let (mut wiring, clock) = setup(false);
        let mut focus = FocusModel::new();
        let root: Element<Msg> = Popup::new(GelvBox::new())
            .open(true)
            .content(GelvBox::new())
            .on_open_change(Msg::Open)
            .on_dismiss(Msg::Dismiss)
            .into();
        let key = OverlayKey::new("root");
        let anchor = anchors(&[("root", Rect::new(100.0, 100.0, 80.0, 32.0))]);
        assert!(sync(&mut wiring, &root, &anchor, &mut focus).is_empty());
        assert_eq!(wiring.host().state(&key), OverlayState::Closed);
        assert_eq!(wiring.open_requests(), vec![key.clone()]);
        let position = wiring
            .position_for(&key, Size::new(200.0, 120.0), viewport())
            .expect("Popup 定位");
        assert_eq!(position.rect, Rect::new(100.0, 136.0, 200.0, 120.0));
        // 指针打开：press 序列 5；首帧 show 后开始进场过渡。
        assert!(wiring.complete_open(
            &key,
            position,
            OpenTrigger::Pointer { press_sequence: 5 },
            &mut focus,
            Duration::ZERO
        ));
        assert_eq!(wiring.host().state(&key), OverlayState::Open);
        assert_eq!(wiring.overlay_progress(&key), 0.0);
        assert_eq!(
            wiring.overlay_offset(&key),
            Point::new(0.0, OVERLAY_OFFSET_DP)
        );
        clock.advance(Duration::from_millis(150));
        assert!(
            wiring
                .tick(Duration::from_millis(150), &mut focus)
                .is_empty()
        );
        assert_eq!(wiring.overlay_progress(&key), 1.0);
        assert_eq!(wiring.overlay_offset(&key), Point::new(0.0, 0.0));

        // 防误触：同一次 press 序列在外部不算关闭。
        let route = wiring.outside_press(
            Point::new(500.0, 500.0),
            5,
            &mut focus,
            Duration::from_millis(150),
        );
        assert!(!route.consumed && route.messages.is_empty());
        assert_eq!(wiring.host().state(&key), OverlayState::Open);

        // 新序列外部点击 → OutsidePress，只发唯一消息 on_dismiss(reason)。
        let route = wiring.outside_press(
            Point::new(500.0, 500.0),
            6,
            &mut focus,
            Duration::from_millis(150),
        );
        assert!(route.consumed);
        assert_eq!(
            route.messages,
            vec![Msg::Dismiss(DismissReason::OutsidePress)]
        );
        assert_eq!(wiring.host().state(&key), OverlayState::Closing);
        // 父层尚未更新 open 时不会自动重开。
        assert!(wiring.open_requests().is_empty());
        // 退场过渡（fast 90ms）：到点前仍 Closing，到点后移除。
        assert_eq!(wiring.next_deadline(), Some(Duration::from_millis(240)));
        clock.advance(Duration::from_millis(45));
        assert!(
            wiring
                .tick(Duration::from_millis(195), &mut focus)
                .is_empty()
        );
        assert_eq!(wiring.host().state(&key), OverlayState::Closing);
        let mid = wiring.overlay_progress(&key);
        assert!(mid > 0.0 && mid < 1.0, "退场进度应在中间：{mid}");
        clock.advance(Duration::from_millis(45));
        assert!(
            wiring
                .tick(Duration::from_millis(240), &mut focus)
                .is_empty()
        );
        assert_eq!(wiring.host().state(&key), OverlayState::Closed);

        // 父层把 open 置为 false 再置回 true：重新打开。
        let closed: Element<Msg> = Popup::new(GelvBox::new())
            .open(false)
            .content(GelvBox::new())
            .on_dismiss(Msg::Dismiss)
            .into();
        assert!(sync(&mut wiring, &closed, &anchor, &mut focus).is_empty());
        assert!(wiring.open_requests().is_empty());
        assert!(sync(&mut wiring, &root, &anchor, &mut focus).is_empty());
        assert_eq!(wiring.open_requests(), vec![key]);
    }

    #[test]
    fn popup_fallback_open_change_false_anchor_toggle_focus_content_and_escape() {
        let (mut wiring, clock) = setup(false);
        let mut focus = FocusModel::new();
        focus.register_target(FocusTarget::new("trigger").role(FocusRole::Button));
        focus.register_target(
            FocusTarget::new("item")
                .scope(ScopeId::new("overlay:root"))
                .role(FocusRole::Button),
        );
        focus
            .focus(&FocusId::new("trigger"), FocusCause::Keyboard)
            .expect("聚焦触发者");
        let root: Element<Msg> = Popup::new(GelvBox::new())
            .open(true)
            .content(GelvBox::new())
            .focus_content(true)
            .on_open_change(Msg::Open)
            .into();
        let key = OverlayKey::new("root");
        let anchor = anchors(&[("root", Rect::new(100.0, 100.0, 80.0, 32.0))]);
        sync(&mut wiring, &root, &anchor, &mut focus);
        wiring.set_focus_hint(
            &key,
            OverlayFocusHint {
                opener: Some(FocusId::new("trigger")),
                initial: None,
            },
        );
        let position = wiring
            .position_for(&key, Size::new(200.0, 120.0), viewport())
            .expect("定位");
        assert!(wiring.complete_open(
            &key,
            position,
            OpenTrigger::Keyboard,
            &mut focus,
            Duration::ZERO
        ));
        // focus_content(true)：焦点进入内容首个可聚焦成员；非模态不建陷阱。
        assert_eq!(focus.focused(), Some(&FocusId::new("item")));
        assert_eq!(focus.snapshot().modal, None);
        // 新序列点击锚点：TriggerActivated；未设 on_dismiss → 回退 on_open_change(false)。
        let route = wiring.outside_press(
            Point::new(110.0, 110.0),
            7,
            &mut focus,
            Duration::from_millis(10),
        );
        assert!(route.consumed);
        assert_eq!(route.messages, vec![Msg::Open(false)]);
        assert_eq!(
            focus.focused(),
            Some(&FocusId::new("trigger")),
            "关闭归还触发者"
        );
        assert_eq!(wiring.host().state(&key), OverlayState::Closing);

        // 再次同步 open=false（父层已关）：不发消息；等退场结束移除。
        let closed: Element<Msg> = Popup::new(GelvBox::new())
            .open(false)
            .on_open_change(Msg::Open)
            .into();
        assert!(sync(&mut wiring, &closed, &anchor, &mut focus).is_empty());
        clock.advance(Duration::from_millis(90));
        wiring.tick(Duration::from_millis(100), &mut focus);
        assert_eq!(wiring.host().state(&key), OverlayState::Closed);

        // 重新打开 → 从焦点作用域请求关闭（Esc/Programmatic）：唯一 on_open_change(false) 并归还。
        let root2: Element<Msg> = Popup::new(GelvBox::new())
            .open(true)
            .content(GelvBox::new())
            .focus_content(true)
            .on_open_change(Msg::Open)
            .into();
        sync(&mut wiring, &root2, &anchor, &mut focus);
        wiring.set_focus_hint(
            &key,
            OverlayFocusHint {
                opener: Some(FocusId::new("trigger")),
                initial: None,
            },
        );
        let position = wiring
            .position_for(&key, Size::new(200.0, 120.0), viewport())
            .expect("定位");
        assert!(wiring.complete_open(
            &key,
            position,
            OpenTrigger::Keyboard,
            &mut focus,
            Duration::from_millis(100)
        ));
        assert_eq!(focus.focused(), Some(&FocusId::new("item")));
        let scope = wiring.host().scope_for(&key).expect("作用域");
        assert_eq!(scope, ScopeId::new("overlay:root"));
        let messages = wiring.dismiss_scope(
            &scope,
            DismissReason::Programmatic,
            &mut focus,
            Duration::from_millis(100),
        );
        assert_eq!(messages, vec![Msg::Open(false)]);
        assert_eq!(focus.focused(), Some(&FocusId::new("trigger")));
        assert_eq!(wiring.host().state(&key), OverlayState::Closing);
        clock.advance(Duration::from_millis(90));
        wiring.tick(Duration::from_millis(190), &mut focus);
        assert_eq!(wiring.host().state(&key), OverlayState::Closed);
    }

    #[test]
    fn modal_centers_traps_focus_and_closes_through_scope_with_on_dismiss() {
        let (mut wiring, clock) = setup(false);
        let mut focus = FocusModel::new();
        let scope = ScopeId::new("overlay:root");
        focus.register_target(FocusTarget::new("trigger").role(FocusRole::Button));
        focus.register_target(
            FocusTarget::new("ok")
                .scope(scope.clone())
                .role(FocusRole::Button),
        );
        focus.register_target(
            FocusTarget::new("cancel")
                .scope(scope.clone())
                .role(FocusRole::Button),
        );
        focus
            .focus(&FocusId::new("trigger"), FocusCause::Keyboard)
            .expect("聚焦触发者");
        let root: Element<Msg> = Modal::new("确认", GelvBox::new())
            .open(true)
            .on_open_change(Msg::Open)
            .on_dismiss(Msg::Dismiss)
            .into();
        let key = OverlayKey::new("root");
        let empty = BTreeMap::new();
        assert!(sync(&mut wiring, &root, &empty, &mut focus).is_empty());
        wiring.set_focus_hint(
            &key,
            OverlayFocusHint {
                opener: Some(FocusId::new("trigger")),
                initial: Some(FocusId::new("ok")),
            },
        );
        assert_eq!(wiring.open_requests(), vec![key.clone()]);
        let position = wiring
            .position_for(&key, Size::new(300.0, 200.0), viewport())
            .expect("Modal 居中");
        assert_eq!(position.rect, Rect::new(250.0, 200.0, 300.0, 200.0));
        assert!(wiring.complete_open(
            &key,
            position,
            OpenTrigger::Keyboard,
            &mut focus,
            Duration::ZERO
        ));
        assert_eq!(focus.focused(), Some(&FocusId::new("ok")), "声明的初始焦点");
        let snapshot = focus.snapshot();
        assert_eq!(snapshot.modal, Some(scope.clone()));
        assert!(snapshot.inert.contains(&FocusId::new("trigger")));
        assert!(wiring.host().semantic_visible(&key));
        assert!(wiring.host().can_receive_input(&key));

        // 点在模态内容内：不是外部点击。
        let route = wiring.outside_press(
            Point::new(300.0, 300.0),
            1,
            &mut focus,
            Duration::from_millis(10),
        );
        assert!(!route.consumed && route.messages.is_empty());
        // Esc 经焦点作用域：唯一 on_dismiss(Escape) 并归还 opener。
        let messages = wiring.dismiss_scope(
            &scope,
            DismissReason::Escape,
            &mut focus,
            Duration::from_millis(10),
        );
        assert_eq!(messages, vec![Msg::Dismiss(DismissReason::Escape)]);
        assert_eq!(focus.focused(), Some(&FocusId::new("trigger")));
        assert_eq!(focus.snapshot().modal, None);
        assert_eq!(wiring.host().state(&key), OverlayState::Closing);
        clock.advance(Duration::from_millis(90));
        wiring.tick(Duration::from_millis(100), &mut focus);
        assert_eq!(wiring.host().state(&key), OverlayState::Closed);

        // 关闭策略：dismiss_on_escape(false) 与 dismiss_on_outside_press(false)。
        let closed: Element<Msg> = Modal::new("配置", GelvBox::new()).open(false).into();
        sync(&mut wiring, &closed, &empty, &mut focus);
        let locked: Element<Msg> = Modal::new("配置", GelvBox::new())
            .open(true)
            .dismiss_on_escape(false)
            .dismiss_on_outside_press(false)
            .on_open_change(Msg::Open)
            .on_dismiss(Msg::Dismiss)
            .into();
        sync(&mut wiring, &locked, &empty, &mut focus);
        wiring.set_focus_hint(
            &key,
            OverlayFocusHint {
                opener: Some(FocusId::new("trigger")),
                initial: None,
            },
        );
        assert_eq!(wiring.open_requests(), vec![key.clone()]);
        let position = wiring
            .position_for(&key, Size::new(300.0, 200.0), viewport())
            .expect("居中");
        assert!(wiring.complete_open(
            &key,
            position,
            OpenTrigger::Keyboard,
            &mut focus,
            Duration::from_millis(200)
        ));
        let messages = wiring.dismiss_scope(
            &scope,
            DismissReason::Escape,
            &mut focus,
            Duration::from_millis(200),
        );
        assert!(messages.is_empty(), "Esc 禁用时不关闭");
        assert_eq!(wiring.host().state(&key), OverlayState::Open);
        let route = wiring.outside_press(
            Point::new(500.0, 500.0),
            2,
            &mut focus,
            Duration::from_millis(200),
        );
        assert!(
            !route.consumed && route.messages.is_empty(),
            "遮罩点击禁用时不关闭"
        );
        assert_eq!(wiring.host().state(&key), OverlayState::Open);
        // 关闭按钮（Dialog 外壳按钮触发 CloseButton）：经作用域请求，唯一 on_dismiss(CloseButton)。
        let messages = wiring.dismiss_scope(
            &scope,
            DismissReason::CloseButton,
            &mut focus,
            Duration::from_millis(200),
        );
        assert_eq!(messages, vec![Msg::Dismiss(DismissReason::CloseButton)]);
    }

    #[test]
    fn removed_declaration_closes_with_anchor_lost_message_and_cleans_slots() {
        let (mut wiring, _clock) = setup(false);
        let mut focus = FocusModel::new();
        let root: Element<Msg> = Popup::new(GelvBox::new())
            .open(true)
            .content(GelvBox::new())
            .on_dismiss(Msg::Dismiss)
            .into();
        let key = OverlayKey::new("root");
        let anchor = anchors(&[("root", Rect::new(100.0, 100.0, 80.0, 32.0))]);
        sync(&mut wiring, &root, &anchor, &mut focus);
        open_pending(
            &mut wiring,
            OpenTrigger::Programmatic,
            &mut focus,
            Duration::ZERO,
        );
        assert_eq!(wiring.host().state(&key), OverlayState::Open);
        // 节点卸载（声明消失）：内容不可绘制 → AnchorLost 消息 + 立即移除。
        let empty: Element<Msg> = GelvBox::new().into();
        let messages = sync(&mut wiring, &empty, &anchor, &mut focus);
        assert_eq!(messages, vec![Msg::Dismiss(DismissReason::AnchorLost)]);
        assert_eq!(wiring.host().state(&key), OverlayState::Closed);
        assert!(wiring.open_requests().is_empty());
        assert_eq!(wiring.overlay_progress(&key), 1.0);
        assert!(wiring.next_deadline().is_none());
    }

    #[test]
    fn toast_host_messages_announcements_region_and_actions() {
        let (mut wiring, clock) = setup(false);
        let mut focus = FocusModel::new();
        let state: ToastHostState<Msg> = ToastHostState::new();
        let root: Element<Msg> = HStack::new()
            .child(ToastHost::new(state.clone()).on_remove(Msg::Removed))
            .into();
        let empty = BTreeMap::new();
        assert!(sync(&mut wiring, &root, &empty, &mut focus).is_empty());
        assert!(wiring.toast_model().is_some());
        wiring.ensure_toast_region(viewport(), &mut focus);
        let region = toast_region_key();
        assert_eq!(wiring.host().state(&region), OverlayState::Open);
        assert!(!wiring.host().can_receive_input(&region));

        state.push(ToastSpec::info("已保存").action("撤销", Msg::Action("undo")));
        let messages = wiring.tick(Duration::ZERO, &mut focus);
        assert!(messages.is_empty());
        assert_eq!(
            wiring.take_announcements(),
            vec![ToastAnnouncement {
                id: ToastId::new(1),
                tone: ToastTone::Info,
                live: Live::Polite,
                message: "已保存".to_owned(),
            }]
        );
        let info = wiring.toast_info(ToastId::new(1)).expect("toast 1");
        assert_eq!(info.status, ToastStatus::Visible);
        assert_eq!(info.remaining, Duration::from_secs(8));
        assert_eq!(wiring.toast_progress(ToastId::new(1)), 0.0);
        clock.advance(Duration::from_millis(150));
        wiring.tick(Duration::from_millis(150), &mut focus);
        assert_eq!(wiring.toast_progress(ToastId::new(1)), 1.0);

        // 堆叠布局与宿主项镜像：可交互 Toast 条目接收指针。
        let mut sizes = BTreeMap::new();
        sizes.insert(ToastId::new(1), Size::new(200.0, 60.0));
        let rects = wiring.layout_toasts(&sizes, viewport());
        assert_eq!(
            rects,
            vec![(ToastId::new(1), Rect::new(584.0, 524.0, 200.0, 60.0))]
        );
        wiring.sync_toast_items(&rects, &mut focus);
        let item = toast_item_key(ToastId::new(1));
        assert_eq!(wiring.host().state(&item), OverlayState::Open);
        assert!(wiring.host().can_receive_input(&item));
        assert_eq!(
            wiring.host().pointer_target(Point::new(600.0, 550.0)),
            Some(item.clone())
        );
        assert_eq!(
            wiring.host().chain(&item),
            vec![item.clone(), region.clone()]
        );

        // 动作：只发一次动作消息；按 ActionTriggered 结束（退场 90ms 后 on_remove）。
        let messages = wiring.activate_toast_action(ToastId::new(1), Duration::from_millis(150));
        assert_eq!(messages, vec![Msg::Action("undo")]);
        assert_eq!(
            wiring.toast_info(ToastId::new(1)).map(|i| i.status),
            Some(ToastStatus::Closing)
        );
        assert!(
            wiring
                .activate_toast_action(ToastId::new(1), Duration::from_millis(150))
                .is_empty()
        );
        wiring.sync_toast_items(&[], &mut focus);
        assert_eq!(wiring.host().state(&item), OverlayState::Closed);
        clock.advance(Duration::from_millis(90));
        let messages = wiring.tick(Duration::from_millis(240), &mut focus);
        assert_eq!(
            messages,
            vec![Msg::Removed(
                ToastId::new(1),
                ToastEndReason::ActionTriggered
            )]
        );
        assert!(wiring.toast_info(ToastId::new(1)).is_none());

        // 关闭按钮：Dismissed（不触发动作）。
        state.push(ToastSpec::info("可关闭").dismissible(true));
        wiring.tick(Duration::from_millis(240), &mut focus);
        assert_eq!(
            wiring.toast_info(ToastId::new(2)).map(|i| i.status),
            Some(ToastStatus::Visible)
        );
        let messages = wiring.dismiss_toast(ToastId::new(2), Duration::from_millis(240));
        assert!(messages.is_empty());
        clock.advance(Duration::from_millis(90));
        let messages = wiring.tick(Duration::from_millis(330), &mut focus);
        assert_eq!(
            messages,
            vec![Msg::Removed(ToastId::new(2), ToastEndReason::Dismissed)]
        );
        assert!(wiring.toast_info(ToastId::new(2)).is_none());
    }

    #[test]
    fn modal_defers_interactive_toasts_and_info_stays_visible() {
        let (mut wiring, _clock) = setup(false);
        let mut focus = FocusModel::new();
        let state: ToastHostState<Msg> = ToastHostState::new();
        let root: Element<Msg> = HStack::new()
            .child(Modal::new("对话框", GelvBox::new()).open(true))
            .child(ToastHost::new(state.clone()).on_remove(Msg::Removed))
            .into();
        let empty = BTreeMap::new();
        sync(&mut wiring, &root, &empty, &mut focus);
        let modal_key = OverlayKey::new("root/0");
        let position = wiring
            .position_for(&modal_key, Size::new(300.0, 200.0), viewport())
            .expect("Modal 居中");
        assert!(wiring.complete_open(
            &modal_key,
            position,
            OpenTrigger::Programmatic,
            &mut focus,
            Duration::ZERO
        ));
        assert!(wiring.host().background_inert());
        wiring.ensure_toast_region(viewport(), &mut focus);

        state.push(ToastSpec::info("模态期间").dismissible(true));
        wiring.tick(Duration::ZERO, &mut focus);
        let info = wiring.toast_info(ToastId::new(1)).expect("等待项");
        assert_eq!(
            info.status,
            ToastStatus::Waiting,
            "模态期间交互式 Toast 不显示"
        );
        assert_eq!(
            wiring.toast_model().map(|model| model.waiting_ids()),
            Some(vec![ToastId::new(1)])
        );
        // 信息型 Toast 在模态期间仍可显示。
        state.push(ToastSpec::info("信息型"));
        wiring.tick(Duration::ZERO, &mut focus);
        assert_eq!(
            wiring.toast_info(ToastId::new(2)).map(|i| i.status),
            Some(ToastStatus::Visible)
        );
    }

    #[test]
    fn tooltip_hover_delay_focus_immediate_and_escape_suppression() {
        let (mut wiring, clock) = setup(false);
        let mut focus = FocusModel::new();
        let root: Element<Msg> = HStack::new()
            .child(Tooltip::new(GelvBox::new(), "复制链接"))
            .into();
        let key = OverlayKey::new("root/0");
        let anchor = anchors(&[("root/0", Rect::new(100.0, 100.0, 80.0, 32.0))]);
        sync(&mut wiring, &root, &anchor, &mut focus);
        assert!(wiring.open_requests().is_empty());
        assert_eq!(wiring.tooltip_text(&key), Some("复制链接"));

        // hover：延迟 400ms 后才显示。
        wiring.set_tooltip_inputs(Some(key.clone()), None);
        wiring.tick(Duration::ZERO, &mut focus);
        assert_eq!(wiring.tooltip_phase(&key), Some(TooltipPhase::Pending));
        assert_eq!(wiring.next_deadline(), Some(Duration::from_millis(400)));
        clock.advance(Duration::from_millis(399));
        wiring.tick(Duration::from_millis(399), &mut focus);
        assert_eq!(wiring.tooltip_phase(&key), Some(TooltipPhase::Pending));
        assert!(wiring.open_requests().is_empty());
        clock.advance(Duration::from_millis(1));
        wiring.tick(Duration::from_millis(400), &mut focus);
        assert_eq!(wiring.tooltip_phase(&key), Some(TooltipPhase::Visible));
        assert_eq!(wiring.open_requests(), vec![key.clone()]);
        let position = wiring
            .position_for(&key, Size::new(80.0, 24.0), viewport())
            .expect("Tooltip 定位");
        assert_eq!(position.rect, Rect::new(100.0, 136.0, 80.0, 24.0));
        assert!(wiring.complete_open(
            &key,
            position,
            OpenTrigger::Keyboard,
            &mut focus,
            Duration::from_millis(400)
        ));
        assert_eq!(wiring.host().state(&key), OverlayState::Open);
        assert!(
            !wiring.host().can_receive_input(&key),
            "Tooltip 不可交互、不拦截指针"
        );

        // 离开立即隐藏。
        wiring.set_tooltip_inputs(None, None);
        clock.advance(Duration::from_millis(16));
        wiring.tick(Duration::from_millis(416), &mut focus);
        assert_eq!(wiring.tooltip_phase(&key), Some(TooltipPhase::Hidden));
        assert_eq!(wiring.host().state(&key), OverlayState::Closed);

        // 键盘焦点：立即显示（无延迟）。
        wiring.set_tooltip_inputs(None, Some(key.clone()));
        wiring.tick(Duration::from_millis(416), &mut focus);
        assert_eq!(wiring.tooltip_phase(&key), Some(TooltipPhase::Visible));
        let position = wiring
            .position_for(&key, Size::new(80.0, 24.0), viewport())
            .expect("定位");
        assert!(wiring.complete_open(
            &key,
            position,
            OpenTrigger::Keyboard,
            &mut focus,
            Duration::from_millis(416)
        ));
        // Esc 立即隐藏并抑制；焦点保持时不重弹。
        assert!(wiring.escape_tooltip(&mut focus));
        assert_eq!(wiring.host().state(&key), OverlayState::Closed);
        assert_eq!(wiring.tooltip_phase(&key), Some(TooltipPhase::Hidden));
        wiring.tick(Duration::from_millis(432), &mut focus);
        assert_eq!(wiring.tooltip_phase(&key), Some(TooltipPhase::Hidden));
        // 离开后再次进入 → 重新显示。
        wiring.set_tooltip_inputs(None, None);
        wiring.tick(Duration::from_millis(448), &mut focus);
        wiring.set_tooltip_inputs(None, Some(key.clone()));
        wiring.tick(Duration::from_millis(464), &mut focus);
        assert_eq!(wiring.tooltip_phase(&key), Some(TooltipPhase::Visible));
    }

    #[test]
    fn reduced_motion_finishes_immediately_and_stack_layout_is_pure() {
        let (mut wiring, _clock) = setup(true);
        let mut focus = FocusModel::new();
        let root: Element<Msg> = Popup::new(GelvBox::new())
            .open(true)
            .content(GelvBox::new())
            .on_dismiss(Msg::Dismiss)
            .into();
        let key = OverlayKey::new("root");
        let anchor = anchors(&[("root", Rect::new(100.0, 100.0, 80.0, 32.0))]);
        sync(&mut wiring, &root, &anchor, &mut focus);
        let position = wiring
            .position_for(&key, Size::new(200.0, 120.0), viewport())
            .expect("定位");
        assert!(wiring.complete_open(
            &key,
            position,
            OpenTrigger::Programmatic,
            &mut focus,
            Duration::ZERO
        ));
        assert_eq!(
            wiring.overlay_progress(&key),
            1.0,
            "减少动态效果立即到达目标"
        );
        let route = wiring.outside_press(Point::new(500.0, 500.0), 1, &mut focus, Duration::ZERO);
        assert!(route.consumed);
        assert_eq!(wiring.host().state(&key), OverlayState::Closing);
        wiring.tick(Duration::ZERO, &mut focus);
        assert_eq!(
            wiring.host().state(&key),
            OverlayState::Closed,
            "减少动态效果退场立即移除"
        );

        let insets = OverlayInsets::all(16.0);
        let sizes: BTreeMap<ToastId, Size> = [
            (ToastId::new(1), Size::new(200.0, 60.0)),
            (ToastId::new(2), Size::new(200.0, 80.0)),
            (ToastId::new(3), Size::new(300.0, 50.0)),
        ]
        .into_iter()
        .collect();
        let rects = layout_toast_stack(
            &[ToastId::new(1), ToastId::new(2), ToastId::new(3)],
            &sizes,
            viewport(),
            insets,
        );
        assert_eq!(
            rects,
            vec![
                (ToastId::new(1), Rect::new(584.0, 386.0, 200.0, 60.0)),
                (ToastId::new(2), Rect::new(584.0, 450.0, 200.0, 80.0)),
                (ToastId::new(3), Rect::new(484.0, 534.0, 300.0, 50.0)),
            ]
        );
        // 最大宽度 420dp、右对齐安全区。
        let wide: BTreeMap<ToastId, Size> = [(ToastId::new(1), Size::new(900.0, 60.0))]
            .into_iter()
            .collect();
        let rects = layout_toast_stack(&[ToastId::new(1)], &wide, viewport(), insets);
        assert_eq!(
            rects,
            vec![(ToastId::new(1), Rect::new(364.0, 524.0, 420.0, 60.0))]
        );
        // 小视口：安全区高 118，仅最新一条放得下（较早装不下 → 减少可见条数）。
        let small = Size::new(800.0, 150.0);
        let pair: BTreeMap<ToastId, Size> = [
            (ToastId::new(1), Size::new(200.0, 50.0)),
            (ToastId::new(2), Size::new(200.0, 80.0)),
        ]
        .into_iter()
        .collect();
        let rects = layout_toast_stack(&[ToastId::new(1), ToastId::new(2)], &pair, small, insets);
        assert_eq!(
            rects,
            vec![(ToastId::new(2), Rect::new(584.0, 54.0, 200.0, 80.0))]
        );
        // 单条超高：高度夹到安全区高并贴顶。
        let huge: BTreeMap<ToastId, Size> = [(ToastId::new(1), Size::new(200.0, 500.0))]
            .into_iter()
            .collect();
        let rects = layout_toast_stack(&[ToastId::new(1)], &huge, small, insets);
        assert_eq!(
            rects,
            vec![(ToastId::new(1), Rect::new(584.0, 16.0, 200.0, 118.0))]
        );
        // 模态居中。
        let center = center_in_safe_area(Size::new(300.0, 200.0), viewport(), insets);
        assert_eq!(center.rect, Rect::new(250.0, 200.0, 300.0, 200.0));
        assert_eq!(center.max_size, Size::new(768.0, 568.0));
    }
}
