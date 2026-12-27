//! 文本输入运行时挂接真实窗口测试（`ViewSession`）：TextInput 挂载/渲染（文本+占位+光标+选区）、键入/编辑/选区、
//! 只读/禁用、单行提交 vs 多行换行、指针点选/拖动、复制粘贴、焦点 on_focus/on_blur 消息。
//! 一个测试二进制只启动一次 GPUI 应用：全部场景在同一 `ViewSession` 内按模式切换复用同一窗口。

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::float_cmp,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::sync::Arc;

use gelv_token::{Color, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::Role;
use gelv_ui::testing::{CapturedImage, InputScript, ViewSession};
use gelv_ui::{
    Box, Element, HStack, ManualClock, MessageSender, Pressable, SizeRule, TextInput,
    TextInputState, Theme, UiScale, VStack, tokens,
};

fn repo_root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn theme() -> Theme {
    let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
    let bundle = gelv_theme::ThemeBundle::from_theme_dir(repo_root().join("themes"), &adapter);
    Theme::prepare(&bundle, gelv_theme::ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

fn rgb_of(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

/// 把半透明 token 以 sRGB 编码值 source-over 叠在给定底色上的期望像素。
fn blend(theme: &Theme, under: [u8; 3], token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let alpha = color.a();
    let channel = |value: u8, over: f64| {
        (f64::from(value) * (1.0 - alpha) + over * 255.0 * alpha)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [
        channel(under[0], color.r()),
        channel(under[1], color.g()),
        channel(under[2], color.b()),
    ]
}

fn rgb_close(actual: [u8; 3], expected: [u8; 3], tolerance: u8, context: &str) {
    let delta = actual
        .iter()
        .zip(expected.iter())
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0);
    assert!(
        delta <= tolerance,
        "{context}: 实际 {actual:?} 期望 {expected:?}（容差 {tolerance}，差 {delta}）"
    );
}

/// 捕获图像按 dp 取像素（`UiScale::ONE`：有效缩放 1.0，捕获像素 = dp）。
fn pixel(image: &CapturedImage, x_dp: f64, y_dp: f64) -> [u8; 3] {
    let x = x_dp.round().max(0.0) as u32;
    let y = y_dp.round().max(0.0) as u32;
    let value = image.pixel(x, y).expect("像素坐标落在图像内");
    [value[0], value[1], value[2]]
}

/// 统计给定 dp 矩形内与背景差异明显的像素数（文本字形墨迹）。
fn ink_count_area(
    image: &CapturedImage,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    background: [u8; 3],
    threshold: u8,
) -> usize {
    let mut count = 0usize;
    let mut y = y0.round().max(0.0) as u32;
    let y_end = y1.round() as u32;
    while y <= y_end {
        let mut x = x0.round().max(0.0) as u32;
        let x_end = x1.round() as u32;
        while x <= x_end {
            if let Some(value) = image.pixel(x, y) {
                let delta = (0..3)
                    .map(|index| value[index].abs_diff(background[index]))
                    .max()
                    .unwrap_or(0);
                if delta > threshold {
                    count += 1;
                }
            }
            x += 1;
        }
        y += 1;
    }
    count
}

/// 统计两幅图在给定 dp 矩形内差异明显的帧间像素数。
fn differing_area(
    left: &CapturedImage,
    right: &CapturedImage,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
) -> usize {
    let mut count = 0usize;
    let mut y = y0.round().max(0.0) as u32;
    let y_end = y1.round() as u32;
    while y <= y_end {
        let mut x = x0.round().max(0.0) as u32;
        let x_end = x1.round() as u32;
        while x <= x_end {
            if let (Some(a), Some(b)) = (left.pixel(x, y), right.pixel(x, y)) {
                let delta = (0..3)
                    .map(|index| a[index].abs_diff(b[index]))
                    .max()
                    .unwrap_or(0);
                if delta > 30 {
                    count += 1;
                }
            }
            x += 1;
        }
        y += 1;
    }
    count
}

/// 在给定 dp 矩形内查找接近期望颜色的像素（文本/选区/占位渲染探针）。
fn scan_has(
    image: &CapturedImage,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    expected: [u8; 3],
    tol: u8,
) -> bool {
    let mut y = y0.round() as u32;
    let y_end = y1.round() as u32;
    while y <= y_end {
        let mut x = x0.round() as u32;
        let x_end = x1.round() as u32;
        while x <= x_end {
            if let Some(value) = image.pixel(x, y) {
                let delta = (0..3)
                    .map(|index| value[index].abs_diff(expected[index]))
                    .max()
                    .unwrap_or(0);
                if delta <= tol {
                    return true;
                }
            }
            x += 1;
        }
        y += 1;
    }
    false
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Single,
    Multi,
    ReadOnly,
    Disabled,
    WithButton,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Mode(Mode),
    Change,
    Submit,
    Focus,
    Blur,
    Pressed,
    Refresh,
}

#[derive(Clone)]
struct AppState {
    mode: Mode,
    input: TextInputState,
    log: Vec<&'static str>,
}

fn fresh_input(mode: Mode) -> TextInputState {
    let input = if mode == Mode::Multi {
        TextInputState::multiline()
    } else {
        TextInputState::single_line()
    };
    if matches!(mode, Mode::ReadOnly | Mode::Disabled) {
        input.set_text("abc");
    }
    input
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            mode: Mode::Single,
            input: fresh_input(Mode::Single),
            log: Vec::new(),
        }
    }
}

impl AppState {
    fn text(&self) -> String {
        self.input.text()
    }
}

fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Mode(mode) => {
            state.mode = mode;
            state.input = fresh_input(mode);
            state.log.clear();
        }
        Msg::Change => state.log.push("change"),
        Msg::Submit => state.log.push("submit"),
        Msg::Focus => state.log.push("focus"),
        Msg::Blur => state.log.push("blur"),
        Msg::Pressed => state.log.push("pressed"),
        Msg::Refresh => {}
    }
}

