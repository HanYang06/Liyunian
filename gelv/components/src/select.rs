//! `Select<V, M>` / `SelectOption<V>`：单选下拉选择（字段框架 + 组合框触发控件 + Popup 浮层内 Listbox 契约）。
//!
//! 公开名字按 component-api-contract `5.3：`SelectOption::new(value, label)`/`disabled`；
//! `Select::new(label, value, options)` + `placeholder/description/error/required/read_only/disabled/size/show_label/open/on_change/on_open_change`。
//! 字段框架复用 `field.rs`：label/description/error/required/消息区、`invalid` 语义与错误关系（错误非空且未禁用即 invalid；
//! 禁用抑制错误）；控件按 `size.control.*` 高、`space.*` 内边距、`radius.3`、`bg.surface`/`border.default`（invalid 用
//! danger.default、禁用 bg.disabled/border.subtle），Select 的 label 是可见标签与可访问名称来源。
//!
//! 触发控件：`Pressable`（`Role::ComboBox`，Enter/Space 激活即请求打开，点击同理；触发器带 `expanded(open)`、
//! `required/read_only/disabled/invalid`、`value(选中标签)` 与 `labelled_by("label")`/`described_by("description")`/
//! `error_message("error")`）；内容为当前值标签或 placeholder + 装饰 chevron。关闭状态 Enter/Space/点击经
//! `on_open_change(true)` 请求打开（父层写回 `open`）；打开时点击触发按钮由浮层 `TriggerActivated` 关闭请求走
//! `on_open_change(false)`（Select 不提供 `on_dismiss`，一律 `on_open_change`）。`read_only` 可聚焦但触发控件不注册
//! 打开请求、强制不展开；`disabled` 不聚焦、不请求打开、不显示错误（字段框架抑制）、不产生事件。
//!
//! 展开内容（`Popup` 浮层，默认 Bottom/Start、外部点击关闭、`focus_content(true)`）：用 `FocusScope`（`Role::ListBox`、
//! 名称=字段标签、`semantic_id("listbox")`、`roving(RovingFocus::new(Vertical, OnConfirm).wrap(true).home_end(true).typeahead(true))`、
//! `trap(false)`）包住 `ScrollArea`（垂直、Auto 滚动条）内的选项列；每个选项是 `Pressable`（`Role::ListBoxOption`、
//! 名称=完整标签、`selected`=已提交值、`disabled`、`focusable(!disabled)`、`focus_radius(radius.2)`）：行首固定
//! `size.icon.sm` 标记槽（选中放装饰 `IconGlyph::Check`，未选中留空），`Text::body` 单行不换行 + 省略号（可访问名称
//! 保留完整标签），行高 ≥ `size.control.*`；选中用 `state.selected` 底色，悬停/按下用共享状态层 token，活动项（焦点
//! 成员）加 `accent.default` 轮廓；禁用项不接收活动/按下/提交、不参与 typeahead。
//! roving 方向键/Home/End/typeahead 与 Enter/Space 确认由 `FocusModel` 的 `RovingFocus(OnConfirm)` 处理：方向键只移动
//! 活动项（焦点）不提交；Enter/Space 激活焦点项 → 选项 Pressable 的激活消息。typeahead 匹配用 `FocusTarget` 的
//! `label_text`（= Pressable name=完整标签），忽略大小写前缀、跳过开头空白、跳过禁用项，1 秒缓冲与规则见 listbox.md `5。
//!
//! 提交/关闭取舍（单次激活只能产生一条页面消息）：选中项被激活时，若值不同于当前值且设了 `on_change` → 发
//! `on_change(V)`，页面 `update` 应同时把 `open` 置 false（与 Menu `on_select` 同型；否则列表保持打开）；若未设
//! `on_change` 或提交的是当前同值 → 无 `on_change`，组件发 `on_open_change(false)` 请求关闭。Esc/外部点击/Tab 离开
//! 由浮层运行时按关闭协议发 `on_open_change(false)`；焦点归还触发者/列表初始焦点/typeahead 在浮层关闭时清空等依赖
//! m4-overlays-content 的内容子树交互挂载（尚未合入；见 README/notes 缺口），Component CPU 侧已完整构造并静态校验。
//! 大选项集：当前全部选项一次实现（`ScrollArea` 包列、行高固定）；`VirtualList` 组件壳/运行时惰性实现在批 3b
//! 合入后可按需要替换，当前未接（记录缺口）。

