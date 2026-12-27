// TextInput 只接受语义角色/tone、占位文本、结构布尔与无载荷消息；
// 裸字号、裸颜色、裸背景、裸字体、裸内边距与裸长度限制都必须不能编译（方法不存在）。
use gelv_ui::{TextInput, TextInputState, tokens};

fn main() {
    let state = TextInputState::single_line();
    let _ = TextInput::<()>::new(state.clone()).font_size(14.0);
    let _ = TextInput::<()>::new(state.clone()).text_color("#ff0000");
    let _ = TextInput::<()>::new(state.clone()).background(tokens::BG_SURFACE);
    let _ = TextInput::<()>::new(state.clone()).font_family("Inter");
    let _ = TextInput::<()>::new(state.clone()).padding(tokens::SPACE_4);
    let _ = TextInput::<()>::new(state).max_length(10);
}
