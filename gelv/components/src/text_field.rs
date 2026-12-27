//! `TextField<M>`：单行文本输入（字段框架 + `TextInput` 原语；绑定 `TextInputState::single_line()`）。

use gelv_ui::box_model::FillWeight;
use gelv_ui::icons::IconGlyph;
use gelv_ui::semantics::Role;
use gelv_ui::{
    CrossAxis, Element, Frame, Icon, IconSize, MainAxis, Pressable, SizeRule, TextInput,
    TextInputState, TextTone, tokens,
};

use crate::field::{
    FieldProps, LabelFocus, field_control_colors, field_control_padding_x, field_icon_tone,
    field_root,
};
use crate::palette::CONTROL_RADIUS;
use crate::{ControlSize, IconName};

/// 空标签的静态诊断（契约错误表原文；空/仅空白标签不可发布）。
pub(crate) const TEXT_FIELD_MISSING_LABEL: &str = "TextField 缺少标签（可访问名称来源）";
/// 绑定多行句柄的静态诊断（契约错误表原文）。
pub(crate) const TEXT_FIELD_WRONG_STATE: &str =
    "TextField 需要 TextInputState::single_line()，收到多行状态";

/// 单行文本输入字段（`M: Clone + 'static`）。
///
/// 固定字段结构（label → gap space.2 → 控件 → gap space.2 → 消息区）由 [`crate::field`] 统一构造；
/// `error` 非空即 invalid 且取代 description（空串/仅空白视为无错误，禁用时抑制错误）。宽默认 Fill。
/// 回调转发给内部 `TextInput`（on_change/on_submit/on_focus/on_blur）；清除动作是字段自己的 `Pressable`
/// （名称「清除输入」），点击用 `replace_text_with_history("")` 清空并发一次 `on_change`（需要设置 on_change；
/// `TextInput` 自身只在输入命令改变文本时发 on_change，程序化清空不重复发；文本运行时接线后需核对次数）。
/// 标签点击聚焦控件与 `show_label(false)` 的可访问名称来源由文本输入/焦点运行时接线实现（标签行 `focus_text_input`、输入显式 `name(label)`）。
#[allow(clippy::struct_excessive_bools)] // 字段契约的布尔属性（checked/indeterminate/disabled/invalid 等）逐个映射。
pub struct TextField<M: Clone + 'static> {
    label: String,
    state: TextInputState,
    description: Option<String>,
    error: Option<String>,
    placeholder: Option<String>,
    required: bool,
    read_only: bool,
    disabled: bool,
    size: ControlSize,
    show_label: bool,
    leading_icon: Option<IconName>,
    trailing_icon: Option<IconName>,
    clearable: bool,
    on_change: Option<M>,
    on_submit: Option<M>,
    on_focus: Option<M>,
    on_blur: Option<M>,
}

impl<M: Clone + 'static> TextField<M> {
    /// 用标签与单行句柄创建字段：`state` 必须是 `TextInputState::single_line()`（多行是静态校验错误）。
    #[must_use]
    pub fn new(label: impl Into<String>, state: TextInputState) -> Self {
        Self {
            label: label.into(),
            state,
            description: None,
            error: None,
            placeholder: None,
            required: false,
            read_only: false,
            disabled: false,
            size: ControlSize::Md,
            show_label: true,
            leading_icon: None,
            trailing_icon: None,
            clearable: false,
            on_change: None,
            on_submit: None,
            on_focus: None,
            on_blur: None,
        }
    }

    /// 可选说明（纯文本；无错误时显示并作为控件描述，错误存在时被取代）。
    #[must_use]
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// 错误文本（`None`/空串/仅空白按无错误；非空即 invalid 并取代说明）。
    #[must_use]
    pub fn error(mut self, error: impl Into<Option<String>>) -> Self {
        self.error = error.into();
        self
    }

    /// 格式提示（不进入名称/描述关系，不充当标签）。
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = Some(text.into());
        self
    }

    /// 必填：标签后显示图形标记，并把 `TextInput::required(true)` 写入语义 `states.required`。
    #[must_use]
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// 只读（可聚焦/选择/复制，不改文本、不发 on_change；仍可显示错误）。
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// 禁用（不可聚焦/编辑/事件；不显示错误、不暴露 invalid；说明仍可读）。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 尺寸档（默认 Md；控件高度 `size.control.*`、图标槽 `size.icon.*`、水平内边距随档位）。
    #[must_use]
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// 是否显示可见标签（默认 true；隐藏时仍保留标签关系，可访问名称来源由输入接线/运行时落实）。
    #[must_use]
    pub fn show_label(mut self, show: bool) -> Self {
        self.show_label = show;
        self
    }

    /// 前置图标（只接 IconName；尺寸由控件尺寸档决定、装饰隐藏、tone 随禁用状态）。
    #[must_use]
    pub fn leading_icon(mut self, icon: IconName) -> Self {
        self.leading_icon = Some(icon);
        self
    }

    /// 后置图标（同上）。
    #[must_use]
    pub fn trailing_icon(mut self, icon: IconName) -> Self {
        self.trailing_icon = Some(icon);
        self
    }

    /// 清除动作（默认 false；有文本且设置了 on_change 时显示「清除输入」按钮，点击清空并发 on_change）。
    #[must_use]
    pub fn clearable(mut self, clearable: bool) -> Self {
        self.clearable = clearable;
        self
    }

    /// 已提交文本变化时发出的消息（无载荷，应用读 `state.text()`；转发给 TextInput）。
    #[must_use]
    pub fn on_change(mut self, message: M) -> Self {
        self.on_change = Some(message);
        self
    }

    /// 单行 Enter 提交时发出的消息（不插入换行；转发给 TextInput）。
    #[must_use]
    pub fn on_submit(mut self, message: M) -> Self {
        self.on_submit = Some(message);
        self
    }

    /// 获得焦点时发出的消息（转发给 TextInput）。
    #[must_use]
    pub fn on_focus(mut self, message: M) -> Self {
        self.on_focus = Some(message);
        self
    }

    /// 失去焦点时发出的消息（转发给 TextInput）。
    #[must_use]
    pub fn on_blur(mut self, message: M) -> Self {
        self.on_blur = Some(message);
        self
    }
}

