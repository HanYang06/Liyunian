//! 真实窗口探针：用于 IME 人工验证、UIA 冒烟与平台剪贴板自检。
//!
//! 用法：
//!   cargo run -p iced-precheck --bin iced-precheck -- --page forms
//!   cargo run -p iced-precheck --bin iced-precheck -- --page virtual-list
//!   cargo run -p iced-precheck --bin iced-precheck -- --clipboard-selftest
//!
//! 窗口标题固定为 iced precheck，UIA 探测脚本按进程号定位窗口。

use std::io::Write as _;
use std::time::Duration;

use iced::advanced::text::Shaping;
use iced::widget::{button, column, container, text, text_input};
use iced::{Element, Font, Length, Settings, Size, Task, Theme, window};

use iced_precheck::ProbeMessage;
use iced_precheck::pages::{self, CANVAS, INK, Page};

struct State {
    page: Page,
    offset: f32,
    content: String,
    clipboard_selftest: bool,
    read_requested: bool,
}

fn parse_args() -> (Page, bool) {
    let mut page = Page::Forms;
    let mut clipboard_selftest = false;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--page" => {
                let name = arguments.next().unwrap_or_default();
                page = Page::ALL
                    .into_iter()
                    .find(|candidate| candidate.name() == name)
                    .unwrap_or(Page::Forms);
            }
            "--clipboard-selftest" => clipboard_selftest = true,
            _ => {}
        }
    }
    (page, clipboard_selftest)
}

fn boot() -> (State, Task<ProbeMessage>) {
    let (page, clipboard_selftest) = parse_args();
    let state = State {
        page,
        offset: 0.0,
        content: String::new(),
        clipboard_selftest,
        read_requested: false,
    };

    let task = if clipboard_selftest {
        // 写入一个固定串，等 600ms 让平台剪贴板落地，再触发读回并比对。
        Task::batch([
            iced::clipboard::write::<ProbeMessage>("Liyunian-iced-preclip".to_owned()),
            Task::future(async {
                std::thread::sleep(Duration::from_millis(600));
            })
            .map(|()| ProbeMessage::RequestClipboardRead),
        ])
    } else {
        Task::none()
    };

    (state, task)
}

fn update(state: &mut State, message: ProbeMessage) -> Task<ProbeMessage> {
    match message {
        ProbeMessage::Input(value) => {
            state.content = value;
            Task::none()
        }
        ProbeMessage::Paste(value) => {
            state.content = value;
            Task::none()
        }
        ProbeMessage::Submit => {
            println!("SUBMIT: {}", state.content);
            let _ = std::io::stdout().flush();
            Task::none()
        }
        ProbeMessage::Pressed => {
            println!("PRESSED: {}", state.content);
            let _ = std::io::stdout().flush();
            Task::none()
        }
        ProbeMessage::Scrolled(offset) => {
            state.offset = offset;
            if state.page == Page::VirtualList {
                // 供 scripts/scroll-probe.ps1 观察：Scrollable::on_scroll 是否把真实滚轮偏移送进应用状态。
                println!("SCROLL: {offset}");
                let _ = std::io::stdout().flush();
            }
            Task::none()
        }
        ProbeMessage::RequestClipboardRead => {
            if state.clipboard_selftest && !state.read_requested {
                state.read_requested = true;
                return iced::clipboard::read().map(ProbeMessage::ClipboardRead);
            }
            Task::none()
        }
        ProbeMessage::ClipboardRead(value) => {
            println!("CLIPBOARD_READ: {value:?}");
            let _ = std::io::stdout().flush();
            if state.clipboard_selftest {
                let ok = value.as_deref() == Some("Liyunian-iced-preclip");
                println!("CLIPBOARD_SELFTEST: {}", if ok { "PASS" } else { "FAIL" });
                let _ = std::io::stdout().flush();
                std::process::exit(if ok { 0 } else { 2 });
            }
            Task::none()
        }
    }
}

fn forms_view(state: &State) -> Element<'_, ProbeMessage> {
    container(
        column![
            text("设置 · 表单（iced 预检）")
                .size(20)
                .shaping(Shaping::Advanced),
            text_input("请输入名称", &state.content)
                .id("name-input")
                .on_input(ProbeMessage::Input)
                .on_submit(ProbeMessage::Submit),
            button(text("保存").shaping(Shaping::Advanced)).on_press(ProbeMessage::Pressed),
            text(format!(
                "当前内容：{} 个字符（在窗口里试着用微软拼音组字、退格、取消与提交）",
                state.content.chars().count()
            ))
            .size(13)
            .shaping(Shaping::Advanced),
            text("复制粘贴：焦点在输入框时 Ctrl+C / Ctrl+V / Ctrl+X。")
                .size(13)
                .shaping(Shaping::Advanced),
        ]
        .spacing(12.0)
        .width(Length::Fixed(420.0)),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(20)
    .style(|_| container::Style {
        background: Some(CANVAS.into()),
        text_color: Some(INK),
        ..Default::default()
    })
    .into()
}

fn view(state: &State) -> Element<'_, ProbeMessage> {
    match state.page {
        Page::Forms => forms_view(state),
        page => pages::view(page, state.offset),
    }
}

fn main() -> iced::Result {
    iced::application(boot, update, view)
        .title("iced precheck")
        .theme(|_: &State| Theme::Light)
        .window(window::Settings {
            size: Size::new(780.0, 640.0),
            ..window::Settings::default()
        })
        .settings(Settings {
            default_font: Font::with_name(iced_precheck::DEFAULT_FONT),
            default_text_size: iced::Pixels(16.0),
            ..Settings::default()
        })
        .run()
}
