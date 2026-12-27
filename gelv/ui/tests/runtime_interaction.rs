//! 运行时交互闭环真实窗口测试（`ViewSession`）：Pressable 悬停/按下/释放/激活/重建、状态层叠画、
//! 焦点环移动、roving/trap、SplitPane 拖拽/键盘/双击复位/只读、Adaptive 选中方案与禁用/加载拒绝。
//! 一个测试二进制只启动一次 GPUI 应用：全部场景在同一 `ViewSession` 内按模式切换复用同一窗口。

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gelv_token::{Color, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::Role;
use gelv_ui::testing::{CapturedImage, InputScript, ViewSession};
use gelv_ui::{
    Box, Element, FocusScope, HStack, InteractionState, ManualClock, MessageSender, Pressable,
    RovingActivation, RovingAxis, RovingFocus, SizeRule, SplitDirection, SplitPane, SplitRatio,
    SplitState, Theme, UiScale, VStack, tokens,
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

/// 把半透明状态层 token 以 sRGB 编码值 source-over 叠在给定底色上的期望像素。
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Blank,
    Closure,
    Overlay,
    Disabled,
    Loading,
    Keyboard,
    RovingFollow,
    RovingConfirm,
    Trap,
    Split,
    Readonly,
    Adaptive,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Mode(Mode),
    Inc,
    Press(u32),
    Select(usize),
    OpenModal,
    CloseModal,
    Resize,
    Reset,
}

#[derive(Clone)]
struct AppState {
    mode: Mode,
    count: u32,
    log: Vec<u32>,
    selected: usize,
    modal: bool,
    presses: Arc<AtomicUsize>,
    split: SplitState,
    readonly: SplitState,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            mode: Mode::Closure,
            count: 0,
            log: Vec::new(),
            selected: 0,
            modal: false,
            presses: Arc::new(AtomicUsize::new(0)),
            split: SplitState::new(SplitRatio::HALF),
            readonly: SplitState::new(SplitRatio::HALF),
        }
    }
}

fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Mode(mode) => {
            state.mode = mode;
            state.count = 0;
            state.log.clear();
            state.selected = 0;
            state.modal = false;
            state.presses.store(0, Ordering::SeqCst);
        }
        Msg::Inc => {
            state.count += 1;
            state.log.push(1);
        }
        Msg::Press(label) => state.log.push(label),
        Msg::Select(index) => {
            state.selected = index;
            state.log.push(10 + index as u32);
        }
        Msg::OpenModal => state.modal = true,
        Msg::CloseModal => state.modal = false,
        Msg::Resize => state.log.push(100),
        Msg::Reset => state.log.push(200),
    }
}

fn spacer(
    width_dp: Token<gelv_token::Length>,
    height_dp: Token<gelv_token::Length>,
) -> Element<Msg> {
    Element::from(
        Box::new()
            .width(SizeRule::fixed(width_dp))
            .height(SizeRule::fixed(height_dp)),
    )
}

/// `SplitPane` 窗格内容：两轴 `Fill` 的实心表面（非根时 width/height 为 `None` 会量成 0）。
fn pane(token: Token<Color>) -> Box {
    Box::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .background(token)
}

fn button_content() -> Box {
    Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_8))
        .background(tokens::BG_SURFACE)
}

/// 根 VStack：顶部 96×96 占位，第二行从 y=96dp 开始，左侧 96dp 占位，按钮位于 (96, 96)、尺寸 96×48。
fn single_button_root(button: Element<Msg>) -> Element<Msg> {
    Element::from(
        VStack::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(spacer(tokens::SPACE_10, tokens::SPACE_10))
            .child(
                HStack::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fixed(tokens::SPACE_8))
                    .child(spacer(tokens::SPACE_10, tokens::SPACE_8))
                    .child(button),
            ),
    )
}

