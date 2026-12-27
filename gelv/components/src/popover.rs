//! `Popover<M>`：锚定触发者的非模态浮层容器（映射 `gelv_ui::Popup` 原语）。
//!
//! 非模态、无遮罩、无焦点陷阱；Esc/外部点击关闭（按策略），关闭后焦点回触发者；`content` 必填。
//! 打开状态由父层持有（`.open(bool)` 默认 false）；触发者自带 `on_press` 由页面负责切换 open；
//! `on_open_change(true)` 的打开归属由页面/组件决定（组件不代发打开消息，只把原语的关闭请求映射回来：
//! 设了 `on_dismiss` 时只发 `on_dismiss(reason)`，否则发 `on_open_change(false)`）。
//! 触发者 `expanded` 状态与 `controls` 关系由运行时 Popup 语义自动补齐（内容可见时 controls 指向内容根）；
//! 内容包一层 `FocusScope`（role Pane，不陷阱/无 roving）作为稳定内容根，内部交互节点由运行时内容 lowering 挂载。

use std::rc::Rc;

use gelv_ui::overlays::DismissReason;
use gelv_ui::semantics::Role;
use gelv_ui::{Element, FocusScope, OverlayPlacement, Popup as UiPopup};

/// Popover 组件：触发者 + 必填内容 + 父层打开状态 + 关闭请求回调。
///
/// `content` 缺失时 `validate()` 返回「Popover 缺少内容」。`placement` 缺省时沿用原语默认
/// Bottom/Start；`dismiss_on_outside_press` 默认 true；`focus_content` 默认 false。内容子树由运行时
/// 浮层内容挂载（Pressable/FocusScope 等可交互节点可用），组件把内容包在 `FocusScope(role Pane)` 作为稳定内容根。
pub struct Popover<M: Clone + 'static> {
    trigger: Element<M>,
    open: bool,
    content: Option<Element<M>>,
    placement: Option<OverlayPlacement>,
    dismiss_on_outside_press: bool,
    focus_content: bool,
    on_open_change: Option<Rc<dyn Fn(bool) -> M>>,
    on_dismiss: Option<Rc<dyn Fn(DismissReason) -> M>>,
}

impl<M: Clone + 'static> Popover<M> {
    /// 用触发者创建 Popover：默认关闭、内容必填（后续 `.content`）、外部点击可关、不移动焦点。
    #[must_use]
    pub fn new(trigger: impl Into<Element<M>>) -> Self {
        Self {
            trigger: trigger.into(),
            open: false,
            content: None,
            placement: None,
            dismiss_on_outside_press: true,
            focus_content: false,
            on_open_change: None,
            on_dismiss: None,
        }
    }

    /// 父层持有的打开状态（默认 false）。
    #[must_use]
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// 浮层内容（必填；缺失时静态诊断「Popover 缺少内容」）。
    #[must_use]
    pub fn content(mut self, content: impl Into<Element<M>>) -> Self {
        self.content = Some(content.into());
        self
    }

    /// 首选位置（自动避让/翻转/平移由浮层定位模型负责）；缺省 Bottom/Start。
    #[must_use]
    pub fn placement(mut self, placement: OverlayPlacement) -> Self {
        self.placement = Some(placement);
        self
    }

    /// 点击外部是否关闭（默认 true）。
    #[must_use]
    pub fn dismiss_on_outside_press(mut self, allow: bool) -> Self {
        self.dismiss_on_outside_press = allow;
        self
    }

    /// 是否把初始焦点移入内容（默认 false；不建焦点陷阱）。
    #[must_use]
    pub fn focus_content(mut self, focus: bool) -> Self {
        self.focus_content = focus;
        self
    }

    /// 打开/关闭请求映射：打开时发 `on_open_change(true)`；未设 `on_dismiss` 时关闭发
    /// `on_open_change(false)`。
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

// 契约（component-api-contract `3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<M: Clone + 'static> Into<Element<M>> for Popover<M> {
    /// 展开为 `Popup` 浮层原语；缺内容返回只带诊断的元素。
    fn into(self) -> Element<M> {
        let Some(content) = self.content else {
            return Element::diagnostic("Popover 缺少内容");
        };
        // 内容根包一层语义 Pane（不陷阱/无 roving 的 FocusScope）：浮层触发者的 controls 指向该内容根，
        // 内容内交互节点仍走运行时 overlay 内容 lowering；FocusScope 布局透明，不改变内容尺寸/位置。
        let content: Element<M> = FocusScope::new(content).role(Role::Pane).into();
        let mut popup = UiPopup::new(self.trigger)
            .open(self.open)
            .content(content)
            .dismiss_on_outside_press(self.dismiss_on_outside_press)
            .focus_content(self.focus_content);
        if let Some(placement) = self.placement {
            popup = popup.placement(placement);
        }
        if let Some(map) = self.on_open_change {
            popup = popup.on_open_change(move |open| map(open));
        }
        if let Some(map) = self.on_dismiss {
            popup = popup.on_dismiss(move |reason| map(reason));
        }
        popup.into()
    }
}
