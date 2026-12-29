//! 层级值、浮层键/状态/打开触发源，以及宿主选项、焦点策略与只读快照类型。

use std::fmt;

use crate::focus::{FocusId, ScopeId};
use crate::geometry::Rect;
use crate::theme::Theme;
use crate::tokens;

#[allow(clippy::wildcard_imports)]
use super::*;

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
    pub(super) layer: OverlayLayer,
    /// 父浮层键（子浮层排在父链之上，并随父浮层关闭）。
    pub(super) parent: Option<OverlayKey>,
    /// 是否模态（必须与 `layer == Modal` 一致）。
    pub(super) modal: bool,
    /// 是否接收指针（非交互 Tooltip 为 false；Toast 区域由运行时按是否存在可交互 Toast 切换）。
    pub(super) interactive: bool,
    /// Esc 是否产生关闭意图。
    pub(super) dismiss_on_escape: bool,
    /// 外部点击/遮罩点击是否产生关闭意图。
    pub(super) dismiss_on_outside_press: bool,
    /// 锚点丢失是否关闭（默认 true；策略可关）。
    pub(super) close_on_anchor_lost: bool,
    /// 焦点/键盘策略。
    pub(super) focus: OverlayFocusPolicy,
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