use std::rc::Rc;

use gelv_ui::icons::IconGlyph;
use gelv_ui::semantics::{Collection, Role};
use gelv_ui::{
    CrossAxis, Element, FocusScope, Frame, Icon, IconSize, InteractionState, MainAxis,
    OverlayAlign, OverlayPlacement, OverlaySide, Popup as UiPopup, Pressable, RovingActivation,
    RovingAxis, RovingFocus, ScrollArea, ScrollAxis, ScrollBarVisibility, ScrollState, SizeRule,
    Spacer, Text, TextOverflow, TextTone, TextWrap, tokens,
};

use crate::ControlSize;
use crate::field::{
    FieldProps, field_control_colors, field_control_padding_x, field_icon_tone, field_root,
};
use crate::palette::CONTROL_RADIUS;

/// Select 空标签的静态诊断（与 TextField/TextArea/RadioGroup 同格式）。
pub(crate) const SELECT_MISSING_LABEL: &str = "Select 缺少标签（可访问名称来源）";
/// Select 没有选项的静态诊断（对齐 RadioGroup 的缺选项诊断）。
pub(crate) const SELECT_MISSING_OPTIONS: &str = "Select 缺少选项";
/// SelectOption 空标签的静态诊断（可见标签同时是选项可访问名称）。
pub(crate) const SELECT_OPTION_MISSING_LABEL: &str = "Select 选项标签不能为空（可访问名称来源）";

/// 下拉选项：稳定值（列表内唯一）、可见标签（也是选项可访问名称，列表内唯一）与可选禁用。
#[derive(Clone)]
pub struct SelectOption<V> {
    value: V,
    label: String,
    disabled: bool,
}

impl<V: Clone + PartialEq + 'static> SelectOption<V> {
    /// 用稳定值与可见标签创建选项；空/仅空白标签由 Select 静态校验拒绝。
    #[must_use]
    pub fn new(value: V, label: impl Into<String>) -> Self {
        Self {
            value,
            label: label.into(),
            disabled: false,
        }
    }

    /// 禁用该项：不参与活动项、typeahead 与提交，可保留已提交的选中值。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// 单选下拉选择（`V: Clone + PartialEq + 'static`、`M: Clone + 'static`）。
///
/// 当前值 `value` 与打开状态 `open` 都由父层持有；本组件负责触发控件、字段框架、浮层与生成于浮层内的 Listbox 契约。
/// 当前值不在选项集合中时显示 placeholder（与 RadioGroup「当前值不在选项中显示无选中」同口径）；重复值/空选项/
/// 重复标签等作者错误由 `validate()` 报可读诊断。
#[allow(clippy::struct_excessive_bools)] // 契约布尔属性（required/read_only/disabled/show_label/open）逐个映射。
pub struct Select<V, M: Clone + 'static>
where
    V: Clone + PartialEq + 'static,
{
    label: String,
    value: Option<V>,
    options: Vec<SelectOption<V>>,
    placeholder: Option<String>,
    description: Option<String>,
    error: Option<String>,
    required: bool,
    read_only: bool,
    disabled: bool,
    size: ControlSize,
    show_label: bool,
    open: bool,
    on_change: Option<Rc<dyn Fn(V) -> M>>,
    on_open_change: Option<Rc<dyn Fn(bool) -> M>>,
}

impl<V: Clone + PartialEq + 'static, M: Clone + 'static> Select<V, M> {
    /// 用字段标签、父层当前值（`Option<V>`）与选项集创建 Select；默认关闭、Md、显示标签、placeholder/描述/错误无。
    #[must_use]
    pub fn new(
        label: impl Into<String>,
        value: Option<V>,
        options: impl IntoIterator<Item = SelectOption<V>>,
    ) -> Self {
        Self {
            label: label.into(),
            value,
            options: options.into_iter().collect(),
            placeholder: None,
            description: None,
            error: None,
            required: false,
            read_only: false,
            disabled: false,
            size: ControlSize::Md,
            show_label: true,
            open: false,
            on_change: None,
            on_open_change: None,
        }
    }

