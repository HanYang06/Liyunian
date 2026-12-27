//! `Switch<M>`：立即生效的布尔开关（role Switch；checked/disabled/invalid；Space/点击切换）。
//! 轨道 + 滑块用 Frame/Box 几何绘制（token 尺寸/语义色），不依赖尚未接线的图标绘制。

use std::rc::Rc;

use gelv_ui::semantics::{Role, ToggleState};
use gelv_ui::{
    Box, CrossAxis, Element, Frame, InteractionState, MainAxis, Pressable, SizeRule, Text,
    TextTone, tokens,
};

use crate::ControlSize;
use crate::palette::CONTROL_RADIUS;

/// 空标签的静态诊断（沿用字段错误表格式；Switch 标签同时是可见文本与可访问名称）。
pub(crate) const SWITCH_MISSING_LABEL: &str = "Switch 缺少标签（可访问名称来源）";

/// 开关（`M: Clone + 'static`）：标签是可见文本也是可访问名称；空/仅空白标签是静态校验错误。
///
/// 父层受控 `checked`（默认 false）；`on_change(map: impl Fn(bool) -> M + 'static)` 发送下一次的
/// checked 值（`!checked`）；Space/点击标签或轨道切换；`disabled` 阻止激活并清除 hover/pressed；
/// `invalid` 只改变轨道边框与语义，不改变尺寸。轨道宽 Sm=`space.7`、Md/Lg=`space.8`，高取
/// `size.icon.*`；滑块随选中在轨道内左右放置，命中带高度不小于 `size.control.*`。
pub struct Switch<M: Clone + 'static> {
    label: String,
    checked: bool,
    disabled: bool,
    invalid: bool,
    size: ControlSize,
    on_change: Option<Rc<dyn Fn(bool) -> M>>,
}

/// 内容闭包捕获的开关规格。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SwitchSpec {
    disabled: bool,
    invalid: bool,
    size: ControlSize,
}

impl<M: Clone + 'static> Switch<M> {
    /// 用标签创建开关：默认关闭、启用、有效、Md。
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            checked: false,
            disabled: false,
            invalid: false,
            size: ControlSize::Md,
            on_change: None,
        }
    }

    /// 是否开启（业务状态，父层持有；默认 false）。
    #[must_use]
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// 禁用（默认 false；不聚焦、不切换、不发消息、不显示 hover/pressed）。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 校验失败（语义 invalid；轨道边框 danger；不改变轨道/滑块尺寸）。
    #[must_use]
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// 尺寸档（默认 Md；轨道高/图标槽取 `size.icon.*`，命中带高度不小于 `size.control.*`）。
    #[must_use]
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// 下一次 checked 值的消息映射（`Fn(bool) -> M + 'static`；Space/点击标签或轨道切换）。
    #[must_use]
    pub fn on_change(mut self, map: impl Fn(bool) -> M + 'static) -> Self {
        self.on_change = Some(Rc::new(map));
        self
    }
}

/// 轨道宽（Sm=`space.7`=32dp；Md/Lg=`space.8`=48dp）与滑块边长（Sm=`space.4`=12dp；Md/Lg=`space.5`=16dp）。
fn switch_metrics(
    size: ControlSize,
) -> (
    gelv_token::Token<gelv_token::Length>,
    gelv_token::Token<gelv_token::Length>,
) {
    match size {
        ControlSize::Sm => (tokens::SPACE_7, tokens::SPACE_4),
        ControlSize::Md | ControlSize::Lg => (tokens::SPACE_8, tokens::SPACE_5),
    }
}

/// 开关内容：轨道（accent/disabled 语义色）+ 滑块（左/右随选中）+ 标签 Text。
fn switch_content<M: Clone + 'static>(
    label: &str,
    spec: SwitchSpec,
    state: &InteractionState,
) -> Element<M> {
    let disabled = spec.disabled || state.disabled();
    let checked = state.checked() == ToggleState::On;
    let (track_width, thumb_side) = switch_metrics(spec.size);
    let track_height = spec.size.icon_size().token();
    let track_fill = if disabled {
        tokens::BG_DISABLED
    } else if checked {
        if state.pressed() {
            tokens::ACCENT_PRESSED
        } else if state.hovered() {
            tokens::ACCENT_HOVER
        } else {
            tokens::ACCENT_DEFAULT
        }
    } else if state.pressed() {
        tokens::STATE_PRESSED
    } else if state.hovered() {
        tokens::STATE_HOVER
    } else {
        tokens::BG_SUBTLE
    };
    let track_border = if disabled {
        tokens::BORDER_SUBTLE
    } else if spec.invalid {
        tokens::DANGER_DEFAULT
    } else if checked {
        tokens::ACCENT_DEFAULT
    } else {
        tokens::BORDER_DEFAULT
    };
    let thumb_fill = if disabled {
        tokens::BORDER_SUBTLE
    } else if checked {
        tokens::TEXT_ONACCENT
    } else {
        tokens::BG_SURFACE
    };
    let thumb_border = if disabled {
        tokens::BORDER_SUBTLE
    } else if checked {
        tokens::ACCENT_DEFAULT
    } else {
        tokens::BORDER_DEFAULT
    };
    let track = Frame::<M>::row()
        .width(SizeRule::fixed(track_width))
        .height(SizeRule::fixed(track_height))
        .padding_x(tokens::SPACE_1)
        .radius(tokens::RADIUS_FULL)
        .background(track_fill)
        .border(track_border, tokens::BORDER_1)
        .align(CrossAxis::Center)
        .justify(if checked {
            MainAxis::End
        } else {
            MainAxis::Start
        })
        .child(
            Box::new()
                .width(SizeRule::fixed(thumb_side))
                .height(SizeRule::fixed(thumb_side))
                .radius(tokens::RADIUS_FULL)
                .background(thumb_fill)
                .border(thumb_border, tokens::BORDER_1),
        );
    let label_tone = if disabled {
        TextTone::Disabled
    } else {
        TextTone::Primary
    };
    Frame::<M>::row()
        .min_height(spec.size.token())
        .gap(tokens::SPACE_3)
        .align(CrossAxis::Center)
        .child(track)
        .child(Text::body(label.to_owned()).tone(label_tone))
        .into()
}

// 契约（component-api-contract §3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<M: Clone + 'static> Into<Element<M>> for Switch<M> {
    /// 展开为 `Pressable`（role Switch、名称=标签、checked、disabled/invalid）+ 内容闭包；
    /// 空标签返回只带诊断的元素。
    fn into(self) -> Element<M> {
        if self.label.trim().is_empty() {
            return Element::diagnostic(SWITCH_MISSING_LABEL);
        }
        let next = !self.checked;
        let spec = SwitchSpec {
            disabled: self.disabled,
            invalid: self.invalid,
            size: self.size,
        };
        let content_label = self.label.clone();
        let name = self.label;
        let mut pressable =
            Pressable::<M>::new(move |state| switch_content(&content_label, spec, &state))
                .role(Role::Switch)
                .name(name)
                .checked(if self.checked {
                    ToggleState::On
                } else {
                    ToggleState::Off
                })
                .disabled(spec.disabled)
                .invalid(spec.invalid)
                .focus_radius(CONTROL_RADIUS);
        if let Some(map) = self.on_change {
            pressable = pressable.on_press_with(move || map(next));
        }
        pressable.into()
    }
}
