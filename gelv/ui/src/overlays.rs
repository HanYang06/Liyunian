//! 浮层、锚定与层级：平台无关模型与公开原语。
//!
//! 设计依据：[overlays.md](../../../docs/design/liyunian-gelv/overlays.md)（`3 层级、`4 定位、`5 模态、
//! `6 生命周期与关闭、`7 焦点与键盘约定）、[toast.md](../../../docs/design/liyunian-gelv/toast.md)（队列、
//! 堆叠、模态暂缓、计时、live 播报）、[component-runtime.md](../../../docs/design/liyunian-gelv/component-runtime.md)
//! `3.4/`6.4/`6.7、[2026-12-26-component-api-contract.md](../../../docs/notes/2026-12-26/2026-12-26-component-api-contract.md)
//! `4 共享类型与 `5.5 组件调用形状。本模块只做平台无关的模型与公开原语：不做 GPUI 绘制/事件、不做运行时
//! 挂载/宿主提升/输入路由（由浮层接线任务与运行时任务消费本模块的纯状态机）。
//!
//! # 交付范围
//!
//! - **共享闭集类型**：[`DismissReason`]、[`OverlaySide`]、[`OverlayAlign`]、[`OverlayPlacement`]（非模态/模态
//!   浮层的首选位置）、[`ToastEndReason`]、[`ToastId`]（宿主分配身份），全部可跨 crate 重导出。
//! - **定位数学**（[`place_overlay`]）：输入锚点最终矩形、浮层测量尺寸、可用视口与安全边距（token 解析值或
//!   调用方传入 dp）、首选位置；输出最终矩形、有效 side/align、是否翻转/平移、最大宽高（内容内部滚动，不挤压
//!   变形）。纯函数，不读时钟、不改浮层内部状态；锚点/视口/DPI 变化时由运行时重新调用（[`OverlayHost::reposition`]）。
//! - **层级与浮层宿主**（[`OverlayHost`]）：窗口级浮层条目（key、层、父链、打开顺序、状态、锚点、定位结果、
//!   dismiss 策略、焦点策略）；有效排序按 layer token 值小在下大在上、同层后开在上、子浮层排在父链之上；
//!   计算语义可见性、inert 集合、可接收输入的链与指针命中；模态打开时其下所有层对指针/键盘/辅助技术不可达。
//! - **生命周期与关闭**：`Closed -> Opening -> Open -> Closing -> Closed`；打开先测尺寸定位再显示（模型里
//!   [`OverlayHost::open`] 只登记 Opening，运行时在首帧展示后调 [`OverlayHost::show`] 建立焦点/语义）；
//!   Closing 不接受激活、退场结束由 [`OverlayHost::finish_close`] 移除；中断退场再打开不叠加实例；
//!   防误触（打开那次 press 的 release 不算外部点击、点锚点切换关闭、遮罩刚出现不把打开点击转成关闭）；
//!   每次关闭请求只返回一个 [`DismissIntent`]，覆盖全部 DismissReason。
//! - **焦点与键盘联动**：模态用 [`FocusModel::open_scope`] + `trap(true)` 建立焦点陷阱与初始焦点；非模态
//!   按 [`OverlayFocusPolicy`] 的 `move_focus` 决定是否移动焦点、不建陷阱；Esc/Tab 离开由 `focus` 模块的
//!   [`KeyDispatcher`] 产生 `KeyCommand::DismissOverlay { scope }`，运行时交给
//!   [`OverlayHost::request_dismiss_for_scope`]（Esc -> [`DismissReason::Escape`]；非模态 Tab 离开 ->
//!   [`DismissReason::Programmatic`]，因为 DismissReason 无 TabOut 变体）；关闭时 [`FocusModel::close_scope`]
//!   归还 opener 或按回退链落点；Tooltip 不抢焦点（非交互、`move_focus(false)`）。
//! - **Tooltip 显示模型**（[`TooltipState`]）：hover 延迟（[`TOOLTIP_SHOW_DELAY`] = 400ms，设计未规定数值，
//!   由本任务冻结）、键盘焦点可立即显示、离开/失焦/Esc/锚点丢失立即隐藏；"同一时间最多显示一个 Tooltip"
//!   由运行时协调。
//! - **Toast 宿主模型**（[`ToastHostState`] 投递句柄 + [`ToastHostModel`] 队列/堆叠/计时/模态暂缓/live 播报）：
//!   可见 ≤3、等待 FIFO ≤16（满丢最早等待项，按 HostCleared 结束且不播报、不触发动作）、模态期间只有
//!   无动作且无关闭按钮的信息型可显示、可见可交互 Toast 模态打开时以冻结剩余时长进入 ≤3 的暂缓区并在
//!   模态全关后优先于等待队列恢复且不重播；默认时长 4s / 带动作 8s；悬停/焦点/窗口失活暂停，全部解除后
//!   从剩余继续；减少动态效果不改计时、退场立即结束；结束立即 Closing、退场结束才移除；动作事件只发一次
//!   并按 ActionTriggered 结束；live 等级由 tone 唯一决定（info/success/warning -> polite，danger -> assertive）。
//! - **公开原语**（冻结的 builder 名与调用形状，见 overlays.md 的「公开原语 API（冻结）」章节）：
//!   [`Popup`]（非模态浮层：trigger + open + content + placement + dismiss_on_outside_press + focus_content +
//!   on_open_change/on_dismiss）、[`Modal`]（模态：title + content + description + show_close_button +
//!   dismiss_on_escape + dismiss_on_outside_press + on_open_change/on_dismiss）、[`Tooltip`]（trigger + text）、
//!   [`ToastHost`]（new(state).on_remove(map)）。原语产出 [`Element<M>`]，crate 内节点类型实现
//!   `ElementNode<M>` 且保持 `pub(crate)`；运行时用 `element.node().as_any().downcast_ref::<...>()` 取节点。
//! - **与 M5 组件的映射**：Popover/Menu/Select 落到 `Popup`（Menu/Select 的 `focus_content(true)` 与 roving
//!   语义由 M5 附着）；Dialog 落到 `Modal`（title 为可见标题兼可访问名称，body/actions 合成 content）；Tooltip
//!   落到 `Tooltip` + [`TooltipState`]（可见性瞬态）；Toast 落到 [`ToastSpec`]（M5 `Toast<M>` 转成 spec 后
//!   投递）与 `ToastHost`/`ToastHostState`；每条 Toast 的 `on_remove` 由 `ToastHost::on_remove` 映射成消息。
//!
//! # 回调组合规则（契约 `3.3）
//!
//! 组件原语只携带映射闭包；**打开请求**只走 `on_open_change(true)`（[`PopupNode::open_message`] /
//! [`ModalNode::open_message`]）；**关闭请求**由运行时凭 [`DismissIntent`] 调节点上的 `dismiss_message(reason)`：
//! 设了 `on_dismiss` 时只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`——同一次关闭请求只发一个
//! 关闭事件。原语自身不改业务 `open` 状态；父层拥有 `open` 并在下一次渲染把它传回组件。
//!
//! # 与运行时接线任务的交接
//!
//! - 运行时遍历元素树：`element.node().kind()` 为 `"popup"`/`"modal"`/`"tooltip"`/`"toast-host"`，用
//!   `as_any().downcast_ref::<PopupNode<M>>()` 等取节点；节点上有 `children()`（Popup: [trigger, content]；
//!   Modal: [content]；Tooltip: [trigger]；ToastHost: 无）与 `open/placement/...` 只读字段（`pub(crate)`）。
//! - 运行时持有一个窗口级 [`OverlayHost`]、一个 [`ToastHostModel`]（由 `ToastHostState` 句柄构造）与
//!   [`FocusModel`]；渲染时按 [`OverlayHost::effective_order`] 自下而上绘制，把 [`OverlayHost::info`] 的定位
//!   矩形交给布局；按 `semantic_visible`/`inert_overlays` 同步语义树。
//! - 指针：先 [`OverlayHost::outside_press`]（同一次 press 的 sequence 由适配层传入、release 沿用），返回 Some
//!   意图则消费本次 press；否则按 [`OverlayHost::pointer_target`] 路由；背景 [`OverlayHost::background_inert`] 时
//!   不把点击送给页面。键盘：`KeyDispatcher::dispatch` 的 `KeyCommand::DismissOverlay { scope }` ->
//!   [`OverlayHost::request_dismiss_for_scope`]；关闭父浮层时再 [`OverlayHost::close_descendants`] 取全部子浮层
//!   意图（每个浮层只收到一次关闭事件）。
//! - 生命周期：`open` 后布局测量得到 [`PositionRequest`] -> [`place_overlay`] -> `show`（首帧后）-> 退场结束
//!   `finish_close`；锚点卸载调 `anchor_lost`；滚动/resize/DPI 变化调 `reposition`（不改状态、焦点与顺序）。
//! - Toast：`ToastHostModel::tick(now)` 返回 [`ToastHostEvent`]（Announce -> 语义 live region 子节点；Action ->
//!   动作消息；Removed -> `on_remove` 的 `map(id, reason)` 消息）；`next_deadline` 参与运行时计时器调度；
//!   悬停/焦点/窗口失活/模态分别调 `set_hovered`/`set_focused`/`set_window_active`/`set_modal_open`；
//!   可交互 Toast 的控件追加在窗口焦点顺序末尾（`visible_ids` 为视觉顺序最早到最新，每条内先动作后关闭）；
//!   模态打开时把 Toast 区域的 `OverlayOptions::interactive` 设为 `false`（信息型在模态下仍语义可见），
//!   模态全关且存在可交互 Toast 时设回 `true`。
//! - `AccessibleName`（m4-layout 的 `src/accessible_name.rs`）尚未合入 main 时，本模块的标题/提示文本参数用
//!   `impl Into<String>`；合入后由 M5 组件负责转换，或在接线任务里按需替换为 `impl Into<AccessibleName>`。

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt;
use std::rc::Rc;
use std::time::Duration;

use crate::element::{Element, ElementNode};
use crate::error::UiError;
use crate::focus::{FocusId, FocusModel, FocusScope, ScopeId};
use crate::geometry::{Point, Rect, Size};
use crate::semantics::Live;
use crate::theme::Theme;
use crate::tokens;

/// 关闭浮层的原因（overlays.md `6.2；契约 `4 冻结全部六个变体，含 [`CloseButton`]）。
///
/// 组件在关闭回调中把原因交给上层，业务逻辑按原因决定提交/取消；页面匹配时保留 `_` 分支以容许以后扩展。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DismissReason {
    /// 按下 Esc（当前焦点所在浮层或顶层模态）。
    Escape,
    /// 点击浮层内容之外（按策略；模态为点击遮罩）。
    OutsidePress,
    /// 再次点击锚点/触发者（切换关闭；模态下背景锚点不可达，按遮罩点击处理）。
    TriggerActivated,
    /// 锚点被卸载或隐藏（按策略，默认关闭）。
    AnchorLost,
    /// 组件自己的关闭按钮（Dialog 的关闭按钮、Toast 的「关闭通知」等）。
    CloseButton,
    /// 程序化关闭（父层状态变化、父浮层关闭连带子浮层、Tab 离开非模态浮层等）。
    Programmatic,
}

impl DismissReason {
    /// 全部六个关闭原因（顺序与设计文档一致）。
    pub const ALL: [Self; 6] = [
        Self::Escape,
        Self::OutsidePress,
        Self::TriggerActivated,
        Self::AnchorLost,
        Self::CloseButton,
        Self::Programmatic,
    ];

    /// 快照/测试/日志用的稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Escape => "escape",
            Self::OutsidePress => "outside-press",
            Self::TriggerActivated => "trigger-activated",
            Self::AnchorLost => "anchor-lost",
            Self::CloseButton => "close-button",
            Self::Programmatic => "programmatic",
        }
    }
}

impl fmt::Display for DismissReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// 浮层相对锚点的主边方向（非模态/模态浮层的首选位置，overlays.md `4）。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OverlaySide {
    /// 锚点上方（浮层底边贴着锚点顶边减间距）。
    Top,
    /// 锚点下方（浮层顶边贴着锚点底边加间距）。
    Bottom,
    /// 锚点左侧（浮层右边贴着锚点左边减间距）。
    Left,
    /// 锚点右侧（浮层左边贴着锚点右边加间距）。
    Right,
}

impl OverlaySide {
    /// 四个主边方向。
    pub const ALL: [Self; 4] = [Self::Top, Self::Bottom, Self::Left, Self::Right];

    /// 对侧方向（翻转候选）。
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    /// 稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    /// 该方向上是否沿水平轴放置（Top/Bottom 的交叉轴是水平轴）。
    #[must_use]
    pub const fn is_vertical(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
}

impl fmt::Display for OverlaySide {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// 浮层沿交叉轴的对齐方式。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OverlayAlign {
    /// 与锚点起始边对齐（Top/Bottom 为左边，Left/Right 为上边）。
    Start,
    /// 与锚点中心对齐。
    Center,
    /// 与锚点结束边对齐（Top/Bottom 为右边，Left/Right 为下边）。
    End,
}

impl OverlayAlign {
    /// 三种交叉轴对齐。
    pub const ALL: [Self; 3] = [Self::Start, Self::Center, Self::End];

    /// 稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Center => "center",
            Self::End => "end",
        }
    }
}

impl fmt::Display for OverlayAlign {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// 浮层首选位置：主边 + 交叉轴对齐（字段私有，只能经 [`OverlayPlacement::new`] 构造）。
///
/// 默认（[`Default`]）为底部起始对齐（Bottom/Start），适合下拉菜单/选择列表的常见形态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayPlacement {
    /// 主边方向。
    side: OverlaySide,
    /// 交叉轴对齐。
    align: OverlayAlign,
}

impl OverlayPlacement {
    /// 用主边与交叉轴对齐构造首选位置。
    #[must_use]
    pub const fn new(side: OverlaySide, align: OverlayAlign) -> Self {
        Self { side, align }
    }

    /// 主边方向。
    #[must_use]
    pub const fn side(self) -> OverlaySide {
        self.side
    }

    /// 交叉轴对齐。
    #[must_use]
    pub const fn align(self) -> OverlayAlign {
        self.align
    }
}

impl Default for OverlayPlacement {
    fn default() -> Self {
        Self::new(OverlaySide::Bottom, OverlayAlign::Start)
    }
}

impl fmt::Display for OverlayPlacement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}/{}", self.side.as_str(), self.align.as_str())
    }
}

/// 视口四周的安全边距（dp；非负；[`Default`] 为全 0，表示调用方自行给出）。
///
/// 设计文档要求"视口四周留 token 定义的安全边距"：本模块把安全边距的角色固定为 `space.5`（16dp），
/// 锚点间距固定为 `space.2`（4dp）；[`OverlayInsets::from_theme`] 与 [`PositionRequest::with_theme`]
/// 从已预热主题快照读出这两个值。计算前任何非有限或负值都按 0 处理；边距之和超过视口尺寸时安全区退化为
/// 空（宽或高为 0），不会产生负尺寸。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OverlayInsets {
    /// 上边距（dp）。
    pub top: f64,
    /// 右边距（dp）。
    pub right: f64,
    /// 下边距（dp）。
    pub bottom: f64,
    /// 左边距（dp）。
    pub left: f64,
}

impl OverlayInsets {
    /// 四边分别给出边距（dp）。
    #[must_use]
    pub const fn new(top: f64, right: f64, bottom: f64, left: f64) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    /// 四边等宽边距（dp）。
    #[must_use]
    pub const fn all(inset: f64) -> Self {
        Self::new(inset, inset, inset, inset)
    }

    /// 从主题快照解析安全边距：四边都取 `space.5`（base.css 为 16dp）。
    #[must_use]
    pub fn from_theme(theme: &Theme) -> Self {
        Self::all(theme.snapshot().get(tokens::SPACE_5).dp())
    }

    /// 把非有限与负值归零后的安全边距（纯函数；不改自身）。
    #[must_use]
    pub fn sanitized(self) -> Self {
        Self::new(
            sanitize_non_negative(self.top),
            sanitize_non_negative(self.right),
            sanitize_non_negative(self.bottom),
            sanitize_non_negative(self.left),
        )
    }
}

/// 把非有限与负值归零：几何输入（尺寸、间距、边距）的统一净化规则。
fn sanitize_non_negative(value: f64) -> f64 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// 锚点矩形净化：坐标非有限按 0，宽高非有限或负按 0；锚点允许位于视口外（负坐标或超出边界）。
fn sanitize_anchor(rect: Rect) -> Rect {
    let x = if rect.origin.x.is_finite() {
        rect.origin.x
    } else {
        0.0
    };
    let y = if rect.origin.y.is_finite() {
        rect.origin.y
    } else {
        0.0
    };
    Rect::new(
        x,
        y,
        sanitize_non_negative(rect.size.width),
        sanitize_non_negative(rect.size.height),
    )
}

/// 定位请求：锚点最终矩形（窗口坐标 dp）、浮层测量尺寸、可用视口、安全边距、锚点间距与首选位置。
///
/// [`PositionRequest::new`] 给出零安全边距、零间距与默认位置（Bottom/Start）；生产调用用
/// [`PositionRequest::with_theme`] 或显式 [`PositionRequest::insets`]/[`PositionRequest::gap`] 设定。
/// 定位不读时钟、不修改任何浮层内部状态；锚点/视口/DPI 变化时重新调用即可。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionRequest {
    /// 锚点最终 border box 的窗口坐标矩形（与命中测试使用同一矩形）。
    pub anchor: Rect,
    /// 浮层自然测量尺寸（按可用视口测量，不受普通父容器裁剪限制）。
    pub overlay: Size,
    /// 可用视口尺寸（dp；不含系统安全区时由调用方把系统安全区并进 [`insets`](Self::insets)）。
    pub viewport: Size,
    /// 视口四周安全边距（dp）。
    pub insets: OverlayInsets,
    /// 浮层与锚点之间的间距（dp；非有限或负值按 0）。
    pub gap: f64,
    /// 首选位置（主边 + 交叉轴对齐）。
    pub placement: OverlayPlacement,
}

impl PositionRequest {
    /// 以锚点、浮层尺寸与视口创建请求（安全边距 0、间距 0、默认位置 Bottom/Start）。
    #[must_use]
    pub fn new(anchor: Rect, overlay: Size, viewport: Size) -> Self {
        Self {
            anchor,
            overlay,
            viewport,
            insets: OverlayInsets::default(),
            gap: 0.0,
            placement: OverlayPlacement::default(),
        }
    }

    /// 设置视口安全边距。
    #[must_use]
    pub const fn insets(mut self, insets: OverlayInsets) -> Self {
        self.insets = insets;
        self
    }

    /// 设置锚点间距（dp；计算时净化）。
    #[must_use]
    pub const fn gap(mut self, gap: f64) -> Self {
        self.gap = gap;
        self
    }

