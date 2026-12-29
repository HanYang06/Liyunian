//! 冻结的公开浮层原语 builder 与元素节点：[`Popup`]、[`Modal`]、[`Tooltip`]、[`ToastHost`]。

use std::rc::Rc;

use crate::element::{Element, ElementNode};

#[allow(clippy::wildcard_imports)]
use super::*;

/// 节点回调的打开请求消息：`on_open_change(true)`；未设回调返回 None（不改业务状态）。
fn open_request_message<M>(on_open_change: Option<&Rc<dyn Fn(bool) -> M>>) -> Option<M> {
    on_open_change.map(|map| map(true))
}

/// 节点回调的关闭请求消息：设了 `on_dismiss` 只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`；都未设返回 None。
fn dismiss_request_message<M>(
    on_open_change: Option<&Rc<dyn Fn(bool) -> M>>,
    on_dismiss: Option<&Rc<dyn Fn(DismissReason) -> M>>,
    reason: DismissReason,
) -> Option<M> {
    if let Some(map) = on_dismiss {
        Some(map(reason))
    } else {
        on_open_change.map(|map| map(false))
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
    #[allow(dead_code)] // 单元测试覆盖回调映射；运行时经接线快照映射消息。
    pub(crate) fn open_message(&self) -> Option<M> {
        open_request_message(self.on_open_change.as_ref())
    }

    /// 关闭请求消息：设了 `on_dismiss` 只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`；都未设返回 None。
    #[must_use]
    #[allow(dead_code)] // 单元测试覆盖回调映射优先级；运行时经接线快照映射消息。
    pub(crate) fn dismiss_message(&self, reason: DismissReason) -> Option<M> {
        dismiss_request_message(
            self.on_open_change.as_ref(),
            self.on_dismiss.as_ref(),
            reason,
        )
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
    #[allow(dead_code)] // 单元测试断言关闭按钮请求字段；供运行时/组件读取的节点快照状态。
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

impl<M: Clone + 'static> ModalNode<M> {
    /// 内容元素（逻辑子元素 0）。
    #[must_use]
    pub(crate) fn content(&self) -> &Element<M> {
        &self.children[0]
    }

    /// 打开请求消息：`on_open_change(true)`；未设回调返回 None。
    #[must_use]
    #[allow(dead_code)] // 单元测试覆盖回调映射；运行时经接线快照映射消息。
    pub(crate) fn open_message(&self) -> Option<M> {
        open_request_message(self.on_open_change.as_ref())
    }

    /// 关闭请求消息：设了 `on_dismiss` 只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`；都未设返回 None。
    #[must_use]
    #[allow(dead_code)] // 单元测试覆盖回调映射优先级；运行时经接线快照映射消息。
    pub(crate) fn dismiss_message(&self, reason: DismissReason) -> Option<M> {
        dismiss_request_message(
            self.on_open_change.as_ref(),
            self.on_dismiss.as_ref(),
            reason,
        )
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
pub(crate) struct TooltipNode<M: Clone + 'static> {
    /// 逻辑子元素（触发器）。
    children: Vec<Element<M>>,
    /// 提示文本（触发者的描述语义）。
    pub(crate) text: String,
}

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
pub(crate) struct ToastHostNode<M: Clone + 'static> {
    /// 投递句柄（与父层共享的窗口队列入口）。
    pub(crate) state: ToastHostState<M>,
    /// 移除回调映射。
    pub(crate) on_remove: Option<Rc<dyn Fn(ToastId, ToastEndReason) -> M>>,
}

impl<M: Clone + 'static> ToastHostNode<M> {
    /// 投递句柄的引用。
    #[must_use]
    #[allow(dead_code)] // 单元测试验证句柄共享；运行时经接线直接读取节点句柄字段。
    pub(crate) fn state(&self) -> &ToastHostState<M> {
        &self.state
    }

    /// 结束消息：`map(id, reason)`；未设回调返回 None。
    #[must_use]
    #[allow(dead_code)] // 单元测试验证移除映射；运行时经接线直接读取节点回调字段。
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