fn view(state: &AppState) -> Element<Msg> {
    match state.mode {
        Mode::Blank => Element::from(Box::new().background(tokens::BG_CANVAS)),
        Mode::Closure => single_button_root(Element::from(
            Pressable::new(|interaction: InteractionState| {
                let token = if interaction.pressed() {
                    tokens::DANGER_DEFAULT
                } else if interaction.hovered() {
                    tokens::ACCENT_DEFAULT
                } else {
                    tokens::BG_SURFACE
                };
                Element::from(
                    Box::new()
                        .width(SizeRule::fixed(tokens::SPACE_10))
                        .height(SizeRule::fixed(tokens::SPACE_8))
                        .background(token),
                )
            })
            .role(Role::Button)
            .name("closure")
            .on_press(Msg::Inc),
        )),
        Mode::Overlay => single_button_root(Element::from(
            Pressable::new(|_| Element::from(button_content()))
                .role(Role::Button)
                .name("overlay")
                .on_press(Msg::Inc),
        )),
        Mode::Disabled => {
            let presses = Arc::clone(&state.presses);
            single_button_root(Element::from(
                Pressable::new(|_| Element::from(button_content()))
                    .role(Role::Button)
                    .name("disabled")
                    .disabled(true)
                    .on_press_with(move || {
                        presses.fetch_add(1, Ordering::SeqCst);
                        Msg::Inc
                    }),
            ))
        }
        Mode::Loading => {
            let presses = Arc::clone(&state.presses);
            single_button_root(Element::from(
                Pressable::new(|_| Element::from(button_content()))
                    .role(Role::Button)
                    .name("loading")
                    .loading(true)
                    .on_press_with(move || {
                        presses.fetch_add(1, Ordering::SeqCst);
                        Msg::Inc
                    }),
            ))
        }
        Mode::Keyboard => {
            let make = |label: u32| -> Element<Msg> {
                Element::from(
                    Pressable::new(|_| Element::from(button_content()))
                        .role(Role::Button)
                        .name(format!("button-{label}"))
                        .on_press(Msg::Press(label)),
                )
            };
            Element::from(
                VStack::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fill(FillWeight::ONE))
                    .child(spacer(tokens::SPACE_10, tokens::SPACE_10))
                    .child(
                        HStack::new()
                            .height(SizeRule::fixed(tokens::SPACE_8))
                            .child(spacer(tokens::SPACE_10, tokens::SPACE_8))
                            .child(make(1))
                            .child(make(2)),
                    ),
            )
        }
        Mode::RovingFollow => {
            let selected = state.selected;
            let make = |index: usize| -> Element<Msg> {
                Element::from(
                    Pressable::new(move |interaction: InteractionState| {
                        let token = if interaction.selected() {
                            tokens::ACCENT_DEFAULT
                        } else {
                            tokens::BG_SURFACE
                        };
                        Element::from(
                            Box::new()
                                .width(SizeRule::fixed(tokens::SPACE_9))
                                .height(SizeRule::fixed(tokens::SPACE_7))
                                .background(token),
                        )
                    })
                    .role(Role::RadioButton)
                    .name(format!("item-{index}"))
                    .selected(selected == index)
                    .on_press(Msg::Select(index)),
                )
            };
            Element::from(
                VStack::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fill(FillWeight::ONE))
                    .child(spacer(tokens::SPACE_10, tokens::SPACE_10))
                    .child(
                        FocusScope::new(
                            HStack::new()
                                .height(SizeRule::fixed(tokens::SPACE_7))
                                .child(make(0))
                                .child(make(1))
                                .child(make(2)),
                        )
                        .roving(RovingFocus::new(
                            RovingAxis::Horizontal,
                            RovingActivation::FollowFocus,
                        ))
                        .role(Role::RadioGroup)
                        .name("follow"),
                    ),
            )
        }
        Mode::RovingConfirm => {
            let selected = state.selected;
            let make = |index: usize| -> Element<Msg> {
                Element::from(
                    Pressable::new(move |interaction: InteractionState| {
                        let token = if interaction.selected() {
                            tokens::ACCENT_DEFAULT
                        } else {
                            tokens::BG_SURFACE
                        };
                        Element::from(
                            Box::new()
                                .width(SizeRule::fixed(tokens::SPACE_9))
                                .height(SizeRule::fixed(tokens::SPACE_7))
                                .background(token),
                        )
                    })
                    .role(Role::MenuItem)
                    .name(format!("item-{index}"))
                    .selected(selected == index)
                    .on_press(Msg::Select(index)),
                )
            };
            Element::from(
                VStack::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fill(FillWeight::ONE))
                    .child(spacer(tokens::SPACE_10, tokens::SPACE_10))
                    .child(
                        FocusScope::new(VStack::new().child(make(0)).child(make(1)).child(make(2)))
                            .roving(RovingFocus::new(
                                RovingAxis::Vertical,
                                RovingActivation::OnConfirm,
                            ))
                            .role(Role::Menu)
                            .name("confirm"),
                    ),
            )
        }
        Mode::Trap => {
            let make = |label: u32| -> Element<Msg> {
                Element::from(
                    Pressable::new(|_| Element::from(button_content()))
                        .role(Role::Button)
                        .name(format!("trap-{label}"))
                        .on_press(Msg::Press(label)),
                )
            };
            let mut root = VStack::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fill(FillWeight::ONE))
                .child(spacer(tokens::SPACE_10, tokens::SPACE_10));
            let mut row = HStack::new()
                .height(SizeRule::fixed(tokens::SPACE_8))
                .child(spacer(tokens::SPACE_10, tokens::SPACE_8))
                .child(make(0));
            if state.modal {
                row = row.child(
                    FocusScope::new(
                        HStack::new()
                            .height(SizeRule::fixed(tokens::SPACE_8))
                            .child(make(1))
                            .child(make(2)),
                    )
                    .trap(true)
                    .role(Role::Dialog)
                    .name("modal"),
                );
            }
            root = root.child(row);
            Element::from(root)
        }
        Mode::Split => Element::from(
            SplitPane::new(SplitDirection::Horizontal, state.split.clone())
                .first(pane(tokens::DANGER_DEFAULT))
                .second(pane(tokens::ACCENT_DEFAULT))
                .on_resize(Msg::Resize)
                .on_reset(Msg::Reset)
                .divider_name("divider"),
        ),
        Mode::Readonly => Element::from(
            SplitPane::new(SplitDirection::Horizontal, state.readonly.clone())
                .first(pane(tokens::DANGER_DEFAULT))
                .second(pane(tokens::ACCENT_DEFAULT))
                .draggable(false)
                .on_resize(Msg::Resize)
                .on_reset(Msg::Reset),
        ),
        Mode::Adaptive => {
            let plan = |message: u32| -> Element<Msg> {
                Element::from(
                    Pressable::new(move |interaction: InteractionState| {
                        let token = if interaction.selected() {
                            tokens::ACCENT_DEFAULT
                        } else {
                            tokens::BG_SURFACE
                        };
                        Element::from(
                            Box::new()
                                .width(SizeRule::fixed(tokens::SPACE_8))
                                .height(SizeRule::fixed(tokens::SPACE_7))
                                .background(token),
                        )
                    })
                    .role(Role::Button)
                    .name(format!("plan-{message}"))
                    .on_press(Msg::Press(message)),
                )
            };
            Element::from(
                HStack::new()
                    .width(SizeRule::fixed(tokens::SPACE_10))
                    .height(SizeRule::fixed(tokens::SPACE_7))
                    .child(
                        gelv_ui::Adaptive::new()
                            .compact(plan(1))
                            .medium(plan(2))
                            .expanded(plan(3)),
                    ),
            )
        }
    }
}