    /// 设置首选位置。
    #[must_use]
    pub const fn placement(mut self, placement: OverlayPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// 用主题 token 设定安全边距（`space.5` = 16dp）与锚点间距（`space.2` = 4dp）。
    #[must_use]
    pub fn with_theme(mut self, theme: &Theme) -> Self {
        self.insets = OverlayInsets::from_theme(theme);
        self.gap = theme.snapshot().get(tokens::SPACE_2).dp();
        self
    }

    /// 以本请求计算定位（等价于 [`place_overlay`]）。
    #[must_use]
    pub fn place(&self) -> PositionResult {
        place_overlay(self)
    }
}

/// 定位结果：最终矩形与诊断信息（纯值）。
///
/// [`rect`](Self::rect) 已与安全区求交，绝不会画到安全区之外；[`max_size`](Self::max_size) 是安全区尺寸，
/// 运行时应在测量阶段把浮层自然尺寸限制到它（超出部分由内容内部滚动，交给 ScrollArea，不挤压变形）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionResult {
    /// 最终矩形（窗口坐标 dp，已与安全区求交；与安全区无交集时是位于安全区原点的零尺寸矩形）。
    pub rect: Rect,
    /// 实际采用的主边方向（翻转后为对侧）。
    pub side: OverlaySide,
    /// 采用的交叉轴对齐（始终是请求的对齐；平移只改位置不改对齐）。
    pub align: OverlayAlign,
    /// 是否使用了首选边的对侧（翻转）。
    pub flipped: bool,
    /// 是否沿交叉轴平移过（仅当平移确实改变了交叉轴坐标时为真）。
    pub shifted: bool,
    /// 安全区尺寸：浮层允许的最大宽高（dp）。
    pub max_size: Size,
    /// 所选候选与安全区的可见交叠面积（dp^2；用来比较"可见面积最大"）。
    pub visible_area: f64,
}

/// 判定"放得下"时容忍的浮点误差（dp）。
const FIT_EPSILON: f64 = 1e-9;

/// 视口安全区：视口缩进安全边距后的矩形；边距之和超过视口时安全区退化为空矩形。
fn safe_area(viewport: Size, insets: OverlayInsets) -> Rect {
    let width = sanitize_non_negative(viewport.width);
    let height = sanitize_non_negative(viewport.height);
    let left = sanitize_non_negative(insets.left).min(width);
    let right = sanitize_non_negative(insets.right).min(width - left);
    let top = sanitize_non_negative(insets.top).min(height);
    let bottom = sanitize_non_negative(insets.bottom).min(height - top);
    Rect::new(left, top, width - left - right, height - top - bottom)
}

/// 交叉轴对齐后的 x 坐标（Top/Bottom 的交叉轴是水平轴）。
fn cross_x(anchor: Rect, width: f64, align: OverlayAlign) -> f64 {
    match align {
        OverlayAlign::Start => anchor.origin.x,
        OverlayAlign::Center => anchor.origin.x + (anchor.size.width - width) / 2.0,
        OverlayAlign::End => anchor.right() - width,
    }
}

/// 交叉轴对齐后的 y 坐标（Left/Right 的交叉轴是垂直轴）。
fn cross_y(anchor: Rect, height: f64, align: OverlayAlign) -> f64 {
    match align {
        OverlayAlign::Start => anchor.origin.y,
        OverlayAlign::Center => anchor.origin.y + (anchor.size.height - height) / 2.0,
        OverlayAlign::End => anchor.bottom() - height,
    }
}

/// 把浮层放在锚点的某一侧并按交叉轴对齐（尚未检查视口/安全区）。
fn raw_candidate(
    anchor: Rect,
    overlay: Size,
    side: OverlaySide,
    align: OverlayAlign,
    gap: f64,
) -> Rect {
    let (x, y) = match side {
        OverlaySide::Top => (
            cross_x(anchor, overlay.width, align),
            anchor.origin.y - gap - overlay.height,
        ),
        OverlaySide::Bottom => (cross_x(anchor, overlay.width, align), anchor.bottom() + gap),
        OverlaySide::Left => (
            anchor.origin.x - gap - overlay.width,
            cross_y(anchor, overlay.height, align),
        ),
        OverlaySide::Right => (anchor.right() + gap, cross_y(anchor, overlay.height, align)),
    };
    Rect::new(x, y, overlay.width, overlay.height)
}

/// 沿交叉轴平移候选使其留在安全区内：浮层交叉轴尺寸大于安全区时贴住安全区起始边（不缩小尺寸，
/// 后续与安全区求交后由 [`PositionResult::max_size`] 交运行时限宽限高）。返回平移后的矩形与
/// "是否确实发生了平移"。
fn shift_cross_axis(rect: Rect, side: OverlaySide, safe: Rect) -> (Rect, bool) {
    match side {
        OverlaySide::Top | OverlaySide::Bottom => {
            let max_x = safe.right() - rect.size.width;
            let next_x = if max_x < safe.origin.x {
                safe.origin.x
            } else {
                rect.origin.x.clamp(safe.origin.x, max_x)
            };
            (
                Rect::new(next_x, rect.origin.y, rect.size.width, rect.size.height),
                (next_x - rect.origin.x).abs() > FIT_EPSILON,
            )
        }
        OverlaySide::Left | OverlaySide::Right => {
            let max_y = safe.bottom() - rect.size.height;
            let next_y = if max_y < safe.origin.y {
                safe.origin.y
            } else {
                rect.origin.y.clamp(safe.origin.y, max_y)
            };
            (
                Rect::new(rect.origin.x, next_y, rect.size.width, rect.size.height),
                (next_y - rect.origin.y).abs() > FIT_EPSILON,
            )
        }
    }
}

/// 候选是否完整落在安全区内（容忍 [`FIT_EPSILON`] 浮点误差）。
fn fits_safe(rect: Rect, safe: Rect) -> bool {
    rect.origin.x >= safe.origin.x - FIT_EPSILON
        && rect.origin.y >= safe.origin.y - FIT_EPSILON
        && rect.right() <= safe.right() + FIT_EPSILON
        && rect.bottom() <= safe.bottom() + FIT_EPSILON
}

/// 候选与安全区的可见交叠面积（无交集为 0）。
fn visible_area(rect: Rect, safe: Rect) -> f64 {
    match rect.intersect(&safe) {
        Some(intersection) => intersection.size.width * intersection.size.height,
        None => 0.0,
    }
}

/// 候选：矩形、主边、是否对侧、是否为平移变体。
#[derive(Clone, Copy)]
struct Candidate {
    /// 候选矩形（平移变体已做交叉轴平移）。
    rect: Rect,
    /// 对应主边。
    side: OverlaySide,
    /// 是否为对侧（翻转）。
    flipped: bool,
    /// 是否使用了平移变体。
    shifted_variant: bool,
    /// 平移是否确实改变了坐标。
    did_shift: bool,
}

/// 计算浮层的最终定位（overlays.md `4；纯函数）。
///
/// 候选顺序固定为：首选边与对齐（不平移）→ 对侧与对齐（不平移）→ 首选边交叉轴平移 → 对侧交叉轴平移。
/// 第一个完整落在安全区内的候选胜出；四个都放不下时取与安全区可见交叠面积最大的候选（并列时按候选顺序
/// 稳定取先者）。最终矩形再与安全区求交，绝不越出安全区；[`PositionResult::max_size`] 给出安全区尺寸，
/// 供运行时限宽限高并让内容内部滚动。
///
/// 输入净化：视口宽高、浮层宽高、间距、安全边距中非有限或负值按 0；锚点坐标非有限按 0、宽高非有限或负
/// 按 0；锚点允许位于视口外（外推后放不下会翻转/平移/取最大可见面积）。单位为 dp，与 DPI 无关，调用方
/// 负责把物理像素/窗口逻辑像素换算成 dp。
#[must_use]
pub fn place_overlay(request: &PositionRequest) -> PositionResult {
    let safe = safe_area(request.viewport, request.insets.sanitized());
    let anchor = sanitize_anchor(request.anchor);
    let overlay = Size::new(
        sanitize_non_negative(request.overlay.width),
        sanitize_non_negative(request.overlay.height),
    );
    let gap = sanitize_non_negative(request.gap);
    let primary_side = request.placement.side();
    let align = request.placement.align();
    let opposite_side = primary_side.opposite();

    let primary_raw = raw_candidate(anchor, overlay, primary_side, align, gap);
    let opposite_raw = raw_candidate(anchor, overlay, opposite_side, align, gap);
    let (primary_shifted, primary_did_shift) = shift_cross_axis(primary_raw, primary_side, safe);
    let (opposite_shifted, opposite_did_shift) =
        shift_cross_axis(opposite_raw, opposite_side, safe);
    let candidates = [
        Candidate {
            rect: primary_raw,
            side: primary_side,
            flipped: false,
            shifted_variant: false,
            did_shift: false,
        },
        Candidate {
            rect: opposite_raw,
            side: opposite_side,
            flipped: true,
            shifted_variant: false,
            did_shift: false,
        },
        Candidate {
            rect: primary_shifted,
            side: primary_side,
            flipped: false,
            shifted_variant: true,
            did_shift: primary_did_shift,
        },
        Candidate {
            rect: opposite_shifted,
            side: opposite_side,
            flipped: true,
            shifted_variant: true,
            did_shift: opposite_did_shift,
        },
    ];

    let mut chosen = candidates
        .iter()
        .copied()
        .find(|candidate| fits_safe(candidate.rect, safe));
    if chosen.is_none() {
        // 都不完整放得下：选可见面积最大的候选；面积并列时按候选顺序稳定取先者。
        let mut best = candidates[0];
        let mut best_area = visible_area(best.rect, safe);
        for candidate in &candidates[1..] {
            let area = visible_area(candidate.rect, safe);
            if area > best_area + FIT_EPSILON {
                best = *candidate;
                best_area = area;
            }
        }
        chosen = Some(best);
    }
    let chosen = chosen.unwrap_or(candidates[0]);
    let rect = if fits_safe(chosen.rect, safe) {
        // 放得下的候选完整位于安全区内；零尺寸候选也能保留自己的原点（intersect 会把零面积视为无交集）。
        chosen.rect
    } else {
        chosen
            .rect
            .intersect(&safe)
            .unwrap_or_else(|| Rect::new(safe.origin.x, safe.origin.y, 0.0, 0.0))
    };
    PositionResult {
        rect,
        side: chosen.side,
        align,
        flipped: chosen.flipped,
        shifted: chosen.shifted_variant && chosen.did_shift,
        max_size: safe.size,
        visible_area: visible_area(chosen.rect, safe),
    }
}

/// 浮层的语义层级（映射到主题的 `layer.*` token；数值只决定相对顺序，不是业务优先级）。
///
/// `Base`（layer.base=0）供与普通内容同层但需要浮层生命周期/定位的条目使用；`Popover`（100）用于菜单、
/// 选择、弹出面板、Tooltip；`Modal`（200）用于对话框/模态；`Toast`（300）用于窗口 Toast 宿主区域。
/// 层级顺序由 [`OverlayHost::effective_order`] 管理：[`LayerValues::from_theme`] 解析主题里的实际数值。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OverlayLayer {
    /// layer.base（缺省 0）。
    Base,
    /// layer.popover（缺省 100）。
    Popover,
    /// layer.modal（缺省 200）。
    Modal,
    /// layer.toast（缺省 300）。
    Toast,
}

impl OverlayLayer {
    /// 四个层级。
    pub const ALL: [Self; 4] = [Self::Base, Self::Popover, Self::Modal, Self::Toast];

    /// 稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Popover => "popover",
            Self::Modal => "modal",
            Self::Toast => "toast",
        }
    }

    /// 该层在 base.css 缺省主题里的数值（layer.base=0、popover=100、modal=200、toast=300）。
    #[must_use]
    pub const fn default_value(self) -> f64 {
        match self {
            Self::Base => 0.0,
            Self::Popover => 100.0,
            Self::Modal => 200.0,
            Self::Toast => 300.0,
        }
    }
}

impl fmt::Display for OverlayLayer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// 四层散值：从主题快照解析的 `layer.base/popover/modal/toast` 数值（dp 无关的纯数）。
///
/// 构造时净化：非有限或负值回落到对应层的缺省值（0/100/200/300），因此 [`LayerValues::value`] 永远是
/// 有限非负数，有效排序使用 `total_cmp` 仍保持确定性。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerValues {
    /// layer.base 的解析值。
    base: f64,
    /// layer.popover 的解析值。
    popover: f64,
    /// layer.modal 的解析值。
    modal: f64,
    /// layer.toast 的解析值。
    toast: f64,
}

impl LayerValues {
    /// base.css 缺省主题的层级值（0/100/200/300）。
    pub const DEFAULT: Self = Self {
        base: 0.0,
        popover: 100.0,
        modal: 200.0,
        toast: 300.0,
    };

    /// 显式给出四层数值（非有限或负值回落到缺省值）。
    #[must_use]
    pub fn new(base: f64, popover: f64, modal: f64, toast: f64) -> Self {
        fn clean(value: f64, fallback: f64) -> f64 {
            if value.is_finite() && value >= 0.0 {
                value
            } else {
                fallback
            }
        }
        Self {
            base: clean(base, OverlayLayer::Base.default_value()),
            popover: clean(popover, OverlayLayer::Popover.default_value()),
            modal: clean(modal, OverlayLayer::Modal.default_value()),
            toast: clean(toast, OverlayLayer::Toast.default_value()),
        }
    }

    /// 从已预热主题快照解析 `layer.*` 四个 token（`gelv_theme` 角色清单保证存在）。
    #[must_use]
    pub fn from_theme(theme: &Theme) -> Self {
        let snapshot = theme.snapshot();
        Self::new(
            snapshot.get(tokens::LAYER_BASE).get(),
            snapshot.get(tokens::LAYER_POPOVER).get(),
            snapshot.get(tokens::LAYER_MODAL).get(),
            snapshot.get(tokens::LAYER_TOAST).get(),
        )
    }

    /// 某一层的数值。
    #[must_use]
    pub const fn value(&self, layer: OverlayLayer) -> f64 {
        match layer {
            OverlayLayer::Base => self.base,
            OverlayLayer::Popover => self.popover,
            OverlayLayer::Modal => self.modal,
            OverlayLayer::Toast => self.toast,
        }
    }

    /// `layer.base` 的解析值。
    #[must_use]
    pub const fn base(&self) -> f64 {
        self.base
    }

    /// `layer.popover` 的解析值。
    #[must_use]
    pub const fn popover(&self) -> f64 {
        self.popover
    }

    /// `layer.modal` 的解析值。
    #[must_use]
    pub const fn modal(&self) -> f64 {
        self.modal
    }

    /// `layer.toast` 的解析值。
    #[must_use]
    pub const fn toast(&self) -> f64 {
        self.toast
    }
}

impl Default for LayerValues {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// 浮层条目的稳定键（同窗口内唯一；页面/运行时用来关联节点与宿主条目）。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OverlayKey(String);

impl OverlayKey {
    /// 用字符串键构造（空/纯空白键在 [`OverlayHost::open`] 里是校验错误）。
    #[must_use]
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    /// 键的字符串视图。
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for OverlayKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<&str> for OverlayKey {
    fn from(key: &str) -> Self {
        Self(key.to_owned())
    }
}

impl From<String> for OverlayKey {
    fn from(key: String) -> Self {
        Self(key)
    }
}

impl AsRef<str> for OverlayKey {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// 浮层生命周期状态（overlays.md `6.1；Closed 的条目不在宿主里，查询不存在的键得到 Closed）。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OverlayState {
    /// 关闭：不在宿主中、不绘制、不占焦点/语义（查询不存在的条目时返回）。
    Closed,
    /// 已测量并定位、等待展示（运行时在首帧展示后调用 [`OverlayHost::show`]）。
    Opening,
    /// 已展示：焦点/无障碍语义同步建立，可接收输入（按层级/模态规则）。
    Open,
    /// 关闭中：不再接受指针/键盘激活，焦点已按规则归还/转移；退场结束后由 [`OverlayHost::finish_close`] 移除。
    Closing,
}

impl OverlayState {
    /// 稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::Opening => "opening",
            Self::Open => "open",
            Self::Closing => "closing",
        }
    }
}

impl fmt::Display for OverlayState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// 打开浮层的触发来源（防误触依据；运行时把真实来源传入 [`OverlayHost::open`]）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OpenTrigger {
    /// 程序化打开（父层状态、页面逻辑、测试）。
    #[default]
    Programmatic,
    /// 键盘激活（Enter/Space/快捷键；没有 pointer press 序列，可被后续任意指针点击外部关闭）。
    Keyboard,
    /// 指针激活：携带打开那次 press 的序列号（同一序列的 release 不能立即被当作外部点击）。
    Pointer {
        /// 触发打开的那次 pointer press 的序列号（由运行时递增分配；按下与释放沿用同一序列）。
        press_sequence: u64,
    },
}

/// 浮层的焦点/键盘策略（与 [`FocusModel`] 的接点；由运行时按浮层类型配置）。
///
/// - 模态：`trap(true)` + `move_focus(true)` + `opener`（触发者）+ 可选 `initial`；
///   [`OverlayHost::show`] 用 `FocusModel::open_scope` 进入陷阱，背景目标对键盘/语义 inert。
/// - Menu/Select 等需要键盘操作的非模态浮层：`trap(false)` + `move_focus(true)` + `opener`（触发按钮）；
///   打开时焦点进入 `initial` 或该作用域第一个启用可聚焦成员；Tab 离开由 KeyDispatcher 关闭并继续。
/// - 普通 Popover `focus_content(false)`：`move_focus(false)`，只登记作用域不移动焦点；Esc 关闭"当前焦点
///   所在浮层"——焦点仍在触发者（作用域外）时焦点层不把它当作浮层内导航目标，符合"不抢焦点"。
/// - Tooltip：`trap(false)` + `move_focus(false)`，且不设 opener（不参与 Esc 的浮层范围拦截）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlayFocusPolicy {
    /// 焦点作用域 id；缺省由键派生（`overlay:<key>`）。
    scope: Option<ScopeId>,
    /// 外层焦点作用域；缺省取父浮层的作用域（嵌套浮层的焦点作用域随之嵌套）。
    parent_scope: Option<ScopeId>,
    /// 是否建立焦点陷阱（模态必须为 true；非模态必须为 false）。
    trap: bool,
    /// 关闭后归还焦点的打开者（触发控件）。
    opener: Option<FocusId>,
    /// 打开时声明的初始焦点（必须位于本作用域内；缺省取第一个启用可聚焦成员）。
    initial: Option<FocusId>,
    /// 非陷阱浮层是否把初始焦点移入内容（Popover `focus_content` / Menu / Select 为 true）。
    move_focus: bool,
}

impl OverlayFocusPolicy {
    /// 新建策略：无自定作用域、非陷阱、移动焦点（`move_focus = true`）、无 opener/initial。
    #[must_use]
    pub fn new() -> Self {
        Self {
            scope: None,
            parent_scope: None,
            trap: false,
            opener: None,
            initial: None,
            move_focus: true,
        }
    }

