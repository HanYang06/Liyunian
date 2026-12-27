// 批 2 输入组件不接受裸颜色/裸尺寸/裸圆角/裸 padding/裸行数或不存在样式入口。
use gelv_components::{
    Checkbox, ControlSize, RadioGroup, RadioOption, Switch, TextArea, TextAreaHeight, TextField,
    TextInputState,
};

fn main() {
    let _ = Checkbox::<()>::new("同意").background("#fff");
    let _ = Checkbox::<()>::new("同意").size(14.0);
    let _ = Checkbox::<()>::new("同意").padding(8.0);
    let _ = Checkbox::<()>::new("同意").round();
    let _ = Switch::<()>::new("自动保存").background("#fff");
    let _ = Switch::<()>::new("自动保存").size(16.0);
    let _ = TextField::<()>::new("收件人", TextInputState::single_line()).background("#fff");
    let _ = TextField::<()>::new("收件人", TextInputState::single_line())
        .size(ControlSize::Md)
        .radius(4.0);
    let _ = TextField::<()>::new("收件人", TextInputState::single_line()).on_click(());
    let _ = TextArea::<()>::new("正文", TextInputState::multiline()).height(3);
    let _ = TextArea::<()>::new("正文", TextInputState::multiline()).padding(8.0);
    let _ = RadioGroup::<u8, ()>::new("频率", None, [RadioOption::new(1_u8, "每天")])
        .background("#fff");
    let _ = RadioGroup::<u8, ()>::new("频率", None, [RadioOption::new(1_u8, "每天")])
        .gap(8.0);
    let _ = TextAreaHeight::rows(3).padding(4.0);
}
