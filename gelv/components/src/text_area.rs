//! `TextArea<M>`：多行文本输入（字段框架 + `TextInput` 原语；绑定 `TextInputState::multiline()`）。

use gelv_ui::box_model::FillWeight;
use gelv_ui::{CrossAxis, Element, Frame, SizeRule, TextInput, TextInputState, TextTone, tokens};

use crate::ControlSize;
use crate::field::{
    FieldProps, LabelFocus, field_control_colors, field_control_padding_x, field_root,
};
use crate::palette::CONTROL_RADIUS;

/// 空标签的静态诊断（沿用字段错误表格式；契约示例为 TextField）。
pub(crate) const TEXT_AREA_MISSING_LABEL: &str = "TextArea 缺少标签（可访问名称来源）";
/// 绑定单行句柄的静态诊断（TextArea 需要多行状态）。
pub(crate) const TEXT_AREA_WRONG_STATE: &str =
    "TextArea 需要 TextInputState::multiline()，收到单行状态";

/// 文本域高度策略（闭集；行数为内容数值，不是样式长度）。
///
/// `rows(n)` 固定可见行数（0 归一为 1）；`auto_grow(min_rows, max_rows)` 自动增高到最大行数，min≥1、max≥min（夹取）。
/// 可见行高取 `type.body` 行高、控件上下内边距取 `space.2`；固定行数高度 = 行数 × 行高 + 上下内边距。
/// 组件不读主题：`Into` 把行数范围交给 `TextInput::min_rows/max_rows`，运行时按真实主题 `type.<role>` 行高
/// 换算输入叶的最小/最大高度（固定行数=恰为 n 行；自动增高=内容行数夹在 [min,max]；超出最大行数部分由输入内部
/// 纵向 `ScrollState` 承载滚动：滚轮/光标跟随/外层滚动链，外框高度保持上限行数）。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextAreaHeight {
    /// 固定可见行数（至少 1 行）。
    FixedRows(u8),
    /// 自动增高：最小/最大可见行数（最小 1、最大不小于最小）。
    AutoGrow {
        /// 最小可见行数（≥1）。
        min_rows: u8,
        /// 最大可见行数（≥min_rows；超过后由内部滚动承载）。
        max_rows: u8,
    },
}

impl TextAreaHeight {
    /// 固定可见行数（0 按 1）。
    #[must_use]
    pub const fn rows(rows: u8) -> Self {
        Self::FixedRows(if rows == 0 { 1 } else { rows })
    }

    /// 自动增高：`min>=1`，`max>=min`（夹取）。
    #[must_use]
    pub const fn auto_grow(min_rows: u8, max_rows: u8) -> Self {
        let min = if min_rows == 0 { 1 } else { min_rows };
        let max = if max_rows < min { min } else { max_rows };
        Self::AutoGrow {
            min_rows: min,
            max_rows: max,
        }
    }

    /// 最小可见行数（规范化后）。
    #[must_use]
    pub(crate) const fn min_rows(self) -> u8 {
        match self {
            Self::FixedRows(rows) => rows,
            Self::AutoGrow { min_rows, .. } => min_rows,
        }
    }

    /// 最大可见行数（固定行数时等于行数）。
    #[must_use]
    pub(crate) const fn max_rows(self) -> u8 {
        match self {
            Self::FixedRows(rows) => rows,
            Self::AutoGrow { max_rows, .. } => max_rows,
        }
    }
}

/// crate 内高度公式（测试使用；运行时按同一公式与真实主题行高换算）：返回 `(最小高度 dp, 最大高度 dp)`。
/// 固定行数为 `(h, h)`；自动增高为 `(min 行高度, max 行高度)`；行高取 `type.body`，上下内边距各 `space.2`。
#[allow(dead_code)]
// 像素公式的独立校验/文档 helper；实际高度由运行时按同一公式（行数 × type.body 行高 + 上下 space.2）应用。
#[must_use]
pub(crate) fn text_area_range_dp(height: TextAreaHeight, theme: &gelv_ui::Theme) -> (f64, f64) {
    let line_height =
        gelv_ui::typography::resolve_text_style(theme, gelv_ui::TextRole::Body, TextTone::Primary)
            .line_height;
    let padding = theme.snapshot().get(tokens::SPACE_2).dp() * 2.0;
    (
        f64::from(height.min_rows()) * line_height + padding,
        f64::from(height.max_rows()) * line_height + padding,
    )
}

/// 多行文本输入字段（`M: Clone + 'static`）。
///
/// 与 TextField 共用字段框架（label/description/error/required/disabled/show_label）；`state` 必须是
/// `TextInputState::multiline()`（单行句柄是静态校验错误）。Enter 插入换行；`on_submit` 设置后由运行时的
/// 多行显式提交规则（主修饰键+Enter）触发；默认无。高度策略见 [`TextAreaHeight`]（行数范围交给运行时按主题行高换算）。
#[allow(clippy::struct_excessive_bools)] // 字段契约的布尔属性（checked/indeterminate/disabled/invalid 等）逐个映射。
pub struct TextArea<M: Clone + 'static> {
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
    on_change: Option<M>,
    on_submit: Option<M>,
    on_focus: Option<M>,
    on_blur: Option<M>,
    #[allow(dead_code)] // 高度策略已规范化并供 crate helper/后续原语接线；当前无法解析主题行高。
    height: TextAreaHeight,
}