/// 左侧 16dp、顶部 40dp 的输入位置（dp）；内容区从 (16, 40) 开始，宽 = 视口宽 − 16dp。
fn spacer(width: Token<gelv_token::Length>, height: Token<gelv_token::Length>) -> Element<Msg> {
    Element::from(
        Box::new()
            .width(SizeRule::fixed(width))
            .height(SizeRule::fixed(height)),
    )
}

fn input_element(state: &AppState) -> Element<Msg> {
    let input: TextInput<Msg> = TextInput::new(state.input.clone())
        .name("输入")
        .placeholder("输入")
        .on_change(Msg::Change)
        .on_submit(Msg::Submit)
        .on_focus(Msg::Focus)
        .on_blur(Msg::Blur);
    match state.mode {
        Mode::ReadOnly => input.read_only(true).into(),
        Mode::Disabled => input.disabled(true).into(),
        _ => input.into(),
    }
}

fn view(state: &AppState) -> Element<Msg> {
    let row = HStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .child(spacer(tokens::SPACE_4, tokens::SPACE_6))
        .child(input_element(state));
    let mut stack = VStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_10)),
        )
        .child(row);
    if state.mode == Mode::WithButton {
        stack = stack.child(
            HStack::new()
                .child(spacer(tokens::SPACE_4, tokens::SPACE_10))
                .child(
                    Pressable::new(|_: gelv_ui::InteractionState| {
                        Element::from(
                            Box::new()
                                .width(SizeRule::fixed(tokens::SPACE_10))
                                .height(SizeRule::fixed(tokens::SPACE_8))
                                .background(tokens::BG_SURFACE),
                        )
                    })
                    .role(Role::Button)
                    .name("go")
                    .on_press(Msg::Pressed),
                ),
        );
    }
    Element::from(stack)
}

fn run(session: &mut ViewSession<AppState, Msg>, script: InputScript) {
    session.run_script(&script).expect("脚本执行成功");
}

fn switch(session: &mut ViewSession<AppState, Msg>, mode: Mode) {
    session.sender().send(Msg::Mode(mode));
    let _ = session.capture().expect("切换模式后捕获");
}

