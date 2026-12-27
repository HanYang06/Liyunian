// 非 Clone 消息类型不能作为 ScrollArea 的消息（契约 M: Clone + 'static）。
use gelv_ui::{Box, ScrollArea, ScrollState};

struct NotClone;

fn main() {
    let state = ScrollState::new();
    let _ = ScrollArea::new(state).on_scroll(NotClone).child(Box::new());
}