impl<M: Clone + 'static> TextArea<M> {
    /// 用标签与多行句柄创建文本域：默认 `TextAreaHeight::rows(3)`、宽 Fill。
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
            on_change: None,
            on_submit: None,
            on_focus: None,
            on_blur: None,
            height: TextAreaHeight::rows(3),
        }
    }

    /// 可选说明（纯文本；错误存在时被取代）。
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

    /// 高度策略（默认 `TextAreaHeight::rows(3)`）。
    #[must_use]
    pub fn height(mut self, height: TextAreaHeight) -> Self {
        self.height = height;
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

    /// 尺寸档（默认 Md；高度/内边距随档位；标签/正文/错误字号不随档位缩小）。
    #[must_use]
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// 是否显示可见标签（默认 true）。
    #[must_use]
    pub fn show_label(mut self, show: bool) -> Self {
        self.show_label = show;
        self
    }

    /// 已提交文本变化时发出的消息（无载荷，应用读 `state.text()`；转发给 TextInput）。
    #[must_use]
    pub fn on_change(mut self, message: M) -> Self {
        self.on_change = Some(message);
        self
    }

    /// 设置后启用显式提交（运行时按多行主修饰键+Enter 规则）；默认无。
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

// 契约（component-api-contract §3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<M: Clone + 'static> Into<Element<M>> for TextArea<M> {
    /// 展开为字段根；空标签、绑定单行句柄返回只带诊断的元素。
    fn into(self) -> Element<M> {
        if self.label.trim().is_empty() {
            return Element::diagnostic(TEXT_AREA_MISSING_LABEL);
        }
        if !self.state.is_multiline() {
            return Element::diagnostic(TEXT_AREA_WRONG_STATE);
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
            .min_rows(self.height.min_rows())
            .max_rows(self.height.max_rows())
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
        if let Some(message) = self.on_change {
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
        let control: Element<M> = Frame::<M>::column()
            .width(SizeRule::fill(FillWeight::ONE))
            .padding_x(field_control_padding_x(self.size))
            .padding_y(tokens::SPACE_2)
            .gap(tokens::SPACE_2)
            .align(CrossAxis::Start)
            .radius(CONTROL_RADIUS)
            .background(background)
            .border(border, tokens::BORDER_1)
            .child(input)
            .into();
        field_root(&props, control, LabelFocus::TextInput(self.state.clone()))
    }
}

#[cfg(test)]
mod tests {
    use gelv_theme::ThemeProfile;

    #[allow(clippy::wildcard_imports)]
    use super::*;

    #[test]
    fn text_area_height_normalizes_rows() {
        assert_eq!(TextAreaHeight::rows(3), TextAreaHeight::FixedRows(3));
        assert_eq!(TextAreaHeight::rows(0), TextAreaHeight::FixedRows(1));
        assert_eq!(
            TextAreaHeight::auto_grow(6, 14),
            TextAreaHeight::AutoGrow {
                min_rows: 6,
                max_rows: 14
            }
        );
        assert_eq!(
            TextAreaHeight::auto_grow(0, 0),
            TextAreaHeight::AutoGrow {
                min_rows: 1,
                max_rows: 1
            }
        );
        assert_eq!(
            TextAreaHeight::auto_grow(5, 2),
            TextAreaHeight::AutoGrow {
                min_rows: 5,
                max_rows: 5
            }
        );
    }

    #[test]
    fn text_area_height_formula_maps_body_line_height_and_padding() {
        let theme = gelv_ui::testing::repository_theme(ThemeProfile::Light)
            .expect("仓库真实主题必须能准备");
        let line = gelv_ui::typography::resolve_text_style(
            &theme,
            gelv_ui::TextRole::Body,
            TextTone::Primary,
        )
        .line_height;
        let padding = theme.snapshot().get(tokens::SPACE_2).dp() * 2.0;
        assert!((line - 22.0).abs() < 1e-9, "type.body 行高为 22dp");
        assert!((padding - 8.0).abs() < 1e-9, "上下内边距各 space.2=4dp");
        let (min, max) = text_area_range_dp(TextAreaHeight::rows(3), &theme);
        assert!((min - (3.0 * line + padding)).abs() < 1e-9);
        assert!((max - min).abs() < 1e-9);
        let (min, max) = text_area_range_dp(TextAreaHeight::auto_grow(6, 14), &theme);
        assert!((min - (6.0 * line + padding)).abs() < 1e-9);
        assert!((max - (14.0 * line + padding)).abs() < 1e-9);
    }
}