    /// 指定焦点作用域 id（缺省为 `overlay:<key>`）。
    #[must_use]
    pub fn scope(mut self, scope: impl Into<ScopeId>) -> Self {
        self.scope = Some(scope.into());
        self
    }

    /// 指定外层焦点作用域（缺省取父浮层作用域）。
    #[must_use]
    pub fn parent_scope(mut self, parent: impl Into<ScopeId>) -> Self {
        self.parent_scope = Some(parent.into());
        self
    }

    /// 设置焦点陷阱（模态 true、非模态 false；与 [`OverlayOptions`] 的模态性必须一致）。
    #[must_use]
    pub const fn trap(mut self, trap: bool) -> Self {
        self.trap = trap;
        self
    }

    /// 设置关闭后归还焦点的打开者。
    #[must_use]
    pub fn opener(mut self, opener: impl Into<FocusId>) -> Self {
        self.opener = Some(opener.into());
        self
    }

    /// 设置打开时声明的初始焦点。
    #[must_use]
    pub fn initial(mut self, initial: impl Into<FocusId>) -> Self {
        self.initial = Some(initial.into());
        self
    }

    /// 非陷阱浮层是否把初始焦点移入内容；陷阱作用域总是进入内部成员。
    #[must_use]
    pub const fn move_focus(mut self, move_focus: bool) -> Self {
        self.move_focus = move_focus;
        self
    }

    /// 自定作用域 id（未指定为 None）。
    #[must_use]
    pub fn scope_id(&self) -> Option<&ScopeId> {
        self.scope.as_ref()
    }

    /// 自定外层作用域 id（未指定为 None）。
    #[must_use]
    pub fn parent_scope_id(&self) -> Option<&ScopeId> {
        self.parent_scope.as_ref()
    }

    /// 是否建立焦点陷阱。
    #[must_use]
    pub const fn is_trap(&self) -> bool {
        self.trap
    }

    /// 打开者。
    #[must_use]
    pub fn opener_id(&self) -> Option<&FocusId> {
        self.opener.as_ref()
    }

    /// 声明的初始焦点。
    #[must_use]
    pub fn initial_id(&self) -> Option<&FocusId> {
        self.initial.as_ref()
    }

    /// 是否把初始焦点移入内容。
    #[must_use]
    pub const fn moves_focus(&self) -> bool {
        self.move_focus
    }

    /// 对某个浮层键解析最终焦点作用域 id：自定作用域优先，否则 `overlay:<key>`。
    #[must_use]
    pub fn scope_for(&self, key: &OverlayKey) -> ScopeId {
        self.scope
            .clone()
            .unwrap_or_else(|| ScopeId::new(format!("overlay:{}", key.as_str())))
    }
}

impl Default for OverlayFocusPolicy {
    fn default() -> Self {
        Self::new()
    }
}

/// 浮层条目的可配置项（层、父链、模态/交互、关闭策略、焦点策略）。
///
/// 用 [`OverlayOptions::popover`]/[`OverlayOptions::modal`]/[`OverlayOptions::toast`]/
/// [`OverlayOptions::tooltip`] 或 [`OverlayOptions::new`] 起步再链式覆盖；模态性由层决定（`new(OverlayLayer::Modal)`
/// 即模态并启用焦点陷阱），`modal` 字段与 `layer == Modal` 以及 `focus.trap` 必须一致（[`OverlayHost::open`]
/// 校验并返回可读 [`UiError`]）。
#[allow(clippy::struct_excessive_bools)] // 关闭策略与交互性是独立开关，语义上不适合合并成枚举。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlayOptions {
    /// 语义层级。
    layer: OverlayLayer,
    /// 父浮层键（子浮层排在父链之上，并随父浮层关闭）。
    parent: Option<OverlayKey>,
    /// 是否模态（必须与 `layer == Modal` 一致）。
    modal: bool,
    /// 是否接收指针（非交互 Tooltip 为 false；Toast 区域由运行时按是否存在可交互 Toast 切换）。
    interactive: bool,
    /// Esc 是否产生关闭意图。
    dismiss_on_escape: bool,
    /// 外部点击/遮罩点击是否产生关闭意图。
    dismiss_on_outside_press: bool,
    /// 锚点丢失是否关闭（默认 true；策略可关）。
    close_on_anchor_lost: bool,
    /// 焦点/键盘策略。
    focus: OverlayFocusPolicy,
}

impl OverlayOptions {
    /// 按层级创建缺省选项：模态（Modal 层）带焦点陷阱；Toast 层默认不响应 Esc/外点/锚点丢失且不移动焦点；
    /// 其余层为非模态可交互、Esc 与外点可关、锚点丢失默认关闭、焦点策略 `move_focus = true`。
    #[must_use]
    pub fn new(layer: OverlayLayer) -> Self {
        let modal = layer == OverlayLayer::Modal;
        let toast = layer == OverlayLayer::Toast;
        let focus = if modal {
            OverlayFocusPolicy::new().trap(true)
        } else if toast {
            OverlayFocusPolicy::new().move_focus(false)
        } else {
            OverlayFocusPolicy::new()
        };
        Self {
            layer,
            parent: None,
            modal,
            interactive: true,
            dismiss_on_escape: !toast,
            dismiss_on_outside_press: !toast,
            close_on_anchor_lost: !toast,
            focus,
        }
    }

    /// 非模态浮层（Popover/Menu/Select 的机制层）：Popover 层、非模态、可交互、Esc/外点可关、锚点丢失关闭。
    #[must_use]
    pub fn popover() -> Self {
        Self::new(OverlayLayer::Popover)
    }

    /// 模态浮层（Dialog 的机制层）：Modal 层、模态、焦点陷阱、Esc/外点可关（默认；危险确认可关外点）。
    #[must_use]
    pub fn modal() -> Self {
        Self::new(OverlayLayer::Modal)
    }

    /// Toast 区域条目：Toast 层、非模态、可交互（运行时按模态/是否有可交互 Toast 调 [`OverlayHost::set_interactive`]），
    /// 不响应 Esc/外点/锚点丢失、不移动焦点。
    #[must_use]
    pub fn toast() -> Self {
        Self::new(OverlayLayer::Toast)
    }

    /// Tooltip 条目：Popover 层、非模态、不可交互、不响应外点、Esc 由运行时按显示模型处理、
    /// 不移动焦点且不设 opener（不抢焦点、不拦截 Esc）。
    #[must_use]
    pub fn tooltip() -> Self {
        let mut options = Self::new(OverlayLayer::Popover);
        options.interactive = false;
        options.dismiss_on_outside_press = false;
        options.close_on_anchor_lost = true;
        options.focus = OverlayFocusPolicy::new().move_focus(false);
        options
    }

    /// 设置父浮层键。
    #[must_use]
    pub fn parent(mut self, parent: impl Into<OverlayKey>) -> Self {
        self.parent = Some(parent.into());
        self
    }

    /// 设置是否接收指针。
    #[must_use]
    pub const fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// 设置 Esc 是否关闭。
    #[must_use]
    pub const fn dismiss_on_escape(mut self, allow: bool) -> Self {
        self.dismiss_on_escape = allow;
        self
    }

    /// 设置外部点击/遮罩点击是否关闭。
    #[must_use]
    pub const fn dismiss_on_outside_press(mut self, allow: bool) -> Self {
        self.dismiss_on_outside_press = allow;
        self
    }

    /// 设置锚点丢失是否关闭（默认 true）。
    #[must_use]
    pub const fn close_on_anchor_lost(mut self, close: bool) -> Self {
        self.close_on_anchor_lost = close;
        self
    }

    /// 设置焦点/键盘策略。
    #[must_use]
    pub fn focus(mut self, focus: OverlayFocusPolicy) -> Self {
        self.focus = focus;
        self
    }

    /// 语义层级。
    #[must_use]
    pub const fn layer(&self) -> OverlayLayer {
        self.layer
    }

    /// 父浮层键。
    #[must_use]
    pub fn parent_key(&self) -> Option<&OverlayKey> {
        self.parent.as_ref()
    }

    /// 是否模态。
    #[must_use]
    pub const fn is_modal(&self) -> bool {
        self.modal
    }

    /// 是否接收指针。
    #[must_use]
    pub const fn is_interactive(&self) -> bool {
        self.interactive
    }

    /// Esc 是否关闭。
    #[must_use]
    pub const fn dismisses_on_escape(&self) -> bool {
        self.dismiss_on_escape
    }

    /// 外部点击是否关闭。
    #[must_use]
    pub const fn dismisses_on_outside_press(&self) -> bool {
        self.dismiss_on_outside_press
    }

    /// 锚点丢失是否关闭。
    #[must_use]
    pub const fn closes_on_anchor_lost(&self) -> bool {
        self.close_on_anchor_lost
    }

    /// 焦点/键盘策略。
    #[must_use]
    pub const fn focus_policy(&self) -> &OverlayFocusPolicy {
        &self.focus
    }
}

/// 一次关闭请求的唯一意图：交给运行时按契约 `3.3 调对应节点的回调。
///
/// 同一浮层的同一打开/关闭周期最多返回一个意图；重复请求、Closing 中或不存在都返回 None。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DismissIntent {
    /// 要关闭的浮层键。
    pub overlay: OverlayKey,
    /// 关闭原因（全部 DismissReason 变体都可出现）。
    pub reason: DismissReason,
}

/// 宿主条目的只读快照（查询用纯值；不暴露内部可变引用）。
#[allow(clippy::struct_excessive_bools)]
// 只读快照忠实反映模态/交互/可见性/输入资格/三项关闭策略等独立布尔事实。
#[derive(Clone, Debug, PartialEq)]
pub struct OverlayInfo {
    /// 稳定键。
    pub key: OverlayKey,
    /// 语义层级。
    pub layer: OverlayLayer,
    /// 父浮层键。
    pub parent: Option<OverlayKey>,
    /// 生命周期状态。
    pub state: OverlayState,
    /// 打开顺序（宿主单调递增；重开中断退场时取新值）。
    pub order: u64,
    /// 有效层级值（自身层与父链层值的最大者；排序用）。
    pub effective_layer: f64,
    /// 最近一次记录的锚点矩形（窗口坐标 dp）。
    pub anchor: Option<Rect>,
    /// 最近一次的定位结果。
    pub position: PositionResult,
    /// 打开触发来源（防误触依据）。
    pub open_trigger: OpenTrigger,
    /// 进入 Closing 时记录的关闭原因（未关闭为 None）。
    pub dismiss_reason: Option<DismissReason>,
    /// 是否模态。
    pub modal: bool,
    /// 是否接收指针（选项的当前值）。
    pub interactive: bool,
    /// 焦点作用域 id（[`OverlayHost::show`] 注册到 [`FocusModel`] 的作用域）。
    pub focus_scope: ScopeId,
    /// Esc 是否关闭。
    pub dismiss_on_escape: bool,
    /// 外部点击是否关闭。
    pub dismiss_on_outside_press: bool,
    /// 锚点丢失是否关闭。
    pub close_on_anchor_lost: bool,
    /// 语义/无障碍可见（Open 且在可访问范围内；信息型 Toast 在模态下仍可见）。
    pub semantic_visible: bool,
    /// 是否可接收输入（Open、可交互、可访问且位于最上层相关输入链；可交互 Toast 在模态下不可接收）。
    pub can_receive_input: bool,
}

/// 窗口级浮层宿主：注册、更新、移除、重排与关闭策略的纯状态机（不绘制、不读时钟、不直接调回调）。
///
/// 条目按到达顺序存放在内部表中，查找/排序都按 [`OverlayKey`] 进行；[`OverlayHost::effective_order`]
/// 是绘制与命中的权威顺序（自下而上）。
#[derive(Clone, Debug)]
pub struct OverlayHost {
    /// 四层解析值。
    layers: LayerValues,
    /// 当前条目（Opening/Open/Closing；Closed 的条目已移除）。
    entries: Vec<OverlayEntry>,
    /// 下一个打开顺序号。
    next_order: u64,
}

/// 宿主内部条目：键、选项、生命周期状态、锚点/定位与打开来源。
#[derive(Clone, Debug)]
struct OverlayEntry {
    /// 稳定键。
    key: OverlayKey,
    /// 选项。
    options: OverlayOptions,
    /// 生命周期状态（不会存 Closed）。
    state: OverlayState,
    /// 打开顺序（宿主单调递增，同层后开在上）。
    order: u64,
    /// 锚点矩形。
    anchor: Option<Rect>,
    /// 定位结果。
    position: PositionResult,
    /// 打开来源。
    open_trigger: OpenTrigger,
    /// 关闭原因（进入 Closing 时写入；重开时清空）。
    dismiss_reason: Option<DismissReason>,
}

impl OverlayHost {
    /// 新建空宿主（只登记层值；条目由 [`OverlayHost::open`] 加入）。
    #[must_use]
    pub fn new(layers: LayerValues) -> Self {
        Self {
            layers,
            entries: Vec::new(),
            next_order: 0,
        }
    }

    /// 宿主当前的层级值。
    #[must_use]
    pub fn layers(&self) -> LayerValues {
        self.layers
    }

    /// 条目下标（按到达顺序）；不存在为 None。
    fn index_of(&self, key: &OverlayKey) -> Option<usize> {
        self.entries.iter().position(|entry| &entry.key == key)
    }

    /// 只读条目。
    fn entry(&self, key: &OverlayKey) -> Option<&OverlayEntry> {
        self.index_of(key).map(|index| &self.entries[index])
    }

    /// 父链祖先（自键本身起：键、父、祖父…，带环保护）。
    fn raw_chain(&self, key: &OverlayKey) -> Vec<OverlayKey> {
        let mut chain = Vec::new();
        let mut cursor = Some(key.clone());
        let mut guard = 0usize;
        while let Some(current) = cursor {
            chain.push(current.clone());
            if guard > self.entries.len() {
                break;
            }
            cursor = self
                .entry(&current)
                .and_then(|entry| entry.options.parent.clone());
            guard += 1;
        }
        chain
    }

    /// 浮层自身层值与祖先层值的最大值（递归定义：effective(child) = max(layer(child), effective(parent))）。
    fn effective_layer_value(&self, key: &OverlayKey) -> f64 {
        let mut value = self
            .entry(key)
            .map_or(0.0, |entry| self.layers.value(entry.options.layer));
        // 用指向条目表的只读父链引用遍历（含环保护），不克隆父键。
        let mut current: Option<&OverlayKey> = self
            .entry(key)
            .and_then(|entry| entry.options.parent.as_ref());
        let mut guard = 0usize;
        while let Some(parent) = current {
            if guard > self.entries.len() {
                break;
            }
            let Some(entry) = self.entry(parent) else {
                break;
            };
            value = value.max(self.layers.value(entry.options.layer));
            current = entry.options.parent.as_ref();
            guard += 1;
        }
        value
    }

    /// 父链等价判断：candidate 是否位于 ancestor 的子树中（含自身）。
    fn in_subtree(&self, candidate: &OverlayKey, ancestor: &OverlayKey) -> bool {
        if candidate == ancestor {
            return true;
        }
        let mut cursor = self
            .entry(candidate)
            .and_then(|entry| entry.options.parent.clone());
        let mut guard = 0usize;
        while let Some(parent) = cursor {
            if &parent == ancestor {
                return true;
            }
            if guard > self.entries.len() {
                break;
            }
            cursor = self
                .entry(&parent)
                .and_then(|entry| entry.options.parent.clone());
            guard += 1;
        }
        false
    }

    /// 校验打开参数：键非空、模态性与层/陷阱一致、父浮层存在且不成环。
    fn validate_open(&self, key: &OverlayKey, options: &OverlayOptions) -> Result<(), UiError> {
        if key.as_str().trim().is_empty() {
            return Err(UiError::new("浮层 key 不能为空"));
        }
        if options.modal != (options.layer == OverlayLayer::Modal) {
            return Err(UiError::new(format!(
                "浮层「{key}」的模态选项与层级不一致：模态浮层必须使用 layer.modal 层"
            )));
        }
        if options.modal != options.focus.is_trap() {
            return Err(UiError::new(format!(
                "浮层「{key}」的模态性必须与焦点陷阱一致：模态浮层启用 trap，非模态浮层不启用 trap"
            )));
        }
        if let Some(parent) = &options.parent {
            if parent == key {
                return Err(UiError::new(format!("浮层「{key}」不能把自己设为父浮层")));
            }
            if self.entry(parent).is_none() {
                return Err(UiError::new(format!(
                    "浮层「{key}」的父浮层「{parent}」不存在"
                )));
            }
            if self.in_subtree(parent, key) {
                return Err(UiError::new(format!(
                    "浮层「{key}」的父链成环：父浮层「{parent}」位于它的子树中"
                )));
            }
        }
        Ok(())
    }

    /// 打开或重开浮层（overlays.md `6.1）：登记为 Opening 并等待首帧展示。
    ///
    /// 返回 `Ok(true)` 表示开始了一个新的打开周期（新插入，或 Closing 中中断退场重新打开：取新的打开顺序、
    /// 清空关闭原因、替换触发来源）；返回 `Ok(false)` 表示该键已处于 Opening/Open：幂等，不重复实例、不重置
    /// 打开顺序，只更新锚点与定位结果（便于运行时把最新的测量结果写回）。
    ///
    /// # Errors
    ///
    /// 键为空/纯空白；模态选项与层级或焦点陷阱不一致；父浮层不存在、等于自己或父链成环时返回可读
    /// [`UiError`]（中文消息，不改动宿主状态）。
    pub fn open(
        &mut self,
        key: impl Into<OverlayKey>,
        options: OverlayOptions,
        anchor: Option<Rect>,
        position: PositionResult,
        trigger: OpenTrigger,
    ) -> Result<bool, UiError> {
        let key = key.into();
        self.validate_open(&key, &options)?;
        if let Some(index) = self.index_of(&key) {
            if self.entries[index].state == OverlayState::Closing {
                let order = self.next_order;
                self.next_order += 1;
                let entry = &mut self.entries[index];
                entry.options = options;
                entry.state = OverlayState::Opening;
                entry.order = order;
                entry.anchor = anchor;
                entry.position = position;
                entry.open_trigger = trigger;
                entry.dismiss_reason = None;
                return Ok(true);
            }
            let entry = &mut self.entries[index];
            entry.anchor = anchor;
            entry.position = position;
            return Ok(false);
        }
        let order = self.next_order;
        self.next_order += 1;
        self.entries.push(OverlayEntry {
            key,
            options,
            state: OverlayState::Opening,
            order,
            anchor,
            position,
            open_trigger: trigger,
            dismiss_reason: None,
        });
        Ok(true)
    }

