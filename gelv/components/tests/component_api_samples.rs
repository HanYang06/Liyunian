//! M5 批 1 纯 CPU 样例：只用公开组件名字构造 `Element<M>` 并 `validate()`；
//! 覆盖展示与操作组件（Text 重导出、Icon/IconName、Surface、Divider、Badge、Button、IconButton、
//! ControlSize、IconSize）与错误表的作者错误。不启动 GPUI 应用、不开窗口。
#![allow(clippy::too_many_lines)]

use std::panic::{AssertUnwindSafe, catch_unwind};

use gelv_components::box_model::FillWeight;
use gelv_components::{
    AccessibleName, Badge, Box, Button, Checkbox, ControlSize, CrossAxis, Divider, Element, HStack,
    Icon, IconButton, IconName, IconSize, MainAxis, RadioGroup, RadioGroupDirection, RadioOption,
    SizeRule, Surface, Switch, Text, TextArea, TextAreaHeight, TextField, TextInputState, TextTone,
    VStack, tokens,
};
use gelv_ui::icons::IconGlyph;
use gelv_ui::{Icon as ClosedIcon, tokens as raw_tokens};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Compose,
    Send,
    CloseNotice,
}

/// 批 1 组件组合视图：Surface + 布局 + Text/Icon/Divider/Badge + Button/IconButton。
fn batch1_view(count: usize, loading: bool, disabled: bool) -> Element<Msg> {
    Surface::raised()
        .padding(tokens::SPACE_5)
        .clip(true)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(
            VStack::<Msg>::new()
                .gap(tokens::SPACE_3)
                .child(
                    HStack::<Msg>::new()
                        .gap(tokens::SPACE_2)
                        .align(CrossAxis::Center)
                        .child(Text::title("收件箱"))
                        .child(Badge::accent(format!("{count} 个未读")).dot(true))
                        .child(
                            Icon::new(Icon::Info)
                                .size(IconSize::Sm)
                                .tone(TextTone::Secondary),
                        ),
                )
                .child(Divider::horizontal().inset(tokens::SPACE_4))
                .child(Text::body("来自理与念的问候").tone(TextTone::Primary))
                .child(
                    HStack::<Msg>::new()
                        .gap(tokens::SPACE_3)
                        .align(CrossAxis::Center)
                        .child(
                            Button::primary("发送")
                                .size(ControlSize::Md)
                                .leading_icon(Icon::Check)
                                .trailing_icon(Icon::ChevronDown)
                                .loading(loading)
                                .disabled(disabled)
                                .on_press(Msg::Send),
                        )
                        .child(
                            Button::secondary("存草稿")
                                .size(ControlSize::Sm)
                                .on_press(Msg::Compose),
                        )
                        .child(
                            Button::quiet("更多")
                                .trailing_icon(Icon::MoreHorizontal)
                                .width(SizeRule::fill(FillWeight::ONE)),
                        )
                        .child(
                            IconButton::new(Icon::Close, "关闭通知")
                                .size(ControlSize::Lg)
                                .tooltip("关闭通知")
                                .on_press(Msg::CloseNotice),
                        )
                        .child(IconButton::primary(Icon::Search, "搜索").loading(loading))
                        .child(IconButton::danger(Icon::Error, "删除").disabled(disabled)),
                )
                .child(
                    Surface::flat().padding(tokens::SPACE_3).child(
                        HStack::<Msg>::new()
                            .child(Icon::new(Icon::Warning).accessible_name("警告"))
                            .child(Text::caption("仅剩 3 个名额")),
                    ),
                ),
        )
        .into()
}

#[test]
fn batch1_samples_compile_and_validate() {
    let view: Element<Msg> = batch1_view(3, false, false);
    view.validate().expect("批 1 样例必须通过静态校验");
    let loading: Element<Msg> = batch1_view(0, true, false);
    loading.validate().expect("loading 样例合法");
    let disabled: Element<Msg> = batch1_view(0, false, true);
    disabled.validate().expect("disabled 样例合法");
}

