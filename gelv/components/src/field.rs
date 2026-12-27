//! 字段框架（crate 内共享）：TextField/TextArea/RadioGroup 共用的纵向结构、标签/消息区、必填标记与错误关系。
//!
//! 固定结构：label → gap space.2 → control → gap space.2 → message region。错误非空即 invalid 且取代说明；
//! 禁用时抑制错误（说明仍可读）；消息区始终存在并预留一行 `type.caption` 行高（空时用空格 Text 测量行高）。
//! 标签是可见文本兼输入控件的可访问名称来源（`semantic_id("label")`）；`show_label(false)` 省略可见标签行，
//! 控件用显式 `name(label)` 保留可访问名称，不建立 `labelled_by`（避免悬空关系）；标签行可由控件传入
//! `TextInputState` 包装成无角色 Pressable（`focus_text_input`）：点击只把焦点交给绑定的文本输入，不进入
//! Tab 顺序、不产生语义节点与消息；Select 的标签行用 `focus_next(true)` 把焦点移到触发控件。

use gelv_token::{Color, Length, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::icons::IconGlyph;
use gelv_ui::semantics::Live;
use gelv_ui::{
    Box, CrossAxis, Element, HStack, Icon, IconSize, Pressable, SizeRule, Text, TextInputState,
    TextTone, TextWrap, VStack, tokens,
};

use crate::ControlSize;

/// 字段标签点击的焦点去向：不委托、交给绑定文本输入，或交给同一容器内之后的下一个启用可聚焦控件
/// （Select 触发控件）。标签包装成无角色 `Pressable`（`focusable(false)`：不进 Tab 顺序与语义节点）。
pub(crate) enum LabelFocus {
    /// 标签不委托焦点（RadioGroup 等）。
    None,
    /// 点击标签把焦点交给绑定的文本输入句柄（TextField/TextArea）。
    TextInput(TextInputState),
    /// 点击标签把焦点移到同一容器内之后的下一个启用可聚焦目标（Select 触发控件；不打开列表）。
    NextControl,
}

/// 字段纵向各段间距（label→control、control→message 均为 `space.2`）。
pub(crate) const FIELD_GAP: Token<Length> = tokens::SPACE_2;
/// 消息区错误图标与错误文本的间距（`space.1`）。
pub(crate) const FIELD_MESSAGE_GAP: Token<Length> = tokens::SPACE_1;
/// 字段控件水平内边距：sm=`space.2`、md=`space.3`、lg=`space.4`（只随尺寸档变化）。
#[must_use]
pub(crate) fn field_control_padding_x(size: ControlSize) -> Token<Length> {
    match size {
        ControlSize::Sm => tokens::SPACE_2,
        ControlSize::Md => tokens::SPACE_3,
        ControlSize::Lg => tokens::SPACE_4,
    }
}

/// 字段外围属性（label/description/error/required/disabled/show_label）的共享视图。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FieldProps {
    pub(crate) label: String,
    pub(crate) description: Option<String>,
    pub(crate) error: Option<String>,
    pub(crate) required: bool,
    pub(crate) disabled: bool,
    pub(crate) show_label: bool,
}

impl FieldProps {
    /// 由组件属性构造；`error` 的空串/仅空白按无错误处理。
    #[must_use]
    pub(crate) fn new(
        label: String,
        description: Option<String>,
        error: Option<String>,
        required: bool,
        disabled: bool,
        show_label: bool,
    ) -> Self {
        Self {
            label,
            description,
            error: normalize_error(error),
            required,
            disabled,
            show_label,
        }
    }

    /// 当前有效错误：禁用字段不显示错误、不暴露 invalid（错误被抑制，说明回到消息区）。
    #[must_use]
    pub(crate) fn effective_error(&self) -> Option<&str> {
        if self.disabled {
            None
        } else {
            self.error.as_deref()
        }
    }

    /// 当前有效说明：错误存在时被错误取代（不同时显示、不同时作为描述）。
    #[must_use]
    pub(crate) fn effective_description(&self) -> Option<&str> {
        if self.effective_error().is_some() {
            None
        } else {
            self.description.as_deref()
        }
    }

    /// 当前是否呈现 invalid（错误非空且未禁用）。
    #[must_use]
    pub(crate) fn is_invalid(&self) -> bool {
        self.effective_error().is_some()
    }
}

/// `error` 规范化：`None`、空串或仅空白视为无错误（空/空白不产生 invalid 或错误行）。
#[must_use]
pub(crate) fn normalize_error(error: Option<String>) -> Option<String> {
    error.filter(|text| !text.trim().is_empty())
}

