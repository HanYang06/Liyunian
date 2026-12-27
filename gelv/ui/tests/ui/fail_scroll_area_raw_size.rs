// 传裸数字宽高：应报类型不符（期望 SizeRule）。
use gelv_ui::{Box, ScrollArea, ScrollState};

fn main() {
    let state = ScrollState::new();
    let _ = ScrollArea::new(state).width(120.0).child(Box::new());
}
