//! 嵌套滚动区域的真实窗口测试（`ViewSession`）：滚轮按指针下滚动链最内层先滚、到边界把剩余量传外层、
//! 只在外层时不动内层、反向滚动内层到顶后剩余传外层；键盘沿焦点目标所在链只让第一个能滚的容器消费
//! （不一次滚两层），PageDown 用各容器自身视口高度。

#![allow(
    clippy::float_cmp,
    clippy::too_many_lines,
    clippy::needless_pass_by_value
)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::box_model::FillWeight;
use gelv_ui::geometry::Point;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{InputScript, ViewSession};
use gelv_ui::typography::{TextRole, TextTone, resolve_text_style};
use gelv_ui::{
    Box, Element, ManualClock, MessageSender, ScrollArea, ScrollAxis, ScrollBarVisibility,
    ScrollState, SizeRule, Theme, UiScale, VStack, tokens,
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

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Home,
    Set { inner: f64, outer: f64 },
}

#[derive(Clone)]
struct State {
    inner: ScrollState,
    outer: ScrollState,
}

fn update(state: &mut State, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Home => {
            state.inner.scroll_to(Point::new(0.0, 0.0));
            state.outer.scroll_to(Point::new(0.0, 0.0));
        }
        Msg::Set { inner, outer } => {
            state.inner.scroll_to(Point::new(0.0, inner));
            state.outer.scroll_to(Point::new(0.0, outer));
        }
    }
}

fn row(
    background: gelv_token::Token<gelv_token::Color>,
    height: gelv_ui::box_model::SizeRule,
) -> Box {
    Box::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(height)
        .background(background)
}

fn view(state: &State) -> Element<Msg> {
    // 内层：视口 48×32（SPACE_8 × SPACE_7）、内容 3 行 × 24 = 72 → max 40。
    let inner_content = VStack::new()
        .child(row(
            tokens::ACCENT_DEFAULT,
            SizeRule::fixed(tokens::SPACE_6),
        ))
        .child(row(
            tokens::DANGER_DEFAULT,
            SizeRule::fixed(tokens::SPACE_6),
        ))
        .child(row(tokens::INFO_DEFAULT, SizeRule::fixed(tokens::SPACE_6)));
    let inner = ScrollArea::new(state.inner.clone())
        .axis(ScrollAxis::Vertical)
        .scrollbar(ScrollBarVisibility::Always)
        .width(SizeRule::fixed(tokens::SPACE_8)) // 48dp
        .height(SizeRule::fixed(tokens::SPACE_7)) // 32dp
        .child(inner_content);
    // 外层：视口 96×64（SPACE_10 × SPACE_9）、内容 = 内层 32 + 两行 24 = 80 → max 16。
    let outer_content = VStack::new()
        .child(inner)
        .child(row(
            tokens::SUCCESS_DEFAULT,
            SizeRule::fixed(tokens::SPACE_6),
        ))
        .child(row(
            tokens::WARNING_DEFAULT,
            SizeRule::fixed(tokens::SPACE_6),
        ));
    ScrollArea::new(state.outer.clone())
        .axis(ScrollAxis::Vertical)
        .scrollbar(ScrollBarVisibility::Always)
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .child(outer_content)
        .into()
}

