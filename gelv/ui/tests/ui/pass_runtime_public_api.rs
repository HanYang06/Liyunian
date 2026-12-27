// 只用公开入口构造 ViewHost、克隆 MessageSender 并 send 的调用形状必须能编译。
#![allow(dead_code)]
use std::sync::Arc;

use gelv_ui::motion::ReducedMotion;
use gelv_ui::{Box, Element, ManualClock, MessageSender, Theme, ViewHost};

#[derive(Clone)]
enum Msg {
    Inc,
    Dec,
}

fn check_sender(sender: &MessageSender<Msg>) {
    let clone = sender.clone();
    clone.send(Msg::Inc);
    sender.send(Msg::Dec);
}

fn build(theme: Theme) -> ViewHost<u32, Msg> {
    ViewHost::new(
        theme,
        0_u32,
        |state: &u32| {
            let _ = state;
            Element::<Msg>::from(Box::new())
        },
        |state: &mut u32, message: Msg, sender: &MessageSender<Msg>| {
            match message {
                Msg::Inc => *state += 1,
                Msg::Dec => *state = state.saturating_sub(1),
            }
            if *state > 10 {
                sender.send(Msg::Dec);
            }
        },
    )
    .with_app_scale(1.0)
    .with_reduced_motion(ReducedMotion::Full)
    .with_clock(Arc::new(ManualClock::new()))
}

fn main() {
    let _ = build;
    let _ = check_sender;
}