#[test]
fn component_names_and_constants_match_contract() {
    // IconName 闭集 14 个 PascalCase 变体；Icon::Close 等关联常量是 IconName 值。
    let names: [IconName; 14] = [
        Icon::Check,
        Icon::ChevronDown,
        Icon::ChevronLeft,
        Icon::ChevronRight,
        Icon::ChevronUp,
        Icon::Close,
        Icon::Error,
        Icon::Info,
        Icon::Minus,
        Icon::MoreHorizontal,
        Icon::Plus,
        Icon::Search,
        Icon::Success,
        Icon::Warning,
    ];
    assert_eq!(names.len(), 14);
    assert_eq!(Icon::Close, ClosedIcon::Close);
    assert_eq!(Icon::MoreHorizontal, ClosedIcon::MoreHorizontal);
    assert_eq!(Icon::Close.name(), "close");
    assert_eq!(IconSize::ALL.len(), 3);
    assert_eq!(ControlSize::ALL.len(), 3);
    let _ = (IconSize::Sm, IconSize::Md, IconSize::Lg);
    let _ = (ControlSize::Sm, ControlSize::Md, ControlSize::Lg);
    assert_eq!(tokens::SPACE_4.key(), "space.4");
    assert_eq!(raw_tokens::SPACE_4.key(), "space.4");
    let _ = MainAxis::Start;
}

#[test]
fn icon_component_and_glyph_semantics() {
    // Icon 默认装饰性；accessible_name 成为信息性（IconGlyph 属性可经 crate 接口读取）。
    let decorative: Element<Msg> = Icon::new(Icon::Check).size(IconSize::Sm).into();
    decorative.validate().expect("装饰性 Icon 合法");
    let informational: Element<()> = Icon::new(Icon::Warning)
        .size(IconSize::Lg)
        .tone(TextTone::Danger)
        .accessible_name("警告")
        .into();
    informational.validate().expect("信息性 Icon 合法");
    let glyph = IconGlyph::new(ClosedIcon::Warning).decorative(false);
    let missing: Element<()> = glyph.into();
    let error = missing.validate().expect_err("信息性缺名必须报错");
    assert!(error.message().contains("accessible_name"));
}

#[test]
fn error_table_author_errors_are_readable() {
    // Button 空标签：静态校验错误（契约错误表原文）。
    let empty: Element<()> = Button::<()>::primary("").into();
    let error = empty.validate().expect_err("Button 空标签必须报错");
    assert_eq!(
        error.message(),
        "Button 标签不能为空（可访问名称来源）；无文字按钮请用 IconButton"
    );
    let whitespace: Element<()> = Button::<()>::danger("   ").into();
    assert!(whitespace.validate().is_err(), "仅空白标签同样不可发布");
    // IconButton 空名称：AccessibleName 构造期拒绝 / 字面量 panic。
    assert!(AccessibleName::new("").is_err());
    assert!(AccessibleName::new("   ").is_err());
    let err = AccessibleName::new(" ").expect_err("空白名称必须 Err");
    assert!(err.message().contains("可访问名称不能为空"));
    let panic = catch_unwind(AssertUnwindSafe(|| {
        let _ = IconButton::<()>::new(Icon::Close, "");
    }));
    assert!(panic.is_err(), "空名称字面量构造期 panic");
    // Badge 空文本：按设计由文本承担含义，空文本是静态诊断。
    let badge: Element<()> = Badge::neutral(" ").into();
    let error = badge.validate().expect_err("Badge 空文本必须报错");
    assert!(error.message().contains("Badge 文本不能为空"));
    // Surface 缺省 child 合法（空表面）；Divider 默认与装饰均合法。
    let empty_surface: Element<()> = Surface::flat().into();
    empty_surface.validate().expect("空表面合法");
    let divider: Element<()> = Divider::horizontal().into();
    divider.validate().expect("分隔线合法");
    let decorative: Element<()> = Divider::vertical().decorative(true).into();
    decorative.validate().expect("装饰分隔线合法");
    // 布局/文本重导出是同一类型（页面经 gelv_components 使用）。
    let _: Element<()> = Box::new().background(tokens::BG_SURFACE).into();
    let _: Element<()> = Text::body("同一类型").into();
    // 只有测试用的窄约束：FillWeight 来自公开 box_model 模块（M5 页面写 SizeRule::fill 时同源）。
    let _ = SizeRule::fill(FillWeight::ONE);
}

// ===== 批 2 输入组件样例（不含 Select）=====

#[derive(Clone, Debug, PartialEq, Eq)]
enum Batch2Msg {
    Draft,
    Send,
    Submit,
    Check(bool),
    Switch(bool),
    Radio(u8),
    Focus,
    Blur,
}

