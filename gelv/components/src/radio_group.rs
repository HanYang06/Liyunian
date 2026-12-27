//! `RadioGroup<V, M>` / `RadioOption<V>` / `RadioGroupDirection`：互斥单选组。
//! 组标签/消息沿用字段框架；选项集合在 `FocusScope`（Role::RadioGroup，roving FollowFocus）内；
//! 每个选项是 `Pressable`（Role::RadioButton，checked/selected 按受控 value）；指示器由 Box/Frame 绘制。

use std::rc::Rc;

use gelv_ui::box_model::FillWeight;
use gelv_ui::semantics::{Collection, Role, ToggleState};
use gelv_ui::{
    Box, CrossAxis, Element, FocusScope, Frame, HStack, InteractionState, MainAxis, Pressable,
    RovingActivation, RovingAxis, RovingFocus, SizeRule, Text, TextTone, VStack, tokens,
};

use crate::ControlSize;
use crate::field::{FieldProps, LabelFocus, field_root};
use crate::palette::CONTROL_RADIUS;

/// 空组标签的静态诊断。
pub(crate) const RADIO_GROUP_MISSING_LABEL: &str = "RadioGroup 缺少标签（可访问名称来源）";
/// 没有选项的静态诊断。
pub(crate) const RADIO_GROUP_NO_OPTIONS: &str = "RadioGroup 缺少选项";
/// 选项标签为空的静态诊断。
pub(crate) const RADIO_OPTION_MISSING_LABEL: &str = "RadioGroup 选项标签不能为空（可访问名称来源）";

/// 单选组方向（闭集；纵向默认，纵向选项行撑满字段宽度，横向按内容 Hug 且不自动折行）。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RadioGroupDirection {
    /// 纵向逐行排列（项间距 `space.3`；行宽 Fill）。
    #[default]
    Vertical,
    /// 横向排列（项间距 `space.5`；Hug；不自动折行）。
    Horizontal,
}

/// 单个单选项：稳定值、可见标签（也是该项可访问名称）与可选禁用。
#[derive(Clone)]
pub struct RadioOption<V> {
    value: V,
    label: String,
    disabled: bool,
}

impl<V: Clone + PartialEq + 'static> RadioOption<V> {
    /// 用稳定值（Clone + PartialEq）与可见标签创建选项；空/仅空白标签由组静态校验拒绝。
    #[must_use]
    pub fn new(value: V, label: impl Into<String>) -> Self {
        Self {
            value,
            label: label.into(),
            disabled: false,
        }
    }

    /// 禁用该项（不聚焦、不命中、不产生选择事件；不影响其它项）。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// 互斥单选组（`V: Clone + PartialEq + 'static`，`M: Clone + 'static`）。
///
/// 公开构造入口是组；选项只作为 [`RadioOption`] 存在。`value` 是父层受控值（`None` 为无选中；
/// 当前值不在选项中显示无选中）；`on_change(map: impl Fn(V) -> M + 'static)` 只在用户选到与当前值
/// 不同的选项时发一次（选中已选项/再按 Space 不取消、不发消息）。组内 roving 焦点是内部短暂状态，
/// 不发表单事件、不发 on_focus/on_blur。方向键（Up/Left/Down/Right）在两种方向下都可用并首尾环绕、
/// 跳过禁用项，移动焦点与选中同时发生（FollowFocus → 激活入口 → on_change）；Space 激活焦点项。
/// 组不执行校验：`error` 非空即 invalid 且在字段消息区显示（错误取代 description）；禁用组不显示错误。
/// required/invalid/disabled 由 `FocusScope` 的 `required`/`invalid`/`disabled` 写入组语义节点。
pub struct RadioGroup<V, M: Clone + 'static>
where
    V: Clone + PartialEq + 'static,
{
    label: String,
    value: Option<V>,
    options: Vec<RadioOption<V>>,
    description: Option<String>,
    error: Option<String>,
    required: bool,
    disabled: bool,
    direction: RadioGroupDirection,
    size: ControlSize,
    on_change: Option<Rc<dyn Fn(V) -> M>>,
}

