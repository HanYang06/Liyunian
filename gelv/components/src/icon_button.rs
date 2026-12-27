//! `IconButton<M>`：无文本的图标动作按钮（名称必填；命中区为对应控件边长的正方形且 ≥ hit.min）。

use gelv_ui::semantics::Role;
use gelv_ui::{
    AccessibleName, CrossAxis, Element, Frame, InteractionState, MainAxis, Pressable, SizeRule,
};

use crate::palette::{
    CONTROL_RADIUS, ControlVariant, busy_indicator, control_metrics, control_palette,
    decorative_icon,
};
use crate::{ControlSize, IconName};

/// 无文本的图标动作按钮（`M: Clone + 'static`；名称必填且非空）。
///
/// 构造：`new(icon, name)` 等价 `quiet`；`primary`/`secondary`/`quiet`/`danger` 与 Button 同色组。
/// 默认命中区为 `size.control.*` 正方形且不小于 `size.hit.min`（min 宽高亦声明为 hit.min）；图标
/// 尺寸由控件尺寸档决定、tone 随状态、装饰隐藏；`tooltip` 只记录补充提示（Tooltip 原语在批 4/
/// 浮层接线，届时读取 [`IconButton::tooltip_text`] 的 crate 接口），不是可访问名称的替代。
/// 键盘/状态/阻止重复激活与 Button 相同（由 `Pressable` 与运行时键层处理）。
pub struct IconButton<M: Clone + 'static> {
    icon: IconName,
    name: AccessibleName,
    variant: ControlVariant,
    size: ControlSize,
    disabled: bool,
    loading: bool,
    tooltip: Option<String>,
    width: Option<SizeRule>,
    on_press: Option<M>,
}

/// 内容闭包捕获的图标按钮规格。
#[derive(Clone, Copy, Debug, PartialEq)]
struct IconButtonSpec {
    icon: IconName,
    variant: ControlVariant,
    size: ControlSize,
    disabled: bool,
    loading: bool,
    width: Option<SizeRule>,
}

impl<M: Clone + 'static> IconButton<M> {
    fn with_variant(
        variant: ControlVariant,
        icon: IconName,
        name: impl Into<AccessibleName>,
    ) -> Self {
        Self {
            icon,
            name: name.into(),
            variant,
            size: ControlSize::Md,
            disabled: false,
            loading: false,
            tooltip: None,
            width: None,
            on_press: None,
        }
    }

    /// 图标动作按钮（等价 `quiet`，图标动作按钮的默认外观）；名称必填且非空。
    #[must_use]
    pub fn new(icon: IconName, name: impl Into<AccessibleName>) -> Self {
        Self::with_variant(ControlVariant::Quiet, icon, name)
    }

    /// primary 图标按钮（accent 表面 + onaccent 图标）。
    #[must_use]
    pub fn primary(icon: IconName, name: impl Into<AccessibleName>) -> Self {
        Self::with_variant(ControlVariant::Primary, icon, name)
    }

    /// secondary 图标按钮（surface + border.default）。
    #[must_use]
    pub fn secondary(icon: IconName, name: impl Into<AccessibleName>) -> Self {
        Self::with_variant(ControlVariant::Secondary, icon, name)
    }

    /// quiet 图标按钮（无默认表面/边框）。
    #[must_use]
    pub fn quiet(icon: IconName, name: impl Into<AccessibleName>) -> Self {
        Self::with_variant(ControlVariant::Quiet, icon, name)
    }

    /// danger 图标按钮（danger 表面 + onaccent 图标）。
    #[must_use]
    pub fn danger(icon: IconName, name: impl Into<AccessibleName>) -> Self {
        Self::with_variant(ControlVariant::Danger, icon, name)
    }

    /// 尺寸档（默认 Md；命中区边长取 `size.control.*`，图标取 `size.icon.*`）。
    #[must_use]
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// 禁用（默认 false）。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 加载中（默认 false；保持命中区尺寸与焦点、暴露 busy、阻止激活，显示静态忙态圆点）。
    #[must_use]
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// 补充工具提示文本（只记录；Tooltip 原语在批 4/浮层接线，不作为可访问名称的替代）。
    #[must_use]
    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// 宽度规则（默认 Hug；Hug 时命中区为 `size.control.*` 正方形，Fill/Fixed 可更宽）。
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

    /// crate 内：已记录的工具提示文本（Tooltip 接线任务读取；当前只存不发）。
    #[must_use]
    #[allow(dead_code)] // Tooltip 接线任务读取；当前只存不发。
    pub(crate) fn tooltip_text(&self) -> Option<&str> {
        self.tooltip.as_deref()
    }
}

/// 图标按钮内容闭包：居中的装饰图标（或 loading 静态圆点）+ 语义色表面。
fn icon_button_content<M: Clone + 'static>(
    spec: IconButtonSpec,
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
    let side = SizeRule::fixed(metrics.height);
    let width = match spec.width {
        None | Some(SizeRule::Hug) => side,
        Some(rule) => rule,
    };
    let mut frame = Frame::<M>::row()
        .width(width)
        .height(side)
        .min_width(metrics.hit_min)
        .min_height(metrics.hit_min)
        .justify(MainAxis::Center)
        .align(CrossAxis::Center)
        .radius(metrics.radius);
    if let Some(background) = palette.background {
        frame = frame.background(background);
    }
    if let Some((color, border_width)) = palette.border {
        frame = frame.border(color, border_width);
    }
    let child = if loading {
        busy_indicator(metrics.icon, palette.text)
    } else {
        decorative_icon(spec.icon, metrics.icon, palette.text).into()
    };
    frame = frame.child(child);
    frame.into()
}

// 契约（component-api-contract §3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<M: Clone + 'static> Into<Element<M>> for IconButton<M> {
    /// 展开为 `Pressable`（role Button、名称=必填可访问名称、disabled/loading、on_press）+ 内容闭包。
    fn into(self) -> Element<M> {
        let spec = IconButtonSpec {
            icon: self.icon,
            variant: self.variant,
            size: self.size,
            disabled: self.disabled,
            loading: self.loading,
            width: self.width,
        };
        let name = self.name.as_str().to_owned();
        let mut pressable = Pressable::<M>::new(move |state| icon_button_content(spec, &state))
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