/// 图标槽（装饰隐藏；尺寸由控件尺寸档决定，tone 随禁用状态）。
fn field_icon<M: Clone + 'static>(icon: IconName, size: ControlSize, disabled: bool) -> Element<M> {
    IconGlyph::new(icon)
        .size(size.icon_size())
        .tone(field_icon_tone(disabled))
        .decorative(true)
        .into()
}

/// 清除按钮（名称「清除输入」）：程序化清空共享句柄并发一次 on_change。
fn clear_action<M: Clone + 'static>(state: &TextInputState, message: M) -> Element<M> {
    let state = state.clone();
    Pressable::<M>::new(|_state| {
        Frame::<M>::row()
            .width(SizeRule::fixed(tokens::HIT_MIN))
            .height(SizeRule::fixed(tokens::HIT_MIN))
            .justify(MainAxis::Center)
            .align(CrossAxis::Center)
            .radius(CONTROL_RADIUS)
            .child(
                IconGlyph::new(Icon::Close)
                    .size(IconSize::Sm)
                    .tone(TextTone::Secondary)
                    .decorative(true),
            )
            .into()
    })
    .role(Role::Button)
    .name("清除输入")
    .focus_radius(CONTROL_RADIUS)
    .semantic_id("clear")
    .on_press_with(move || {
        state.replace_text_with_history("");
        message.clone()
    })
    .into()
}

// 契约（component-api-contract §3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<M: Clone + 'static> Into<Element<M>> for TextField<M> {
    /// 展开为字段根（标签/控件/消息区）；空标签、绑定多行句柄返回只带诊断的元素。
    fn into(self) -> Element<M> {
        if self.label.trim().is_empty() {
            return Element::diagnostic(TEXT_FIELD_MISSING_LABEL);
        }
        if self.state.is_multiline() {
            return Element::diagnostic(TEXT_FIELD_WRONG_STATE);
        }
        let props = FieldProps::new(
            self.label.clone(),
            self.description,
            self.error,
            self.required,
            self.disabled,
            self.show_label,
        );
        let invalid = props.is_invalid();
        let tone = if self.disabled {
            TextTone::Disabled
        } else {
            TextTone::Primary
        };
        let mut input = TextInput::<M>::new(self.state.clone())
            .name(props.label.clone())
            .disabled(self.disabled)
            .read_only(self.read_only)
            .invalid(invalid)
            .required(self.required)
            .tone(tone)
            .semantic_id("input");
        // 可见标签存在时同时建立 labelled_by 关系；show_label(false) 时标签节点省略，名称由显式 name 保留。
        if props.show_label {
            input = input.labelled_by("label");
        }
        if let Some(placeholder) = self.placeholder {
            input = input.placeholder(placeholder);
        }
        if props.effective_description().is_some() {
            input = input.described_by("description");
        }
        if invalid {
            input = input.error_message("error");
        }
        if let Some(message) = self.on_change.clone() {
            input = input.on_change(message);
        }
        if let Some(message) = self.on_submit {
            input = input.on_submit(message);
        }
        if let Some(message) = self.on_focus {
            input = input.on_focus(message);
        }
        if let Some(message) = self.on_blur {
            input = input.on_blur(message);
        }
        let (background, border) = field_control_colors(self.disabled, invalid);
        let mut control = Frame::<M>::row()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fixed(self.size.token()))
            .padding_x(field_control_padding_x(self.size))
            .gap(tokens::SPACE_2)
            .align(CrossAxis::Center)
            .radius(CONTROL_RADIUS)
            .background(background)
            .border(border, tokens::BORDER_1);
        if let Some(icon) = self.leading_icon {
            control = control.child(field_icon(icon, self.size, self.disabled));
        }
        control = control.child(input);
        if self.clearable
            && !self.disabled
            && !self.read_only
            && !self.state.text().is_empty()
            && let Some(message) = self.on_change.clone()
        {
            control = control.child(clear_action(&self.state, message));
        }
        if let Some(icon) = self.trailing_icon {
            control = control.child(field_icon(icon, self.size, self.disabled));
        }
        field_root(
            &props,
            control.into(),
            LabelFocus::TextInput(self.state.clone()),
        )
    }
}
