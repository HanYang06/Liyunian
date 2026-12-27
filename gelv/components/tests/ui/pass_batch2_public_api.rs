// 批 2 公开组件调用形状（页面只依赖 gelv_components）：字段 + 文本输入 + 复选/开关/单选组。
use gelv_components::{
    Checkbox, ControlSize, CrossAxis, Element, Icon, RadioGroup, RadioGroupDirection, RadioOption,
    SizeRule, Surface, Switch, Text, TextArea, TextAreaHeight, TextField, TextInputState, TextTone,
    VStack, box_model::FillWeight, tokens,
};

#[derive(Clone)]
enum Msg {
    Draft,
    Send,
    Check(bool),
    AutoSave(bool),
    Digest(u8),
}

fn main() {
    let to = TextInputState::single_line();
    let body = TextInputState::multiline();
    let view: Element<Msg> = Surface::flat()
        .padding(tokens::SPACE_4)
        .child(
            VStack::<Msg>::new()
                .gap(tokens::SPACE_4)
                .width(SizeRule::fill(FillWeight::ONE))
                .child(
                    TextField::new("收件人", to.clone())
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
                        .on_change(Msg::Draft)
                        .on_submit(Msg::Send),
                )
                .child(
                    TextArea::new("正文", body.clone())
                        .height(TextAreaHeight::auto_grow(6, 14))
                        .description("支持多段文本")
                        .required(true)
                        .on_change(Msg::Draft),
                )
                .child(
                    Checkbox::new("接收通知")
                        .checked(true)
                        .indeterminate(false)
                        .size(ControlSize::Md)
                        .on_change(Msg::Check),
                )
                .child(
                    Switch::new("自动保存")
                        .checked(false)
                        .size(ControlSize::Sm)
                        .on_change(Msg::AutoSave),
                )
                .child(
                    RadioGroup::new(
                        "摘要频率",
                        Some(1_u8),
                        [
                            RadioOption::new(1_u8, "每天"),
                            RadioOption::new(2_u8, "每周").disabled(true),
                        ],
                    )
                    .direction(RadioGroupDirection::Horizontal)
                    .description("选择摘要发送频率")
                    .required(true)
                    .size(ControlSize::Lg)
                    .on_change(Msg::Digest),
                )
                .child(Text::caption("设置").tone(TextTone::Secondary)),
        )
        .into();
    assert!(view.validate().is_ok());
    let _ = CrossAxis::Center;
}