impl<V: Clone + PartialEq + 'static, M: Clone + 'static> RadioGroup<V, M> {
    /// 用组标签、受控值与选项创建单选组：默认 Vertical、Md、非必填、启用。
    #[must_use]
    pub fn new(
        label: impl Into<String>,
        value: Option<V>,
        options: impl IntoIterator<Item = RadioOption<V>>,
    ) -> Self {
        Self {
            label: label.into(),
            value,
            options: options.into_iter().collect(),
            description: None,
            error: None,
            required: false,
            disabled: false,
            direction: RadioGroupDirection::Vertical,
            size: ControlSize::Md,
            on_change: None,
        }
    }

    /// 可选组说明（纯文本；无错误时显示并作为组描述，错误存在时被取代）。
    #[must_use]
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// 组级错误文本（`None`/空串/仅空白按无错误；非空即 invalid 并取代说明）。
    #[must_use]
    pub fn error(mut self, error: impl Into<Option<String>>) -> Self {
        self.error = error.into();
        self
    }

    /// 必填：组标签后显示图形标记，并把 `required` 写入组语义节点。
    #[must_use]
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// 整组禁用（所有选项不可聚焦/不可选/不产生事件；字段不显示错误）。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 布局方向（默认 Vertical；Horizontal 不自动折行）。
    #[must_use]
    pub fn direction(mut self, direction: RadioGroupDirection) -> Self {
        self.direction = direction;
        self
    }

    /// 尺寸档（默认 Md；只影响指示器边长 `size.icon.*` 与命中带 `size.control.*`，标签字号不变）。
    #[must_use]
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// 选择不同值时的消息映射（`Fn(V) -> M + 'static`；选中已选项/再按 Space 不发）。
    #[must_use]
    pub fn on_change(mut self, map: impl Fn(V) -> M + 'static) -> Self {
        self.on_change = Some(Rc::new(map));
        self
    }
}

/// 选项内容闭包捕获的规格。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RadioOptionSpec {
    size: ControlSize,
    direction: RadioGroupDirection,
    disabled: bool,
}

/// 单选项内容：指示器（外圈 + 选中内点）+ 标签 Text；按 InteractionState 选语义色。
fn radio_option_content<M: Clone + 'static>(
    label: &str,
    spec: RadioOptionSpec,
    state: &InteractionState,
) -> Element<M> {
    let disabled = spec.disabled || state.disabled();
    let selected = state.checked() == ToggleState::On;
    let side = spec.size.icon_size().token();
    let fill = if disabled {
        tokens::BG_DISABLED
    } else if selected {
        tokens::BG_SURFACE
    } else if state.pressed() {
        tokens::STATE_PRESSED
    } else if state.hovered() {
        tokens::STATE_HOVER
    } else {
        tokens::BG_SURFACE
    };
    let ring = if disabled {
        tokens::BORDER_SUBTLE
    } else if selected {
        if state.pressed() {
            tokens::ACCENT_PRESSED
        } else if state.hovered() {
            tokens::ACCENT_HOVER
        } else {
            tokens::ACCENT_DEFAULT
        }
    } else {
        tokens::BORDER_DEFAULT
    };
    let ring_width = if selected {
        tokens::BORDER_2
    } else {
        tokens::BORDER_1
    };
    let mut indicator = Frame::<M>::row()
        .width(SizeRule::fixed(side))
        .height(SizeRule::fixed(side))
        .justify(MainAxis::Center)
        .align(CrossAxis::Center)
        .radius(tokens::RADIUS_FULL)
        .background(fill)
        .border(ring, ring_width);
    if selected {
        let dot = if disabled {
            tokens::BORDER_SUBTLE
        } else if state.pressed() {
            tokens::ACCENT_PRESSED
        } else if state.hovered() {
            tokens::ACCENT_HOVER
        } else {
            tokens::ACCENT_DEFAULT
        };
        indicator = indicator.child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_3))
                .height(SizeRule::fixed(tokens::SPACE_3))
                .radius(tokens::RADIUS_FULL)
                .background(dot),
        );
    }
    let label_tone = if disabled {
        TextTone::Disabled
    } else {
        TextTone::Primary
    };
    let mut row = Frame::<M>::row()
        .min_height(spec.size.token())
        .gap(tokens::SPACE_3)
        .align(CrossAxis::Center);
    if spec.direction == RadioGroupDirection::Vertical {
        row = row.width(SizeRule::fill(FillWeight::ONE));
    }
    row.child(indicator)
        .child(Text::body(label.to_owned()).tone(label_tone))
        .into()
}