#[test]
fn nested_scroll_areas_chain_wheel_and_keyboard_without_double_scrolling() {
    let theme = theme();
    let clock = Arc::new(ManualClock::new());
    let line = resolve_text_style(&theme, TextRole::Body, TextTone::Primary).line_height;
    assert!(line > 0.0, "正文行高应为正");
    let state = State {
        inner: ScrollState::new(),
        outer: ScrollState::new(),
    };
    let mut session = ViewSession::new(
        theme.clone(),
        UiScale::ONE,
        ReducedMotion::Full,
        Arc::clone(&clock),
        state,
        view,
        update,
    )
    .expect("视图会话创建成功");
    let offsets = |session: &ViewSession<State, Msg>| {
        (
            session.state().inner.offset().y,
            session.state().outer.offset().y,
        )
    };
    let close = |actual: (f64, f64), expected: (f64, f64), msg: &str| {
        assert!(
            (actual.0 - expected.0).abs() < 1e-3 && (actual.1 - expected.1).abs() < 1e-3,
            "{msg}: 期望 {expected:?}，实际 {actual:?}"
        );
    };
    close(offsets(&session), (0.0, 0.0), "初始偏移");
    assert_eq!(
        session.state().inner.max_offset().y,
        40.0,
        "内层内容 72dp、视口 32dp → max 40dp"
    );
    assert_eq!(
        session.state().outer.max_offset().y,
        16.0,
        "外层内容 80dp、视口 64dp → max 16dp"
    );
    // 1) 指针在内层视口内滚轮 +5dp：只有内层滚动（不一次滚两层）。
    let _ = session
        .run_script(&InputScript::new().scroll(10.0, 10.0, 5.0))
        .expect("内层滚轮");
    close(offsets(&session), (5.0, 0.0), "最内层先滚，外层不动");
    // 2) 再滚 +30dp：内层 5+30=35 < 40，仍由内层消费。
    let _ = session
        .run_script(&InputScript::new().scroll(10.0, 10.0, 30.0))
        .expect("内层继续滚");
    close(offsets(&session), (35.0, 0.0), "内层继续滚");
    // 3) 再滚 +20dp：内层只剩 5 → 内层到 40，剩余 15 传给外层。
    let _ = session
        .run_script(&InputScript::new().scroll(10.0, 10.0, 20.0))
        .expect("内层到边界传外层");
    close(
        offsets(&session),
        (40.0, 15.0),
        "剩余量传外层（不是只滚内层）",
    );
    // 4) 再滚 +10dp：内层在边界 → 全部给外层（15+10 → 夹到 16）。
    let _ = session
        .run_script(&InputScript::new().scroll(10.0, 10.0, 10.0))
        .expect("外层夹取");
    close(offsets(&session), (40.0, 16.0), "外层夹取");
    // 5) 指针只在外层（内层视口下方）：内层不动，只滚外层。
    let _ = session
        .run_script(&InputScript::new().scroll(80.0, 55.0, -6.0))
        .expect("只在外的滚轮");
    close(
        offsets(&session),
        (40.0, 10.0),
        "指针只在外层：内层不参与滚动链",
    );
    // 6) 反向链：内层 3 → 0 消耗 3，剩余 -7 传给外层（10 → 3）。
    session.sender().send(Msg::Set {
        inner: 3.0,
        outer: 10.0,
    });
    session
        .advance_clock(Duration::ZERO)
        .expect("处理 Set 消息");
    close(offsets(&session), (3.0, 10.0), "Set 后偏移");
    let _ = session
        .run_script(&InputScript::new().scroll(10.0, 10.0, -10.0))
        .expect("反向滚轮链");
    close(offsets(&session), (0.0, 3.0), "内层到顶后剩余量传外层");

    // 7) 键盘：Tab 先聚焦外层（预序在外），方向键只滚外层；再 Tab 聚焦内层后方向键只让内层消费。
    session.sender().send(Msg::Home);
    session
        .advance_clock(Duration::ZERO)
        .expect("处理 Home 消息");
    close(offsets(&session), (0.0, 0.0), "Home 后偏移");
    let _ = session
        .run_script(&InputScript::new().key("tab"))
        .expect("Tab 聚焦外层");
    let _ = session
        .run_script(&InputScript::new().key("down"))
        .expect("外层方向键");
    // 外层 max 16dp：方向键按正文行高滚一行后夹到 16（行高 ≥ 16dp 时直接到底）。
    let outer_after_first = line.min(16.0);
    assert!(
        (offsets(&session).1 - outer_after_first).abs() < 1e-6,
        "焦点在外层滚动区域：方向键按正文行高滚外层（夹到 max 16）：{:?}（行高 {line}）",
        offsets(&session)
    );
    assert_eq!(offsets(&session).0, 0.0, "焦点在外层时不滚内层");
    let _ = session
        .run_script(&InputScript::new().key("tab"))
        .expect("Tab 聚焦内层");
    let _ = session
        .run_script(&InputScript::new().key("down"))
        .expect("内层方向键");
    let (inner_y, outer_y) = offsets(&session);
    assert!(
        (inner_y - line.min(40.0)).abs() < 1e-6,
        "焦点在内层：方向键由内层消费（按行高夹到 max 40）：{inner_y}（行高 {line}）"
    );
    assert!(
        (outer_y - outer_after_first).abs() < 1e-6,
        "键盘一次只滚一个容器：外层保持在之前的位置 {outer_y}"
    );
    // 8) PageDown 用各容器自身视口高度：内层 +32（夹到 max 40）仍由内层消费；再次 PageDown 才落到外层（+64 夹到 16）。
    let inner_after_line = line.min(40.0);
    let _ = session
        .run_script(&InputScript::new().key("pagedown"))
        .expect("内层 PageDown");
    let (inner_y, outer_y) = offsets(&session);
    assert!(
        (inner_y - (inner_after_line + 32.0).min(40.0)).abs() < 1e-6,
        "内层 PageDown（视口 32）夹到 40：{inner_y}"
    );
    assert!(
        (outer_y - outer_after_first).abs() < 1e-6,
        "内层能消费时外层不动：{outer_y}"
    );
    let _ = session
        .run_script(&InputScript::new().key("pagedown"))
        .expect("外层 PageDown");
    let (inner_y, outer_y) = offsets(&session);
    assert!((inner_y - 40.0).abs() < 1e-6, "内层在边界不再滚：{inner_y}");
    assert!(
        (outer_y - (outer_after_first + 64.0).min(16.0)).abs() < 1e-6,
        "外层 PageDown 用外层视口（64）夹到 16：{outer_y}"
    );
}
