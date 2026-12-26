//! 文本输入与 IME 通路的无头探针。
//!
//! 用 iced_test::Simulator 直接向内置 text_input 发送输入法事件、键盘事件与鼠标点击，
//! 收集 on_input 消息。iced_winit 的窗口壳负责把 preedit 画在光标处（见 window.rs 的
//! Preedit 覆盖层），而 Simulator 不经过 iced_winit，所以这里只验证消息层语义。

use std::path::PathBuf;

use iced::advanced::widget::Id;
use iced::keyboard::key::{self, Named};
use iced::keyboard::{Key, Modifiers};
use iced::widget::{container, text_input};
use iced::{Element, Event, Font, Length, Pixels, Settings, Size};
use iced_test::simulator::Simulator;

use iced_precheck::ProbeMessage;

fn settings() -> Settings {
    Settings {
        default_font: Font::with_name(iced_precheck::DEFAULT_FONT),
        default_text_size: Pixels(16.0),
        ..Settings::default()
    }
}

fn view(value: &'static str) -> Element<'static, ProbeMessage> {
    container(
        text_input("请输入", value)
            .id("field")
            .on_input(ProbeMessage::Input)
            .on_submit(ProbeMessage::Submit),
    )
    .padding(20)
    .width(Length::Fixed(380.0))
    .into()
}

fn simulator(value: &'static str) -> Simulator<'static, ProbeMessage> {
    Simulator::with_size(settings(), Size::new(420.0, 100.0), view(value))
}

fn key_event(key: Key, modifiers: Modifiers, text: Option<&'static str>) -> Event {
    Event::Keyboard(iced::keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: iced::keyboard::Location::Standard,
        modifiers,
        repeat: false,
        text: text.map(Into::into),
    })
}

fn modifiers_event(modifiers: Modifiers) -> Event {
    Event::Keyboard(iced::keyboard::Event::ModifiersChanged(modifiers))
}

fn ime_opened() -> Event {
    Event::InputMethod(iced::advanced::input_method::Event::Opened)
}

fn ime_preedit(text: &str, selection: Option<std::ops::Range<usize>>) -> Event {
    Event::InputMethod(iced::advanced::input_method::Event::Preedit(
        text.to_owned(),
        selection,
    ))
}

fn ime_commit(text: &str) -> Event {
    Event::InputMethod(iced::advanced::input_method::Event::Commit(text.to_owned()))
}

fn ime_closed() -> Event {
    Event::InputMethod(iced::advanced::input_method::Event::Closed)
}

#[test]
fn ime_preedit_commit_and_cancel() {
    let mut ui = simulator("");
    ui.click(Id::from("field")).expect("聚焦输入框");

    // 组字过程中只发 Preedit：不应产生 on_input。
    ui.simulate([ime_opened(), ime_preedit("ni hao", Some(0..2))]);
    let preedit_messages: Vec<ProbeMessage> = {
        // Simulator 的 into_messages 会消费自身，这里用一个独立模拟器验证“只要 preedit 不发消息”。
        let mut probe = simulator("");
        probe.click(Id::from("field")).expect("聚焦输入框");
        probe.simulate([ime_opened(), ime_preedit("ni hao", Some(0..2))]);
        probe.into_messages().collect()
    };
    assert!(preedit_messages.is_empty(), "preedit 不应产生 on_input");

    // winit 在 Commit 之前通常先发一个空 preedit；提交应当只发一次完整文本。
    ui.simulate([ime_preedit("", None), ime_commit("你好")]);
    let messages: Vec<ProbeMessage> = ui.into_messages().collect();
    assert_eq!(
        messages,
        vec![ProbeMessage::Input("你好".to_owned())],
        "提交应当只发一次完整文本，preedit 不写入已提交缓冲区"
    );

    // 取消组字：Closed 丢弃 preedit，不产生 on_input。
    let mut ui = simulator("");
    ui.click(Id::from("field")).expect("聚焦输入框");
    ui.simulate([ime_opened(), ime_preedit("ni", None), ime_closed()]);
    let messages: Vec<ProbeMessage> = ui.into_messages().collect();
    assert!(messages.is_empty(), "取消组字不应发 on_input: {messages:?}");

    let report = serde_json::json!({
        "preedit_only_messages": [],
        "commit_messages": ["Input(\"你好\")"],
        "cancel_messages": [],
        "note": "headless Simulator 不包含 iced_winit 的 shell preedit 覆盖层；真实窗口里 preedit 由 iced_winit/src/window.rs 的 Preedit 画在光标处",
    });
    iced_precheck::harness::write_json(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../evidence/logs/ime.json"),
        &report,
    )
    .unwrap();
}

#[test]
fn grapheme_editing_and_selection() {
    // 1) 删除整个 ZWJ 家庭 emoji，不拆开用户感知字符。
    let mut ui = simulator("👨‍👩‍👧");
    ui.click(Id::from("field")).expect("聚焦");
    ui.simulate([key_event(Key::Named(Named::End), Modifiers::empty(), None)]);
    ui.simulate([key_event(
        Key::Named(Named::Backspace),
        Modifiers::empty(),
        None,
    )]);
    let messages: Vec<ProbeMessage> = ui.into_messages().collect();
    assert_eq!(messages, vec![ProbeMessage::Input(String::new())]);

    // 2) 组合音标 e + U+0301 是一个 grapheme；第一次退格只删后面的 x。
    let mut ui = simulator("e\u{0301}x");
    ui.click(Id::from("field")).expect("聚焦");
    ui.simulate([key_event(Key::Named(Named::End), Modifiers::empty(), None)]);
    ui.simulate([key_event(
        Key::Named(Named::Backspace),
        Modifiers::empty(),
        None,
    )]);
    let messages: Vec<ProbeMessage> = ui.into_messages().collect();
    assert_eq!(messages, vec![ProbeMessage::Input("e\u{0301}".to_owned())]);

    // 3) Shift+Left 两次形成选区，退格删除选区内容。
    let mut ui = simulator("abcdef");
    ui.click(Id::from("field")).expect("聚焦");
    ui.simulate([
        key_event(Key::Named(Named::End), Modifiers::empty(), None),
        modifiers_event(Modifiers::SHIFT),
        key_event(Key::Named(Named::ArrowLeft), Modifiers::SHIFT, None),
        key_event(Key::Named(Named::ArrowLeft), Modifiers::SHIFT, None),
        modifiers_event(Modifiers::empty()),
        key_event(Key::Named(Named::Backspace), Modifiers::empty(), None),
    ]);
    let messages: Vec<ProbeMessage> = ui.into_messages().collect();
    assert_eq!(messages, vec![ProbeMessage::Input("abcd".to_owned())]);

    // 4) Ctrl+A 全选后键入一个字符：替换整个选区。
    let mut ui = simulator("abcdef");
    ui.click(Id::from("field")).expect("聚焦");
    ui.simulate([
        modifiers_event(Modifiers::COMMAND),
        key_event(Key::Character("a".into()), Modifiers::COMMAND, None),
        modifiers_event(Modifiers::empty()),
        key_event(Key::Character("z".into()), Modifiers::empty(), Some("z")),
    ]);
    let messages: Vec<ProbeMessage> = ui.into_messages().collect();
    assert_eq!(messages, vec![ProbeMessage::Input("z".to_owned())]);

    let report = serde_json::json!({
        "grapheme_zwj_backspace": "Input(\"\")",
        "combining_mark_backspace": "Input(\"e\\u{0301}\")",
        "shift_left_selection_backspace": "Input(\"abcd\")",
        "ctrl_a_then_type": "Input(\"z\")",
    });
    iced_precheck::harness::write_json(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../evidence/logs/grapheme-selection.json"),
        &report,
    )
    .unwrap();
}

#[test]
fn undo_redo_absent_in_builtin_text_input() {
    let mut ui = simulator("abc");
    ui.click(Id::from("field")).expect("聚焦");
    ui.simulate([
        key_event(Key::Named(Named::End), Modifiers::empty(), None),
        key_event(Key::Character("d".into()), Modifiers::empty(), Some("d")),
        modifiers_event(Modifiers::COMMAND),
        key_event(Key::Character("z".into()), Modifiers::COMMAND, None),
        key_event(Key::Character("y".into()), Modifiers::COMMAND, None),
        modifiers_event(Modifiers::empty()),
        key_event(
            Key::Character("z".into()),
            Modifiers::COMMAND | Modifiers::SHIFT,
            None,
        ),
    ]);
    let messages: Vec<ProbeMessage> = ui.into_messages().collect();
    // Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z 都不产生消息：iced 0.14 内置 text_input 没有撤销/重做历史。
    assert_eq!(messages, vec![ProbeMessage::Input("abcd".to_owned())]);

    let report = serde_json::json!({
        "messages": ["Input(\"abcd\")"],
        "ctrl_z": "无效果",
        "ctrl_y": "无效果",
        "ctrl_shift_z": "无效果",
    });
    iced_precheck::harness::write_json(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../evidence/logs/undo-redo.json"),
        &report,
    )
    .unwrap();
}