    /// 值无选中（`value=None`，或当前值不在选项中）时显示的占位文本；placeholder 从不充当可访问名称。
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = Some(text.into());
        self
    }

    /// 可选说明（纯文本；错误存在时被错误取代）。
    #[must_use]
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// 字段级错误；非空（去空白后）且未禁用即 invalid（触发控件 invalid + error_message 关系）。
    #[must_use]
    pub fn error(mut self, error: impl Into<Option<String>>) -> Self {
        self.error = error.into();
        self
    }

    /// 必填（标签后显示必填标记；触发控件语义 required）。
    #[must_use]
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// 只读：可聚焦、语义 read_only，但触发控件不请求打开、列表强制不展开、不改变值。
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// 整控件禁用：不聚焦、不打开、不产生事件、不显示错误（说明回到消息区）。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 控件尺寸档（默认 Md；触发控件高 `size.control.*`、选项行最小高同档、内边距随档）。
    #[must_use]
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// 是否显示可见标签行（默认 true；`false` 只隐藏可见标签，保留可访问名称/关系）。
    #[must_use]
    pub fn show_label(mut self, show: bool) -> Self {
        self.show_label = show;
        self
    }

    /// 父层持有的打开状态（默认 false）；触发控件/浮层关闭请求都经 `on_open_change` 回到页面写回。
    #[must_use]
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// 提交了与当前值不同的选项时一次（`V` 为选中项的值）；同值提交、取消、外部关闭与 Tab 离开都不发。
    #[must_use]
    pub fn on_change(mut self, map: impl Fn(V) -> M + 'static) -> Self {
        self.on_change = Some(Rc::new(map));
        self
    }

    /// 打开/关闭请求映射：触发控件打开请求 `true`；Esc/外部点击/Tab 离开/同值关闭请求 `false`（Select 不提供 on_dismiss）。
    #[must_use]
    pub fn on_open_change(mut self, map: impl Fn(bool) -> M + 'static) -> Self {
        self.on_open_change = Some(Rc::new(map));
        self
    }
}

/// 触发控件内容规格。
#[derive(Clone)]
struct TriggerSpec {
    display: String,
    placeholder: bool,
    size: ControlSize,
    disabled: bool,
    invalid: bool,
}

/// 触发控件内容：字段控件外框（背景/边框/圆角/内边距/高）+ 当前值标签或 placeholder + 弹性空隙 + 装饰 chevron。
fn trigger_content<M: Clone + 'static>(
    spec: &TriggerSpec,
    _state: &InteractionState,
) -> Element<M> {
    let (background, border) = field_control_colors(spec.disabled, spec.invalid);
    let mut row = Frame::<M>::row()
        .width(SizeRule::fill(gelv_ui::box_model::FillWeight::ONE))
        .height(SizeRule::fixed(spec.size.token()))
        .padding_x(field_control_padding_x(spec.size))
        .gap(tokens::SPACE_2)
        .align(CrossAxis::Center)
        .radius(CONTROL_RADIUS)
        .background(background)
        .border(border, tokens::BORDER_1);
    if !spec.display.is_empty() {
        let tone = if spec.disabled {
            TextTone::Disabled
        } else if spec.placeholder {
            TextTone::Muted
        } else {
            TextTone::Primary
        };
        row = row.child(
            Text::body(spec.display.clone())
                .tone(tone)
                .wrap(TextWrap::NoWrap)
                .overflow(TextOverflow::Ellipsis)
                .max_lines(1),
        );
    }
    row = row.child(Spacer::new()).child(
        IconGlyph::new(Icon::ChevronDown)
            .size(IconSize::Sm)
            .tone(field_icon_tone(spec.disabled))
            .decorative(true),
    );
    row.into()
}

/// 选项行规格。
#[derive(Clone)]
struct OptionSpec {
    label: String,
    selected: bool,
    disabled: bool,
    size: ControlSize,
}

