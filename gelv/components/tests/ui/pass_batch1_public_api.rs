// 批 1 公开组件调用形状（页面只依赖 gelv_components）：文本/图标/表面/分隔/标签/按钮/图标按钮。
use gelv_components::{
    Badge, Button, ControlSize, CrossAxis, Divider, Element, HStack, Icon, IconButton, IconName,
    IconSize, SizeRule, Surface, Text, TextTone, VStack, box_model::FillWeight, tokens,
};

#[derive(Clone)]
enum Msg {
    Send,
    Close,
}

fn main() {
    let view: Element<Msg> = Surface::raised()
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
                        .child(Badge::accent("3 个未读").dot(true))
                        .child(Icon::new(Icon::Info).size(IconSize::Sm).tone(TextTone::Secondary)),
                )
                .child(Divider::horizontal().inset(tokens::SPACE_4))
                .child(
                    HStack::<Msg>::new()
                        .child(
                            Button::primary("发送")
                                .size(ControlSize::Md)
                                .leading_icon(Icon::Check)
                                .trailing_icon(Icon::ChevronDown)
                                .loading(false)
                                .on_press(Msg::Send),
                        )
                        .child(IconButton::new(Icon::Close, "关闭通知").on_press(Msg::Close)),
                ),
        )
        .into();
    assert!(view.validate().is_ok());
    let name: IconName = Icon::Close;
    assert_eq!(name.name(), "close");
}