#[test]
fn text_input_mounts_renders_and_round_trips_input_over_real_window() {
    let host_theme = theme();
    let text_primary = rgb_of(&host_theme, tokens::TEXT_PRIMARY);
    let clock = Arc::new(ManualClock::new());
    let mut session = ViewSession::new(
        host_theme.clone(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        AppState::default(),
        view,
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");

    // 布局：左侧 12dp（space.4）、顶部 96dp（space.10）；内容区从 (12, 96) 开始，Body 行高 22dp。
    let content_x = 12.0;
    let content_y = 96.0;
    let mid_y = content_y + 10.0;

    // ===== 1) 初始渲染：占位文字可见；未聚焦无光标 =====
    let initial = session.capture().expect("初始捕获");
    // 背景参考取窗口右下角（输入只占左上区域，右下角必为空白背景）。
    let reference = initial
        .image
        .pixel(initial.image.width() - 8, initial.image.height() - 8)
        .expect("右下角像素存在");
    let background = [reference[0], reference[1], reference[2]];
    let selection_color = blend(&host_theme, background, tokens::SELECTION_BACKGROUND);
    assert!(
        ink_count_area(
            &initial.image,
            content_x,
            content_x + 60.0,
            content_y,
            content_y + 22.0,
            background,
            20,
        ) > 10,
        "空输入显示占位文字（字形墨迹）"
    );
    assert_ne!(
        pixel(&initial.image, content_x, mid_y),
        text_primary,
        "未聚焦不画光标（占位文字为禁用色 tone，不是光标色）"
    );
    assert!(session.state().log.is_empty(), "初始无消息");

    // ===== 2) 点击聚焦：on_focus 消息、光标像素 =====
    run(
        &mut session,
        InputScript::new().click(content_x + 24.0, mid_y),
    );
    let focused = session.capture().expect("聚焦捕获");
    assert_eq!(session.state().log, vec!["focus"], "点击聚焦发 on_focus");
    rgb_close(
        pixel(&focused.image, content_x, mid_y),
        text_primary,
        3,
        "聚焦后内容区起点画光标竖线",
    );

    // ===== 3) 键入字符（经 GPUI 文本输入路径 → IME 提交）→ on_change → 文本保留 =====
    run(&mut session, InputScript::new().key("a").key("b"));
    assert_eq!(session.state().text(), "ab", "键入 a、b 各一次");
    assert_eq!(session.state().log, vec!["focus", "change", "change"]);
    let typed = session.capture().expect("键入捕获");
    assert!(
        differing_area(
            &typed.image,
            &initial.image,
            content_x,
            content_x + 80.0,
            content_y,
            content_y + 22.0,
        ) > 10,
        "键入后显示文本替代占位文字"
    );

    // ===== 4) 退格删除、单行 Enter 提交（文本不变、on_submit） =====
    run(&mut session, InputScript::new().key("backspace"));
    assert_eq!(session.state().text(), "a", "退格删除最后一个字符");
    run(&mut session, InputScript::new().key("enter"));
    assert_eq!(session.state().text(), "a", "单行 Enter 不插入换行");
    assert_eq!(
        session.state().log,
        vec!["focus", "change", "change", "change", "submit"]
    );

    // ===== 5) 选区：Shift+左选中，再键入替换选中 =====
    run(&mut session, InputScript::new().key("b"));
    assert_eq!(session.state().text(), "ab");
    run(&mut session, InputScript::new().key("shift-left"));
    let selected = session.capture().expect("选区捕获");
    assert!(
        scan_has(
            &selected.image,
            content_x,
            content_x + 80.0,
            content_y + 1.0,
            content_y + 21.0,
            selection_color,
            6,
        ),
        "Shift+左选中字符后画选区背景色带"
    );
    run(&mut session, InputScript::new().key("x"));
    assert_eq!(session.state().text(), "ax", "选区被键入字符替换");

    // ===== 6) 多行：Enter 换行、光标到第二行；多行不发 on_submit =====
    switch(&mut session, Mode::Multi);
    run(
        &mut session,
        InputScript::new()
            .click(content_x + 24.0, mid_y)
            .key("a")
            .key("enter"),
    );
    assert_eq!(session.state().text(), "a\n", "多行 Enter 插入换行");
    let multi = session.capture().expect("多行捕获");
    // 第二行行顶 = 96 + 22（Body 行高）→ 光标在第二行内容区起点。
    rgb_close(
        pixel(&multi.image, content_x, content_y + 22.0 + 10.0),
        text_primary,
        3,
        "多行第二行起点画光标",
    );
    run(&mut session, InputScript::new().key("b"));
    assert_eq!(session.state().text(), "a\nb", "换行后继续键入");
    assert!(
        !session.state().log.contains(&"submit"),
        "多行 Enter 不触发 on_submit（{:?}）",
        session.state().log
    );

    // ===== 7) 指针点选与拖动选区 =====
    switch(&mut session, Mode::Single);
    session.state().input.set_text("abcd");
    session.sender().send(Msg::Refresh);
    let _ = session.capture().expect("设置文本后捕获");
    run(
        &mut session,
        InputScript::new()
            .pointer_down(content_x + 1.0, mid_y)
            .move_to(content_x + 50.0, mid_y)
            .pointer_up(content_x + 50.0, mid_y),
    );
    let dragged = session.capture().expect("拖动选区捕获");
    assert!(
        scan_has(
            &dragged.image,
            content_x,
            content_x + 140.0,
            content_y + 1.0,
            content_y + 21.0,
            selection_color,
            6,
        ),
        "按下并向右拖动后出现选区背景色带"
    );
    run(&mut session, InputScript::new().key("y"));
    let replaced = session.state().text();
    assert!(
        replaced.starts_with('y') && replaced.len() < 5,
        "拖动选区后键入替换选中文本，实际 {replaced:?}"
    );

    // ===== 8) 只读：可聚焦、可选择/复制，不能修改 =====
    switch(&mut session, Mode::ReadOnly);
    run(
        &mut session,
        InputScript::new().click(content_x + 24.0, mid_y),
    );
    assert_eq!(
        session.state().log,
        vec!["focus"],
        "只读可聚焦并发 on_focus"
    );
    run(&mut session, InputScript::new().key("x").key("backspace"));
    assert_eq!(session.state().text(), "abc", "只读拒绝键入与退格");
    assert!(
        !session.state().log.contains(&"change"),
        "只读不产生 on_change"
    );

    // ===== 9) 禁用：不命中、不聚焦、不编辑 =====
    switch(&mut session, Mode::Disabled);
    let disabled_before = session.capture().expect("禁用初始捕获");
    run(
        &mut session,
        InputScript::new().click(content_x + 24.0, mid_y).key("x"),
    );
    assert_eq!(session.state().text(), "abc", "禁用不接受键入");
    assert!(
        session.state().log.is_empty(),
        "禁用不聚焦不发消息（{:?}）",
        session.state().log
    );
    let disabled = session.capture().expect("禁用捕获");
    assert_eq!(
        differing_area(
            &disabled.image,
            &disabled_before.image,
            content_x,
            content_x + 120.0,
            content_y,
            content_y + 22.0,
        ),
        0,
        "禁用点击/按键不改变输入区画面（不画光标、不编辑）"
    );

    // ===== 10) 焦点离开/回来：on_blur 与 on_focus 各一次（Tab / Shift+Tab 经过按钮） =====
    switch(&mut session, Mode::WithButton);
    run(
        &mut session,
        InputScript::new().click(content_x + 24.0, mid_y),
    );
    assert_eq!(session.state().log, vec!["focus"], "点击输入聚焦");
    // 焦点顺序：Pressable 先注册、文本输入按 lowering 顺序在后；从末尾的文本输入 Shift+Tab 回到按钮（on_blur），
    // 再 Tab 回到文本输入（on_focus）。
    run(&mut session, InputScript::new().key("shift-tab"));
    assert_eq!(
        session.state().log,
        vec!["focus", "blur"],
        "Shift+Tab 离开文本输入发 on_blur"
    );
    run(&mut session, InputScript::new().key("tab"));
    assert_eq!(
        session.state().log,
        vec!["focus", "blur", "focus"],
        "Tab 回到文本输入再发一次 on_focus"
    );

    // ===== 11) 复制/粘贴：Ctrl+A、Ctrl+C、End、Ctrl+V 经系统剪贴板 → 文本翻倍 =====
    switch(&mut session, Mode::Single);
    run(
        &mut session,
        InputScript::new()
            .click(content_x + 24.0, mid_y)
            .key("a")
            .key("b"),
    );
    assert_eq!(session.state().text(), "ab");
    run(
        &mut session,
        InputScript::new()
            .key("ctrl-a")
            .key("ctrl-c")
            .key("end")
            .key("ctrl-v"),
    );
    assert_eq!(
        session.state().text(),
        "abab",
        "复制选区后粘贴到末尾（系统剪贴板往返）"
    );

    drop(session);
}
