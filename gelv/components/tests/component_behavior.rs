//! 批 1 组件真实窗口行为测试（`ViewSession` + 运行时 interaction 挂载）：Button/IconButton 的点击、
//! Enter/Space 激活、disabled/loading 不激活、hover/pressed 视觉切换、命中区尺寸与重建后状态。
//! 一个测试二进制只启动一次 GPUI 应用：全部场景在同一 ViewSession 内按视图模式切换复用窗口。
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

use gelv_components::box_model::FillWeight;
use gelv_components::{
    Box, Button, ControlSize, Element, HStack, Icon, IconButton, SizeRule, VStack, tokens,
};
use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{CapturedImage, InputScript, ViewSession};
use gelv_ui::{ManualClock, MessageSender, Theme, UiScale};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ViewMode {
    Blank,
    Main,
    Keyboard,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    View(ViewMode),
    Primary,
    Icon,
    IconLoading,
    Disabled,
    Loading,
    Keyboard,
    IconKeyboard,
}

#[derive(Clone, Default)]
struct AppState {
    mode: Option<ViewMode>,
    log: Vec<&'static str>,
}

fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::View(mode) => state.mode = Some(mode),
        Msg::Primary => state.log.push("primary"),
        Msg::Icon => state.log.push("icon"),
        Msg::IconLoading => state.log.push("icon-loading"),
        Msg::Disabled => state.log.push("disabled"),
        Msg::Loading => state.log.push("loading"),
        Msg::Keyboard => state.log.push("keyboard"),
        Msg::IconKeyboard => state.log.push("icon-keyboard"),
    }
}

fn spacer(width: Token<gelv_token::Length>, height: Token<gelv_token::Length>) -> Element<Msg> {
    Box::new()
        .width(SizeRule::fixed(width))
        .height(SizeRule::fixed(height))
        .into()
}

fn row(children: Vec<Element<Msg>>) -> Element<Msg> {
    let mut stack = HStack::<Msg>::new().height(SizeRule::fixed(tokens::CONTROL_MD));
    for child in children {
        stack = stack.child(child);
    }
    stack.into()
}

fn view(state: &AppState) -> Element<Msg> {
    match state.mode.unwrap_or(ViewMode::Blank) {
        ViewMode::Blank => Box::new().background(tokens::BG_CANVAS).into(),
        ViewMode::Main => {
            // row1 y∈[16,48]: primary Button [16,112]、IconButton(关闭通知) [120,152]、loading IconButton [160,192]
            // row2 y∈[56,88]: disabled Button [16,112]、loading Button [120,216]、disabled IconButton [224,256]
            // row3 y∈[96,128]: quiet Button [16,112]、secondary Button [120,216]
            VStack::<Msg>::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fill(FillWeight::ONE))
                .child(spacer(tokens::SPACE_0, tokens::SPACE_5))
                .child(row(vec![
                    spacer(tokens::SPACE_5, tokens::SPACE_0),
                    Button::primary("发送")
                        .size(ControlSize::Md)
                        .width(SizeRule::fixed(tokens::SPACE_10))
                        .on_press(Msg::Primary)
                        .into(),
                    spacer(tokens::SPACE_3, tokens::SPACE_0),
                    IconButton::new(Icon::Close, "关闭通知")
                        .size(ControlSize::Md)
                        .on_press(Msg::Icon)
                        .into(),
                    spacer(tokens::SPACE_3, tokens::SPACE_0),
                    IconButton::primary(Icon::Plus, "添加")
                        .size(ControlSize::Md)
                        .loading(true)
                        .on_press(Msg::IconLoading)
                        .into(),
                ]))
                .child(spacer(tokens::SPACE_0, tokens::SPACE_3))
                .child(row(vec![
                    spacer(tokens::SPACE_5, tokens::SPACE_0),
                    Button::danger("删除")
                        .width(SizeRule::fixed(tokens::SPACE_10))
                        .disabled(true)
                        .on_press(Msg::Disabled)
                        .into(),
                    spacer(tokens::SPACE_3, tokens::SPACE_0),
                    Button::secondary("加载")
                        .width(SizeRule::fixed(tokens::SPACE_10))
                        .loading(true)
                        .on_press(Msg::Loading)
                        .into(),
                    spacer(tokens::SPACE_3, tokens::SPACE_0),
                    IconButton::danger(Icon::Error, "禁用")
                        .size(ControlSize::Md)
                        .disabled(true)
                        .on_press(Msg::Disabled)
                        .into(),
                ]))
                .child(spacer(tokens::SPACE_0, tokens::SPACE_3))
                .child(row(vec![
                    spacer(tokens::SPACE_5, tokens::SPACE_0),
                    Button::quiet("键盘")
                        .width(SizeRule::fixed(tokens::SPACE_10))
                        .on_press(Msg::Keyboard)
                        .into(),
                    spacer(tokens::SPACE_3, tokens::SPACE_0),
                    Button::secondary("转发")
                        .width(SizeRule::fixed(tokens::SPACE_10))
                        .into(),
                ]))
                .into()
        }
        ViewMode::Keyboard => VStack::<Msg>::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(spacer(tokens::SPACE_0, tokens::SPACE_5))
            .child(row(vec![
                spacer(tokens::SPACE_5, tokens::SPACE_0),
                Button::primary("键盘")
                    .width(SizeRule::fixed(tokens::SPACE_10))
                    .on_press(Msg::Keyboard)
                    .into(),
                spacer(tokens::SPACE_3, tokens::SPACE_0),
                IconButton::new(Icon::Close, "关闭")
                    .size(ControlSize::Md)
                    .on_press(Msg::IconKeyboard)
                    .into(),
            ]))
            .into(),
    }
}