    /// 首帧展示完成：Opening -> Open，并按焦点策略建立焦点作用域（模态/`move_focus` 进入内部，其余只登记）。
    ///
    /// 返回 true 表示本次从 Opening 进入 Open（建立了焦点/语义同步点）；非 Opening 状态返回 false（幂等）。
    /// `trap(true)` 或 `move_focus(true)` 用 [`FocusModel::open_scope`]：陷阱作用域使背景目标 inert、焦点进入
    /// 声明初始项或第一个启用可聚焦成员；`move_focus(false)` 用 [`FocusModel::register_scope`] 不移动焦点。
    pub fn show(&mut self, key: &OverlayKey, focus: &mut FocusModel) -> bool {
        let Some(index) = self.index_of(key) else {
            return false;
        };
        if self.entries[index].state != OverlayState::Opening {
            return false;
        }
        let policy = self.entries[index].options.focus.clone();
        let dismiss_on_escape = self.entries[index].options.dismiss_on_escape;
        let scope_id = policy.scope_for(key);
        let parent_scope = policy.parent_scope_id().cloned().or_else(|| {
            self.entries[index]
                .options
                .parent
                .as_ref()
                .and_then(|parent| self.entry(parent))
                .map(|parent| parent.options.focus.scope_for(&parent.key))
        });
        let mut scope = FocusScope::new(scope_id)
            .trap(policy.is_trap())
            .dismiss_on_escape(dismiss_on_escape);
        if let Some(parent) = parent_scope {
            scope = scope.parent(parent);
        }
        if let Some(opener) = policy.opener_id() {
            scope = scope.opener(opener.clone());
        }
        if let Some(initial) = policy.initial_id() {
            scope = scope.initial(initial.clone());
        }
        if policy.is_trap() || policy.moves_focus() {
            let _ = focus.open_scope(scope);
        } else {
            focus.register_scope(scope);
        }
        self.entries[index].state = OverlayState::Open;
        true
    }

    /// 请求关闭一个浮层（唯一意图）：仅 Opening/Open 可关闭，进入 Closing、记录原因并关闭/归还焦点作用域。
    ///
    /// 策略校验：`Escape` 需 `dismiss_on_escape`、`OutsidePress` 需 `dismiss_on_outside_press`、`AnchorLost`
    /// 需 `close_on_anchor_lost`；`TriggerActivated`/`CloseButton`/`Programmatic` 总是允许。同一打开周期内
    /// 重复请求、Closing 或不存在返回 None（不会重复发关闭事件）。关闭时调用 [`FocusModel::close_scope`]：
    /// 焦点在该作用域内则归还 opener 或按回退链落点，不在则只移除作用域。
    pub fn request_dismiss(
        &mut self,
        key: &OverlayKey,
        reason: DismissReason,
        focus: &mut FocusModel,
    ) -> Option<DismissIntent> {
        let index = self.index_of(key)?;
        if !matches!(
            self.entries[index].state,
            OverlayState::Opening | OverlayState::Open
        ) {
            return None;
        }
        let options = &self.entries[index].options;
        let allowed = match reason {
            DismissReason::Escape => options.dismiss_on_escape,
            DismissReason::OutsidePress => options.dismiss_on_outside_press,
            DismissReason::AnchorLost => options.close_on_anchor_lost,
            DismissReason::TriggerActivated
            | DismissReason::CloseButton
            | DismissReason::Programmatic => true,
        };
        if !allowed {
            return None;
        }
        self.entries[index].state = OverlayState::Closing;
        self.entries[index].dismiss_reason = Some(reason);
        let scope = self.entries[index].options.focus.scope_for(key);
        let _ = focus.close_scope(&scope);
        Some(DismissIntent {
            overlay: key.clone(),
            reason,
        })
    }

    /// 按焦点作用域请求关闭（运行时把 `KeyCommand::DismissOverlay { scope }` 映射到这里）。
    ///
    /// Esc 用 [`DismissReason::Escape`]；非模态浮层 Tab 离开用 [`DismissReason::Programmatic`]（DismissReason
    /// 无 TabOut 变体）。作用域不属于任何条目或不可关闭时返回 None；幂等由 [`OverlayHost::request_dismiss`] 保证。
    ///
    /// 与 [`focus`] 模块的接点：`KeyDispatcher` 对模态内焦点返回顶层模态作用域（`overlay_scope_for_focus`），
    /// 对非模态浮层内焦点返回该浮层作用域。为满足 overlays.md `5.2「Esc 关闭当前焦点所在的浮层（或顶层模态）」，
    /// 本方法再按当前焦点所在的**最近浮层作用域**解析：焦点位于该作用域内嵌的更深浮层（例如 Dialog 里打开的
    /// Select 菜单）时，先关闭那个更深的浮层（焦点归还它的 opener），下一次 Esc 再关闭该作用域本身。
    /// 焦点不在任何内嵌浮层作用域时按传入作用域对应条目关闭。
    pub fn request_dismiss_for_scope(
        &mut self,
        scope: &ScopeId,
        reason: DismissReason,
        focus: &mut FocusModel,
    ) -> Option<DismissIntent> {
        let target_scope = self
            .nearest_overlay_scope_for_focus(scope, focus)
            .unwrap_or_else(|| scope.clone());
        let key = self.key_for_scope(&target_scope)?;
        self.request_dismiss(&key, reason, focus)
    }

    /// 焦点所在且位于 base 作用域子树内的最近浮层作用域（含 base 自身）；没有则 None。
    fn nearest_overlay_scope_for_focus(
        &self,
        base: &ScopeId,
        focus: &FocusModel,
    ) -> Option<ScopeId> {
        let base_key = self.key_for_scope(base)?;
        let focused = focus.focused()?;
        let target = focus.target(focused)?;
        let start = target.scope_id()?.clone();
        for scope_id in focus.scope_chain(&start) {
            if let Some(key) = self.key_for_scope(&scope_id)
                && (key == base_key || self.in_subtree(&key, &base_key))
            {
                return Some(scope_id);
            }
        }
        None
    }

    /// 关闭某浮层的全部子浮层（Opening/Open 的子条目）：按有效顺序自上而下，以 [`DismissReason::Programmatic`]
    /// 逐个进入 Closing，返回全部意图（每个子浮层至多一个）。
    ///
    /// 运行时在关闭父浮层前调用它，先分发子浮层意图再调 [`OverlayHost::request_dismiss`] 关闭父浮层，保证
    /// 每个浮层只收到一次关闭事件且不残留孤立子浮层。已处于 Closing 的子条目不会再产生意图。
    pub fn close_descendants(
        &mut self,
        key: &OverlayKey,
        focus: &mut FocusModel,
    ) -> Vec<DismissIntent> {
        let mut children = self.descendants(key);
        let mut intents = Vec::new();
        while let Some(child) = children.pop() {
            if let Some(intent) = self.request_dismiss(&child, DismissReason::Programmatic, focus) {
                intents.push(intent);
            }
        }
        intents
    }

    /// 退场结束：把 Closing 条目从宿主移除（返回 true）；非 Closing 或不存在返回 false。
    ///
    /// 调用后该键回到 [`OverlayState::Closed`]，不再绘制、不占焦点/语义；需要重新显示时由父层再次
    /// [`OverlayHost::open`] 开始新的打开周期（不叠加实例、不泄漏计时器/监听）。
    pub fn finish_close(&mut self, key: &OverlayKey) -> bool {
        let Some(index) = self.index_of(key) else {
            return false;
        };
        if self.entries[index].state != OverlayState::Closing {
            return false;
        }
        self.entries.remove(index);
        true
    }

    /// 定位/锚点更新（窗口 resize、滚动、布局变化、DPI 改变时由运行时调用）：不改变状态、顺序、焦点与
    /// 关闭策略，只更新锚点与定位结果；条目存在即返回 true。
    pub fn reposition(
        &mut self,
        key: &OverlayKey,
        anchor: Option<Rect>,
        position: PositionResult,
    ) -> bool {
        let Some(index) = self.index_of(key) else {
            return false;
        };
        self.entries[index].anchor = anchor;
        self.entries[index].position = position;
        true
    }

    /// 切换条目的可交互性（Toast 区域在模态开关/是否存在可交互 Toast 时由运行时切换）；条目存在返回 true。
    pub fn set_interactive(&mut self, key: &OverlayKey, interactive: bool) -> bool {
        let Some(index) = self.index_of(key) else {
            return false;
        };
        self.entries[index].options.interactive = interactive;
        true
    }

    /// 锚点被卸载/隐藏：默认（`close_on_anchor_lost`）请求以 [`DismissReason::AnchorLost`] 关闭。
    ///
    /// 条目没有记录锚点（程序化定位/模态）、不在 Opening/Open、策略关闭了锚点丢失关闭时返回 None。
    pub fn anchor_lost(
        &mut self,
        key: &OverlayKey,
        focus: &mut FocusModel,
    ) -> Option<DismissIntent> {
        let index = self.index_of(key)?;
        let entry = &self.entries[index];
        if entry.anchor.is_none()
            || !matches!(entry.state, OverlayState::Opening | OverlayState::Open)
            || !entry.options.close_on_anchor_lost
        {
            return None;
        }
        self.request_dismiss(key, DismissReason::AnchorLost, focus)
    }

    /// 外部指针按下（point 为窗口坐标 dp，press_sequence 为本次 press 的序列号，同一 press 的 release 沿用）：
    /// 命中策略时返回唯一关闭意图，否则 None（调用方继续把 press 路由给 [`OverlayHost::pointer_target`]）。
    ///
    /// 规则（overlays.md `6.3 防误触）：当前最上层可接收输入的非 Toast 浮层（及其父链）是相关链；
    /// 1) 链上任何条目的 Pointer 打开序列等于本次 press 序列——这是"打开那次 press"的按下/释放，返回 None；
    /// 2) 点在相关链最上层浮层的内容矩形内、或点在某个可接收输入的浮层（含 Toast 表面）矩形内 → 不属于外部；
    /// 3) 点在某条非模态浮层的锚点矩形内 → 该浮层以 [`DismissReason::TriggerActivated`] 关闭（再次点击锚点
    ///    切换关闭，模态下背景锚点不可达，按第 4 条处理）；
    /// 4) 否则若最上层浮层允许外部点击关闭 → [`DismissReason::OutsidePress`]（模态即遮罩点击），否则 None。
    ///
    /// 运行时应先调用本方法：返回 Some 意图时消费本次 press（不把点击同时送给父浮层内容），否则按
    /// [`OverlayHost::pointer_target`] 路由。
    pub fn outside_press(
        &mut self,
        point: Point,
        press_sequence: u64,
        focus: &mut FocusModel,
    ) -> Option<DismissIntent> {
        let top = self.top_input_key()?;
        let chain = self.raw_chain(&top);
        for key in &chain {
            if let Some(entry) = self.entry(key)
                && let OpenTrigger::Pointer {
                    press_sequence: open_seq,
                } = entry.open_trigger
                && open_seq == press_sequence
            {
                return None;
            }
        }
        if self
            .entry(&top)
            .is_some_and(|entry| entry.position.rect.contains(point))
        {
            return None;
        }
        if self.pointer_target(point).is_some() {
            return None;
        }
        for key in &chain {
            let Some(entry) = self.entry(key) else {
                continue;
            };
            if entry.options.modal {
                continue;
            }
            if entry.anchor.is_some_and(|anchor| anchor.contains(point)) {
                let key = key.clone();
                return self.request_dismiss(&key, DismissReason::TriggerActivated, focus);
            }
        }
        let entry = self.entry(&top)?;
        if entry.options.dismiss_on_outside_press {
            self.request_dismiss(&top, DismissReason::OutsidePress, focus)
        } else {
            None
        }
    }

    /// 键对应的条目状态；不存在的键返回 [`OverlayState::Closed`]。
    #[must_use]
    pub fn state(&self, key: &OverlayKey) -> OverlayState {
        match self.entry(key) {
            Some(entry) => entry.state,
            None => OverlayState::Closed,
        }
    }

    /// 条目只读快照；不存在返回 None。
    #[must_use]
    pub fn info(&self, key: &OverlayKey) -> Option<OverlayInfo> {
        let entry = self.entry(key)?;
        Some(OverlayInfo {
            key: entry.key.clone(),
            layer: entry.options.layer,
            parent: entry.options.parent.clone(),
            state: entry.state,
            order: entry.order,
            effective_layer: self.effective_layer_value(key),
            anchor: entry.anchor,
            position: entry.position,
            open_trigger: entry.open_trigger,
            dismiss_reason: entry.dismiss_reason,
            modal: entry.options.modal,
            interactive: entry.options.interactive,
            focus_scope: entry.options.focus.scope_for(key),
            dismiss_on_escape: entry.options.dismiss_on_escape,
            dismiss_on_outside_press: entry.options.dismiss_on_outside_press,
            close_on_anchor_lost: entry.options.close_on_anchor_lost,
            semantic_visible: self.semantic_visible(key),
            can_receive_input: self.can_receive_input(key),
        })
    }

    /// 有效绘制/命中顺序（自下而上）：层级值小在下、大在上；有效层级相同则打开顺序早的在下、晚的在上；
    /// 子浮层的有效层级取自身与父链层值的最大者，因此总排在父链之上（即使自身层 token 更小）。
    /// 包含 Opening/Closing 条目（退场动画期间仍在绘制，直到 [`OverlayHost::finish_close`] 移除）。
    #[must_use]
    pub fn effective_order(&self) -> Vec<OverlayKey> {
        let mut items: Vec<(&OverlayEntry, f64)> = self
            .entries
            .iter()
            .map(|entry| (entry, self.effective_layer_value(&entry.key)))
            .collect();
        items.sort_by(|left, right| {
            left.1
                .total_cmp(&right.1)
                .then_with(|| left.0.order.cmp(&right.0.order))
        });
        items
            .into_iter()
            .map(|(entry, _)| entry.key.clone())
            .collect()
    }

    /// 最上层条目（[`OverlayHost::effective_order`] 的最后一项）；空宿主为 None。
    #[must_use]
    pub fn topmost(&self) -> Option<OverlayKey> {
        self.effective_order().pop()
    }

    /// 最上层模态条目：Open 且模态、按有效顺序最高者（模态可嵌套，只有它的子树可访问）。没有打开模态时为 None。
    #[must_use]
    pub fn topmost_modal(&self) -> Option<OverlayKey> {
        let order = self.effective_order();
        order.into_iter().rev().find(|key| {
            self.entry(key)
                .is_some_and(|entry| entry.options.modal && entry.state == OverlayState::Open)
        })
    }

    /// 是否存在打开的模态（存在时背景对指针/键盘/辅助技术不可达）。
    #[must_use]
    pub fn background_inert(&self) -> bool {
        self.topmost_modal().is_some()
    }

    /// 浮层键的父链（自身、父、祖父…，自下而上到根）；键不存在时只返回自身。
    #[must_use]
    pub fn chain(&self, key: &OverlayKey) -> Vec<OverlayKey> {
        self.raw_chain(key)
    }

    /// 全部后代（任意深度，按有效顺序自下而上）；不含自身。
    #[must_use]
    pub fn descendants(&self, key: &OverlayKey) -> Vec<OverlayKey> {
        let descendants: std::collections::BTreeSet<OverlayKey> = self
            .entries
            .iter()
            .filter(|entry| &entry.key != key && self.in_subtree(&entry.key, key))
            .map(|entry| entry.key.clone())
            .collect();
        self.effective_order()
            .into_iter()
            .filter(|candidate| descendants.contains(candidate))
            .collect()
    }

    /// 语义/无障碍可见：条目处于 Open 且在可访问范围内——没有打开模态时全部可见；有模态时只有最上层
    /// 模态的子树（含模态自身与其子浮层）可见；Toast 层的**非交互**信息型 Toast 在模态下仍语义可见
    /// （仍播报、不进入模态焦点范围、不改变后台 inert；可交互 Toast 在模态期间由 Toast 宿主暂缓，不可见）。
    #[must_use]
    pub fn semantic_visible(&self, key: &OverlayKey) -> bool {
        let Some(entry) = self.entry(key) else {
            return false;
        };
        if entry.state != OverlayState::Open {
            return false;
        }
        match self.topmost_modal() {
            None => true,
            Some(modal) => {
                self.in_subtree(key, &modal)
                    || (entry.options.layer == OverlayLayer::Toast && !entry.options.interactive)
            }
        }
    }

    /// [`OverlayHost::semantic_visible`] 的别名（辅助技术可达）。
    #[must_use]
    pub fn accessible(&self, key: &OverlayKey) -> bool {
        self.semantic_visible(key)
    }

    /// 对指针/键盘/辅助技术不可达的条目的 inert 集合（按有效顺序）：未 Open 的（Opening/Closing）、
    /// 模态之外的非模态浮层、模态下的可交互 Toast（以及所有 Open 但不在可访问范围的条目）。
    #[must_use]
    pub fn inert_overlays(&self) -> Vec<OverlayKey> {
        self.effective_order()
            .into_iter()
            .filter(|key| !self.semantic_visible(key))
            .collect()
    }

    /// 当前最上层可接收输入的非 Toast 浮层（可交互、Open、语义可见、层不是 Toast）；没有则 None。
    fn top_input_key(&self) -> Option<OverlayKey> {
        let order = self.effective_order();
        order.into_iter().rev().find(|key| {
            self.entry(key).is_some_and(|entry| {
                entry.state == OverlayState::Open
                    && entry.options.interactive
                    && entry.options.layer != OverlayLayer::Toast
                    && self.semantic_visible(key)
            })
        })
    }

    /// 条目当前是否可接收输入（指针/键盘激活）：Open、`interactive`、语义可见，并且
    /// - 非 Toast：位于最上层相关输入链（最上层可接收输入的非 Toast 浮层及其祖先链）；
    /// - Toast：独立于模态链，Open 且可交互且语义可见（有模态时只能是非交互信息型，因此可交互 Toast
    ///   在模态期间不可接收输入）。
    #[must_use]
    pub fn can_receive_input(&self, key: &OverlayKey) -> bool {
        let Some(entry) = self.entry(key) else {
            return false;
        };
        if entry.state != OverlayState::Open
            || !entry.options.interactive
            || !self.semantic_visible(key)
        {
            return false;
        }
        if entry.options.layer == OverlayLayer::Toast {
            return true;
        }
        let Some(top) = self.top_input_key() else {
            return false;
        };
        self.raw_chain(&top)
            .iter()
            .any(|candidate| candidate == key)
    }

    /// 可接收输入的浮层（按有效顺序自下而上）。
    #[must_use]
    pub fn interactive_overlays(&self) -> Vec<OverlayKey> {
        self.effective_order()
            .into_iter()
            .filter(|key| self.can_receive_input(key))
            .collect()
    }

    /// 窗口坐标 point 的指针命中目标：按有效顺序自上而下，第一个可接收输入且内容矩形包含该点的浮层
    /// （包含 Toast 表面；非交互 Tooltip 与 Closing/Opening 条目不命中；模态背景不可达）。
    #[must_use]
    pub fn pointer_target(&self, point: Point) -> Option<OverlayKey> {
        let order = self.effective_order();
        order.into_iter().rev().find(|key| {
            self.can_receive_input(key)
                && self
                    .entry(key)
                    .is_some_and(|entry| entry.position.rect.contains(point))
        })
    }

