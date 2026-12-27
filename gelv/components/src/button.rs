//! `Button<M>`：触发一次动作的操作组件（primary/secondary/quiet/danger；Sm/Md/Lg）。

use gelv_ui::semantics::Role;
use gelv_ui::{CrossAxis, Element, InteractionState, MainAxis, Pressable, SizeRule, Text};

use crate::palette::{
    CONTROL_RADIUS, ControlVariant, busy_indicator, control_metrics, control_palette,
    decorative_icon,
};
use crate::{ControlSize, IconName};

/// 空标签的静态诊断（契约错误表原文；空标签不可发布，无文字按钮请用 IconButton）。
pub(crate) const BUTTON_EMPTY_LABEL: &str =
    "Button 标签不能为空（可访问名称来源）；无文字按钮请用 IconButton";

/// 触发一次动作的按钮（`M: Clone + 'static`；标签纯文本也是可访问名称）。
///
/// 变体：`primary`/`secondary`/`quiet`/`danger`；尺寸 `size(ControlSize)` 默认 Md；`disabled`/
/// `loading` 默认 false（loading 保持尺寸与焦点、暴露 busy、阻止激活，显示静态忙态圆点、不旋转
/// 图标）；可选 `leading_icon`/`trailing_icon`（图标尺寸由按钮尺寸档决定、tone 随状态、装饰
/// 隐藏）；`width(SizeRule)` 默认 Hug；`on_press(M)` 每次激活恰好一次（disabled/loading 不发；
/// 按住重复/Enter/Space 语义由运行时键层与 `Pressable` 处理）。空标签是静态校验错误。
pub struct Button<M: Clone + 'static> {
    label: String,
    variant: ControlVariant,
    size: ControlSize,
    disabled: bool,
    loading: bool,
    leading: Option<IconName>,
    trailing: Option<IconName>,
    width: Option<SizeRule>,
    on_press: Option<M>,
}

/// 内容闭包捕获的按钮规格（纯值，不含消息与标签文本）。
#[derive(Clone, Copy, Debug, PartialEq)]
struct ButtonSpec {
    variant: ControlVariant,
    size: ControlSize,
    disabled: bool,
    loading: bool,
    leading: Option<IconName>,
    trailing: Option<IconName>,
    width: Option<SizeRule>,
}

impl<M: Clone + 'static> Button<M> {
    fn with_variant(variant: ControlVariant, label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            variant,
            size: ControlSize::Md,
            disabled: false,
            loading: false,
            leading: None,
            trailing: None,
            width: None,
            on_press: None,
        }
    }

    /// primary 按钮（`color.accent.default/hover/pressed` 表面 + onaccent 文字）。
    #[must_use]
    pub fn primary(label: impl Into<String>) -> Self {
        Self::with_variant(ControlVariant::Primary, label)
    }

    /// secondary 按钮（`color.bg.surface` + `border.default`；hover/pressed 用共享状态层 token）。
    #[must_use]
    pub fn secondary(label: impl Into<String>) -> Self {
        Self::with_variant(ControlVariant::Secondary, label)
    }

    /// quiet 按钮（无默认表面/边框；hover/pressed 用共享状态层 token）。
    #[must_use]
    pub fn quiet(label: impl Into<String>) -> Self {
        Self::with_variant(ControlVariant::Quiet, label)
    }

    /// danger 按钮（`color.danger.default/hover/pressed` 表面 + onaccent 文字）。
    #[must_use]
    pub fn danger(label: impl Into<String>) -> Self {
        Self::with_variant(ControlVariant::Danger, label)
    }

    /// 尺寸档（默认 Md；高度取 `size.control.*`、图标槽取 `size.icon.*`）。
    #[must_use]
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// 禁用（默认 false；禁用时不激活、不发消息、不绘制 hover/pressed）。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 加载中（默认 false；保持尺寸与焦点、暴露 busy、阻止激活，显示静态忙态圆点）。
    #[must_use]
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// 前置图标（只接 `IconName`；尺寸与 tone 由按钮尺寸/状态决定，不接受 Element）。
    #[must_use]
    pub fn leading_icon(mut self, icon: IconName) -> Self {
        self.leading = Some(icon);
        self
    }

    /// 后置图标（同上；loading 时不显示，忙态圆点占据前置槽）。
    #[must_use]
    pub fn trailing_icon(mut self, icon: IconName) -> Self {
        self.trailing = Some(icon);
        self
    }

    /// 宽度规则（默认 Hug；`SizeRule::fill(...)` 可撑满父布局）。
    #[must_use]
    pub fn width(mut self, rule: SizeRule) -> Self {
        self.width = Some(rule);
        self
    }

    /// 激活时发出的消息值（每次激活恰好一次；disabled/loading 不发）。
    #[must_use]
    pub fn on_press(mut self, message: M) -> Self {
        self.on_press = Some(message);
        self
    }
}

/// 按钮内容闭包：按 `InteractionState` 选语义色并排图标与 `Text::label`；loading 用静态圆点替代前置图标。
fn button_content<M: Clone + 'static>(
    label: &str,
    spec: ButtonSpec,
    state: &InteractionState,
) -> Element<M> {
    let metrics = control_metrics(spec.size);
    let disabled = spec.disabled || state.disabled();
    let loading = spec.loading || state.loading();
    let palette = control_palette(
        spec.variant,
        disabled,
        loading,
        state.hovered(),
        state.pressed(),
    );
    let mut frame = gelv_ui::Frame::<M>::row()
        .height(SizeRule::fixed(metrics.height))
        .padding_x(metrics.padding_x)
        .gap(metrics.gap)
        .align(CrossAxis::Center)
        .justify(MainAxis::Start)
        .radius(metrics.radius);
    if let Some(rule) = spec.width {
        frame = frame.width(rule);
    }
    if let Some(background) = palette.background {
        frame = frame.background(background);
    }
    if let Some((color, width)) = palette.border {
        frame = frame.border(color, width);
    }
    if loading {
        frame = frame.child(busy_indicator(metrics.icon, palette.text));
    } else if let Some(icon) = spec.leading {
        frame = frame.child(decorative_icon(icon, metrics.icon, palette.text));
    }
    frame = frame.child(Text::label(label).tone(palette.text));
    if !loading && let Some(icon) = spec.trailing {
        frame = frame.child(decorative_icon(icon, metrics.icon, palette.text));
    }
    frame.into()
}

// 契约（component-api-contract §3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<M: Clone + 'static> Into<Element<M>> for Button<M> {
    /// 展开为 `Pressable`（role Button、名称=标签、disabled/loading、on_press）+ 内容闭包。
    /// 空标签返回只带诊断的元素（validate 返回可读错误）。
    fn into(self) -> Element<M> {
        if self.label.trim().is_empty() {
            return Element::diagnostic(BUTTON_EMPTY_LABEL);
        }
        let name = self.label.clone();
        let spec = ButtonSpec {
            variant: self.variant,
            size: self.size,
            disabled: self.disabled,
            loading: self.loading,
            leading: self.leading,
            trailing: self.trailing,
            width: self.width,
        };
        let label = self.label;
        let mut pressable = Pressable::<M>::new(move |state| button_content(&label, spec, &state))
            .role(Role::Button)
            .name(name)
            .disabled(spec.disabled)
            .loading(spec.loading)
            .focus_radius(CONTROL_RADIUS);
        if let Some(message) = self.on_press {
            pressable = pressable.on_press(message);
        }
        pressable.into()
    }
}