fn theme() -> Theme {
    let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
    let bundle = gelv_theme::ThemeBundle::from_theme_dir(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes"),
        &adapter,
    );
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

fn rgb(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

fn pixel(image: &CapturedImage, x: f64, y: f64) -> [u8; 3] {
    let x = x.round().max(0.0) as u32;
    let y = y.round().max(0.0) as u32;
    let value = image.pixel(x, y).expect("像素坐标落在图像内");
    [value[0], value[1], value[2]]
}

fn max_diff(left: [u8; 3], right: [u8; 3]) -> u8 {
    (0..3)
        .map(|i| left[i].abs_diff(right[i]))
        .max()
        .unwrap_or(0)
}

fn run(session: &mut ViewSession<AppState, Msg>, script: InputScript) {
    session.run_script(&script).expect("输入脚本应成功");
}

fn switch(session: &mut ViewSession<AppState, Msg>, mode: ViewMode) {
    session.sender().send(Msg::View(ViewMode::Blank));
    let _ = session.capture().expect("清空场景捕获");
    session.sender().send(Msg::View(mode));
    let _ = session.capture().expect("切换视图后捕获");
}

#[test]
fn button_and_icon_button_behave_over_real_window_input_and_pixels() {
    let host_theme = theme();
    let accent_default = rgb(&host_theme, tokens::ACCENT_DEFAULT);
    let accent_hover = rgb(&host_theme, tokens::ACCENT_HOVER);
    let accent_pressed = rgb(&host_theme, tokens::ACCENT_PRESSED);
    let danger_default = rgb(&host_theme, tokens::DANGER_DEFAULT);
    let bg_disabled = rgb(&host_theme, tokens::BG_DISABLED);
    let clock = Arc::new(ManualClock::new());
    let state = AppState {
        mode: Some(ViewMode::Main),
        log: Vec::new(),
    };
    let mut session = ViewSession::new(
        host_theme.clone(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        state,
        view,
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");
    // 初始：primary 按钮（x∈[16,112], y∈[16,48]）背景 accent.default；左侧内边距像素 (24,32)。
    let initial = session.capture().expect("初始捕获");
    let rest = pixel(&initial.image, 24.0, 32.0);
    assert!(
        max_diff(rest, accent_default) <= 3,
        "初始 primary 背景 {rest:?} vs {accent_default:?}"
    );
    // 危险按钮（disabled）bg.disabled；secondary loading 按钮默认 bg.surface。
    // 危险按钮（disabled）：内容保持 danger.default 基础表面，运行时状态层（危险表面）在禁用权重下渐变到 bg.disabled。
    let disabled_pixel = pixel(&initial.image, 24.0, 72.0);
    assert!(
        max_diff(disabled_pixel, bg_disabled) <= 3,
        "disabled 按钮：运行时状态层禁用色 bg.disabled {disabled_pixel:?} vs {bg_disabled:?}"
    );
    assert!(
        max_diff(
            pixel(&initial.image, 128.0, 72.0),
            rgb(&host_theme, tokens::BG_SURFACE)
        ) <= 3,
        "loading secondary 背景保持默认"
    );
    // ===== hover / pressed：内容闭包保持基础表面，运行时状态层叠语义组 hover/pressed 角色 =====
    run(&mut session, InputScript::new().hover(64.0, 32.0));
    let hovered = session.capture().expect("悬停捕获");
    let hover_pixel = pixel(&hovered.image, 24.0, 32.0);
    assert!(
        max_diff(hover_pixel, accent_hover) <= 3,
        "悬停像素应等于 accent.hover：{hover_pixel:?} vs {accent_hover:?}"
    );
    run(&mut session, InputScript::new().pointer_down(64.0, 32.0));
    let pressed = session.capture().expect("按下捕获");
    let pressed_pixel = pixel(&pressed.image, 24.0, 32.0);
    assert!(
        max_diff(pressed_pixel, accent_pressed) <= 3,
        "按下像素应等于 accent.pressed：{pressed_pixel:?} vs {accent_pressed:?}"
    );
    run(&mut session, InputScript::new().pointer_up(64.0, 32.0));
    assert_eq!(session.state().log, vec!["primary"], "在按钮内释放激活一次");
    // ===== 指针点击激活 Button 与 IconButton（各自恰好一次），update 生效并重建 =====
    run(&mut session, InputScript::new().click(64.0, 32.0));
    assert_eq!(
        session.state().log,
        vec!["primary", "primary"],
        "点击 Button 激活一次"
    );
    run(&mut session, InputScript::new().click(136.0, 32.0));
    assert_eq!(
        session.state().log,
        vec!["primary", "primary", "icon"],
        "点击 IconButton 激活一次"
    );
    // 命中区：IconButton 默认 Md 为 32dp 正方形 [120,152]×[16,48]；左缘内 3dp 命中、右缘外 2dp 不命中。
    run(&mut session, InputScript::new().click(123.0, 32.0));
    assert_eq!(
        session.state().log,
        vec!["primary", "primary", "icon", "icon"],
        "命中区左缘内应命中"
    );
    run(&mut session, InputScript::new().click(154.0, 32.0));
    assert_eq!(
        session.state().log,
        vec!["primary", "primary", "icon", "icon"],
        "命中区右缘外不命中"
    );
    // disabled / loading：点击都不激活、不发消息。
    run(
        &mut session,
        InputScript::new()
            .click(64.0, 72.0)
            .click(168.0, 72.0)
            .click(240.0, 72.0)
            .click(176.0, 32.0),
    );
    assert_eq!(
        session.state().log,
        vec!["primary", "primary", "icon", "icon"],
        "disabled/loading 按钮与图标按钮点击不激活"
    );
    let _ = danger_default;
    // ===== 键盘：仅含两个可聚焦控件的视图（焦点回空）；Tab → Enter 激活 Button，Tab → Enter 激活 IconButton =====
    // InputScript::key 走 GPUI dispatch_keystroke（只有 keystroke，无独立按下/释放步骤）；Pressable 的 Space
    // 「内部释放才激活」由运行时键层与 gelv_ui 交互/焦点模型测试覆盖；这里验证 Enter 立即激活与 Tab 顺序。
    switch(&mut session, ViewMode::Keyboard);
    run(&mut session, InputScript::new().key("tab"));
    run(&mut session, InputScript::new().key("enter"));
    assert_eq!(
        session.state().log,
        vec!["primary", "primary", "icon", "icon", "keyboard"],
        "Enter 激活 Button"
    );
    run(&mut session, InputScript::new().key("tab"));
    run(&mut session, InputScript::new().key("enter"));
    assert_eq!(
        session.state().log,
        vec![
            "primary",
            "primary",
            "icon",
            "icon",
            "keyboard",
            "icon-keyboard"
        ],
        "Tab 到 IconButton 后 Enter 激活（名称不参与激活）"
    );
    // 重建后仍能继续激活（视图函数每次重建组件，状态在页面；消息不丢）：在 Keyboard 视图点击 Button::primary("键盘")。
    run(&mut session, InputScript::new().click(64.0, 32.0));
    assert_eq!(
        session.state().log.last(),
        Some(&"keyboard"),
        "重建后点击仍激活 Button"
    );
}
