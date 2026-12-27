//! 浮层内容收尾真实窗口测试（文本输入）：Modal 内容里的文本输入初始聚焦/键入/提交/指针聚焦/重建保留，
//! Tab/Shift+Tab 在 Modal 焦点陷阱内与内容按钮协作，on_change/on_submit/on_focus/on_blur 消息与
//! Dismiss(Escape) 关闭归还；并且验证内容元素几何经 ViewGeometry::overlays 读回（元素树身份路径）。
//! 一个测试二进制只启动一次 GPUI 应用。

#![allow(
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::items_after_statements,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{Color, CssAdapter, KvAdapter, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::geometry::Rect;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::overlays::DismissReason;
use gelv_ui::semantics::Role;
use gelv_ui::testing::{self, ViewCapture, ViewSession};
use gelv_ui::{
    Box, Element, HStack, InteractionState, ManualClock, MessageSender, Modal, Pressable, SizeRule,
    TextInput, TextInputState, Theme, UiScale, VStack, tokens,
};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn theme() -> Theme {
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir(repo_root().join("themes"), &adapter);
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

fn overlay_rect(capture: &ViewCapture, path: &str) -> Option<Rect> {
    capture
        .geometry
        .overlays()
        .iter()
        .find(|overlay| overlay.path == path)
        .map(|overlay| overlay.rect)
}

#[derive(Clone)]
struct State {
    modal_open: bool,
    input: TextInputState,
    log: Vec<String>,
}

impl State {
    fn new() -> Self {
        Self {
            modal_open: false,
            input: TextInputState::single_line(),
            log: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    OpenModal(bool),
    Dismiss(DismissReason),
    Change,
    Submit,
    Focus,
    Blur,
    Confirm,
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::OpenModal(open) => state.modal_open = open,
        Msg::Dismiss(_reason) => {
            state.modal_open = false;
            state.log.push("dismiss".to_owned());
        }
        Msg::Change => state.log.push("change".to_owned()),
        Msg::Submit => state.log.push("submit".to_owned()),
        Msg::Focus => state.log.push("focus".to_owned()),
        Msg::Blur => state.log.push("blur".to_owned()),
        Msg::Confirm => state.log.push("confirm".to_owned()),
    }
}

fn button(label: &str, background: Token<Color>, message: Msg) -> Pressable<Msg> {
    Pressable::new(move |_state: InteractionState| -> Element<Msg> {
        Element::from(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_9))
                .height(SizeRule::fixed(tokens::SPACE_6))
                .background(background),
        )
    })
    .name(label)
    .role(Role::Button)
    .on_press(message)
}

/// 根 HStack：子 0 出流画布；子 1 16dp 垫盒；子 2 打开按钮（x=16..80，64×24）；子 3 Modal（键 root/3）。
/// Modal 内容 VStack：子 0 固定 96dp 行的文本输入（元素路径 /3/0/0/0）；子 1 确认按钮（/3/0/1）。
fn view(state: &State) -> Element<Msg> {
    let background = Box::new()
        .out_of_flow(tokens::SPACE_0, tokens::SPACE_0)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .background(tokens::BG_CANVAS);
    let spacer = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_5))
        .height(SizeRule::fixed(tokens::SPACE_7));
    let open = button("打开对话框", tokens::BG_SUBTLE, Msg::OpenModal(true));
    let input: Element<Msg> = TextInput::new(state.input.clone())
        .name("名称")
        .placeholder("名称")
        .on_change(Msg::Change)
        .on_submit(Msg::Submit)
        .on_focus(Msg::Focus)
        .on_blur(Msg::Blur)
        .into();
    let input_row = HStack::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .child(input);
    let confirm = button("确认", tokens::ACCENT_DEFAULT, Msg::Confirm);
    let content = VStack::new()
        .gap(tokens::SPACE_2)
        .child(input_row)
        .child(confirm);
    let modal = Modal::<Msg>::new("重命名", content)
        .open(state.modal_open)
        .dismiss_on_escape(true)
        .dismiss_on_outside_press(false)
        .on_open_change(Msg::OpenModal)
        .on_dismiss(Msg::Dismiss);
    Element::from(
        HStack::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(background)
            .child(spacer)
            .child(open)
            .child(modal),
    )
}

