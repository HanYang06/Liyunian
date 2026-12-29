//! `component_api_samples` 的 `batch2` 部分（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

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