/// 选项行内容：固定标记槽（选中放装饰 check；未选中留空）+ 单行不换行省略标签；行高不小于 `size.control.*`。
/// 选中用 `state.selected` 底色（禁用时保留选中线索）；悬停/按下用共享状态层 token；活动项（键盘焦点）加
/// `accent.default` 轮廓；禁用项不绘制悬停/按下/活动高亮，文字与标记用禁用语义色。
fn option_content<M: Clone + 'static>(spec: &OptionSpec, state: &InteractionState) -> Element<M> {
    let disabled = spec.disabled || state.disabled();
    let selected = spec.selected;
    let active = state.focus_visible() && !disabled;
    let mut row = Frame::<M>::row()
        .min_height(spec.size.token())
        .gap(tokens::SPACE_2)
        .align(CrossAxis::Center)
        .padding_x(field_control_padding_x(spec.size))
        .radius(tokens::RADIUS_2);
    if disabled {
        if selected {
            row = row.background(tokens::STATE_SELECTED);
        }
    } else if state.pressed() {
        row = row.background(tokens::STATE_PRESSED);
    } else if state.hovered() {
        row = row.background(tokens::STATE_HOVER);
    } else if selected {
        row = row.background(tokens::STATE_SELECTED);
    }
    if active {
        row = row.border(tokens::ACCENT_DEFAULT, tokens::BORDER_1);
    }
    let slot = spec.size.icon_size().token();
    let mut marker = Frame::<M>::row()
        .width(SizeRule::fixed(slot))
        .height(SizeRule::fixed(slot))
        .justify(MainAxis::Center)
        .align(CrossAxis::Center);
    if selected {
        marker = marker.child(
            IconGlyph::new(Icon::Check)
                .size(IconSize::Sm)
                .tone(if disabled {
                    TextTone::Disabled
                } else {
                    TextTone::Primary
                })
                .decorative(true),
        );
    }
    row = row.child(marker).child(
        Text::body(spec.label.clone())
            .tone(if disabled {
                TextTone::Disabled
            } else {
                TextTone::Primary
            })
            .wrap(TextWrap::NoWrap)
            .overflow(TextOverflow::Ellipsis)
            .max_lines(1),
    );
    row.into()
}