/// 批 2 字段样例状态：单行字段各有独立句柄（同一句柄不能绑定两个已挂载控件）。
struct Batch2State {
    to: TextInputState,
    subject: TextInputState,
    body: TextInputState,
}

impl Batch2State {
    fn new() -> Self {
        Self {
            to: TextInputState::single_line(),
            subject: TextInputState::single_line(),
            body: TextInputState::multiline(),
        }
    }
}

/// 写邮件表单 + 设置项：TextField（描述/错误/图标/清除/必填/只读/禁用/尺寸/隐藏标签）、
/// TextArea（行数/自动增高/只读）、Checkbox（选中/混合/无效）、Switch、RadioGroup（纵/横、禁用项/选项、
/// 描述/错误/必填、受控值与回调）。
fn batch2_view(state: &Batch2State, checked: bool, radio: Option<u8>) -> Element<Batch2Msg> {
    Surface::flat()
        .padding(tokens::SPACE_4)
        .child(
            VStack::<Batch2Msg>::new()
                .gap(tokens::SPACE_4)
                .width(SizeRule::fill(FillWeight::ONE))
                .child(
                    TextField::new("收件人", state.to.clone())
                        .description("多个地址用逗号分隔")
                        .error(None::<String>)
                        .placeholder("name@example.com")
                        .required(true)
                        .read_only(false)
                        .disabled(false)
                        .size(ControlSize::Md)
                        .show_label(true)
                        .leading_icon(Icon::Search)
                        .trailing_icon(Icon::Close)
                        .clearable(true)
                        .on_change(Batch2Msg::Draft)
                        .on_submit(Batch2Msg::Send)
                        .on_focus(Batch2Msg::Focus)
                        .on_blur(Batch2Msg::Blur),
                )
                .child(
                    TextField::new("主题", state.subject.clone())
                        .error(Some("主题不能为空".to_owned()))
                        .size(ControlSize::Lg)
                        .show_label(false),
                )
                .child(
                    TextArea::new("正文", state.body.clone())
                        .description("支持多段文本")
                        .height(TextAreaHeight::auto_grow(6, 14))
                        .required(true)
                        .placeholder("写点什么")
                        .size(ControlSize::Md)
                        .on_change(Batch2Msg::Draft)
                        .on_submit(Batch2Msg::Submit)
                        .on_focus(Batch2Msg::Focus)
                        .on_blur(Batch2Msg::Blur),
                )
                .child(
                    TextArea::new("备注", state.body.clone())
                        .height(TextAreaHeight::rows(2))
                        .read_only(true)
                        .show_label(false),
                )
                .child(
                    Checkbox::new("接收通知")
                        .checked(checked)
                        .indeterminate(false)
                        .disabled(false)
                        .invalid(false)
                        .size(ControlSize::Md)
                        .on_change(Batch2Msg::Check),
                )
                .child(
                    Checkbox::new("部分选中")
                        .checked(false)
                        .indeterminate(true)
                        .invalid(true)
                        .size(ControlSize::Lg),
                )
                .child(
                    Switch::new("自动保存")
                        .checked(checked)
                        .disabled(false)
                        .invalid(false)
                        .size(ControlSize::Sm)
                        .on_change(Batch2Msg::Switch),
                )
                .child(
                    RadioGroup::new(
                        "摘要频率",
                        radio,
                        [
                            RadioOption::new(0_u8, "每天"),
                            RadioOption::new(1_u8, "每周"),
                            RadioOption::new(2_u8, "关闭").disabled(true),
                        ],
                    )
                    .description("选择摘要发送频率")
                    .error(None::<String>)
                    .required(true)
                    .disabled(false)
                    .direction(RadioGroupDirection::Horizontal)
                    .size(ControlSize::Lg)
                    .on_change(Batch2Msg::Radio),
                )
                .child(
                    RadioGroup::new(
                        "排序",
                        Some(1_u8),
                        [
                            RadioOption::new(1_u8, "升序"),
                            RadioOption::new(2_u8, "降序"),
                        ],
                    )
                    .error(Some("请重新选择".to_owned()))
                    .direction(RadioGroupDirection::Vertical)
                    .on_change(Batch2Msg::Radio),
                ),
        )
        .into()
}