    /// 浮层键对应的焦点作用域 id（条目存在时；自定作用域优先，否则 `overlay:<key>`）。
    #[must_use]
    pub fn scope_for(&self, key: &OverlayKey) -> Option<ScopeId> {
        self.entry(key)
            .map(|entry| entry.options.focus.scope_for(key))
    }

    /// 焦点作用域 id 对应的浮层键（第一个匹配的条目）。
    #[must_use]
    pub fn key_for_scope(&self, scope: &ScopeId) -> Option<OverlayKey> {
        self.entries
            .iter()
            .find(|entry| &entry.options.focus.scope_for(&entry.key) == scope)
            .map(|entry| entry.key.clone())
    }
}

impl Default for OverlayHost {
    fn default() -> Self {
        Self::new(LayerValues::DEFAULT)
    }
}

/// Tooltip 显示延迟：hover 触发后等待 400ms 再显示（键盘焦点触发可立即显示）。
///
/// overlays.md `7 / motion.md 只规定"hover 延迟显示、键盘焦点可立即出现"，未给数值；本任务冻结 400ms 为
/// 模型缺省常量，运行时可用 [`TooltipState::with_delay`] 覆盖（例如按用户设置或平台约定）。
pub const TOOLTIP_SHOW_DELAY: Duration = Duration::from_millis(400);

/// Tooltip 显示阶段（可见性是组件瞬态，没有 open 属性与回调）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TooltipPhase {
    /// 隐藏（初始、离开/失焦/Esc/锚点丢失之后）。
    Hidden,
    /// 已进入 hover 延迟，等待到点显示。
    Pending,
    /// 可见（hover 延迟已到或键盘焦点立即显示）。
    Visible,
}

/// 单个 Tooltip 的显示/隐藏计时模型（纯状态机；时间来自调用方传入的单调时钟读数）。
///
/// 规则（overlays.md `7、kernel-components Tooltip）：hover 进入后延迟显示（[`TOOLTIP_SHOW_DELAY`] 或自定），
/// 键盘焦点触发立即显示；离开/失焦/Esc/锚点丢失立即隐藏；hover 延迟中途失焦/离开则取消；隐藏期间不自动
/// 重新显示（Esc 之后要下一次 hover/focus 进入）；焦点优先于悬停计时（延迟中途焦点进入立即显示）。
/// "同一时间最多显示一个 Tooltip"由运行时协调，本模型只管一个触发者。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TooltipState {
    /// 当前阶段。
    phase: TooltipPhase,
    /// Pending 阶段的显示截止时刻；其他阶段为 None。
    deadline: Option<Duration>,
    /// 显示延迟（hover 延迟；默认 [`TOOLTIP_SHOW_DELAY`]）。
    delay: Duration,
}

impl TooltipState {
    /// 新建隐藏的 Tooltip 状态（缺省延迟 [`TOOLTIP_SHOW_DELAY`]）。
    #[must_use]
    pub fn new() -> Self {
        Self {
            phase: TooltipPhase::Hidden,
            deadline: None,
            delay: TOOLTIP_SHOW_DELAY,
        }
    }

    /// 新建并指定显示延迟。
    #[must_use]
    pub fn with_delay(delay: Duration) -> Self {
        Self {
            phase: TooltipPhase::Hidden,
            deadline: None,
            delay,
        }
    }

    /// 当前显示延迟。
    #[must_use]
    pub fn delay(&self) -> Duration {
        self.delay
    }

    /// 当前阶段。
    #[must_use]
    pub fn phase(&self) -> TooltipPhase {
        self.phase
    }

    /// 是否正在等待延迟到点。
    #[must_use]
    pub fn is_pending(&self) -> bool {
        self.phase == TooltipPhase::Pending
    }

    /// 是否可见。
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.phase == TooltipPhase::Visible
    }

    /// 下一次需要调用 [`TooltipState::tick`] 的时刻（Pending 的显示截止时刻）；否则 None。
    #[must_use]
    pub fn next_deadline(&self) -> Option<Duration> {
        self.deadline
    }

    /// 指针进入触发者：隐藏时进入 Pending 并开始延迟；Pending 时保持原截止时刻（不反复重置）；Visible 不变。
    pub fn hover_enter(&mut self, now: Duration) {
        if self.phase == TooltipPhase::Hidden {
            self.phase = TooltipPhase::Pending;
            self.deadline = Some(now.saturating_add(self.delay));
        }
    }

    /// 指针离开触发者：立即隐藏并取消延迟。
    pub fn hover_leave(&mut self) {
        self.hide();
    }

    /// 键盘焦点进入触发者：立即显示（不等延迟；若在 Pending 中途则取消延迟）。
    pub fn focus_enter(&mut self) {
        self.phase = TooltipPhase::Visible;
        self.deadline = None;
    }

    /// 键盘焦点离开触发者：立即隐藏。
    pub fn focus_leave(&mut self) {
        self.hide();
    }

    /// 按下 Esc：立即隐藏（当前 hover/focus 不会自动重新弹出，需要下一次进入事件）。
    pub fn escape(&mut self) {
        self.hide();
    }

    /// 锚点被卸载/隐藏：立即隐藏。
    pub fn anchor_lost(&mut self) {
        self.hide();
    }

    /// 推进到时刻 now：Pending 且到点则进入 Visible；返回推进后的阶段（纯状态迁移，不产生事件）。
    pub fn tick(&mut self, now: Duration) -> TooltipPhase {
        if self.phase == TooltipPhase::Pending
            && self.deadline.is_some_and(|deadline| now >= deadline)
        {
            self.phase = TooltipPhase::Visible;
            self.deadline = None;
        }
        self.phase
    }

    /// 立即回到隐藏并取消延迟。
    fn hide(&mut self) {
        self.phase = TooltipPhase::Hidden;
        self.deadline = None;
    }
}

impl Default for TooltipState {
    fn default() -> Self {
        Self::new()
    }
}

/// Toast 可以显示的最大条数（toast.md `2/`4：可见堆叠至多 3 条，其余等待）。
pub const TOAST_MAX_VISIBLE: usize = 3;
/// 等待队列容量（toast.md `4：FIFO 16 条，包含模态期间新投递而暂缓显示的可交互 Toast）。
pub const TOAST_WAITING_CAPACITY: usize = 16;
/// 模态暂缓区容量（toast.md `4：可见的可交互 Toast 暂缓，≤3 条；不占 16 条等待队列）。
pub const TOAST_MAX_DEFERRED: usize = 3;
/// Toast 关闭按钮的固定可访问名称（toast.md `7）。
pub const TOAST_CLOSE_LABEL: &str = "关闭通知";

/// Toast 结束原因（toast.md `5；Toast 宿主按此向 `ToastHost::on_remove` 映射消息）。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToastEndReason {
    /// 自动超时（4s / 带动作 8s）。
    Timeout,
    /// 用户关闭（关闭按钮、或焦点在 Toast 内按 Esc）。
    Dismissed,
    /// 动作激活（先发一次动作事件，再按此原因结束；不再另发用户关闭事件）。
    ActionTriggered,
    /// 宿主清理（state.clear()）或等待队列满被丢弃的最早等待项（不显示、不播报、不触发动作）。
    HostCleared,
}

impl ToastEndReason {
    /// 全部四个结束原因。
    pub const ALL: [Self; 4] = [
        Self::Timeout,
        Self::Dismissed,
        Self::ActionTriggered,
        Self::HostCleared,
    ];

    /// 稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::Dismissed => "dismissed",
            Self::ActionTriggered => "action-triggered",
            Self::HostCleared => "host-cleared",
        }
    }
}

impl fmt::Display for ToastEndReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Toast 身份：由宿主为每条投递分配（单调递增、同窗口唯一；页面不能自行指定或复用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ToastId(u64);

impl ToastId {
    /// 用原始值构造（宿主用；测试与组件可用来对照宿主给出的 id）。
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// 原始值。
    #[must_use]
    pub const fn value(self) -> u64 {
        self.0
    }
}

impl fmt::Display for ToastId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "toast#{}", self.0)
    }
}

/// Toast 语气：唯一决定播报等级（info/success/warning -> polite，danger -> assertive）与状态图标，不改变排队顺序。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToastTone {
    /// 普通信息。
    Info,
    /// 成功结果。
    Success,
    /// 警告。
    Warning,
    /// 严重错误（assertive 播报；不靠颜色单独表达）。
    Danger,
}

impl ToastTone {
    /// 全部四种语气。
    pub const ALL: [Self; 4] = [Self::Info, Self::Success, Self::Warning, Self::Danger];

    /// 稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Danger => "danger",
        }
    }

    /// tone 唯一决定的 live 播报等级（toast.md `7：info/success/warning -> polite，danger -> assertive）。
    #[must_use]
    pub const fn live(self) -> Live {
        match self {
            Self::Info | Self::Success | Self::Warning => Live::Polite,
            Self::Danger => Live::Assertive,
        }
    }
}

impl fmt::Display for ToastTone {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Toast 可选的单个动作：可见标签 + 激活时发出的语义消息（动作只触发一次）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastAction<M> {
    /// 可见标签（短动词或动词加对象；也是按钮的可访问名称）。
    label: String,
    /// 激活动作时发给应用的消息。
    message: M,
}

impl<M> ToastAction<M> {
    /// 构造动作。
    #[must_use]
    pub fn new(label: impl Into<String>, message: M) -> Self {
        Self {
            label: label.into(),
            message,
        }
    }

    /// 可见标签。
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// 动作消息。
    #[must_use]
    pub fn message(&self) -> &M {
        &self.message
    }
}

/// 一条 Toast 的内容规格：纯文本消息、tone、可选单动作、可选关闭按钮。
///
/// 页面不能指定任意时长、位置、层级或队列优先级；身份与生命周期由宿主拥有；内容不做原地更新（消息变化是
/// 新 Toast，重复文案是独立 Toast）。M5 的 `Toast<M>` 是对应的组件壳：它把同一组内容转成 `ToastSpec<M>`
/// （`ToastSpec::info(...).action(label, message).dismissible(true)` 或实现本地 trait
/// [`IntoToastSpec`] 后直接 `state.push(toast)`）。`M` 是动作消息类型，与元素树的消息类型一致。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastSpec<M> {
    /// 语气。
    tone: ToastTone,
    /// 纯文本消息（自足可读，不依赖颜色/图标）。
    message: String,
    /// 可选单动作。
    action: Option<ToastAction<M>>,
    /// 是否带关闭按钮（默认 false；只影响交互性与按钮，不延长 4s 默认时长）。
    dismissible: bool,
}

impl<M> ToastSpec<M> {
    /// 用 tone 与消息构造（无动作、无关闭按钮）。
    #[must_use]
    pub fn new(tone: ToastTone, message: impl Into<String>) -> Self {
        Self {
            tone,
            message: message.into(),
            action: None,
            dismissible: false,
        }
    }

    /// info 语气。
    #[must_use]
    pub fn info(message: impl Into<String>) -> Self {
        Self::new(ToastTone::Info, message)
    }

    /// success 语气。
    #[must_use]
    pub fn success(message: impl Into<String>) -> Self {
        Self::new(ToastTone::Success, message)
    }

    /// warning 语气。
    #[must_use]
    pub fn warning(message: impl Into<String>) -> Self {
        Self::new(ToastTone::Warning, message)
    }

    /// danger 语气（assertive 播报）。
    #[must_use]
    pub fn danger(message: impl Into<String>) -> Self {
        Self::new(ToastTone::Danger, message)
    }

    /// 设置单个动作（单槽位，后设覆盖先设）；激活后发一次动作消息并按 ActionTriggered 结束。
    #[must_use]
    pub fn action(mut self, label: impl Into<String>, message: M) -> Self {
        self.action = Some(ToastAction::new(label, message));
        self
    }

    /// 设置是否带关闭按钮（默认 false）。
    #[must_use]
    pub const fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }

    /// 语气。
    #[must_use]
    pub const fn tone(&self) -> ToastTone {
        self.tone
    }

    /// 消息文本。
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// 动作（标签 + 消息）的只读引用。
    #[must_use]
    pub fn action_spec(&self) -> Option<&ToastAction<M>> {
        self.action.as_ref()
    }

    /// 动作的可见标签（没有动作为 None）。
    #[must_use]
    pub fn action_label(&self) -> Option<&str> {
        self.action.as_ref().map(ToastAction::label)
    }

    /// 是否带关闭按钮。
    #[must_use]
    pub const fn is_dismissible(&self) -> bool {
        self.dismissible
    }

    /// 是否是可交互 Toast：带动作或带关闭按钮（两者都使控件可被焦点到达；模态期间不显示）。
    #[must_use]
    pub const fn is_interactive(&self) -> bool {
        self.action.is_some() || self.dismissible
    }
}

/// 投递适配 trait：让 M5 的 `Toast<M>`（本地类型）无需违反孤儿规则即可传给
/// [`ToastHostState::push`]。
///
/// `gelv_ui` 为 [`ToastSpec`] 提供恒等实现；`gelv_components` 在自己的 crate 里为 `Toast<M>` 实现
/// [`IntoToastSpec`]（本地类型作 `Self`，合法），或者组件壳内部转成 `ToastSpec` 再投递。
pub trait IntoToastSpec<M> {
    /// 转成宿主使用的 Toast 规格。
    fn into_toast_spec(self) -> ToastSpec<M>;
}

impl<M> IntoToastSpec<M> for ToastSpec<M> {
    fn into_toast_spec(self) -> ToastSpec<M> {
        self
    }
}

/// 投递句柄的内部队列操作（按调用顺序保存，在宿主下一次 [`ToastHostModel::tick`] 里消费）。
enum InboxOp<M> {
    /// 投递一条 Toast。
    Push(ToastSpec<M>),
    /// 宿主清理：移除当前所有条目。
    Clear,
}

/// 投递句柄的内部可变状态（同窗口的父层与宿主共享）。
struct ToastInbox<M> {
    /// 尚未被宿主消费的操作（FIFO）。
    ops: Vec<InboxOp<M>>,
}

/// 父层持有的 Toast 投递句柄（可克隆、共享同一窗口队列；队列/可见/计时由 [`ToastHostModel`] 拥有）。
///
/// 页面用它投递通知与请求宿主清理；不能指定位置、层级、时长或优先级。重复投递同一文案是各自独立的 Toast。
/// [`ToastHostState::push`] 与 [`ToastHostState::clear`] 只入队操作，宿主在下一次 [`ToastHostModel::tick`]
/// 按调用顺序处理（让状态变化与时间推进保持确定性、可测试）；[`ToastHostModel::next_deadline`] 在有等待
/// 操作时返回当前时刻，运行时应立即调度一次 tick。
#[derive(Debug)]
pub struct ToastHostState<M> {
    /// 共享的待处理操作队列。
    inbox: Rc<RefCell<ToastInbox<M>>>,
}

impl<M> ToastHostState<M> {
    /// 新建空投递句柄（每窗口一个；不同窗口的宿主互不共享）。
    #[must_use]
    pub fn new() -> Self {
        Self {
            inbox: Rc::new(RefCell::new(ToastInbox { ops: Vec::new() })),
        }
    }

    /// 向宿主投递一条 Toast（入队；在下一次 tick 按顺序处理）。
    pub fn push(&self, toast: impl IntoToastSpec<M>) {
        self.inbox
            .borrow_mut()
            .ops
            .push(InboxOp::Push(toast.into_toast_spec()));
    }

    /// 请求宿主清理：移除当前所有可见、等待、暂缓与退场中的 Toast（已结束的按原原因、其余按 HostCleared），
    /// 不再播报、不触发动作；在之后投递的新 Toast 正常处理。
    pub fn clear(&self) {
        self.inbox.borrow_mut().ops.push(InboxOp::Clear);
    }

    /// 取出全部待处理操作（宿主独占消费）。
    fn take_ops(&self) -> Vec<InboxOp<M>> {
        std::mem::take(&mut self.inbox.borrow_mut().ops)
    }

    /// 是否有待宿主处理的操作（用于 [`ToastHostModel::next_deadline`]）。
    fn has_pending(&self) -> bool {
        !self.inbox.borrow().ops.is_empty()
    }
}

impl<M> Clone for ToastHostState<M> {
    fn clone(&self) -> Self {
        Self {
            inbox: Rc::clone(&self.inbox),
        }
    }
}

impl<M> Default for ToastHostState<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M> fmt::Debug for ToastInbox<M> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ToastInbox")
            .field("ops", &self.ops.len())
            .finish()
    }
}

/// Toast 宿主配置：默认时长（4s）、带动作时长（8s）、退场时长与减少动态效果。
///
/// 时长是宿主的闭集规则，调用方不能传任意时长。退场时长缺省 90ms（base.css motion.duration.fast；
/// motion.md 规定 Toast 退场用 fast），运行时可用主题解析值覆盖；减少动态效果下 [`Self::effective_exit`]
/// 为 0（退场立即不可交互且立即从宿主移除），计时规则不变。主题的 `ToastEnter`/`ToastExit` 过渡由运行时
/// 用 `StandardTransition` 驱动，本配置只决定移除时点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToastHostConfig {
    /// 无动作 Toast 的显示时长（缺省 4s）。
    default_timeout: Duration,
    /// 带动作 Toast 的显示时长（缺省 8s；只有关闭按钮不延长）。
    action_timeout: Duration,
    /// 退场时长（缺省 90ms = motion.duration.fast）。
    exit: Duration,
    /// 是否减少动态效果（不改计时与暂停；退场立即结束）。
    reduced_motion: bool,
}

impl ToastHostConfig {
    /// 无动作 Toast 的缺省时长（4 秒，toast.md `5）。
    pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(4);
    /// 带动作 Toast 的缺省时长（8 秒，toast.md `5）。
    pub const ACTION_TIMEOUT: Duration = Duration::from_secs(8);
    /// 缺省退场时长（90ms = base.css motion.duration.fast；motion.md：Toast 退场用 fast）。
    pub const DEFAULT_EXIT: Duration = Duration::from_millis(90);

