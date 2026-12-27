//! `Tooltip<M>`：为触发元素提供简短补充描述（组件壳，映射 `gelv_ui::Tooltip` 原语）。
//!
//! 可见性瞬态由 `TooltipState` 驱动（hover 延迟 400ms、键盘焦点立即、Esc/离开/失焦立即隐藏、不抢焦点、
//! 不可交互）；文本作为触发者 description。空/仅空白文本是静态校验错误（「Tooltip 提示文本不能为空」）。
//! 触发器必须有可访问名称：组件无法从通用 `Element<M>` 读取名称，运行时语义树接入后需在验收中核对
//! （见过程记录缺口）。

use gelv_ui::{Element, Tooltip as UiTooltip};

/// Tooltip 组件壳：`new(trigger, text)` 后经 `Into<Element<M>>` 转为浮层原语。
///
/// `M` 仅用于触发者元素的消息类型；Tooltip 自身无回调与打开状态。触发者自身的 `Pressable`/`IconButton`
/// 等由页面提供并负责名称；Tooltip 文本只作为补充描述，不替代触发器名称。
pub struct Tooltip<M: Clone + 'static> {
    trigger: Element<M>,
    text: String,
}

impl<M: Clone + 'static> Tooltip<M> {
    /// 用触发者与短文本创建 Tooltip；空/仅空白文本在 `validate()` 时报「Tooltip 提示文本不能为空」。
    #[must_use]
    pub fn new(trigger: impl Into<Element<M>>, text: impl Into<String>) -> Self {
        Self {
            trigger: trigger.into(),
            text: text.into(),
        }
    }
}

// 契约（component-api-contract `3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<M: Clone + 'static> Into<Element<M>> for Tooltip<M> {
    /// 展开为 `Tooltip` 浮层原语（`kind = "tooltip"`，children = [trigger]）。
    fn into(self) -> Element<M> {
        UiTooltip::new(self.trigger, self.text).into()
    }
}