// 契约（component-api-contract `3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into, clippy::too_many_lines)]
impl<V: Clone + PartialEq + 'static, M: Clone + 'static> Into<Element<M>> for Select<V, M> {
    /// 展开为字段根（标签/消息区）内的 `Popup`（触发控件 + Listbox 内容）；作者数据错误返回只带诊断的元素。
    fn into(self) -> Element<M> {
        if self.label.trim().is_empty() {
            return Element::diagnostic(SELECT_MISSING_LABEL);
        }
        if self.options.is_empty() {
            return Element::diagnostic(SELECT_MISSING_OPTIONS);
        }
        for option in &self.options {
            if option.label.trim().is_empty() {
                return Element::diagnostic(SELECT_OPTION_MISSING_LABEL);
            }
        }
        for (i, left) in self.options.iter().enumerate() {
            for (j, right) in self.options.iter().enumerate().skip(i + 1) {
                if left.value == right.value {
                    return Element::diagnostic(format!(
                        "Select 选项值重复：第 {} 项与第 {} 项",
                        i + 1,
                        j + 1
                    ));
                }
            }
        }
        for (i, left) in self.options.iter().enumerate() {
            for (j, right) in self.options.iter().enumerate().skip(i + 1) {
                if left.label.trim() == right.label.trim() {
                    return Element::diagnostic(format!(
                        "Select 选项标签重复：第 {} 项与第 {} 项（{}）",
                        i + 1,
                        j + 1,
                        left.label.trim()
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
            self.show_label,
        );
        let invalid = props.is_invalid();
        let disabled = props.disabled;
        let show_label = props.show_label;
        let read_only = self.read_only;
        // 禁用与只读都强制不展开（父层即便传 open=true 也不显示列表）。
        let open = self.open && !disabled && !read_only;
        let size = self.size;
        let selected_index = self.value.as_ref().and_then(|value| {
            self.options
                .iter()
                .position(|option| &option.value == value)
        });
        let selected_label = selected_index.map(|index| self.options[index].label.clone());
        let placeholder = self.placeholder.clone();
        let (display, is_placeholder) = match (&selected_label, &placeholder) {
            (Some(label), _) => (label.clone(), false),
            (None, Some(placeholder)) => (placeholder.clone(), true),
            (None, None) => (String::new(), true),
        };
        // ---- 触发控件 ----
        let trigger_spec = TriggerSpec {
            display,
            placeholder: is_placeholder,
            size,
            disabled,
            invalid,
        };
        let trigger_spec = Rc::new(trigger_spec);
        let total_options = self.options.len();
        let mut trigger =
            Pressable::<M>::new(move |state| trigger_content(trigger_spec.as_ref(), &state))
                .role(Role::ComboBox)
                .name(self.label.clone())
                .invalid(invalid)
                .disabled(disabled)
                .required(props.required)
                .read_only(read_only)
                .expanded(open)
                .focusable(!disabled)
                .focus_radius(CONTROL_RADIUS)
                .semantic_id("trigger");
        // 可见标签行存在时才挂 labelled_by("label")；show_label(false) 时不产生悬空关系（可访问名称仍为显式 name=label）。
        if show_label {
            trigger = trigger.labelled_by("label");
        }
        if let Some(label) = &selected_label {
            trigger = trigger.value(label.clone());
        }
        if props.effective_description().is_some() {
            trigger = trigger.described_by("description");
        }
        if invalid {
            trigger = trigger.error_message("error");
        }
        // 展开且列表可见时触发者 controls 指向 listbox（关闭时列表不在语义树中，不建悬空关系）。
        if open {
            trigger = trigger.controls("listbox");
        }
        // 触发控件只负责“请求打开”：Enter/Space 激活与点击同走 on_open_change(true)；打开时点击触发按钮由
        // 浮层 TriggerActivated 关闭请求走 on_open_change(false)。禁用/只读不注册打开请求。
        if !disabled
            && !read_only
            && !open
            && let Some(map) = self.on_open_change.clone()
        {
            trigger = trigger.on_press_with(move || map(true));
        }
        // ---- Listbox 内容（Popup 浮层内）----
        let on_change = self.on_change.clone();
        let on_open_change = self.on_open_change.clone();
        let current_value = self.value.clone();
        let mut column = Frame::<M>::column().gap(tokens::SPACE_1);
        for (index, option) in self.options.into_iter().enumerate() {
            let is_selected = selected_index == Some(index);
            let label = option.label.clone();
            let spec = OptionSpec {
                label: label.clone(),
                selected: is_selected,
                disabled: option.disabled,
                size,
            };
            let mut row = Pressable::<M>::new(move |state| option_content(&spec, &state))
                .role(Role::ListBoxOption)
                .name(label)
                .selected(is_selected)
                .disabled(option.disabled)
                .focusable(!option.disabled)
                .collection(Collection::item(total_options, index))
                .focus_radius(tokens::RADIUS_2);
            if !option.disabled {
                let differs = current_value.as_ref() != Some(&option.value);
                if differs {
                    if let Some(map) = &on_change {
                        let map = Rc::clone(map);
                        let value = option.value.clone();
                        row = row.on_press_with(move || map(value.clone()));
                    } else if let Some(map) = &on_open_change {
                        row = row.on_press(map(false));
                    }
                } else if let Some(map) = &on_open_change {
                    row = row.on_press(map(false));
                }
            }
            column = column.child(row);
        }
        let options_list = ScrollArea::new(ScrollState::new())
            .axis(ScrollAxis::Vertical)
            .scrollbar(ScrollBarVisibility::Auto)
            .child(column);
        let roving = RovingFocus::new(RovingAxis::Vertical, RovingActivation::OnConfirm)
            .wrap(true)
            .home_end(true)
            .typeahead(true);
        let listbox: Element<M> = FocusScope::new(options_list)
            .role(Role::ListBox)
            .name(self.label.clone())
            .roving(roving)
            .trap(false)
            .collection(Collection::container(total_options))
            .semantic_id("listbox")
            .into();
        let mut popup = UiPopup::new(trigger)
            .open(open)
            .content(listbox)
            .placement(OverlayPlacement::new(
                OverlaySide::Bottom,
                OverlayAlign::Start,
            ))
            .dismiss_on_outside_press(true)
            .focus_content(true);
        if let Some(map) = self.on_open_change {
            popup = popup.on_open_change(move |request| map(request));
        }
        field_root(&props, popup.into(), None)
    }
}