    /// 缺省配置（4s/8s/90ms、未开启减少动态效果）。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            default_timeout: Self::DEFAULT_TIMEOUT,
            action_timeout: Self::ACTION_TIMEOUT,
            exit: Self::DEFAULT_EXIT,
            reduced_motion: false,
        }
    }

    /// 覆盖无动作 Toast 的显示时长。
    #[must_use]
    pub const fn with_default_timeout(mut self, timeout: Duration) -> Self {
        self.default_timeout = timeout;
        self
    }

    /// 覆盖带动作 Toast 的显示时长。
    #[must_use]
    pub const fn with_action_timeout(mut self, timeout: Duration) -> Self {
        self.action_timeout = timeout;
        self
    }

    /// 覆盖退场时长（运行时传主题解析出的 ToastExit/ToastHide 时长）。
    #[must_use]
    pub const fn with_exit_duration(mut self, exit: Duration) -> Self {
        self.exit = exit;
        self
    }

    /// 设置是否减少动态效果。
    #[must_use]
    pub const fn with_reduced_motion(mut self, reduced_motion: bool) -> Self {
        self.reduced_motion = reduced_motion;
        self
    }

    /// 无动作 Toast 的显示时长。
    #[must_use]
    pub const fn default_timeout(&self) -> Duration {
        self.default_timeout
    }

    /// 带动作 Toast 的显示时长。
    #[must_use]
    pub const fn action_timeout(&self) -> Duration {
        self.action_timeout
    }

    /// 配置的退场时长。
    #[must_use]
    pub const fn exit_duration(&self) -> Duration {
        self.exit
    }

    /// 是否开启减少动态效果。
    #[must_use]
    pub const fn is_reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// 实际退场时长：减少动态效果时为 0，否则为配置的退场时长。
    #[must_use]
    pub const fn effective_exit(&self) -> Duration {
        if self.reduced_motion {
            Duration::ZERO
        } else {
            self.exit
        }
    }
}

impl Default for ToastHostConfig {
    fn default() -> Self {
        Self::new()
    }
}

/// Toast 在宿主中的阶段（toast.md `4/`5；Waiting/Deferred 不显示、不计时；Closing 立即不可交互、退场结束移除）。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToastStatus {
    /// 等待队列中（FIFO，≤16；不计时、不播报）。
    Waiting,
    /// 模态暂缓区中（从可见退下，冻结剩余时长；模态全关后优先于等待队列恢复，不重播）。
    Deferred,
    /// 可见堆叠中（≤3；首次进入时播报一次并开始计时）。
    Visible,
    /// 退场中（不再接受指针/键盘激活；退场结束才从宿主与语义树移除）。
    Closing,
}

impl ToastStatus {
    /// 稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Deferred => "deferred",
            Self::Visible => "visible",
            Self::Closing => "closing",
        }
    }
}

impl fmt::Display for ToastStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Toast 的只读快照（测试、调试与运行时渲染用）。
#[allow(clippy::struct_excessive_bools)] // 只读快照如实携带可关闭/暂停/已播报/可交互等独立事实。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastInfo {
    /// 宿主分配的身份。
    pub id: ToastId,
    /// 语气。
    pub tone: ToastTone,
    /// 消息文本。
    pub message: String,
    /// 动作标签（没有动作或动作已触发后为 None）。
    pub action_label: Option<String>,
    /// 是否带关闭按钮。
    pub dismissible: bool,
    /// 当前阶段。
    pub status: ToastStatus,
    /// 可见时的剩余时长（等待时是完整时长；暂缓时是冻结的剩余时长；Closing 为 0）。
    pub remaining: Duration,
    /// 当前是否因悬停/焦点/窗口失活暂停（仅 Visible 可能为 true）。
    pub paused: bool,
    /// 是否已播报过（首次进入可见堆叠时播报一次；重新显示不再播报）。
    pub announced: bool,
    /// 是否是可交互 Toast（带动作或关闭按钮）。
    pub interactive: bool,
}

/// Toast 宿主向运行时报告的事件（纯值；运行时把它们映射为消息/语义树/live region 操作）。
///
/// - [`ToastHostEvent::Announce`]：某条 Toast 首次进入可见堆叠（消息文本作为对应 live region 的子节点插入
///   播报一次；等待/暂缓/重显/丢弃/移除都不产生该事件）；
/// - [`ToastHostEvent::Action`]：动作被激活一次（消息交给应用；随后该条按 ActionTriggered 结束）；
/// - [`ToastHostEvent::Removed`]：条目真正从宿主移除（退场结束、等待项溢出被丢弃、宿主清理；带原因）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToastHostEvent<M> {
    /// 首次进入可见堆叠：播报一次。`live` 由 `tone` 唯一决定（`ToastTone::live`）。
    Announce {
        /// 条目身份。
        id: ToastId,
        /// 语气。
        tone: ToastTone,
        /// 对应 live region 等级（Polite/Assertive）。
        live: Live,
        /// 完整消息文本（live region 唯一插入的文本）。
        message: String,
    },
    /// 动作被激活（只发一次）：动作消息。
    Action {
        /// 条目身份。
        id: ToastId,
        /// 动作消息（由 `ToastSpec::action` 提供）。
        message: M,
    },
    /// 条目已从宿主移除。
    Removed {
        /// 条目身份。
        id: ToastId,
        /// 结束原因。
        reason: ToastEndReason,
    },
}

/// 宿主内部的 Toast 条目（规格 + 阶段 + 计时 + 暂停标记）。
#[derive(Clone, Debug)]
struct ToastEntry<M> {
    /// 宿主分配的身份。
    id: ToastId,
    /// 到达序号（可见堆叠的视觉/焦点顺序按它自早到晚）。
    seq: u64,
    /// 内容规格。
    spec: ToastSpec<M>,
    /// 当前阶段。
    status: ToastStatus,
    /// 剩余显示时长（仅 Visible 递减；Waiting/Deferred 冻结；Closing 不用）。
    remaining: Duration,
    /// 是否已播报过。
    announced: bool,
    /// 指针是否在该 Toast 表面内（暂停条件之一）。
    hovered: bool,
    /// 键盘焦点是否在该 Toast 的控件内（暂停条件之一）。
    focused: bool,
    /// 结束原因（进入 Closing 时写入）。
    end_reason: Option<ToastEndReason>,
    /// 退场剩余时长（Closing 时递减）。
    exit_remaining: Duration,
}

/// Toast 宿主模型：拥有可见堆叠（≤3）、等待队列（FIFO ≤16）、模态暂缓区（≤3）、计时/暂停、关闭与事件。
///
/// 时间只来自 [`ToastHostModel::tick`] 传入的单调时刻；本模型不读系统时钟、不创建线程/定时器。运行时每帧
/// 先调 `tick(now)` 推进时间，再调用状态变化方法（悬停/焦点/窗口失活/模态/投递），并用
/// [`ToastHostModel::next_deadline`] 参与调度。减少动态效果不改计时与暂停，只让退场立即完成。
///
/// 事件顺序（同一 tick 内确定）：先处理上一 tick 已进入 Closing 的退场（到点则 Removed）→ 再处理可见条目的
/// 超时（进入 Closing；退场为 0 时同 tick Removed）→ 按调用顺序消费投递句柄的 Push/Clear（Clear 按到达顺序
/// 对其余条目发 Removed，不播报、不动作；Push 满 16 等待时丢弃最早等待项并 Removed{HostCleared}）→ 最后补位
/// （暂缓项优先，再等待队列里第一个当前可显示项；进入可见时首次播报 Announce，多条按到达顺序）。
///
/// 方法返回的事件由运行时负责分发（语义树/live region、动作消息、`on_remove` 消息）；本模型不调用闭包。
#[derive(Debug)]
pub struct ToastHostModel<M> {
    /// 共享投递句柄。
    state: ToastHostState<M>,
    /// 配置（时长/退场/减少动态效果）。
    config: ToastHostConfig,
    /// 全部活动条目（到达顺序；移除即删）。
    entries: Vec<ToastEntry<M>>,
    /// 可见堆叠（按到达序号自早到晚：视觉自上而下、焦点顺序）。
    visible: Vec<ToastId>,
    /// 等待队列（FIFO）。
    waiting: VecDeque<ToastId>,
    /// 模态暂缓区（按到达序号自早到晚；不占 16 队列）。
    deferred: Vec<ToastId>,
    /// 当前是否有模态打开（任一）。
    modal_open: bool,
    /// 窗口是否激活（失活/最小化时暂停所有可见条目计时）。
    window_active: bool,
    /// 上一次 tick 的时刻（其他方法不推进时间）。
    last_now: Duration,
    /// 下一条 Toast 的身份。
    next_id: u64,
    /// 下一个到达序号。
    next_seq: u64,
}

impl<M: Clone> ToastHostModel<M> {
    /// 新建 Toast 宿主模型（绑定一个窗口的投递句柄与配置；首次 tick 前时间视为 0）。
    #[must_use]
    pub fn new(state: ToastHostState<M>, config: ToastHostConfig) -> Self {
        Self {
            state,
            config,
            entries: Vec::new(),
            visible: Vec::new(),
            waiting: VecDeque::new(),
            deferred: Vec::new(),
            modal_open: false,
            window_active: true,
            last_now: Duration::ZERO,
            next_id: 1,
            next_seq: 0,
        }
    }

    /// 当前配置。
    #[must_use]
    pub fn config(&self) -> ToastHostConfig {
        self.config
    }

    /// 当前是否有模态打开（由 [`ToastHostModel::set_modal_open`] 设置）。
    #[must_use]
    pub const fn is_modal_open(&self) -> bool {
        self.modal_open
    }

    /// 内部：按身份取条目。
    fn entry(&self, id: ToastId) -> Option<&ToastEntry<M>> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// 内部：按身份取条目下标。
    fn entry_index(&self, id: ToastId) -> Option<usize> {
        self.entries.iter().position(|entry| entry.id == id)
    }

    /// 内部：某条 Toast 的自动结束时长（只有动作延长到 8s；关闭按钮不延长）。
    fn timeout_for(&self, spec: &ToastSpec<M>) -> Duration {
        if spec.action_spec().is_some() {
            self.config.action_timeout
        } else {
            self.config.default_timeout
        }
    }

    /// 推进到时刻 now 并返回本次产生的事件（时间只在此推进；见类型级文档的事件顺序）。
    pub fn tick(&mut self, now: Duration) -> Vec<ToastHostEvent<M>> {
        let mut events = Vec::new();
        let elapsed = now.saturating_sub(self.last_now);
        self.last_now = now;

        // 1. 上一 tick 起处于 Closing 的条目：退场计时（退场不受暂停影响）。
        let mut finished: Vec<ToastId> = Vec::new();
        for entry in &mut self.entries {
            if entry.status == ToastStatus::Closing {
                entry.exit_remaining = entry.exit_remaining.saturating_sub(elapsed);
                if entry.exit_remaining.is_zero() {
                    finished.push(entry.id);
                }
            }
        }
        for id in finished {
            self.remove_closing(id, &mut events);
        }

        // 2. 可见且未暂停的条目：显示计时（等待/暂缓/暂停不计时）。
        let window_active = self.window_active;
        let mut timed_out: Vec<ToastId> = Vec::new();
        for entry in &mut self.entries {
            if entry.status == ToastStatus::Visible
                && window_active
                && !entry.hovered
                && !entry.focused
            {
                entry.remaining = entry.remaining.saturating_sub(elapsed);
                if entry.remaining.is_zero() {
                    timed_out.push(entry.id);
                }
            }
        }
        for id in timed_out {
            if self
                .entry(id)
                .is_some_and(|entry| entry.status == ToastStatus::Visible)
            {
                self.close_entry(id, ToastEndReason::Timeout, &mut events);
            }
        }

        // 3. 按调用顺序消费投递句柄的操作。
        let ops = self.state.take_ops();
        for op in ops {
            match op {
                InboxOp::Push(spec) => self.push_entry(spec),
                InboxOp::Clear => self.clear_all(&mut events),
            }
        }

        // 4. 补位：暂缓项优先，再等待队列第一个当前可显示项；补位后仍超过 16 条等待容量才丢弃最早等待项。
        self.refill(&mut events);
        self.enforce_waiting_capacity(&mut events);
        events
    }

    /// 下一次需要调用 [`ToastHostModel::tick`] 的最早时刻（单调时钟读数；没有则为 None）。
    ///
    /// 取可见未暂停条目的剩余时长与 Closing 条目的退场剩余时长中的最早者；存在待处理的投递/清理操作时返回
    /// 当前时刻（`last_now`）要求立即 tick。等待/暂缓/暂停条目不计入。
    #[must_use]
    pub fn next_deadline(&self) -> Option<Duration> {
        if self.state.has_pending() {
            return Some(self.last_now);
        }
        let mut deadline: Option<Duration> = None;
        for entry in &self.entries {
            let candidate = match entry.status {
                ToastStatus::Visible => {
                    if !self.window_active || entry.hovered || entry.focused {
                        continue;
                    }
                    self.last_now
                        .checked_add(entry.remaining)
                        .unwrap_or(Duration::MAX)
                }
                ToastStatus::Closing => self
                    .last_now
                    .checked_add(entry.exit_remaining)
                    .unwrap_or(Duration::MAX),
                ToastStatus::Waiting | ToastStatus::Deferred => continue,
            };
            deadline = Some(match deadline {
                Some(current) => current.min(candidate),
                None => candidate,
            });
        }
        deadline
    }

    /// 设置某条 Toast 的指针悬停状态（仅 Visible 生效；返回是否找到并生效）；悬停暂停计时。
    pub fn set_hovered(&mut self, id: ToastId, hovered: bool) -> bool {
        let Some(index) = self.entry_index(id) else {
            return false;
        };
        let entry = &mut self.entries[index];
        if entry.status != ToastStatus::Visible {
            return false;
        }
        entry.hovered = hovered;
        true
    }

    /// 设置某条 Toast 的键盘焦点状态（焦点在其控件内；仅 Visible 生效）；聚焦暂停计时。
    pub fn set_focused(&mut self, id: ToastId, focused: bool) -> bool {
        let Some(index) = self.entry_index(id) else {
            return false;
        };
        let entry = &mut self.entries[index];
        if entry.status != ToastStatus::Visible {
            return false;
        }
        entry.focused = focused;
        true
    }

    /// 设置窗口是否激活（失活/最小化时所有可见条目暂停计时；全部解除后从剩余时长继续）。
    pub fn set_window_active(&mut self, active: bool) {
        self.window_active = active;
    }

    /// 设置是否打开模态（任一），并返回因补位/播报产生的 Announce 事件。
    ///
    /// 打开（true）：可见的可交互 Toast 立即退出可见堆叠、冻结剩余时长按原相对顺序进入暂缓区（≤3，不占
    /// 16 队列；不触发动作、不产生事件），空出的名额从等待队列按规则补入（模态期间只有无动作且无关闭按钮的
    /// 信息型可显示，交互式等待项被跳过不阻塞后面的信息型，保持相对顺序）。关闭（false）：暂缓项优先于等待
    /// 队列重新显示（已播报过不重播），再按到达顺序补入等待项。幂等：状态未变化时返回空事件。
    pub fn set_modal_open(&mut self, modal: bool) -> Vec<ToastHostEvent<M>> {
        let mut events = Vec::new();
        if self.modal_open == modal {
            return events;
        }
        self.modal_open = modal;
        if modal {
            let interactive: Vec<ToastId> = self
                .visible
                .iter()
                .filter(|id| {
                    self.entry(**id)
                        .is_some_and(|entry| entry.spec.is_interactive())
                })
                .copied()
                .collect();
            for id in interactive {
                self.visible.retain(|candidate| *candidate != id);
                self.deferred.push(id);
                if let Some(index) = self.entry_index(id) {
                    let entry = &mut self.entries[index];
                    entry.status = ToastStatus::Deferred;
                    entry.hovered = false;
                    entry.focused = false;
                }
            }
            let entries = &self.entries;
            self.deferred.sort_by_key(|id| {
                entries
                    .iter()
                    .find(|entry| entry.id == *id)
                    .map_or(u64::MAX, |entry| entry.seq)
            });
        }
        self.refill(&mut events);
        events
    }

    /// 激活某条 Toast 的动作（仅 Visible 且带动作）：返回 Action 事件一次，随后以 ActionTriggered 结束
    /// （若退场时长为 0 则同一返回里再带 Removed；否则在之后的 tick 退场完成时 Removed）。重复激活、无动作、
    /// 已 Closing/已移除都返回空（不会二次触发）。
    pub fn activate_action(&mut self, id: ToastId) -> Vec<ToastHostEvent<M>> {
        let mut events = Vec::new();
        let Some(index) = self.entry_index(id) else {
            return events;
        };
        if self.entries[index].status != ToastStatus::Visible {
            return events;
        }
        let Some(action) = self.entries[index].spec.action_spec() else {
            return events;
        };
        let message = action.message().clone();
        events.push(ToastHostEvent::Action { id, message });
        self.close_entry(id, ToastEndReason::ActionTriggered, &mut events);
        // 结束立即腾出可见名额：当 tick 可能很远时也要立刻补位（暂缓项优先，再等待队列）。
        self.refill(&mut events);
        events
    }

    /// 用户关闭某条 Toast（关闭按钮，或焦点在 Toast 内按 Esc）：仅 Visible 生效，以 Dismissed 结束（不触发
    /// 动作）；已 Closing/等待/暂缓/不存在返回空。返回的事件：退场为 0 时是 Removed{Dismissed}，否则为空
    /// （Removed 在退场结束的 tick 返回）。
    pub fn dismiss(&mut self, id: ToastId) -> Vec<ToastHostEvent<M>> {
        let mut events = Vec::new();
        let Some(index) = self.entry_index(id) else {
            return events;
        };
        if self.entries[index].status != ToastStatus::Visible {
            return events;
        }
        self.close_entry(id, ToastEndReason::Dismissed, &mut events);
        self.refill(&mut events);
        events
    }

    /// 可见堆叠的身份列表（视觉自上而下 = 最早到最新 = 焦点顺序）。
    #[must_use]
    pub fn visible_ids(&self) -> Vec<ToastId> {
        self.visible.clone()
    }

    /// 等待队列的身份列表（FIFO 到达顺序）。
    #[must_use]
    pub fn waiting_ids(&self) -> Vec<ToastId> {
        self.waiting.iter().copied().collect()
    }

    /// 模态暂缓区的身份列表（按到达顺序）。
    #[must_use]
    pub fn deferred_ids(&self) -> Vec<ToastId> {
        self.deferred.clone()
    }

    /// 退场中的身份列表（到达顺序）。
    #[must_use]
    pub fn closing_ids(&self) -> Vec<ToastId> {
        self.entries
            .iter()
            .filter(|entry| entry.status == ToastStatus::Closing)
            .map(|entry| entry.id)
            .collect()
    }

    /// 某条 Toast 的只读快照；不存在（或已移除）返回 None。
    #[must_use]
    pub fn toast(&self, id: ToastId) -> Option<ToastInfo> {
        let entry = self.entry(id)?;
        let paused = entry.status == ToastStatus::Visible
            && (!self.window_active || entry.hovered || entry.focused);
        let remaining = if entry.status == ToastStatus::Closing {
            Duration::ZERO
        } else {
            entry.remaining
        };
        Some(ToastInfo {
            id: entry.id,
            tone: entry.spec.tone(),
            message: entry.spec.message().to_owned(),
            action_label: entry.spec.action_label().map(str::to_owned),
            dismissible: entry.spec.is_dismissible(),
            status: entry.status,
            remaining,
            paused,
            announced: entry.announced,
            interactive: entry.spec.is_interactive(),
        })
    }

