//! `Checkbox<M>`：独立复选（role CheckBox；checked/indeterminate/disabled/invalid；Space/点击切换）。
//! 指示器用 Box/Frame 几何图形绘制（选中圆点/混合横条），不依赖尚未接线的 IconGlyph 绘制。

use std::rc::Rc;

use gelv_ui::semantics::{Role, ToggleState};
use gelv_ui::{
    Box, CrossAxis, Element, Frame, InteractionState, MainAxis, Pressable, SizeRule, Text,
    TextTone, tokens,
};

use crate::ControlSize;
use crate::palette::CONTROL_RADIUS;

/// 空标签的静态诊断（沿用字段错误表格式；Checkbox 标签同时是可见文本与可访问名称）。
pub(crate) const CHECKBOX_MISSING_LABEL: &str = "Checkbox 缺少标签（可访问名称来源）";

/// 独立复选框（`M: Clone + 'static`）：标签可见文本也是可访问名称；空/仅空白标签是静态校验错误。
///
/// 父层受控 `checked`（默认 false）与 `indeterminate`（只改呈现/`Mixed` 语义；激活约定 `on_change(true)`）。
/// `on_change(map: impl Fn(bool) -> M + 'static)` 发送下一次的 checked 值；Space/点击标签或控件切换；
/// 无 on_change 时激活不改值（受控组件不自行改业务状态）。`invalid` 只影响指示器边框/语义；
/// `disabled` 清 hover/pressed、阻止激活；标签/指示器不因 invalid 变大或加粗。
#[allow(clippy::struct_excessive_bools)] // 字段契约的布尔属性（checked/indeterminate/disabled/invalid 等）逐个映射。
pub struct Checkbox<M: Clone + 'static> {
    label: String,
    checked: bool,
    indeterminate: bool,
    disabled: bool,
    invalid: bool,
    size: ControlSize,
    on_change: Option<Rc<dyn Fn(bool) -> M>>,
}

/// 内容闭包捕获的复选规格（纯值，不含消息与标签文本）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CheckboxSpec {
    disabled: bool,
    invalid: bool,
    size: ControlSize,
}

impl<M: Clone + 'static> Checkbox<M> {
    /// 用标签创建复选框：默认未选、非混合、启用、有效、Md。
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            checked: false,
            indeterminate: false,
            disabled: false,
            invalid: false,
            size: ControlSize::Md,
            on_change: None,
        }
    }

    /// 是否选中（业务状态，父层持有；默认 false）。
    #[must_use]
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// 混合态（只改呈现与 `Mixed` 语义；激活时约定 on_change(true) 选中）。
    #[must_use]
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    /// 禁用（默认 false；不聚焦、不切换、不发消息、不显示 hover/pressed）。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 校验失败（语义 invalid；指示器边框 danger；不改变尺寸/标签字号）。
    #[must_use]
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// 尺寸档（默认 Md；指示器取 `size.icon.*`，命中带高度不小于 `size.control.*`）。
    #[must_use]
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// 下一次 checked 值的消息映射（`Fn(bool) -> M + 'static`；Space/点击标签或控件切换）。
    #[must_use]
    pub fn on_change(mut self, map: impl Fn(bool) -> M + 'static) -> Self {
        self.on_change = Some(Rc::new(map));
        self
    }
}

/// 复选内容：指示器（选中圆点/混合横条/未选空框）+ 标签 Text；按 InteractionState 选语义色。
fn checkbox_content<M: Clone + 'static>(
    label: &str,
    spec: CheckboxSpec,
    state: &InteractionState,
) -> Element<M> {
    let disabled = spec.disabled || state.disabled();
    let toggle = state.checked();
    let checked_or_mixed = !matches!(toggle, ToggleState::Off);
    let side = spec.size.icon_size().token();
    let mark = if disabled {
        tokens::TEXT_DISABLED
    } else {
        tokens::TEXT_ONACCENT
    };
    let fill = if disabled {
        tokens::BG_DISABLED
    } else if state.pressed() {
        if checked_or_mixed {
            tokens::ACCENT_PRESSED
        } else {
            tokens::STATE_PRESSED
        }
    } else if state.hovered() {
        if checked_or_mixed {
            tokens::ACCENT_HOVER
        } else {
            tokens::STATE_HOVER
        }
    } else if checked_or_mixed {
        tokens::ACCENT_DEFAULT
    } else {
        tokens::BG_SURFACE
    };
    let border = if disabled {
        tokens::BORDER_SUBTLE
    } else if spec.invalid {
        tokens::DANGER_DEFAULT
    } else if checked_or_mixed {
        tokens::ACCENT_DEFAULT
    } else {
        tokens::BORDER_DEFAULT
    };
    let mut indicator = Frame::<M>::row()
        .width(SizeRule::fixed(side))
        .height(SizeRule::fixed(side))
        .justify(MainAxis::Center)
        .align(CrossAxis::Center)
        .radius(tokens::RADIUS_2)
        .background(fill)
        .border(border, tokens::BORDER_1);
    if toggle == ToggleState::On {
        indicator = indicator.child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_2))
                .height(SizeRule::fixed(tokens::SPACE_2))
                .radius(tokens::RADIUS_1)
                .background(mark),
        );
    } else if toggle == ToggleState::Mixed {
        indicator = indicator.child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_3))
                .height(SizeRule::fixed(tokens::BORDER_2))
                .radius(tokens::BORDER_1)
                .background(mark),
        );
    }
    let label_tone = if disabled {
        TextTone::Disabled
    } else {
        TextTone::Primary
    };
    Frame::<M>::row()
        .min_height(spec.size.token())
        .gap(tokens::SPACE_3)
        .align(CrossAxis::Center)
        .child(indicator)
        .child(Text::body(label.to_owned()).tone(label_tone))
        .into()
}

// 契约（component-api-contract §3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<M: Clone + 'static> Into<Element<M>> for Checkbox<M> {
    /// 展开为 `Pressable`（role CheckBox、名称=标签、checked/mixed、disabled/invalid）+ 内容闭包；
    /// 空标签返回只带诊断的元素。
    fn into(self) -> Element<M> {
        if self.label.trim().is_empty() {
            return Element::diagnostic(CHECKBOX_MISSING_LABEL);
        }
        let toggle = if self.indeterminate {
            ToggleState::Mixed
        } else if self.checked {
            ToggleState::On
        } else {
            ToggleState::Off
        };
        let next = if self.indeterminate {
            true
        } else {
            !self.checked
        };
        let spec = CheckboxSpec {
            disabled: self.disabled,
            invalid: self.invalid,
            size: self.size,
        };
        let content_label = self.label.clone();
        let name = self.label;
        let mut pressable =
            Pressable::<M>::new(move |state| checkbox_content(&content_label, spec, &state))
                .role(Role::CheckBox)
                .name(name)
                .checked(toggle)
                .disabled(spec.disabled)
                .invalid(spec.invalid)
                .focus_radius(CONTROL_RADIUS);
        if let Some(map) = self.on_change {
            pressable = pressable.on_press_with(move || map(next));
        }
        pressable.into()
    }
}
