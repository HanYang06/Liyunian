//! 滚动内容内的交互目标真实窗口测试（`ViewSession`）：`ScrollArea` 内容里的 `Pressable` 走同一套交互
//! 挂载/命中（目标路径在占位盒之下、随偏移平移并裁到视口）；滚动条按下优先于其下的内容目标；
//! Tab 顺序 = 内容里的 `Pressable` 先、滚动区域目标后；滚动区域目标可滚动上下文。
//!
//! 一个测试二进制只启动一次 GPUI 应用（单 `ViewSession`）。

#![allow(
    clippy::float_cmp,
    clippy::too_many_lines,
    clippy::needless_pass_by_value
)]

use std::sync::Arc;
use std::time::Duration;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{Color, CssAdapter, KvAdapter, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::geometry::Point;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{InputScript, ViewSession};
use gelv_ui::{
    Box, Element, InteractionState, ManualClock, MessageSender, Pressable, ScrollArea, ScrollState,
    SizeRule, Theme, UiScale, VStack, tokens,
};

fn repo_root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn theme() -> Theme {
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir(repo_root().join("themes"), &adapter);
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

#[derive(Clone, Debug)]
struct State {
    scroll: ScrollState,
    log: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Press(u32),
    ScrollTo(f64),
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Press(index) => state.log.push(index),
        Msg::ScrollTo(y) => state.scroll.scroll_to(Point::new(0.0, y)),
    }
}

fn row(background: Token<Color>) -> Box {
    Box::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_6)) // 24dp
        .background(background)
}

fn pressable_row(index: u32, background: Token<Color>) -> Element<Msg> {
    Element::from(
        Pressable::new(move |_interaction: InteractionState| Element::from(row(background)))
            .name(format!("row-{index}"))
            .on_press(Msg::Press(index)),
    )
}

fn view(state: &State) -> Element<Msg> {
    // 根 = 纵向 ScrollArea（视口 96×64dp）；内容 4 个 Pressable 行 × 24dp = 96dp → max 32dp。
    let content = VStack::new()
        .child(pressable_row(0, tokens::ACCENT_DEFAULT))
        .child(pressable_row(1, tokens::DANGER_DEFAULT))
        .child(pressable_row(2, tokens::INFO_DEFAULT))
        .child(pressable_row(3, tokens::SUCCESS_DEFAULT));
    ScrollArea::new(state.scroll.clone())
        .axis(gelv_ui::ScrollAxis::Vertical)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .child(content)
        .into()
}

#[test]
fn pressables_inside_scrolled_content_hit_test_scroll_and_take_focus_in_order() {
    let theme = theme();
    let clock = Arc::new(ManualClock::new());
    let state = State {
        scroll: ScrollState::new(),
        log: Vec::new(),
    };
    let mut session = ViewSession::new(
        theme,
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::clone(&clock),
        state,
        view,
        update,
    )
    .expect("视图会话创建成功");
    let offset = |session: &ViewSession<State, Msg>| session.state().scroll.offset().y;
    assert_eq!(session.state().scroll.max_offset().y, 32.0, "max = 32dp");
    assert_eq!(session.state().log, Vec::<u32>::new(), "初始无激活");

    // 1) 未滚动：点击 (10, 10) → 内容第 0 行（y 0..24）的 Pressable 激活。
    let _ = session
        .run_script(&InputScript::new().click(10.0, 10.0))
        .expect("点击第 0 行");
    assert_eq!(
        session.state().log,
        vec![0],
        "滚动内容里的 Pressable 命中并激活"
    );

    // 2) 滚轮滚 24dp：内容上移，屏幕 (10, 10) 现在对应内容 y = 34 → 第 1 行。
    let _ = session
        .run_script(&InputScript::new().scroll(10.0, 10.0, 24.0))
        .expect("滚轮");
    assert!(
        (offset(&session) - 24.0).abs() < 1e-3,
        "滚轮偏移：{}",
        offset(&session)
    );
    assert_eq!(session.state().log, vec![0], "滚动本身不激活内容目标");
    let _ = session
        .run_script(&InputScript::new().click(10.0, 10.0))
        .expect("点击第 1 行");
    assert_eq!(session.state().log, vec![0, 1], "命中随滚动偏移平移");

    // 3) 滚到底（偏移 32）：屏幕 y=62 ↔ 内容 y=94 → 第 3 行；屏幕 y=2 ↔ 内容 y=34 → 第 1 行；
    //    被滚出视口的第 0 行（内容 y 0..24 → 屏幕 y −32..−8）不会在原位置命中。
    session.sender().send(Msg::ScrollTo(32.0));
    session
        .advance_clock(Duration::ZERO)
        .expect("处理 ScrollTo");
    assert_eq!(offset(&session), 32.0);
    let _ = session
        .run_script(&InputScript::new().click(10.0, 62.0))
        .expect("点击第 3 行");
    let _ = session
        .run_script(&InputScript::new().click(10.0, 2.0))
        .expect("点击第 1 行");
    assert_eq!(session.state().log, vec![0, 1, 3, 1]);

    // 4) 滚动条优先于内容：回顶后按下轨道（x=90、y=60 在 thumb 之下 → 按页滚动），
    //    指针下是第 2 行的 Pressable，但滚动条消费此次按下、不激活内容；松开结束。
    session.sender().send(Msg::ScrollTo(0.0));
    session.advance_clock(Duration::ZERO).expect("回顶");
    let _ = session
        .run_script(&InputScript::new().pointer_down(90.0, 60.0))
        .expect("按轨道");
    let _ = session
        .run_script(&InputScript::new().pointer_up(90.0, 60.0))
        .expect("松开");
    assert!(offset(&session) > 0.0, "轨道按页滚动：{}", offset(&session));
    assert_eq!(
        session.state().log,
        vec![0, 1, 3, 1],
        "滚动条按下不激活其下的 Pressable"
    );

    // 5) Tab 顺序：先内容里的 Pressable（第 0..3 行），再滚动区域目标。
    //    焦点仍停在第 3 步最后点击的第 1 行上（回顶不改变焦点）；一次 Tab 移到第 2 行（内容 y 48..72），
    //    它比 64dp 视口底边多 8dp，焦点滚入按最小必要量把内容上滚 8dp——这是 Tab 的焦点滚入，
    //    不是方向键造成的滚动。
    session.sender().send(Msg::ScrollTo(0.0));
    session.advance_clock(Duration::ZERO).expect("回顶");
    let _ = session
        .run_script(&InputScript::new().key("tab"))
        .expect("Tab 聚焦第 2 行");
    let revealed = offset(&session);
    assert!(
        (revealed - 8.0).abs() < 1e-3,
        "Tab 到第 2 行时焦点滚入最小滚动 8dp（72−64）：{revealed}"
    );
    let _ = session
        .run_script(&InputScript::new().key("down"))
        .expect("Pressable 上方向键");
    assert_eq!(
        offset(&session),
        revealed,
        "焦点在 Pressable（非滚动上下文）上时方向键不再滚动内容"
    );
    // 再 Tab 两次：第 2 行 → 第 3 行 → 滚动区域目标；方向键此时由滚动目标消费。
    let _ = session
        .run_script(&InputScript::new().key("tab").key("tab"))
        .expect("Tab 到滚动区域目标");
    let _ = session
        .run_script(&InputScript::new().key("down"))
        .expect("滚动区域方向键");
    assert!(
        offset(&session) > revealed,
        "Tab 到滚动区域目标后方向键按行步长滚动内容：{} → {}",
        revealed,
        offset(&session)
    );
}