    /// 某条 Toast 当前是否处于暂停（仅 Visible 可能为真）；不存在返回 false。
    #[must_use]
    pub fn is_paused(&self, id: ToastId) -> bool {
        self.toast(id).is_some_and(|info| info.paused)
    }

    /// 内部：移除一条已到退场终点的 Closing 条目并发 Removed。
    fn remove_closing(&mut self, id: ToastId, events: &mut Vec<ToastHostEvent<M>>) {
        let Some(index) = self.entry_index(id) else {
            return;
        };
        if self.entries[index].status != ToastStatus::Closing {
            return;
        }
        let entry = self.entries.remove(index);
        let reason = entry.end_reason.unwrap_or(ToastEndReason::HostCleared);
        events.push(ToastHostEvent::Removed { id, reason });
    }

    /// 内部：让一条条目以给定原因结束（立即进入 Closing；退场为 0 时立即移除并发 Removed）。
    fn close_entry(
        &mut self,
        id: ToastId,
        reason: ToastEndReason,
        events: &mut Vec<ToastHostEvent<M>>,
    ) {
        let exit = self.config.effective_exit();
        let Some(index) = self.entry_index(id) else {
            return;
        };
        if self.entries[index].status == ToastStatus::Closing {
            return;
        }
        self.visible.retain(|candidate| *candidate != id);
        self.waiting.retain(|candidate| *candidate != id);
        self.deferred.retain(|candidate| *candidate != id);
        if exit.is_zero() {
            self.entries.remove(index);
            events.push(ToastHostEvent::Removed { id, reason });
            return;
        }
        let entry = &mut self.entries[index];
        entry.status = ToastStatus::Closing;
        entry.end_reason = Some(reason);
        entry.exit_remaining = exit;
        entry.hovered = false;
        entry.focused = false;
    }

    /// 内部：宿主清理（Push/Clear 操作按调用顺序；Clear 移除当前全部条目）。
    fn clear_all(&mut self, events: &mut Vec<ToastHostEvent<M>>) {
        let ids: Vec<ToastId> = self.entries.iter().map(|entry| entry.id).collect();
        for id in ids {
            let Some(index) = self.entry_index(id) else {
                continue;
            };
            let entry = self.entries.remove(index);
            let reason = if entry.status == ToastStatus::Closing {
                entry.end_reason.unwrap_or(ToastEndReason::HostCleared)
            } else {
                ToastEndReason::HostCleared
            };
            events.push(ToastHostEvent::Removed { id, reason });
        }
        self.visible.clear();
        self.waiting.clear();
        self.deferred.clear();
    }

    /// 内部：入队一条新 Toast（等待）；容量约束在补位后由 [`Self::enforce_waiting_capacity`] 统一执行。
    fn push_entry(&mut self, spec: ToastSpec<M>) {
        let id = ToastId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        let remaining = self.timeout_for(&spec);
        self.entries.push(ToastEntry {
            id,
            seq,
            spec,
            status: ToastStatus::Waiting,
            remaining,
            announced: false,
            hovered: false,
            focused: false,
            end_reason: None,
            exit_remaining: Duration::ZERO,
        });
        self.waiting.push_back(id);
    }

    /// 内部：等待队列超过 16 条容量时丢弃最早的等待项（不显示、不播报、不触发动作，按 HostCleared 结束）。
    ///
    /// 在补位之后调用：同一 tick 内先让可显示项进入可见堆叠，剩下的等待项才受 16 条容量约束。
    fn enforce_waiting_capacity(&mut self, events: &mut Vec<ToastHostEvent<M>>) {
        while self.waiting.len() > TOAST_WAITING_CAPACITY {
            let Some(dropped) = self.waiting.pop_front() else {
                break;
            };
            if let Some(index) = self.entry_index(dropped) {
                self.entries.remove(index);
            }
            events.push(ToastHostEvent::Removed {
                id: dropped,
                reason: ToastEndReason::HostCleared,
            });
        }
    }

    /// 内部：补位。先暂缓项（仅无模态时，已播报过不重播），再等待队列里第一个当前可显示的项
    /// （无模态时全部可显示；有模态时只有无动作且无关闭按钮的信息型可显示，交互式等待项被跳过不阻塞后面的
    /// 信息型并保持相对顺序）。
    fn refill(&mut self, events: &mut Vec<ToastHostEvent<M>>) {
        loop {
            if self.visible.len() >= TOAST_MAX_VISIBLE {
                break;
            }
            if self.modal_open {
                // 模态期间：暂缓项全部是可交互 Toast，不可显示；只从等待队列补信息型。
            } else if !self.deferred.is_empty() {
                let id = self.deferred.remove(0);
                if let Some(index) = self.entry_index(id)
                    && self.entries[index].status == ToastStatus::Deferred
                {
                    let entry = &mut self.entries[index];
                    entry.status = ToastStatus::Visible;
                    entry.hovered = false;
                    entry.focused = false;
                    self.visible.push(id);
                    self.sort_visible();
                    continue;
                }
                continue;
            }
            let mut chosen: Option<usize> = None;
            for (position, id) in self.waiting.iter().enumerate() {
                let displayable = self.entry(*id).is_some_and(|entry| {
                    entry.status == ToastStatus::Waiting
                        && (!self.modal_open || !entry.spec.is_interactive())
                });
                if displayable {
                    chosen = Some(position);
                    break;
                }
            }
            let Some(position) = chosen else {
                break;
            };
            let Some(id) = self.waiting.remove(position) else {
                break;
            };
            if let Some(index) = self.entry_index(id) {
                let entry = &mut self.entries[index];
                entry.status = ToastStatus::Visible;
                entry.hovered = false;
                entry.focused = false;
                if !entry.announced {
                    entry.announced = true;
                    events.push(ToastHostEvent::Announce {
                        id,
                        tone: entry.spec.tone(),
                        live: entry.spec.tone().live(),
                        message: entry.spec.message().to_owned(),
                    });
                }
                self.visible.push(id);
                self.sort_visible();
            }
        }
    }

    /// 内部：可见堆叠按到达序号自早到晚排序（视觉自上而下、焦点顺序）。
    fn sort_visible(&mut self) {
        let entries = &self.entries;
        self.visible.sort_by_key(|id| {
            entries
                .iter()
                .find(|entry| entry.id == *id)
                .map_or(u64::MAX, |entry| entry.seq)
        });
    }
}

/// 非模态浮层原语（冻结 builder；M5 Popover/Menu/Select 的机制层）。
///
/// 调用形状（契约 `5.5；默认值在括号里）：`Popup::new(trigger)`（open=false、placement=Bottom/Start、
/// dismiss_on_outside_press=true、focus_content=false）→ `.content(content)` → 可选 `.open(bool)`、
/// `.placement(OverlayPlacement)`、`.dismiss_on_outside_press(bool)`、`.focus_content(bool)`、
/// `.on_open_change(map: impl Fn(bool) -> M + 'static)`、`.on_dismiss(map: impl Fn(DismissReason) -> M + 'static)`。
/// 转成 [`Element<M>`] 用 `.into()`/`From`。
///
/// 语义：非模态、无遮罩、无焦点陷阱；`focus_content(false)` 时不移动焦点（只登记焦点作用域），为 true 时
/// 打开焦点进入内容（Menu/Select/带交互内容的 Popover）；Esc 或外部点击关闭（按运行时策略）；关闭后焦点
/// 回到触发者（`OverlayFocusPolicy::opener`）。触发器通常是带自身 on_press 的按钮（例如 Menu 的触发器由
/// 页面切换 `open`）；Popup 不改业务 `open`，只经回调报告请求：打开只发 `on_open_change(true)`，关闭请求
/// 在设了 `on_dismiss` 时只发 `on_dismiss(reason)`、否则发 `on_open_change(false)`。
///
/// 诊断：缺少内容（未调 `.content`）时 `validate()` 返回可读 [`UiError`]「Popup 缺少内容」。
/// M5 映射：Popover 一一对应；Menu 用 `focus_content(true)` + opener（激活项/上下键/typeahead 由 M5 内容
/// 节点负责）；Select 用 `focus_content(true)`（打开焦点为当前项）；触发器 expanded/controls 语义由 M5/运行时附着。
pub struct Popup<M: Clone + 'static> {
    /// 触发器元素（逻辑子元素 0）。
    trigger: Element<M>,
    /// 可选内容元素（逻辑子元素 1；必填，缺失是诊断）。
    content: Option<Element<M>>,
    /// 父层持有的打开状态（默认 false）。
    open: bool,
    /// 首选位置。
    placement: OverlayPlacement,
    /// 点击外部是否关闭（默认 true）。
    dismiss_on_outside_press: bool,
    /// 是否把初始焦点移入内容（默认 false）。
    focus_content: bool,
    /// 打开请求映射（on_open_change(true)）。
    on_open_change: Option<Rc<dyn Fn(bool) -> M>>,
    /// 关闭请求映射（on_dismiss(reason)；优先于 on_open_change(false)）。
    on_dismiss: Option<Rc<dyn Fn(DismissReason) -> M>>,
}

impl<M: Clone + 'static> Popup<M> {
    /// 以触发器创建非模态浮层（内容必填；默认关闭、Bottom/Start、外部点击可关、不移动焦点）。
    #[must_use]
    pub fn new(trigger: impl Into<Element<M>>) -> Self {
        Self {
            trigger: trigger.into(),
            content: None,
            open: false,
            placement: OverlayPlacement::default(),
            dismiss_on_outside_press: true,
            focus_content: false,
            on_open_change: None,
            on_dismiss: None,
        }
    }

    /// 设置父层持有的打开状态（默认 false）。
    #[must_use]
    pub const fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// 设置浮层内容（必填；缺失时静态校验报「Popup 缺少内容」）。
    #[must_use]
    pub fn content(mut self, content: impl Into<Element<M>>) -> Self {
        self.content = Some(content.into());
        self
    }

    /// 设置首选位置（自动避让/翻转/平移由定位模型负责）。
    #[must_use]
    pub const fn placement(mut self, placement: OverlayPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// 设置点击外部是否关闭（默认 true）。
    #[must_use]
    pub const fn dismiss_on_outside_press(mut self, allow: bool) -> Self {
        self.dismiss_on_outside_press = allow;
        self
    }

    /// 设置是否把初始焦点移入内容（默认 false；不建陷阱）。
    #[must_use]
    pub const fn focus_content(mut self, focus: bool) -> Self {
        self.focus_content = focus;
        self
    }

    /// 打开/关闭请求映射：打开时发 `on_open_change(true)`；未设 `on_dismiss` 时关闭发 `on_open_change(false)`。
    #[must_use]
    pub fn on_open_change(mut self, map: impl Fn(bool) -> M + 'static) -> Self {
        self.on_open_change = Some(Rc::new(map));
        self
    }

    /// 带原因关闭请求映射（设了它时关闭只发 `on_dismiss(reason)`，不再发 `on_open_change(false)`）。
    #[must_use]
    pub fn on_dismiss(mut self, map: impl Fn(DismissReason) -> M + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(map));
        self
    }
}

impl<M: Clone + 'static> From<Popup<M>> for Element<M> {
    fn from(popup: Popup<M>) -> Self {
        let mut children = vec![popup.trigger];
        if let Some(content) = popup.content {
            children.push(content);
        }
        Element::from_node(PopupNode {
            children,
            open: popup.open,
            placement: popup.placement,
            dismiss_on_outside_press: popup.dismiss_on_outside_press,
            focus_content: popup.focus_content,
            on_open_change: popup.on_open_change,
            on_dismiss: popup.on_dismiss,
        })
    }
}

/// Popup 的 crate 私有元素节点：逻辑子元素为 [trigger, content]（缺内容时只有 trigger）。
#[allow(dead_code)] // 节点字段与访问器由运行时接线任务消费；当前切片只有静态诊断/校验与单元测试读取。
pub(crate) struct PopupNode<M: Clone + 'static> {
    /// 逻辑子元素（trigger、可选 content）。
    children: Vec<Element<M>>,
    /// 父层持有的打开状态。
    pub(crate) open: bool,
    /// 首选位置。
    pub(crate) placement: OverlayPlacement,
    /// 点击外部是否关闭。
    pub(crate) dismiss_on_outside_press: bool,
    /// 是否把初始焦点移入内容。
    pub(crate) focus_content: bool,
    /// 打开请求映射。
    pub(crate) on_open_change: Option<Rc<dyn Fn(bool) -> M>>,
    /// 关闭请求映射。
    pub(crate) on_dismiss: Option<Rc<dyn Fn(DismissReason) -> M>>,
}

#[allow(dead_code)] // 运行时接线任务消费 accessors/消息映射；单元测试覆盖回调优先级。
impl<M: Clone + 'static> PopupNode<M> {
    /// 触发者元素（逻辑子元素 0）。
    #[must_use]
    pub(crate) fn trigger(&self) -> &Element<M> {
        &self.children[0]
    }

    /// 内容元素（逻辑子元素 1；缺内容为 None）。
    #[must_use]
    pub(crate) fn content(&self) -> Option<&Element<M>> {
        self.children.get(1)
    }

    /// 打开请求消息：`on_open_change(true)`；未设回调返回 None（不改业务状态）。
    #[must_use]
    pub(crate) fn open_message(&self) -> Option<M> {
        self.on_open_change.as_ref().map(|map| map(true))
    }

    /// 关闭请求消息：设了 `on_dismiss` 只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`；都未设返回 None。
    #[must_use]
    pub(crate) fn dismiss_message(&self, reason: DismissReason) -> Option<M> {
        if let Some(map) = &self.on_dismiss {
            Some(map(reason))
        } else {
            self.on_open_change.as_ref().map(|map| map(false))
        }
    }
}

impl<M: Clone + 'static> ElementNode<M> for PopupNode<M> {
    fn diagnostic(&self) -> Option<String> {
        if self.children.len() < 2 {
            Some("Popup 缺少内容".to_owned())
        } else {
            None
        }
    }

    fn children(&self) -> &[Element<M>] {
        &self.children
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn kind(&self) -> &'static str {
        "popup"
    }
}

/// 模态原语（冻结 builder；M5 Dialog 的机制层）。
///
/// 调用形状（契约 `5.5 Dialog 与 overlay 机制）：`Modal::new(title, content)`（title 为可见标题兼可访问名称；
/// content 必填，M5 把可缺省的 body/actions 合成内容元素）→ 可选 `.open(bool)`（默认 false）、
/// `.description(text)`（可选可访问描述）、`.show_close_button(bool)`（默认 false；名称「关闭」由 M5 渲染）、
/// `.dismiss_on_escape(bool)`（默认 true）、`.dismiss_on_outside_press(bool)`（默认 true；危险确认建议 false）、
/// `.on_open_change(map)`、`.on_dismiss(map)`。转成 [`Element<M>`] 用 `.into()`/`From`。
///
/// 语义：模态（层 modal、遮罩 color.bg.scrim、背景 pointer/inert/AT 不可达）、焦点陷阱、焦点进入内容第一个
/// 可交互项或运行时期望的指定项（初始焦点由角色/动作顺序决定：破坏性动作放最后；模型的 `OverlayFocusPolicy::
/// initial` 可显式指定）、关闭后焦点归还打开者。Esc 关闭（按 `dismiss_on_escape`）、点遮罩按
/// `dismiss_on_outside_press`；关闭按钮由 M5 的 Dialog 外壳渲染（`show_close_button` 是请求的一部分）。
/// 回调组合规则同 Popup：打开只发 `on_open_change(true)`；带原因的关闭在设了 `on_dismiss` 时只发它，否则
/// 发 `on_open_change(false)`。
///
/// 诊断：标题为空或纯空白时 `validate()` 返回「Modal 标题不能为空（可访问名称来源）」。
#[allow(clippy::struct_excessive_bools)] // 打开状态、关闭按钮与两项关闭策略都是独立的组件请求开关。
pub struct Modal<M: Clone + 'static> {
    /// 可见标题兼可访问名称。
    title: String,
    /// 可选可访问描述（纯文本）。
    description: Option<String>,
    /// 内容元素（逻辑子元素 0）。
    content: Element<M>,
    /// 父层持有的打开状态（默认 false）。
    open: bool,
    /// 是否显示关闭按钮（默认 false）。
    show_close_button: bool,
    /// Esc 是否关闭（默认 true）。
    dismiss_on_escape: bool,
    /// 点遮罩是否关闭（默认 true）。
    dismiss_on_outside_press: bool,
    /// 打开请求映射。
    on_open_change: Option<Rc<dyn Fn(bool) -> M>>,
    /// 关闭请求映射。
    on_dismiss: Option<Rc<dyn Fn(DismissReason) -> M>>,
}

impl<M: Clone + 'static> Modal<M> {
    /// 以标题与内容创建模态（默认关闭、不显示关闭按钮、Esc 与遮罩点击可关）。
    #[must_use]
    pub fn new(title: impl Into<String>, content: impl Into<Element<M>>) -> Self {
        Self {
            title: title.into(),
            description: None,
            content: content.into(),
            open: false,
            show_close_button: false,
            dismiss_on_escape: true,
            dismiss_on_outside_press: true,
            on_open_change: None,
            on_dismiss: None,
        }
    }

    /// 设置父层持有的打开状态（默认 false）。
    #[must_use]
    pub const fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// 设置可选可访问描述（纯文本）。
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// 设置是否显示关闭按钮（默认 false）。
    #[must_use]
    pub const fn show_close_button(mut self, show: bool) -> Self {
        self.show_close_button = show;
        self
    }

    /// 设置 Esc 是否关闭（默认 true）。
    #[must_use]
    pub const fn dismiss_on_escape(mut self, allow: bool) -> Self {
        self.dismiss_on_escape = allow;
        self
    }

    /// 设置点击遮罩是否关闭（默认 true；危险确认建议 false）。
    #[must_use]
    pub const fn dismiss_on_outside_press(mut self, allow: bool) -> Self {
        self.dismiss_on_outside_press = allow;
        self
    }

    /// 打开/关闭请求映射：打开时发 `on_open_change(true)`；未设 `on_dismiss` 时关闭发 `on_open_change(false)`。
    #[must_use]
    pub fn on_open_change(mut self, map: impl Fn(bool) -> M + 'static) -> Self {
        self.on_open_change = Some(Rc::new(map));
        self
    }

    /// 带原因关闭请求映射（设了它时关闭只发 `on_dismiss(reason)`，不再发 `on_open_change(false)`）。
    #[must_use]
    pub fn on_dismiss(mut self, map: impl Fn(DismissReason) -> M + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(map));
        self
    }
}