/// 切换场景前先挂载空白根（卸载所有交互目标、焦点回退为空），再进入目标场景。
fn switch(session: &mut ViewSession<AppState, Msg>, mode: Mode) {
    session.sender().send(Msg::Mode(Mode::Blank));
    let _ = session.capture().expect("清空场景捕获");
    session.sender().send(Msg::Mode(mode));
    let _ = session.capture().expect("切换模式后捕获");
}

fn run(session: &mut ViewSession<AppState, Msg>, script: InputScript) {
    session.run_script(&script).expect("脚本执行成功");
}

#[test]
fn runtime_interaction_closes_loop_over_real_window_input_and_pixels() {
    let host_theme = theme();
    let surface = rgb_of(&host_theme, tokens::BG_SURFACE);
    let accent = rgb_of(&host_theme, tokens::ACCENT_DEFAULT);
    let accent_hover = rgb_of(&host_theme, tokens::ACCENT_HOVER);
    let danger = rgb_of(&host_theme, tokens::DANGER_DEFAULT);
    let danger_pressed = rgb_of(&host_theme, tokens::DANGER_PRESSED);
    let ring = rgb_of(&host_theme, tokens::FOCUS_RING);
    let ring_offset = rgb_of(&host_theme, tokens::FOCUS_RINGOFFSET);
    let hover_layer = blend(&host_theme, surface, tokens::STATE_HOVER);
    let pressed_layer = blend(&host_theme, surface, tokens::STATE_PRESSED);
    let selected_accent = blend(&host_theme, accent, tokens::STATE_SELECTED);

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

    // ===== 1) Pressable 根按钮：内容闭包按状态选色、点击激活 → update/rebuild、像素闭环 =====

    let initial = session.capture().expect("初始捕获");
    assert_eq!(pixel(&initial.image, 120.0, 120.0), surface, "初始按钮表面");
    run(&mut session, InputScript::new().hover(120.0, 120.0));
    let hovered = session.capture().expect("悬停捕获");
    assert_eq!(
        pixel(&hovered.image, 120.0, 120.0),
        accent_hover,
        "悬停：内容闭包改选强调表面 + 状态层强调 hover 角色"
    );
    run(&mut session, InputScript::new().pointer_down(120.0, 120.0));
    let pressed = session.capture().expect("按下捕获");
    assert_eq!(
        pixel(&pressed.image, 120.0, 120.0),
        danger_pressed,
        "按下：内容闭包改选危险表面 + 状态层危险 pressed 角色"
    );
    assert_ne!(
        pixel(&pressed.image, 93.0, 120.0),
        ring,
        "指针焦点不绘制焦点环"
    );
    run(&mut session, InputScript::new().pointer_up(120.0, 120.0));
    let released = session.capture().expect("释放捕获");
    assert_eq!(session.state().count, 1, "释放激活一次 → update 生效");
    assert_eq!(session.state().log, vec![1]);
    assert_eq!(
        pixel(&released.image, 120.0, 120.0),
        accent_hover,
        "释放后仍悬停：回到悬停表面"
    );
    run(&mut session, InputScript::new().hover(10.0, 10.0));
    let left = session.capture().expect("移出捕获");
    assert_eq!(
        pixel(&left.image, 120.0, 120.0),
        surface,
        "移出后回到静止表面"
    );

    // ===== 2) 状态层叠画：内容闭包保持 BG_SURFACE，悬停/按下由状态层权重着色 =====

    switch(&mut session, Mode::Overlay);
    run(&mut session, InputScript::new().hover(120.0, 120.0));
    let overlay_hover = session.capture().expect("叠画悬停捕获");
    rgb_close(
        pixel(&overlay_hover.image, 120.0, 120.0),
        hover_layer,
        3,
        "状态层悬停叠画",
    );
    run(&mut session, InputScript::new().pointer_down(120.0, 120.0));
    let overlay_pressed = session.capture().expect("叠画按下捕获");
    rgb_close(
        pixel(&overlay_pressed.image, 120.0, 120.0),
        pressed_layer,
        3,
        "状态层按下叠画（pressed 覆盖 hover）",
    );
    run(&mut session, InputScript::new().pointer_up(120.0, 120.0));
    assert_eq!(session.state().log, vec![1], "叠画按钮同样激活一次");

    // ===== 3) disabled / loading：不命中、不激活、on_press_with 闭包不被调用 =====

    switch(&mut session, Mode::Disabled);
    run(
        &mut session,
        InputScript::new()
            .click(120.0, 120.0)
            .key("tab")
            .key("enter"),
    );
    assert!(session.state().log.is_empty(), "disabled 点击/键盘都不激活");
    assert_eq!(
        session.state().presses.load(Ordering::SeqCst),
        0,
        "disabled 不调用 on_press_with 闭包"
    );
    switch(&mut session, Mode::Loading);
    run(
        &mut session,
        InputScript::new()
            .click(120.0, 120.0)
            .key("tab")
            .key("enter"),
    );
    assert!(session.state().log.is_empty(), "loading 点击/键盘都不激活");
    assert_eq!(
        session.state().presses.load(Ordering::SeqCst),
        0,
        "loading 不调用 on_press_with 闭包"
    );

    // ===== 4) 键盘：Tab 顺序、Enter 激活、焦点环像素与移动（含 Shift+Tab 反向） =====

    switch(&mut session, Mode::Keyboard);
    run(&mut session, InputScript::new().key("tab"));
    let focus_first = session.capture().expect("焦点环捕获");
    assert_eq!(
        pixel(&focus_first.image, 93.0, 120.0),
        ring,
        "第一个按钮外环（左缘外 3dp）为焦点环色"
    );
    assert_eq!(
        pixel(&focus_first.image, 95.0, 120.0),
        ring_offset,
        "环与控件之间 2dp 间隔为 focus.ringoffset"
    );
    assert_eq!(
        pixel(&focus_first.image, 120.0, 120.0),
        surface,
        "焦点环不改变控件内部背景"
    );
    run(&mut session, InputScript::new().key("enter"));
    assert_eq!(session.state().log, vec![1], "Enter 激活第一个按钮");
    run(&mut session, InputScript::new().key("tab"));
    let focus_second = session.capture().expect("第二个焦点环捕获");
    assert_eq!(
        pixel(&focus_second.image, 189.0, 120.0),
        ring,
        "Tab 后焦点环移到第二个按钮（x=192dp）"
    );
    assert_ne!(
        pixel(&focus_second.image, 93.0, 120.0),
        ring,
        "旧按钮外环消失"
    );
    run(&mut session, InputScript::new().key("enter"));
    assert_eq!(session.state().log, vec![1, 2], "Enter 激活第二个按钮");
    run(&mut session, InputScript::new().key("shift-tab"));
    let focus_back = session.capture().expect("反向 Tab 捕获");
    assert_eq!(
        pixel(&focus_back.image, 93.0, 120.0),
        ring,
        "Shift+Tab 焦点环回到第一个按钮"
    );

    // ===== 5) FocusScope roving：FollowFocus 方向键即选中；OnConfirm 方向键只移动、Enter 确认 =====

    switch(&mut session, Mode::RovingFollow);
    let follow_initial = session.capture().expect("roving 初始捕获");
    assert_eq!(
        pixel(&follow_initial.image, 32.0, 112.0),
        selected_accent,
        "初始选中项 0 带选中层"
    );
    assert_eq!(
        pixel(&follow_initial.image, 96.0, 112.0),
        surface,
        "未选中项 1 是普通表面"
    );
    run(&mut session, InputScript::new().key("tab").key("right"));
    let follow_moved = session.capture().expect("FollowFocus 捕获");
    assert_eq!(
        session.state().selected,
        1,
        "FollowFocus：方向键移动同时选中"
    );
    assert_eq!(session.state().log, vec![11]);
    assert_eq!(
        pixel(&follow_moved.image, 32.0, 112.0),
        surface,
        "旧选中项回到普通表面"
    );
    assert_eq!(
        pixel(&follow_moved.image, 96.0, 112.0),
        selected_accent,
        "新选中项带选中层"
    );
    switch(&mut session, Mode::RovingConfirm);
    run(&mut session, InputScript::new().key("tab").key("down"));
    assert_eq!(
        session.state().selected,
        0,
        "OnConfirm：方向键只移动焦点不选中"
    );
    assert!(
        session.state().log.is_empty(),
        "OnConfirm 移动阶段不产生选中消息"
    );
    run(&mut session, InputScript::new().key("enter"));
    assert_eq!(
        session.state().selected,
        1,
        "OnConfirm：Enter 确认当前活动项"
    );
    assert_eq!(session.state().log, vec![11]);
    let confirm_pixel = session.capture().expect("确认后捕获");
    assert_eq!(
        pixel(&confirm_pixel.image, 32.0, 144.0),
        selected_accent,
        "确认项 1（纵向第二项）带选中层"
    );

    // ===== 6) FocusScope trap：模态 Tab 循环、背景 inert、关闭归还打开者（焦点环像素） =====

    switch(&mut session, Mode::Trap);
    run(&mut session, InputScript::new().key("tab"));
    let trap_outer = session.capture().expect("背景按钮焦点环");
    assert_eq!(
        pixel(&trap_outer.image, 93.0, 120.0),
        ring,
        "初始焦点在背景按钮，焦点环可见"
    );
    session.sender().send(Msg::OpenModal);
    let trap_open = session.capture().expect("模态打开捕获");
    assert!(session.state().modal);
    assert_eq!(
        pixel(&trap_open.image, 189.0, 120.0),
        ring,
        "模态打开后焦点环移到模态内第一个按钮（x=192dp）"
    );
    assert_ne!(
        pixel(&trap_open.image, 93.0, 120.0),
        ring,
        "背景按钮失去焦点环"
    );
    run(&mut session, InputScript::new().key("tab"));
    let trap_next = session.capture().expect("模态 Tab 捕获");
    assert_eq!(
        pixel(&trap_next.image, 285.0, 120.0),
        ring,
        "Tab 在模态内移到第二个按钮（x=288dp）"
    );
    run(&mut session, InputScript::new().key("tab"));
    let trap_wrap = session.capture().expect("模态循环捕获");
    assert_eq!(
        pixel(&trap_wrap.image, 189.0, 120.0),
        ring,
        "模态内 Tab 首尾循环回第一个按钮"
    );
    run(&mut session, InputScript::new().key("enter"));
    assert_eq!(session.state().log, vec![1], "Enter 激活模态内按钮");
    session.sender().send(Msg::CloseModal);
    let trap_closed = session.capture().expect("模态关闭捕获");
    assert!(!session.state().modal);
    assert_eq!(
        pixel(&trap_closed.image, 93.0, 120.0),
        ring,
        "关闭模态后焦点归还打开者（背景按钮焦点环恢复）"
    );

    // ===== 7) SplitPane：拖拽（指针捕获跨出分隔条）、键盘调整、双击复位、只读无操作 =====

    switch(&mut session, Mode::Split);
    let split_initial = session.capture().expect("SplitPane 初始捕获");
    let system_scale = f64::from(split_initial.geometry.system_scale());
    let dp_width = split_initial.geometry.viewport_logical().width * system_scale;
    assert!(dp_width > 400.0, "窗口 dp 宽度 {dp_width}");
    assert_eq!(
        pixel(&split_initial.image, 10.0, 20.0),
        danger,
        "第一窗格危险色"
    );
    assert_eq!(
        pixel(&split_initial.image, dp_width - 10.0, 20.0),
        accent,
        "第二窗格强调色"
    );
    let usable = dp_width - 1.0;
    let divider_x = 0.5 * usable + 0.5;
    run(
        &mut session,
        InputScript::new()
            .pointer_down(divider_x, 20.0)
            .move_to(divider_x + 100.0, 20.0)
            .pointer_up(divider_x + 100.0, 20.0),
    );
    let after_drag = session.capture().expect("拖拽后捕获");
    let dragged_fraction = session.state().split.first_fraction();
    assert!(
        (f64::from(dragged_fraction) - (0.5 + 100.0 / usable)).abs() < 0.01,
        "拖拽 100dp 后第一窗格比例 ≈ 0.5 + 100/usable（实际 {dragged_fraction}）"
    );
    assert!(
        session.state().log.contains(&100),
        "拖拽产生 on_resize 消息"
    );
    assert_eq!(
        pixel(&after_drag.image, divider_x + 20.0, 20.0),
        danger,
        "分隔条右移后原位置被第一窗格覆盖"
    );
    assert_eq!(
        pixel(&after_drag.image, dp_width - 10.0, 20.0),
        accent,
        "第二窗格仍为强调色"
    );
    // 键盘：Tab 聚焦分隔条；→ 增加 16dp 步长；Home/End 到约束边界。
    let before_key = f64::from(dragged_fraction);
    run(&mut session, InputScript::new().key("tab").key("right"));
    let after_key = f64::from(session.state().split.first_fraction());
    assert!(
        (after_key - (before_key + 16.0 / usable)).abs() < 0.01,
        "→ 增加一个步长（{before_key} → {after_key}）"
    );
    assert_eq!(session.state().log.last(), Some(&100));
    run(&mut session, InputScript::new().key("home"));
    assert!(
        (f64::from(session.state().split.first_fraction()) - 32.0 / usable).abs() < 0.001,
        "Home 到 min_first（32dp）"
    );
    run(&mut session, InputScript::new().key("end"));
    let end_fraction = f64::from(session.state().split.first_fraction());
    assert!(
        (end_fraction - (usable - 32.0) / usable).abs() < 0.001,
        "End 到最大可行尺寸（第二窗格保留 min 32dp；实际 {end_fraction}）"
    );
    let log_before_reset = session.state().log.len();
    let reset_x = usable - 32.0 + 0.5;
    run(
        &mut session,
        InputScript::new().click(reset_x, 20.0).click(reset_x, 20.0),
    );
    let after_reset = session.capture().expect("复位后捕获");
    assert!(
        session.state().log[log_before_reset..].contains(&200),
        "双击分隔条产生 on_reset（{:?}）",
        session.state().log
    );
    assert!(
        (f64::from(session.state().split.first_fraction()) - 0.5).abs() < 0.01,
        "双击复位回到初始 50%（实际 {}）",
        session.state().split.first_fraction()
    );
    assert_eq!(pixel(&after_reset.image, 10.0, 20.0), danger);
    assert_eq!(
        pixel(&after_reset.image, dp_width - 10.0, 20.0),
        accent,
        "复位后第二窗格重新占据右侧"
    );
    // 只读分隔条：无命中、无可聚焦目标、点击/按键/双击均无操作。
    switch(&mut session, Mode::Readonly);
    run(
        &mut session,
        InputScript::new()
            .click(divider_x, 20.0)
            .click(divider_x, 20.0)
            .key("tab")
            .key("right"),
    );
    assert!(
        session.state().log.is_empty(),
        "draggable=false 时不产生 on_resize/on_reset（{:?}）",
        session.state().log
    );
    assert!(
        (f64::from(session.state().readonly.first_fraction()) - 0.5).abs() < 0.001,
        "只读分隔条状态不变"
    );

    // ===== 8) Adaptive：只挂选中方案（96dp 容器 → Compact），点击命中 Compact 按钮 =====

    switch(&mut session, Mode::Adaptive);
    run(&mut session, InputScript::new().click(10.0, 10.0));
    assert_eq!(session.state().log, vec![1], "点击命中 Compact 方案按钮");
    let adaptive = session.capture().expect("Adaptive 捕获");
    rgb_close(
        pixel(&adaptive.image, 24.0, 16.0),
        hover_layer,
        3,
        "点击后指针仍悬停，Compact 按钮显示悬停状态层",
    );

    drop(session);
}