#[test]
fn batch2_samples_compile_and_validate() {
    let state = Batch2State::new();
    state.to.set_text("a@example.com");
    state.body.set_text("第一行\n\n第二行");
    let view: Element<Batch2Msg> = batch2_view(&state, false, None);
    view.validate()
        .expect("批 2 样例（无选中/未勾选）必须通过静态校验");
    let view: Element<Batch2Msg> = batch2_view(&state, true, Some(1));
    view.validate()
        .expect("批 2 样例（选中/勾选/混合/无效/错误）必须通过静态校验");
}

/// 校验批 2 组件作者错误并返回可读诊断文本（组件只实现 Into<Element<M>>，不是 From）。
fn batch2_error<T: Into<Element<()>>>(value: T) -> String {
    value
        .into()
        .validate()
        .expect_err("作者错误必须失败")
        .message()
        .to_owned()
}

#[test]
fn batch2_error_table_author_errors_are_readable() {
    // 字段标签：空/仅空白是静态校验错误（契约错误表原文；TextArea 沿用同一格式）。
    assert_eq!(
        batch2_error(TextField::<()>::new("", TextInputState::single_line())),
        "TextField 缺少标签（可访问名称来源）"
    );
    assert_eq!(
        batch2_error(TextField::<()>::new("   ", TextInputState::single_line())),
        "TextField 缺少标签（可访问名称来源）"
    );
    assert_eq!(
        batch2_error(TextArea::<()>::new("", TextInputState::multiline())),
        "TextArea 缺少标签（可访问名称来源）"
    );
    // 句柄形状不匹配：TextField 需单行，TextArea 需多行（契约错误表原文/同格式诊断）。
    assert_eq!(
        batch2_error(TextField::<()>::new(
            "单行字段",
            TextInputState::multiline()
        )),
        "TextField 需要 TextInputState::single_line()，收到多行状态"
    );
    assert_eq!(
        batch2_error(TextArea::<()>::new(
            "多行字段",
            TextInputState::single_line()
        )),
        "TextArea 需要 TextInputState::multiline()，收到单行状态"
    );
    // Checkbox/Switch 标签：可见文本与可访问名称来源；空/仅空白静态诊断。
    assert_eq!(
        batch2_error(Checkbox::<()>::new(" ")),
        "Checkbox 缺少标签（可访问名称来源）"
    );
    assert_eq!(
        batch2_error(Switch::<()>::new("")),
        "Switch 缺少标签（可访问名称来源）"
    );
    // RadioGroup：空标签、缺选项、空选项标签、重复值（V 只有 Clone+PartialEq，重复诊断用序号而非 Debug）。
    assert_eq!(
        batch2_error(RadioGroup::<u8, ()>::new(
            "",
            None,
            [RadioOption::new(1_u8, "一")]
        )),
        "RadioGroup 缺少标签（可访问名称来源）"
    );
    assert_eq!(
        batch2_error(RadioGroup::<u8, ()>::new(
            "组",
            None::<u8>,
            Vec::<RadioOption<u8>>::new()
        )),
        "RadioGroup 缺少选项"
    );
    assert_eq!(
        batch2_error(RadioGroup::<u8, ()>::new(
            "组",
            None::<u8>,
            [RadioOption::new(1_u8, " ")]
        )),
        "RadioGroup 选项标签不能为空（可访问名称来源）"
    );
    assert_eq!(
        batch2_error(RadioGroup::<u8, ()>::new(
            "组",
            None::<u8>,
            [
                RadioOption::new(1_u8, "甲"),
                RadioOption::new(2_u8, "乙"),
                RadioOption::new(1_u8, "丙"),
            ]
        )),
        "RadioGroup 选项值重复：第 1 项与第 3 项"
    );
    // 空/空白 error 视为无错误；缺省 on_change 与禁用/只读组合仍合法。
    let state = Batch2State::new();
    let empty_error: Element<()> = TextField::new("空白错误", TextInputState::single_line())
        .error(Some("   ".to_owned()))
        .disabled(true)
        .into();
    empty_error.validate().expect("空白 error 视为无错误");
    let radio_disabled: Element<()> = RadioGroup::new(
        "禁用组",
        None::<u8>,
        [RadioOption::new(1_u8, "一"), RadioOption::new(2_u8, "二")],
    )
    .disabled(true)
    .error(Some("禁用时不显示".to_owned()))
    .into();
    radio_disabled.validate().expect("禁用组件状态合法");
    let text_area: Element<()> = TextArea::new("默认", state.body.clone()).into();
    text_area.validate().expect("TextArea 默认合法");
}