impl<M: Clone + 'static> From<Modal<M>> for Element<M> {
    fn from(modal: Modal<M>) -> Self {
        Element::from_node(ModalNode {
            children: vec![modal.content],
            title: modal.title,
            description: modal.description,
            open: modal.open,
            show_close_button: modal.show_close_button,
            dismiss_on_escape: modal.dismiss_on_escape,
            dismiss_on_outside_press: modal.dismiss_on_outside_press,
            on_open_change: modal.on_open_change,
            on_dismiss: modal.on_dismiss,
        })
    }
}

/// Modal 的 crate 私有元素节点：逻辑子元素为 [content]；标题/描述/关闭策略与回调供运行时消费。
#[allow(dead_code)]
// 节点字段与访问器由运行时接线任务消费；当前切片只有静态诊断/校验与单元测试读取。
#[allow(clippy::struct_excessive_bools)] // 节点如实携带打开状态、关闭按钮与两项关闭策略。
pub(crate) struct ModalNode<M: Clone + 'static> {
    /// 逻辑子元素（内容）。
    children: Vec<Element<M>>,
    /// 可见标题兼可访问名称。
    pub(crate) title: String,
    /// 可选可访问描述。
    pub(crate) description: Option<String>,
    /// 父层持有的打开状态。
    pub(crate) open: bool,
    /// 是否显示关闭按钮。
    pub(crate) show_close_button: bool,
    /// Esc 是否关闭。
    pub(crate) dismiss_on_escape: bool,
    /// 点遮罩是否关闭。
    pub(crate) dismiss_on_outside_press: bool,
    /// 打开请求映射。
    pub(crate) on_open_change: Option<Rc<dyn Fn(bool) -> M>>,
    /// 关闭请求映射。
    pub(crate) on_dismiss: Option<Rc<dyn Fn(DismissReason) -> M>>,
}

#[allow(dead_code)] // 运行时接线任务消费 accessors/消息映射；单元测试覆盖回调优先级。
impl<M: Clone + 'static> ModalNode<M> {
    /// 内容元素（逻辑子元素 0）。
    #[must_use]
    pub(crate) fn content(&self) -> &Element<M> {
        &self.children[0]
    }

    /// 打开请求消息：`on_open_change(true)`；未设回调返回 None。
    #[must_use]
    pub(crate) fn open_message(&self) -> Option<M> {
        self.on_open_change.as_ref().map(|map| map(true))
    }

    /// 关闭请求消息：设了 `on_dismiss` 只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`；都未设返回 None。
    #[must_use]
    pub(crate) fn dismiss_message(&self, reason: DismissReason) -> Option<M> {
        if let Some(map) = &self.on_dismiss {
            Some(map(reason))
        } else {
            self.on_open_change.as_ref().map(|map| map(false))
        }
    }
}

impl<M: Clone + 'static> ElementNode<M> for ModalNode<M> {
    fn diagnostic(&self) -> Option<String> {
        if self.title.trim().is_empty() {
            Some("Modal 标题不能为空（可访问名称来源）".to_owned())
        } else {
            None
        }
    }

    fn children(&self) -> &[Element<M>] {
        &self.children
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn kind(&self) -> &'static str {
        "modal"
    }
}

/// Tooltip 原语（冻结 builder；M5 Tooltip 的机制层）。
///
/// 调用形状：`Tooltip::new(trigger, text)`（`text` 为短文本提示，作为触发者的描述语义；触发器必须有名称
/// 由 M5/运行时的语义附着保证）。没有 open 属性与回调：可见性由 [`TooltipState`] 的 hover 延迟/键盘焦点
/// 立即显示/离开三事件驱动，是组件瞬态。不可聚焦、不可交互、不含按钮/链接、不抢焦点；文本作为触发者的
/// description；同一时间最多显示一个 Tooltip 由运行时协调；显示/隐藏动效用 `StandardTransition::TooltipEnter`/
/// `TooltipHide`（motion.md：延迟由浮层逻辑控制、隐藏即时或 fast）。
///
/// 诊断：提示文本为空或纯空白时 `validate()` 返回「Tooltip 提示文本不能为空」。
pub struct Tooltip<M: Clone + 'static> {
    /// 触发器元素（逻辑子元素 0）。
    trigger: Element<M>,
    /// 提示文本（触发者的描述语义）。
    text: String,
}

impl<M: Clone + 'static> Tooltip<M> {
    /// 以触发器与提示文本创建 Tooltip。
    #[must_use]
    pub fn new(trigger: impl Into<Element<M>>, text: impl Into<String>) -> Self {
        Self {
            trigger: trigger.into(),
            text: text.into(),
        }
    }
}

impl<M: Clone + 'static> From<Tooltip<M>> for Element<M> {
    fn from(tooltip: Tooltip<M>) -> Self {
        Element::from_node(TooltipNode {
            children: vec![tooltip.trigger],
            text: tooltip.text,
        })
    }
}

/// Tooltip 的 crate 私有元素节点：逻辑子元素为 [trigger]；文本作为描述语义由运行时附着。
#[allow(dead_code)] // 节点字段与触发者访问器由运行时接线任务消费。
pub(crate) struct TooltipNode<M: Clone + 'static> {
    /// 逻辑子元素（触发器）。
    children: Vec<Element<M>>,
    /// 提示文本（触发者的描述语义）。
    pub(crate) text: String,
}

#[allow(dead_code)] // 运行时接线任务消费触发者访问器。
impl<M: Clone + 'static> TooltipNode<M> {
    /// 触发器元素（逻辑子元素 0）。
    #[must_use]
    pub(crate) fn trigger(&self) -> &Element<M> {
        &self.children[0]
    }
}

impl<M: Clone + 'static> ElementNode<M> for TooltipNode<M> {
    fn diagnostic(&self) -> Option<String> {
        if self.text.trim().is_empty() {
            Some("Tooltip 提示文本不能为空".to_owned())
        } else {
            None
        }
    }

    fn children(&self) -> &[Element<M>] {
        &self.children
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn kind(&self) -> &'static str {
        "tooltip"
    }
}

/// Toast 宿主原语（冻结 builder；M5 `ToastHost<M>` 的机制层/可直接重导出）。
///
/// 调用形状（契约 `5.5）：`ToastHost::new(state)` + `.on_remove(map: impl Fn(ToastId, ToastEndReason) -> M +
/// 'static)`；转成 [`Element<M>`] 用 `.into()`/`From`。`state` 是 [`ToastHostState<M>`] 投递句柄；本节点是
/// 视图树里的宿主挂载点，运行时把它提升到 `layer.toast` 区域（每窗口一个 Toast 区域/队列/live region）。
/// 每条 Toast 结束（含动作触发）时运行时按 [`ToastHostEvent::Removed`] 调 `on_remove(map)(id, reason)` 得到
/// 一条消息；动作事件按 [`ToastHostEvent::Action`] 的消息直接发送。Toast 区域不是模态：不遮罩、不 inert、
/// 不 trap、不抢焦点；只在自己的表面接收指针。
///
/// 节点没有子元素与静态诊断（内容与计时都由宿主模型拥有）。
pub struct ToastHost<M: Clone + 'static> {
    /// 投递句柄。
    state: ToastHostState<M>,
    /// 移除回调映射（id + 原因 -> 消息）。
    on_remove: Option<Rc<dyn Fn(ToastId, ToastEndReason) -> M>>,
}

impl<M: Clone + 'static> ToastHost<M> {
    /// 以投递句柄创建 Toast 宿主挂载点。
    #[must_use]
    pub fn new(state: ToastHostState<M>) -> Self {
        Self {
            state,
            on_remove: None,
        }
    }

    /// 每条 Toast 结束时一次（含动作触发）的移除回调映射：`(id, reason) -> M`。
    #[must_use]
    pub fn on_remove(mut self, map: impl Fn(ToastId, ToastEndReason) -> M + 'static) -> Self {
        self.on_remove = Some(Rc::new(map));
        self
    }
}

impl<M: Clone + 'static> From<ToastHost<M>> for Element<M> {
    fn from(host: ToastHost<M>) -> Self {
        Element::from_node(ToastHostNode {
            state: host.state,
            on_remove: host.on_remove,
        })
    }
}

/// ToastHost 的 crate 私有元素节点：无子元素；持有投递句柄与移除回调映射。
#[allow(dead_code)] // 节点字段与访问器由运行时接线任务消费；单元测试验证句柄共享与移除映射。
pub(crate) struct ToastHostNode<M: Clone + 'static> {
    /// 投递句柄（与父层共享的窗口队列入口）。
    pub(crate) state: ToastHostState<M>,
    /// 移除回调映射。
    pub(crate) on_remove: Option<Rc<dyn Fn(ToastId, ToastEndReason) -> M>>,
}

#[allow(dead_code)] // 运行时接线任务消费投递句柄与移除映射。
impl<M: Clone + 'static> ToastHostNode<M> {
    /// 投递句柄的引用。
    #[must_use]
    pub(crate) fn state(&self) -> &ToastHostState<M> {
        &self.state
    }

    /// 结束消息：`map(id, reason)`；未设回调返回 None。
    #[must_use]
    pub(crate) fn on_remove_message(&self, id: ToastId, reason: ToastEndReason) -> Option<M> {
        self.on_remove.as_ref().map(|map| map(id, reason))
    }
}

impl<M: Clone + 'static> ElementNode<M> for ToastHostNode<M> {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn kind(&self) -> &'static str {
        "toast-host"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::box_model::Box;

    /// 测试消息类型：回调映射到可比较的消息值。
    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Msg {
        /// on_open_change 消息。
        Open(bool),
        /// on_dismiss 消息。
        Dismiss(DismissReason),
        /// Toast 移除消息。
        Removed(ToastId, ToastEndReason),
    }

    #[test]
    fn popup_node_keeps_children_callbacks_and_diagnostic() {
        let missing: Element<Msg> = Popup::new(Box::new()).into();
        assert_eq!(
            missing.validate().expect_err("缺内容应校验失败").message(),
            "Popup 缺少内容"
        );
        let node = missing
            .node()
            .as_any()
            .downcast_ref::<PopupNode<Msg>>()
            .expect("Popup 节点");
        assert_eq!(node.kind(), "popup");
        assert_eq!(node.children().len(), 1);
        assert!(node.content().is_none());
        assert_eq!(node.open_message(), None);
        assert_eq!(node.dismiss_message(DismissReason::Escape), None);
        assert!(!node.open);
        assert_eq!(node.placement, OverlayPlacement::default());
        assert!(node.dismiss_on_outside_press);
        assert!(!node.focus_content);

        let element: Element<Msg> = Popup::new(Box::new())
            .content(Box::new())
            .open(true)
            .placement(OverlayPlacement::new(OverlaySide::Right, OverlayAlign::End))
            .dismiss_on_outside_press(false)
            .focus_content(true)
            .on_open_change(Msg::Open)
            .into();
        assert!(element.validate().is_ok());
        let node = element
            .node()
            .as_any()
            .downcast_ref::<PopupNode<Msg>>()
            .expect("Popup 节点");
        assert_eq!(node.kind(), "popup");
        assert_eq!(node.children().len(), 2);
        assert!(node.content().is_some());
        assert!(node.trigger().validate().is_ok());
        assert!(node.open);
        assert_eq!(node.placement.side(), OverlaySide::Right);
        assert_eq!(node.placement.align(), OverlayAlign::End);
        assert!(!node.dismiss_on_outside_press);
        assert!(node.focus_content);
        assert_eq!(node.open_message(), Some(Msg::Open(true)));
        // 只设 on_open_change：关闭请求走 on_open_change(false)。
        assert_eq!(
            node.dismiss_message(DismissReason::OutsidePress),
            Some(Msg::Open(false))
        );
    }

    #[test]
    fn popup_on_dismiss_takes_precedence_over_on_open_change_false() {
        let element: Element<Msg> = Popup::new(Box::new())
            .content(Box::new())
            .on_open_change(Msg::Open)
            .on_dismiss(Msg::Dismiss)
            .into();
        let node = element
            .node()
            .as_any()
            .downcast_ref::<PopupNode<Msg>>()
            .expect("Popup 节点");
        assert_eq!(node.open_message(), Some(Msg::Open(true)));
        assert_eq!(
            node.dismiss_message(DismissReason::Escape),
            Some(Msg::Dismiss(DismissReason::Escape))
        );
        assert_eq!(
            node.dismiss_message(DismissReason::TriggerActivated),
            Some(Msg::Dismiss(DismissReason::TriggerActivated))
        );
    }

    #[test]
    fn modal_node_validates_title_and_maps_callbacks() {
        let blank: Element<Msg> = Modal::new("   ", Box::new()).into();
        assert_eq!(
            blank.validate().expect_err("空标题应校验失败").message(),
            "Modal 标题不能为空（可访问名称来源）"
        );
        let element: Element<Msg> = Modal::new("删除文件？", Box::new())
            .description("不可恢复")
            .open(true)
            .show_close_button(true)
            .dismiss_on_escape(false)
            .dismiss_on_outside_press(false)
            .on_open_change(Msg::Open)
            .on_dismiss(Msg::Dismiss)
            .into();
        assert!(element.validate().is_ok());
        let node = element
            .node()
            .as_any()
            .downcast_ref::<ModalNode<Msg>>()
            .expect("Modal 节点");
        assert_eq!(node.kind(), "modal");
        assert_eq!(node.children().len(), 1);
        assert_eq!(node.content().validate(), Ok(()));
        assert_eq!(node.title, "删除文件？");
        assert_eq!(node.description.as_deref(), Some("不可恢复"));
        assert!(node.open);
        assert!(node.show_close_button);
        assert!(!node.dismiss_on_escape);
        assert!(!node.dismiss_on_outside_press);
        assert_eq!(node.open_message(), Some(Msg::Open(true)));
        assert_eq!(
            node.dismiss_message(DismissReason::CloseButton),
            Some(Msg::Dismiss(DismissReason::CloseButton))
        );
    }

    #[test]
    fn modal_without_on_dismiss_falls_back_to_open_change_false() {
        let element: Element<Msg> = Modal::new("标题", Box::new())
            .on_open_change(Msg::Open)
            .into();
        let node = element
            .node()
            .as_any()
            .downcast_ref::<ModalNode<Msg>>()
            .expect("Modal 节点");
        assert_eq!(
            node.dismiss_message(DismissReason::Escape),
            Some(Msg::Open(false))
        );
        assert_eq!(node.open_message(), Some(Msg::Open(true)));
    }

    #[test]
    fn tooltip_node_keeps_trigger_and_text_with_diagnostic() {
        let blank: Element<Msg> = Tooltip::new(Box::new(), "  ").into();
        assert_eq!(
            blank.validate().expect_err("空文本应校验失败").message(),
            "Tooltip 提示文本不能为空"
        );
        let element: Element<Msg> = Tooltip::new(Box::new(), "复制链接").into();
        assert!(element.validate().is_ok());
        let node = element
            .node()
            .as_any()
            .downcast_ref::<TooltipNode<Msg>>()
            .expect("Tooltip 节点");
        assert_eq!(node.kind(), "tooltip");
        assert_eq!(node.children().len(), 1);
        assert_eq!(node.trigger().validate(), Ok(()));
        assert_eq!(node.text, "复制链接");
    }

    #[test]
    fn toast_host_node_maps_removal_and_shares_state() {
        let state: ToastHostState<Msg> = ToastHostState::new();
        let handle = state.clone();
        let element: Element<Msg> = ToastHost::new(state).on_remove(Msg::Removed).into();
        assert!(element.validate().is_ok());
        let node = element
            .node()
            .as_any()
            .downcast_ref::<ToastHostNode<Msg>>()
            .expect("ToastHost 节点");
        assert_eq!(node.kind(), "toast-host");
        assert!(node.children().is_empty());
        handle.push(ToastSpec::info("已保存"));
        let mut host = ToastHostModel::new(node.state().clone(), ToastHostConfig::default());
        let events = host.tick(Duration::ZERO);
        match events.as_slice() {
            [
                ToastHostEvent::Announce {
                    id,
                    tone,
                    live,
                    message,
                },
            ] => {
                assert_eq!(id.value(), 1);
                assert_eq!(*tone, ToastTone::Info);
                assert_eq!(*live, Live::Polite);
                assert_eq!(message, "已保存");
                assert_eq!(
                    node.on_remove_message(*id, ToastEndReason::Timeout),
                    Some(Msg::Removed(*id, ToastEndReason::Timeout))
                );
            }
            other => panic!("unexpected events: {other:?}"),
        }
        let plain: Element<Msg> = ToastHost::new(ToastHostState::new()).into();
        let plain_node = plain
            .node()
            .as_any()
            .downcast_ref::<ToastHostNode<Msg>>()
            .expect("ToastHost 节点");
        assert_eq!(
            plain_node.on_remove_message(ToastId::new(1), ToastEndReason::Dismissed),
            None
        );
    }

    #[test]
    fn toast_tone_maps_live_region_and_spec_keeps_content() {
        assert_eq!(ToastTone::Info.live(), Live::Polite);
        assert_eq!(ToastTone::Success.live(), Live::Polite);
        assert_eq!(ToastTone::Warning.live(), Live::Polite);
        assert_eq!(ToastTone::Danger.live(), Live::Assertive);

        let spec: ToastSpec<Msg> = ToastSpec::warning("磁盘空间不足")
            .action("清理", Msg::Open(true))
            .dismissible(true);
        assert_eq!(spec.tone(), ToastTone::Warning);
        assert_eq!(spec.message(), "磁盘空间不足");
        assert_eq!(spec.action_label(), Some("清理"));
        assert_eq!(
            spec.action_spec().map(ToastAction::message),
            Some(&Msg::Open(true))
        );
        assert!(spec.is_dismissible());
        assert!(spec.is_interactive());
        assert!(!ToastSpec::<Msg>::info("仅信息").is_interactive());
        // 单槽位：后设覆盖先设。
        let replaced: ToastSpec<Msg> = ToastSpec::info("x")
            .action("先", Msg::Open(true))
            .action("后", Msg::Open(false));
        assert_eq!(replaced.action_label(), Some("后"));
        assert_eq!(
            replaced.action_spec().map(ToastAction::message),
            Some(&Msg::Open(false))
        );
    }

    #[test]
    fn dismiss_reason_and_end_reason_names_are_stable() {
        assert_eq!(DismissReason::ALL.len(), 6);
        assert_eq!(DismissReason::CloseButton.as_str(), "close-button");
        assert_eq!(
            DismissReason::TriggerActivated.to_string(),
            "trigger-activated"
        );
        assert_eq!(ToastEndReason::ALL.len(), 4);
        assert_eq!(ToastEndReason::ActionTriggered.as_str(), "action-triggered");
        assert_eq!(ToastEndReason::HostCleared.to_string(), "host-cleared");
        assert_eq!(ToastId::new(7).to_string(), "toast#7");
        assert_eq!(OverlaySide::Top.opposite(), OverlaySide::Bottom);
        assert_eq!(OverlaySide::Left.opposite(), OverlaySide::Right);
        assert!(OverlaySide::Bottom.is_vertical());
        assert!(!OverlaySide::Right.is_vertical());
    }
}