#[test]
fn content_text_input_focus_typing_submit_pointer_and_trap_cycle() {
    let mut session = ViewSession::new(
        theme(),
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::new(ManualClock::new()),
        State::new(),
        view,
        update,
    )
    .expect("ViewSession 应能打开真实窗口并稳定首帧");
    let initial = session.capture().expect("初始捕获");
    assert!(initial.geometry.overlays().is_empty(), "初始无浮层");

    // 点击打开按钮（x=16..80, y=0..24）→ Modal 打开；推进入场并稳定后续帧。
    session
        .run_script(&testing::InputScript::new().click(48.0, 12.0))
        .expect("点击打开按钮");
    let _ = session.capture().expect("打开帧");
    session
        .advance_clock(Duration::from_millis(200))
        .expect("推进入场/焦点消息");
    let _ = session.capture().expect("稳定帧");
    let shown = session.capture().expect("Modal 显示捕获");
    let modal_rect = overlay_rect(&shown, "root/3").expect("Modal 宿主条目");
    let input_rect = overlay_rect(&shown, "/3/0/0/0").expect("内容文本输入几何读回（元素路径）");
    let confirm_rect = overlay_rect(&shown, "/3/0/1").expect("内容确认按钮几何读回");
    assert!(
        input_rect.origin.x >= modal_rect.origin.x
            && input_rect.origin.y >= modal_rect.origin.y
            && confirm_rect.origin.y > input_rect.origin.y,
        "内容元素几何落在 Modal 矩形内且按内容布局顺序：modal={modal_rect:?} input={input_rect:?} confirm={confirm_rect:?}"
    );
    assert!(
        input_rect.size.width > 0.0 && input_rect.size.height > 0.0,
        "内容文本输入有正面积"
    );
    assert_eq!(
        session.state().log.first().map(String::as_str),
        Some("focus"),
        "Modal 初始焦点进入内容文本输入并触发 on_focus：{:?}",
        session.state().log
    );

    // 键入 "ab"：on_change 两次、文本保留。
    session
        .run_script(&testing::InputScript::new().key("a").key("b"))
        .expect("键入字符");
    assert_eq!(session.state().input.text(), "ab");
    assert_eq!(
        session
            .state()
            .log
            .iter()
            .filter(|line| *line == "change")
            .count(),
        2,
        "每个字符一次 on_change：{:?}",
        session.state().log
    );
    // 单行 Enter 提交：on_submit，文本不变。
    session
        .run_script(&testing::InputScript::new().key("enter"))
        .expect("Enter 提交");
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("submit"),
        "单行 Enter on_submit：{:?}",
        session.state().log
    );
    assert_eq!(session.state().input.text(), "ab", "提交不改已提交文本");

    // Tab 离开文本输入（on_blur）到内容确认按钮（Modal 焦点陷阱内）→ Enter 激活确认。
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 到确认按钮");
    assert!(
        session.state().log.iter().any(|line| line == "blur"),
        "Tab 离开内容文本输入触发 on_blur：{:?}",
        session.state().log
    );
    session
        .run_script(&testing::InputScript::new().key("enter"))
        .expect("Enter 激活内容确认按钮");
    assert!(
        session.state().log.iter().any(|line| line == "confirm"),
        "内容按钮键盘激活消息：{:?}",
        session.state().log
    );
    let after_confirm = session.capture().expect("确认后捕获");
    assert!(
        overlay_rect(&after_confirm, "root/3").is_some(),
        "确认后 Modal 保持打开"
    );
    assert_eq!(session.state().input.text(), "ab", "页面重建后文本保留");

    // Shift+Tab 回到文本输入（on_focus）→ 再键入 "c" → 重建后文本 "abc"。
    session
        .run_script(&testing::InputScript::new().key("shift-tab"))
        .expect("Shift+Tab 回文本输入");
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("focus"),
        "Shift+Tab 在 Modal 陷阱内回到文本输入：{:?}",
        session.state().log
    );
    session
        .run_script(&testing::InputScript::new().key("c"))
        .expect("重建后继续键入");
    assert_eq!(
        session.state().input.text(),
        "abc",
        "重建保持句柄/文本并继续编辑"
    );

    // 指针路径：Tab 到确认按钮后点击内容文本输入中心 → 聚焦（on_focus），再键入 "d"。
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 到确认按钮");
    let click_x = input_rect.origin.x + input_rect.size.width / 2.0;
    let click_y = input_rect.origin.y + input_rect.size.height / 2.0;
    session
        .run_script(&testing::InputScript::new().click(click_x, click_y))
        .expect("点击内容文本输入");
    assert_eq!(
        session.state().log.last().map(String::as_str),
        Some("focus"),
        "指针点击内容文本输入聚焦：{:?}",
        session.state().log
    );
    session
        .run_script(&testing::InputScript::new().key("d"))
        .expect("点击后键入");
    assert_eq!(session.state().input.text(), "abcd");

    // Esc：Tab 到确认按钮（焦点在 Modal 陷阱内）→ KeyDispatcher DismissOverlay(Escape) → 唯一关闭消息。
    session
        .run_script(&testing::InputScript::new().key("tab"))
        .expect("Tab 到确认按钮");
    session
        .run_script(&testing::InputScript::new().key("escape"))
        .expect("Esc 关闭 Modal");
    assert!(!session.state().modal_open, "Esc 后父层关闭 Modal");
    assert_eq!(
        session
            .state()
            .log
            .iter()
            .filter(|line| *line == "dismiss")
            .count(),
        1,
        "Modal 关闭消息唯一：{:?}",
        session.state().log
    );
    session
        .advance_clock(Duration::from_millis(300))
        .expect("推进 Modal 退场");
    let closed = session.capture().expect("关闭后捕获");
    assert!(
        closed.geometry.overlays().is_empty(),
        "退场后无浮层区域残留：{:?}",
        closed
            .geometry
            .overlays()
            .iter()
            .map(|overlay| overlay.path.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        session.state().input.text(),
        "abcd",
        "关闭后文本仍保留在页面句柄"
    );
}
