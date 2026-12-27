// update 回调返回非 () 值必须不能编译（update 只修改状态、消息经 MessageSender 入队）。
use gelv_ui::{Box, Element, MessageSender, Theme, ViewHost};

#[derive(Clone)]
enum Msg {
    Inc,
}

fn build(theme: Theme) -> ViewHost<u32, Msg> {
    ViewHost::new(
        theme,
        0_u32,
        |_: &u32| Element::<Msg>::from(Box::new()),
        |_: &mut u32, _: Msg, _: &MessageSender<Msg>| -> bool { true },
    )
}

fn main() {
    let _ = build;
}