/// 可见标签行：`Text::label`（`semantic_id("label")`）+ 可选必填图形标记（4dp 圆点，Box 无文字、不进入名称）。
///
/// 必填标记当前用 Box 圆点而不是 `*` 文本：`Text` 原语没有装饰性隐藏，星号会进入语义文本；标记不进入
/// 可访问名称/文本节点。必填语义状态（required）由输入控件经 `TextInput::required(true)` 写入语义节点。
#[must_use]
pub(crate) fn label_row<M: Clone + 'static>(
    label: &str,
    required: bool,
    disabled: bool,
    focus: LabelFocus,
) -> Element<M> {
    let label = label.to_owned();
    match focus {
        // 标签点击只聚焦控件：无角色的 Pressable（不进入 Tab 顺序、不产生语义节点与消息），
        // 按下释放激活时按文本输入句柄把焦点交给控件；hover/按下不改变标签外观。
        LabelFocus::TextInput(state) => {
            Pressable::<M>::new(move |_state| label_row_inner(label.clone(), required, disabled))
                .focusable(false)
                .focus_text_input(state)
                .into()
        }
        LabelFocus::NextControl => {
            Pressable::<M>::new(move |_state| label_row_inner(label.clone(), required, disabled))
                .focusable(false)
                .focus_next(true)
                .into()
        }
        LabelFocus::None => label_row_inner(label, required, disabled),
    }
}

/// 标签行内容：`Text::label`（`semantic_id("label")`）+ 可选必填圆点（不进入名称/文本节点）。
fn label_row_inner<M: Clone + 'static>(
    label: String,
    required: bool,
    disabled: bool,
) -> Element<M> {
    let tone = if disabled {
        TextTone::Disabled
    } else {
        TextTone::Primary
    };
    let mut row = HStack::<M>::new()
        .gap(tokens::SPACE_1)
        .align(CrossAxis::Center)
        .child(Element::from(Text::label(label).tone(tone)).semantic_id("label"));
    if required {
        row = row.child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_2))
                .height(SizeRule::fixed(tokens::SPACE_2))
                .radius(tokens::RADIUS_FULL)
                .background(if disabled {
                    tokens::BORDER_SUBTLE
                } else {
                    tokens::DANGER_DEFAULT
                }),
        );
    }
    row.into()
}

/// 消息区：错误（错误图标 + `Text::caption` danger + polite live，`semantic_id("error")`）取代说明；
/// 无错误时显示说明（`semantic_id("description")`）；两者皆无时用空格 caption 预留一行行高（不截断/不漂浮）。
#[must_use]
pub(crate) fn message_region<M: Clone + 'static>(props: &FieldProps) -> Element<M> {
    if let Some(error) = props.effective_error() {
        error_message_row(error)
    } else if let Some(description) = props.effective_description() {
        Element::from(
            Text::caption(description.to_owned())
                .tone(TextTone::Secondary)
                .wrap(TextWrap::Word),
        )
        .semantic_id("description")
    } else {
        // 空文本排版高度为 0；一个空格 Text 提供当前主题 `type.caption` 的一行 strut 高度，保持布局稳定。
        Text::caption(" ").tone(TextTone::Muted).into()
    }
}

/// 字段根：`VStack`（宽 Fill、gap space.2）[label?, control, message]，根开启语义作用域（相对 id：
/// label/input/description/error）。`show_label(false)` 时省略 label 行，但控件的关系仍指向 `label`。
#[must_use]
pub(crate) fn field_root<M: Clone + 'static>(
    props: &FieldProps,
    control: Element<M>,
    label_focus: LabelFocus,
) -> Element<M> {
    let mut stack = VStack::<M>::new()
        .gap(FIELD_GAP)
        .width(SizeRule::fill(FillWeight::ONE));
    if props.show_label {
        stack = stack.child(label_row(
            props.label.as_str(),
            props.required,
            props.disabled,
            label_focus,
        ));
    }
    stack = stack.child(control).child(message_region(props));
    Element::from(stack).semantic_scope()
}

/// 字段控件外框颜色（背景、边框）：禁用→bg.disabled/border.subtle；invalid→bg.surface/danger.default；
/// 常规→bg.surface/border.default。invalid 不加粗边框、不增加内边距（错误表达在消息区）。
#[must_use]
pub(crate) fn field_control_colors(disabled: bool, invalid: bool) -> (Token<Color>, Token<Color>) {
    if disabled {
        (tokens::BG_DISABLED, tokens::BORDER_SUBTLE)
    } else if invalid {
        (tokens::BG_SURFACE, tokens::DANGER_DEFAULT)
    } else {
        (tokens::BG_SURFACE, tokens::BORDER_DEFAULT)
    }
}

/// 字段内图标槽的语义色：禁用→text.disabled；invalid 时仍用 secondary（错误图标在消息区）；常规→secondary。
#[must_use]
pub(crate) fn field_icon_tone(disabled: bool) -> TextTone {
    if disabled {
        TextTone::Disabled
    } else {
        TextTone::Secondary
    }
}

/// 字段错误图标 + 文本的共享构造（只供消息区使用；保持装饰图标隐藏与 live 关联）。
#[must_use]
pub(crate) fn error_message_row<M: Clone + 'static>(error: &str) -> Element<M> {
    HStack::<M>::new()
        .gap(FIELD_MESSAGE_GAP)
        .align(CrossAxis::Center)
        .child(
            IconGlyph::new(Icon::Error)
                .size(IconSize::Sm)
                .tone(TextTone::Danger)
                .decorative(true),
        )
        .child(
            Element::from(
                Text::caption(error.to_owned())
                    .tone(TextTone::Danger)
                    .wrap(TextWrap::Word),
            )
            .semantic_id("error")
            .semantic_live(Live::Polite),
        )
        .into()
}