// 契约（component-api-contract §3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<V: Clone + PartialEq + 'static, M: Clone + 'static> Into<Element<M>> for RadioGroup<V, M> {
    /// 展开为字段根（标签/消息）+ FocusScope（Role::RadioGroup、roving FollowFocus）内的选项 Pressable；
    /// 空标签、缺选项、空选项标签或重复值返回只带可读诊断的元素。
    #[allow(clippy::too_many_lines)] // 标签/选项/重复值校验 + 选项构造 + FocusScope roving + 字段根在一处展开，便于对照契约。
    fn into(self) -> Element<M> {
        if self.label.trim().is_empty() {
            return Element::diagnostic(RADIO_GROUP_MISSING_LABEL);
        }
        if self.options.is_empty() {
            return Element::diagnostic(RADIO_GROUP_NO_OPTIONS);
        }
        if self
            .options
            .iter()
            .any(|option| option.label.trim().is_empty())
        {
            return Element::diagnostic(RADIO_OPTION_MISSING_LABEL);
        }
        for (i, left) in self.options.iter().enumerate() {
            for (j, right) in self.options.iter().enumerate().skip(i + 1) {
                if left.value == right.value {
                    return Element::diagnostic(format!(
                        "RadioGroup 选项值重复：第 {} 项与第 {} 项",
                        i + 1,
                        j + 1
                    ));
                }
            }
        }
        let props = FieldProps::new(
            self.label.clone(),
            self.description,
            self.error,
            self.required,
            self.disabled,
            true,
        );
        let invalid = props.is_invalid();
        let description = props.effective_description().map(str::to_owned);
        let active_error = props.effective_error().is_some();
        let on_change = self.on_change;
        let total = self.options.len();
        let mut items: Vec<Element<M>> = Vec::with_capacity(total);
        for (index, option) in self.options.into_iter().enumerate() {
            let selected = self
                .value
                .as_ref()
                .is_some_and(|value| value == &option.value);
            let item_disabled = self.disabled || option.disabled;
            let spec = RadioOptionSpec {
                size: self.size,
                direction: self.direction,
                disabled: item_disabled,
            };
            let content_label = option.label.clone();
            let mut pressable = Pressable::<M>::new(move |state| {
                radio_option_content(&content_label, spec, &state)
            })
            .role(Role::RadioButton)
            .name(option.label)
            .checked(if selected {
                ToggleState::On
            } else {
                ToggleState::Off
            })
            .selected(selected)
            .disabled(item_disabled)
            .focusable(!item_disabled)
            .collection(Collection::item(total, index))
            .focus_radius(CONTROL_RADIUS);
            if !selected
                && !item_disabled
                && let Some(map) = &on_change
            {
                let map = Rc::clone(map);
                let value = option.value;
                pressable = pressable.on_press_with(move || map(value.clone()));
            }
            items.push(pressable.into());
        }
        let layout: Element<M> = match self.direction {
            RadioGroupDirection::Vertical => {
                let mut stack = VStack::<M>::new()
                    .gap(tokens::SPACE_3)
                    .width(SizeRule::fill(FillWeight::ONE));
                for item in items {
                    stack = stack.child(item);
                }
                stack.into()
            }
            RadioGroupDirection::Horizontal => {
                let mut stack = HStack::<M>::new().gap(tokens::SPACE_5);
                for item in items {
                    stack = stack.child(item);
                }
                stack.into()
            }
        };
        // 组键盘：两种方向都用 RovingAxis::Both（Up/Left 上一个、Down/Right 下一个）；FollowFocus 移动即
        // 激活选择；环绕开启；RadioGroup v0 不绑定 Home/End、不启用 typeahead。
        let roving = RovingFocus::new(RovingAxis::Both, RovingActivation::FollowFocus)
            .wrap(true)
            .home_end(false)
            .typeahead(false);
        // 组级语义状态：required/disabled 来自字段属性；invalid 与 error_message 成对成立（禁用时
        // effective_error 被抑制，invalid 也随之为 false，故不会出现「有错误关联但非 invalid」）。
        let mut group = FocusScope::new(layout)
            .role(Role::RadioGroup)
            .name(self.label)
            .roving(roving)
            .trap(false)
            .required(props.required)
            .invalid(invalid)
            .disabled(props.disabled)
            .collection(Collection::container(total))
            .semantic_id("group");
        if let Some(description) = description {
            group = group.description(description).described_by("description");
        }
        if active_error {
            group = group.error_message("error");
        }
        let _ = invalid;
        field_root(&props, group.into(), LabelFocus::None)
    }
}
