//! `Toast<M>` / `ToastHost<M>`：短暂通知与宿主挂载点（组件壳，映射 `ToastSpec`/`IntoToastSpec` 与
//! `gelv_ui::ToastHost` 原语）。
//!
//! `Toast::info/success/warning/danger(message)` 构造纯文本通知；`action(label, message)` 单槽位（后设覆盖
//! 先设；动作激活先发动作消息再按 ActionTriggered 结束）；`dismissible(bool)` 默认 false（关闭按钮名称
//! 「关闭通知」）。`Toast<M>` 通过本地 `IntoToastSpec<M>` 实现投递给 `ToastHostState<M>::push`（无孤儿规则
//! 问题；也可直接传 `ToastSpec`）。`ToastHost<M>::new(state)` + `on_remove(impl Fn(ToastId, ToastEndReason)
//! -> M + 'static)` 包装 `gelv_ui::ToastHost`；队列/堆叠/计时/live region/on_remove 由运行时浮层接线负责。
//!
//! 诊断：`Toast::validate()` 对空/仅空白消息返回「Toast 消息不能为空」、空动作标签返回「Toast 动作标签不能
//! 为空（可访问名称来源）」。`Toast` 不是元素节点、`ToastHostState` 是 `gelv_ui` 共享句柄且无待处理内容读取，
//! 故空消息无法进入 `Element::validate()` 的静态校验；页面投递前调用 `Toast::validate()`（或在
//! `gelv_ui` 的 ToastSpec/push 增加校验）——记录为缺口。

use std::rc::Rc;

use gelv_ui::overlays::{IntoToastSpec, ToastSpec};
use gelv_ui::{
    Element, ToastEndReason, ToastHost as UiToastHost, ToastHostState, ToastId, ToastTone, UiError,
};

/// Toast 空消息的静态诊断。
pub(crate) const TOAST_EMPTY_MESSAGE: &str = "Toast 消息不能为空";
/// Toast 空动作标签的静态诊断。
pub(crate) const TOAST_EMPTY_ACTION_LABEL: &str = "Toast 动作标签不能为空（可访问名称来源）";

/// 一条 Toast 的通知内容（语气 + 纯文本消息 + 可选单动作 + 可选关闭）；不含身份/时长/位置/层级。
#[derive(Clone)]
pub struct Toast<M: Clone + 'static> {
    tone: ToastTone,
    message: String,
    action: Option<(String, M)>,
    dismissible: bool,
}

impl<M: Clone + 'static> Toast<M> {
    /// 普通信息 Toast（polite 播报）。
    #[must_use]
    pub fn info(message: impl Into<String>) -> Self {
        Self::new(ToastTone::Info, message)
    }

    /// 成功结果 Toast（polite 播报）。
    #[must_use]
    pub fn success(message: impl Into<String>) -> Self {
        Self::new(ToastTone::Success, message)
    }

    /// 警告 Toast（polite 播报）。
    #[must_use]
    pub fn warning(message: impl Into<String>) -> Self {
        Self::new(ToastTone::Warning, message)
    }

    /// 严重错误 Toast（assertive 播报；不靠颜色表达）。
    #[must_use]
    pub fn danger(message: impl Into<String>) -> Self {
        Self::new(ToastTone::Danger, message)
    }

    fn new(tone: ToastTone, message: impl Into<String>) -> Self {
        Self {
            tone,
            message: message.into(),
            action: None,
            dismissible: false,
        }
    }

    /// 可选单个动作（标签可见且是名称；激活动作发一次 message 并按 ActionTriggered 结束）；后设覆盖先设。
    #[must_use]
    pub fn action(mut self, label: impl Into<String>, message: M) -> Self {
        self.action = Some((label.into(), message));
        self
    }

    /// 是否带关闭按钮（默认 false；按钮名称「关闭通知」；不延长 4s 默认时长）。
    #[must_use]
    pub fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }

    /// 校验可读内容：空/仅空白消息与空动作标签返回可读诊断（不改变 Toast，由页面投递前调用）。
    ///
    /// # Errors
    ///
    /// 消息为空/仅空白或动作标签为空/仅空白时返回 `UiError`。
    pub fn validate(&self) -> Result<(), UiError> {
        if self.message.trim().is_empty() {
            return Err(UiError::new(TOAST_EMPTY_MESSAGE));
        }
        if let Some((label, _)) = &self.action
            && label.trim().is_empty()
        {
            return Err(UiError::new(TOAST_EMPTY_ACTION_LABEL));
        }
        Ok(())
    }
}

impl<M: Clone + 'static> IntoToastSpec<M> for Toast<M> {
    fn into_toast_spec(self) -> ToastSpec<M> {
        let mut spec = ToastSpec::new(self.tone, self.message);
        if let Some((label, message)) = self.action {
            spec = spec.action(label, message);
        }
        spec.dismissible(self.dismissible)
    }
}

/// Toast 宿主挂载点（`M: Clone + 'static`）：视图树节点由运行时提升到 `layer.toast` 区域；不占普通布局。
pub struct ToastHost<M: Clone + 'static> {
    state: ToastHostState<M>,
    on_remove: Option<Rc<dyn Fn(ToastId, ToastEndReason) -> M>>,
}

impl<M: Clone + 'static> ToastHost<M> {
    /// 用父层持有的投递句柄创建宿主挂载点。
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

// 契约（component-api-contract `3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<M: Clone + 'static> Into<Element<M>> for ToastHost<M> {
    /// 展开为 `ToastHost` 浮层原语（`kind = "toast-host"`，无普通布局子项）。
    fn into(self) -> Element<M> {
        let mut host = UiToastHost::new(self.state);
        if let Some(map) = self.on_remove {
            host = host.on_remove(move |id, reason| map(id, reason));
        }
        host.into()
    }
}
